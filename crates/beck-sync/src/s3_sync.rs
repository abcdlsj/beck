use crate::crypto::{KEY_LEN, KdfMetadata, decrypt_envelope, encrypt_envelope_auto};
use anyhow::{Result, anyhow};
use beck_core::blobs::BlobStore;
use beck_core::config::S3SyncConfig;
use beck_core::db::{StateDb, SyncOp};
use beck_core::hlc::{HlcTimestamp, current_unix_ms};
use chrono::Utc;
use futures_util::stream::{self, StreamExt};
use hmac::{Hmac, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashSet};
use std::time::Duration;
use url::Url;
use zeroize::Zeroize;

type HmacSha256 = Hmac<Sha256>;

const WEEKLY_COMPACTION_MS: u64 = 7 * 24 * 60 * 60 * 1000;
const SHARD_COMPACTION_THRESHOLD: usize = 100;
const PUSH_BATCH_LIMIT: usize = 250;
const MAX_PUSH_BATCHES_PER_PASS: usize = 12;
const MAX_CONCURRENT_BLOB_UPLOADS: usize = 4;

#[derive(Debug, Clone)]
pub struct S3Credentials {
    pub access_key: String,
    pub secret_key: String,
}

/// Compacted bucket snapshot including per-device cursor watermarks so freshly joined Macs
/// do not have to replay pre-snapshot oplog shards.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncSnapshot {
    pub version: u32,
    pub created_ms: u64,
    #[serde(default)]
    pub device_cursors: BTreeMap<String, String>,
    pub ops: Vec<SyncOp>,
}

/// Minimal zero-bloat S3 / Cloudflare R2 client implementing AWS Signature Version 4.
#[derive(Clone)]
pub struct S3Client {
    http: reqwest::Client,
    endpoint: String,
    region: String,
    bucket: String,
    access_key: String,
    secret_key: String,
}

impl S3Client {
    pub fn new(cfg: &S3SyncConfig, creds: S3Credentials) -> Result<Self> {
        if cfg.endpoint.trim().is_empty() || cfg.bucket.trim().is_empty() {
            return Err(anyhow!("S3 sync endpoint or bucket is not configured"));
        }
        if creds.access_key.trim().is_empty() || creds.secret_key.trim().is_empty() {
            return Err(anyhow!("S3 sync credentials are empty"));
        }
        let http = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(Duration::from_secs(45))
            .pool_idle_timeout(Duration::from_secs(90))
            .build()?;
        Ok(Self {
            http,
            endpoint: cfg.endpoint.trim_end_matches('/').to_string(),
            region: if cfg.region.trim().is_empty() {
                "auto".to_string()
            } else {
                cfg.region.clone()
            },
            bucket: cfg.bucket.clone(),
            access_key: creds.access_key,
            secret_key: creds.secret_key,
        })
    }

    pub fn from_config_env(cfg: &S3SyncConfig) -> Result<Self> {
        let access_key = std::env::var(&cfg.access_key_env)
            .map_err(|_| anyhow!("missing env {} for S3 sync", cfg.access_key_env))?;
        let secret_key = std::env::var(&cfg.secret_key_env)
            .map_err(|_| anyhow!("missing env {} for S3 sync", cfg.secret_key_env))?;
        Self::new(
            cfg,
            S3Credentials {
                access_key,
                secret_key,
            },
        )
    }

    fn object_url(&self, key: &str) -> Result<Url> {
        let key = key.trim_start_matches('/');
        Url::parse(&format!("{}/{}/{}", self.endpoint, self.bucket, key))
            .map_err(|e| anyhow!("invalid S3 URL: {e}"))
    }

    pub async fn put_object(&self, key: &str, body: Vec<u8>) -> Result<()> {
        let url = self.object_url(key)?;
        let resp = self.signed_request_with_retry("PUT", &url, &body).await?;
        if !resp.status().is_success() {
            return Err(anyhow!(
                "S3 PUT {key} failed: HTTP {}",
                resp.status().as_u16()
            ));
        }
        Ok(())
    }

    pub async fn get_object(&self, key: &str) -> Result<Option<Vec<u8>>> {
        let url = self.object_url(key)?;
        let resp = self.signed_request_with_retry("GET", &url, &[]).await?;
        if resp.status().as_u16() == 404 {
            return Ok(None);
        }
        if !resp.status().is_success() {
            return Err(anyhow!(
                "S3 GET {key} failed: HTTP {}",
                resp.status().as_u16()
            ));
        }
        Ok(Some(resp.bytes().await?.to_vec()))
    }

    pub async fn head_object(&self, key: &str) -> Result<bool> {
        let url = self.object_url(key)?;
        let resp = self.signed_request_with_retry("HEAD", &url, &[]).await?;
        Ok(resp.status().is_success())
    }

    pub async fn delete_object(&self, key: &str) -> Result<()> {
        let url = self.object_url(key)?;
        let resp = self.signed_request_with_retry("DELETE", &url, &[]).await?;
        let status = resp.status().as_u16();
        if status == 404 || resp.status().is_success() {
            return Ok(());
        }
        Err(anyhow!("S3 DELETE {key} failed: HTTP {status}"))
    }

    /// Paginated `ListObjectsV2` traversal returning all matching keys (handles >1000 keys cleanly).
    pub async fn list_keys(&self, prefix: &str) -> Result<Vec<String>> {
        self.list_keys_after(prefix, None).await
    }

    pub async fn list_keys_after(
        &self,
        prefix: &str,
        start_after: Option<&str>,
    ) -> Result<Vec<String>> {
        let mut all_keys = Vec::new();
        let mut continuation_token: Option<String> = None;

        loop {
            let mut url = Url::parse(&format!("{}/{}", self.endpoint, self.bucket))?;
            {
                let mut pairs = url.query_pairs_mut();
                pairs.append_pair("list-type", "2");
                pairs.append_pair("prefix", prefix);
                if let Some(ref token) = continuation_token {
                    pairs.append_pair("continuation-token", token);
                } else if let Some(after) = start_after.filter(|s| !s.is_empty()) {
                    pairs.append_pair("start-after", after);
                }
            }
            let resp = self.signed_request_with_retry("GET", &url, &[]).await?;
            if !resp.status().is_success() {
                return Err(anyhow!("S3 LIST failed: HTTP {}", resp.status().as_u16()));
            }
            let xml = resp.text().await?;
            all_keys.extend(extract_xml_tag_values(&xml, "Key"));

            let truncated = extract_xml_tag_values(&xml, "IsTruncated")
                .first()
                .map(|v| v.eq_ignore_ascii_case("true"))
                .unwrap_or(false);
            if !truncated {
                break;
            }
            let next_token = extract_xml_tag_values(&xml, "NextContinuationToken")
                .into_iter()
                .next();
            match next_token {
                Some(tok) if !tok.is_empty() => continuation_token = Some(tok),
                _ => break,
            }
        }
        Ok(all_keys)
    }

    pub async fn fetch_kdf_metadata(&self, prefix: &str) -> Result<Option<KdfMetadata>> {
        let key = format!("{}meta/kdf.json", normalize_prefix(prefix));
        let Some(bytes) = self.get_object(&key).await? else {
            return Ok(None);
        };
        let meta: KdfMetadata = serde_json::from_slice(&bytes)
            .map_err(|e| anyhow!("invalid KDF metadata at {key}: {e}"))?;
        Ok(Some(meta))
    }

    pub async fn put_kdf_metadata(&self, prefix: &str, meta: &KdfMetadata) -> Result<()> {
        let key = format!("{}meta/kdf.json", normalize_prefix(prefix));
        let body = serde_json::to_vec_pretty(meta)?;
        self.put_object(&key, body).await
    }

    async fn signed_request_with_retry(
        &self,
        method: &str,
        url: &Url,
        body: &[u8],
    ) -> Result<reqwest::Response> {
        let backoffs_ms = [250u64, 750u64];
        let mut attempt = 0usize;
        loop {
            match self.signed_request(method, url, body).await {
                Ok(resp) => {
                    let status = resp.status().as_u16();
                    let retryable = status == 429 || (500..=599).contains(&status);
                    if retryable && attempt < backoffs_ms.len() {
                        tokio::time::sleep(Duration::from_millis(backoffs_ms[attempt])).await;
                        attempt += 1;
                        continue;
                    }
                    return Ok(resp);
                }
                Err(err) => {
                    if attempt < backoffs_ms.len() {
                        tokio::time::sleep(Duration::from_millis(backoffs_ms[attempt])).await;
                        attempt += 1;
                        continue;
                    }
                    return Err(err);
                }
            }
        }
    }

    async fn signed_request(
        &self,
        method: &str,
        url: &Url,
        body: &[u8],
    ) -> Result<reqwest::Response> {
        let now = Utc::now();
        let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
        let date_stamp = now.format("%Y%m%d").to_string();
        let host = match url.port() {
            Some(p) => format!("{}:{p}", url.host_str().unwrap_or("")),
            None => url.host_str().unwrap_or("").to_string(),
        };

        let payload_hash = sha256_hex(body);
        let canonical_uri = url.path();
        let mut query_pairs: Vec<(String, String)> = url
            .query_pairs()
            .map(|(k, v)| (k.into_owned(), v.into_owned()))
            .collect();
        query_pairs.sort();
        let canonical_query = query_pairs
            .iter()
            .map(|(k, v)| format!("{}={}", aws_encode(k), aws_encode(v)))
            .collect::<Vec<_>>()
            .join("&");

        let canonical_headers = format!(
            "host:{host}\nx-amz-content-sha256:{payload_hash}\nx-amz-date:{amz_date}\n"
        );
        let signed_headers = "host;x-amz-content-sha256;x-amz-date";
        let canonical_request = format!(
            "{method}\n{canonical_uri}\n{canonical_query}\n{canonical_headers}\n{signed_headers}\n{payload_hash}"
        );

        let scope = format!("{date_stamp}/{}/s3/aws4_request", self.region);
        let string_to_sign = format!(
            "AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",
            sha256_hex(canonical_request.as_bytes())
        );

        let k_date = hmac_sha256(
            format!("AWS4{}", self.secret_key).as_bytes(),
            date_stamp.as_bytes(),
        );
        let k_region = hmac_sha256(&k_date, self.region.as_bytes());
        let k_service = hmac_sha256(&k_region, b"s3");
        let k_signing = hmac_sha256(&k_service, b"aws4_request");
        let signature = hex::encode(hmac_sha256(&k_signing, string_to_sign.as_bytes()));

        let auth = format!(
            "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={signature}",
            self.access_key
        );

        let req = match method {
            "PUT" => self.http.put(url.as_str()).body(body.to_vec()),
            "HEAD" => self.http.head(url.as_str()),
            "DELETE" => self.http.delete(url.as_str()),
            _ => self.http.get(url.as_str()),
        };

        let resp = req
            .header("host", host)
            .header("x-amz-date", amz_date)
            .header("x-amz-content-sha256", payload_hash)
            .header("authorization", auth)
            .send()
            .await?;
        Ok(resp)
    }
}

#[derive(Debug, Clone, Default)]
pub struct S3SyncSummary {
    pub pushed_ops: usize,
    pub pulled_ops: usize,
    pub uploaded_blobs: usize,
    pub compacted_snapshot: bool,
    pub pruned_shards: usize,
    pub touched_search: bool,
    pub touched_clipboard: bool,
    pub touched_config: bool,
}

/// Track B: Zero-knowledge E2EE per-device HLC oplog, compressed envelopes, lazy blob sync,
/// and periodic snapshot compaction with retention pruning.
pub struct S3SyncEngine {
    client: S3Client,
    prefix: String,
    key: [u8; KEY_LEN],
    max_blob_bytes: usize,
    oplog_retention_days: u32,
}

impl Drop for S3SyncEngine {
    fn drop(&mut self) {
        self.key.zeroize();
    }
}

impl S3SyncEngine {
    pub fn new(cfg: &S3SyncConfig, creds: S3Credentials, key: [u8; KEY_LEN]) -> Result<Self> {
        let client = S3Client::new(cfg, creds)?;
        Ok(Self {
            client,
            prefix: normalize_prefix(&cfg.prefix),
            key,
            max_blob_bytes: (cfg.max_blob_mb.max(1) as usize) * 1024 * 1024,
            oplog_retention_days: cfg.oplog_retention_days.max(1),
        })
    }

    pub fn client(&self) -> &S3Client {
        &self.client
    }

    pub fn prefix(&self) -> &str {
        &self.prefix
    }

    /// Full all-in-one sync pass: scans cold config files (`config.toml`, `prompts/`, `snippets/`,
    /// `scripts/`, excluding `local.toml`), drains pending HLC ops into per-device shards + blobs,
    /// pulls remote per-device shards, reconciles config files on disk, and compacts snapshots.
    pub async fn sync_once(
        &self,
        db: &StateDb,
        config_dir: Option<&std::path::Path>,
    ) -> Result<S3SyncSummary> {
        let mut summary = S3SyncSummary::default();
        let own_device = db.device_id().to_string();

        // 0. Scan local config files into HLC oplog so S3 mode syncs everything in one backend
        if let Some(dir) = config_dir {
            let _ = db.scan_local_config_files(dir)?;
        }

        // Load per-device cursor map (with automatic migration from legacy single cursor)
        let mut device_cursors = load_device_cursors(db)?;
        let mut cursors_dirty = false;

        // 1. Push phase: drain pending ops in bounded batches
        for _ in 0..MAX_PUSH_BATCHES_PER_PASS {
            let pending = db.pending_sync_ops(PUSH_BATCH_LIMIT)?;
            if pending.is_empty() {
                break;
            }

            // Collect unique blob hashes referenced by clipboard_upsert ops
            let mut blob_hashes = Vec::new();
            let mut seen_hashes = HashSet::new();
            for op in &pending {
                if op.op_type == "clipboard_upsert"
                    && let Ok(val) = serde_json::from_str::<serde_json::Value>(&op.payload_json)
                    && let Some(hash) = val.get("blob_hash").and_then(|v| v.as_str())
                    && seen_hashes.insert(hash.to_string())
                {
                    blob_hashes.push(hash.to_string());
                }
            }

            if !blob_hashes.is_empty() {
                let results: Vec<Result<bool>> = stream::iter(blob_hashes.into_iter().map(|h| {
                    async move { self.upload_blob_if_missing(&h, db).await }
                }))
                .buffer_unordered(MAX_CONCURRENT_BLOB_UPLOADS)
                .collect()
                .await;
                for res in results {
                    if res? {
                        summary.uploaded_blobs += 1;
                    }
                }
            }

            let last_hlc = pending.last().map(|o| o.hlc.as_str()).unwrap_or("0");
            let obj_key = format!("{}oplog/{}/{}.enc", self.prefix, own_device, last_hlc);
            let plaintext = serde_json::to_vec(&pending)?;
            let encrypted = encrypt_envelope_auto(&self.key, &plaintext, obj_key.as_bytes())?;
            self.client.put_object(&obj_key, encrypted).await?;

            let count = pending.len();
            let hlcs: Vec<String> = pending.into_iter().map(|o| o.hlc).collect();
            db.mark_ops_synced(&hlcs)?;
            summary.pushed_ops += count;

            device_cursors.insert(own_device.clone(), obj_key);
            cursors_dirty = true;

            if count < PUSH_BATCH_LIMIT {
                break;
            }
        }

        // 2. Pull phase: bootstrap from snapshot on brand-new device, then pull remote per-device shards
        let bootstrapped = db
            .get_sync_meta("s3_bootstrapped")?
            .map(|v| v == "1")
            .unwrap_or(false);
        if !bootstrapped {
            let snap_key = format!("{}snapshots/latest.enc", self.prefix);
            if let Some(enc) = self.client.get_object(&snap_key).await? {
                let plain = decrypt_envelope(&self.key, &enc, snap_key.as_bytes())?;
                if let Ok(snap) = serde_json::from_slice::<SyncSnapshot>(&plain) {
                    let applied = db.apply_remote_ops_with_config_dir(&snap.ops, config_dir)?;
                    summary.pulled_ops += applied.applied;
                    summary.touched_search |= applied.touched_search;
                    summary.touched_clipboard |= applied.touched_clipboard;
                    summary.touched_config |= applied.touched_config;
                    for (dev, cur) in snap.device_cursors {
                        if dev != own_device {
                            device_cursors
                                .entry(dev)
                                .and_modify(|existing| {
                                    if cur > *existing {
                                        *existing = cur.clone();
                                    }
                                })
                                .or_insert(cur);
                            cursors_dirty = true;
                        }
                    }
                } else if let Ok(ops) = serde_json::from_slice::<Vec<SyncOp>>(&plain) {
                    // Legacy raw Vec<SyncOp> snapshot compatibility
                    let applied = db.apply_remote_ops_with_config_dir(&ops, config_dir)?;
                    summary.pulled_ops += applied.applied;
                    summary.touched_search |= applied.touched_search;
                    summary.touched_clipboard |= applied.touched_clipboard;
                    summary.touched_config |= applied.touched_config;
                }
            }
            db.set_sync_meta("s3_bootstrapped", "1")?;
        }

        let oplog_prefix = format!("{}oplog/", self.prefix);
        let keys = self.client.list_keys(&oplog_prefix).await?;

        let mut by_device: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut own_shards = Vec::new();
        for key in keys {
            let Some(rest) = key.strip_prefix(&oplog_prefix) else {
                continue;
            };
            if let Some((dev_id, _filename)) = rest.split_once('/') {
                if dev_id == own_device {
                    own_shards.push(key);
                } else {
                    by_device.entry(dev_id.to_string()).or_default().push(key);
                }
            } else if !rest.is_empty() {
                // Legacy flat shard format (`{prefix}oplog/{hlc}.enc`)
                by_device.entry("_legacy".to_string()).or_default().push(key);
            }
        }

        for (dev_id, mut dev_keys) in by_device {
            dev_keys.sort();
            let prev_cursor = device_cursors.get(&dev_id).cloned().unwrap_or_default();
            let mut next_cursor = prev_cursor.clone();
            for key in dev_keys {
                if key <= prev_cursor {
                    continue;
                }
                if let Some(enc) = self.client.get_object(&key).await? {
                    let plain = decrypt_envelope(&self.key, &enc, key.as_bytes())?;
                    let ops: Vec<SyncOp> = serde_json::from_slice(&plain)?;
                    let applied = db.apply_remote_ops_with_config_dir(&ops, config_dir)?;
                    summary.pulled_ops += applied.applied;
                    summary.touched_search |= applied.touched_search;
                    summary.touched_clipboard |= applied.touched_clipboard;
                    summary.touched_config |= applied.touched_config;
                    next_cursor = key;
                }
            }
            if next_cursor != prev_cursor {
                device_cursors.insert(dev_id, next_cursor);
                cursors_dirty = true;
            }
        }

        if cursors_dirty {
            save_device_cursors(db, &device_cursors)?;
        }

        // 3. Periodic snapshot compaction & own-device retention pruning
        own_shards.sort();
        let (compacted, pruned) = self
            .compact_and_prune_if_due(db, config_dir, &device_cursors, &own_shards)
            .await?;
        summary.compacted_snapshot = compacted;
        summary.pruned_shards = pruned;

        Ok(summary)
    }

    pub async fn upload_blob_if_missing(&self, hash: &str, db: &StateDb) -> Result<bool> {
        let blobs = db.blobs();
        if !blobs.exists(hash) {
            return Ok(false);
        }
        if db.is_blob_uploaded(hash)? {
            return Ok(false);
        }
        let raw = blobs.get_bytes(hash)?;
        if raw.len() > self.max_blob_bytes {
            tracing::warn!(
                "Skipping S3 upload for oversized blob {} ({} bytes > {} byte limit)",
                hash,
                raw.len(),
                self.max_blob_bytes
            );
            return Ok(false);
        }
        let key = format!("{}blobs/{hash}.enc", self.prefix);
        if self.client.head_object(&key).await.unwrap_or(false) {
            let _ = db.mark_blob_uploaded(hash);
            return Ok(false);
        }
        // Binary images are already PNG-compressed; auto-compress saves CPU on PNG and shrinks large texts
        let enc = encrypt_envelope_auto(&self.key, &raw, key.as_bytes())?;
        self.client.put_object(&key, enc).await?;
        let _ = db.mark_blob_uploaded(hash);
        Ok(true)
    }

    /// Lazy on-demand blob download (e.g. when viewing or pasting a synced entry from another Mac).
    pub async fn fetch_blob_lazy(&self, hash: &str, blobs: &BlobStore) -> Result<bool> {
        if blobs.exists(hash) {
            return Ok(true);
        }
        let key = format!("{}blobs/{hash}.enc", self.prefix);
        let Some(enc) = self.client.get_object(&key).await? else {
            return Ok(false);
        };
        let plain = decrypt_envelope(&self.key, &enc, key.as_bytes())?;
        let computed = BlobStore::hash_bytes(&plain);
        if computed != hash {
            return Err(anyhow!("downloaded blob BLAKE3 integrity mismatch"));
        }
        blobs.put_bytes(&plain)?;
        Ok(true)
    }

    async fn compact_and_prune_if_due(
        &self,
        db: &StateDb,
        config_dir: Option<&std::path::Path>,
        device_cursors: &BTreeMap<String, String>,
        own_shards: &[String],
    ) -> Result<(bool, usize)> {
        let now_ms = current_unix_ms();
        let last_ms: u64 = db
            .get_sync_meta("s3_last_snapshot_ms")?
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        let due_by_time = now_ms.saturating_sub(last_ms) >= WEEKLY_COMPACTION_MS;
        let due_by_shards = own_shards.len() >= SHARD_COMPACTION_THRESHOLD;
        if !due_by_time && !due_by_shards {
            return Ok((false, 0));
        }

        let ops = db.export_snapshot_ops_with_config_dir(config_dir)?;
        let snapshot = SyncSnapshot {
            version: 2,
            created_ms: now_ms,
            device_cursors: device_cursors.clone(),
            ops,
        };
        let snap_key = format!("{}snapshots/latest.enc", self.prefix);
        let plain = serde_json::to_vec(&snapshot)?;
        let enc = encrypt_envelope_auto(&self.key, &plain, snap_key.as_bytes())?;
        self.client.put_object(&snap_key, enc).await?;
        db.set_sync_meta("s3_last_snapshot_ms", &now_ms.to_string())?;

        // Prune expired own-device oplog shards (always keep the newest shard as cursor anchor)
        let cutoff_ms =
            now_ms.saturating_sub(self.oplog_retention_days as u64 * 24 * 60 * 60 * 1000);
        let mut pruned = 0usize;
        if own_shards.len() > 1 {
            for shard_key in &own_shards[..own_shards.len() - 1] {
                if let Some(ts_ms) = extract_shard_physical_ms(shard_key)
                    && ts_ms < cutoff_ms
                    && self.client.delete_object(shard_key).await.is_ok()
                {
                    pruned += 1;
                }
            }
        }

        let _ = db.prune_synced_oplog(self.oplog_retention_days.max(30));
        let _ = db.prune_orphaned_local_blobs();

        Ok((true, pruned))
    }
}

pub fn normalize_prefix(prefix: &str) -> String {
    let p = prefix.trim().trim_start_matches('/');
    if p.is_empty() {
        "beck/".to_string()
    } else if p.ends_with('/') {
        p.to_string()
    } else {
        format!("{p}/")
    }
}

fn load_device_cursors(db: &StateDb) -> Result<BTreeMap<String, String>> {
    if let Some(raw) = db.get_sync_meta("s3_device_cursors")?
        && let Ok(map) = serde_json::from_str::<BTreeMap<String, String>>(&raw)
    {
        return Ok(map);
    }
    let mut map = BTreeMap::new();
    if let Some(legacy) = db.get_sync_meta("s3_oplog_cursor")?
        && !legacy.is_empty()
    {
        map.insert("_legacy".to_string(), legacy);
    }
    Ok(map)
}

fn save_device_cursors(db: &StateDb, cursors: &BTreeMap<String, String>) -> Result<()> {
    let json = serde_json::to_string(cursors)?;
    db.set_sync_meta("s3_device_cursors", &json)
}

fn extract_shard_physical_ms(key: &str) -> Option<u64> {
    let file = key.rsplit('/').next()?;
    let hlc_str = file.strip_suffix(".enc")?;
    HlcTimestamp::parse(hlc_str).ok().map(|t| t.physical_ms)
}

fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    hex::encode(h.finalize())
}

fn hmac_sha256(key: &[u8], msg: &[u8]) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC accepts any key size");
    mac.update(msg);
    mac.finalize().into_bytes().to_vec()
}

fn aws_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn xml_unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

fn extract_xml_tag_values(xml: &str, tag: &str) -> Vec<String> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(s) = rest.find(&open) {
        let after = &rest[s + open.len()..];
        let Some(e) = after.find(&close) else {
            break;
        };
        out.push(xml_unescape(&after[..e]));
        rest = &after[e + close.len()..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::{create_kdf_metadata, derive_and_verify_key};
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio::sync::Mutex as AsyncMutex;

    #[test]
    fn parses_s3_list_xml_keys_and_unescapes_entities() {
        let xml = "<ListBucketResult><IsTruncated>true</IsTruncated><NextContinuationToken>tok&amp;1</NextContinuationToken><Contents><Key>beck/oplog/dev-a/001.enc</Key></Contents><Contents><Key>beck/oplog/dev-b/002.enc</Key></Contents></ListBucketResult>";
        assert_eq!(
            extract_xml_tag_values(xml, "Key"),
            vec!["beck/oplog/dev-a/001.enc", "beck/oplog/dev-b/002.enc"]
        );
        assert_eq!(
            extract_xml_tag_values(xml, "NextContinuationToken"),
            vec!["tok&1"]
        );
    }

    /// Tiny in-memory S3 mock server supporting PUT/GET/HEAD/DELETE and paginated ListObjectsV2.
    async fn spawn_mock_s3(
        page_size: usize,
    ) -> (String, Arc<AsyncMutex<BTreeMap<String, Vec<u8>>>>) {
        let store: Arc<AsyncMutex<BTreeMap<String, Vec<u8>>>> =
            Arc::new(AsyncMutex::new(BTreeMap::new()));
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let store_bg = Arc::clone(&store);

        tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let store_req = Arc::clone(&store_bg);
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 4096];
                    let header_end;
                    loop {
                        let Ok(n) = sock.read(&mut tmp).await else {
                            return;
                        };
                        if n == 0 {
                            return;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            header_end = pos + 4;
                            break;
                        }
                    }
                    let header_str = String::from_utf8_lossy(&buf[..header_end]).to_string();
                    let content_len: usize = header_str
                        .lines()
                        .find_map(|l| {
                            let (k, v) = l.split_once(':')?;
                            if k.eq_ignore_ascii_case("content-length") {
                                v.trim().parse().ok()
                            } else {
                                None
                            }
                        })
                        .unwrap_or(0);
                    while buf.len() < header_end + content_len {
                        let Ok(n) = sock.read(&mut tmp).await else {
                            return;
                        };
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                    }
                    let body = buf[header_end..header_end + content_len].to_vec();
                    let req_line = header_str.lines().next().unwrap_or("");
                    let mut parts = req_line.split_whitespace();
                    let method = parts.next().unwrap_or("GET");
                    let target = parts.next().unwrap_or("/");
                    let parsed = Url::parse(&format!("http://localhost{target}")).unwrap();
                    let path = parsed.path().trim_start_matches('/');
                    let (_, key) = path.split_once('/').unwrap_or((path, ""));

                    let (status, resp_body) = if method == "GET" && key.is_empty() {
                        let prefix = parsed
                            .query_pairs()
                            .find(|(k, _)| k == "prefix")
                            .map(|(_, v)| v.into_owned())
                            .unwrap_or_default();
                        let cont_idx: usize = parsed
                            .query_pairs()
                            .find(|(k, _)| k == "continuation-token")
                            .and_then(|(_, v)| v.parse().ok())
                            .unwrap_or(0);
                        let guard = store_req.lock().await;
                        let matched: Vec<String> = guard
                            .keys()
                            .filter(|k| k.starts_with(&prefix))
                            .cloned()
                            .collect();
                        let end = (cont_idx + page_size).min(matched.len());
                        let page = &matched[cont_idx..end];
                        let truncated = end < matched.len();
                        let mut xml = String::from("<ListBucketResult>");
                        xml.push_str(&format!("<IsTruncated>{truncated}</IsTruncated>"));
                        if truncated {
                            xml.push_str(&format!(
                                "<NextContinuationToken>{end}</NextContinuationToken>"
                            ));
                        }
                        for k in page {
                            xml.push_str(&format!("<Contents><Key>{k}</Key></Contents>"));
                        }
                        xml.push_str("</ListBucketResult>");
                        ("200 OK", xml.into_bytes())
                    } else if method == "PUT" {
                        store_req.lock().await.insert(key.to_string(), body);
                        ("200 OK", Vec::new())
                    } else if method == "GET" {
                        match store_req.lock().await.get(key).cloned() {
                            Some(b) => ("200 OK", b),
                            None => ("404 Not Found", Vec::new()),
                        }
                    } else if method == "HEAD" {
                        if store_req.lock().await.contains_key(key) {
                            ("200 OK", Vec::new())
                        } else {
                            ("404 Not Found", Vec::new())
                        }
                    } else if method == "DELETE" {
                        store_req.lock().await.remove(key);
                        ("204 No Content", Vec::new())
                    } else {
                        ("400 Bad Request", Vec::new())
                    };

                    let header = format!(
                        "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        resp_body.len()
                    );
                    let _ = sock.write_all(header.as_bytes()).await;
                    if method != "HEAD" {
                        let _ = sock.write_all(&resp_body).await;
                    }
                });
            }
        });

        (format!("http://{addr}"), store)
    }

    #[tokio::test]
    async fn end_to_end_two_devices_offline_out_of_order_pagination_and_lazy_blob_sync() {
        // Use tiny page_size=2 to force multi-page ListObjectsV2 pagination!
        let (endpoint, _store) = spawn_mock_s3(2).await;
        let cfg = S3SyncConfig {
            enabled: true,
            endpoint,
            region: "auto".into(),
            bucket: "beck-bucket".into(),
            prefix: "beck/".into(),
            ..Default::default()
        };
        let creds = S3Credentials {
            access_key: "test-ak".into(),
            secret_key: "test-sk".into(),
        };

        // Device A initializes bucket KDF metadata from user passphrase
        let bootstrap_client = S3Client::new(&cfg, creds.clone()).unwrap();
        let (kdf_meta, key_a) = create_kdf_metadata("my-super-secret-passphrase").unwrap();
        bootstrap_client
            .put_kdf_metadata(&cfg.prefix, &kdf_meta)
            .await
            .unwrap();

        // Device B fetches KDF metadata and derives the exact same key
        let fetched_meta = bootstrap_client
            .fetch_kdf_metadata(&cfg.prefix)
            .await
            .unwrap()
            .unwrap();
        let key_b = derive_and_verify_key("my-super-secret-passphrase", &fetched_meta).unwrap();
        assert_eq!(key_a, key_b);

        let dir_a = std::env::temp_dir().join(format!("beck-e2e-a-{}", uuid::Uuid::new_v4()));
        let dir_b = std::env::temp_dir().join(format!("beck-e2e-b-{}", uuid::Uuid::new_v4()));
        let cfg_a = dir_a.join("config");
        let cfg_b = dir_b.join("config");
        std::fs::create_dir_all(cfg_a.join("prompts")).unwrap();
        std::fs::create_dir_all(cfg_a.join("scripts")).unwrap();
        std::fs::create_dir_all(&cfg_b).unwrap();
        std::fs::write(cfg_a.join("prompts/custom.md"), "---\ntitle: Custom\n---\nHello\n")
            .unwrap();
        std::fs::write(cfg_a.join("local.toml"), "[general]\nhotkey = \"Command+Space\"\n")
            .unwrap();
        let script_a = cfg_a.join("scripts/ping.sh");
        std::fs::write(&script_a, "#!/bin/sh\necho ok\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script_a, std::fs::Permissions::from_mode(0o755)).unwrap();
        }

        let db_a = StateDb::open(
            &dir_a.join("state.db"),
            BlobStore::new(dir_a.join("blobs")).unwrap(),
            "dev-mac-a",
        )
        .unwrap();
        let db_b = StateDb::open(
            &dir_b.join("state.db"),
            BlobStore::new(dir_b.join("blobs")).unwrap(),
            "dev-mac-b",
        )
        .unwrap();

        let eng_a = S3SyncEngine::new(&cfg, creds.clone(), key_a).unwrap();
        let eng_b = S3SyncEngine::new(&cfg, creds.clone(), key_b).unwrap();

        // 1. Device A is OFFLINE at T=1 and writes a large clipboard entry (>4KB blob) + usage
        let big_text = "offline-note-from-mac-a ".repeat(300);
        let item_a = db_a
            .record_clipboard_text(&big_text, None, None, Some("Notes"))
            .unwrap();
        let blob_hash = item_a.blob_hash.clone().unwrap();
        db_a.record_usage("app:Terminal").unwrap();

        // 2. Device B writes at a LATER time T=2 and syncs FIRST (advancing B's clock/cursor)
        tokio::time::sleep(Duration::from_millis(15)).await;
        db_b.record_clipboard_text("newer-from-mac-b", None, None, Some("Safari"))
            .unwrap();
        db_b.record_usage("app:Terminal").unwrap();
        let s_b1 = eng_b.sync_once(&db_b, Some(&cfg_b)).await.unwrap();
        assert_eq!(s_b1.pushed_ops, 2);

        // 3. Device A comes back online and syncs its OLDER offline shard + blob + config files
        let s_a1 = eng_a.sync_once(&db_a, Some(&cfg_a)).await.unwrap();
        assert_eq!(s_a1.pushed_ops, 4); // clipboard + frecency + prompts/custom.md + scripts/ping.sh
        assert_eq!(s_a1.uploaded_blobs, 1);
        assert!(s_a1.pulled_ops >= 2);
        assert!(s_a1.touched_clipboard);
        assert!(s_a1.touched_search);

        // 4. Device B syncs again -> MUST receive Device A's earlier offline state AND config files!
        let s_b2 = eng_b.sync_once(&db_b, Some(&cfg_b)).await.unwrap();
        assert!(s_b2.pulled_ops >= 4);
        assert!(s_b2.touched_clipboard);
        assert!(s_b2.touched_search);
        assert!(s_b2.touched_config);

        // Prompts & executable scripts synced; local.toml must NEVER sync
        assert!(cfg_b.join("prompts/custom.md").exists());
        assert!(!cfg_b.join("local.toml").exists());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(cfg_b.join("scripts/ping.sh"))
                .unwrap()
                .permissions()
                .mode();
            assert_ne!(mode & 0o111, 0, "synced script must stay executable");
        }

        let items_b = db_b.list_clipboard("", 10).unwrap();
        assert_eq!(items_b.len(), 2);
        assert_eq!(
            db_b.load_all_frecency()
                .unwrap()
                .get("app:Terminal")
                .unwrap()
                .count,
            2
        );

        // 5. Lazy blob fetch on Device B downloads & verifies BLAKE3 integrity of Device A's >4KB text
        assert!(!db_b.blobs().exists(&blob_hash));
        assert!(eng_b.fetch_blob_lazy(&blob_hash, db_b.blobs()).await.unwrap());
        let synced_item_on_b = items_b
            .iter()
            .find(|i| i.blob_hash.as_deref() == Some(&blob_hash))
            .unwrap();
        assert_eq!(
            db_b.load_clipboard_full_text(synced_item_on_b).unwrap(),
            big_text
        );

        let _ = std::fs::remove_dir_all(dir_a);
        let _ = std::fs::remove_dir_all(dir_b);
    }
}
