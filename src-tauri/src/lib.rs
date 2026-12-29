mod account;
mod state;
mod updater;

use beck_core::catalog::CatalogPayload;
use beck_core::color::parse_color;
use beck_core::db::{ClipboardKind, UsageEventInput, UsageStatsReport};
use beck_core::platform_api::PlatformApi;
use beck_core::template::render_template;
use state::{
    BeckDaemon, BootstrapState, ExecuteResponse, RootQueryResponse, SettingsPatch,
    SettingsSnapshot, SplitListItem, SplitPreviewResponse, SyncConfigPatch, SyncStatusSnapshot,
    SystemPermissionsStatus, UninstallAppRow,
};
use std::collections::HashMap;
use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, State};

#[tauri::command]
fn get_bootstrap_state(daemon: State<'_, Arc<BeckDaemon>>) -> BootstrapState {
    let ws = daemon.workspace.read();
    let ctx = daemon.context.read();
    BootstrapState {
        language: ws.config.general.normalized_language().to_string(),
        theme: ws.config.general.theme.clone(),
        layout_size: ws.config.general.normalized_layout_size().to_string(),
        interface_font: ws.config.general.interface_font.clone(),
        text_font: ws.config.general.text_font.clone(),
        hotkey: ws.config.general.hotkey.clone(),
        shuangpin_scheme: ws.config.general.shuangpin_scheme.clone(),
        clipboard_enter_action: ws.config.clipboard.normalized_enter_action().to_string(),
        config_path: daemon.paths.config_file().to_string_lossy().to_string(),
        onboarding_completed: daemon.db.is_onboarding_completed(),
        frontmost_app: ctx.frontmost_app_name.clone(),
        has_selection: ctx
            .selected_text
            .as_ref()
            .map(|s| !s.is_empty())
            .unwrap_or(false),
        selection_chars: ctx
            .selected_text
            .as_ref()
            .map(|s| s.chars().count())
            .unwrap_or(0),
    }
}

#[tauri::command]
fn query_root(daemon: State<'_, Arc<BeckDaemon>>, query: String) -> RootQueryResponse {
    daemon.query_root(&query)
}

#[tauri::command]
async fn execute_root_item(
    app: AppHandle,
    daemon: State<'_, Arc<BeckDaemon>>,
    item_id: String,
    secondary: bool,
    manual_args: Option<HashMap<String, String>>,
    raw_query: Option<String>,
) -> Result<ExecuteResponse, String> {
    let daemon = Arc::clone(&daemon);
    tokio::task::spawn_blocking(move || {
        daemon.execute_root_item(&app, &item_id, secondary, manual_args, raw_query)
    })
    .await
    .map_err(|e| e.to_string())?
    .map_err(|e| e.to_string())
}

#[tauri::command]
fn execute_calc_action(
    app: AppHandle,
    daemon: State<'_, Arc<BeckDaemon>>,
    value: String,
    inject: bool,
) -> Result<String, String> {
    let _ = daemon.db.record_usage_event(UsageEventInput {
        event_type: if inject { "calc_inject" } else { "calc_copy" }.into(),
        category: "calc".into(),
        item_id: Some("calc:inline".into()),
        item_title: Some("Inline Calculator".into()),
        matched_alias: None,
        query_len: value.chars().count(),
        frontmost_app: daemon.context.read().frontmost_app_name.clone(),
        elapsed_ms: 0,
    });
    if inject {
        daemon.hide_panel(&app);
        std::thread::sleep(std::time::Duration::from_millis(45));
        daemon
            .platform
            .inject_text_at_cursor(&value, 0)
            .map_err(|e| e.to_string())?;
        Ok("Injected".into())
    } else {
        daemon
            .platform
            .write_clipboard_text(&value)
            .map_err(|e| e.to_string())?;
        daemon.hide_panel(&app);
        Ok("Copied".into())
    }
}

#[tauri::command]
fn execute_fallback(
    app: AppHandle,
    daemon: State<'_, Arc<BeckDaemon>>,
    kind: String,
    query: String,
) -> Result<ExecuteResponse, String> {
    if kind == "web" {
        let _ = daemon.db.record_usage_event(UsageEventInput {
            event_type: "web_search".into(),
            category: "web".into(),
            item_id: Some("fallback:web".into()),
            item_title: Some("Web Search".into()),
            matched_alias: None,
            query_len: query.chars().count(),
            frontmost_app: daemon.context.read().frontmost_app_name.clone(),
            elapsed_ms: 0,
        });
        let tpl = daemon.workspace.read().config.general.search_engine_url.clone();
        let encoded = percent_encoding::utf8_percent_encode(
            query.trim(),
            percent_encoding::NON_ALPHANUMERIC,
        )
        .to_string();
        let url = tpl.replace("{{query}}", &encoded);
        let target_bid = beck_platform::panel::bundle_id_for_url(&url);
        let platform = Arc::clone(&daemon.platform);
        daemon.hide_panel_and_launch_external(&app, target_bid, move || {
            if let Err(e) = platform.open_url(&url) {
                tracing::warn!("open_url fallback failed: {e}");
            }
        });
        return Ok(ExecuteResponse::Done {
            hide_panel: true,
            feedback: None,
        });
    }

    // Fallback row 1: send query to default quick AI prompt
    let prompt = {
        let ws = daemon.workspace.read();
        let default_id = &ws.config.general.default_ai_prompt;
        ws.prompts
            .iter()
            .find(|p| p.id == *default_id)
            .or_else(|| ws.prompts.first())
            .cloned()
    }
    .ok_or_else(|| "No AI prompt found in ~/.config/beck/prompts/".to_string())?;

    daemon
        .launch_prompt_stream(&app, prompt, Some(query), false, None)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn query_split_items(
    daemon: State<'_, Arc<BeckDaemon>>,
    source: String,
    query: String,
    kind_filter: Option<String>,
) -> Result<Vec<SplitListItem>, String> {
    daemon
        .query_split_items(&source, &query, kind_filter.as_deref())
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn get_split_preview(
    daemon: State<'_, Arc<BeckDaemon>>,
    source: String,
    item_id: String,
) -> Result<Option<SplitPreviewResponse>, String> {
    daemon
        .get_split_preview(&source, &item_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn execute_split_item(
    app: AppHandle,
    daemon: State<'_, Arc<BeckDaemon>>,
    source: String,
    item_id: String,
    copy_only: bool,
) -> Result<String, String> {
    match source.as_str() {
        "clipboard" => {
            let entry = daemon
                .db
                .get_clipboard_item(&item_id)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "Clipboard entry not found".to_string())?;
            // Lazily download synced blob from S3/R2 if pasting/copying an item from another Mac
            if let Some(ref hash) = entry.blob_hash
                && !daemon.db.blobs().exists(hash)
            {
                let fetched = daemon
                    .try_fetch_remote_blob(hash)
                    .await
                    .map_err(|e| e.to_string())?;
                if !fetched {
                    return Err("Synced clipboard payload not available in remote storage".into());
                }
            }
            let _ = daemon.db.record_usage_event(UsageEventInput {
                event_type: if copy_only {
                    "clipboard_copy"
                } else {
                    "clipboard_paste"
                }
                .into(),
                category: "clipboard".into(),
                item_id: Some("builtin:clipboard".into()),
                item_title: Some("Clipboard History".into()),
                matched_alias: None,
                query_len: 0,
                frontmost_app: daemon.context.read().frontmost_app_name.clone(),
                elapsed_ms: 0,
            });
            if entry.kind == ClipboardKind::Image {
                let hash = entry
                    .blob_hash
                    .as_deref()
                    .ok_or_else(|| "Image payload missing".to_string())?;
                let bytes = daemon
                    .db
                    .blobs()
                    .get_bytes(hash)
                    .map_err(|e| e.to_string())?;
                daemon.hide_panel(&app);
                if copy_only {
                    daemon
                        .platform
                        .write_clipboard_image_internal(&bytes)
                        .map_err(|e| e.to_string())?;
                    let _ = daemon.db.touch_clipboard_item(&entry.id);
                    let _ = app.emit("beck:clipboard-updated", ());
                    daemon.schedule_s3_push();
                    return Ok("Copied image".into());
                } else {
                    tokio::time::sleep(std::time::Duration::from_millis(45)).await;
                    daemon
                        .platform
                        .inject_image_at_cursor(&bytes)
                        .map_err(|e| e.to_string())?;
                    let _ = daemon.db.touch_clipboard_item(&entry.id);
                    let _ = app.emit("beck:clipboard-updated", ());
                    daemon.schedule_s3_push();
                    return Ok("Pasted image".into());
                }
            }
            let text = daemon
                .db
                .load_clipboard_full_text(&entry)
                .map_err(|e| e.to_string())?;
            daemon.hide_panel(&app);
            if copy_only {
                daemon
                    .platform
                    .write_clipboard_text_internal(&text)
                    .map_err(|e| e.to_string())?;
                let _ = daemon.db.touch_clipboard_item(&entry.id);
                let _ = app.emit("beck:clipboard-updated", ());
                daemon.schedule_s3_push();
                Ok("Copied".into())
            } else {
                tokio::time::sleep(std::time::Duration::from_millis(45)).await;
                daemon
                    .platform
                    .inject_text_at_cursor(&text, 0)
                    .map_err(|e| e.to_string())?;
                let _ = daemon.db.touch_clipboard_item(&entry.id);
                let _ = app.emit("beck:clipboard-updated", ());
                daemon.schedule_s3_push();
                Ok("Pasted".into())
            }
        }
        "snippets" => {
            let snip = daemon
                .workspace
                .read()
                .snippets
                .iter()
                .find(|s| s.id == item_id)
                .cloned()
                .ok_or_else(|| "Snippet not found".to_string())?;
            let ctx = daemon.context.read().clone();
            let rendered = render_template(&snip.content, &ctx, &HashMap::new(), None);
            daemon.hide_panel(&app);
            if copy_only {
                daemon
                    .platform
                    .write_clipboard_text(&rendered.text)
                    .map_err(|e| e.to_string())?;
                Ok("Copied".into())
            } else {
                daemon
                    .platform
                    .inject_text_at_cursor(&rendered.text, rendered.cursor_left_steps)
                    .map_err(|e| e.to_string())?;
                Ok("Inserted".into())
            }
        }
        "script" => {
            let item = daemon
                .active_script_items
                .read()
                .iter()
                .find(|i| i.id == item_id)
                .cloned()
                .ok_or_else(|| "Script item not found".to_string())?;
            let text = item.value.unwrap_or(item.title);
            daemon.hide_panel(&app);
            if copy_only {
                daemon
                    .platform
                    .write_clipboard_text(&text)
                    .map_err(|e| e.to_string())?;
                Ok("Copied".into())
            } else {
                daemon
                    .platform
                    .inject_text_at_cursor(&text, 0)
                    .map_err(|e| e.to_string())?;
                Ok("Inserted".into())
            }
        }
        "processes" => {
            let pid = item_id
                .strip_prefix("proc:")
                .and_then(|s| s.parse::<i32>().ok())
                .ok_or_else(|| "Invalid process entry".to_string())?;
            let proc_name = daemon
                .get_running_processes_cached()
                .into_iter()
                .find(|p| p.pid == pid)
                .map(|p| p.name)
                .unwrap_or_else(|| format!("PID {pid}"));
            let force = copy_only;
            daemon
                .platform
                .terminate_process(pid, force)
                .map_err(|e| e.to_string())?;
            daemon.invalidate_process_scan_cache();
            daemon.invalidate_port_scan_cache();
            let sig = if force { "SIGKILL" } else { "SIGTERM" };
            let _ = daemon.db.record_usage_event(beck_core::db::UsageEventInput {
                event_type: "process_kill".into(),
                category: "process".into(),
                item_id: Some(item_id),
                item_title: Some(format!("{proc_name} ({sig})")),
                matched_alias: None,
                query_len: 0,
                frontmost_app: daemon.context.read().frontmost_app_name.clone(),
                elapsed_ms: 0,
            });
            Ok(format!("Sent {sig} to {proc_name} (PID {pid})"))
        }
        _ => Err("Unknown split source".into()),
    }
}

#[tauri::command]
fn get_secondary_actions(
    daemon: State<'_, Arc<BeckDaemon>>,
    source: String,
    item_id: String,
) -> Vec<beck_core::catalog::SecondaryAction> {
    daemon.get_secondary_actions(&source, &item_id)
}

#[tauri::command]
async fn execute_secondary_action(
    app: AppHandle,
    daemon: State<'_, Arc<BeckDaemon>>,
    source: String,
    item_id: String,
    action_id: String,
    extra: Option<String>,
) -> Result<String, String> {
    match action_id.as_str() {
        "inject" => execute_split_item(app, daemon, source, item_id, false).await,
        "copy" => execute_split_item(app, daemon, source, item_id, true).await,
        "toggle_pin" => {
            let pinned = daemon
                .db
                .toggle_clipboard_pin(&item_id)
                .map_err(|e| e.to_string())?;
            daemon.schedule_s3_push();
            Ok(if pinned { "Pinned" } else { "Unpinned" }.into())
        }
        "delete" => {
            daemon
                .db
                .delete_clipboard_item(&item_id)
                .map_err(|e| e.to_string())?;
            let _ = daemon.db.prune_orphaned_local_blobs();
            daemon.schedule_s3_push();
            Ok("Deleted".into())
        }
        "clear_unpinned" => {
            let cleared = daemon
                .db
                .clear_unpinned_clipboard()
                .map_err(|e| e.to_string())?;
            if cleared > 0 {
                daemon.schedule_s3_push();
                Ok(format!("Cleared {cleared} unpinned entries"))
            } else {
                Ok("No unpinned entries to clear".into())
            }
        }
        "open_url" => {
            let entry = daemon
                .db
                .get_clipboard_item(&item_id)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "Clipboard entry not found".to_string())?;
            let full = daemon
                .db
                .load_clipboard_full_text(&entry)
                .map_err(|e| e.to_string())?;
            let url = full.trim().to_string();
            if !(url.starts_with("http://") || url.starts_with("https://")) {
                return Err("Selected entry is not a URL".into());
            }
            let target_bid = beck_platform::panel::bundle_id_for_url(&url);
            let platform = Arc::clone(&daemon.platform);
            daemon.hide_panel_and_launch_external(&app, target_bid, move || {
                if let Err(e) = platform.open_url(&url) {
                    tracing::warn!("open_url failed: {e}");
                }
            });
            Ok("Opened URL".into())
        }
        "pin_alias" => {
            let alias = extra.unwrap_or_default().trim().to_lowercase();
            let target_id = if source == "snippets" && !item_id.starts_with("snippet:") {
                format!("snippet:{item_id}")
            } else {
                item_id
            };
            if alias.is_empty() {
                return Err("Alias cannot be empty".into());
            }
            daemon
                .db
                .set_pinned_alias(&alias, &target_id)
                .map_err(|e| e.to_string())?;
            if let Ok(aliases) = daemon.db.load_pinned_aliases() {
                daemon.search.write().set_pinned_aliases(aliases);
            }
            daemon.schedule_s3_push();
            Ok(format!("Alias pinned as '{alias}'"))
        }
        "kill_term" | "kill_force" => {
            let force = action_id == "kill_force";
            let parsed_pid = if let Some(rest) = item_id.strip_prefix("port:") {
                rest.split_once(':').and_then(|(pid_s, _)| pid_s.parse::<i32>().ok())
            } else if let Some(pid_s) = item_id.strip_prefix("proc:") {
                pid_s.parse::<i32>().ok()
            } else {
                None
            };
            if let Some(pid) = parsed_pid {
                let proc_name = daemon
                    .get_running_processes_cached()
                    .into_iter()
                    .find(|p| p.pid == pid)
                    .map(|p| p.name);
                daemon
                    .platform
                    .terminate_process(pid, force)
                    .map_err(|e| e.to_string())?;
                daemon.invalidate_process_scan_cache();
                daemon.invalidate_port_scan_cache();
                let sig = if force { "SIGKILL" } else { "SIGTERM" };
                return Ok(match proc_name {
                    Some(name) => format!("Sent {sig} to {name} (PID {pid})"),
                    None => format!("Sent {sig} to PID {pid}"),
                });
            }
            Err("Invalid process entry".into())
        }
        "copy_pid" => {
            let pid_s = if let Some(rest) = item_id.strip_prefix("port:") {
                rest.split_once(':').map(|(p, _)| p)
            } else {
                item_id.strip_prefix("proc:")
            };
            if let Some(pid_s) = pid_s {
                daemon
                    .platform
                    .write_clipboard_text(pid_s)
                    .map_err(|e| e.to_string())?;
                return Ok(format!("Copied PID {pid_s}"));
            }
            Err("Invalid process entry".into())
        }
        "copy_proc_path" => {
            let pid = item_id
                .strip_prefix("proc:")
                .and_then(|s| s.parse::<i32>().ok())
                .ok_or_else(|| "Invalid process entry".to_string())?;
            let path = daemon
                .get_running_processes_cached()
                .into_iter()
                .find(|p| p.pid == pid)
                .and_then(|p| p.command_path)
                .ok_or_else(|| "Executable path unavailable".to_string())?;
            daemon
                .platform
                .write_clipboard_text(&path)
                .map_err(|e| e.to_string())?;
            Ok("Copied path".into())
        }
        "reveal_proc_finder" => {
            let pid = item_id
                .strip_prefix("proc:")
                .and_then(|s| s.parse::<i32>().ok())
                .ok_or_else(|| "Invalid process entry".to_string())?;
            let path = daemon
                .get_running_processes_cached()
                .into_iter()
                .find(|p| p.pid == pid)
                .and_then(|p| p.command_path)
                .ok_or_else(|| "Executable path unavailable".to_string())?;
            let platform = Arc::clone(&daemon.platform);
            let pb = std::path::PathBuf::from(path);
            daemon.hide_panel_and_launch_external(
                &app,
                Some("com.apple.finder".to_string()),
                move || {
                    if let Err(e) = platform.reveal_in_finder(&pb) {
                        tracing::warn!("reveal_in_finder failed: {e}");
                    }
                },
            );
            Ok("Revealed in Finder".into())
        }
        "refresh_processes" => {
            daemon.invalidate_process_scan_cache();
            Ok("Refreshed".into())
        }
        "launch" => {
            if let Some(entry) = daemon.search.read().get_entry(&item_id).cloned()
                && let CatalogPayload::App(app_info) = entry.payload
            {
                let path = app_info.path.clone();
                let target_bid = app_info
                    .bundle_id
                    .clone()
                    .or_else(|| beck_platform::panel::bundle_id_for_target_path(&path));
                let platform = Arc::clone(&daemon.platform);
                daemon.hide_panel_and_launch_external(&app, target_bid, move || {
                    if let Err(e) = platform.launch_application(&path) {
                        tracing::warn!("launch_application failed: {e}");
                    }
                });
                return Ok("Launched".into());
            }
            Err("App not found".into())
        }
        "reveal_finder" => {
            if let Some(entry) = daemon.search.read().get_entry(&item_id).cloned()
                && let CatalogPayload::App(app_info) = entry.payload
            {
                let path = app_info.path.clone();
                let platform = Arc::clone(&daemon.platform);
                daemon.hide_panel_and_launch_external(
                    &app,
                    Some("com.apple.finder".to_string()),
                    move || {
                        if let Err(e) = platform.reveal_in_finder(&path) {
                            tracing::warn!("reveal_in_finder failed: {e}");
                        }
                    },
                );
                return Ok("Revealed in Finder".into());
            }
            Err("App not found".into())
        }
        "copy_path" => {
            if let Some(entry) = daemon.search.read().get_entry(&item_id).cloned()
                && let CatalogPayload::App(app_info) = entry.payload
            {
                let p = app_info.path.to_string_lossy().to_string();
                daemon
                    .platform
                    .write_clipboard_text(&p)
                    .map_err(|e| e.to_string())?;
                return Ok("Path copied".into());
            }
            Err("Path unavailable".into())
        }
        "open_terminal" => {
            if let Some(entry) = daemon.search.read().get_entry(&item_id).cloned()
                && let CatalogPayload::App(app_info) = entry.payload
                && let Some(parent) = app_info.path.parent()
            {
                let dir = parent.to_path_buf();
                let platform = Arc::clone(&daemon.platform);
                daemon.hide_panel_and_launch_external(
                    &app,
                    Some("com.apple.Terminal".to_string()),
                    move || {
                        if let Err(e) = platform.open_in_terminal(&dir) {
                            tracing::warn!("open_in_terminal failed: {e}");
                        }
                    },
                );
                return Ok("Opened in Terminal".into());
            }
            Err("Directory unavailable".into())
        }
        "force_quit" => {
            if let Some(entry) = daemon.search.read().get_entry(&item_id).cloned()
                && let CatalogPayload::App(app_info) = entry.payload
            {
                let count = daemon
                    .platform
                    .force_quit_application(app_info.bundle_id.as_deref(), &app_info.path)
                    .map_err(|e| e.to_string())?;
                if count == 0 {
                    return Ok(format!("{} is not running", app_info.name));
                }
                return Ok(format!("Force quit {}", app_info.name));
            }
            Err("App not found".into())
        }
        "open_source" => {
            let path = if source == "snippets" {
                daemon
                    .workspace
                    .read()
                    .snippets
                    .iter()
                    .find(|s| s.id == item_id)
                    .map(|s| s.source_path.clone())
            } else {
                daemon.search.read().get_entry(&item_id).and_then(|e| match &e.payload {
                    CatalogPayload::Prompt(p) => Some(p.source_path.clone()),
                    CatalogPayload::Script(s) => Some(s.path.clone()),
                    CatalogPayload::Snippet(s) => Some(s.source_path.clone()),
                    _ => None,
                })
            };
            if let Some(p) = path {
                let target_bid = beck_platform::panel::bundle_id_for_target_path(&p);
                let platform = Arc::clone(&daemon.platform);
                daemon.hide_panel_and_launch_external(&app, target_bid, move || {
                    if let Err(e) = platform.launch_application(&p) {
                        tracing::warn!("open_source failed: {e}");
                    }
                });
                return Ok("Opened source".into());
            }
            Err("Source file not found".into())
        }
        "open_config" => {
            let cfg_path = daemon.paths.config_file();
            let target_bid = beck_platform::panel::bundle_id_for_target_path(&cfg_path);
            let platform = Arc::clone(&daemon.platform);
            daemon.hide_panel_and_launch_external(&app, target_bid, move || {
                if let Err(e) = platform.launch_application(&cfg_path) {
                    tracing::warn!("open_config failed: {e}");
                }
            });
            Ok("Opened config.toml".into())
        }
        _ if action_id.starts_with("copy_color:") => {
            let fmt = action_id.trim_start_matches("copy_color:");
            let entry = daemon
                .db
                .get_clipboard_item(&item_id)
                .map_err(|e| e.to_string())?
                .ok_or_else(|| "Entry not found".to_string())?;
            let raw = daemon
                .db
                .load_clipboard_full_text(&entry)
                .map_err(|e| e.to_string())?;
            let color = parse_color(&raw)
                .or_else(|| entry.color_hex.as_deref().and_then(parse_color))
                .ok_or_else(|| "Invalid color".to_string())?;
            let val = match fmt {
                "rgb" => color.rgb,
                "hsl" => color.hsl,
                "oklch" => color.oklch,
                _ => color.hex,
            };
            daemon
                .platform
                .write_clipboard_text(&val)
                .map_err(|e| e.to_string())?;
            Ok(format!("Copied {val}"))
        }
        _ if action_id.starts_with("script_action:") => {
            let act_id = action_id.trim_start_matches("script_action:");
            let found = daemon
                .active_script_items
                .read()
                .iter()
                .find(|i| i.id == item_id)
                .and_then(|i| i.actions.iter().find(|a| a.id == act_id))
                .cloned()
                .ok_or_else(|| "Action not found".to_string())?;
            if let Some(copy_text) = found.copy {
                daemon
                    .platform
                    .write_clipboard_text(&copy_text)
                    .map_err(|e| e.to_string())?;
                return Ok("Copied".into());
            }
            if let Some(url) = found.open_url {
                let target_bid = beck_platform::panel::bundle_id_for_url(&url);
                let platform = Arc::clone(&daemon.platform);
                daemon.hide_panel_and_launch_external(&app, target_bid, move || {
                    if let Err(e) = platform.open_url(&url) {
                        tracing::warn!("script open_url failed: {e}");
                    }
                });
                return Ok("Opened".into());
            }
            if let Some(cmd) = found.command {
                let _ = std::process::Command::new("/bin/sh")
                    .arg("-c")
                    .arg(&cmd)
                    .spawn();
                return Ok(format!("Ran {}", found.title));
            }
            Ok("Done".into())
        }
        _ => Err(format!("Unsupported action: {action_id}")),
    }
}

#[tauri::command]
fn stream_retry_or_followup(
    app: AppHandle,
    daemon: State<'_, Arc<BeckDaemon>>,
    prompt_id: String,
    previous_output: Option<String>,
    followup_instruction: Option<String>,
    use_fallback: bool,
) -> Result<ExecuteResponse, String> {
    let prompt = daemon
        .workspace
        .read()
        .prompts
        .iter()
        .find(|p| p.id == prompt_id)
        .cloned()
        .ok_or_else(|| format!("Prompt '{prompt_id}' not found"))?;

    let followup_body = match (previous_output, followup_instruction) {
        (Some(prev), Some(instr)) if !instr.trim().is_empty() => Some(format!(
            "Previous output:\n{prev}\n\nFollow-up instruction:\n{}",
            instr.trim()
        )),
        _ => None,
    };

    let prev_input = daemon.last_prompt_input.read().get(&prompt_id).cloned();
    daemon
        .launch_prompt_stream(&app, prompt, prev_input, use_fallback, followup_body)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn stream_finish_action(
    app: AppHandle,
    daemon: State<'_, Arc<BeckDaemon>>,
    text: String,
    replace_selection: bool,
) -> Result<String, String> {
    daemon.hide_panel(&app);
    if replace_selection {
        std::thread::sleep(std::time::Duration::from_millis(45));
        daemon
            .platform
            .replace_selection(&text)
            .map_err(|e| e.to_string())?;
        Ok("Replaced selection".into())
    } else {
        daemon
            .platform
            .write_clipboard_text(&text)
            .map_err(|e| e.to_string())?;
        Ok("Copied".into())
    }
}

#[tauri::command]
fn cancel_active_stream(daemon: State<'_, Arc<BeckDaemon>>) -> bool {
    daemon.runner.cancel_active()
}

#[tauri::command]
fn panel_resize(app: AppHandle, daemon: State<'_, Arc<BeckDaemon>>, height: f64) {
    let preset = daemon.active_panel_preset();
    let clamped = height.clamp(preset.min_height, preset.max_height);
    daemon.record_panel_height(clamped);
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = handle.get_webview_window("main")
            && let Ok(ns_win) = win.ns_window()
        {
            unsafe {
                beck_platform::panel::reposition_panel_for_preset(ns_win, preset, clamped);
            }
        }
    });
}

#[tauri::command]
fn set_panel_custom_size(app: AppHandle, daemon: State<'_, Arc<BeckDaemon>>, width: f64, height: f64) {
    daemon.record_panel_height(height);
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = handle.get_webview_window("main")
            && let Ok(ns_win) = win.ns_window()
        {
            unsafe {
                beck_platform::panel::reposition_panel_custom(ns_win, width, height, 0.14);
            }
        }
    });
}

#[tauri::command]
fn panel_hide(app: AppHandle, daemon: State<'_, Arc<BeckDaemon>>) {
    daemon.hide_panel(&app);
}

#[tauri::command]
fn reveal_initial_panel(app: AppHandle, daemon: State<'_, Arc<BeckDaemon>>) {
    daemon.reveal_initial_panel(&app);
}

#[tauri::command]
fn panel_ready_flush(daemon: State<'_, Arc<BeckDaemon>>) -> String {
    daemon
        .event_tap_state
        .read()
        .as_ref()
        .map(|s| s.flush_prebuffer())
        .unwrap_or_default()
}

#[tauri::command]
fn set_panel_theme(app: AppHandle, dark: bool) {
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = handle.get_webview_window("main")
            && let Ok(ns_win) = win.ns_window()
        {
            unsafe {
                beck_platform::panel::set_panel_vibrancy_mode(ns_win, dark);
            }
        }
    });
}

#[tauri::command]
fn open_config_file(app: AppHandle, daemon: State<'_, Arc<BeckDaemon>>) -> Result<(), String> {
    let cfg_path = daemon.paths.config_file();
    let target_bid = beck_platform::panel::bundle_id_for_target_path(&cfg_path);
    let platform = Arc::clone(&daemon.platform);
    daemon.hide_panel_and_launch_external(&app, target_bid, move || {
        if let Err(e) = platform.launch_application(&cfg_path) {
            tracing::warn!("open_config_file failed: {e}");
        }
    });
    Ok(())
}

#[tauri::command]
fn copy_text_silent(daemon: State<'_, Arc<BeckDaemon>>, text: String) -> Result<(), String> {
    daemon
        .platform
        .write_clipboard_text(&text)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn get_settings(daemon: State<'_, Arc<BeckDaemon>>) -> SettingsSnapshot {
    daemon.get_settings()
}

#[tauri::command]
fn update_settings(
    daemon: State<'_, Arc<BeckDaemon>>,
    patch: SettingsPatch,
) -> Result<SettingsSnapshot, String> {
    daemon.update_settings(patch).map_err(|e| e.to_string())
}

#[tauri::command]
fn open_login_items_settings() -> Result<(), String> {
    beck_platform::launch_at_login::open_login_items_settings().map_err(|e| e.to_string())
}

#[tauri::command]
fn get_sync_status(daemon: State<'_, Arc<BeckDaemon>>) -> SyncStatusSnapshot {
    daemon.get_sync_status()
}

#[tauri::command]
fn update_sync_config(
    daemon: State<'_, Arc<BeckDaemon>>,
    patch: SyncConfigPatch,
) -> Result<SyncStatusSnapshot, String> {
    daemon.update_sync_config(patch).map_err(|e| e.to_string())
}

#[tauri::command]
fn save_s3_credentials(
    daemon: State<'_, Arc<BeckDaemon>>,
    access_key: String,
    secret_key: String,
) -> Result<String, String> {
    daemon
        .save_s3_credentials(&access_key, &secret_key)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn setup_sync_passphrase(
    daemon: State<'_, Arc<BeckDaemon>>,
    passphrase: String,
) -> Result<String, String> {
    daemon
        .setup_sync_passphrase(&passphrase)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn trigger_sync_now(daemon: State<'_, Arc<BeckDaemon>>) -> Result<String, String> {
    daemon.trigger_sync_now().map_err(|e| e.to_string())
}

#[tauri::command]
fn get_usage_stats(
    daemon: State<'_, Arc<BeckDaemon>>,
    year: Option<i32>,
) -> Result<UsageStatsReport, String> {
    daemon.get_usage_stats(year).map_err(|e| e.to_string())
}

#[tauri::command]
fn export_usage_stats(
    daemon: State<'_, Arc<BeckDaemon>>,
    year: Option<i32>,
) -> Result<String, String> {
    daemon.export_usage_stats(year).map_err(|e| e.to_string())
}

#[tauri::command]
fn record_shortcut(daemon: State<'_, Arc<BeckDaemon>>, key: String, label: String) {
    daemon.record_shortcut(&key, &label);
}

#[tauri::command]
fn export_wrapped_png(
    daemon: State<'_, Arc<BeckDaemon>>,
    year: Option<i32>,
    png_base64: String,
) -> Result<String, String> {
    daemon
        .export_wrapped_png(year, &png_base64)
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn list_uninstallable_apps(
    daemon: State<'_, Arc<BeckDaemon>>,
    query: String,
) -> Vec<UninstallAppRow> {
    daemon.list_uninstallable_apps(&query)
}

#[tauri::command]
async fn inspect_uninstall_plan(
    daemon: State<'_, Arc<BeckDaemon>>,
    app_id: String,
) -> Result<Option<beck_platform::uninstall::UninstallPlan>, String> {
    daemon
        .inspect_uninstall_plan(&app_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn execute_uninstall_app(
    app: AppHandle,
    daemon: State<'_, Arc<BeckDaemon>>,
    app_id: String,
    selected_paths: Vec<String>,
) -> Result<beck_platform::uninstall::UninstallResult, String> {
    daemon
        .execute_uninstall_app(&app, &app_id, selected_paths)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
fn updater_get_status(daemon: State<'_, Arc<BeckDaemon>>) -> updater::UpdateStatus {
    daemon.updater.status()
}

#[tauri::command]
async fn updater_check_now(
    app: AppHandle,
    daemon: State<'_, Arc<BeckDaemon>>,
) -> Result<updater::UpdateStatus, String> {
    Ok(daemon.updater.check_manual(&app).await)
}

#[tauri::command]
fn updater_download_update(
    app: AppHandle,
    daemon: State<'_, Arc<BeckDaemon>>,
) -> Result<updater::UpdateStatus, String> {
    daemon.updater.start_download(app)
}

#[tauri::command]
fn updater_take_handoff(daemon: State<'_, Arc<BeckDaemon>>) -> Option<updater::UpdateHandoffPayload> {
    daemon.updater.take_startup_handoff()
}

#[tauri::command]
async fn updater_commit_restart(
    app: AppHandle,
    daemon: State<'_, Arc<BeckDaemon>>,
    app_state: serde_json::Value,
) -> Result<(), String> {
    let window_geom = updater::capture_window_geometry(&app);
    let d = Arc::clone(&daemon);
    let app_for_commit = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        d.prepare_for_restart();
        d.updater
            .commit_restart(&app_for_commit, app_state, window_geom)
    })
    .await
    .map_err(|e| e.to_string())??;

    app.exit(0);
    Ok(())
}

#[tauri::command]
fn open_external_url(
    app: AppHandle,
    daemon: State<'_, Arc<BeckDaemon>>,
    url: String,
) -> Result<(), String> {
    if !url.starts_with("https://") && !url.starts_with("http://") {
        return Err("Refusing non-HTTP external URL".into());
    }
    let target_bid = beck_platform::panel::bundle_id_for_url(&url);
    let platform = Arc::clone(&daemon.platform);
    daemon.hide_panel_and_launch_external(&app, target_bid, move || {
        if let Err(e) = platform.open_url(&url) {
            tracing::warn!("open_external_url failed: {e}");
        }
    });
    Ok(())
}

#[tauri::command]
fn get_permissions_status(daemon: State<'_, Arc<BeckDaemon>>) -> SystemPermissionsStatus {
    daemon.get_permissions_status()
}

#[tauri::command]
fn request_accessibility_permission(
    daemon: State<'_, Arc<BeckDaemon>>,
) -> Result<SystemPermissionsStatus, String> {
    beck_platform::permissions::request_accessibility_permission().map_err(|e| e.to_string())?;
    Ok(daemon.get_permissions_status())
}

#[tauri::command]
fn open_accessibility_settings() -> Result<(), String> {
    beck_platform::permissions::open_accessibility_settings().map_err(|e| e.to_string())
}

#[tauri::command]
fn open_keyboard_shortcuts_settings() -> Result<(), String> {
    beck_platform::permissions::open_keyboard_shortcuts_settings().map_err(|e| e.to_string())
}

#[tauri::command]
fn complete_onboarding(daemon: State<'_, Arc<BeckDaemon>>) -> Result<(), String> {
    daemon.complete_onboarding().map_err(|e| e.to_string())
}

pub fn run() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let daemon = BeckDaemon::init().expect("failed to initialize beck daemon");
    crate::account::ensure_windows_url_scheme_registered();
    crate::account::process_startup_deep_links(&daemon.account, std::env::args().skip(1));
    let daemon_setup = Arc::clone(&daemon);
    let daemon_events = Arc::clone(&daemon);
    let daemon_blur = Arc::clone(&daemon);
    let icons_dir = daemon.paths.icons_cache_dir();

    let mut app = tauri::Builder::default()
        .manage(daemon)
        .register_uri_scheme_protocol("beckicon", move |_ctx, req| {
            let file_name = req
                .uri()
                .path()
                .trim_start_matches('/')
                .to_string();
            let valid = !file_name.is_empty()
                && file_name.ends_with(".png")
                && file_name
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'.' || b == b'-');
            if valid {
                let path = icons_dir.join(&file_name);
                if let Ok(bytes) = std::fs::read(&path) {
                    return tauri::http::Response::builder()
                        .status(200)
                        .header("Content-Type", "image/png")
                        .header("Cache-Control", "public, max-age=31536000")
                        .body(bytes)
                        .unwrap();
                }
            }
            tauri::http::Response::builder()
                .status(404)
                .body(Vec::new())
                .unwrap()
        })
        .setup(move |app| {
            // Note: ActivationPolicy::Accessory is set on `app` BEFORE `app.run()` below so tao
            // applies Accessory during `applicationDidFinishLaunching:` before the "main" NSWindow
            // is created; setting it here is too late for WindowServer fullscreen-Space eligibility.
            let dark_default = daemon_setup.workspace.read().config.general.theme != "light";
            let initial_preset = daemon_setup.active_panel_preset();
            daemon_setup.record_panel_height(initial_preset.max_height);
            let daemon_resign = Arc::clone(&daemon_setup);
            let app_resign = app.handle().clone();
            beck_platform::panel::set_panel_resign_key_handler(move || {
                daemon_resign.hide_panel_on_blur(&app_resign);
            });
            if let Some(win) = app.get_webview_window("main")
                && let Ok(ns_win) = win.ns_window()
            {
                unsafe {
                    let _ = beck_platform::panel::configure_non_activating_panel(
                        ns_win,
                        dark_default,
                    );
                    beck_platform::panel::reposition_panel_for_preset(
                        ns_win,
                        initial_preset,
                        initial_preset.max_height,
                    );
                }
            }

            daemon_setup.start_background_services(app.handle().clone());

            // Let the WebView finish its first hydrated frame before revealing on cold start
            // to eliminate empty vibrancy flash, with a short fallback so launch stays snappy.
            let daemon_fallback = Arc::clone(&daemon_setup);
            let app_fallback = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(300));
                daemon_fallback.reveal_initial_panel(&app_fallback);
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_bootstrap_state,
            query_root,
            execute_root_item,
            execute_calc_action,
            execute_fallback,
            query_split_items,
            get_split_preview,
            execute_split_item,
            get_secondary_actions,
            execute_secondary_action,
            stream_retry_or_followup,
            stream_finish_action,
            cancel_active_stream,
            panel_resize,
            set_panel_custom_size,
            panel_hide,
            reveal_initial_panel,
            panel_ready_flush,
            set_panel_theme,
            open_config_file,
            copy_text_silent,
            get_settings,
            update_settings,
            get_sync_status,
            update_sync_config,
            save_s3_credentials,
            setup_sync_passphrase,
            trigger_sync_now,
            get_usage_stats,
            record_shortcut,
            export_usage_stats,
            export_wrapped_png,
            list_uninstallable_apps,
            inspect_uninstall_plan,
            execute_uninstall_app,
            updater_get_status,
            updater_check_now,
            updater_download_update,
            updater_commit_restart,
            updater_take_handoff,
            open_external_url,
            get_permissions_status,
            request_accessibility_permission,
            open_accessibility_settings,
            open_keyboard_shortcuts_settings,
            open_login_items_settings,
            complete_onboarding,
            account::account_get_status,
            account::account_connect_server,
            account::account_disconnect_server,
            account::account_sign_out,
            account::account_start_browser_sign_in,
            account::account_start_device_sign_in,
            account::account_cancel_device_sign_in,
            account::account_login_with_recovery_key,
            account::account_unlock_with_recovery_key,
            account::account_refresh_status,
            account::account_revoke_session,
            account::account_set_sync_paused,
            account::account_sync_now,
        ])
        .on_window_event(move |window, event| {
            if let tauri::WindowEvent::Focused(false) = event {
                daemon_blur.hide_panel_on_blur(window.app_handle());
            }
        })
        .build(tauri::generate_context!())
        .expect("error while building beck");

    // Must be configured before `app.run()` so tao's `applicationDidFinishLaunching:` applies
    // Accessory instead of defaulting to Regular (which overrides Info.plist LSUIElement and
    // strips FullScreenAuxiliary space eligibility from the subsequently created "main" window).
    #[cfg(target_os = "macos")]
    app.set_activation_policy(tauri::ActivationPolicy::Accessory);

    app.run(move |app_handle, event| {
        match event {
            tauri::RunEvent::Reopen { .. } => {
                daemon_events.show_panel(app_handle);
            }
            #[cfg(any(target_os = "macos", target_os = "ios"))]
            tauri::RunEvent::Opened { urls } => {
                crate::account::handle_app_deep_links(&daemon_events, &urls);
            }
            _ => {}
        }
    });
}
