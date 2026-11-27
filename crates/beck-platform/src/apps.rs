use anyhow::Result;
use beck_core::platform_api::AppInfo;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Discovers macOS `.app` bundles with English + zh-Hans localized names and cached PNG icons.
pub fn discover_applications(icon_cache_dir: &Path) -> Result<Vec<AppInfo>> {
    fs::create_dir_all(icon_cache_dir)?;

    let mut search_dirs = vec![
        PathBuf::from("/Applications"),
        PathBuf::from("/System/Applications"),
        PathBuf::from("/System/Applications/Utilities"),
    ];
    if let Some(home) = dirs_home() {
        search_dirs.push(home.join("Applications"));
    }

    let mut apps = Vec::new();
    let mut seen_paths = HashSet::new();

    // Always include Finder from CoreServices
    let finder = PathBuf::from("/System/Library/CoreServices/Finder.app");
    if finder.exists()
        && let Some(info) = inspect_app_bundle(&finder, icon_cache_dir)
    {
        seen_paths.insert(finder);
        apps.push(info);
    }

    for dir in search_dirs {
        scan_dir_for_apps(&dir, 0, icon_cache_dir, &mut seen_paths, &mut apps);
    }

    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(apps)
}

fn dirs_home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn scan_dir_for_apps(
    dir: &Path,
    depth: usize,
    icon_cache_dir: &Path,
    seen: &mut HashSet<PathBuf>,
    out: &mut Vec<AppInfo>,
) {
    if depth > 2 || !dir.exists() {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(ext) = path.extension().and_then(|s| s.to_str()) else {
            if path.is_dir() && depth < 2 {
                scan_dir_for_apps(&path, depth + 1, icon_cache_dir, seen, out);
            }
            continue;
        };
        if ext.eq_ignore_ascii_case("app") {
            if seen.insert(path.clone())
                && let Some(info) = inspect_app_bundle(&path, icon_cache_dir)
            {
                out.push(info);
            }
        }
    }
}

fn inspect_app_bundle(app_path: &Path, icon_cache_dir: &Path) -> Option<AppInfo> {
    let fallback_name = app_path.file_stem()?.to_string_lossy().to_string();
    let plist_path = app_path.join("Contents/Info.plist");

    let mut bundle_id = None;
    let mut display_name = None;

    if let Ok(val) = plist::Value::from_file(&plist_path)
        && let Some(dict) = val.as_dictionary()
    {
        bundle_id = dict
            .get("CFBundleIdentifier")
            .and_then(|v| v.as_string())
            .map(str::to_string);
        display_name = dict
            .get("CFBundleDisplayName")
            .or_else(|| dict.get("CFBundleName"))
            .and_then(|v| v.as_string())
            .map(str::to_string);
    }

    let name = display_name
        .filter(|s| !s.is_empty())
        .unwrap_or(fallback_name);

    let localized_name = extract_zh_localized_name(app_path)
        .filter(|s| !s.is_empty() && s != &name);

    let id = bundle_id
        .clone()
        .unwrap_or_else(|| blake3::hash(app_path.to_string_lossy().as_bytes()).to_hex().to_string());

    let icon_path = ensure_cached_app_icon(app_path, &id, icon_cache_dir);

    Some(AppInfo {
        id,
        name,
        localized_name,
        bundle_id,
        path: app_path.to_path_buf(),
        icon_path,
    })
}

fn extract_zh_localized_name(app_path: &Path) -> Option<String> {
    let resources = app_path.join("Contents/Resources");
    for lproj in ["zh-Hans.lproj", "zh_CN.lproj", "zh-Hans-CN.lproj"] {
        let strings_path = resources.join(lproj).join("InfoPlist.strings");
        if !strings_path.exists() {
            continue;
        }
        // Try binary/XML plist first
        if let Ok(val) = plist::Value::from_file(&strings_path)
            && let Some(dict) = val.as_dictionary()
            && let Some(s) = dict
                .get("CFBundleDisplayName")
                .or_else(|| dict.get("CFBundleName"))
                .and_then(|v| v.as_string())
        {
            return Some(s.to_string());
        }
        // Fallback: parse UTF-8 / UTF-16 `.strings` text format
        if let Ok(bytes) = fs::read(&strings_path) {
            let text = decode_strings_file(&bytes);
            if let Some(found) = parse_strings_key(&text, "CFBundleDisplayName")
                .or_else(|| parse_strings_key(&text, "CFBundleName"))
            {
                return Some(found);
            }
        }
    }
    None
}

fn decode_strings_file(bytes: &[u8]) -> String {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    String::from_utf8_lossy(bytes).to_string()
}

fn parse_strings_key(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.contains(key)
            && let Some((_, rhs)) = trimmed.split_once('=')
        {
            let val = rhs.trim().trim_end_matches(';').trim().trim_matches('"');
            if !val.is_empty() {
                return Some(val.to_string());
            }
        }
    }
    None
}

/// Extracts macOS `.app` icon via NSWorkspace and caches a 64x64 PNG in `Caches/beck/icons/`.
fn ensure_cached_app_icon(app_path: &Path, id: &str, cache_dir: &Path) -> Option<PathBuf> {
    let hash = blake3::hash(id.as_bytes()).to_hex();
    let out_path = cache_dir.join(format!("{}.png", &hash[..16]));
    if out_path.exists() {
        return Some(out_path);
    }

    #[cfg(target_os = "macos")]
    {
        if extract_icon_png_macos(app_path, &out_path).is_ok() && out_path.exists() {
            return Some(out_path);
        }
    }
    None
}

#[cfg(target_os = "macos")]
fn extract_icon_png_macos(app_path: &Path, out_path: &Path) -> Result<()> {
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSWorkspace};
    use objc2_foundation::{NSDictionary, NSSize, NSString};

    let path_str = app_path.to_string_lossy();
    let ns_path = NSString::from_str(&path_str);
    let workspace = NSWorkspace::sharedWorkspace();
    let icon = workspace.iconForFile(&ns_path);
    icon.setSize(NSSize::new(64.0, 64.0));

    let Some(tiff) = icon.TIFFRepresentation() else {
        return Ok(());
    };
    let Some(rep) = NSBitmapImageRep::imageRepWithData(&tiff) else {
        return Ok(());
    };
    let props = NSDictionary::new();
    let Some(png_data) = (unsafe {
        rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &props)
    }) else {
        return Ok(());
    };
    let bytes = unsafe { png_data.as_bytes_unchecked() };
    fs::write(out_path, bytes)?;
    Ok(())
}

/// Watches macOS Applications directories via FSEvents (notify) to auto-refresh app catalog.
pub struct AppDirectoryWatcher {
    _watcher: RecommendedWatcher,
}

impl AppDirectoryWatcher {
    pub fn start<F>(on_change: F) -> Result<Self>
    where
        F: Fn() + Send + Sync + 'static,
    {
        let on_change = Arc::new(on_change);
        let last = Arc::new(parking_lot::Mutex::new(Instant::now() - Duration::from_secs(10)));
        let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if res.is_ok() {
                let mut guard = last.lock();
                if guard.elapsed() >= Duration::from_secs(2) {
                    *guard = Instant::now();
                    drop(guard);
                    on_change();
                }
            }
        })?;

        for dir in [PathBuf::from("/Applications"), PathBuf::from("/System/Applications")] {
            if dir.exists() {
                let _ = watcher.watch(&dir, RecursiveMode::NonRecursive);
            }
        }
        if let Some(home) = dirs_home() {
            let user_apps = home.join("Applications");
            if user_apps.exists() {
                let _ = watcher.watch(&user_apps, RecursiveMode::NonRecursive);
            }
        }
        Ok(Self { _watcher: watcher })
    }
}
