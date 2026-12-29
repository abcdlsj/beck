use crate::state::BeckDaemon;
use beck_core::config::{AiConfig, BeckConfig, ClipboardConfig, GeneralConfig, QuicklinkDef};
use beck_core::paths::BeckPaths;
use id_client::{AccountStatus, IdManager, ManagerConfig, PendingDeviceFlow, SyncAdapter};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, RwLock, Weak};
use std::time::{SystemTime, UNIX_EPOCH};
use tauri::{Emitter, State};
use tracing::{info, warn};
use url::Url;

pub const BECK_SCHEME: &str = "beck";
pub const BECK_APP_ID: &str = "beck";
pub const ACCOUNT_STATUS_EVENT: &str = "beck://account-status";
pub const ACCOUNT_SYNC_APPLIED_EVENT: &str = "beck://account-sync-applied";

const MAX_TOMBSTONES: usize = 64;
const MAX_SYNC_FILE_BYTES: u64 = 512 * 1024;
const POST_ACCOUNT_SYNC_COOLDOWN_MS: u64 = 3_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PortableConfigSection {
    pub general: GeneralConfig,
    pub clipboard: ClipboardConfig,
    pub ai: AiConfig,
    pub quicklinks: Vec<QuicklinkDef>,
}

impl Default for PortableConfigSection {
    fn default() -> Self {
        let cfg = BeckConfig::default();
        Self {
            general: cfg.general,
            clipboard: cfg.clipboard,
            ai: cfg.ai,
            quicklinks: cfg.quicklinks,
        }
    }
}

impl PartialEq for PortableConfigSection {
    fn eq(&self, other: &Self) -> bool {
        serde_json::to_value(self).ok() == serde_json::to_value(other).ok()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncedWorkspaceFile {
    pub rel_path: String,
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub executable: bool,
    #[serde(default)]
    pub updated_at: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub removed_at: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BeckSyncPayload {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config: Option<PortableConfigSection>,
    #[serde(default)]
    pub config_updated_at: i64,
    #[serde(default)]
    pub files: Vec<SyncedWorkspaceFile>,
}

pub struct BeckSyncAdapter {
    config_dir: PathBuf,
    mirror_path: PathBuf,
    state: Mutex<BeckSyncPayload>,
    on_applied: Mutex<Option<Arc<dyn Fn(bool) + Send + Sync>>>,
}

impl BeckSyncAdapter {
    pub fn new(config_dir: PathBuf, mirror_path: PathBuf) -> Self {
        let initial = load_sync_payload(&mirror_path).unwrap_or_default();
        Self {
            config_dir,
            mirror_path,
            state: Mutex::new(initial),
            on_applied: Mutex::new(None),
        }
    }

    pub fn set_on_applied(&self, cb: Arc<dyn Fn(bool) + Send + Sync>) {
        if let Ok(mut guard) = self.on_applied.lock() {
            *guard = Some(cb);
        }
    }

    pub fn refresh_from_disk(&self) -> Result<bool, String> {
        let mut guard = self
            .state
            .lock()
            .map_err(|_| "beck sync state lock poisoned".to_string())?;
        let mut next = guard.clone();
        let now = now_millis();

        if let Some(disk_cfg) = read_portable_config_file(&self.config_dir.join("config.toml")) {
            if next.config.as_ref() != Some(&disk_cfg) {
                next.config = Some(disk_cfg);
                next.config_updated_at = now.max(next.config_updated_at.saturating_add(1));
            }
        }

        let disk_files = scan_workspace_files(&self.config_dir);
        let mut by_path: BTreeMap<String, SyncedWorkspaceFile> = next
            .files
            .iter()
            .filter_map(|item| {
                normalize_workspace_rel_path(&item.rel_path).map(|rel| {
                    let mut normalized = item.clone();
                    normalized.rel_path = rel.clone();
                    (rel, normalized)
                })
            })
            .collect();

        for (rel, (content, executable)) in &disk_files {
            match by_path.get_mut(rel) {
                Some(existing)
                    if existing.removed_at.is_none()
                        && existing.content == *content
                        && existing.executable == *executable => {}
                Some(existing) => {
                    let ts = now.max(item_timestamp(existing).saturating_add(1));
                    existing.content = content.clone();
                    existing.executable = *executable;
                    existing.updated_at = ts;
                    existing.removed_at = None;
                }
                None => {
                    by_path.insert(
                        rel.clone(),
                        SyncedWorkspaceFile {
                            rel_path: rel.clone(),
                            content: content.clone(),
                            executable: *executable,
                            updated_at: now,
                            removed_at: None,
                        },
                    );
                }
            }
        }

        for (rel, existing) in by_path.iter_mut() {
            if existing.removed_at.is_none() && !disk_files.contains_key(rel) {
                let ts = now.max(existing.updated_at.saturating_add(1));
                existing.content.clear();
                existing.executable = false;
                existing.updated_at = ts;
                existing.removed_at = Some(ts);
            }
        }

        next.files = prune_workspace_files(by_path.into_values().collect());
        if *guard == next {
            return Ok(false);
        }

        *guard = next.clone();
        drop(guard);
        persist_sync_payload(&self.mirror_path, &next).map_err(|e| e.to_string())?;
        Ok(true)
    }

    fn apply_remote_payload(&self, remote: &BeckSyncPayload) -> Result<bool, String> {
        let _ = self.refresh_from_disk();

        let mut guard = self
            .state
            .lock()
            .map_err(|_| "beck sync state lock poisoned".to_string())?;
        let merged = merge_sync_payloads(&guard, remote);
        let config_changed = merged.config != guard.config && merged.config.is_some();
        let disk_changes = apply_workspace_changes_to_disk(&self.config_dir, &guard, &merged)?;

        if merged != *guard {
            *guard = merged.clone();
            persist_sync_payload(&self.mirror_path, &merged).map_err(|e| e.to_string())?;
        }
        drop(guard);

        Ok(config_changed || disk_changes)
    }
}

impl SyncAdapter for BeckSyncAdapter {
    fn export_local(&self, _include_secrets: bool) -> id_client::Result<serde_json::Value> {
        let _ = self.refresh_from_disk();
        let snap = self
            .state
            .lock()
            .map_err(|_| id_client::IdError::Storage("beck sync state lock poisoned".into()))?
            .clone();
        Ok(serde_json::to_value(snap)?)
    }

    fn merge(
        &self,
        local: &serde_json::Value,
        remote: &serde_json::Value,
        _include_secrets: bool,
    ) -> id_client::Result<serde_json::Value> {
        let local_doc: BeckSyncPayload = if local.is_null() {
            BeckSyncPayload::default()
        } else {
            serde_json::from_value(local.clone())?
        };
        let remote_doc: BeckSyncPayload = if remote.is_null() {
            BeckSyncPayload::default()
        } else {
            serde_json::from_value(remote.clone())?
        };
        let merged = merge_sync_payloads(&local_doc, &remote_doc);
        Ok(serde_json::to_value(merged)?)
    }

    fn apply_remote(
        &self,
        payload: &serde_json::Value,
        _include_secrets: bool,
    ) -> id_client::Result<()> {
        if payload.is_null() {
            return Ok(());
        }
        let remote: BeckSyncPayload = serde_json::from_value(payload.clone())?;

        let workspace_changed = self
            .apply_remote_payload(&remote)
            .map_err(id_client::IdError::Storage)?;

        if let Ok(cb_guard) = self.on_applied.lock() {
            if let Some(cb) = cb_guard.as_ref() {
                cb(workspace_changed);
            }
        }
        Ok(())
    }
}

pub struct BeckAccount {
    pub manager: Arc<IdManager>,
    pub adapter: Arc<BeckSyncAdapter>,
    daemon: RwLock<Option<Weak<BeckDaemon>>>,
}

impl BeckAccount {
    pub fn init(paths: &BeckPaths) -> Result<Arc<Self>, String> {
        let id_dir = paths.state_dir.join("id");
        let adapter = Arc::new(BeckSyncAdapter::new(
            paths.config_dir.clone(),
            id_dir.join("beck-sync-state.json"),
        ));

        let config = ManagerConfig::new(BECK_APP_ID, "Beck", id_dir);
        let manager = IdManager::new(config, adapter.clone()).map_err(|e| e.to_string())?;
        let account = Arc::new(Self {
            manager,
            adapter: adapter.clone(),
            daemon: RwLock::new(None),
        });

        let weak_acct = Arc::downgrade(&account);
        adapter.set_on_applied(Arc::new(move |workspace_changed| {
            if let Some(acct) = weak_acct.upgrade() {
                acct.handle_remote_applied(workspace_changed);
            }
        }));

        let weak_acct_status = Arc::downgrade(&account);
        account
            .manager
            .add_status_listener(Arc::new(move |status| {
                if let Some(acct) = weak_acct_status.upgrade() {
                    acct.emit_status(status);
                }
            }));

        Ok(account)
    }

    pub fn bind_daemon(&self, daemon: &Arc<BeckDaemon>) {
        *self.daemon.write().expect("account daemon lock poisoned") = Some(Arc::downgrade(daemon));
    }

    pub fn notify_local_change_if_configured(&self) {
        let status = self.manager.status();
        if !status.configured || !status.signed_in || !status.vault_unlocked || status.sync_paused {
            return;
        }
        if let Ok(changed) = self.adapter.refresh_from_disk() {
            if changed {
                self.manager.notify_local_change();
            }
        }
    }

    pub fn handle_deep_link(&self, raw_url: &str) -> Result<Option<AccountStatus>, String> {
        let trimmed = raw_url.trim();
        let lower = trimmed.to_ascii_lowercase();
        if !lower.starts_with(&format!("{BECK_SCHEME}://")) {
            return Ok(None);
        }
        let status = self
            .manager
            .handle_deep_link(trimmed, BECK_SCHEME)
            .map_err(|e| e.to_string())?;
        Ok(Some(status))
    }

    pub fn status(&self) -> AccountStatus {
        self.manager.status()
    }

    fn emit_status(&self, status: AccountStatus) {
        if let Ok(guard) = self.daemon.read() {
            if let Some(weak) = guard.as_ref() {
                if let Some(daemon) = weak.upgrade() {
                    if let Some(handle) = daemon.app_handle_clone() {
                        let _ = handle.emit(ACCOUNT_STATUS_EVENT, status);
                    }
                }
            }
        }
    }

    fn handle_remote_applied(&self, workspace_changed: bool) {
        if let Ok(guard) = self.daemon.read() {
            if let Some(weak) = guard.as_ref() {
                if let Some(daemon) = weak.upgrade() {
                    if workspace_changed {
                        daemon.suppress_config_watcher(POST_ACCOUNT_SYNC_COOLDOWN_MS);
                        if let Err(err) = daemon.reload_workspace_config() {
                            warn!("failed reloading workspace config after account sync: {err}");
                        }
                    }
                    if let Some(handle) = daemon.app_handle_clone() {
                        if workspace_changed {
                            let _ = handle.emit("beck:catalog-updated", ());
                        }
                        let _ = handle.emit(ACCOUNT_SYNC_APPLIED_EVENT, workspace_changed);
                    }
                }
            }
        }
    }
}

fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn read_portable_config_file(config_path: &Path) -> Option<PortableConfigSection> {
    let cfg = match fs::read_to_string(config_path) {
        Ok(raw) => toml::from_str::<BeckConfig>(&raw).ok()?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => BeckConfig::default(),
        Err(_) => return None,
    };
    Some(PortableConfigSection {
        general: cfg.general,
        clipboard: cfg.clipboard,
        ai: cfg.ai,
        quicklinks: cfg.quicklinks,
    })
}

fn write_portable_config_preserving_sync(
    config_path: &Path,
    portable: &PortableConfigSection,
) -> Result<(), String> {
    // Preserve machine-local Git/S3 `[sync]` section in `config.toml`; never touch `local.toml`.
    let existing_sync = match fs::read_to_string(config_path) {
        Ok(raw) => toml::from_str::<BeckConfig>(&raw)
            .map(|c| c.sync)
            .unwrap_or_default(),
        Err(_) => Default::default(),
    };
    let next = BeckConfig {
        general: portable.general.clone(),
        clipboard: portable.clipboard.clone(),
        ai: portable.ai.clone(),
        quicklinks: portable.quicklinks.clone(),
        sync: existing_sync,
    };
    next.save(config_path).map_err(|e| e.to_string())
}

pub fn normalize_workspace_rel_path(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
        || trimmed.contains(':')
    {
        return None;
    }
    let parts: Vec<&str> = trimmed.split('/').collect();
    if parts.len() < 2 {
        return None;
    }
    let root = parts[0];
    if !matches!(root, "snippets" | "prompts" | "scripts") {
        return None;
    }
    for seg in &parts[1..] {
        if seg.is_empty() || *seg == "." || *seg == ".." || seg.starts_with('.') {
            return None;
        }
        if *seg == "__pycache__" {
            return None;
        }
    }
    Some(parts.join("/"))
}

fn is_executable_file(path: &Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path)
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        let _ = path;
        false
    }
}

fn scan_workspace_files(config_dir: &Path) -> BTreeMap<String, (String, bool)> {
    let mut out = BTreeMap::new();
    for root_name in ["snippets", "prompts", "scripts"] {
        let root_dir = config_dir.join(root_name);
        if !root_dir.is_dir() {
            continue;
        }
        collect_dir_files(&root_dir, root_name, &mut out);
    }
    out
}

fn collect_dir_files(dir: &Path, prefix: &str, out: &mut BTreeMap<String, (String, bool)>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if name.starts_with('.') || name == "__pycache__" || name.ends_with(".tmp") {
            continue;
        }
        let rel = format!("{prefix}/{name}");
        if meta.is_dir() {
            collect_dir_files(&path, &rel, out);
        } else if meta.is_file() && meta.len() <= MAX_SYNC_FILE_BYTES {
            let Some(norm) = normalize_workspace_rel_path(&rel) else {
                continue;
            };
            if let Ok(content) = fs::read_to_string(&path) {
                let executable = norm.starts_with("scripts/") && is_executable_file(&path);
                out.insert(norm, (content, executable));
            }
        }
    }
}

fn item_timestamp(item: &SyncedWorkspaceFile) -> i64 {
    item.updated_at.max(item.removed_at.unwrap_or(0))
}

fn prune_workspace_files(items: Vec<SyncedWorkspaceFile>) -> Vec<SyncedWorkspaceFile> {
    let mut active = Vec::new();
    let mut tombstones = Vec::new();
    for item in items {
        if item.removed_at.is_some() {
            tombstones.push(item);
        } else {
            active.push(item);
        }
    }
    active.sort_by(|a, b| a.rel_path.cmp(&b.rel_path));
    tombstones.sort_by(|a, b| {
        item_timestamp(b)
            .cmp(&item_timestamp(a))
            .then_with(|| a.rel_path.cmp(&b.rel_path))
    });
    tombstones.truncate(MAX_TOMBSTONES);
    active.extend(tombstones);
    active
}

pub fn merge_sync_payloads(local: &BeckSyncPayload, remote: &BeckSyncPayload) -> BeckSyncPayload {
    let (config, config_updated_at) = match (&local.config, &remote.config) {
        (None, None) => (None, 0),
        (Some(lc), None) => (Some(lc.clone()), local.config_updated_at),
        (None, Some(rc)) => (Some(rc.clone()), remote.config_updated_at),
        (Some(lc), Some(rc)) => {
            if remote.config_updated_at > local.config_updated_at {
                (Some(rc.clone()), remote.config_updated_at)
            } else if local.config_updated_at > remote.config_updated_at {
                (Some(lc.clone()), local.config_updated_at)
            } else {
                // Equal timestamp deterministic tie-break guarantees commutativity.
                let l_json = serde_json::to_string(lc).unwrap_or_default();
                let r_json = serde_json::to_string(rc).unwrap_or_default();
                if r_json > l_json {
                    (Some(rc.clone()), remote.config_updated_at)
                } else {
                    (Some(lc.clone()), local.config_updated_at)
                }
            }
        }
    };

    let mut by_path: BTreeMap<String, SyncedWorkspaceFile> = BTreeMap::new();
    for item in local.files.iter().chain(remote.files.iter()) {
        let Some(rel) = normalize_workspace_rel_path(&item.rel_path) else {
            continue;
        };
        let mut candidate = item.clone();
        candidate.rel_path = rel.clone();
        match by_path.get(&rel) {
            None => {
                by_path.insert(rel, candidate);
            }
            Some(existing) => {
                let cand_ts = item_timestamp(&candidate);
                let ex_ts = item_timestamp(existing);
                let replace = if cand_ts != ex_ts {
                    cand_ts > ex_ts
                } else {
                    match (existing.removed_at.is_some(), candidate.removed_at.is_some()) {
                        (false, true) => true,
                        (true, false) => false,
                        _ => (candidate.content.as_str(), candidate.executable)
                            > (existing.content.as_str(), existing.executable),
                    }
                };
                if replace {
                    by_path.insert(rel, candidate);
                }
            }
        }
    }

    BeckSyncPayload {
        config,
        config_updated_at,
        files: prune_workspace_files(by_path.into_values().collect()),
    }
}

fn apply_workspace_changes_to_disk(
    config_dir: &Path,
    previous: &BeckSyncPayload,
    merged: &BeckSyncPayload,
) -> Result<bool, String> {
    let mut changed = false;

    if let Some(ref cfg) = merged.config {
        let cfg_path = config_dir.join("config.toml");
        let disk_cfg = read_portable_config_file(&cfg_path);
        if disk_cfg.as_ref() != Some(cfg) {
            write_portable_config_preserving_sync(&cfg_path, cfg)?;
            changed = true;
        }
    }

    let prev_map: BTreeMap<&str, &SyncedWorkspaceFile> = previous
        .files
        .iter()
        .map(|f| (f.rel_path.as_str(), f))
        .collect();

    for file in &merged.files {
        let Some(rel) = normalize_workspace_rel_path(&file.rel_path) else {
            continue;
        };
        let target = config_dir.join(&rel);
        if file.removed_at.is_some() {
            if target.exists() {
                fs::remove_file(&target)
                    .map_err(|e| format!("failed removing synced file {}: {e}", target.display()))?;
                changed = true;
            }
            continue;
        }

        let prev_same = prev_map
            .get(rel.as_str())
            .map(|p| {
                p.removed_at.is_none()
                    && p.content == file.content
                    && p.executable == file.executable
            })
            .unwrap_or(false);
        let disk_matches = if target.is_file() {
            fs::read_to_string(&target).ok().as_deref() == Some(file.content.as_str())
                && (!rel.starts_with("scripts/")
                    || is_executable_file(&target) == file.executable)
        } else {
            false
        };
        if prev_same && disk_matches {
            continue;
        }
        if !disk_matches {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("failed creating dir {}: {e}", parent.display()))?;
            }
            let tmp = target.with_extension("becktmp");
            fs::write(&tmp, file.content.as_bytes())
                .map_err(|e| format!("failed writing {}: {e}", target.display()))?;
            fs::rename(&tmp, &target)
                .map_err(|e| format!("failed renaming {}: {e}", target.display()))?;
            #[cfg(unix)]
            if rel.starts_with("scripts/") {
                use std::os::unix::fs::PermissionsExt;
                let mode = if file.executable { 0o755 } else { 0o644 };
                let _ = fs::set_permissions(&target, fs::Permissions::from_mode(mode));
            }
            changed = true;
        }
    }

    Ok(changed)
}

fn load_sync_payload(path: &Path) -> std::io::Result<BeckSyncPayload> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BeckSyncPayload::default()),
        Err(e) => Err(e),
    }
}

fn persist_sync_payload(path: &Path, payload: &BeckSyncPayload) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    let data = serde_json::to_vec_pretty(payload)
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::Other, e))?;
    fs::write(&tmp, data)?;
    fs::rename(&tmp, path)?;
    Ok(())
}

fn open_http_url_in_browser(raw_url: &str) -> id_client::Result<()> {
    let parsed = Url::parse(raw_url)
        .map_err(|e| id_client::IdError::OAuth(format!("invalid authorize url: {e}")))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(id_client::IdError::OAuth(
            "authorize url must use http or https".into(),
        ));
    }
    let url_str = parsed.to_string();

    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("/usr/bin/open")
            .arg(&url_str)
            .spawn()
            .map_err(|e| id_client::IdError::Transport(format!("open browser failed: {e}")))?;
    }
    #[cfg(target_os = "windows")]
    {
        std::process::Command::new("cmd")
            .args(["/C", "start", "", &url_str])
            .spawn()
            .map_err(|e| id_client::IdError::Transport(format!("open browser failed: {e}")))?;
    }
    #[cfg(target_os = "linux")]
    {
        std::process::Command::new("xdg-open")
            .arg(&url_str)
            .spawn()
            .map_err(|e| id_client::IdError::Transport(format!("open browser failed: {e}")))?;
    }
    Ok(())
}

/// Best-effort user-scoped URL scheme registration on Windows (`HKCU\Software\Classes\beck`).
pub fn ensure_windows_url_scheme_registered() {
    id_client::register_windows_url_scheme(BECK_SCHEME, "Beck Account Protocol");
}

pub fn process_startup_deep_links(account: &BeckAccount, args: impl IntoIterator<Item = String>) {
    for arg in args {
        match account.handle_deep_link(&arg) {
            Ok(Some(_)) => {
                info!(url = %arg, "processed startup beck:// deep link");
            }
            Ok(None) => {}
            Err(err) => {
                warn!(url = %arg, error = %err, "failed to handle startup beck:// deep link");
            }
        }
    }
}

pub fn handle_app_deep_links(daemon: &BeckDaemon, urls: &[Url]) {
    for url in urls {
        if url.scheme().eq_ignore_ascii_case(BECK_SCHEME) {
            match daemon.account.handle_deep_link(url.as_str()) {
                Ok(Some(_)) => {
                    info!(url = %url, "processed beck:// deep link");
                }
                Ok(None) => {}
                Err(err) => {
                    warn!(url = %url, error = %err, "failed to handle beck:// deep link");
                }
            }
        }
    }
}

#[tauri::command]
pub async fn account_get_status(daemon: State<'_, Arc<BeckDaemon>>) -> Result<AccountStatus, String> {
    Ok(daemon.account.status())
}

#[tauri::command]
pub async fn account_connect_server(
    daemon: State<'_, Arc<BeckDaemon>>,
    server_url: String,
) -> Result<AccountStatus, String> {
    let mgr = Arc::clone(&daemon.account.manager);
    tauri::async_runtime::spawn_blocking(move || mgr.connect_server(&server_url))
        .await
        .map_err(|e| format!("task join failed: {e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn account_disconnect_server(
    daemon: State<'_, Arc<BeckDaemon>>,
) -> Result<AccountStatus, String> {
    let mgr = Arc::clone(&daemon.account.manager);
    tauri::async_runtime::spawn_blocking(move || mgr.disconnect_server())
        .await
        .map_err(|e| format!("task join failed: {e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn account_sign_out(daemon: State<'_, Arc<BeckDaemon>>) -> Result<AccountStatus, String> {
    let mgr = Arc::clone(&daemon.account.manager);
    tauri::async_runtime::spawn_blocking(move || mgr.sign_out())
        .await
        .map_err(|e| format!("task join failed: {e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn account_start_browser_sign_in(
    daemon: State<'_, Arc<BeckDaemon>>,
) -> Result<String, String> {
    let mgr = Arc::clone(&daemon.account.manager);
    tauri::async_runtime::spawn_blocking(move || {
        mgr.start_browser_sign_in(|url| open_http_url_in_browser(url))
    })
    .await
    .map_err(|e| format!("task join failed: {e}"))?
    .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn account_start_device_sign_in(
    daemon: State<'_, Arc<BeckDaemon>>,
) -> Result<PendingDeviceFlow, String> {
    let mgr = Arc::clone(&daemon.account.manager);
    tauri::async_runtime::spawn_blocking(move || mgr.start_device_sign_in())
        .await
        .map_err(|e| format!("task join failed: {e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn account_cancel_device_sign_in(
    daemon: State<'_, Arc<BeckDaemon>>,
) -> Result<AccountStatus, String> {
    daemon
        .account
        .manager
        .cancel_device_sign_in()
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn account_login_with_recovery_key(
    daemon: State<'_, Arc<BeckDaemon>>,
    handle: String,
    recovery_key: String,
) -> Result<AccountStatus, String> {
    let mgr = Arc::clone(&daemon.account.manager);
    tauri::async_runtime::spawn_blocking(move || mgr.login_with_recovery_key(&handle, &recovery_key))
        .await
        .map_err(|e| format!("task join failed: {e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn account_unlock_with_recovery_key(
    daemon: State<'_, Arc<BeckDaemon>>,
    recovery_key: String,
) -> Result<AccountStatus, String> {
    let mgr = Arc::clone(&daemon.account.manager);
    tauri::async_runtime::spawn_blocking(move || mgr.unlock_vault_with_recovery_key(&recovery_key))
        .await
        .map_err(|e| format!("task join failed: {e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn account_refresh_status(
    daemon: State<'_, Arc<BeckDaemon>>,
) -> Result<AccountStatus, String> {
    let mgr = Arc::clone(&daemon.account.manager);
    tauri::async_runtime::spawn_blocking(move || mgr.refresh_status())
        .await
        .map_err(|e| format!("task join failed: {e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn account_revoke_session(
    daemon: State<'_, Arc<BeckDaemon>>,
    session_id: String,
) -> Result<AccountStatus, String> {
    let mgr = Arc::clone(&daemon.account.manager);
    tauri::async_runtime::spawn_blocking(move || mgr.revoke_session(&session_id))
        .await
        .map_err(|e| format!("task join failed: {e}"))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn account_set_sync_paused(
    daemon: State<'_, Arc<BeckDaemon>>,
    paused: bool,
) -> Result<AccountStatus, String> {
    daemon
        .account
        .manager
        .set_sync_paused(paused)
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn account_sync_now(daemon: State<'_, Arc<BeckDaemon>>) -> Result<AccountStatus, String> {
    let _ = daemon.account.adapter.refresh_from_disk();
    let mgr = Arc::clone(&daemon.account.manager);
    tauri::async_runtime::spawn_blocking(move || mgr.sync_now())
        .await
        .map_err(|e| format!("task join failed: {e}"))?
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_paths(label: &str) -> (PathBuf, BeckPaths) {
        let root = std::env::temp_dir().join(format!(
            "beck-account-test-{}-{}-{}",
            label,
            std::process::id(),
            now_millis()
        ));
        let _ = fs::remove_dir_all(&root);
        let paths = BeckPaths::from_roots(
            root.join("config"),
            root.join("state"),
            root.join("cache"),
        );
        paths.ensure_dirs().unwrap();
        (root, paths)
    }

    #[test]
    fn pure_local_default_never_reads_network_and_excludes_local_toml_and_state_db() {
        let (root, paths) = temp_test_paths("pure-local");

        // Write machine-local override and state DB sentinel files that MUST NOT sync.
        fs::write(
            paths.config_file(),
            r#"
[general]
language = "zh"
theme = "dark"
"#,
        )
        .unwrap();
        fs::write(
            paths.local_config_file(),
            r#"
[general]
language = "en"
hotkey = "Command+Space"
"#,
        )
        .unwrap();
        fs::write(paths.state_db(), b"sqlite-local-only").unwrap();
        fs::write(paths.blobs_dir().join("clip.bin"), b"binary-clip").unwrap();
        fs::write(
            paths.snippets_dir().join("sig.md"),
            "---\nkeyword: ;sig\ntitle: Signature\n---\nBest,\nBeck",
        )
        .unwrap();
        fs::write(
            paths.scripts_dir().join("hello.sh"),
            "#!/bin/sh\necho hi\n",
        )
        .unwrap();

        let account = BeckAccount::init(&paths).unwrap();
        let status = account.status();
        assert!(!status.configured);
        assert_eq!(status.app_id, "beck");
        assert_eq!(status.namespace, "default");
        assert!(!status.signed_in);
        assert!(!status.vault_unlocked);

        let payload_val = account.adapter.export_local(false).unwrap();
        let payload: BeckSyncPayload = serde_json::from_value(payload_val).unwrap();
        // Read strictly from `config.toml` ("zh"), ignoring `local.toml` ("en").
        assert_eq!(payload.config.as_ref().unwrap().general.language, "zh");
        assert_eq!(payload.config.as_ref().unwrap().general.hotkey, "Option+Space");

        let rels: Vec<&str> = payload.files.iter().map(|f| f.rel_path.as_str()).collect();
        assert!(rels.contains(&"snippets/sig.md"));
        assert!(rels.contains(&"scripts/hello.sh"));
        assert!(!rels.iter().any(|r| r.contains("local.toml")));
        assert!(!rels.iter().any(|r| r.contains("state.db")));
        assert!(!rels.iter().any(|r| r.contains("blobs")));

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn remote_apply_preserves_local_toml_and_sync_section_and_blocks_path_traversal() {
        let (root, paths) = temp_test_paths("apply-remote");
        fs::write(
            paths.config_file(),
            r#"
[general]
language = "en"

[sync]
mode = "git"
"#,
        )
        .unwrap();
        fs::write(paths.local_config_file(), "[general]\nhotkey = \"Command+K\"\n").unwrap();

        let adapter = BeckSyncAdapter::new(
            paths.config_dir.clone(),
            paths.state_dir.join("id").join("beck-sync-state.json"),
        );

        let mut remote_cfg = PortableConfigSection::default();
        remote_cfg.general.language = "zh".into();
        let remote = BeckSyncPayload {
            config: Some(remote_cfg),
            config_updated_at: i64::MAX / 2,
            files: vec![
                SyncedWorkspaceFile {
                    rel_path: "../outside.txt".into(),
                    content: "evil".into(),
                    executable: false,
                    updated_at: 9_999,
                    removed_at: None,
                },
                SyncedWorkspaceFile {
                    rel_path: "state.db".into(),
                    content: "evil-db".into(),
                    executable: false,
                    updated_at: 9_999,
                    removed_at: None,
                },
                SyncedWorkspaceFile {
                    rel_path: "prompts/review.md".into(),
                    content: "# Review\nCheck diff.\n".into(),
                    executable: false,
                    updated_at: 9_999,
                    removed_at: None,
                },
            ],
        };

        adapter
            .apply_remote(&serde_json::to_value(&remote).unwrap(), false)
            .unwrap();

        // Path traversal and non-workspace targets are blocked.
        assert!(!root.join("outside.txt").exists());
        assert!(!paths.config_dir.join("state.db").exists());
        // Portable prompt file written cleanly.
        assert_eq!(
            fs::read_to_string(paths.prompts_dir().join("review.md")).unwrap(),
            "# Review\nCheck diff.\n"
        );
        // `local.toml` untouched, `config.toml` keeps `[sync] mode = "git"`.
        assert_eq!(
            fs::read_to_string(paths.local_config_file()).unwrap(),
            "[general]\nhotkey = \"Command+K\"\n"
        );
        let disk_cfg: BeckConfig =
            toml::from_str(&fs::read_to_string(paths.config_file()).unwrap()).unwrap();
        assert_eq!(disk_cfg.general.language, "zh");
        assert_eq!(disk_cfg.sync.mode, beck_core::config::SyncMode::Git);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn merge_payloads_is_commutative_and_preserves_tombstones() {
        let a = BeckSyncPayload {
            config: Some(PortableConfigSection {
                general: GeneralConfig {
                    language: "en".into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
            config_updated_at: 100,
            files: vec![
                SyncedWorkspaceFile {
                    rel_path: "snippets/a.md".into(),
                    content: "old".into(),
                    executable: false,
                    updated_at: 100,
                    removed_at: None,
                },
                SyncedWorkspaceFile {
                    rel_path: "prompts/p.md".into(),
                    content: "keep".into(),
                    executable: false,
                    updated_at: 300,
                    removed_at: None,
                },
            ],
        };
        let b = BeckSyncPayload {
            config: Some(PortableConfigSection {
                general: GeneralConfig {
                    language: "zh".into(),
                    ..Default::default()
                },
                ..Default::default()
            }),
            config_updated_at: 200,
            files: vec![
                SyncedWorkspaceFile {
                    rel_path: "snippets/a.md".into(),
                    content: String::new(),
                    executable: false,
                    updated_at: 250,
                    removed_at: Some(250),
                },
                SyncedWorkspaceFile {
                    rel_path: "prompts/p.md".into(),
                    content: "stale".into(),
                    executable: false,
                    updated_at: 150,
                    removed_at: None,
                },
            ],
        };

        let ab = merge_sync_payloads(&a, &b);
        let ba = merge_sync_payloads(&b, &a);
        assert_eq!(ab, ba);
        assert_eq!(ab.config.unwrap().general.language, "zh");
        let snip = ab.files.iter().find(|f| f.rel_path == "snippets/a.md").unwrap();
        assert_eq!(snip.removed_at, Some(250));
        let prompt = ab.files.iter().find(|f| f.rel_path == "prompts/p.md").unwrap();
        assert_eq!(prompt.content, "keep");
    }

    #[test]
    fn deep_link_parser_validates_beck_scheme_and_origin() {
        assert_eq!(
            id_client::parse_connect_deep_link(
                "beck://account/connect?server=https://example.com:8443/prefix/",
                BECK_SCHEME
            )
            .unwrap(),
            "https://example.com:8443/prefix"
        );
        assert!(
            id_client::parse_connect_deep_link(
                "zoet://account/connect?server=https://example.com",
                BECK_SCHEME
            )
            .is_err()
        );
    }
}
