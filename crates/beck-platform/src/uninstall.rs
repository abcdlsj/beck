use anyhow::{Result, anyhow};
use beck_core::db::format_bytes;
use beck_core::platform_api::AppInfo;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UninstallFileItem {
    pub path: String,
    pub display_path: String,
    pub category: String,
    pub byte_size: u64,
    pub size_label: String,
    pub selected: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UninstallPlan {
    pub app_id: String,
    pub app_name: String,
    pub bundle_id: Option<String>,
    pub app_path: String,
    pub icon_path: Option<String>,
    pub is_running: bool,
    pub is_protected: bool,
    pub protected_reason: Option<String>,
    pub items: Vec<UninstallFileItem>,
    pub total_bytes: u64,
    pub total_size_label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UninstallResult {
    pub trashed_count: usize,
    pub freed_bytes: u64,
    pub freed_size_label: String,
    pub errors: Vec<String>,
}

/// Checks if an application bundle is macOS system/SIP-protected or beck itself.
pub fn protection_reason(app: &AppInfo) -> Option<String> {
    let p = app.path.to_string_lossy();
    if p.starts_with("/System/") {
        return Some("Protected macOS system application (SIP)".into());
    }
    if let Some(ref bid) = app.bundle_id {
        if bid == "dev.beck.launcher" {
            return Some("Cannot uninstall beck while running".into());
        }
        if bid.starts_with("com.apple.") && !p.starts_with("/Applications/") {
            return Some("Protected Apple system bundle".into());
        }
    }
    None
}

/// Scans an application bundle and all standard macOS `~/Library/` leftover locations
/// following Pearcleaner / AppCleaner / Raycast safety discipline (strict Bundle ID matching,
/// hard `com.apple.*` exclusion guard, symlink-safe recursive sizing).
pub fn build_uninstall_plan(app: &AppInfo) -> UninstallPlan {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/"));
    build_uninstall_plan_with_home(app, &home)
}

pub fn build_uninstall_plan_with_home(app: &AppInfo, home: &Path) -> UninstallPlan {
    let protected = protection_reason(app);
    let is_protected = protected.is_some();
    let is_running = app
        .bundle_id
        .as_deref()
        .map(is_bundle_running)
        .unwrap_or(false);

    let mut items = Vec::new();
    let mut seen: HashSet<PathBuf> = HashSet::new();

    // 1. Primary .app bundle
    if app.path.exists() && seen.insert(app.path.clone()) {
        let sz = path_size_bytes(&app.path);
        items.push(UninstallFileItem {
            path: app.path.to_string_lossy().to_string(),
            display_path: shorten_home(&app.path, home),
            category: "Application".into(),
            byte_size: sz,
            size_label: format_bytes(sz as usize),
            selected: !is_protected,
        });
    }

    // 2. Scan ~/Library leftover locations only for non-protected apps
    if !is_protected {
        let lib = home.join("Library");
        let bundle_id_lc = app
            .bundle_id
            .as_deref()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty() && !s.starts_with("com.apple."));

        // Only match by app name when >= 4 chars and non-generic (avoids over-matching)
        let app_stem = app
            .path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&app.name)
            .to_string();
        let safe_name_lc = safe_app_name_key(&app_stem);

        let scan_dirs: &[(&str, &str, bool)] = &[
            ("Application Support", "Application Support", true),
            ("Caches", "Cache", true),
            ("Preferences", "Preferences", true),
            ("Preferences/ByHost", "Preferences", false),
            ("Containers", "Container", false),
            ("Group Containers", "Group Container", false),
            ("HTTPStorages", "HTTP Storage", false),
            ("Saved Application State", "Saved State", false),
            ("Logs", "Logs", true),
            ("WebKit", "WebKit Data", false),
            ("Cookies", "Cookies", false),
            ("Application Scripts", "Scripts", false),
            ("LaunchAgents", "Launch Agent", false),
            ("Application Support/CrashReporter", "Crash Reports", true),
        ];

        for (rel_dir, category, allow_name_match) in scan_dirs {
            let dir = lib.join(rel_dir);
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                let Some(fname) = entry.file_name().to_str().map(str::to_string) else {
                    continue;
                };
                if matches_leftover(
                    &fname,
                    bundle_id_lc.as_deref(),
                    if *allow_name_match {
                        safe_name_lc.as_deref()
                    } else {
                        None
                    },
                ) && seen.insert(path.clone())
                {
                    let sz = path_size_bytes(&path);
                    items.push(UninstallFileItem {
                        path: path.to_string_lossy().to_string(),
                        display_path: shorten_home(&path, home),
                        category: (*category).to_string(),
                        byte_size: sz,
                        size_label: format_bytes(sz as usize),
                        selected: true,
                    });
                }
            }
        }
    }

    // Keep Application first, then sort leftovers largest-first for clear space visibility
    if items.len() > 1 {
        items[1..].sort_by(|a, b| {
            b.byte_size
                .cmp(&a.byte_size)
                .then_with(|| a.display_path.cmp(&b.display_path))
        });
    }

    let total_bytes: u64 = items.iter().map(|i| i.byte_size).sum();
    UninstallPlan {
        app_id: app.id.clone(),
        app_name: app.name.clone(),
        bundle_id: app.bundle_id.clone(),
        app_path: app.path.to_string_lossy().to_string(),
        icon_path: app
            .icon_path
            .as_ref()
            .map(|p| p.to_string_lossy().to_string()),
        is_running,
        is_protected,
        protected_reason: protected,
        items,
        total_bytes,
        total_size_label: format_bytes(total_bytes as usize),
    }
}

/// Safely quits the app if running and moves every selected path to macOS Trash via
/// `NSFileManager::trashItemAtURL` (reversible, never permanent `rm -rf`).
pub fn execute_uninstall(
    bundle_id: Option<&str>,
    selected_paths: &[String],
) -> Result<UninstallResult> {
    if selected_paths.is_empty() {
        return Err(anyhow!("No files selected to uninstall"));
    }

    // Hard safety guard: never touch /System or Apple protected roots
    for p in selected_paths {
        if p.starts_with("/System/") || p == "/" || p == "/Applications" {
            return Err(anyhow!("Refusing to trash protected path: {p}"));
        }
        let lower = p.to_ascii_lowercase();
        if lower.contains("/containers/com.apple.")
            || lower.contains("/group containers/group.com.apple.")
        {
            return Err(anyhow!("Refusing to trash protected Apple container: {p}"));
        }
    }

    // 1. Gracefully quit running application first so locked files release cleanly
    if let Some(bid) = bundle_id {
        quit_running_bundle(bid);
    }

    // 2. Move each selected item to macOS Trash
    let mut trashed_count = 0usize;
    let mut freed_bytes = 0u64;
    let mut errors = Vec::new();

    for path_str in selected_paths {
        let path = Path::new(path_str);
        if !path.exists() {
            continue;
        }
        let sz = path_size_bytes(path);
        match move_to_trash(path) {
            Ok(()) => {
                trashed_count += 1;
                freed_bytes += sz;
            }
            Err(err) => {
                errors.push(format!("{}: {err}", path.display()));
            }
        }
    }

    Ok(UninstallResult {
        trashed_count,
        freed_bytes,
        freed_size_label: format_bytes(freed_bytes as usize),
        errors,
    })
}

fn safe_app_name_key(name: &str) -> Option<String> {
    let trimmed = name.trim();
    if trimmed.chars().count() < 4 {
        return None;
    }
    let lc = trimmed.to_ascii_lowercase();
    const GENERIC_NAMES: &[&str] = &[
        "app", "apps", "home", "mail", "note", "notes", "music", "code", "chat", "work", "sync",
        "tool", "tools", "help", "test", "demo", "data", "files", "apple", "google", "clean",
    ];
    if GENERIC_NAMES.contains(&lc.as_str()) {
        return None;
    }
    Some(lc)
}

/// Strict leftover matcher modeled after Pearcleaner / AppCleaner:
/// - Never matches `com.apple.*` or `group.com.apple.*`.
/// - Matches Bundle ID exactly or with standard macOS prefix/suffix delimiters (TeamID., group., .plist, .savedState, .binarycookies).
/// - Optionally matches exact app name (stem) in safe directories like Application Support / Caches / Logs.
fn matches_leftover(
    file_name: &str,
    bundle_id_lc: Option<&str>,
    safe_name_lc: Option<&str>,
) -> bool {
    let lc = file_name.to_ascii_lowercase();

    // Hard exclusion for Apple system namespaces
    if lc.starts_with("com.apple.")
        || lc.starts_with("group.com.apple.")
        || lc.contains(".com.apple.")
    {
        return false;
    }

    if let Some(bid) = bundle_id_lc {
        if lc == bid {
            return true;
        }
        // Suffixes: com.foo.bar.plist, com.foo.bar.savedState, com.foo.bar.binarycookies, com.foo.bar.helper...
        if let Some(rest) = lc.strip_prefix(bid)
            && (rest.starts_with('.') || rest.starts_with('-') || rest.starts_with('_'))
        {
            return true;
        }
        // Group Container / TeamID prefixes: TEAMID.com.foo.bar, group.com.foo.bar
        if let Some(pos) = lc.find(bid)
            && pos > 0
            && lc.as_bytes()[pos - 1] == b'.'
        {
            let after = &lc[pos + bid.len()..];
            if after.is_empty()
                || after.starts_with('.')
                || after.starts_with('-')
                || after.starts_with('_')
            {
                return true;
            }
        }
    }

    if let Some(name) = safe_name_lc {
        if lc == name {
            return true;
        }
        // e.g. "SwitchHosts.plist" or "SwitchHosts.log"
        if let Some(stem) = lc
            .strip_suffix(".plist")
            .or_else(|| lc.strip_suffix(".log"))
            .or_else(|| lc.strip_suffix(".crash"))
            && stem == name
        {
            return true;
        }
    }

    false
}

fn shorten_home(path: &Path, home: &Path) -> String {
    if let Ok(rel) = path.strip_prefix(home) {
        format!("~/{}", rel.display())
    } else {
        path.to_string_lossy().to_string()
    }
}

fn path_size_bytes(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.file_type().is_symlink() {
        return meta.len();
    }
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    let mut total = 0u64;
    let mut stack = vec![path.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            let Ok(m) = fs::symlink_metadata(&p) else {
                continue;
            };
            if m.file_type().is_symlink() {
                total += m.len();
            } else if m.is_file() {
                total += m.len();
            } else if m.is_dir() {
                stack.push(p);
            }
        }
    }
    total
}

#[cfg(target_os = "macos")]
fn is_bundle_running(bundle_id: &str) -> bool {
    use objc2_app_kit::NSRunningApplication;
    use objc2_foundation::NSString;

    let ns_bid = NSString::from_str(bundle_id);
    let running = NSRunningApplication::runningApplicationsWithBundleIdentifier(&ns_bid);
    !running.is_empty()
}

#[cfg(not(target_os = "macos"))]
fn is_bundle_running(_bundle_id: &str) -> bool {
    false
}

#[cfg(target_os = "macos")]
fn quit_running_bundle(bundle_id: &str) {
    use objc2_app_kit::NSRunningApplication;
    use objc2_foundation::NSString;

    let ns_bid = NSString::from_str(bundle_id);
    let running = NSRunningApplication::runningApplicationsWithBundleIdentifier(&ns_bid);
    if running.is_empty() {
        return;
    }
    for app in running.iter() {
        let _ = app.terminate();
    }
    // Wait up to 1.5s for clean termination before moving files to Trash
    for _ in 0..15 {
        std::thread::sleep(Duration::from_millis(100));
        if NSRunningApplication::runningApplicationsWithBundleIdentifier(&ns_bid).is_empty() {
            break;
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn quit_running_bundle(_bundle_id: &str) {}

#[cfg(target_os = "macos")]
fn move_to_trash(path: &Path) -> Result<()> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};

    let path_str = path.to_string_lossy();
    let ns_path = NSString::from_str(&path_str);
    let url = NSURL::fileURLWithPath(&ns_path);
    let fm = NSFileManager::defaultManager();

    let res = fm.trashItemAtURL_resultingItemURL_error(&url, None);
    if res.is_ok() {
        return Ok(());
    }

    // Fallback for root-owned /Applications bundles: invoke Finder Trash (prompts macOS admin auth cleanly)
    let escaped = path_str.replace('\\', "\\\\").replace('"', "\\\"");
    let script = format!(r#"tell application "Finder" to delete POSIX file "{escaped}""#);
    let out = Command::new("osascript").arg("-e").arg(&script).output()?;
    if out.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&out.stderr);
        Err(anyhow!("could not move to Trash: {}", stderr.trim()))
    }
}

#[cfg(not(target_os = "macos"))]
fn move_to_trash(path: &Path) -> Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)?;
    } else if path.exists() {
        fs::remove_file(path)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leftover_scanner_matches_bundle_and_excludes_apple_containers() {
        assert!(matches_leftover(
            "com.example.demo",
            Some("com.example.demo"),
            Some("demoapp")
        ));
        assert!(matches_leftover(
            "com.example.demo.plist",
            Some("com.example.demo"),
            Some("demoapp")
        ));
        assert!(matches_leftover(
            "ABC123DEF.com.example.demo",
            Some("com.example.demo"),
            Some("demoapp")
        ));
        assert!(matches_leftover(
            "DemoApp",
            Some("com.example.demo"),
            Some("demoapp")
        ));
        // Must NEVER match Apple system containers
        assert!(!matches_leftover(
            "com.apple.Safari",
            Some("com.apple.safari"),
            Some("safari")
        ));
        assert!(!matches_leftover(
            "group.com.apple.notes",
            Some("com.example.notes"),
            None
        ));
    }

    #[test]
    fn builds_accurate_uninstall_plan_in_sandboxed_home() {
        let base = std::env::temp_dir().join(format!("beck-uninst-{}", std::process::id()));
        let home = base.join("home");
        let app_dir = base.join("Applications/DemoTool.app");
        fs::create_dir_all(&app_dir).unwrap();
        fs::write(app_dir.join("bin"), vec![0u8; 2048]).unwrap();

        let support = home.join("Library/Application Support/DemoTool");
        let prefs = home.join("Library/Preferences");
        let containers = home.join("Library/Containers/com.demo.tool");
        let apple_c = home.join("Library/Containers/com.apple.quicklook.ui");
        fs::create_dir_all(&support).unwrap();
        fs::create_dir_all(&prefs).unwrap();
        fs::create_dir_all(&containers).unwrap();
        fs::create_dir_all(&apple_c).unwrap();
        fs::write(support.join("db"), vec![0u8; 4096]).unwrap();
        fs::write(prefs.join("com.demo.tool.plist"), vec![0u8; 512]).unwrap();
        fs::write(containers.join("cache"), vec![0u8; 1024]).unwrap();

        let app = AppInfo {
            id: "com.demo.tool".into(),
            name: "DemoTool".into(),
            localized_name: None,
            bundle_id: Some("com.demo.tool".into()),
            path: app_dir,
            icon_path: None,
        };
        let plan = build_uninstall_plan_with_home(&app, &home);
        assert!(!plan.is_protected);
        assert_eq!(plan.items.len(), 4);
        assert_eq!(plan.total_bytes, 2048 + 4096 + 512 + 1024);
        assert!(!plan.items.iter().any(|i| i.path.contains("com.apple.")));

        let _ = fs::remove_dir_all(base);
    }
}
