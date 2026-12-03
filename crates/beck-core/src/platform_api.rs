use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Context captured at hotkey wake time (Section 2.2 stage 1: Context Harvester).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HarvestedContext {
    pub frontmost_bundle_id: Option<String>,
    pub frontmost_app_name: Option<String>,
    pub selected_text: Option<String>,
    pub clipboard_text: Option<String>,
}

/// Discovered desktop application with optional bilingual localized name and cached icon path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppInfo {
    pub id: String,
    pub name: String,
    pub localized_name: Option<String>,
    pub bundle_id: Option<String>,
    pub path: PathBuf,
    pub icon_path: Option<PathBuf>,
}

/// Process listening on a local TCP/UDP port (Section 4.1 libproc port cleaner).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PortProcessInfo {
    pub pid: i32,
    pub name: String,
    pub port: u16,
    pub protocol: String,
    pub address: String,
    pub rss_bytes: u64,
    pub command_path: Option<String>,
}

/// Running OS process scanned natively via macOS libproc for the Kill Process command.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunningProcessInfo {
    pub pid: i32,
    pub ppid: i32,
    pub uid: u32,
    pub name: String,
    pub rss_bytes: u64,
    pub threads: i32,
    pub command_path: Option<String>,
    pub command_line: Option<String>,
}

/// Built-in zero-lag window management actions (Section 4.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowTileAction {
    LeftHalf,
    RightHalf,
    TopHalf,
    BottomHalf,
    Center75,
    Maximize,
    NextDisplay,
    PrevDisplay,
}

impl WindowTileAction {
    pub fn all() -> &'static [(WindowTileAction, &'static str, &'static str, &'static str)] {
        &[
            (Self::LeftHalf, "win:left", "Left Half", "Tile window to left 50%"),
            (Self::RightHalf, "win:right", "Right Half", "Tile window to right 50%"),
            (Self::TopHalf, "win:top", "Top Half", "Tile window to top 50%"),
            (Self::BottomHalf, "win:bottom", "Bottom Half", "Tile window to bottom 50%"),
            (Self::Center75, "win:center75", "Center 75%", "Center window at 75% display size"),
            (Self::Maximize, "win:max", "Maximize", "Fill visible display bounds"),
            (Self::NextDisplay, "win:next-display", "Next Display", "Move window to next display"),
            (Self::PrevDisplay, "win:prev-display", "Previous Display", "Move window to previous display"),
        ]
    }
}

/// Outcome returned after executing a built-in macOS system action.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemActionOutcome {
    pub feedback: String,
    pub hide_panel: bool,
}

/// Built-in macOS system commands (Trash, Finder, Power, Appearance & Toggles).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SystemAction {
    EmptyTrash,
    OpenTrash,
    ToggleHiddenFiles,
    EjectAllDisks,
    RelaunchFinder,
    LockScreen,
    Sleep,
    SleepDisplays,
    StartScreenSaver,
    Restart,
    ShutDown,
    LogOut,
    ToggleAppearance,
    ToggleMute,
    ToggleDesktopIcons,
    ToggleDockAutoHide,
}

impl SystemAction {
    pub fn all() -> &'static [(SystemAction, &'static str, &'static str, &'static str)] {
        &[
            (
                Self::EmptyTrash,
                "sys:empty-trash",
                "Empty Trash",
                "Permanently delete all items in Trash",
            ),
            (
                Self::OpenTrash,
                "sys:open-trash",
                "Open Trash",
                "Open the Trash folder in Finder",
            ),
            (
                Self::ToggleHiddenFiles,
                "sys:toggle-hidden-files",
                "Toggle Hidden Files",
                "Show or hide dotfiles in Finder",
            ),
            (
                Self::EjectAllDisks,
                "sys:eject-all-disks",
                "Eject All Disks",
                "Safely eject all mounted external drives",
            ),
            (
                Self::RelaunchFinder,
                "sys:relaunch-finder",
                "Relaunch Finder",
                "Restart macOS Finder cleanly",
            ),
            (
                Self::LockScreen,
                "sys:lock-screen",
                "Lock Screen",
                "Lock macOS session immediately",
            ),
            (
                Self::Sleep,
                "sys:sleep",
                "Sleep",
                "Put this Mac to sleep",
            ),
            (
                Self::SleepDisplays,
                "sys:sleep-displays",
                "Sleep Displays",
                "Turn off displays while keeping Mac awake",
            ),
            (
                Self::StartScreenSaver,
                "sys:screen-saver",
                "Start Screen Saver",
                "Activate macOS Screen Saver",
            ),
            (
                Self::Restart,
                "sys:restart",
                "Restart",
                "Restart this Mac",
            ),
            (
                Self::ShutDown,
                "sys:shut-down",
                "Shut Down",
                "Shut down this Mac",
            ),
            (
                Self::LogOut,
                "sys:log-out",
                "Log Out",
                "Log out of current macOS user session",
            ),
            (
                Self::ToggleAppearance,
                "sys:toggle-appearance",
                "Toggle System Appearance",
                "Switch macOS between Dark and Light mode",
            ),
            (
                Self::ToggleMute,
                "sys:toggle-mute",
                "Toggle Mute",
                "Mute or unmute system audio output",
            ),
            (
                Self::ToggleDesktopIcons,
                "sys:toggle-desktop-icons",
                "Toggle Desktop Icons",
                "Show or hide files and icons on the Desktop",
            ),
            (
                Self::ToggleDockAutoHide,
                "sys:toggle-dock-autohide",
                "Toggle Dock Auto-Hide",
                "Toggle automatic hiding of the macOS Dock",
            ),
        ]
    }

    /// Destructive or session-ending commands require two-step in-panel confirmation.
    pub fn requires_confirmation(&self) -> bool {
        matches!(
            self,
            Self::EmptyTrash | Self::Restart | Self::ShutDown | Self::LogOut
        )
    }

    /// Commands that immediately take over or dim the screen should hide the panel before running.
    pub fn hide_before_execute(&self) -> bool {
        matches!(
            self,
            Self::OpenTrash
                | Self::LockScreen
                | Self::Sleep
                | Self::SleepDisplays
                | Self::StartScreenSaver
        )
    }
}

/// Platform abstraction boundary isolating macOS-specific primitives from platform-independent core.
pub trait PlatformApi: Send + Sync {
    fn harvest_context(&self) -> HarvestedContext;
    fn read_clipboard_text(&self) -> Option<String>;
    fn write_clipboard_text(&self, text: &str) -> Result<()>;
    fn write_clipboard_image(&self, png_bytes: &[u8]) -> Result<()>;
    fn write_clipboard_text_internal(&self, text: &str) -> Result<()> {
        self.write_clipboard_text(text)
    }
    fn write_clipboard_image_internal(&self, png_bytes: &[u8]) -> Result<()> {
        self.write_clipboard_image(png_bytes)
    }
    fn inject_text_at_cursor(&self, text: &str, cursor_left_steps: usize) -> Result<()>;
    fn inject_image_at_cursor(&self, png_bytes: &[u8]) -> Result<()>;
    fn replace_selection(&self, text: &str) -> Result<()>;
    fn tile_frontmost_window(&self, action: WindowTileAction) -> Result<()>;
    fn execute_system_action(&self, action: SystemAction) -> Result<SystemActionOutcome>;
    fn scan_listening_ports(&self, filter_port: Option<u16>) -> Result<Vec<PortProcessInfo>>;
    fn scan_running_processes(&self) -> Result<Vec<RunningProcessInfo>>;
    fn terminate_process(&self, pid: i32, force: bool) -> Result<()>;
    fn discover_applications(&self, icon_cache_dir: &std::path::Path) -> Result<Vec<AppInfo>>;
    fn launch_application(&self, path: &std::path::Path) -> Result<()>;
    fn force_quit_application(&self, bundle_id: Option<&str>, path: &std::path::Path) -> Result<usize>;
    fn reveal_in_finder(&self, path: &std::path::Path) -> Result<()>;
    fn open_url(&self, url: &str) -> Result<()>;
    fn open_in_terminal(&self, dir: &std::path::Path) -> Result<()>;
    fn keychain_get(&self, account: &str) -> Result<Option<Vec<u8>>>;
    fn keychain_set(&self, account: &str, secret: &[u8]) -> Result<()>;
}
