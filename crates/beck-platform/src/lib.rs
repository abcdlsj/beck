//! beck-platform: macOS native system primitives isolated behind `beck_core::platform_api::PlatformApi`.

pub mod apps;
pub mod clipboard;
pub mod event_tap;
pub mod hotkey;
pub mod keychain;
pub mod panel;
pub mod permissions;
pub mod process;
pub mod selection;
pub mod system;
pub mod uninstall;
pub mod window_mgr;

use anyhow::Result;
use beck_core::platform_api::{
    AppInfo, HarvestedContext, PlatformApi, PortProcessInfo, SystemAction, SystemActionOutcome,
    WindowTileAction,
};
use std::path::Path;
use std::process::Command;

/// Concrete macOS implementation of `PlatformApi`.
#[derive(Debug, Default)]
pub struct MacPlatform;

impl MacPlatform {
    pub fn new() -> Self {
        Self
    }
}

impl PlatformApi for MacPlatform {
    fn harvest_context(&self) -> HarvestedContext {
        let (frontmost_bundle_id, frontmost_app_name) = clipboard::frontmost_app_info();
        // Fast <1ms AX path during wake; Cmd+C fallback is reserved for explicit AI selection commands
        let selected_text = selection::capture_selected_text(false);
        let clipboard_text = clipboard::read_clipboard_text();
        HarvestedContext {
            frontmost_bundle_id,
            frontmost_app_name,
            selected_text,
            clipboard_text,
        }
    }

    fn read_clipboard_text(&self) -> Option<String> {
        clipboard::read_clipboard_text()
    }

    fn write_clipboard_text(&self, text: &str) -> Result<()> {
        clipboard::write_clipboard_text(text, false)
    }

    fn write_clipboard_image(&self, png_bytes: &[u8]) -> Result<()> {
        clipboard::write_clipboard_image(png_bytes, false)
    }

    fn write_clipboard_text_internal(&self, text: &str) -> Result<()> {
        clipboard::write_clipboard_text(text, true)
    }

    fn write_clipboard_image_internal(&self, png_bytes: &[u8]) -> Result<()> {
        clipboard::write_clipboard_image(png_bytes, true)
    }

    fn inject_text_at_cursor(&self, text: &str, cursor_left_steps: usize) -> Result<()> {
        selection::inject_text_at_cursor(text, cursor_left_steps)
    }

    fn inject_image_at_cursor(&self, png_bytes: &[u8]) -> Result<()> {
        selection::inject_image_at_cursor(png_bytes)
    }

    fn replace_selection(&self, text: &str) -> Result<()> {
        // Underlying window still holds active selection in NonactivatingPanel mode; Cmd+V replaces it cleanly.
        selection::inject_text_at_cursor(text, 0)
    }

    fn tile_frontmost_window(&self, action: WindowTileAction) -> Result<()> {
        window_mgr::tile_frontmost_window(action)
    }

    fn execute_system_action(&self, action: SystemAction) -> Result<SystemActionOutcome> {
        system::execute_system_action(action)
    }

    fn scan_listening_ports(&self, filter_port: Option<u16>) -> Result<Vec<PortProcessInfo>> {
        process::scan_listening_ports(filter_port)
    }

    fn terminate_process(&self, pid: i32, force: bool) -> Result<()> {
        process::terminate_process(pid, force)
    }

    fn discover_applications(&self, icon_cache_dir: &Path) -> Result<Vec<AppInfo>> {
        apps::discover_applications(icon_cache_dir)
    }

    fn launch_application(&self, path: &Path) -> Result<()> {
        Command::new("open").arg(path).spawn()?;
        Ok(())
    }

    fn reveal_in_finder(&self, path: &Path) -> Result<()> {
        Command::new("open").arg("-R").arg(path).spawn()?;
        Ok(())
    }

    fn open_url(&self, url: &str) -> Result<()> {
        Command::new("open").arg(url).spawn()?;
        Ok(())
    }

    fn open_in_terminal(&self, dir: &Path) -> Result<()> {
        Command::new("open")
            .arg("-a")
            .arg("Terminal")
            .arg(dir)
            .spawn()?;
        Ok(())
    }

    fn keychain_get(&self, account: &str) -> Result<Option<Vec<u8>>> {
        keychain::keychain_get(account)
    }

    fn keychain_set(&self, account: &str, secret: &[u8]) -> Result<()> {
        keychain::keychain_set(account, secret)
    }
}
