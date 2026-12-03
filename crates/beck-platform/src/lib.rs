//! beck-platform: macOS native system primitives isolated behind `beck_core::platform_api::PlatformApi`.

pub mod apps;
pub mod clipboard;
pub mod event_tap;
pub mod hotkey;
pub mod keychain;
pub mod launch_at_login;
pub mod panel;
pub mod permissions;
pub mod process;
pub mod selection;
pub mod system;
pub mod uninstall;
pub mod window_mgr;

use anyhow::Result;
use beck_core::platform_api::{
    AppInfo, HarvestedContext, PlatformApi, PortProcessInfo, RunningProcessInfo, SystemAction,
    SystemActionOutcome, WindowTileAction,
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

    fn scan_running_processes(&self) -> Result<Vec<RunningProcessInfo>> {
        process::scan_running_processes()
    }

    fn terminate_process(&self, pid: i32, force: bool) -> Result<()> {
        process::terminate_process(pid, force)
    }

    fn discover_applications(&self, icon_cache_dir: &Path) -> Result<Vec<AppInfo>> {
        apps::discover_applications(icon_cache_dir)
    }

    fn launch_application(&self, path: &Path) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            if mac_launch::launch_path(path) {
                return Ok(());
            }
        }
        Command::new("open").arg(path).spawn()?;
        Ok(())
    }

    fn force_quit_application(&self, bundle_id: Option<&str>, path: &Path) -> Result<usize> {
        apps::force_quit_application(bundle_id, path)
    }

    fn reveal_in_finder(&self, path: &Path) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            if mac_launch::reveal_in_finder(path) {
                return Ok(());
            }
        }
        Command::new("open").arg("-R").arg(path).spawn()?;
        Ok(())
    }

    fn open_url(&self, url: &str) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            if mac_launch::open_url(url) {
                return Ok(());
            }
        }
        Command::new("open").arg(url).spawn()?;
        Ok(())
    }

    fn open_in_terminal(&self, dir: &Path) -> Result<()> {
        #[cfg(target_os = "macos")]
        {
            if mac_launch::open_in_terminal(dir) {
                return Ok(());
            }
        }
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

#[cfg(target_os = "macos")]
pub(crate) mod mac_launch {
    use objc2_app_kit::{NSWorkspace, NSWorkspaceOpenConfiguration};
    use objc2_foundation::{NSArray, NSString, NSURL};
    use std::path::Path;

    fn file_url(path: &Path) -> Option<objc2::rc::Retained<NSURL>> {
        let s = path.to_str()?;
        Some(NSURL::fileURLWithPath(&NSString::from_str(s)))
    }

    fn activating_config() -> objc2::rc::Retained<NSWorkspaceOpenConfiguration> {
        let cfg = NSWorkspaceOpenConfiguration::configuration();
        cfg.setActivates(true);
        cfg
    }

    /// Launches an `.app` bundle or opens a file/folder via native `NSWorkspace` with
    /// `activates = true` (zero fork/exec overhead and proper macOS 14+ activation handoff).
    pub fn launch_path(path: &Path) -> bool {
        let Some(url) = file_url(path) else {
            return false;
        };
        let ws = NSWorkspace::sharedWorkspace();
        let cfg = activating_config();
        let is_app_bundle = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("app"));
        if is_app_bundle {
            ws.openApplicationAtURL_configuration_completionHandler(&url, &cfg, None);
        } else {
            ws.openURL_configuration_completionHandler(&url, &cfg, None);
        }
        true
    }

    /// Reveals and selects `path` in Finder via native `NSWorkspace`.
    pub fn reveal_in_finder(path: &Path) -> bool {
        let Some(url) = file_url(path) else {
            return false;
        };
        let urls = NSArray::from_retained_slice(&[url]);
        NSWorkspace::sharedWorkspace().activateFileViewerSelectingURLs(&urls);
        true
    }

    /// Opens an external URL in the default handler with `activates = true`.
    pub fn open_url(url: &str) -> bool {
        let Some(ns_url) = NSURL::URLWithString(&NSString::from_str(url)) else {
            return false;
        };
        let cfg = activating_config();
        NSWorkspace::sharedWorkspace()
            .openURL_configuration_completionHandler(&ns_url, &cfg, None);
        true
    }

    /// Opens `dir` in macOS Terminal via native `NSWorkspace`.
    pub fn open_in_terminal(dir: &Path) -> bool {
        let Some(dir_url) = file_url(dir) else {
            return false;
        };
        let ws = NSWorkspace::sharedWorkspace();
        let term_bid = NSString::from_str("com.apple.Terminal");
        let Some(app_url) = ws.URLForApplicationWithBundleIdentifier(&term_bid) else {
            return false;
        };
        let urls = NSArray::from_retained_slice(&[dir_url]);
        let cfg = activating_config();
        ws.openURLs_withApplicationAtURL_configuration_completionHandler(
            &urls, &app_url, &cfg, None,
        );
        true
    }
}
