use crate::config::{PromptDef, QuicklinkDef, ScriptDef, SnippetDef};
use crate::pinyin::{SearchIndexText, ShuangpinScheme};
use crate::platform_api::{AppInfo, PortProcessInfo, SystemAction, WindowTileAction};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogKind {
    App,
    Window,
    System,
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
            Self::System => "System",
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
    System(SystemAction),
    Port(PortProcessInfo),
    Snippet(SnippetDef),
    Quicklink(QuicklinkDef),
    Prompt(PromptDef),
    Script(ScriptDef),
    OpenClipboardHistory,
    OpenSnippetsBrowser,
    OpenSettings,
    OpenOnboarding,
    OpenStats,
    OpenUninstall,
    OpenProcessKiller,
    OpenConfigFile,
    TriggerSync,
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
    #[serde(default)]
    pub requires_confirmation: bool,
}

impl CatalogEntry {
    pub fn project(&self, pinned_alias: Option<String>) -> ProjectedItem {
        let requires_confirmation = matches!(
            self.payload,
            CatalogPayload::System(action) if action.requires_confirmation()
        );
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
            requires_confirmation,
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
                "builtin:onboarding",
                CatalogKind::Builtin,
                "Welcome & Setup Guide",
                "Permissions, global hotkey, core preferences & quick start",
                Some("guide"),
                CatalogPayload::OpenOnboarding,
                scheme,
            ),
            Self::make_builtin(
                "builtin:stats",
                CatalogKind::Builtin,
                "Beck Wrapped & Stats",
                "Annual Wrapped poster, usage analytics, streaks & PNG/JSON export",
                Some("wrapped"),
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
                "builtin:kill-process",
                CatalogKind::Builtin,
                "Kill Process",
                "Search running processes and terminate (SIGTERM / SIGKILL)",
                Some("kill"),
                CatalogPayload::OpenProcessKiller,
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
                "builtin:sync",
                CatalogKind::Builtin,
                "Sync Now",
                "Sync across devices (Git or S3/R2 E2EE)",
                None,
                CatalogPayload::TriggerSync,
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

        for (action, id, title, subtitle) in SystemAction::all() {
            items.push(Self::make_builtin(
                id,
                CatalogKind::System,
                title,
                subtitle,
                None,
                CatalogPayload::System(*action),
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
        let zh_keywords = match id {
            "builtin:clipboard" => "剪贴板历史 剪贴板",
            "builtin:snippets" => "文本片段 快捷短语 模板",
            "builtin:settings" => "偏好设置 设置 语言 快捷键",
            "builtin:onboarding" => "使用引导 上手指南 辅助功能 权限 向导",
            "builtin:stats" => "stats wrapped 2026 使用统计 年度总结 年度报告 统计",
            "builtin:uninstall" => "卸载应用 清理残留 卸载",
            "builtin:kill-process" => "process ps 杀进程 结束进程 强制退出 进程管理 进程",
            "builtin:open-config" => "编辑配置文件 配置文件",
            "builtin:quit" => "退出 退出应用",
            "builtin:sync" => "立即同步 跨设备同步",
            "builtin:reload" => "重载配置 刷新配置",
            "win:left" => "左半屏 窗口左分屏 分屏",
            "win:right" => "右半屏 窗口右分屏 分屏",
            "win:top" => "上半屏 窗口上分屏",
            "win:bottom" => "下半屏 窗口下分屏",
            "win:center75" => "居中 窗口居中",
            "win:max" => "最大化 全屏填充",
            "win:next-display" => "移至下一显示器 下一个屏幕",
            "win:prev-display" => "移至上一显示器 上一个屏幕",
            "sys:empty-trash" => "bin clear trash 清空废纸篓 清空垃圾桶 废纸篓 垃圾桶",
            "sys:open-trash" => "bin finder trash 打开废纸篓 查看废纸篓 垃圾桶",
            "sys:toggle-hidden-files" => "dotfiles show hide finder 显示隐藏文件 切换隐藏文件 隐藏文件 访达",
            "sys:eject-all-disks" => "unmount drives usb volume 推出全部磁盘 推出磁盘 卸载硬盘 外置磁盘",
            "sys:relaunch-finder" => "restart finder 重启访达 重新启动访达",
            "sys:lock-screen" => "lock mac security 锁定屏幕 锁屏 锁机",
            "sys:sleep" => "suspend mac 睡眠 休眠 待机",
            "sys:sleep-displays" => "turn off screen monitor display 睡眠显示器 关闭显示器 熄屏 息屏",
            "sys:screen-saver" => "screensaver 启动屏幕保护 屏保 屏幕保护程序",
            "sys:restart" => "reboot mac 重新启动 重启电脑 重启",
            "sys:shut-down" => "shutdown power off turn off mac 关机 关闭电脑",
            "sys:log-out" => "logout sign out user 退出登录 注销",
            "sys:toggle-appearance" => "dark mode light mode theme appearance 切换系统深浅色 深色模式 浅色模式 暗黑模式 外观",
            "sys:toggle-mute" => "sound audio volume silence unmute 静音 取消静音 音量 声音",
            "sys:toggle-desktop-icons" => "show hide desktop files 切换桌面图标 隐藏桌面图标 显示桌面图标 桌面",
            "sys:toggle-dock-autohide" => "dock hide show 切换程序坞自动隐藏 程序坞 自动隐藏",
            _ => "",
        };
        let secondary_raw = if zh_keywords.is_empty() {
            subtitle.to_string()
        } else {
            format!("{subtitle} {zh_keywords}")
        };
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
            search_secondary: SearchIndexText::build(&secondary_raw, scheme),
            payload,
        }
    }
}
