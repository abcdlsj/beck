use crate::debounce::TrailingDebouncer;
use crate::paths::BeckPaths;
use anyhow::{Context, Result};
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BeckConfig {
    pub general: GeneralConfig,
    pub clipboard: ClipboardConfig,
    pub ai: AiConfig,
    pub quicklinks: Vec<QuicklinkDef>,
    pub sync: SyncConfig,
}

impl BeckConfig {
    /// Atomically persists the plain-text config back to `~/.config/beck/config.toml`.
    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let body = toml::to_string_pretty(self)
            .with_context(|| format!("failed serializing {}", path.display()))?;
        let tmp = path.with_extension("toml.tmp");
        fs::write(&tmp, body)?;
        fs::rename(&tmp, path)?;
        Ok(())
    }
}

impl Default for BeckConfig {
    fn default() -> Self {
        Self {
            general: GeneralConfig::default(),
            clipboard: ClipboardConfig::default(),
            ai: AiConfig::default(),
            quicklinks: Vec::new(),
            sync: SyncConfig::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GeneralConfig {
    pub hotkey: String,
    pub language: String,
    pub theme: String,
    pub layout_size: String,
    pub interface_font: String,
    pub text_font: String,
    pub search_engine_url: String,
    pub default_ai_prompt: String,
    pub shuangpin_scheme: String,
    pub launch_at_login: bool,
}

impl GeneralConfig {
    pub fn normalized_language(&self) -> &'static str {
        match self.language.trim().to_ascii_lowercase().as_str() {
            "zh" | "zh-cn" | "zh-hans" => "zh",
            "en" | "en-us" => "en",
            _ => "system",
        }
    }

    pub fn normalized_layout_size(&self) -> &'static str {
        match self.layout_size.trim().to_ascii_lowercase().as_str() {
            "compact" => "compact",
            "large" => "large",
            _ => "default",
        }
    }
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            hotkey: "Option+Space".to_string(),
            language: "system".to_string(),
            theme: "system".to_string(),
            layout_size: "default".to_string(),
            interface_font: "SF Pro Text".to_string(),
            text_font: "JetBrains Mono".to_string(),
            search_engine_url: "https://www.google.com/search?q={{query}}".to_string(),
            default_ai_prompt: "explain".to_string(),
            shuangpin_scheme: "xiaohe".to_string(),
            launch_at_login: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipboardConfig {
    pub retention_days: u32,
    pub max_items: usize,
    /// Action on Enter in Clipboard History: "copy" | "paste"
    pub enter_action: String,
    pub blacklist_bundle_ids: Vec<String>,
}

impl ClipboardConfig {
    pub fn normalized_enter_action(&self) -> &'static str {
        if self.enter_action.trim().eq_ignore_ascii_case("paste") {
            "paste"
        } else {
            "copy"
        }
    }

    pub fn is_copy_on_enter(&self) -> bool {
        self.normalized_enter_action() == "copy"
    }
}

impl Default for ClipboardConfig {
    fn default() -> Self {
        Self {
            retention_days: 30,
            max_items: 2000,
            enter_action: "copy".to_string(),
            blacklist_bundle_ids: vec![
                "com.agilebits.onepassword7".into(),
                "com.1password.1password".into(),
                "com.bitwarden.desktop".into(),
                "com.apple.keychainaccess".into(),
                "org.keepassxc.keepassxc".into(),
                "com.lastpass.LastPass".into(),
            ],
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AiConfig {
    pub providers: BTreeMap<String, AiProviderConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiProviderConfig {
    /// "openai" | "anthropic" | "gemini" | "ollama" | "cli"
    pub kind: String,
    pub endpoint: Option<String>,
    pub api_key_env: Option<String>,
    pub api_key_keychain: Option<String>,
    pub default_model: Option<String>,
    pub fallback_model: Option<String>,
    /// For kind = "cli"
    pub command: Option<String>,
    pub args: Vec<String>,
}

impl Default for AiProviderConfig {
    fn default() -> Self {
        Self {
            kind: "openai".to_string(),
            endpoint: None,
            api_key_env: None,
            api_key_keychain: None,
            default_model: None,
            fallback_model: None,
            command: None,
            args: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuicklinkDef {
    pub id: String,
    pub title: String,
    pub alias: Option<String>,
    pub url_template: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SyncMode {
    #[default]
    Off,
    Git,
    S3,
}

impl SyncMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Git => "git",
            Self::S3 => "s3",
        }
    }

    pub fn from_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "git" => Self::Git,
            "s3" | "r2" => Self::S3,
            _ => Self::Off,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SyncConfig {
    pub mode: SyncMode,
    pub git: GitSyncConfig,
    pub s3: S3SyncConfig,
}

impl SyncConfig {
    /// Resolves the single active sync backend (`off` | `git` | `s3`), seamlessly honoring
    /// legacy `git.enabled` / `s3.enabled` configs where `mode` was not yet explicitly written.
    pub fn effective_mode(&self) -> SyncMode {
        if self.mode != SyncMode::Off {
            return self.mode;
        }
        if self.s3.enabled {
            SyncMode::S3
        } else if self.git.enabled {
            SyncMode::Git
        } else {
            SyncMode::Off
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct GitSyncConfig {
    pub enabled: bool,
    pub remote: String,
    pub branch: String,
    pub debounce_secs: u64,
    pub pull_interval_secs: u64,
}

impl Default for GitSyncConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            remote: "origin".to_string(),
            branch: "main".to_string(),
            debounce_secs: 5,
            pull_interval_secs: 300,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct S3SyncConfig {
    pub enabled: bool,
    pub endpoint: String,
    pub region: String,
    pub bucket: String,
    pub prefix: String,
    pub access_key_keychain: String,
    pub secret_key_keychain: String,
    pub access_key_env: String,
    pub secret_key_env: String,
    pub keychain_master_key: String,
    pub push_debounce_secs: u64,
    pub pull_interval_secs: u64,
    pub max_blob_mb: u64,
    pub oplog_retention_days: u32,
}

impl Default for S3SyncConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            endpoint: String::new(),
            region: "auto".to_string(),
            bucket: String::new(),
            prefix: "beck/".to_string(),
            access_key_keychain: "beck-s3-access-key".to_string(),
            secret_key_keychain: "beck-s3-secret-key".to_string(),
            access_key_env: "BECK_S3_ACCESS_KEY".to_string(),
            secret_key_env: "BECK_S3_SECRET_KEY".to_string(),
            keychain_master_key: "beck-sync-master-key".to_string(),
            push_debounce_secs: 5,
            pull_interval_secs: 300,
            max_blob_mb: 20,
            oplog_retention_days: 14,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnippetDef {
    pub id: String,
    pub title: String,
    /// Optional global silent expansion abbreviation (e.g. `;date`)
    pub keyword: Option<String>,
    /// Optional launcher alias
    pub alias: Option<String>,
    pub content: String,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(skip)]
    pub source_path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PromptInputSource {
    #[default]
    SelectionOrClipboard,
    Selection,
    Args,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PromptOutputMode {
    #[default]
    Canvas,
    ReplaceSelection,
    CopyAndClose,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PromptDef {
    pub id: String,
    pub title: String,
    pub alias: Option<String>,
    pub provider: String,
    pub model: Option<String>,
    pub fallback_provider: Option<String>,
    pub fallback_model: Option<String>,
    pub input: PromptInputSource,
    pub output: PromptOutputMode,
    pub system: Option<String>,
    pub body: String,
    pub source_path: PathBuf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ScriptMode {
    #[default]
    List,
    Stream,
    Silent,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScriptDef {
    pub id: String,
    pub title: String,
    pub subtitle: Option<String>,
    pub alias: Option<String>,
    pub mode: ScriptMode,
    pub args: Vec<String>,
    pub path: PathBuf,
}

#[derive(Debug, Clone, Default)]
pub struct LoadedWorkspaceConfig {
    pub config: BeckConfig,
    pub snippets: Vec<SnippetDef>,
    pub prompts: Vec<PromptDef>,
    pub scripts: Vec<ScriptDef>,
}

impl LoadedWorkspaceConfig {
    pub fn load(paths: &BeckPaths) -> Result<Self> {
        let config_path = paths.config_file();
        let local_path = paths.local_config_file();

        let mut merged_val = if config_path.exists() {
            let raw = fs::read_to_string(&config_path)
                .with_context(|| format!("failed reading {}", config_path.display()))?;
            toml::from_str::<toml::Value>(&raw)
                .with_context(|| format!("failed parsing {}", config_path.display()))?
        } else {
            toml::Value::Table(toml::map::Map::new())
        };

        // Optional machine-local override (`~/.config/beck/local.toml`, gitignored)
        if local_path.exists() {
            let raw_local = fs::read_to_string(&local_path)
                .with_context(|| format!("failed reading {}", local_path.display()))?;
            let local_val = toml::from_str::<toml::Value>(&raw_local)
                .with_context(|| format!("failed parsing {}", local_path.display()))?;
            merge_toml_values(&mut merged_val, local_val);
        }

        let config: BeckConfig = merged_val
            .try_into()
            .with_context(|| format!("failed deserializing {}", config_path.display()))?;

        let snippets = load_snippets(&paths.snippets_dir())?;
        let prompts = load_prompts(&paths.prompts_dir())?;
        let scripts = load_scripts(&paths.scripts_dir())?;

        Ok(Self {
            config,
            snippets,
            prompts,
            scripts,
        })
    }

    /// Loads workspace config on startup, falling back to in-memory defaults if
    /// `config.toml` / `local.toml` cannot be parsed. Never renames or modifies
    /// the user's on-disk file so Git/S3 sync stays clean.
    pub fn load_or_fallback(paths: &BeckPaths) -> (Self, Option<String>) {
        match Self::load(paths) {
            Ok(loaded) => (loaded, None),
            Err(err) => {
                let reason = format!("{err:#}");
                let first_line = reason.lines().next().unwrap_or("invalid config.toml");
                let summary = format!("Config parse failed (using defaults): {first_line}");
                let fallback = Self {
                    config: BeckConfig::default(),
                    snippets: load_snippets(&paths.snippets_dir()).unwrap_or_default(),
                    prompts: load_prompts(&paths.prompts_dir()).unwrap_or_default(),
                    scripts: load_scripts(&paths.scripts_dir()).unwrap_or_default(),
                };
                (fallback, Some(summary))
            }
        }
    }
}

fn merge_toml_values(base: &mut toml::Value, overlay: toml::Value) {
    match (base, overlay) {
        (toml::Value::Table(base_tbl), toml::Value::Table(overlay_tbl)) => {
            for (k, v) in overlay_tbl {
                match base_tbl.get_mut(&k) {
                    Some(existing) => merge_toml_values(existing, v),
                    None => {
                        base_tbl.insert(k, v);
                    }
                }
            }
        }
        (base_slot, overlay_val) => {
            *base_slot = overlay_val;
        }
    }
}

#[derive(Deserialize)]
struct SnippetFileToml {
    #[serde(default)]
    snippets: Vec<SnippetDef>,
}

fn load_snippets(dir: &Path) -> Result<Vec<SnippetDef>> {
    let mut out = Vec::new();
    if !dir.exists() {
        return Ok(out);
    }
    let mut entries: Vec<_> = fs::read_dir(dir)?.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.path());
    for entry in entries {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let ext = path.extension().and_then(|s| s.to_str()).unwrap_or("");
        if ext == "toml" {
            let raw = match fs::read_to_string(&path) {
                Ok(s) => s,
                Err(_) => continue,
            };
            if let Ok(multi) = toml::from_str::<SnippetFileToml>(&raw)
                && !multi.snippets.is_empty()
            {
                for mut snip in multi.snippets {
                    snip.source_path = path.clone();
                    out.push(snip);
                }
                continue;
            }
            if let Ok(mut single) = toml::from_str::<SnippetDef>(&raw) {
                single.source_path = path.clone();
                out.push(single);
            }
        } else if ext == "md"
            && let Ok(raw) = fs::read_to_string(&path)
        {
            let (meta, body) = parse_frontmatter(&raw);
            let stem = path
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("snippet")
                .to_string();
            out.push(SnippetDef {
                id: meta.get("id").cloned().unwrap_or_else(|| stem.clone()),
                title: meta.get("title").cloned().unwrap_or(stem),
                keyword: meta.get("keyword").cloned().filter(|s| !s.is_empty()),
                alias: meta.get("alias").cloned().filter(|s| !s.is_empty()),
                content: body.trim().to_string(),
                tags: meta
                    .get("tags")
                    .map(|t| {
                        t.split(',')
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default(),
                source_path: path,
            });
        }
    }
    Ok(out)
}

fn load_prompts(dir: &Path) -> Result<Vec<PromptDef>> {
    let mut out = Vec::new();
    if !dir.exists() {
        return Ok(out);
    }
    let mut entries: Vec<_> = fs::read_dir(dir)?.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.path());
    for entry in entries {
        let path = entry.path();
        if !path.is_file() || path.extension().and_then(|s| s.to_str()) != Some("md") {
            continue;
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let (meta, body) = parse_frontmatter(&raw);
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("prompt")
            .to_string();
        let input = match meta.get("input").map(|s| s.as_str()) {
            Some("selection") => PromptInputSource::Selection,
            Some("args") => PromptInputSource::Args,
            _ => PromptInputSource::SelectionOrClipboard,
        };
        let output = match meta.get("output").map(|s| s.as_str()) {
            Some("replace_selection") => PromptOutputMode::ReplaceSelection,
            Some("copy_and_close") => PromptOutputMode::CopyAndClose,
            _ => PromptOutputMode::Canvas,
        };
        out.push(PromptDef {
            id: meta.get("id").cloned().unwrap_or_else(|| stem.clone()),
            title: meta.get("title").cloned().unwrap_or(stem),
            alias: meta.get("alias").cloned().filter(|s| !s.is_empty()),
            provider: meta
                .get("provider")
                .cloned()
                .unwrap_or_else(|| "openai".to_string()),
            model: meta.get("model").cloned().filter(|s| !s.is_empty()),
            fallback_provider: meta
                .get("fallback_provider")
                .cloned()
                .filter(|s| !s.is_empty()),
            fallback_model: meta
                .get("fallback_model")
                .cloned()
                .filter(|s| !s.is_empty()),
            input,
            output,
            system: meta.get("system").cloned().filter(|s| !s.is_empty()),
            body: body.trim().to_string(),
            source_path: path,
        });
    }
    Ok(out)
}

fn load_scripts(dir: &Path) -> Result<Vec<ScriptDef>> {
    let mut out = Vec::new();
    if !dir.exists() {
        return Ok(out);
    }
    let mut entries: Vec<_> = fs::read_dir(dir)?.filter_map(|e| e.ok()).collect();
    entries.sort_by_key(|e| e.path());
    for entry in entries {
        let path = entry.path();
        let Ok(meta) = fs::metadata(&path) else {
            continue;
        };
        if !meta.is_file() || (meta.permissions().mode() & 0o111) == 0 {
            continue;
        }
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("script")
            .to_string();
        let mut title = stem.clone();
        let mut subtitle = None;
        let mut alias = None;
        let mut mode = ScriptMode::List;
        let mut args = Vec::new();

        // Parse header annotations from first 30 lines (gracefully handles compiled binaries too)
        if let Ok(bytes) = fs::read(&path) {
            let head_len = bytes.len().min(4096);
            if let Ok(text) = std::str::from_utf8(&bytes[..head_len]) {
                for line in text.lines().take(30) {
                    let trimmed = line.trim().trim_start_matches(&['#', '/', ' '][..]);
                    if let Some(v) = trimmed.strip_prefix("@beck.title") {
                        let v = v.trim_start_matches(&[':', ' '][..]).trim();
                        if !v.is_empty() {
                            title = v.to_string();
                        }
                    } else if let Some(v) = trimmed.strip_prefix("@beck.subtitle") {
                        let v = v.trim_start_matches(&[':', ' '][..]).trim();
                        if !v.is_empty() {
                            subtitle = Some(v.to_string());
                        }
                    } else if let Some(v) = trimmed.strip_prefix("@beck.alias") {
                        let v = v.trim_start_matches(&[':', ' '][..]).trim();
                        if !v.is_empty() {
                            alias = Some(v.to_string());
                        }
                    } else if let Some(v) = trimmed.strip_prefix("@beck.mode") {
                        let v = v.trim_start_matches(&[':', ' '][..]).trim();
                        mode = match v {
                            "stream" => ScriptMode::Stream,
                            "silent" => ScriptMode::Silent,
                            _ => ScriptMode::List,
                        };
                    } else if let Some(v) = trimmed.strip_prefix("@beck.args") {
                        let v = v.trim_start_matches(&[':', ' '][..]).trim();
                        args = v
                            .split(',')
                            .map(|a| a.trim().to_string())
                            .filter(|a| !a.is_empty())
                            .collect();
                    }
                }
            }
        }

        out.push(ScriptDef {
            id: stem,
            title,
            subtitle,
            alias,
            mode,
            args,
            path,
        });
    }
    Ok(out)
}

/// Minimal dependency-free YAML-like frontmatter parser for `--- ... ---`.
pub fn parse_frontmatter(raw: &str) -> (BTreeMap<String, String>, String) {
    let mut map = BTreeMap::new();
    let trimmed = raw.trim_start_matches('\u{feff}');
    if !trimmed.starts_with("---\n") && !trimmed.starts_with("---\r\n") {
        return (map, raw.to_string());
    }
    let rest = &trimmed[3..].trim_start_matches(&['\r', '\n'][..]);
    if let Some(end_idx) = rest.find("\n---") {
        let header = &rest[..end_idx];
        let body = rest[end_idx + 4..].trim_start_matches(&['\r', '\n'][..]);
        for line in header.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some((k, v)) = line.split_once(':') {
                let val = v.trim().trim_matches('"').trim_matches('\'').to_string();
                map.insert(k.trim().to_string(), val);
            }
        }
        (map, body.to_string())
    } else {
        (map, raw.to_string())
    }
}

const CONFIG_WATCH_DEBOUNCE_QUIET: Duration = Duration::from_millis(180);
const CONFIG_WATCH_DEBOUNCE_MAX_WAIT: Duration = Duration::from_millis(1000);

fn is_ignorable_config_path(path: &Path) -> bool {
    if path.components().any(|c| c.as_os_str() == ".git") {
        return true;
    }
    if let Some(ext) = path.extension().and_then(|s| s.to_str())
        && matches!(ext, "tmp" | "swp" | "swx")
    {
        return true;
    }
    if let Some(name) = path.file_name().and_then(|s| s.to_str())
        && (name == ".DS_Store" || name.ends_with('~') || (name.starts_with('#') && name.ends_with('#')))
    {
        return true;
    }
    false
}

/// Classifies a filesystem event under `~/.config/beck/`.
/// Returns `None` for read-only/ignorable events, or `Some(affects_synced_files)` where
/// `false` means only machine-local `local.toml` changed.
fn classify_config_event(ev: &Event) -> Option<bool> {
    if matches!(ev.kind, EventKind::Access(_)) || ev.paths.is_empty() {
        return None;
    }
    let relevant: Vec<&PathBuf> = ev
        .paths
        .iter()
        .filter(|p| !is_ignorable_config_path(p))
        .collect();
    if relevant.is_empty() {
        return None;
    }
    let is_local_only = relevant
        .iter()
        .all(|p| p.file_name().and_then(|s| s.to_str()) == Some("local.toml"));
    Some(!is_local_only)
}

/// Watches `~/.config/beck/` recursively with trailing-edge debouncing so atomic saves
/// and multi-file edits settle before reloading.
/// The callback receives `affects_synced_files`: `false` only when every event in the
/// coalesced burst touched machine-local `local.toml`.
pub struct ConfigWatcher {
    // Drop watcher before debouncer so no events arrive while the worker thread shuts down.
    _watcher: RecommendedWatcher,
    _debouncer: Arc<TrailingDebouncer<bool>>,
}

impl ConfigWatcher {
    pub fn start<F>(config_dir: &Path, on_change: F) -> Result<Self>
    where
        F: Fn(bool) + Send + Sync + 'static,
    {
        let debouncer = Arc::new(TrailingDebouncer::<bool>::new(
            "beck-config-watch-debounce",
            CONFIG_WATCH_DEBOUNCE_QUIET,
            CONFIG_WATCH_DEBOUNCE_MAX_WAIT,
            on_change,
        ));
        let debouncer_cb = Arc::clone(&debouncer);
        let mut watcher =
            notify::recommended_watcher(move |res: notify::Result<Event>| match res {
                Ok(ev) => {
                    if let Some(affects_synced) = classify_config_event(&ev) {
                        debouncer_cb.trigger_with(|synced| *synced |= affects_synced);
                    }
                }
                Err(err) => {
                    tracing::warn!("config watcher error: {err}");
                }
            })?;
        watcher.watch(config_dir, RecursiveMode::Recursive)?;
        Ok(Self {
            _watcher: watcher,
            _debouncer: debouncer,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_seeded_config_prompts_and_snippets() {
        let base = std::env::temp_dir().join(format!("beck-cfg-test-{}", uuid::Uuid::new_v4()));
        let paths = BeckPaths::from_roots(
            base.join("config"),
            base.join("state"),
            base.join("cache"),
        );
        paths.seed_defaults_if_missing().unwrap();

        // Add an executable test script
        let script_path = paths.scripts_dir().join("hello.sh");
        fs::write(
            &script_path,
            "#!/bin/sh\n# @beck.title: Hello Script\n# @beck.alias: hi\n# @beck.mode: list\n# @beck.args: name\necho '{}'\n",
        )
        .unwrap();
        let mut perms = fs::metadata(&script_path).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(&script_path, perms).unwrap();

        let loaded = LoadedWorkspaceConfig::load(&paths).unwrap();
        assert_eq!(loaded.config.general.hotkey, "Option+Space");
        assert_eq!(loaded.config.clipboard.normalized_enter_action(), "copy");
        assert!(loaded.config.clipboard.is_copy_on_enter());
        assert_eq!(loaded.snippets.len(), 3);
        assert_eq!(loaded.prompts.len(), 2);
        assert_eq!(loaded.scripts.len(), 1);
        assert_eq!(loaded.scripts[0].title, "Hello Script");
        assert_eq!(loaded.scripts[0].alias.as_deref(), Some("hi"));
        assert_eq!(loaded.scripts[0].args, vec!["name"]);

        // Machine-local `local.toml` deep-merges over `config.toml` without wiping sibling keys
        fs::write(
            paths.local_config_file(),
            "[general]\nhotkey = \"Command+Space\"\n[clipboard]\nenter_action = \"paste\"\n",
        )
        .unwrap();
        let overridden = LoadedWorkspaceConfig::load(&paths).unwrap();
        assert_eq!(overridden.config.general.hotkey, "Command+Space");
        assert_eq!(overridden.config.general.theme, "system");
        assert_eq!(overridden.config.general.shuangpin_scheme, "xiaohe");
        assert_eq!(overridden.config.clipboard.normalized_enter_action(), "paste");
        assert!(!overridden.config.clipboard.is_copy_on_enter());
        assert_eq!(overridden.config.clipboard.retention_days, 30);

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn load_or_fallback_keeps_broken_config_file_untouched() {
        let base = std::env::temp_dir().join(format!("beck-cfg-broken-{}", uuid::Uuid::new_v4()));
        let paths = BeckPaths::from_roots(
            base.join("config"),
            base.join("state"),
            base.join("cache"),
        );
        paths.seed_defaults_if_missing().unwrap();

        let broken = "[general\nhotkey = \"Command+Space\"\n";
        fs::write(paths.config_file(), broken).unwrap();

        let (loaded, err) = LoadedWorkspaceConfig::load_or_fallback(&paths);
        assert!(err.is_some(), "expected parse error summary");
        assert_eq!(loaded.config.general.hotkey, "Option+Space");
        // User's broken config.toml must remain untouched on disk (no rename/overwrite).
        assert_eq!(fs::read_to_string(paths.config_file()).unwrap(), broken);

        let _ = fs::remove_dir_all(base);
    }

    #[test]
    fn config_event_classification_filters_noise_and_distinguishes_local_toml() {
        use notify::event::{AccessKind, ModifyKind};

        let access = Event {
            kind: EventKind::Access(AccessKind::Read),
            paths: vec![PathBuf::from("/tmp/config.toml")],
            attrs: Default::default(),
        };
        assert_eq!(classify_config_event(&access), None);

        let git_and_tmp = Event {
            kind: EventKind::Modify(ModifyKind::Any),
            paths: vec![
                PathBuf::from("/tmp/.git/index.lock"),
                PathBuf::from("/tmp/config.toml.tmp"),
                PathBuf::from("/tmp/config.toml~"),
                PathBuf::from("/tmp/.DS_Store"),
            ],
            attrs: Default::default(),
        };
        assert_eq!(classify_config_event(&git_and_tmp), None);

        let local_only = Event {
            kind: EventKind::Modify(ModifyKind::Any),
            paths: vec![PathBuf::from("/tmp/local.toml")],
            attrs: Default::default(),
        };
        assert_eq!(classify_config_event(&local_only), Some(false));

        let mixed = Event {
            kind: EventKind::Modify(ModifyKind::Any),
            paths: vec![
                PathBuf::from("/tmp/local.toml"),
                PathBuf::from("/tmp/config.toml"),
            ],
            attrs: Default::default(),
        };
        assert_eq!(classify_config_event(&mixed), Some(true));
    }
}
