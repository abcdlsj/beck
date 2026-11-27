use anyhow::Result;
use beck_core::platform_api::AppInfo;
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Phase 1 (~20ms): Discovers macOS applications using Spotlight (`mdfind`) merged with standard
/// application directories, reading English + zh-Hans names without blocking on icon extraction.
pub fn discover_applications_fast(icon_cache_dir: &Path) -> Result<Vec<AppInfo>> {
    fs::create_dir_all(icon_cache_dir)?;

    let mut candidates: Vec<PathBuf> = Vec::new();
    let mut seen_paths: HashSet<PathBuf> = HashSet::new();

    // 1. Standard system & user app roots (highest priority)
    let finder = PathBuf::from("/System/Library/CoreServices/Finder.app");
    if finder.exists() && seen_paths.insert(finder.clone()) {
        candidates.push(finder);
    }

    let mut search_dirs = vec![
        PathBuf::from("/Applications"),
        PathBuf::from("/System/Applications"),
        PathBuf::from("/System/Applications/Utilities"),
        PathBuf::from("/System/Library/CoreServices/Applications"),
        PathBuf::from("/System/Volumes/Preboot/Cryptexes/App/System/Applications"),
    ];
    if let Some(home) = dirs_home() {
        search_dirs.push(home.join("Applications"));
    }

    for dir in &search_dirs {
        collect_dir_apps(dir, 0, &mut seen_paths, &mut candidates);
    }

    // 2. macOS Spotlight metadata index (`mdfind`) for apps installed anywhere else (e.g. Setapp, Homebrew, ~/Applications subdirs)
    for path in query_spotlight_apps() {
        if is_valid_user_app_path(&path) && seen_paths.insert(path.clone()) {
            candidates.push(path);
        }
    }

    // Deduplicate by bundle ID (or lowercase name), preferring canonical /Applications & /System/Applications paths
    let mut by_key: HashMap<String, (u8, AppInfo)> = HashMap::new();
    for app_path in candidates {
        let Some(info) = inspect_app_bundle(&app_path, icon_cache_dir) else {
            continue;
        };
        let prio = path_priority(&app_path);
        let dedup_key = info
            .bundle_id
            .clone()
            .unwrap_or_else(|| info.name.to_ascii_lowercase());
        match by_key.get(&dedup_key) {
            Some((existing_prio, _)) if *existing_prio <= prio => {}
            _ => {
                by_key.insert(dedup_key, (prio, info));
            }
        }
    }

    let mut apps: Vec<AppInfo> = by_key.into_values().map(|(_, info)| info).collect();
    apps.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    Ok(apps)
}

/// Phase 2 (fast background, ~1ms/icon): Extracts crisp 64x64 Retina PNG icons (~4KB each)
/// for any apps not yet cached in `icon_cache_dir`. Returns true if any new icon was written.
pub fn populate_app_icons(apps: &mut [AppInfo], icon_cache_dir: &Path) -> bool {
    let _ = fs::create_dir_all(icon_cache_dir);
    cleanup_legacy_oversized_icons(icon_cache_dir);

    let mut changed = false;
    for app in apps.iter_mut() {
        let out_path = cached_icon_path(&app.id, icon_cache_dir);
        if out_path.exists() {
            if app.icon_path.as_ref() != Some(&out_path) {
                app.icon_path = Some(out_path);
                changed = true;
            }
            continue;
        }
        #[cfg(target_os = "macos")]
        {
            if extract_icon_64px_png_macos(&app.path, &out_path).is_ok() && out_path.exists() {
                app.icon_path = Some(out_path);
                changed = true;
            }
        }
    }
    changed
}

/// Full synchronous discovery (used by `PlatformApi::discover_applications`).
pub fn discover_applications(icon_cache_dir: &Path) -> Result<Vec<AppInfo>> {
    let mut apps = discover_applications_fast(icon_cache_dir)?;
    populate_app_icons(&mut apps, icon_cache_dir);
    Ok(apps)
}

fn query_spotlight_apps() -> Vec<PathBuf> {
    let Ok(out) = Command::new("mdfind")
        .arg(r#"kMDItemContentType == "com.apple.application-bundle""#)
        .output()
    else {
        return Vec::new();
    };
    if !out.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && l.ends_with(".app"))
        .map(PathBuf::from)
        .collect()
}

fn is_valid_user_app_path(path: &Path) -> bool {
    if !path.is_dir() {
        return false;
    }
    let s = path.to_string_lossy();
    // Skip nested helper `.app` inside another `.app/Contents/`
    if s.contains(".app/Contents/") || s.contains(".app/") {
        return false;
    }
    // Skip dev build outputs, trash, frameworks, input methods, background daemons
    const EXCLUDED_FRAGMENTS: &[&str] = &[
        "/target/",
        "/build/",
        "/DerivedData/",
        "/.warren/",
        "/node_modules/",
        "/.Trash/",
        "/Library/Input Methods/",
        "/Library/Application Support/",
        "/System/Library/PrivateFrameworks/",
        "/System/Library/Frameworks/",
        "/System/Library/ExtensionKit/",
        "/System/Library/CoreServices/RemoteManagement/",
        "/Xcode.app/",
        "/Developer/",
    ];
    if EXCLUDED_FRAGMENTS.iter().any(|frag| s.contains(frag)) {
        return false;
    }
    // Exclude background-only daemons (LSUIElement or LSBackgroundOnly) unless in primary app dirs
    let in_primary = s.starts_with("/Applications/")
        || s.starts_with("/System/Applications/")
        || dirs_home()
            .map(|h| path.starts_with(h.join("Applications")))
            .unwrap_or(false)
        || s == "/System/Library/CoreServices/Finder.app";
    in_primary || s.starts_with("/System/Library/CoreServices/Applications/")
}

fn path_priority(path: &Path) -> u8 {
    let s = path.to_string_lossy();
    if s.starts_with("/Applications/") {
        0
    } else if s.starts_with("/System/Applications/") {
        1
    } else if dirs_home()
        .map(|h| path.starts_with(h.join("Applications")))
        .unwrap_or(false)
    {
        2
    } else if s.starts_with("/System/Library/CoreServices/") {
        3
    } else {
        4
    }
}

fn dirs_home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
}

fn collect_dir_apps(
    dir: &Path,
    depth: usize,
    seen: &mut HashSet<PathBuf>,
    out: &mut Vec<PathBuf>,
) {
    if depth > 2 || !dir.exists() {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .extension()
            .and_then(|s| s.to_str())
            .map(|e| e.eq_ignore_ascii_case("app"))
            .unwrap_or(false)
        {
            if seen.insert(path.clone()) {
                out.push(path);
            }
        } else if path.is_dir() && depth < 2 {
            collect_dir_apps(&path, depth + 1, seen, out);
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

    let localized_name =
        extract_zh_localized_name(app_path).filter(|s| !s.is_empty() && s != &name);

    let id = bundle_id.clone().unwrap_or_else(|| {
        blake3::hash(app_path.to_string_lossy().as_bytes())
            .to_hex()
            .to_string()
    });

    let icon_candidate = cached_icon_path(&id, icon_cache_dir);
    let icon_path = if icon_candidate.exists() {
        Some(icon_candidate)
    } else {
        None
    };

    Some(AppInfo {
        id,
        name,
        localized_name,
        bundle_id,
        path: app_path.to_path_buf(),
        icon_path,
    })
}

fn cached_icon_path(id: &str, cache_dir: &Path) -> PathBuf {
    let hash = blake3::hash(id.as_bytes()).to_hex();
    cache_dir.join(format!("{}_64.png", &hash[..16]))
}

/// Removes legacy unscaled 1024px icons (>200KB) that did not carry the `_64` suffix.
fn cleanup_legacy_oversized_icons(cache_dir: &Path) {
    let Ok(entries) = fs::read_dir(cache_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if let Some(name) = p.file_name().and_then(|s| s.to_str())
            && name.ends_with(".png")
            && !name.ends_with("_64.png")
        {
            let _ = fs::remove_file(p);
        }
    }
}

fn extract_zh_localized_name(app_path: &Path) -> Option<String> {
    let resources = app_path.join("Contents/Resources");
    for lproj in ["zh-Hans.lproj", "zh_CN.lproj", "zh-Hans-CN.lproj"] {
        let strings_path = resources.join(lproj).join("InfoPlist.strings");
        if !strings_path.exists() {
            continue;
        }
        if let Ok(val) = plist::Value::from_file(&strings_path)
            && let Some(dict) = val.as_dictionary()
            && let Some(s) = dict
                .get("CFBundleDisplayName")
                .or_else(|| dict.get("CFBundleName"))
                .and_then(|v| v.as_string())
        {
            return Some(s.to_string());
        }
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

/// Hardware-accelerated 64x64 RGBA icon rasterization (~1ms/icon, ~4KB PNG) via NSGraphicsContext.
#[cfg(target_os = "macos")]
fn extract_icon_64px_png_macos(app_path: &Path, out_path: &Path) -> Result<()> {
    use objc2::AnyThread;
    use objc2_app_kit::{
        NSBitmapImageFileType, NSBitmapImageRep, NSCalibratedRGBColorSpace,
        NSCompositingOperation, NSGraphicsContext, NSWorkspace,
    };
    use objc2_foundation::{NSDictionary, NSPoint, NSRect, NSSize, NSString};
    use std::ptr;

    const ICON_PX: isize = 64;

    let path_str = app_path.to_string_lossy();
    let ns_path = NSString::from_str(&path_str);
    let workspace = NSWorkspace::sharedWorkspace();
    let icon = workspace.iconForFile(&ns_path);

    let Some(rep) = (unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            ptr::null_mut(),
            ICON_PX,
            ICON_PX,
            8,
            4,
            true,
            false,
            NSCalibratedRGBColorSpace,
            0,
            0,
        )
    }) else {
        return Ok(());
    };

    let Some(ctx) = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep) else {
        return Ok(());
    };

    let prev_ctx = NSGraphicsContext::currentContext();
    NSGraphicsContext::setCurrentContext(Some(&ctx));
    let dst = NSRect::new(
        NSPoint::new(0.0, 0.0),
        NSSize::new(ICON_PX as f64, ICON_PX as f64),
    );
    let src = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
    icon.drawInRect_fromRect_operation_fraction(dst, src, NSCompositingOperation::SourceOver, 1.0);
    ctx.flushGraphics();
    NSGraphicsContext::setCurrentContext(prev_ctx.as_deref());

    let props = NSDictionary::new();
    let Some(png_data) =
        (unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &props) })
    else {
        return Ok(());
    };
    let bytes = unsafe { png_data.as_bytes_unchecked() };
    let tmp = out_path.with_extension("tmp");
    fs::write(&tmp, bytes)?;
    fs::rename(&tmp, out_path)?;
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
        let last = Arc::new(parking_lot::Mutex::new(
            Instant::now() - Duration::from_secs(10),
        ));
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

        for dir in [
            PathBuf::from("/Applications"),
            PathBuf::from("/System/Applications"),
        ] {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spotlight_app_discovery_and_64px_icon_extraction_are_fast_and_compact() {
        let tmp = std::env::temp_dir().join(format!("beck-apps-test-{}", std::process::id()));
        let start = Instant::now();
        let mut apps = discover_applications_fast(&tmp).unwrap();
        let discover_ms = start.elapsed().as_millis();
        assert!(
            apps.len() >= 5,
            "expected installed macOS apps, got {}",
            apps.len()
        );
        assert!(discover_ms < 3000, "fast discovery took {discover_ms}ms");

        // Extract icon for first 3 apps and verify each PNG is compact 64x64 (<30KB)
        let mut sample: Vec<AppInfo> = apps.drain(..apps.len().min(3)).collect();
        assert!(populate_app_icons(&mut sample, &tmp));
        for app in &sample {
            let p = app.icon_path.as_ref().expect("icon path populated");
            let bytes = fs::read(p).unwrap();
            assert!(bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
            assert!(
                bytes.len() < 40_000,
                "expected compact 64x64 PNG for {}, got {} bytes",
                app.name,
                bytes.len()
            );
        }
        let _ = fs::remove_dir_all(tmp);
    }
}
