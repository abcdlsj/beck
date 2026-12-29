use anyhow::Result;
use base64::Engine as _;
use beck_core::blobs::BlobStore;
use beck_core::calc::{CalcResult, ExchangeRates, evaluate_inline};
use beck_core::catalog::{CatalogEntry, CatalogKind, CatalogPayload, ProjectedItem, SecondaryAction};
use beck_core::color::{ParsedColor, parse_color};
use beck_core::config::{
    ConfigWatcher, LoadedWorkspaceConfig, PromptDef, PromptInputSource, PromptOutputMode,
    ScriptMode, SyncMode,
};
use beck_core::db::{
    ClipboardEntry, ClipboardKind, StateDb, UsageEventInput, UsageStatsReport, format_bytes,
};
use beck_core::debounce::wait_debounced_after_trigger;
use beck_core::paths::BeckPaths;
use beck_core::pinyin::{SearchIndexText, ShuangpinScheme};
use beck_core::platform_api::{
    AppInfo, HarvestedContext, PlatformApi, PortProcessInfo, RunningProcessInfo,
};
use beck_core::runner::{ScriptListItem, StreamEvent, StreamRunner};
use beck_core::search::SearchEngine;
use beck_core::template::{extract_arg_slots, render_template};
use beck_platform::MacPlatform;
use beck_platform::apps::AppDirectoryWatcher;
use beck_platform::clipboard::{CapturedClipboard, ClipboardMonitor};
use beck_platform::event_tap::{EventTapState, GlobalEventTap};
use beck_sync::crypto::{KEY_LEN, create_kdf_metadata, derive_and_verify_key};
use beck_sync::git_sync::{GitSyncDebouncer, GitSyncOutcome};
use beck_sync::s3_sync::{S3Client, S3Credentials, S3SyncEngine};
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc;

const PORT_SCAN_CACHE_TTL: std::time::Duration = std::time::Duration::from_millis(750);
const PROCESS_SCAN_CACHE_TTL: std::time::Duration = std::time::Duration::from_millis(1500);
const POST_SYNC_WATCHER_COOLDOWN_MS: u64 = 2000;

struct ConfigWatcherSuppressor {
    active_syncs: std::sync::atomic::AtomicUsize,
    until_ms: std::sync::atomic::AtomicU64,
}

impl ConfigWatcherSuppressor {
    fn new() -> Self {
        Self {
            active_syncs: std::sync::atomic::AtomicUsize::new(0),
            until_ms: std::sync::atomic::AtomicU64::new(0),
        }
    }

    fn begin(&self) {
        self.active_syncs
            .fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    }

    fn end_with_cooldown(&self, cooldown_ms: u64) {
        // Extend cooldown before decrementing active_syncs to avoid a brief unsuppressed gap.
        self.extend_cooldown_ms(cooldown_ms);
        let _ = self.active_syncs.fetch_update(
            std::sync::atomic::Ordering::AcqRel,
            std::sync::atomic::Ordering::Acquire,
            |v| Some(v.saturating_sub(1)),
        );
    }

    fn extend_cooldown_ms(&self, duration_ms: u64) {
        let until = beck_core::hlc::current_unix_ms().saturating_add(duration_ms);
        self.until_ms
            .fetch_max(until, std::sync::atomic::Ordering::AcqRel);
    }

    fn is_suppressed(&self) -> bool {
        if self.active_syncs.load(std::sync::atomic::Ordering::Acquire) > 0 {
            return true;
        }
        beck_core::hlc::current_unix_ms()
            <= self.until_ms.load(std::sync::atomic::Ordering::Acquire)
    }

    fn guard(self: &Arc<Self>, cooldown_ms: u64) -> ConfigWatcherSuppressGuard {
        self.begin();
        ConfigWatcherSuppressGuard {
            suppressor: Arc::clone(self),
            cooldown_ms,
        }
    }
}

struct ConfigWatcherSuppressGuard {
    suppressor: Arc<ConfigWatcherSuppressor>,
    cooldown_ms: u64,
}

impl Drop for ConfigWatcherSuppressGuard {
    fn drop(&mut self) {
        self.suppressor.end_with_cooldown(self.cooldown_ms);
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BootstrapState {
    pub language: String,
    pub theme: String,
    pub layout_size: String,
    pub interface_font: String,
    pub text_font: String,
    pub hotkey: String,
    pub shuangpin_scheme: String,
    pub clipboard_enter_action: String,
    pub config_path: String,
    pub onboarding_completed: bool,
    pub frontmost_app: Option<String>,
    pub has_selection: bool,
    pub selection_chars: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemPermissionsStatus {
    pub accessibility_trusted: bool,
    pub event_tap_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FallbackRow {
    pub id: String,
    pub kind: String,
    pub title: String,
    pub subtitle: String,
    pub badge: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RootQueryResponse {
    pub calc: Option<CalcResult>,
    pub items: Vec<ProjectedItem>,
    pub fallback_rows: Vec<FallbackRow>,
    pub is_port_mode: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsSnapshot {
    pub language: String,
    pub theme: String,
    pub layout_size: String,
    pub interface_font: String,
    pub text_font: String,
    pub hotkey: String,
    pub shuangpin_scheme: String,
    pub retention_days: u32,
    pub clipboard_enter_action: String,
    pub launch_at_login: bool,
    pub launch_at_login_status: String,
    pub config_path: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SettingsPatch {
    pub language: Option<String>,
    pub theme: Option<String>,
    pub layout_size: Option<String>,
    pub interface_font: Option<String>,
    pub text_font: Option<String>,
    pub hotkey: Option<String>,
    pub shuangpin_scheme: Option<String>,
    pub retention_days: Option<u32>,
    pub clipboard_enter_action: Option<String>,
    pub launch_at_login: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncStatusSnapshot {
    pub mode: String,
    pub device_id: String,
    pub last_sync_ms: Option<u64>,
    pub last_error: Option<String>,
    pub git_remote: String,
    pub git_branch: String,
    pub git_repo_initialized: bool,
    pub s3_endpoint: String,
    pub s3_region: String,
    pub s3_bucket: String,
    pub s3_prefix: String,
    pub s3_has_credentials: bool,
    pub s3_has_master_key: bool,
    pub s3_pending_ops: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SyncConfigPatch {
    pub mode: Option<String>,
    pub git_remote: Option<String>,
    pub git_branch: Option<String>,
    pub s3_endpoint: Option<String>,
    pub s3_region: Option<String>,
    pub s3_bucket: Option<String>,
    pub s3_prefix: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ExecuteResponse {
    Done {
        hide_panel: bool,
        feedback: Option<String>,
    },
    EnterSplitInspector {
        source: String,
        title: String,
    },
    EnterInlineSlots {
        item_id: String,
        title: String,
        slots: Vec<String>,
    },
    EnterSettings,
    EnterOnboarding,
    EnterStats,
    EnterUninstall {
        app_id: Option<String>,
    },
    EnterStreamCanvas {
        run_id: String,
        prompt_id: String,
        title: String,
        context_badge: String,
        provider_label: String,
        output_mode: PromptOutputMode,
        has_fallback: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UninstallAppRow {
    pub id: String,
    pub name: String,
    pub subtitle: String,
    pub bundle_id: Option<String>,
    pub icon_path: Option<String>,
    pub is_protected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SplitListItem {
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub kind: String,
    pub color_hex: Option<String>,
    pub pinned: bool,
    pub time_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "preview_type", rename_all = "snake_case")]
pub enum SplitPreviewBody {
    Text {
        content: String,
        language: Option<String>,
    },
    Markdown {
        content: String,
    },
    Image {
        data_uri: String,
        width: u32,
        height: u32,
        size_label: String,
    },
    Color {
        color: ParsedColor,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SplitPreviewMeta {
    pub source_label: String,
    pub time_label: String,
    pub size_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SplitPreviewResponse {
    pub id: String,
    pub body: SplitPreviewBody,
    pub meta: SplitPreviewMeta,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WakePayload {
    pub language: String,
    pub theme: String,
    pub layout_size: String,
    pub interface_font: String,
    pub text_font: String,
    pub clipboard_enter_action: String,
    pub prebuffered: String,
    pub frontmost_app: Option<String>,
    pub has_selection: bool,
    pub selection_chars: usize,
    pub preserve_state: bool,
    pub applied_height: f64,
    pub initial_root: Option<RootQueryResponse>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HiddenResetPayload {
    pub initial_root: RootQueryResponse,
    pub applied_height: f64,
    pub layout_size: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FooterFeedbackEvent {
    pub message: String,
    pub is_error: bool,
}

/// Core daemon state held in Tauri managed state.
pub struct BeckDaemon {
    pub paths: BeckPaths,
    pub platform: Arc<MacPlatform>,
    pub db: Arc<StateDb>,
    pub rt: tokio::runtime::Handle,
    pub updater: Arc<crate::updater::UpdateManager>,
    pub account: Arc<crate::account::BeckAccount>,
    pub workspace: RwLock<LoadedWorkspaceConfig>,
    config_load_error: Mutex<Option<String>>,
    pub rates: RwLock<ExchangeRates>,
    pub apps: RwLock<Vec<AppInfo>>,
    pub search: RwLock<SearchEngine>,
    pub runner: Arc<StreamRunner>,
    pub context: RwLock<HarvestedContext>,
    pub clipboard_blacklist: Arc<RwLock<HashSet<String>>>,
    pub active_ports: RwLock<Vec<PortProcessInfo>>,
    port_scan_cache: Mutex<Option<(std::time::Instant, Vec<PortProcessInfo>)>>,
    process_scan_cache: Mutex<Option<(std::time::Instant, Vec<RunningProcessInfo>)>>,
    pub active_script_items: RwLock<Vec<ScriptListItem>>,
    pub last_prompt_input: RwLock<HashMap<String, String>>,
    pub event_tap_state: RwLock<Option<Arc<EventTapState>>>,
    pub git_debouncer: RwLock<Option<GitSyncDebouncer>>,
    s3_sync_lock: Arc<tokio::sync::Mutex<()>>,
    s3_push_notify: Arc<tokio::sync::Notify>,
    cached_s3_engine: RwLock<Option<Arc<S3SyncEngine>>>,
    s3_last_pull_at: Mutex<std::time::Instant>,
    s3_consecutive_failures: std::sync::atomic::AtomicU32,
    config_watcher_suppressor: Arc<ConfigWatcherSuppressor>,
    git_last_sync_ms: Mutex<Option<u64>>,
    git_last_error: Mutex<Option<String>>,
    s3_last_sync_ms: Mutex<Option<u64>>,
    s3_last_error: Mutex<Option<String>>,
    last_shown_at: Mutex<std::time::Instant>,
    last_wake_app_check: Mutex<std::time::Instant>,
    app_refresh_lock: Mutex<()>,
    dismissed_by_blur: std::sync::atomic::AtomicBool,
    initial_reveal_done: std::sync::atomic::AtomicBool,
    last_panel_height: std::sync::atomic::AtomicU64,
    clipboard_capture_count: std::sync::atomic::AtomicU64,
    app_handle: RwLock<Option<AppHandle>>,
    _config_watcher: Mutex<Option<ConfigWatcher>>,
    _app_watcher: Mutex<Option<AppDirectoryWatcher>>,
    _clipboard_monitor: Mutex<Option<ClipboardMonitor>>,
    _event_tap: Mutex<Option<GlobalEventTap>>,
}

impl BeckDaemon {
    pub fn init() -> Result<Arc<Self>> {
        let paths = BeckPaths::default_paths()?;
        paths.seed_defaults_if_missing()?;

        let blobs = BlobStore::new(paths.blobs_dir())?;
        // Empty hint generates/loads a persistent unique device_id in `sync_meta`
        let db = Arc::new(StateDb::open(&paths.state_db(), blobs, "")?);

        let (loaded, config_load_error) = LoadedWorkspaceConfig::load_or_fallback(&paths);
        if let Some(ref err) = config_load_error {
            eprintln!("[beck] {err}");
        }
        let _ = db.run_history_maintenance(
            loaded.config.clipboard.retention_days,
            loaded.config.clipboard.max_items,
            loaded.config.sync.effective_mode() == SyncMode::S3,
            loaded.config.sync.s3.oplog_retention_days,
        );
        let rates = ExchangeRates::load_or_default(&paths.rates_cache_file());
        let blacklist: HashSet<String> = loaded
            .config
            .clipboard
            .blacklist_bundle_ids
            .iter()
            .cloned()
            .collect();

        let platform = Arc::new(MacPlatform::new());

        let mut search = SearchEngine::new();
        if let Ok(aliases) = db.load_pinned_aliases() {
            search.set_pinned_aliases(aliases);
        }
        if let Ok(frec) = db.load_all_frecency() {
            search.set_frecency(frec);
        }
        if let Ok(affinity) = db.load_all_query_affinity() {
            search.set_query_affinity(affinity);
        }

        let rt = tauri::async_runtime::handle().inner().clone();
        let updater = Arc::new(crate::updater::UpdateManager::new(
            env!("CARGO_PKG_VERSION"),
            paths.state_dir.clone(),
            paths.cache_dir.clone(),
            rt.clone(),
        ));
        let account =
            crate::account::BeckAccount::init(&paths).map_err(|e| anyhow::anyhow!(e))?;
        let daemon = Arc::new(Self {
            paths,
            platform,
            db,
            rt: rt.clone(),
            updater,
            account,
            workspace: RwLock::new(loaded),
            config_load_error: Mutex::new(config_load_error),
            rates: RwLock::new(rates),
            apps: RwLock::new(Vec::new()),
            search: RwLock::new(search),
            runner: Arc::new(StreamRunner::with_runtime(rt)),
            context: RwLock::new(HarvestedContext::default()),
            clipboard_blacklist: Arc::new(RwLock::new(blacklist)),
            active_ports: RwLock::new(Vec::new()),
            port_scan_cache: Mutex::new(None),
            process_scan_cache: Mutex::new(None),
            active_script_items: RwLock::new(Vec::new()),
            last_prompt_input: RwLock::new(HashMap::new()),
            event_tap_state: RwLock::new(None),
            git_debouncer: RwLock::new(None),
            s3_sync_lock: Arc::new(tokio::sync::Mutex::new(())),
            s3_push_notify: Arc::new(tokio::sync::Notify::new()),
            cached_s3_engine: RwLock::new(None),
            s3_last_pull_at: Mutex::new(
                std::time::Instant::now() - std::time::Duration::from_secs(3600),
            ),
            s3_consecutive_failures: std::sync::atomic::AtomicU32::new(0),
            config_watcher_suppressor: Arc::new(ConfigWatcherSuppressor::new()),
            git_last_sync_ms: Mutex::new(None),
            git_last_error: Mutex::new(None),
            s3_last_sync_ms: Mutex::new(None),
            s3_last_error: Mutex::new(None),
            last_shown_at: Mutex::new(
                std::time::Instant::now() - std::time::Duration::from_secs(10),
            ),
            last_wake_app_check: Mutex::new(
                std::time::Instant::now() - std::time::Duration::from_secs(10),
            ),
            app_refresh_lock: Mutex::new(()),
            dismissed_by_blur: std::sync::atomic::AtomicBool::new(false),
            initial_reveal_done: std::sync::atomic::AtomicBool::new(false),
            last_panel_height: std::sync::atomic::AtomicU64::new(
                beck_platform::panel::PANEL_MAX_HEIGHT.to_bits(),
            ),
            clipboard_capture_count: std::sync::atomic::AtomicU64::new(0),
            app_handle: RwLock::new(None),
            _config_watcher: Mutex::new(None),
            _app_watcher: Mutex::new(None),
            _clipboard_monitor: Mutex::new(None),
            _event_tap: Mutex::new(None),
        });

        daemon.account.bind_daemon(&daemon);
        daemon.rebuild_catalog();
        Ok(daemon)
    }

    /// Starts background watchers, clipboard monitor, app discovery, Git debouncer, Carbon hotkey, and CGEventTap.
    pub fn start_background_services(self: &Arc<Self>, app_handle: AppHandle) {
        *self.app_handle.write() = Some(app_handle.clone());
        // 1. Two-phase Spotlight + directory application discovery:
        //    Phase 1 (~20ms): index all apps immediately and notify UI.
        //    Phase 2 (~150ms): rasterize crisp 64x64 Retina PNG icons and notify UI again.
        {
            let d = Arc::clone(self);
            let handle = app_handle.clone();
            std::thread::Builder::new()
                .name("beck-app-discovery".into())
                .spawn(move || {
                    d.refresh_applications(Some(&handle));
                })
                .ok();
        }

        // 2. Recursive FSEvents watcher with trailing-edge debounce on /Applications
        {
            let d = Arc::clone(self);
            let handle = app_handle.clone();
            if let Ok(watcher) = AppDirectoryWatcher::start(move || {
                d.refresh_applications(Some(&handle));
            }) {
                *self._app_watcher.lock() = Some(watcher);
            }
        }

        // 3. Single-flight Git sync coordinator (active only when sync.mode == "git")
        {
            let d_cfg = Arc::clone(self);
            let d_before = Arc::clone(self);
            let d_after = Arc::clone(self);
            let handle = app_handle.clone();
            let debouncer = GitSyncDebouncer::spawn(
                &self.rt,
                self.paths.config_dir.clone(),
                Arc::new(move || {
                    let sync = &d_cfg.workspace.read().config.sync;
                    let mut g = sync.git.clone();
                    g.enabled = sync.effective_mode() == SyncMode::Git;
                    g
                }),
                move || {
                    d_before.config_watcher_suppressor.begin();
                },
                move |res: Result<GitSyncOutcome>, manual: bool| {
                    d_after
                        .config_watcher_suppressor
                        .end_with_cooldown(POST_SYNC_WATCHER_COOLDOWN_MS);
                    match res {
                        Ok(out) => {
                            *d_after.git_last_sync_ms.lock() =
                                Some(beck_core::hlc::current_unix_ms());
                            *d_after.git_last_error.lock() = None;
                            if out.pulled {
                                d_after.suppress_config_watcher(POST_SYNC_WATCHER_COOLDOWN_MS);
                                let _ = d_after.reload_workspace_config();
                                let _ = handle.emit("beck:catalog-updated", ());
                            }
                            if manual || out.committed || out.pulled {
                                let _ = handle.emit(
                                    "beck:feedback",
                                    FooterFeedbackEvent {
                                        message: out.summary,
                                        is_error: false,
                                    },
                                );
                            }
                        }
                        Err(err) => {
                            let msg = err.to_string();
                            *d_after.git_last_error.lock() = Some(msg.clone());
                            if manual {
                                let _ = handle.emit(
                                    "beck:feedback",
                                    FooterFeedbackEvent {
                                        message: format!("Git sync: {msg}"),
                                        is_error: true,
                                    },
                                );
                            } else {
                                tracing::warn!("Background Git sync failed: {msg}");
                            }
                        }
                    }
                },
            );
            *self.git_debouncer.write() = Some(debouncer);
        }

        // 3b. All-in-One S3 / R2 E2EE sync workers (active only when sync.mode == "s3")
        {
            let d_push = Arc::clone(self);
            let handle_push = app_handle.clone();
            self.rt.spawn(async move {
                loop {
                    d_push.s3_push_notify.notified().await;
                    let debounce = d_push
                        .workspace
                        .read()
                        .config
                        .sync
                        .s3
                        .push_debounce_secs
                        .max(1);
                    let quiet = std::time::Duration::from_secs(debounce);
                    let max_wait =
                        std::time::Duration::from_secs(debounce.saturating_mul(6).max(30));
                    wait_debounced_after_trigger(&d_push.s3_push_notify, quiet, max_wait).await;
                    if d_push.sync_mode() != SyncMode::S3 {
                        continue;
                    }
                    d_push
                        .run_s3_sync_internal(Some(handle_push.clone()), false)
                        .await;
                }
            });

            let d_pull = Arc::clone(self);
            let handle_pull = app_handle.clone();
            self.rt.spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(4)).await;
                loop {
                    let (is_s3, interval) = {
                        let sync = &d_pull.workspace.read().config.sync;
                        (
                            sync.effective_mode() == SyncMode::S3,
                            sync.s3.pull_interval_secs.max(30),
                        )
                    };
                    if is_s3 {
                        d_pull
                            .run_s3_sync_internal(Some(handle_pull.clone()), false)
                            .await;
                    }
                    tokio::time::sleep(std::time::Duration::from_secs(interval)).await;
                }
            });
        }

        // 4. Config directory hot-reload watcher (~/.config/beck/)
        {
            let d = Arc::clone(self);
            let handle = app_handle.clone();
            if let Ok(watcher) =
                ConfigWatcher::start(&self.paths.config_dir, move |affects_synced_files| {
                    match d.reload_workspace_config() {
                        Ok(()) => {
                            let suppressed = d.config_watcher_suppressor.is_suppressed();
                            if affects_synced_files && !suppressed {
                                d.schedule_config_sync();
                            }
                            if !suppressed {
                                let _ = handle.emit(
                                    "beck:feedback",
                                    FooterFeedbackEvent {
                                        message: "Config reloaded".into(),
                                        is_error: false,
                                    },
                                );
                            }
                        }
                        Err(err) => {
                            let detail = format!("{err:#}");
                            let first_line =
                                detail.lines().next().unwrap_or("invalid config.toml");
                            let message =
                                format!("Config error (kept previous): {first_line}");
                            eprintln!("[beck] {message}");
                            *d.config_load_error.lock() = Some(message.clone());
                            let _ = handle.emit(
                                "beck:feedback",
                                FooterFeedbackEvent {
                                    message,
                                    is_error: true,
                                },
                            );
                        }
                    }
                })
            {
                *self._config_watcher.lock() = Some(watcher);
            }
        }

        // 5. Privacy-aware NSPasteboard monitor
        {
            let d = Arc::clone(self);
            let handle_cb = app_handle.clone();
            let monitor = ClipboardMonitor::start(
                Arc::clone(&self.clipboard_blacklist),
                move |captured| {
                    let res = match captured {
                        CapturedClipboard::Text {
                            text,
                            source_bundle_id,
                            source_app_name,
                        } => d.db.record_clipboard_text(
                            &text,
                            None,
                            source_bundle_id.as_deref(),
                            source_app_name.as_deref(),
                        ),
                        CapturedClipboard::Files {
                            paths,
                            source_bundle_id,
                            source_app_name,
                        } => d.db.record_clipboard_text(
                            &paths.join("\n"),
                            Some(ClipboardKind::Files),
                            source_bundle_id.as_deref(),
                            source_app_name.as_deref(),
                        ),
                        CapturedClipboard::Image {
                            png_bytes,
                            width,
                            height,
                            source_bundle_id,
                            source_app_name,
                        } => d.db.record_clipboard_image(
                            &png_bytes,
                            width,
                            height,
                            source_bundle_id.as_deref(),
                            source_app_name.as_deref(),
                        ),
                    };
                    if res.is_ok() {
                        let _ = handle_cb.emit("beck:clipboard-updated", ());
                        d.schedule_s3_push();
                        let count = d
                            .clipboard_capture_count
                            .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                            + 1;
                        if count % 50 == 0 {
                            d.run_history_maintenance(Some(&handle_cb));
                        }
                    }
                },
            );
            *self._clipboard_monitor.lock() = Some(monitor);
        }

        // 5b. Periodic background history rotation & blob/tombstone/oplog maintenance (every 6h)
        {
            let d_maint = Arc::clone(self);
            let handle_maint = app_handle.clone();
            self.rt.spawn(async move {
                loop {
                    tokio::time::sleep(std::time::Duration::from_secs(6 * 60 * 60)).await;
                    let d_task = Arc::clone(&d_maint);
                    let h_task = handle_maint.clone();
                    let _ = tokio::task::spawn_blocking(move || {
                        d_task.run_history_maintenance(Some(&h_task));
                    })
                    .await;
                }
            });
        }

        // 6. Global CGEventTap (hotkey + ring pre-buffer + 16-byte sliding snippet expansion)
        {
            let hotkey = self.workspace.read().config.general.hotkey.clone();
            let keywords = self.collect_snippet_keywords();
            let d_toggle = Arc::clone(self);
            let handle_toggle = app_handle.clone();
            let d_snip = Arc::clone(self);

            let tap = GlobalEventTap::start(
                &hotkey,
                keywords,
                move || {
                    d_toggle.toggle_panel(&handle_toggle);
                },
                move |matched_kw| {
                    d_snip.expand_silent_snippet(&matched_kw);
                },
            );
            *self.event_tap_state.write() = Some(Arc::clone(tap.state()));
            *self._event_tap.lock() = Some(tap);

            // 7. Co-active macOS Carbon RegisterEventHotKey (Secure Input & no-Accessibility fallback)
            self.register_carbon_hotkey(&app_handle, &hotkey);
        }

        // 8. Seamless signed auto-update background checker (18s delay, 6h interval)
        self.updater.start_background(app_handle);
    }

    /// Gracefully stops background watchers/streams and checkpoints SQLite WAL
    /// before an auto-update swap exits the process.
    pub fn prepare_for_restart(&self) {
        self.runner.cancel_active();
        let _ = self._config_watcher.lock().take();
        let _ = self._app_watcher.lock().take();
        let _ = self._clipboard_monitor.lock().take();
        let _ = self._event_tap.lock().take();
        let _ = self.db.checkpoint_wal();
    }

    pub fn register_carbon_hotkey(self: &Arc<Self>, app_handle: &AppHandle, hotkey_spec: &str) {
        let d = Arc::clone(self);
        let handle = app_handle.clone();
        let handle_cb = app_handle.clone();
        let spec = hotkey_spec.to_string();
        let _ = app_handle.run_on_main_thread(move || {
            let d_press = Arc::clone(&d);
            let on_press: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
                if let Some(ref tap) = *d_press.event_tap_state.read() {
                    if !tap.try_claim_hotkey_trigger() {
                        return;
                    }
                    if !tap.panel_visible.load(std::sync::atomic::Ordering::SeqCst) {
                        tap.arm_wake_prebuffer();
                    }
                }
                d_press.toggle_panel(&handle_cb);
            });
            match beck_platform::hotkey::register_global_hotkey_on_main_thread(&spec, Some(on_press))
            {
                Ok(beck_platform::hotkey::CarbonHotkeyMode::Exclusive) => {
                    tracing::info!("Registered exclusive macOS Carbon hotkey fallback: {spec}");
                }
                Ok(beck_platform::hotkey::CarbonHotkeyMode::Shared) => {
                    tracing::warn!(
                        "Registered shared macOS Carbon hotkey fallback for '{spec}' (another app also registered it; CGEventTap remains primary when Accessibility is granted)"
                    );
                }
                Err(err) => {
                    let tap_active = d
                        .event_tap_state
                        .read()
                        .as_ref()
                        .map(|t| t.is_tap_active())
                        .unwrap_or(false);
                    tracing::warn!(
                        "Carbon global hotkey registration failed for '{spec}' (tap_active={tap_active}): {err}"
                    );
                    if !tap_active {
                        let _ = handle.emit(
                            "beck:feedback",
                            FooterFeedbackEvent {
                                message: format!(
                                    "Hotkey '{spec}' conflict (check macOS Spotlight shortcut)"
                                ),
                                is_error: true,
                            },
                        );
                    }
                }
            }
        });
    }

    pub fn record_panel_height(&self, height: f64) {
        self.last_panel_height
            .store(height.to_bits(), std::sync::atomic::Ordering::Relaxed);
    }

    /// Runs local clipboard expiration, tombstone purging, orphan blob cleanup,
    /// and oplog bounding based on active configuration.
    pub fn run_history_maintenance(&self, app_handle: Option<&AppHandle>) {
        let (retention_days, max_items, sync_enabled, oplog_retention_days) = {
            let ws = self.workspace.read();
            (
                ws.config.clipboard.retention_days,
                ws.config.clipboard.max_items,
                ws.config.sync.effective_mode() == SyncMode::S3,
                ws.config.sync.s3.oplog_retention_days,
            )
        };
        if let Ok(report) = self.db.run_history_maintenance(
            retention_days,
            max_items,
            sync_enabled,
            oplog_retention_days,
        ) && report.expired_clipboard > 0
        {
            if let Some(h) = app_handle {
                let _ = h.emit("beck:clipboard-updated", ());
            } else if let Some(ref h) = *self.app_handle.read() {
                let _ = h.emit("beck:clipboard-updated", ());
            }
        }
    }

    pub fn reload_workspace_config(self: &Arc<Self>) -> Result<()> {
        let loaded = LoadedWorkspaceConfig::load(&self.paths)?;
        let hotkey = loaded.config.general.hotkey.clone();
        let blacklist: HashSet<String> = loaded
            .config
            .clipboard
            .blacklist_bundle_ids
            .iter()
            .cloned()
            .collect();
        *self.clipboard_blacklist.write() = blacklist;
        *self.workspace.write() = loaded;
        *self.config_load_error.lock() = None;
        self.invalidate_s3_engine();
        self.rebuild_catalog();
        self.run_history_maintenance(None);

        if let Some(ref tap_state) = *self.event_tap_state.read() {
            tap_state.update_hotkey(&hotkey);
            tap_state.update_snippet_keywords(self.collect_snippet_keywords());
        }
        if let Some(handle) = self.app_handle.read().clone() {
            self.register_carbon_hotkey(&handle, &hotkey);
            let d = Arc::clone(self);
            std::thread::Builder::new()
                .name("beck-app-reload".into())
                .spawn(move || {
                    d.refresh_applications(Some(&handle));
                })
                .ok();
        }
        Ok(())
    }

    /// Serialized application catalog + icon refresh.
    /// On cold start (empty catalog), publishes apps immediately before hydrating icons.
    /// On subsequent refreshes, populates any changed/new icons before atomically swapping
    /// the catalog so replaced apps never flash a fallback icon.
    pub fn refresh_applications(&self, app_handle: Option<&AppHandle>) {
        let _guard = self.app_refresh_lock.lock();
        let icon_dir = self.paths.icons_cache_dir();
        let Ok(mut found) = beck_platform::apps::discover_applications_fast(&icon_dir) else {
            return;
        };

        let was_empty = self.apps.read().is_empty();
        if was_empty {
            *self.apps.write() = found.clone();
            self.rebuild_catalog();
            if let Some(handle) = app_handle {
                let _ = handle.emit("beck:catalog-updated", ());
            }

            let icons_changed = beck_platform::apps::populate_app_icons(&mut found, &icon_dir);
            beck_platform::apps::prune_stale_app_icons(&found, &icon_dir);
            if icons_changed {
                *self.apps.write() = found;
                self.rebuild_catalog();
                if let Some(handle) = app_handle {
                    let _ = handle.emit("beck:catalog-updated", ());
                }
            }
            return;
        }

        let _ = beck_platform::apps::populate_app_icons(&mut found, &icon_dir);
        beck_platform::apps::prune_stale_app_icons(&found, &icon_dir);

        let changed = {
            let mut apps = self.apps.write();
            if *apps != found {
                *apps = found;
                true
            } else {
                false
            }
        };
        if changed {
            self.rebuild_catalog();
            if let Some(handle) = app_handle {
                let _ = handle.emit("beck:catalog-updated", ());
            }
        }
    }

    /// Non-blocking wake-time safety check: catches apps replaced via symlink targets,
    /// newly created `~/Applications`, or missed FSEvents across sleep/wake without adding
    /// latency to panel wake.
    fn spawn_wake_app_freshness_check(self: &Arc<Self>, app_handle: AppHandle) {
        {
            let mut last = self.last_wake_app_check.lock();
            if last.elapsed() < std::time::Duration::from_secs(2) {
                return;
            }
            *last = std::time::Instant::now();
        }
        let d = Arc::clone(self);
        self.rt.spawn_blocking(move || {
            let snapshot = d.apps.read().clone();
            if snapshot.is_empty() {
                return;
            }
            let icon_dir = d.paths.icons_cache_dir();
            if beck_platform::apps::are_apps_stale(&snapshot, &icon_dir) {
                d.refresh_applications(Some(&app_handle));
            }
        });
    }

    fn collect_snippet_keywords(&self) -> Vec<String> {
        self.workspace
            .read()
            .snippets
            .iter()
            .filter_map(|s| s.keyword.clone())
            .filter(|k| !k.is_empty())
            .collect()
    }

    pub fn rebuild_catalog(&self) {
        let ws = self.workspace.read();
        let scheme = ShuangpinScheme::from_config(&ws.config.general.shuangpin_scheme);
        let mut entries = CatalogEntry::builtin_entries(scheme);

        for app in self.apps.read().iter() {
            entries.push(CatalogEntry::from_app(app.clone(), scheme));
        }

        for ql in &ws.config.quicklinks {
            let slots = extract_arg_slots(&ql.url_template);
            entries.push(CatalogEntry {
                id: format!("quicklink:{}", ql.id),
                kind: CatalogKind::Quicklink,
                title: ql.title.clone(),
                subtitle: ql.url_template.clone(),
                configured_alias: ql.alias.clone(),
                icon_path: None,
                color_hex: None,
                arg_slots: slots,
                search_primary: SearchIndexText::build(&ql.title, scheme),
                search_secondary: SearchIndexText::build(&ql.url_template, scheme),
                payload: CatalogPayload::Quicklink(ql.clone()),
            });
        }

        for snip in &ws.snippets {
            let slots = extract_arg_slots(&snip.content);
            let sub = snip
                .keyword
                .as_deref()
                .map(|k| format!("{k} · {}", snip.content.lines().next().unwrap_or("")))
                .unwrap_or_else(|| snip.content.lines().next().unwrap_or("").to_string());
            entries.push(CatalogEntry {
                id: format!("snippet:{}", snip.id),
                kind: CatalogKind::Snippet,
                title: snip.title.clone(),
                subtitle: sub,
                configured_alias: snip.alias.clone(),
                icon_path: None,
                color_hex: None,
                arg_slots: slots,
                search_primary: SearchIndexText::build(&snip.title, scheme),
                search_secondary: SearchIndexText::build(
                    snip.keyword.as_deref().unwrap_or(""),
                    scheme,
                ),
                payload: CatalogPayload::Snippet(snip.clone()),
            });
        }

        for prompt in &ws.prompts {
            let sub = format!(
                "{} · {:?}",
                prompt.provider,
                prompt.model.as_deref().unwrap_or("default")
            )
            .replace('"', "");
            entries.push(CatalogEntry {
                id: format!("prompt:{}", prompt.id),
                kind: CatalogKind::Prompt,
                title: prompt.title.clone(),
                subtitle: sub,
                configured_alias: prompt.alias.clone(),
                icon_path: None,
                color_hex: None,
                arg_slots: Vec::new(),
                search_primary: SearchIndexText::build(&prompt.title, scheme),
                search_secondary: SearchIndexText::build(&prompt.id, scheme),
                payload: CatalogPayload::Prompt(prompt.clone()),
            });
        }

        for script in &ws.scripts {
            let sub = script
                .subtitle
                .clone()
                .unwrap_or_else(|| script.path.file_name().unwrap_or_default().to_string_lossy().to_string());
            entries.push(CatalogEntry {
                id: format!("script:{}", script.id),
                kind: CatalogKind::Script,
                title: script.title.clone(),
                subtitle: sub,
                configured_alias: script.alias.clone(),
                icon_path: None,
                color_hex: None,
                arg_slots: script.args.clone(),
                search_primary: SearchIndexText::build(&script.title, scheme),
                search_secondary: SearchIndexText::build(&script.id, scheme),
                payload: CatalogPayload::Script(script.clone()),
            });
        }

        self.search.write().set_entries(entries);
    }

    pub fn toggle_panel(self: &Arc<Self>, app_handle: &AppHandle) {
        let is_visible = self
            .event_tap_state
            .read()
            .as_ref()
            .map(|s| s.panel_visible.load(std::sync::atomic::Ordering::SeqCst))
            .unwrap_or(false);

        if !is_visible {
            self.show_panel(app_handle);
            return;
        }

        // NonactivatingPanel keeps the host application (e.g. fullscreen Chrome) frontmost, so
        // check AppKit's real panel visibility + key status on the main thread instead of
        // `is_beck_frontmost()`.
        let daemon = Arc::clone(self);
        let handle_ui = app_handle.clone();
        let _ = app_handle.run_on_main_thread(move || {
            let active_on_screen = handle_ui
                .get_webview_window("main")
                .and_then(|win| win.ns_window().ok())
                .map(|ns_win| unsafe { beck_platform::panel::is_panel_visible_and_key(ns_win) })
                .unwrap_or_else(beck_platform::panel::is_beck_frontmost);
            if active_on_screen {
                daemon.hide_panel(&handle_ui);
            } else {
                let daemon_show = Arc::clone(&daemon);
                let handle_show = handle_ui.clone();
                std::thread::spawn(move || daemon_show.show_panel(&handle_show));
            }
        });
    }

    pub fn reveal_initial_panel(self: &Arc<Self>, app_handle: &AppHandle) -> bool {
        if !try_claim_initial_reveal(&self.initial_reveal_done) {
            return false;
        }
        self.show_panel(app_handle);
        true
    }

    pub fn show_panel(self: &Arc<Self>, app_handle: &AppHandle) {
        self.initial_reveal_done
            .store(true, std::sync::atomic::Ordering::Release);
        self.invalidate_port_scan_cache();
        self.invalidate_process_scan_cache();
        // Remember previously focused app & harvest context BEFORE activating beck
        beck_platform::panel::remember_previous_frontmost_app();
        let ctx = self.platform.harvest_context();
        let has_selection = ctx
            .selected_text
            .as_ref()
            .map(|s| !s.is_empty())
            .unwrap_or(false);
        let selection_chars = ctx
            .selected_text
            .as_ref()
            .map(|s| s.chars().count())
            .unwrap_or(0);
        let frontmost_app = ctx.frontmost_app_name.clone();
        *self.context.write() = ctx;

        // Record local wake event for annual Wrapped telemetry
        let _ = self.db.record_usage_event(UsageEventInput {
            event_type: "wake".into(),
            category: "launcher".into(),
            item_id: None,
            item_title: None,
            matched_alias: None,
            query_len: 0,
            frontmost_app: frontmost_app.clone(),
            elapsed_ms: 0,
        });

        *self.last_shown_at.lock() = std::time::Instant::now();
        let preserve_state = self
            .dismissed_by_blur
            .swap(false, std::sync::atomic::Ordering::SeqCst);
        if let Some(ref tap) = *self.event_tap_state.read() {
            tap.set_panel_visible(true);
        }

        let (language, theme, layout_size, interface_font, text_font, clipboard_enter_action) = {
            let ws = self.workspace.read();
            (
                ws.config.general.normalized_language().to_string(),
                ws.config.general.theme.clone(),
                ws.config.general.normalized_layout_size().to_string(),
                ws.config.general.interface_font.clone(),
                ws.config.general.text_font.clone(),
                ws.config.clipboard.normalized_enter_action().to_string(),
            )
        };
        let preset = beck_platform::panel::PanelSizePreset::from_layout_size(&layout_size);
        let prebuffered = self
            .event_tap_state
            .read()
            .as_ref()
            .map(|s| s.flush_prebuffer())
            .unwrap_or_default();

        let keep_existing_view = preserve_state || !self.db.is_onboarding_completed();
        let initial_root = if keep_existing_view {
            None
        } else {
            Some(self.query_root(&prebuffered))
        };

        let target_height = if keep_existing_view {
            f64::from_bits(
                self.last_panel_height
                    .load(std::sync::atomic::Ordering::Relaxed),
            )
            .clamp(preset.min_height, preset.max_height)
            .round()
        } else if let Some(ref root) = initial_root {
            let rows = if !root.items.is_empty() {
                root.items.len().min(8)
            } else {
                root.fallback_rows.len()
            };
            preset.root_height_for(rows, root.calc.is_some())
        } else {
            preset.max_height
        };
        self.record_panel_height(target_height);

        let _ = app_handle.emit(
            "beck:wake",
            WakePayload {
                language,
                theme,
                layout_size,
                interface_font,
                text_font,
                clipboard_enter_action,
                prebuffered,
                frontmost_app,
                has_selection,
                selection_chars,
                preserve_state,
                applied_height: target_height,
                initial_root,
            },
        );

        let handle_ui = app_handle.clone();
        let _ = app_handle.run_on_main_thread(move || {
            if let Some(win) = handle_ui.get_webview_window("main") {
                if let Ok(ns_win) = win.ns_window() {
                    unsafe {
                        beck_platform::panel::reposition_panel_for_preset(
                            ns_win,
                            preset,
                            target_height,
                        );
                        beck_platform::panel::show_panel_non_activating(ns_win);
                    }
                } else {
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }
        });

        if let Some(message) = self.config_load_error.lock().clone() {
            let _ = app_handle.emit(
                "beck:feedback",
                FooterFeedbackEvent {
                    message,
                    is_error: true,
                },
            );
        }

        // Throttled background pull for remote S3 incremental ops on panel wake (Section 4.4)
        self.trigger_wake_s3_sync(app_handle.clone());
        // Background freshness check for replaced/installed apps & icons
        self.spawn_wake_app_freshness_check(app_handle.clone());
    }

    /// Prepares the clean Root snapshot & exact target height for post-hide pre-reset.
    fn prepare_hidden_reset(
        &self,
    ) -> Option<(beck_platform::panel::PanelSizePreset, HiddenResetPayload)> {
        if !self.db.is_onboarding_completed() {
            return None;
        }
        let layout_size = self
            .workspace
            .read()
            .config
            .general
            .normalized_layout_size()
            .to_string();
        let preset = beck_platform::panel::PanelSizePreset::from_layout_size(&layout_size);
        let initial_root = self.query_root("");
        let rows = if !initial_root.items.is_empty() {
            initial_root.items.len().min(8)
        } else {
            initial_root.fallback_rows.len()
        };
        let target_height = preset.root_height_for(rows, initial_root.calc.is_some());
        self.record_panel_height(target_height);
        Some((
            preset,
            HiddenResetPayload {
                initial_root,
                applied_height: target_height,
                layout_size,
            },
        ))
    }

    /// Hides the panel with an explicit focus-handoff policy.
    pub fn hide_panel_with_policy(
        &self,
        app_handle: &AppHandle,
        policy: beck_platform::panel::HideFocusPolicy,
    ) {
        self.dismissed_by_blur
            .store(false, std::sync::atomic::Ordering::SeqCst);
        self.runner.cancel_active();
        if let Some(ref tap) = *self.event_tap_state.read() {
            tap.set_panel_visible(false);
        }
        let hidden_reset = self.prepare_hidden_reset();
        let handle_ui = app_handle.clone();
        let _ = app_handle.run_on_main_thread(move || {
            if let Some(win) = handle_ui.get_webview_window("main") {
                if let Ok(ns_win) = win.ns_window() {
                    unsafe {
                        beck_platform::panel::hide_panel_with_policy(ns_win, policy);
                        if let Some((preset, ref payload)) = hidden_reset {
                            beck_platform::panel::reposition_panel_for_preset(
                                ns_win,
                                preset,
                                payload.applied_height,
                            );
                        }
                    }
                } else {
                    let _ = win.hide();
                }
            }
            if let Some((_, payload)) = hidden_reset {
                let _ = handle_ui.emit("beck:hidden", payload);
            }
        });
    }

    /// Hides the panel and returns focus to the previously active application
    /// (for Esc dismissal, clipboard paste, snippet injection, and window tiling).
    pub fn hide_panel(&self, app_handle: &AppHandle) {
        self.hide_panel_with_policy(
            app_handle,
            beck_platform::panel::HideFocusPolicy::RestorePreviousApp,
        );
    }

    /// Hides the panel without restoring the previous app, cooperatively yields macOS 14+
    /// activation to `target_bundle_id`, and invokes `launch` sequentially on the main thread
    /// right after `orderOut(None)` so the launched app takes foreground cleanly without bounce.
    pub fn hide_panel_and_launch_external<F>(
        &self,
        app_handle: &AppHandle,
        target_bundle_id: Option<String>,
        launch: F,
    ) where
        F: FnOnce() + Send + 'static,
    {
        self.dismissed_by_blur
            .store(false, std::sync::atomic::Ordering::SeqCst);
        self.runner.cancel_active();
        if let Some(ref tap) = *self.event_tap_state.read() {
            tap.set_panel_visible(false);
        }
        let hidden_reset = self.prepare_hidden_reset();
        let handle_ui = app_handle.clone();
        let _ = app_handle.run_on_main_thread(move || {
            if let Some(bid) = target_bundle_id.as_deref() {
                unsafe {
                    beck_platform::panel::yield_activation_to_bundle_id(bid);
                }
            }
            if let Some(win) = handle_ui.get_webview_window("main") {
                if let Ok(ns_win) = win.ns_window() {
                    unsafe {
                        beck_platform::panel::hide_panel_with_policy(
                            ns_win,
                            beck_platform::panel::HideFocusPolicy::YieldFocus,
                        );
                        if let Some((preset, ref payload)) = hidden_reset {
                            beck_platform::panel::reposition_panel_for_preset(
                                ns_win,
                                preset,
                                payload.applied_height,
                            );
                        }
                    }
                } else {
                    let _ = win.hide();
                }
            }
            launch();
            if let Some((_, payload)) = hidden_reset {
                let _ = handle_ui.emit("beck:hidden", payload);
            }
        });
    }

    /// Auto-hides beck when the user clicks into another application without stealing focus back
    /// and preserves the current view/window state for the next wake.
    pub fn hide_panel_on_blur(&self, app_handle: &AppHandle) {
        if self.last_shown_at.lock().elapsed() < std::time::Duration::from_millis(250) {
            return;
        }
        let was_visible = self
            .event_tap_state
            .read()
            .as_ref()
            .map(|s| s.panel_visible.load(std::sync::atomic::Ordering::SeqCst))
            .unwrap_or(true);
        if !was_visible {
            return;
        }
        self.dismissed_by_blur
            .store(true, std::sync::atomic::Ordering::SeqCst);
        if let Some(ref tap) = *self.event_tap_state.read() {
            tap.set_panel_visible(false);
        }
        let handle_ui = app_handle.clone();
        let _ = app_handle.run_on_main_thread(move || {
            if let Some(win) = handle_ui.get_webview_window("main") {
                if let Ok(ns_win) = win.ns_window() {
                    unsafe {
                        beck_platform::panel::hide_panel_without_restoring(ns_win);
                    }
                } else {
                    let _ = win.hide();
                }
            }
        });
    }

    pub fn list_uninstallable_apps(&self, query: &str) -> Vec<UninstallAppRow> {
        let q = query.trim().to_ascii_lowercase();
        let apps = self.apps.read();
        let mut rows: Vec<UninstallAppRow> = apps
            .iter()
            .filter(|a| {
                q.is_empty()
                    || a.name.to_ascii_lowercase().contains(&q)
                    || a.localized_name
                        .as_deref()
                        .unwrap_or("")
                        .to_ascii_lowercase()
                        .contains(&q)
                    || a.bundle_id
                        .as_deref()
                        .unwrap_or("")
                        .to_ascii_lowercase()
                        .contains(&q)
            })
            .map(|a| {
                let is_protected = beck_platform::uninstall::protection_reason(a).is_some();
                UninstallAppRow {
                    id: a.id.clone(),
                    name: a.localized_name.clone().unwrap_or_else(|| a.name.clone()),
                    subtitle: a.bundle_id.clone().unwrap_or_else(|| {
                        a.path.to_string_lossy().to_string()
                    }),
                    bundle_id: a.bundle_id.clone(),
                    icon_path: a.icon_path.as_ref().map(|p| p.to_string_lossy().to_string()),
                    is_protected,
                }
            })
            .collect();
        // Sort user-uninstallable apps first, protected macOS system apps at bottom
        rows.sort_by(|a, b| {
            a.is_protected
                .cmp(&b.is_protected)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
        });
        rows
    }

    pub async fn inspect_uninstall_plan(
        &self,
        app_id: &str,
    ) -> Result<Option<beck_platform::uninstall::UninstallPlan>> {
        let clean_id = app_id.strip_prefix("app:").unwrap_or(app_id);
        let app = self
            .apps
            .read()
            .iter()
            .find(|a| a.id == clean_id)
            .cloned();
        let Some(app) = app else {
            return Ok(None);
        };
        let plan = tokio::task::spawn_blocking(move || {
            beck_platform::uninstall::build_uninstall_plan(&app)
        })
        .await?;
        Ok(Some(plan))
    }

    pub async fn execute_uninstall_app(
        &self,
        app_handle: &AppHandle,
        app_id: &str,
        selected_paths: Vec<String>,
    ) -> Result<beck_platform::uninstall::UninstallResult> {
        let clean_id = app_id.strip_prefix("app:").unwrap_or(app_id).to_string();
        let app = self
            .apps
            .read()
            .iter()
            .find(|a| a.id == clean_id)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("Application not found: {clean_id}"))?;

        if let Some(reason) = beck_platform::uninstall::protection_reason(&app) {
            return Err(anyhow::anyhow!(reason));
        }

        let bid = app.bundle_id.clone();
        let app_path_str = app.path.to_string_lossy().to_string();
        let removing_bundle = selected_paths.iter().any(|p| p == &app_path_str);
        let result = tokio::task::spawn_blocking(move || {
            beck_platform::uninstall::execute_uninstall(bid.as_deref(), &selected_paths)
        })
        .await??;

        let _ = self.db.record_usage_event(UsageEventInput {
            event_type: "uninstall_app".into(),
            category: "app".into(),
            item_id: Some(format!("app:{}", app.id)),
            item_title: Some(app.name.clone()),
            matched_alias: None,
            query_len: 0,
            frontmost_app: self.context.read().frontmost_app_name.clone(),
            elapsed_ms: 0,
        });

        if removing_bundle && !app.path.exists() {
            self.apps.write().retain(|a| a.id != clean_id);
            self.rebuild_catalog();
            let _ = app_handle.emit("beck:catalog-updated", ());
        }
        Ok(result)
    }

    pub fn get_usage_stats(&self, year: Option<i32>) -> Result<UsageStatsReport> {
        use base64::Engine as _;

        let mut report = self.db.get_usage_stats(year)?;

        // Enrich top apps with resolved icon paths & inline base64 data URIs for the top 6
        // so both live Wrapped cards and CORS-free 2x PNG canvas export render crisp app icons.
        {
            let apps = self.apps.read();
            for (idx, stat) in report.top_apps.iter_mut().enumerate() {
                let raw_id = stat.id.strip_prefix("app:").unwrap_or(&stat.id);
                let matched = apps
                    .iter()
                    .find(|a| a.id == raw_id || a.bundle_id.as_deref() == Some(raw_id))
                    .or_else(|| {
                        apps.iter()
                            .find(|a| a.name.eq_ignore_ascii_case(&stat.title))
                    });
                if let Some(app) = matched
                    && let Some(ref icon_path) = app.icon_path
                {
                    stat.icon_path = Some(icon_path.to_string_lossy().to_string());
                    if idx < 6
                        && let Ok(bytes) = std::fs::read(icon_path)
                        && !bytes.is_empty()
                    {
                        let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
                        stat.icon_data_uri = Some(format!("data:image/png;base64,{b64}"));
                    }
                }
            }
        }

        // Include configured quicklink/snippet/prompt/script aliases alongside pinned DB aliases.
        {
            let ws = self.workspace.read();
            let config_aliases = ws
                .config
                .quicklinks
                .iter()
                .filter(|q| q.alias.as_deref().is_some_and(|s| !s.trim().is_empty()))
                .count()
                + ws.snippets
                    .iter()
                    .filter(|s| {
                        s.alias.as_deref().is_some_and(|v| !v.trim().is_empty())
                            || s.keyword.as_deref().is_some_and(|v| !v.trim().is_empty())
                    })
                    .count()
                + ws.prompts
                    .iter()
                    .filter(|p| p.alias.as_deref().is_some_and(|v| !v.trim().is_empty()))
                    .count()
                + ws.scripts
                    .iter()
                    .filter(|s| s.alias.as_deref().is_some_and(|v| !v.trim().is_empty()))
                    .count();
            report.aliases_count += config_aliases as u64;

            // Assemble Top Shortcuts: primary wake hotkey + recorded panel shortcuts + matched aliases
            let hotkey_label = format_hotkey_symbols(&ws.config.general.hotkey);
            let mut merged_shortcuts = std::mem::take(&mut report.top_shortcuts);
            if report.total_wakes > 0
                && !merged_shortcuts.iter().any(|s| s.id == hotkey_label)
            {
                merged_shortcuts.push(beck_core::db::RankedStat {
                    id: hotkey_label.clone(),
                    title: "Summon Beck".into(),
                    category: "shortcut".into(),
                    count: report.total_wakes,
                    icon_path: None,
                    icon_data_uri: None,
                });
            }
            if !merged_shortcuts.iter().any(|s| s.id == "↵") && report.total_actions > 0 {
                merged_shortcuts.push(beck_core::db::RankedStat {
                    id: "↵".into(),
                    title: "Execute".into(),
                    category: "shortcut".into(),
                    count: report.total_actions,
                    icon_path: None,
                    icon_data_uri: None,
                });
            }
            for alias in report.top_aliases.iter().take(3) {
                if !merged_shortcuts.iter().any(|s| s.id == alias.id) {
                    merged_shortcuts.push(beck_core::db::RankedStat {
                        id: alias.id.clone(),
                        title: alias.title.clone(),
                        category: "alias".into(),
                        count: alias.count,
                        icon_path: None,
                        icon_data_uri: None,
                    });
                }
            }
            merged_shortcuts.sort_by(|a, b| b.count.cmp(&a.count));
            merged_shortcuts.truncate(6);
            report.top_shortcuts = merged_shortcuts;
        }

        Ok(report)
    }

    pub fn record_shortcut(&self, key: &str, label: &str) {
        let trimmed = key.trim();
        if trimmed.is_empty() {
            return;
        }
        let _ = self.db.record_usage_event(UsageEventInput {
            event_type: "shortcut".into(),
            category: "shortcut".into(),
            item_id: Some(trimmed.to_string()),
            item_title: Some(if label.trim().is_empty() {
                trimmed.to_string()
            } else {
                label.trim().to_string()
            }),
            matched_alias: None,
            query_len: 0,
            frontmost_app: self.context.read().frontmost_app_name.clone(),
            elapsed_ms: 0,
        });
    }

    pub fn export_usage_stats(&self, year: Option<i32>) -> Result<String> {
        let label = year
            .map(|y| y.to_string())
            .unwrap_or_else(|| "all-time".to_string());
        let out_path = self.paths.state_dir.join(format!("wrapped-{label}.json"));
        self.db.export_usage_stats_json(year, &out_path)?;
        let path_str = out_path.to_string_lossy().to_string();
        let _ = self.platform.write_clipboard_text(&path_str);
        Ok(path_str)
    }

    pub fn export_wrapped_png(&self, year: Option<i32>, png_base64: &str) -> Result<String> {
        use base64::Engine as _;

        let label = year
            .map(|y| y.to_string())
            .unwrap_or_else(|| "all-time".to_string());
        let clean = png_base64
            .trim()
            .strip_prefix("data:image/png;base64,")
            .unwrap_or(png_base64.trim());
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(clean)
            .map_err(|e| anyhow::anyhow!("invalid wrapped PNG payload: {e}"))?;
        if bytes.len() < 8 || &bytes[..8] != b"\x89PNG\r\n\x1a\n" {
            anyhow::bail!("decoded payload is not a valid PNG image");
        }
        let target_dir = std::env::var_os("HOME")
            .map(|h| std::path::PathBuf::from(h).join("Desktop"))
            .filter(|d| d.exists())
            .unwrap_or_else(|| self.paths.state_dir.clone());
        std::fs::create_dir_all(&target_dir)?;
        let out_path = target_dir.join(format!("beck-wrapped-{label}.png"));
        std::fs::write(&out_path, bytes)?;
        let path_str = out_path.to_string_lossy().to_string();
        let _ = self.platform.write_clipboard_text(&path_str);
        Ok(path_str)
    }

    pub fn get_permissions_status(&self) -> SystemPermissionsStatus {
        let event_tap_active = self
            .event_tap_state
            .read()
            .as_ref()
            .map(|t| t.is_tap_active())
            .unwrap_or(false);
        SystemPermissionsStatus {
            accessibility_trusted: beck_platform::permissions::is_accessibility_trusted(),
            event_tap_active,
        }
    }

    pub fn complete_onboarding(&self) -> Result<()> {
        self.db.mark_onboarding_completed()
    }

    pub fn active_panel_preset(&self) -> beck_platform::panel::PanelSizePreset {
        let size = self.workspace.read().config.general.normalized_layout_size();
        beck_platform::panel::PanelSizePreset::from_layout_size(size)
    }

    pub fn get_settings(&self) -> SettingsSnapshot {
        let ws = self.workspace.read();
        let login_status = beck_platform::launch_at_login::status();
        SettingsSnapshot {
            language: ws.config.general.normalized_language().to_string(),
            theme: ws.config.general.theme.clone(),
            layout_size: ws.config.general.normalized_layout_size().to_string(),
            interface_font: ws.config.general.interface_font.clone(),
            text_font: ws.config.general.text_font.clone(),
            hotkey: ws.config.general.hotkey.clone(),
            shuangpin_scheme: ws.config.general.shuangpin_scheme.clone(),
            retention_days: ws.config.clipboard.retention_days,
            clipboard_enter_action: ws.config.clipboard.normalized_enter_action().to_string(),
            launch_at_login: login_status.is_enabled(),
            launch_at_login_status: login_status.as_str().to_string(),
            config_path: self.paths.config_file().to_string_lossy().to_string(),
        }
    }

    pub fn update_settings(
        self: &Arc<Self>,
        patch: SettingsPatch,
    ) -> Result<SettingsSnapshot> {
        let mut rebuild_needed = false;
        let mut new_hotkey: Option<String> = None;
        let mut new_layout_size: Option<String> = None;

        let mut retention_changed = false;
        let updated_login_status = if let Some(enabled) = patch.launch_at_login {
            Some(beck_platform::launch_at_login::set_enabled(enabled)?)
        } else {
            None
        };
        let snapshot = {
            let mut ws = self.workspace.write();
            if let Some(lang) = patch.language {
                let normalized = match lang.trim().to_ascii_lowercase().as_str() {
                    "zh" | "zh-cn" | "zh-hans" => Some("zh"),
                    "en" | "en-us" => Some("en"),
                    "system" => Some("system"),
                    _ => None,
                };
                if let Some(l) = normalized {
                    ws.config.general.language = l.to_string();
                }
            }
            if let Some(theme) = patch.theme {
                if matches!(theme.as_str(), "system" | "dark" | "light") {
                    ws.config.general.theme = theme;
                }
            }
            if let Some(layout) = patch.layout_size {
                let normalized = match layout.trim().to_ascii_lowercase().as_str() {
                    "compact" => Some("compact"),
                    "large" => Some("large"),
                    "default" | "medium" => Some("default"),
                    _ => None,
                };
                if let Some(sz) = normalized {
                    ws.config.general.layout_size = sz.to_string();
                    new_layout_size = Some(sz.to_string());
                }
            }
            if let Some(font) = patch.interface_font {
                let f = font.trim().to_string();
                if !f.is_empty() {
                    ws.config.general.interface_font = f;
                }
            }
            if let Some(font) = patch.text_font {
                let f = font.trim().to_string();
                if !f.is_empty() {
                    ws.config.general.text_font = f;
                }
            }
            if let Some(hotkey) = patch.hotkey {
                let hk = hotkey.trim().to_string();
                if !hk.is_empty() {
                    ws.config.general.hotkey = hk.clone();
                    new_hotkey = Some(hk);
                }
            }
            if let Some(scheme) = patch.shuangpin_scheme {
                if matches!(scheme.as_str(), "xiaohe" | "microsoft" | "none") {
                    ws.config.general.shuangpin_scheme = scheme;
                    rebuild_needed = true;
                }
            }
            if let Some(days) = patch.retention_days {
                let clamped = days.clamp(1, 3650);
                if ws.config.clipboard.retention_days != clamped {
                    ws.config.clipboard.retention_days = clamped;
                    retention_changed = true;
                }
            }
            if let Some(action) = patch.clipboard_enter_action {
                if matches!(action.as_str(), "paste" | "copy") {
                    ws.config.clipboard.enter_action = action;
                }
            }
            if let Some(login_status) = updated_login_status {
                ws.config.general.launch_at_login = login_status.is_enabled();
            }
            if self.config_load_error.lock().is_some() {
                return Err(anyhow::anyhow!(
                    "config.toml has syntax errors — fix it before saving settings"
                ));
            }
            ws.config.save(&self.paths.config_file())?;
            let login_status =
                updated_login_status.unwrap_or_else(beck_platform::launch_at_login::status);
            SettingsSnapshot {
                language: ws.config.general.normalized_language().to_string(),
                theme: ws.config.general.theme.clone(),
                layout_size: ws.config.general.normalized_layout_size().to_string(),
                interface_font: ws.config.general.interface_font.clone(),
                text_font: ws.config.general.text_font.clone(),
                hotkey: ws.config.general.hotkey.clone(),
                shuangpin_scheme: ws.config.general.shuangpin_scheme.clone(),
                retention_days: ws.config.clipboard.retention_days,
                clipboard_enter_action: ws.config.clipboard.normalized_enter_action().to_string(),
                launch_at_login: login_status.is_enabled(),
                launch_at_login_status: login_status.as_str().to_string(),
                config_path: self.paths.config_file().to_string_lossy().to_string(),
            }
        };

        if let Some(sz) = new_layout_size
            && let Some(handle) = self.app_handle.read().clone()
        {
            let preset = beck_platform::panel::PanelSizePreset::from_layout_size(&sz);
            self.record_panel_height(preset.max_height);
            let handle_ui = handle.clone();
            let _ = handle.run_on_main_thread(move || {
                if let Some(win) = handle_ui.get_webview_window("main")
                    && let Ok(ns_win) = win.ns_window()
                {
                    unsafe {
                        beck_platform::panel::reposition_panel_for_preset(
                            ns_win,
                            preset,
                            preset.max_height,
                        );
                    }
                }
            });
        }

        if let Some(hk) = new_hotkey {
            if let Some(ref tap) = *self.event_tap_state.read() {
                tap.update_hotkey(&hk);
            }
            if let Some(handle) = self.app_handle.read().clone() {
                self.register_carbon_hotkey(&handle, &hk);
            }
        }
        if rebuild_needed {
            self.rebuild_catalog();
        }
        if retention_changed {
            self.run_history_maintenance(None);
        }
        self.schedule_config_sync();
        Ok(snapshot)
    }

    fn expand_silent_snippet(&self, keyword: &str) {
        let snip = self
            .workspace
            .read()
            .snippets
            .iter()
            .find(|s| s.keyword.as_deref() == Some(keyword))
            .cloned();
        let Some(snip) = snip else {
            return;
        };
        let ctx = self.platform.harvest_context();
        let rendered = render_template(&snip.content, &ctx, &HashMap::new(), None);
        let _ = self.db.record_usage_event(UsageEventInput {
            event_type: "snippet_silent".into(),
            category: "snippet".into(),
            item_id: Some(format!("snippet:{}", snip.id)),
            item_title: Some(snip.title.clone()),
            matched_alias: Some(keyword.to_string()),
            query_len: keyword.chars().count(),
            frontmost_app: ctx.frontmost_app_name.clone(),
            elapsed_ms: 0,
        });
        let _ = beck_platform::selection::expand_abbreviation_at_cursor(
            keyword.chars().count(),
            &rendered.text,
            rendered.cursor_left_steps,
        );
    }

    pub fn invalidate_port_scan_cache(&self) {
        *self.port_scan_cache.lock() = None;
    }

    pub fn invalidate_process_scan_cache(&self) {
        *self.process_scan_cache.lock() = None;
    }

    pub fn get_running_processes_cached(&self) -> Vec<RunningProcessInfo> {
        {
            let cache = self.process_scan_cache.lock();
            if let Some((captured_at, ref procs)) = *cache
                && captured_at.elapsed() < PROCESS_SCAN_CACHE_TTL
            {
                return procs.clone();
            }
        }
        let fresh = self
            .platform
            .scan_running_processes()
            .unwrap_or_default();
        *self.process_scan_cache.lock() = Some((std::time::Instant::now(), fresh.clone()));
        fresh
    }

    fn get_listening_ports_cached(&self) -> Vec<PortProcessInfo> {
        {
            let cache = self.port_scan_cache.lock();
            if let Some((captured_at, ref ports)) = *cache
                && captured_at.elapsed() < PORT_SCAN_CACHE_TTL
            {
                return ports.clone();
            }
        }
        let fresh = self
            .platform
            .scan_listening_ports(None)
            .unwrap_or_default();
        *self.port_scan_cache.lock() = Some((std::time::Instant::now(), fresh.clone()));
        fresh
    }

    pub fn query_root(&self, query: &str) -> RootQueryResponse {
        let trimmed = query.trim();

        // Native libproc port/process mode when query starts with `:` (e.g. `:8080` or `:`)
        if let Some(rest) = trimmed.strip_prefix(':') {
            let query_part = rest.trim();
            let filter_port = query_part.parse::<u16>().ok();
            let ports = self.get_listening_ports_cached();
            let filtered: Vec<PortProcessInfo> = if query_part.is_empty() {
                ports
            } else if let Some(target_port) = filter_port {
                ports
                    .into_iter()
                    .filter(|p| p.port == target_port)
                    .collect()
            } else {
                let needle = query_part.to_ascii_lowercase();
                ports
                    .into_iter()
                    .filter(|p| {
                        p.port.to_string().contains(&needle)
                            || p.name.to_ascii_lowercase().contains(&needle)
                    })
                    .collect()
            };
            *self.active_ports.write() = filtered.clone();

            let items = filtered
                .into_iter()
                .take(10)
                .map(|p| ProjectedItem {
                    id: format!("port:{}:{}", p.pid, p.port),
                    kind: CatalogKind::Port,
                    badge: format!(":{}", p.port),
                    title: format!("{} (PID {})", p.name, p.pid),
                    subtitle: format!(
                        "{} {}:{} · {}",
                        p.protocol,
                        p.address,
                        p.port,
                        format_bytes(p.rss_bytes as usize)
                    ),
                    pinned_alias: None,
                    icon_path: None,
                    color_hex: None,
                    arg_slots: Vec::new(),
                    danger_secondary: true,
                    requires_confirmation: false,
                })
                .collect();

            return RootQueryResponse {
                calc: None,
                items,
                fallback_rows: Vec::new(),
                is_port_mode: true,
            };
        }

        // Parallel stage 2: inline zero-prefix calc (<0.3ms) + unified catalog search (<2ms)
        let calc = evaluate_inline(trimmed, &self.rates.read());
        let items = self.search.read().search(trimmed, 10);

        // Compact deterministic 2-row fallback when nothing local matched (Section 6.6)
        let fallback_rows = if calc.is_none() && items.is_empty() && !trimmed.is_empty() {
            vec![
                FallbackRow {
                    id: "fallback:web".into(),
                    kind: "web".into(),
                    title: format!("Search Web for \"{trimmed}\""),
                    subtitle: "Open in default browser".into(),
                    badge: "Web".into(),
                },
                FallbackRow {
                    id: "fallback:ai".into(),
                    kind: "ai".into(),
                    title: format!("Ask Quick AI: \"{trimmed}\""),
                    subtitle: "Stream answer in canvas".into(),
                    badge: "Prompt".into(),
                },
            ]
        } else {
            Vec::new()
        };

        RootQueryResponse {
            calc,
            items,
            fallback_rows,
            is_port_mode: false,
        }
    }

    pub fn execute_root_item(
        self: &Arc<Self>,
        app_handle: &AppHandle,
        item_id: &str,
        secondary: bool,
        manual_args: Option<HashMap<String, String>>,
        raw_query: Option<String>,
    ) -> Result<ExecuteResponse> {
        // Port killer items (`port:{pid}:{port}`)
        if let Some(rest) = item_id.strip_prefix("port:") {
            if let Some((pid_s, port_s)) = rest.split_once(':')
                && let Ok(pid) = pid_s.parse::<i32>()
            {
                self.platform.terminate_process(pid, secondary)?;
                self.invalidate_port_scan_cache();
        self.invalidate_process_scan_cache();
                let sig = if secondary { "SIGKILL" } else { "SIGTERM" };
                let _ = self.db.record_usage_event(UsageEventInput {
                    event_type: "port_kill".into(),
                    category: "port".into(),
                    item_id: Some(format!("port:{port_s}")),
                    item_title: Some(format!(":{port_s} ({sig})")),
                    matched_alias: None,
                    query_len: raw_query.as_deref().map(|q| q.chars().count()).unwrap_or(0),
                    frontmost_app: self.context.read().frontmost_app_name.clone(),
                    elapsed_ms: 0,
                });
                return Ok(ExecuteResponse::Done {
                    hide_panel: false,
                    feedback: Some(format!("Sent {sig} to PID {pid} (:{port_s})")),
                });
            }
        }

        let entry = self
            .search
            .read()
            .get_entry(item_id)
            .cloned()
            .ok_or_else(|| anyhow::anyhow!("item not found: {item_id}"))?;

        // Record Frecency + Per-Query Affinity + Rich Local Usage Event
        if let Ok(rec) = self.db.record_usage(&entry.id) {
            self.search.write().update_frecency_record(rec);
            self.schedule_s3_push();
        }
        let q_trimmed = raw_query.as_deref().unwrap_or("").trim();
        if !q_trimmed.is_empty()
            && let Ok(Some(aff)) = self.db.record_query_affinity(q_trimmed, &entry.id)
        {
            self.search.write().update_query_affinity_record(aff);
            self.schedule_s3_push();
        }
        let matched_alias = if !q_trimmed.is_empty()
            && entry
                .configured_alias
                .as_deref()
                .map(|a| a.eq_ignore_ascii_case(q_trimmed))
                .unwrap_or(false)
        {
            Some(q_trimmed.to_lowercase())
        } else {
            None
        };
        let (event_type, category) = match &entry.payload {
            CatalogPayload::App(_) => ("launch_app", "app"),
            CatalogPayload::Window(_) => ("window_tile", "window"),
            CatalogPayload::System(_) => ("system_action", "system"),
            CatalogPayload::Port(_) => ("port_kill", "port"),
            CatalogPayload::Snippet(_) => ("snippet_expand", "snippet"),
            CatalogPayload::Quicklink(_) => ("quicklink", "quicklink"),
            CatalogPayload::Prompt(_) => ("ai_run", "prompt"),
            CatalogPayload::Script(_) => ("script_run", "script"),
            CatalogPayload::OpenClipboardHistory => ("open_clipboard", "clipboard"),
            CatalogPayload::OpenSnippetsBrowser => ("open_snippets", "snippet"),
            CatalogPayload::OpenSettings => ("open_settings", "builtin"),
            CatalogPayload::OpenOnboarding => ("open_onboarding", "builtin"),
            CatalogPayload::OpenStats => ("open_stats", "builtin"),
            CatalogPayload::OpenUninstall => ("open_uninstall", "builtin"),
            CatalogPayload::OpenProcessKiller => ("open_kill_process", "builtin"),
            CatalogPayload::OpenConfigFile => ("open_config", "builtin"),
            CatalogPayload::TriggerSync => ("sync", "builtin"),
            CatalogPayload::ReloadConfig => ("reload_config", "builtin"),
            CatalogPayload::QuitApp => ("quit", "builtin"),
        };
        let _ = self.db.record_usage_event(UsageEventInput {
            event_type: event_type.into(),
            category: category.into(),
            item_id: Some(entry.id.clone()),
            item_title: Some(entry.title.clone()),
            matched_alias,
            query_len: q_trimmed.chars().count(),
            frontmost_app: self.context.read().frontmost_app_name.clone(),
            elapsed_ms: 0,
        });

        match entry.payload {
            CatalogPayload::App(app) => {
                let platform = Arc::clone(&self.platform);
                let path = app.path.clone();
                if secondary {
                    self.hide_panel_and_launch_external(
                        app_handle,
                        Some("com.apple.finder".to_string()),
                        move || {
                            if let Err(e) = platform.reveal_in_finder(&path) {
                                tracing::warn!("reveal_in_finder failed: {e}");
                            }
                        },
                    );
                } else {
                    let target_bid = app
                        .bundle_id
                        .clone()
                        .or_else(|| beck_platform::panel::bundle_id_for_target_path(&path));
                    self.hide_panel_and_launch_external(app_handle, target_bid, move || {
                        if let Err(e) = platform.launch_application(&path) {
                            tracing::warn!("launch_application failed: {e}");
                        }
                    });
                }
                Ok(ExecuteResponse::Done {
                    hide_panel: true,
                    feedback: None,
                })
            }
            CatalogPayload::Window(action) => {
                self.hide_panel(app_handle);
                std::thread::sleep(std::time::Duration::from_millis(45));
                self.platform.tile_frontmost_window(action)?;
                Ok(ExecuteResponse::Done {
                    hide_panel: true,
                    feedback: None,
                })
            }
            CatalogPayload::System(action) => {
                let hid_before = action.hide_before_execute();
                if hid_before {
                    if matches!(action, beck_core::platform_api::SystemAction::OpenTrash) {
                        let platform = Arc::clone(&self.platform);
                        self.hide_panel_and_launch_external(
                            app_handle,
                            Some("com.apple.finder".to_string()),
                            move || {
                                if let Err(e) = platform.execute_system_action(action) {
                                    tracing::warn!("open_trash failed: {e}");
                                }
                            },
                        );
                        return Ok(ExecuteResponse::Done {
                            hide_panel: true,
                            feedback: Some("Opened Trash".into()),
                        });
                    }
                    self.hide_panel_with_policy(
                        app_handle,
                        beck_platform::panel::HideFocusPolicy::YieldFocus,
                    );
                    std::thread::sleep(std::time::Duration::from_millis(35));
                }
                let outcome = self.platform.execute_system_action(action)?;
                if outcome.hide_panel && !hid_before {
                    self.hide_panel_with_policy(
                        app_handle,
                        beck_platform::panel::HideFocusPolicy::YieldFocus,
                    );
                }
                Ok(ExecuteResponse::Done {
                    hide_panel: outcome.hide_panel,
                    feedback: Some(outcome.feedback),
                })
            }
            CatalogPayload::Port(p) => {
                self.platform.terminate_process(p.pid, secondary)?;
                Ok(ExecuteResponse::Done {
                    hide_panel: false,
                    feedback: Some(format!("Terminated {} (PID {})", p.name, p.pid)),
                })
            }
            CatalogPayload::OpenClipboardHistory => Ok(ExecuteResponse::EnterSplitInspector {
                source: "clipboard".into(),
                title: "Clipboard History".into(),
            }),
            CatalogPayload::OpenSnippetsBrowser => Ok(ExecuteResponse::EnterSplitInspector {
                source: "snippets".into(),
                title: "Snippets".into(),
            }),
            CatalogPayload::OpenSettings => Ok(ExecuteResponse::EnterSettings),
            CatalogPayload::OpenOnboarding => Ok(ExecuteResponse::EnterOnboarding),
            CatalogPayload::OpenStats => Ok(ExecuteResponse::EnterStats),
            CatalogPayload::OpenUninstall => Ok(ExecuteResponse::EnterUninstall { app_id: None }),
            CatalogPayload::OpenProcessKiller => {
                self.invalidate_process_scan_cache();
                Ok(ExecuteResponse::EnterSplitInspector {
                    source: "processes".into(),
                    title: "Kill Process".into(),
                })
            }
            CatalogPayload::OpenConfigFile => {
                let cfg_path = self.paths.config_file();
                let target_bid = beck_platform::panel::bundle_id_for_target_path(&cfg_path);
                let platform = Arc::clone(&self.platform);
                self.hide_panel_and_launch_external(app_handle, target_bid, move || {
                    if let Err(e) = platform.launch_application(&cfg_path) {
                        tracing::warn!("open config failed: {e}");
                    }
                });
                Ok(ExecuteResponse::Done {
                    hide_panel: true,
                    feedback: None,
                })
            }
            CatalogPayload::ReloadConfig => {
                self.reload_workspace_config()?;
                Ok(ExecuteResponse::Done {
                    hide_panel: false,
                    feedback: Some("Configuration reloaded".into()),
                })
            }
            CatalogPayload::QuitApp => {
                app_handle.exit(0);
                Ok(ExecuteResponse::Done {
                    hide_panel: true,
                    feedback: None,
                })
            }
            CatalogPayload::TriggerSync => match self.sync_mode() {
                SyncMode::Off => Ok(ExecuteResponse::EnterSettings),
                SyncMode::Git => {
                    if let Some(ref deb) = *self.git_debouncer.read() {
                        deb.trigger_now();
                    }
                    Ok(ExecuteResponse::Done {
                        hide_panel: false,
                        feedback: Some("Git sync started".into()),
                    })
                }
                SyncMode::S3 => {
                    self.spawn_s3_sync_now(Some(app_handle.clone()), true);
                    Ok(ExecuteResponse::Done {
                        hide_panel: false,
                        feedback: Some("Encrypted sync started".into()),
                    })
                }
            },
            CatalogPayload::Snippet(snip) => {
                if !entry.arg_slots.is_empty() && manual_args.is_none() {
                    return Ok(ExecuteResponse::EnterInlineSlots {
                        item_id: entry.id,
                        title: snip.title,
                        slots: entry.arg_slots,
                    });
                }
                let ctx = self.context.read().clone();
                let args = manual_args.unwrap_or_default();
                let rendered = render_template(&snip.content, &ctx, &args, None);
                self.hide_panel(app_handle);
                if secondary {
                    self.platform.write_clipboard_text(&rendered.text)?;
                } else {
                    std::thread::sleep(std::time::Duration::from_millis(45));
                    self.platform
                        .inject_text_at_cursor(&rendered.text, rendered.cursor_left_steps)?;
                }
                Ok(ExecuteResponse::Done {
                    hide_panel: true,
                    feedback: None,
                })
            }
            CatalogPayload::Quicklink(ql) => {
                if !entry.arg_slots.is_empty() && manual_args.is_none() {
                    return Ok(ExecuteResponse::EnterInlineSlots {
                        item_id: entry.id,
                        title: ql.title,
                        slots: entry.arg_slots,
                    });
                }
                let ctx = self.context.read().clone();
                let mut encoded_args = HashMap::new();
                for (k, v) in manual_args.unwrap_or_default() {
                    let enc = percent_encoding::utf8_percent_encode(
                        &v,
                        percent_encoding::NON_ALPHANUMERIC,
                    )
                    .to_string();
                    encoded_args.insert(k, enc);
                }
                let rendered = render_template(&ql.url_template, &ctx, &encoded_args, None);
                if secondary {
                    self.hide_panel(app_handle);
                    self.platform.write_clipboard_text(&rendered.text)?;
                } else {
                    let target_bid = beck_platform::panel::bundle_id_for_url(&rendered.text);
                    let platform = Arc::clone(&self.platform);
                    let url = rendered.text;
                    self.hide_panel_and_launch_external(app_handle, target_bid, move || {
                        if let Err(e) = platform.open_url(&url) {
                            tracing::warn!("open_url failed: {e}");
                        }
                    });
                }
                Ok(ExecuteResponse::Done {
                    hide_panel: true,
                    feedback: None,
                })
            }
            CatalogPayload::Prompt(prompt) => {
                self.launch_prompt_stream(app_handle, prompt, raw_query, false, None)
            }
            CatalogPayload::Script(script) => {
                if !script.args.is_empty() && manual_args.is_none() {
                    return Ok(ExecuteResponse::EnterInlineSlots {
                        item_id: entry.id,
                        title: script.title,
                        slots: script.args,
                    });
                }
                let run_id = uuid::Uuid::new_v4().to_string();
                let args = manual_args.unwrap_or_default();
                let stdin_payload = self
                    .context
                    .read()
                    .selected_text
                    .clone()
                    .or_else(|| self.context.read().clipboard_text.clone());

                let (tx, rx) = mpsc::unbounded_channel();
                self.active_script_items.write().clear();
                self.forward_stream_events(app_handle.clone(), rx, script.mode == ScriptMode::List);
                self.runner
                    .spawn_script(run_id.clone(), script.clone(), args, stdin_payload, tx);

                match script.mode {
                    ScriptMode::List => Ok(ExecuteResponse::EnterSplitInspector {
                        source: "script".into(),
                        title: script.title,
                    }),
                    ScriptMode::Stream | ScriptMode::Silent => Ok(ExecuteResponse::EnterStreamCanvas {
                        run_id,
                        prompt_id: format!("script:{}", script.id),
                        title: script.title,
                        context_badge: format!("Script · {}", script.id),
                        provider_label: "local script".into(),
                        output_mode: PromptOutputMode::Canvas,
                        has_fallback: false,
                    }),
                }
            }
        }
    }

    pub fn launch_prompt_stream(
        self: &Arc<Self>,
        app_handle: &AppHandle,
        prompt: PromptDef,
        arg_override: Option<String>,
        use_fallback: bool,
        followup_body: Option<String>,
    ) -> Result<ExecuteResponse> {
        let ws = self.workspace.read();
        let provider_name = if use_fallback {
            prompt
                .fallback_provider
                .as_deref()
                .unwrap_or(&prompt.provider)
        } else {
            &prompt.provider
        };
        let provider = ws
            .config
            .ai
            .providers
            .get(provider_name)
            .cloned()
            .ok_or_else(|| {
                anyhow::anyhow!("AI provider '{provider_name}' not configured in config.toml")
            })?;
        let model_override = if use_fallback {
            prompt
                .fallback_model
                .clone()
                .or_else(|| provider.fallback_model.clone())
        } else {
            prompt.model.clone()
        };
        drop(ws);

        let ctx = self.context.read().clone();
        let (input_text, source_desc) = if let Some(ref f) = followup_body {
            (f.clone(), "Follow-up".to_string())
        } else {
            match prompt.input {
                PromptInputSource::Selection => {
                    let sel = ctx
                        .selected_text
                        .clone()
                        .or_else(|| beck_platform::selection::capture_selected_text(true))
                        .unwrap_or_default();
                    let n = sel.chars().count();
                    (sel, format!("Selection {n} chars"))
                }
                PromptInputSource::Args => {
                    let txt = arg_override.unwrap_or_default();
                    let n = txt.chars().count();
                    (txt, format!("Input {n} chars"))
                }
                PromptInputSource::SelectionOrClipboard => {
                    if let Some(sel) = ctx.selected_text.clone().filter(|s| !s.is_empty()) {
                        let n = sel.chars().count();
                        (sel, format!("Selection {n} chars"))
                    } else if let Some(cb) = ctx.clipboard_text.clone().filter(|s| !s.is_empty()) {
                        let n = cb.chars().count();
                        (cb, format!("Clipboard {n} chars"))
                    } else {
                        let txt = arg_override.unwrap_or_default();
                        let n = txt.chars().count();
                        (txt, format!("Input {n} chars"))
                    }
                }
            }
        };

        self.last_prompt_input
            .write()
            .insert(prompt.id.clone(), input_text.clone());

        let rendered = if followup_body.is_some() {
            input_text
        } else {
            render_template(&prompt.body, &ctx, &HashMap::new(), Some(&input_text)).text
        };

        let api_key = resolve_provider_api_key(&provider, &self.platform);
        let run_id = uuid::Uuid::new_v4().to_string();
        let context_badge = format!("{} · {}", prompt.title, source_desc);
        let model_label = model_override
            .clone()
            .or(provider.default_model.clone())
            .unwrap_or_else(|| provider.kind.clone());
        let provider_label = format!("{} · {}", provider_name, model_label);
        let has_fallback = prompt.fallback_provider.is_some()
            || prompt.fallback_model.is_some()
            || provider.fallback_model.is_some();

        let (tx, rx) = mpsc::unbounded_channel();
        self.forward_stream_events(app_handle.clone(), rx, false);
        self.runner.spawn_ai_prompt(
            run_id.clone(),
            prompt.clone(),
            provider,
            model_override,
            rendered,
            context_badge.clone(),
            api_key,
            tx,
        );

        Ok(ExecuteResponse::EnterStreamCanvas {
            run_id,
            prompt_id: prompt.id,
            title: prompt.title,
            context_badge,
            provider_label,
            output_mode: prompt.output,
            has_fallback,
        })
    }

    fn forward_stream_events(
        self: &Arc<Self>,
        app_handle: AppHandle,
        mut rx: mpsc::UnboundedReceiver<StreamEvent>,
        collect_script_items: bool,
    ) {
        let d = Arc::clone(self);
        self.rt.spawn(async move {
            while let Some(ev) = rx.recv().await {
                if collect_script_items
                    && let StreamEvent::ScriptItem { ref item, .. } = ev
                {
                    d.active_script_items.write().push(item.clone());
                }
                let _ = app_handle.emit("beck:stream", &ev);
            }
        });
    }

    pub fn query_split_items(
        &self,
        source: &str,
        query: &str,
        kind_filter: Option<&str>,
    ) -> Result<Vec<SplitListItem>> {
        let q = query.trim().to_ascii_lowercase();
        match source {
            "clipboard" => {
                let entries = self.db.list_clipboard_filtered(query, kind_filter, 200)?;
                Ok(entries
                    .into_iter()
                    .map(|e| SplitListItem {
                        id: e.id,
                        title: e.text_preview,
                        subtitle: e.source_app_name.unwrap_or_else(|| e.kind.as_str().into()),
                        kind: e.kind.as_str().to_string(),
                        color_hex: e.color_hex,
                        pinned: e.pinned,
                        time_label: relative_time_label(e.updated_ms),
                    })
                    .collect())
            }
            "snippets" => {
                let ws = self.workspace.read();
                Ok(ws
                    .snippets
                    .iter()
                    .filter(|s| {
                        q.is_empty()
                            || s.title.to_ascii_lowercase().contains(&q)
                            || s.keyword
                                .as_deref()
                                .unwrap_or("")
                                .to_ascii_lowercase()
                                .contains(&q)
                            || s.content.to_ascii_lowercase().contains(&q)
                    })
                    .map(|s| SplitListItem {
                        id: s.id.clone(),
                        title: s.title.clone(),
                        subtitle: s.keyword.clone().unwrap_or_else(|| "Snippet".into()),
                        kind: "snippet".into(),
                        color_hex: None,
                        pinned: false,
                        time_label: s.alias.clone().unwrap_or_default(),
                    })
                    .collect())
            }
            "script" => {
                let items = self.active_script_items.read();
                Ok(items
                    .iter()
                    .filter(|i| {
                        q.is_empty()
                            || i.title.to_ascii_lowercase().contains(&q)
                            || i.subtitle
                                .as_deref()
                                .unwrap_or("")
                                .to_ascii_lowercase()
                                .contains(&q)
                    })
                    .map(|i| SplitListItem {
                        id: i.id.clone(),
                        title: i.title.clone(),
                        subtitle: i.subtitle.clone().unwrap_or_default(),
                        kind: "script".into(),
                        color_hex: None,
                        pinned: false,
                        time_label: String::new(),
                    })
                    .collect())
            }
            "processes" => {
                let procs = self.get_running_processes_cached();
                let tokens: Vec<&str> = q.split_whitespace().collect();
                Ok(procs
                    .into_iter()
                    .filter(|p| {
                        if tokens.is_empty() {
                            return true;
                        }
                        let pid_str = p.pid.to_string();
                        let name_l = p.name.to_ascii_lowercase();
                        let path_l = p
                            .command_path
                            .as_deref()
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        let cmd_l = p
                            .command_line
                            .as_deref()
                            .unwrap_or("")
                            .to_ascii_lowercase();
                        tokens.iter().all(|tok| {
                            name_l.contains(tok)
                                || pid_str.contains(tok)
                                || path_l.contains(tok)
                                || cmd_l.contains(tok)
                        })
                    })
                    .map(|p| SplitListItem {
                        id: format!("proc:{}", p.pid),
                        title: p.name,
                        subtitle: p
                            .command_path
                            .unwrap_or_else(|| format!("PID {}", p.pid)),
                        kind: "process".into(),
                        color_hex: None,
                        pinned: false,
                        time_label: format!(
                            "PID {} · {}",
                            p.pid,
                            format_bytes(p.rss_bytes as usize)
                        ),
                    })
                    .collect())
            }
            _ => Ok(Vec::new()),
        }
    }

    pub async fn get_split_preview(
        &self,
        source: &str,
        item_id: &str,
    ) -> Result<Option<SplitPreviewResponse>> {
        match source {
            "clipboard" => {
                let Some(entry) = self.db.get_clipboard_item(item_id)? else {
                    return Ok(None);
                };
                // Lazy-fetch missing blob from encrypted S3 if synced from another Mac
                if let Some(ref hash) = entry.blob_hash
                    && !self.db.blobs().exists(hash)
                {
                    let _ = self.try_fetch_remote_blob(hash).await;
                }
                Ok(Some(self.build_clipboard_preview(&entry)?))
            }
            "snippets" => {
                let ws = self.workspace.read();
                let Some(snip) = ws.snippets.iter().find(|s| s.id == item_id) else {
                    return Ok(None);
                };
                Ok(Some(SplitPreviewResponse {
                    id: snip.id.clone(),
                    body: SplitPreviewBody::Text {
                        content: snip.content.clone(),
                        language: detect_code_language(&snip.content),
                    },
                    meta: SplitPreviewMeta {
                        source_label: snip
                            .keyword
                            .clone()
                            .unwrap_or_else(|| "Panel Snippet".into()),
                        time_label: snip
                            .source_path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .to_string(),
                        size_label: format!("{} chars", snip.content.chars().count()),
                    },
                }))
            }
            "script" => {
                let items = self.active_script_items.read();
                let Some(item) = items.iter().find(|i| i.id == item_id) else {
                    return Ok(None);
                };
                let preview_text = item
                    .preview
                    .clone()
                    .or_else(|| item.value.clone())
                    .unwrap_or_else(|| item.title.clone());
                Ok(Some(SplitPreviewResponse {
                    id: item.id.clone(),
                    body: SplitPreviewBody::Markdown {
                        content: preview_text.clone(),
                    },
                    meta: SplitPreviewMeta {
                        source_label: "Script Output".into(),
                        time_label: item.subtitle.clone().unwrap_or_default(),
                        size_label: format!("{} chars", preview_text.chars().count()),
                    },
                }))
            }
            "processes" => {
                let Some(pid_s) = item_id.strip_prefix("proc:") else {
                    return Ok(None);
                };
                let Ok(pid) = pid_s.parse::<i32>() else {
                    return Ok(None);
                };
                let procs = self.get_running_processes_cached();
                let Some(proc_info) = procs.into_iter().find(|p| p.pid == pid) else {
                    return Ok(None);
                };
                let mut md = format!("### {}\n\n", proc_info.name);
                if let Some(ref path) = proc_info.command_path {
                    md.push_str(&format!("**Executable**\n\n`{path}`\n\n"));
                }
                if let Some(ref cmdline) = proc_info.command_line {
                    md.push_str(&format!("**Command Line**\n\n```\n{cmdline}\n```\n"));
                }
                Ok(Some(SplitPreviewResponse {
                    id: item_id.to_string(),
                    body: SplitPreviewBody::Markdown { content: md },
                    meta: SplitPreviewMeta {
                        source_label: format!("PID {} (PPID {})", proc_info.pid, proc_info.ppid),
                        time_label: format_bytes(proc_info.rss_bytes as usize),
                        size_label: format!("{} threads", proc_info.threads.max(1)),
                    },
                }))
            }
            _ => Ok(None),
        }
    }

    fn build_clipboard_preview(&self, entry: &ClipboardEntry) -> Result<SplitPreviewResponse> {
        let source_label = entry
            .source_app_name
            .clone()
            .or_else(|| entry.source_bundle_id.clone())
            .unwrap_or_else(|| "System".into());
        let time_label = relative_time_label(entry.updated_ms);

        match entry.kind {
            ClipboardKind::Image => {
                let w = entry.image_width.unwrap_or(0);
                let h = entry.image_height.unwrap_or(0);
                let data_uri = if let Some(ref hash) = entry.blob_hash
                    && let Ok(bytes) = self.db.blobs().get_bytes(hash)
                {
                    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
                    format!("data:image/png;base64,{b64}")
                } else {
                    String::new()
                };
                let size_label = format!("{w} × {h} px · {}", format_bytes(entry.byte_size));
                Ok(SplitPreviewResponse {
                    id: entry.id.clone(),
                    body: SplitPreviewBody::Image {
                        data_uri,
                        width: w,
                        height: h,
                        size_label: size_label.clone(),
                    },
                    meta: SplitPreviewMeta {
                        source_label,
                        time_label,
                        size_label,
                    },
                })
            }
            ClipboardKind::Color => {
                let full = self.db.load_clipboard_full_text(entry)?;
                let parsed = parse_color(&full)
                    .or_else(|| entry.color_hex.as_deref().and_then(parse_color))
                    .unwrap_or_else(|| ParsedColor::from_rgba(128, 128, 128, 1.0));
                Ok(SplitPreviewResponse {
                    id: entry.id.clone(),
                    body: SplitPreviewBody::Color { color: parsed },
                    meta: SplitPreviewMeta {
                        source_label,
                        time_label,
                        size_label: entry.color_hex.clone().unwrap_or_default(),
                    },
                })
            }
            _ => {
                let full = self.db.load_clipboard_full_text(entry)?;
                let chars = full.chars().count();
                let lang = detect_code_language(&full);
                Ok(SplitPreviewResponse {
                    id: entry.id.clone(),
                    body: SplitPreviewBody::Text {
                        content: full,
                        language: lang,
                    },
                    meta: SplitPreviewMeta {
                        source_label,
                        time_label,
                        size_label: format!("{chars} chars · {}", format_bytes(entry.byte_size)),
                    },
                })
            }
        }
    }

    pub fn get_secondary_actions(&self, source: &str, item_id: &str) -> Vec<SecondaryAction> {
        let mut actions = Vec::new();
        match source {
            "clipboard" => {
                if self.workspace.read().config.clipboard.is_copy_on_enter() {
                    actions.push(SecondaryAction {
                        id: "copy".into(),
                        title: "Copy to Clipboard".into(),
                        shortcut: Some("↵".into()),
                        danger: false,
                    });
                    actions.push(SecondaryAction {
                        id: "inject".into(),
                        title: "Paste to Active App".into(),
                        shortcut: Some("⌘↵".into()),
                        danger: false,
                    });
                } else {
                    actions.push(SecondaryAction {
                        id: "inject".into(),
                        title: "Paste to Active App".into(),
                        shortcut: Some("↵".into()),
                        danger: false,
                    });
                    actions.push(SecondaryAction {
                        id: "copy".into(),
                        title: "Copy to Clipboard".into(),
                        shortcut: Some("⌘↵".into()),
                        danger: false,
                    });
                }
                if let Ok(Some(entry)) = self.db.get_clipboard_item(item_id) {
                    if entry.kind == ClipboardKind::Url {
                        actions.push(SecondaryAction {
                            id: "open_url".into(),
                            title: "Open URL".into(),
                            shortcut: Some("⌘O".into()),
                            danger: false,
                        });
                    }
                    if entry.kind == ClipboardKind::Color {
                        for fmt in ["HEX", "RGB", "HSL", "OKLCH"] {
                            actions.push(SecondaryAction {
                                id: format!("copy_color:{}", fmt.to_lowercase()),
                                title: format!("Copy as {fmt}"),
                                shortcut: None,
                                danger: false,
                            });
                        }
                    }
                    actions.push(SecondaryAction {
                        id: "toggle_pin".into(),
                        title: if entry.pinned {
                            "Unpin Entry".into()
                        } else {
                            "Pin Entry".into()
                        },
                        shortcut: Some("⌘P".into()),
                        danger: false,
                    });
                }
                actions.push(SecondaryAction {
                    id: "delete".into(),
                    title: "Delete from History".into(),
                    shortcut: Some("⌘⌫".into()),
                    danger: true,
                });
                actions.push(SecondaryAction {
                    id: "clear_unpinned".into(),
                    title: "Clear Unpinned History".into(),
                    shortcut: None,
                    danger: true,
                });
            }
            "snippets" => {
                actions.push(SecondaryAction {
                    id: "inject".into(),
                    title: "Insert at Cursor".into(),
                    shortcut: Some("↵".into()),
                    danger: false,
                });
                actions.push(SecondaryAction {
                    id: "copy".into(),
                    title: "Copy Expanded Text".into(),
                    shortcut: Some("⌘↵".into()),
                    danger: false,
                });
                actions.push(SecondaryAction {
                    id: "open_source".into(),
                    title: "Edit Snippet File".into(),
                    shortcut: Some("⌘E".into()),
                    danger: false,
                });
                actions.push(SecondaryAction {
                    id: "pin_alias".into(),
                    title: "Pin / Modify Alias…".into(),
                    shortcut: None,
                    danger: false,
                });
            }
            "script" => {
                if let Some(item) = self
                    .active_script_items
                    .read()
                    .iter()
                    .find(|i| i.id == item_id)
                {
                    for act in &item.actions {
                        actions.push(SecondaryAction {
                            id: format!("script_action:{}", act.id),
                            title: act.title.clone(),
                            shortcut: act.shortcut.clone(),
                            danger: false,
                        });
                    }
                }
                actions.push(SecondaryAction {
                    id: "copy".into(),
                    title: "Copy Value".into(),
                    shortcut: Some("⌘↵".into()),
                    danger: false,
                });
            }
            "processes" => {
                actions.push(SecondaryAction {
                    id: "kill_term".into(),
                    title: "Terminate Process (SIGTERM)".into(),
                    shortcut: Some("↵".into()),
                    danger: false,
                });
                actions.push(SecondaryAction {
                    id: "kill_force".into(),
                    title: "Force Kill (SIGKILL)".into(),
                    shortcut: Some("⌘↵".into()),
                    danger: true,
                });
                actions.push(SecondaryAction {
                    id: "copy_pid".into(),
                    title: "Copy PID".into(),
                    shortcut: None,
                    danger: false,
                });
                if let Some(pid) = item_id
                    .strip_prefix("proc:")
                    .and_then(|s| s.parse::<i32>().ok())
                    && self
                        .get_running_processes_cached()
                        .iter()
                        .any(|p| p.pid == pid && p.command_path.is_some())
                {
                    actions.push(SecondaryAction {
                        id: "copy_proc_path".into(),
                        title: "Copy Executable Path".into(),
                        shortcut: None,
                        danger: false,
                    });
                    actions.push(SecondaryAction {
                        id: "reveal_proc_finder".into(),
                        title: "Reveal in Finder".into(),
                        shortcut: None,
                        danger: false,
                    });
                }
                actions.push(SecondaryAction {
                    id: "refresh_processes".into(),
                    title: "Refresh Process List".into(),
                    shortcut: Some("⌘R".into()),
                    danger: false,
                });
            }
            _ => {
                // Root list items
                if item_id.starts_with("port:") {
                    actions.push(SecondaryAction {
                        id: "kill_term".into(),
                        title: "Terminate Process (SIGTERM)".into(),
                        shortcut: Some("↵".into()),
                        danger: false,
                    });
                    actions.push(SecondaryAction {
                        id: "kill_force".into(),
                        title: "Force Kill (SIGKILL)".into(),
                        shortcut: Some("⌘↵".into()),
                        danger: true,
                    });
                    actions.push(SecondaryAction {
                        id: "copy_pid".into(),
                        title: "Copy PID".into(),
                        shortcut: None,
                        danger: false,
                    });
                } else if let Some(entry) = self.search.read().get_entry(item_id).cloned() {
                    match entry.payload {
                        CatalogPayload::App(_) => {
                            actions.push(SecondaryAction {
                                id: "launch".into(),
                                title: "Open Application".into(),
                                shortcut: Some("↵".into()),
                                danger: false,
                            });
                            actions.push(SecondaryAction {
                                id: "reveal_finder".into(),
                                title: "Reveal in Finder".into(),
                                shortcut: Some("⌘↵".into()),
                                danger: false,
                            });
                            actions.push(SecondaryAction {
                                id: "copy_path".into(),
                                title: "Copy File Path".into(),
                                shortcut: Some("⌘⇧C".into()),
                                danger: false,
                            });
                            actions.push(SecondaryAction {
                                id: "open_terminal".into(),
                                title: "Open Directory in Terminal".into(),
                                shortcut: None,
                                danger: false,
                            });
                            actions.push(SecondaryAction {
                                id: "force_quit".into(),
                                title: "Force Quit".into(),
                                shortcut: None,
                                danger: true,
                            });
                            actions.push(SecondaryAction {
                                id: "uninstall_app".into(),
                                title: "Uninstall Application…".into(),
                                shortcut: Some("⌘⌫".into()),
                                danger: true,
                            });
                        }
                        CatalogPayload::Prompt(_) | CatalogPayload::Script(_) | CatalogPayload::Snippet(_) => {
                            actions.push(SecondaryAction {
                                id: "open_source".into(),
                                title: "Open Source File".into(),
                                shortcut: Some("⌘E".into()),
                                danger: false,
                            });
                        }
                        _ => {}
                    }
                    actions.push(SecondaryAction {
                        id: "pin_alias".into(),
                        title: "Pin / Modify Alias…".into(),
                        shortcut: None,
                        danger: false,
                    });
                    actions.push(SecondaryAction {
                        id: "open_config".into(),
                        title: "Open config.toml".into(),
                        shortcut: None,
                        danger: false,
                    });
                }
            }
        }
        actions
    }

    pub fn sync_mode(&self) -> SyncMode {
        self.workspace.read().config.sync.effective_mode()
    }

    pub fn app_handle_clone(&self) -> Option<AppHandle> {
        self.app_handle.read().clone()
    }

    pub fn suppress_config_watcher(&self, duration_ms: u64) {
        self.config_watcher_suppressor
            .extend_cooldown_ms(duration_ms);
    }

    pub fn schedule_config_sync(&self) {
        match self.sync_mode() {
            SyncMode::Git => {
                if let Some(ref deb) = *self.git_debouncer.read() {
                    deb.schedule_sync();
                }
            }
            SyncMode::S3 => self.schedule_s3_push(),
            SyncMode::Off => {}
        }
        self.account.notify_local_change_if_configured();
    }

    pub fn invalidate_s3_engine(&self) {
        *self.cached_s3_engine.write() = None;
    }

    pub fn schedule_s3_push(&self) {
        if self.sync_mode() == SyncMode::S3 {
            self.s3_push_notify.notify_one();
        }
    }

    fn resolve_s3_credentials(
        &self,
        cfg: &beck_core::config::S3SyncConfig,
    ) -> Result<S3Credentials> {
        let access_key = resolve_secret_from_keychain_or_env(
            &self.platform,
            &cfg.access_key_keychain,
            &cfg.access_key_env,
        )
        .ok_or_else(|| {
            anyhow::anyhow!(
                "S3 Access Key not configured (save in Settings → Sync or set env {})",
                cfg.access_key_env
            )
        })?;
        let secret_key = resolve_secret_from_keychain_or_env(
            &self.platform,
            &cfg.secret_key_keychain,
            &cfg.secret_key_env,
        )
        .ok_or_else(|| {
            anyhow::anyhow!(
                "S3 Secret Key not configured (save in Settings → Sync or set env {})",
                cfg.secret_key_env
            )
        })?;
        Ok(S3Credentials {
            access_key,
            secret_key,
        })
    }

    fn has_s3_credentials(&self, cfg: &beck_core::config::S3SyncConfig) -> bool {
        self.resolve_s3_credentials(cfg).is_ok()
    }

    fn has_s3_master_key(&self, cfg: &beck_core::config::S3SyncConfig) -> bool {
        matches!(
            self.platform.keychain_get(&cfg.keychain_master_key),
            Ok(Some(bytes)) if bytes.len() == KEY_LEN
        )
    }

    fn get_or_build_s3_engine(&self) -> Result<Option<Arc<S3SyncEngine>>> {
        if self.sync_mode() != SyncMode::S3 {
            return Ok(None);
        }
        let cfg = self.workspace.read().config.sync.s3.clone();
        if let Some(cached) = self.cached_s3_engine.read().clone() {
            return Ok(Some(cached));
        }
        let creds = self.resolve_s3_credentials(&cfg)?;
        let key_bytes = match self.platform.keychain_get(&cfg.keychain_master_key)? {
            Some(bytes) if bytes.len() == KEY_LEN => bytes,
            _ => {
                return Err(anyhow::anyhow!(
                    "Sync passphrase not set (open Settings → Sync to set passphrase)"
                ));
            }
        };
        let mut key = [0u8; KEY_LEN];
        key.copy_from_slice(&key_bytes[..KEY_LEN]);
        let engine = Arc::new(S3SyncEngine::new(&cfg, creds, key)?);
        *self.cached_s3_engine.write() = Some(Arc::clone(&engine));
        Ok(Some(engine))
    }

    pub fn trigger_wake_s3_sync(self: &Arc<Self>, app_handle: AppHandle) {
        if self.sync_mode() != SyncMode::S3 {
            return;
        }
        let failures = self
            .s3_consecutive_failures
            .load(std::sync::atomic::Ordering::Relaxed);
        let min_cooldown_secs = 30u64.saturating_mul(1u64 << failures.min(4));
        {
            let mut last = self.s3_last_pull_at.lock();
            if last.elapsed() < std::time::Duration::from_secs(min_cooldown_secs) {
                return;
            }
            *last = std::time::Instant::now();
        }
        self.spawn_s3_sync_now(Some(app_handle), false);
    }

    pub fn spawn_s3_sync_now(self: &Arc<Self>, app_handle: Option<AppHandle>, manual: bool) {
        if !manual && self.sync_mode() != SyncMode::S3 {
            return;
        }
        let d = Arc::clone(self);
        self.rt.spawn(async move {
            d.run_s3_sync_internal(app_handle, manual).await;
        });
    }

    async fn run_s3_sync_internal(self: &Arc<Self>, app_handle: Option<AppHandle>, manual: bool) {
        let _guard = self.s3_sync_lock.lock().await;
        *self.s3_last_pull_at.lock() = std::time::Instant::now();
        let _suppress_guard = self
            .config_watcher_suppressor
            .guard(POST_SYNC_WATCHER_COOLDOWN_MS);

        let res = match self.get_or_build_s3_engine() {
            Ok(Some(engine)) => {
                engine
                    .sync_once(&self.db, Some(&self.paths.config_dir))
                    .await
            }
            Ok(None) => {
                if manual {
                    Err(anyhow::anyhow!("S3 sync is not selected"))
                } else {
                    return;
                }
            }
            Err(e) => Err(e),
        };

        let handle = app_handle.or_else(|| self.app_handle.read().clone());

        match res {
            Ok(summary) => {
                self.s3_consecutive_failures
                    .store(0, std::sync::atomic::Ordering::Relaxed);
                *self.s3_last_sync_ms.lock() = Some(beck_core::hlc::current_unix_ms());
                *self.s3_last_error.lock() = None;

                if summary.touched_config {
                    self.suppress_config_watcher(2000);
                    let _ = self.reload_workspace_config();
                    if let Some(ref h) = handle {
                        let _ = h.emit("beck:catalog-updated", ());
                    }
                }
                if summary.touched_search {
                    let mut search = self.search.write();
                    if let Ok(aliases) = self.db.load_pinned_aliases() {
                        search.set_pinned_aliases(aliases);
                    }
                    if let Ok(frec) = self.db.load_all_frecency() {
                        search.set_frecency(frec);
                    }
                    if let Ok(aff) = self.db.load_all_query_affinity() {
                        search.set_query_affinity(aff);
                    }
                    drop(search);
                    if let Some(ref h) = handle {
                        let _ = h.emit("beck:catalog-updated", ());
                    }
                }
                if summary.touched_clipboard
                    && let Some(ref h) = handle
                {
                    let _ = h.emit("beck:clipboard-updated", ());
                }
                if let Some(ref h) = handle
                    && (manual || summary.pushed_ops > 0 || summary.pulled_ops > 0)
                {
                    let message = if summary.pushed_ops == 0 && summary.pulled_ops == 0 {
                        "Sync up to date".to_string()
                    } else {
                        format!(
                            "Synced ↑{} ↓{} ops",
                            summary.pushed_ops, summary.pulled_ops
                        )
                    };
                    let _ = h.emit(
                        "beck:feedback",
                        FooterFeedbackEvent {
                            message,
                            is_error: false,
                        },
                    );
                }
            }
            Err(e) => {
                let failures = self
                    .s3_consecutive_failures
                    .fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                    + 1;
                let msg = e.to_string();
                *self.s3_last_error.lock() = Some(msg.clone());
                tracing::warn!("S3 sync failed (attempt {failures}): {msg}");
                if let Some(ref h) = handle
                    && (manual || failures == 1)
                {
                    let _ = h.emit(
                        "beck:feedback",
                        FooterFeedbackEvent {
                            message: format!("Sync error: {msg}"),
                            is_error: true,
                        },
                    );
                }
            }
        }
    }

    pub async fn try_fetch_remote_blob(&self, hash: &str) -> Result<bool> {
        let Some(engine) = self.get_or_build_s3_engine()? else {
            return Ok(false);
        };
        engine.fetch_blob_lazy(hash, self.db.blobs()).await
    }

    pub fn get_sync_status(&self) -> SyncStatusSnapshot {
        let ws = self.workspace.read();
        let mode = ws.config.sync.effective_mode();
        let git = &ws.config.sync.git;
        let s3 = &ws.config.sync.s3;
        let (last_sync_ms, last_error) = match mode {
            SyncMode::Git => (
                *self.git_last_sync_ms.lock(),
                self.git_last_error.lock().clone(),
            ),
            SyncMode::S3 => (
                *self.s3_last_sync_ms.lock(),
                self.s3_last_error.lock().clone(),
            ),
            SyncMode::Off => (None, None),
        };
        SyncStatusSnapshot {
            mode: mode.as_str().to_string(),
            device_id: self.db.device_id().to_string(),
            last_sync_ms,
            last_error,
            git_remote: git.remote.clone(),
            git_branch: git.branch.clone(),
            git_repo_initialized: self.paths.config_dir.join(".git").exists(),
            s3_endpoint: s3.endpoint.clone(),
            s3_region: s3.region.clone(),
            s3_bucket: s3.bucket.clone(),
            s3_prefix: s3.prefix.clone(),
            s3_has_credentials: self.has_s3_credentials(s3),
            s3_has_master_key: self.has_s3_master_key(s3),
            s3_pending_ops: self.db.pending_sync_ops_count().unwrap_or(0),
        }
    }

    pub fn update_sync_config(
        self: &Arc<Self>,
        patch: SyncConfigPatch,
    ) -> Result<SyncStatusSnapshot> {
        {
            let mut ws = self.workspace.write();
            if let Some(ref mode_str) = patch.mode {
                let next_mode = SyncMode::from_str(mode_str);
                ws.config.sync.mode = next_mode;
                ws.config.sync.git.enabled = next_mode == SyncMode::Git;
                ws.config.sync.s3.enabled = next_mode == SyncMode::S3;
            }
            if let Some(v) = patch.git_remote {
                let s = v.trim().to_string();
                if !s.is_empty() {
                    ws.config.sync.git.remote = s;
                }
            }
            if let Some(v) = patch.git_branch {
                let s = v.trim().to_string();
                if !s.is_empty() {
                    ws.config.sync.git.branch = s;
                }
            }
            if let Some(v) = patch.s3_endpoint {
                ws.config.sync.s3.endpoint = v.trim().to_string();
            }
            if let Some(v) = patch.s3_region {
                let s = v.trim().to_string();
                ws.config.sync.s3.region = if s.is_empty() { "auto".into() } else { s };
            }
            if let Some(v) = patch.s3_bucket {
                ws.config.sync.s3.bucket = v.trim().to_string();
            }
            if let Some(v) = patch.s3_prefix {
                let s = v.trim().to_string();
                ws.config.sync.s3.prefix = if s.is_empty() { "beck/".into() } else { s };
            }
            if self.config_load_error.lock().is_some() {
                return Err(anyhow::anyhow!(
                    "config.toml has syntax errors — fix it before saving sync settings"
                ));
            }
            ws.config.save(&self.paths.config_file())?;
        }
        self.invalidate_s3_engine();
        self.s3_consecutive_failures
            .store(0, std::sync::atomic::Ordering::Relaxed);
        *self.git_last_error.lock() = None;
        *self.s3_last_error.lock() = None;
        Ok(self.get_sync_status())
    }

    pub fn save_s3_credentials(&self, access_key: &str, secret_key: &str) -> Result<String> {
        let ak = access_key.trim();
        let sk = secret_key.trim();
        if ak.is_empty() || sk.is_empty() {
            return Err(anyhow::anyhow!("Access Key and Secret Key are both required"));
        }
        let cfg = self.workspace.read().config.sync.s3.clone();
        self.platform
            .keychain_set(&cfg.access_key_keychain, ak.as_bytes())?;
        self.platform
            .keychain_set(&cfg.secret_key_keychain, sk.as_bytes())?;
        self.invalidate_s3_engine();
        self.s3_consecutive_failures
            .store(0, std::sync::atomic::Ordering::Relaxed);
        *self.s3_last_error.lock() = None;
        Ok("S3 credentials saved to macOS Keychain".into())
    }

    /// Initializes or verifies the cross-device Argon2id master key against `{prefix}meta/kdf.json`
    /// in the configured S3/R2 bucket and stores the derived 256-bit key in macOS Keychain.
    pub async fn setup_sync_passphrase(self: &Arc<Self>, passphrase: &str) -> Result<String> {
        let cfg = self.workspace.read().config.sync.s3.clone();
        let creds = self.resolve_s3_credentials(&cfg)?;
        let client = S3Client::new(&cfg, creds)?;

        let (key, msg) = if let Some(existing_meta) = client.fetch_kdf_metadata(&cfg.prefix).await?
        {
            let derived = derive_and_verify_key(passphrase, &existing_meta)?;
            (derived, "Passphrase verified & key saved to Keychain")
        } else {
            let (meta, derived) = create_kdf_metadata(passphrase)?;
            client.put_kdf_metadata(&cfg.prefix, &meta).await?;
            (derived, "Vault initialized & key saved to Keychain")
        };

        self.platform.keychain_set(&cfg.keychain_master_key, &key)?;
        self.invalidate_s3_engine();
        self.s3_consecutive_failures
            .store(0, std::sync::atomic::Ordering::Relaxed);
        *self.s3_last_error.lock() = None;

        if self.sync_mode() == SyncMode::S3 {
            self.spawn_s3_sync_now(self.app_handle.read().clone(), false);
        }
        Ok(msg.into())
    }

    pub fn trigger_sync_now(self: &Arc<Self>) -> Result<String> {
        let handle = self.app_handle.read().clone();
        match self.sync_mode() {
            SyncMode::Off => Err(anyhow::anyhow!(
                "Sync is off — choose Git or S3 / R2 first"
            )),
            SyncMode::Git => {
                if let Some(ref deb) = *self.git_debouncer.read() {
                    deb.trigger_now();
                }
                Ok("Git sync started".into())
            }
            SyncMode::S3 => {
                self.spawn_s3_sync_now(handle, true);
                Ok("Encrypted sync started".into())
            }
        }
    }
}

fn resolve_secret_from_keychain_or_env(
    platform: &MacPlatform,
    keychain_account: &str,
    env_name: &str,
) -> Option<String> {
    if !keychain_account.trim().is_empty()
        && let Ok(Some(bytes)) = platform.keychain_get(keychain_account)
        && let Ok(s) = String::from_utf8(bytes)
        && !s.trim().is_empty()
    {
        return Some(s.trim().to_string());
    }
    if !env_name.trim().is_empty()
        && let Ok(val) = std::env::var(env_name)
        && !val.trim().is_empty()
    {
        return Some(val.trim().to_string());
    }
    None
}

fn resolve_provider_api_key(
    provider: &beck_core::config::AiProviderConfig,
    platform: &MacPlatform,
) -> Option<String> {
    if let Some(ref kc_key) = provider.api_key_keychain
        && let Ok(Some(bytes)) = platform.keychain_get(kc_key)
        && let Ok(s) = String::from_utf8(bytes)
        && !s.trim().is_empty()
    {
        return Some(s.trim().to_string());
    }
    if let Some(ref env_name) = provider.api_key_env
        && let Ok(val) = std::env::var(env_name)
        && !val.trim().is_empty()
    {
        return Some(val.trim().to_string());
    }
    None
}

fn try_claim_initial_reveal(flag: &std::sync::atomic::AtomicBool) -> bool {
    !flag.swap(true, std::sync::atomic::Ordering::AcqRel)
}

#[cfg(test)]
mod initial_reveal_tests {
    use super::{ConfigWatcherSuppressor, try_claim_initial_reveal};
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    #[test]
    fn initial_reveal_claims_at_most_once() {
        let flag = AtomicBool::new(false);
        assert!(try_claim_initial_reveal(&flag));
        assert!(!try_claim_initial_reveal(&flag));
    }

    #[test]
    fn config_watcher_suppressor_stays_active_for_full_sync_and_cooldown() {
        let sup = Arc::new(ConfigWatcherSuppressor::new());
        assert!(!sup.is_suppressed());

        let g1 = sup.guard(80);
        let g2 = sup.guard(20);
        assert!(sup.is_suppressed());

        drop(g2);
        assert!(
            sup.is_suppressed(),
            "suppressor must remain active while outer sync guard is still held"
        );

        drop(g1);
        assert!(
            sup.is_suppressed(),
            "suppressor must remain active during post-sync cooldown"
        );

        std::thread::sleep(Duration::from_millis(110));
        assert!(!sup.is_suppressed());
    }

    #[test]
    fn config_watcher_suppressor_never_shortens_longer_cooldown() {
        let sup = ConfigWatcherSuppressor::new();
        sup.extend_cooldown_ms(10_000);
        let longer_until = sup.until_ms.load(std::sync::atomic::Ordering::Acquire);
        sup.extend_cooldown_ms(10);
        let after_shorter_until = sup.until_ms.load(std::sync::atomic::Ordering::Acquire);
        assert_eq!(
            after_shorter_until, longer_until,
            "shorter cooldown must not overwrite an existing longer cooldown"
        );
        assert!(
            sup.is_suppressed(),
            "suppressor must remain active under the existing longer cooldown"
        );
    }
}

pub fn relative_time_label(ts_ms: u64) -> String {
    let now = beck_core::hlc::current_unix_ms();
    let diff_s = now.saturating_sub(ts_ms) / 1000;
    if diff_s < 60 {
        "just now".into()
    } else if diff_s < 3600 {
        format!("{}m ago", diff_s / 60)
    } else if diff_s < 86400 {
        format!("{}h ago", diff_s / 3600)
    } else {
        format!("{}d ago", diff_s / 86400)
    }
}

fn detect_code_language(text: &str) -> Option<String> {
    let t = text.trim();
    if (t.starts_with('{') && t.ends_with('}')) || (t.starts_with('[') && t.ends_with(']')) {
        if serde_json::from_str::<serde_json::Value>(t).is_ok() {
            return Some("json".into());
        }
    }
    let upper = t.to_ascii_uppercase();
    if upper.starts_with("SELECT ")
        || upper.starts_with("INSERT ")
        || upper.starts_with("UPDATE ")
        || upper.starts_with("CREATE TABLE")
    {
        return Some("sql".into());
    }
    if t.starts_with("#!/") || t.contains(" && ") || t.starts_with("curl ") || t.starts_with("git ") {
        return Some("sh".into());
    }
    if t.contains("fn ") && t.contains("->") {
        return Some("rust".into());
    }
    if t.contains("function ") || t.contains("const ") || t.contains("import ") {
        return Some("ts".into());
    }
    if t.contains("def ") && t.contains(':') {
        return Some("python".into());
    }
    None
}

fn format_hotkey_symbols(spec: &str) -> String {
    let mut out = String::new();
    for raw in spec.split('+') {
        let part = raw.trim();
        if part.is_empty() {
            continue;
        }
        match part.to_ascii_lowercase().as_str() {
            "command" | "cmd" | "super" | "meta" => out.push('⌘'),
            "option" | "alt" => out.push('⌥'),
            "shift" => out.push('⇧'),
            "control" | "ctrl" => out.push('⌃'),
            "space" => out.push_str("Space"),
            "return" | "enter" => out.push('↵'),
            "tab" => out.push('⇥'),
            "escape" | "esc" => out.push('⎋'),
            _ => out.push_str(&part.to_ascii_uppercase()),
        }
    }
    if out.is_empty() {
        "⌘Space".into()
    } else {
        out
    }
}
