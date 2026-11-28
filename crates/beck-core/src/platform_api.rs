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
    fn scan_listening_ports(&self, filter_port: Option<u16>) -> Result<Vec<PortProcessInfo>>;
    fn terminate_process(&self, pid: i32, force: bool) -> Result<()>;
    fn discover_applications(&self, icon_cache_dir: &std::path::Path) -> Result<Vec<AppInfo>>;
    fn launch_application(&self, path: &std::path::Path) -> Result<()>;
    fn reveal_in_finder(&self, path: &std::path::Path) -> Result<()>;
    fn open_url(&self, url: &str) -> Result<()>;
    fn open_in_terminal(&self, dir: &std::path::Path) -> Result<()>;
    fn keychain_get(&self, account: &str) -> Result<Option<Vec<u8>>>;
    fn keychain_set(&self, account: &str, secret: &[u8]) -> Result<()>;
}
