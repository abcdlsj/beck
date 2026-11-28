use crate::config::{PromptDef, QuicklinkDef, ScriptDef, SnippetDef};
use crate::pinyin::{SearchIndexText, ShuangpinScheme};
use crate::platform_api::{AppInfo, PortProcessInfo, WindowTileAction};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogKind {
    App,
    Window,
    Port,
    Clipboard,
    Snippet,
    Quicklink,
    Prompt,
    Script,
    Builtin,
}

impl CatalogKind {
    pub fn badge_label(&self) -> &'static str {
        match self {
            Self::App => "App",
            Self::Window => "Window",
            Self::Port => "Port",
            Self::Clipboard => "Clipboard",
            Self::Snippet => "Snippet",
            Self::Quicklink => "Link",
            Self::Prompt => "Prompt",
            Self::Script => "Script",
            Self::Builtin => "Command",
        }
    }
}

/// Secondary action shown in the `⌘K` bottom-right popover (DESIGN.md Section 6.5).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecondaryAction {
    pub id: String,
    pub title: String,
    pub shortcut: Option<String>,
    pub danger: bool,
}

/// Unified homogeneous item stored in the in-memory catalog (DESIGN.md Section 2.2).
#[derive(Debug, Clone)]
pub struct CatalogEntry {
    pub id: String,
    pub kind: CatalogKind,
    pub title: String,
    pub subtitle: String,
    pub configured_alias: Option<String>,
    pub icon_path: Option<String>,
    pub color_hex: Option<String>,
    pub arg_slots: Vec<String>,
    pub search_primary: SearchIndexText,
    pub search_secondary: SearchIndexText,
    pub payload: CatalogPayload,
}

#[derive(Debug, Clone)]
pub enum CatalogPayload {
    App(AppInfo),
    Window(WindowTileAction),
    Port(PortProcessInfo),
    Snippet(SnippetDef),
    Quicklink(QuicklinkDef),
    Prompt(PromptDef),
    Script(ScriptDef),
    OpenClipboardHistory,
    OpenSnippetsBrowser,
    OpenSettings,
    OpenStats,
    OpenUninstall,
    OpenConfigFile,
    TriggerGitSync,
    TriggerS3Sync,
    ReloadConfig,
    QuitApp,
}

/// Lightweight projected slice item sent across IPC (a few KB per query per Section 2.1).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectedItem {
    pub id: String,
    pub kind: CatalogKind,
    pub badge: String,
    pub title: String,
    pub subtitle: String,
    pub pinned_alias: Option<String>,
    pub icon_path: Option<String>,
    pub color_hex: Option<String>,
    pub arg_slots: Vec<String>,
    pub danger_secondary: bool,
}

impl CatalogEntry {
    pub fn project(&self, pinned_alias: Option<String>) -> ProjectedItem {
        ProjectedItem {
            id: self.id.clone(),
            kind: self.kind,
            badge: self.kind.badge_label().to_string(),
            title: self.title.clone(),
            subtitle: self.subtitle.clone(),
            pinned_alias: pinned_alias.or_else(|| self.configured_alias.clone()),
            icon_path: self.icon_path.clone(),
            color_hex: self.color_hex.clone(),
            arg_slots: self.arg_slots.clone(),
            danger_secondary: self.kind == CatalogKind::Port,
        }
    }

    pub fn from_app(app: AppInfo, scheme: ShuangpinScheme) -> Self {
        let display_title = app
            .localized_name
            .clone()
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| app.name.clone());
        let subtitle = if app.localized_name.is_some() && display_title != app.name {
            app.name.clone()
        } else {
            app.path.to_string_lossy().to_string()
        };
        let file_stem = app
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        let secondary_raw = if !file_stem.is_empty()
            && !file_stem.eq_ignore_ascii_case(&display_title)
            && !file_stem.eq_ignore_ascii_case(&app.name)
        {
            format!("{} {}", app.name, file_stem)
        } else {
            app.name.clone()
        };
        let search_primary = SearchIndexText::build(&display_title, scheme);
        let search_secondary = SearchIndexText::build(&secondary_raw, scheme);
        Self {
            id: format!("app:{}", app.id),
            kind: CatalogKind::App,
            title: display_title,
            subtitle,
            configured_alias: None,
            icon_path: app.icon_path.as_ref().map(|p| p.to_string_lossy().to_string()),
            color_hex: None,
            arg_slots: Vec::new(),
            search_primary,
            search_secondary,
            payload: CatalogPayload::App(app),
        }
    }

    pub fn builtin_entries(scheme: ShuangpinScheme) -> Vec<Self> {
        let mut items = vec![
            Self::make_builtin(
                "builtin:clipboard",
                CatalogKind::Clipboard,
                "Clipboard History",
                "Search text, images, URLs, files & colors",
                Some("cb"),
                CatalogPayload::OpenClipboardHistory,
                scheme,
            ),
            Self::make_builtin(
                "builtin:snippets",
                CatalogKind::Snippet,
                "Snippets Browser",
                "Inspect and insert parameterized snippets",
                Some("sn"),
                CatalogPayload::OpenSnippetsBrowser,
                scheme,
            ),
            Self::make_builtin(
                "builtin:settings",
                CatalogKind::Builtin,
                "Settings (Beck)",
                "Appearance, global hotkey, shuangpin & config",
                Some("cfg"),
                CatalogPayload::OpenSettings,
                scheme,
            ),
            Self::make_builtin(
                "builtin:stats",
                CatalogKind::Builtin,
                "Stats & Wrapped",
                "Local usage analytics, streaks, top apps & JSON export",
                Some("stats"),
                CatalogPayload::OpenStats,
                scheme,
            ),
            Self::make_builtin(
                "builtin:uninstall",
                CatalogKind::Builtin,
                "Uninstall Applications",
                "Scan app bundles & ~/Library leftovers and move safely to Trash",
                Some("uninstall"),
                CatalogPayload::OpenUninstall,
                scheme,
            ),
            Self::make_builtin(
                "builtin:open-config",
                CatalogKind::Builtin,
                "Edit config.toml in Editor",
                "Open ~/.config/beck/config.toml in external editor",
                None,
                CatalogPayload::OpenConfigFile,
                scheme,
            ),
            Self::make_builtin(
                "builtin:quit",
                CatalogKind::Builtin,
                "Quit beck",
                "Exit background beck process",
                None,
                CatalogPayload::QuitApp,
                scheme,
            ),
            Self::make_builtin(
                "builtin:sync-git",
                CatalogKind::Builtin,
                "Sync Config (Git)",
                "Commit, rebase and push ~/.config/beck/",
                None,
                CatalogPayload::TriggerGitSync,
                scheme,
            ),
            Self::make_builtin(
                "builtin:sync-s3",
                CatalogKind::Builtin,
                "Sync State (S3 / R2)",
                "Encrypted HLC oplog & blob sync",
                None,
                CatalogPayload::TriggerS3Sync,
                scheme,
            ),
            Self::make_builtin(
                "builtin:reload",
                CatalogKind::Builtin,
                "Reload Configuration",
                "Re-read config.toml, snippets, prompts & scripts",
                None,
                CatalogPayload::ReloadConfig,
                scheme,
            ),
        ];

        for (action, id, title, subtitle) in WindowTileAction::all() {
            items.push(Self::make_builtin(
                id,
                CatalogKind::Window,
                title,
                subtitle,
                None,
                CatalogPayload::Window(*action),
                scheme,
            ));
        }

        items
    }

    fn make_builtin(
        id: &str,
        kind: CatalogKind,
        title: &str,
        subtitle: &str,
        alias: Option<&str>,
        payload: CatalogPayload,
        scheme: ShuangpinScheme,
    ) -> Self {
        Self {
            id: id.to_string(),
            kind,
            title: title.to_string(),
            subtitle: subtitle.to_string(),
            configured_alias: alias.map(str::to_string),
            icon_path: None,
            color_hex: None,
            arg_slots: Vec::new(),
            search_primary: SearchIndexText::build(title, scheme),
            search_secondary: SearchIndexText::build(subtitle, scheme),
            payload,
        }
    }
}
