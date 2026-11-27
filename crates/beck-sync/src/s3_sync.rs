use crate::crypto::{KEY_LEN, decrypt_envelope, encrypt_envelope};
use anyhow::{Result, anyhow};
use beck_core::blobs::BlobStore;
use beck_core::config::S3SyncConfig;
use beck_core::db::{StateDb, SyncOp};
use beck_core::hlc::current_unix_ms;
use chrono::Utc;
use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};
use url::Url;

type HmacSha256 = Hmac<Sha256>;

const WEEKLY_COMPACTION_MS: u64 = 7 * 24 * 60 * 60 * 1000;

/// Minimal zero-bloat S3 / Cloudflare R2 client implementing AWS Signature Version 4.
pub struct S3Client {
    http: reqwest::Client,
    endpoint: String,
    region: String,
    bucket: String,
    access_key: String,
    secret_key: String,
}

impl S3Client {
    pub fn from_config(cfg: &S3SyncConfig) -> Result<Self> {
        if cfg.endpoint.trim().is_empty() || cfg.bucket.trim().is_empty() {
            return Err(anyhow!("S3 sync endpoint or bucket is not configured"));
        }
        let access_key = std::env::var(&cfg.access_key_env)
            .map_err(|_| anyhow!("missing env {} for S3 sync", cfg.access_key_env))?;
        let secret_key = std::env::var(&cfg.secret_key_env)
            .map_err(|_| anyhow!("missing env {} for S3 sync", cfg.secret_key_env))?;
        let http = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(20))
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
            access_key,
            secret_key,
        })
    }

    fn object_url(&self, key: &str) -> Result<Url> {
        let key = key.trim_start_matches('/');
        Url::parse(&format!("{}/{}/{}", self.endpoint, self.bucket, key))
            .map_err(|e| anyhow!("invalid S3 URL: {e}"))
    }

    pub async fn put_object(&self, key: &str, body: Vec<u8>) -> Result<()> {
        let url = self.object_url(key)?;
        let resp = self.signed_request("PUT", &url, body).await?;
        if !resp.status().is_success() {
            return Err(anyhow!("S3 PUT {key} failed: HTTP {}", resp.status().as_u16()));
        }
        Ok(())
    }

    pub async fn get_object(&self, key: &str) -> Result<Option<Vec<u8>>> {
        let url = self.object_url(key)?;
        let resp = self.signed_request("GET", &url, Vec::new()).await?;
        if resp.status().as_u16() == 404 {
            return Ok(None);
        }
        if !resp.status().is_success() {
            return Err(anyhow!("S3 GET {key} failed: HTTP {}", resp.status().as_u16()));
        }
        Ok(Some(resp.bytes().await?.to_vec()))
    }

    pub async fn head_object(&self, key: &str) -> Result<bool> {
        let url = self.object_url(key)?;
        let resp = self.signed_request("HEAD", &url, Vec::new()).await?;
        Ok(resp.status().is_success())
    }

    pub async fn list_keys(&self, prefix: &str) -> Result<Vec<String>> {
        let mut url = Url::parse(&format!("{}/{}", self.endpoint, self.bucket))?;
        url.query_pairs_mut()
            .append_pair("list-type", "2")
            .append_pair("prefix", prefix);
        let resp = self.signed_request("GET", &url, Vec::new()).await?;
        if !resp.status().is_success() {
            return Err(anyhow!("S3 LIST failed: HTTP {}", resp.status().as_u16()));
        }
        let xml = resp.text().await?;
        Ok(extract_xml_tag_values(&xml, "Key"))
    }

    async fn signed_request(
        &self,
        method: &str,
        url: &Url,
        body: Vec<u8>,
    ) -> Result<reqwest::Response> {
        let now = Utc::now();
        let amz_date = now.format("%Y%m%dT%H%M%SZ").to_string();
        let date_stamp = now.format("%Y%m%d").to_string();
        let host = match url.port() {
            Some(p) => format!("{}:{p}", url.host_str().unwrap_or("")),
            None => url.host_str().unwrap_or("").to_string(),
        };

        let payload_hash = sha256_hex(&body);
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

        let k_date = hmac_sha256(format!("AWS4{}", self.secret_key).as_bytes(), date_stamp.as_bytes());
        let k_region = hmac_sha256(&k_date, self.region.as_bytes());
        let k_service = hmac_sha256(&k_region, b"s3");
        let k_signing = hmac_sha256(&k_service, b"aws4_request");
        let signature = hex::encode(hmac_sha256(&k_signing, string_to_sign.as_bytes()));

        let auth = format!(
            "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={signature}",
            self.access_key
        );

        let req = match method {
            "PUT" => self.http.put(url.as_str()).body(body),
            "HEAD" => self.http.head(url.as_str()),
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

#[derive(Debug, Clone)]
pub struct S3SyncSummary {
    pub pushed_ops: usize,
    pub pulled_ops: usize,
    pub uploaded_blobs: usize,
    pub compacted_snapshot: bool,
}

/// Track B: Zero-knowledge E2EE incremental HLC oplog, lazy blob sync, and weekly compaction.
pub struct S3SyncEngine {
    client: S3Client,
    prefix: String,
    key: [u8; KEY_LEN],
}

impl S3SyncEngine {
    pub fn new(cfg: &S3SyncConfig, key: [u8; KEY_LEN]) -> Result<Self> {
        let client = S3Client::from_config(cfg)?;
        let prefix = if cfg.prefix.is_empty() {
            "beck/".to_string()
        } else if cfg.prefix.ends_with('/') {
            cfg.prefix.clone()
        } else {
            format!("{}/", cfg.prefix)
        };
        Ok(Self { client, prefix, key })
    }

    /// Full sync pass: upload pending HLC ops + referenced blobs, pull remote ops, compact weekly.
    pub async fn sync_once(&self, db: &StateDb) -> Result<S3SyncSummary> {
        let mut uploaded_blobs = 0usize;
        let pending = db.pending_sync_ops(250)?;
        let pushed_ops = pending.len();

        if !pending.is_empty() {
            // Upload any referenced content-addressed blobs encrypted under their BLAKE3 key
            for op in &pending {
                if op.op_type == "clipboard_upsert"
                    && let Ok(val) = serde_json::from_str::<serde_json::Value>(&op.payload_json)
                    && let Some(hash) = val.get("blob_hash").and_then(|v| v.as_str())
                    && self.upload_blob_if_missing(hash, db.blobs()).await?
                {
                    uploaded_blobs += 1;
                }
            }

            let last_hlc = pending.last().map(|o| o.hlc.as_str()).unwrap_or("0");
            let obj_key = format!("{}oplog/{}.enc", self.prefix, last_hlc);
            let plaintext = serde_json::to_vec(&pending)?;
            let encrypted = encrypt_envelope(&self.key, &plaintext, obj_key.as_bytes())?;
            self.client.put_object(&obj_key, encrypted).await?;

            let hlcs: Vec<String> = pending.into_iter().map(|o| o.hlc).collect();
            db.mark_ops_synced(&hlcs)?;
        }

        // Pull snapshot on first sync (when cursor is absent), then incremental oplog shards
        let cursor = db.get_sync_meta("s3_oplog_cursor")?.unwrap_or_default();
        let mut pulled_ops = 0usize;
        if cursor.is_empty() {
            let snap_key = format!("{}snapshots/latest.enc", self.prefix);
            if let Some(enc) = self.client.get_object(&snap_key).await? {
                let plain = decrypt_envelope(&self.key, &enc, snap_key.as_bytes())?;
                let ops: Vec<SyncOp> = serde_json::from_slice(&plain)?;
                pulled_ops += db.apply_remote_ops(&ops)?;
            }
        }

        let oplog_prefix = format!("{}oplog/", self.prefix);
        let mut keys = self.client.list_keys(&oplog_prefix).await?;
        keys.sort();
        let mut new_cursor = cursor.clone();
        for key in keys {
            if key <= cursor {
                continue;
            }
            if let Some(enc) = self.client.get_object(&key).await? {
                let plain = decrypt_envelope(&self.key, &enc, key.as_bytes())?;
                let ops: Vec<SyncOp> = serde_json::from_slice(&plain)?;
                pulled_ops += db.apply_remote_ops(&ops)?;
                new_cursor = key;
            }
        }
        if new_cursor != cursor {
            db.set_sync_meta("s3_oplog_cursor", &new_cursor)?;
        }

        // Weekly encrypted snapshot compaction
        let compacted_snapshot = self.compact_snapshot_if_due(db).await?;

        Ok(S3SyncSummary {
            pushed_ops,
            pulled_ops,
            uploaded_blobs,
            compacted_snapshot,
        })
    }

    pub async fn upload_blob_if_missing(&self, hash: &str, blobs: &BlobStore) -> Result<bool> {
        if !blobs.exists(hash) {
            return Ok(false);
        }
        let key = format!("{}blobs/{hash}.enc", self.prefix);
        if self.client.head_object(&key).await.unwrap_or(false) {
            return Ok(false);
        }
        let raw = blobs.get_bytes(hash)?;
        let enc = encrypt_envelope(&self.key, &raw, key.as_bytes())?;
        self.client.put_object(&key, enc).await?;
        Ok(true)
    }

    /// Lazy on-demand blob download (e.g. when viewing a synced image in Split Inspector).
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

    async fn compact_snapshot_if_due(&self, db: &StateDb) -> Result<bool> {
        let now_ms = current_unix_ms();
        let last_ms: u64 = db
            .get_sync_meta("s3_last_snapshot_ms")?
            .and_then(|s| s.parse().ok())
            .unwrap_or(0);
        if now_ms.saturating_sub(last_ms) < WEEKLY_COMPACTION_MS {
            return Ok(false);
        }
        let ops = db.export_snapshot_ops()?;
        let snap_key = format!("{}snapshots/latest.enc", self.prefix);
        let plain = serde_json::to_vec(&ops)?;
        let enc = encrypt_envelope(&self.key, &plain, snap_key.as_bytes())?;
        self.client.put_object(&snap_key, enc).await?;
        db.set_sync_meta("s3_last_snapshot_ms", &now_ms.to_string())?;
        Ok(true)
    }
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
        out.push(after[..e].to_string());
        rest = &after[e + close.len()..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_s3_list_xml_keys() {
        let xml = "<ListBucketResult><Contents><Key>beck/oplog/001.enc</Key></Contents><Contents><Key>beck/oplog/002.enc</Key></Contents></ListBucketResult>";
        assert_eq!(
            extract_xml_tag_values(xml, "Key"),
            vec!["beck/oplog/001.enc", "beck/oplog/002.enc"]
        );
    }
}
