use anyhow::Result;
use beck_core::platform_api::AppInfo;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use parking_lot::{Condvar, Mutex};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant, UNIX_EPOCH};

const WATCH_DEBOUNCE_QUIET: Duration = Duration::from_millis(600);
const WATCH_DEBOUNCE_MAX_WAIT: Duration = Duration::from_millis(3000);

#[derive(Debug, Clone, Default)]
struct BundleIconMeta {
    icon_file: Option<String>,
    icon_name: Option<String>,
    bundle_version: Option<String>,
    short_version: Option<String>,
    direct_icon_path: Option<PathBuf>,
    has_assets_car: bool,
    has_custom_finder_icon: bool,
}

/// Phase 1 (~20ms): Discovers macOS applications using Spotlight (`mdfind`) merged with standard
/// application directories, reading English + zh-Hans names without blocking on icon extraction.
pub fn discover_applications_fast(icon_cache_dir: &Path) -> Result<Vec<AppInfo>> {
    fs::create_dir_all(icon_cache_dir)?;

    let (mut candidates, mut seen_paths) = collect_standard_app_paths();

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
        let dedup_key = app_dedup_key(&info);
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
/// for any apps whose fingerprint-versioned icon is not yet cached in `icon_cache_dir`.
/// Returns true if any new or updated icon was written.
pub fn populate_app_icons(apps: &mut [AppInfo], icon_cache_dir: &Path) -> bool {
    let _ = fs::create_dir_all(icon_cache_dir);
    cleanup_legacy_icons(icon_cache_dir);

    let mut changed = false;
    for app in apps.iter_mut() {
        let icon_meta = read_bundle_icon_meta(&app.path, None);
        let fingerprint = compute_icon_fingerprint(&app.path, &icon_meta);
        let out_path = cached_icon_path(&app.id, &fingerprint, icon_cache_dir);
        if out_path.exists() {
            if app.icon_path.as_ref() != Some(&out_path) {
                app.icon_path = Some(out_path);
                changed = true;
            }
            continue;
        }
        #[cfg(target_os = "macos")]
        {
            if extract_icon_64px_png_macos(&app.path, &icon_meta, &out_path).is_ok()
                && out_path.exists()
            {
                remove_superseded_app_icons(&app.id, &out_path, icon_cache_dir);
                app.icon_path = Some(out_path);
                changed = true;
            }
        }
    }
    changed
}

/// Removes orphaned PNG/temp icon files in `icon_cache_dir` that are no longer referenced by `apps`.
pub fn prune_stale_app_icons(apps: &[AppInfo], icon_cache_dir: &Path) {
    let active: HashSet<&std::ffi::OsStr> = apps
        .iter()
        .filter_map(|a| a.icon_path.as_ref()?.file_name())
        .collect();
    let Ok(entries) = fs::read_dir(icon_cache_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let Some(fname) = p.file_name() else {
            continue;
        };
        let name = fname.to_string_lossy();
        if (name.ends_with(".png") || name.contains(".tmp")) && !active.contains(fname) {
            let _ = fs::remove_file(p);
        }
    }
}

/// Fast (<2ms, no Spotlight subprocess) staleness check used on wake as a safety net
/// in case an app was replaced outside FSEvents visibility (e.g. symlink target or sleep/wake).
pub fn are_apps_stale(apps: &[AppInfo], icon_cache_dir: &Path) -> bool {
    let mut indexed_paths: HashSet<&Path> = HashSet::with_capacity(apps.len());
    let mut indexed_keys: HashMap<String, u8> = HashMap::with_capacity(apps.len());

    for app in apps {
        if !app.path.is_dir() {
            return true;
        }
        indexed_paths.insert(app.path.as_path());
        indexed_keys.insert(app_dedup_key(app), path_priority(&app.path));

        let icon_meta = read_bundle_icon_meta(&app.path, None);
        let fp = compute_icon_fingerprint(&app.path, &icon_meta);
        let expected = cached_icon_path(&app.id, &fp, icon_cache_dir);
        if app.icon_path.as_ref() != Some(&expected) || !expected.exists() {
            return true;
        }
    }

    let (standard_paths, _) = collect_standard_app_paths();
    for path in standard_paths {
        if indexed_paths.contains(path.as_path()) || !path.is_dir() {
            continue;
        }
        let Some(info) = inspect_app_bundle(&path, icon_cache_dir) else {
            continue;
        };
        let key = app_dedup_key(&info);
        let prio = path_priority(&path);
        match indexed_keys.get(&key) {
            Some(&existing_prio) if existing_prio <= prio => {}
            _ => return true,
        }
    }

    false
}

/// Full synchronous discovery (used by `PlatformApi::discover_applications`).
pub fn discover_applications(icon_cache_dir: &Path) -> Result<Vec<AppInfo>> {
    let mut apps = discover_applications_fast(icon_cache_dir)?;
    populate_app_icons(&mut apps, icon_cache_dir);
    prune_stale_app_icons(&apps, icon_cache_dir);
    Ok(apps)
}

/// Force-terminates all running instances of the macOS application matching `bundle_id`
/// or `app_path` (canonicalized fallback for bundles without `CFBundleIdentifier`).
/// Returns the number of running instances terminated.
#[cfg(target_os = "macos")]
pub fn force_quit_application(bundle_id: Option<&str>, app_path: &Path) -> Result<usize> {
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::NSWorkspace;

    let target_canon = fs::canonicalize(app_path).ok();
    let mut terminated = 0usize;
    let mut seen_pids = HashSet::new();

    autoreleasepool(|_| -> Result<()> {
        let running = NSWorkspace::sharedWorkspace().runningApplications();
        for app in running.iter() {
            if app.isTerminated() {
                continue;
            }
            let matched_bid = bundle_id
                .filter(|s| !s.is_empty())
                .zip(app.bundleIdentifier())
                .is_some_and(|(want, got)| got.to_string() == want);

            let matched_path = !matched_bid
                && app.bundleURL().and_then(|u| u.path()).is_some_and(|p| {
                    let p_buf = PathBuf::from(p.to_string());
                    if p_buf == app_path {
                        return true;
                    }
                    if let Some(ref want_canon) = target_canon {
                        if p_buf == *want_canon {
                            return true;
                        }
                        if let Ok(got_canon) = fs::canonicalize(&p_buf) {
                            return got_canon == *want_canon;
                        }
                    }
                    false
                });

            if !matched_bid && !matched_path {
                continue;
            }

            let pid = app.processIdentifier();
            if pid <= 0 || !seen_pids.insert(pid) {
                continue;
            }

            if app.forceTerminate() {
                terminated += 1;
                continue;
            }

            let rc = unsafe { libc::kill(pid, libc::SIGKILL) };
            if rc == 0 {
                terminated += 1;
            } else {
                let err = std::io::Error::last_os_error();
                if err.raw_os_error() == Some(libc::ESRCH) {
                    terminated += 1;
                } else {
                    return Err(anyhow::anyhow!("SIGKILL failed for pid {pid}: {err}"));
                }
            }
        }
        Ok(())
    })?;

    Ok(terminated)
}

#[cfg(not(target_os = "macos"))]
pub fn force_quit_application(_bundle_id: Option<&str>, _app_path: &Path) -> Result<usize> {
    Ok(0)
}

fn collect_standard_app_paths() -> (Vec<PathBuf>, HashSet<PathBuf>) {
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

    (candidates, seen_paths)
}

fn app_dedup_key(info: &AppInfo) -> String {
    info.bundle_id
        .clone()
        .unwrap_or_else(|| info.name.to_ascii_lowercase())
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
            if path.is_dir() && seen.insert(path.clone()) {
                out.push(path);
            }
        } else if path.is_dir() && depth < 2 {
            collect_dir_apps(&path, depth + 1, seen, out);
        }
    }
}

fn inspect_app_bundle(app_path: &Path, icon_cache_dir: &Path) -> Option<AppInfo> {
    if !app_path.is_dir() {
        return None;
    }
    let fallback_name = app_path.file_stem()?.to_string_lossy().to_string();
    let plist_path = app_path.join("Contents/Info.plist");

    let plist_val = plist::Value::from_file(&plist_path).ok();
    let plist_dict = plist_val.as_ref().and_then(|v| v.as_dictionary());

    let bundle_id = plist_dict
        .and_then(|d| d.get("CFBundleIdentifier"))
        .and_then(|v| v.as_string())
        .map(str::to_string);
    let display_name = plist_dict
        .and_then(|d| {
            d.get("CFBundleDisplayName")
                .or_else(|| d.get("CFBundleName"))
        })
        .and_then(|v| v.as_string())
        .map(str::to_string);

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

    let icon_meta = read_bundle_icon_meta(app_path, plist_dict);
    let fingerprint = compute_icon_fingerprint(app_path, &icon_meta);
    let icon_candidate = cached_icon_path(&id, &fingerprint, icon_cache_dir);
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

fn read_bundle_icon_meta(
    app_path: &Path,
    existing_dict: Option<&plist::Dictionary>,
) -> BundleIconMeta {
    let owned_val;
    let dict = match existing_dict {
        Some(d) => Some(d),
        None => {
            owned_val = plist::Value::from_file(app_path.join("Contents/Info.plist")).ok();
            owned_val.as_ref().and_then(|v| v.as_dictionary())
        }
    };

    let get_str = |key: &str| {
        dict.and_then(|d| d.get(key))
            .and_then(|v| v.as_string())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };

    let icon_file = get_str("CFBundleIconFile");
    let icon_name = get_str("CFBundleIconName");
    let bundle_version = get_str("CFBundleVersion");
    let short_version = get_str("CFBundleShortVersionString");

    let resources = app_path.join("Contents/Resources");
    let direct_icon_path = icon_file
        .as_deref()
        .and_then(|name| resolve_direct_icon_path(&resources, name));
    let has_assets_car = resources.join("Assets.car").is_file();
    let has_custom_finder_icon = app_path.join("Icon\r").exists();

    BundleIconMeta {
        icon_file,
        icon_name,
        bundle_version,
        short_version,
        direct_icon_path,
        has_assets_car,
        has_custom_finder_icon,
    }
}

fn resolve_direct_icon_path(resources: &Path, icon_file: &str) -> Option<PathBuf> {
    let direct = resources.join(icon_file);
    if direct.is_file() {
        return Some(direct);
    }
    for ext in ["icns", "png", "tiff"] {
        let with_ext = resources.join(format!("{icon_file}.{ext}"));
        if with_ext.is_file() {
            return Some(with_ext);
        }
    }
    None
}

fn compute_icon_fingerprint(app_path: &Path, meta: &BundleIconMeta) -> String {
    let mut hasher = blake3::Hasher::new();
    hasher.update(app_path.to_string_lossy().as_bytes());
    hasher.update(b"|");
    for field in [
        meta.icon_file.as_deref(),
        meta.icon_name.as_deref(),
        meta.bundle_version.as_deref(),
        meta.short_version.as_deref(),
    ] {
        hasher.update(field.unwrap_or("").as_bytes());
        hasher.update(b"|");
    }

    hash_path_stat(&mut hasher, b"app", app_path, true);
    hash_path_stat(&mut hasher, b"sym", app_path, false);
    hash_path_stat(
        &mut hasher,
        b"plist",
        &app_path.join("Contents/Info.plist"),
        true,
    );
    if let Some(ref icon_path) = meta.direct_icon_path {
        hash_path_stat(&mut hasher, b"icns", icon_path, true);
    }
    if meta.has_assets_car {
        hash_path_stat(
            &mut hasher,
            b"car",
            &app_path.join("Contents/Resources/Assets.car"),
            true,
        );
    }
    if meta.has_custom_finder_icon {
        hash_path_stat(&mut hasher, b"custom", &app_path.join("Icon\r"), true);
    }

    hasher.finalize().to_hex()[..12].to_string()
}

fn hash_path_stat(hasher: &mut blake3::Hasher, tag: &[u8], path: &Path, follow_symlink: bool) {
    hasher.update(tag);
    let meta = if follow_symlink {
        fs::metadata(path)
    } else {
        fs::symlink_metadata(path)
    };
    let Ok(m) = meta else {
        hasher.update(&[0]);
        return;
    };
    hasher.update(&[1]);
    hasher.update(&m.len().to_le_bytes());
    if let Ok(modified) = m.modified()
        && let Ok(dur) = modified.duration_since(UNIX_EPOCH)
    {
        hasher.update(&dur.as_secs().to_le_bytes());
        hasher.update(&dur.subsec_nanos().to_le_bytes());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        hasher.update(&m.dev().to_le_bytes());
        hasher.update(&m.ino().to_le_bytes());
        hasher.update(&m.ctime().to_le_bytes());
        hasher.update(&m.ctime_nsec().to_le_bytes());
    }
}

fn app_icon_id_prefix(id: &str) -> String {
    blake3::hash(id.as_bytes()).to_hex()[..16].to_string()
}

fn cached_icon_path(id: &str, fingerprint: &str, cache_dir: &Path) -> PathBuf {
    let prefix = app_icon_id_prefix(id);
    cache_dir.join(format!("{prefix}_{fingerprint}_64.png"))
}

fn remove_superseded_app_icons(id: &str, keep_path: &Path, cache_dir: &Path) {
    let prefix = format!("{}_", app_icon_id_prefix(id));
    let Ok(entries) = fs::read_dir(cache_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p == keep_path {
            continue;
        }
        if let Some(name) = p.file_name().and_then(|s| s.to_str())
            && name.starts_with(&prefix)
            && name.ends_with(".png")
        {
            let _ = fs::remove_file(p);
        }
    }
}

/// Removes legacy unscaled 1024px icons and unversioned `<16hex>_64.png` icons.
fn cleanup_legacy_icons(cache_dir: &Path) {
    let Ok(entries) = fs::read_dir(cache_dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        let Some(name) = p.file_name().and_then(|s| s.to_str()) else {
            continue;
        };
        if !name.ends_with(".png") {
            continue;
        }
        let is_versioned_64 = name
            .strip_suffix("_64.png")
            .and_then(|stem| stem.split_once('_'))
            .map(|(id_hex, fp_hex)| id_hex.len() == 16 && fp_hex.len() == 12)
            .unwrap_or(false);
        if !is_versioned_64 {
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
/// Reads `CFBundleIconFile` directly from disk when authoritative (bypassing stale macOS
/// IconServices/NSWorkspace caches after app replacement), and falls back to `NSWorkspace`
/// for Asset Catalog (`Assets.car`) icons and custom Finder icons.
#[cfg(target_os = "macos")]
fn extract_icon_64px_png_macos(
    app_path: &Path,
    icon_meta: &BundleIconMeta,
    out_path: &Path,
) -> Result<()> {
    use objc2::AnyThread;
    use objc2::rc::autoreleasepool;
    use objc2_app_kit::{
        NSBitmapImageFileType, NSBitmapImageRep, NSCalibratedRGBColorSpace,
        NSCompositingOperation, NSGraphicsContext, NSImage, NSWorkspace,
    };
    use objc2_foundation::{NSData, NSDictionary, NSPoint, NSRect, NSSize, NSString};
    use std::ptr;

    const ICON_PX: isize = 64;

    autoreleasepool(|_| {
        let prefer_direct = !icon_meta.has_custom_finder_icon
            && !(icon_meta.icon_name.is_some() && icon_meta.has_assets_car);

        let direct_image = if prefer_direct {
            icon_meta.direct_icon_path.as_ref().and_then(|icon_path| {
                let bytes = fs::read(icon_path).ok()?;
                let ns_data = NSData::with_bytes(&bytes);
                let img = NSImage::initWithData(NSImage::alloc(), &ns_data)?;
                let sz = img.size();
                if sz.width > 0.0 && sz.height > 0.0 {
                    Some(img)
                } else {
                    None
                }
            })
        } else {
            None
        };

        let icon = direct_image.unwrap_or_else(|| {
            let path_str = app_path.to_string_lossy();
            let ns_path = NSString::from_str(&path_str);
            NSWorkspace::sharedWorkspace().iconForFile(&ns_path)
        });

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

        let size = icon.size();
        let dst = if size.width > 0.0 && size.height > 0.0 && (size.width - size.height).abs() > 0.5
        {
            let scale = (ICON_PX as f64 / size.width).min(ICON_PX as f64 / size.height);
            let w = size.width * scale;
            let h = size.height * scale;
            NSRect::new(
                NSPoint::new((ICON_PX as f64 - w) * 0.5, (ICON_PX as f64 - h) * 0.5),
                NSSize::new(w, h),
            )
        } else {
            NSRect::new(
                NSPoint::new(0.0, 0.0),
                NSSize::new(ICON_PX as f64, ICON_PX as f64),
            )
        };
        let src = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
        icon.drawInRect_fromRect_operation_fraction(
            dst,
            src,
            NSCompositingOperation::SourceOver,
            1.0,
        );
        ctx.flushGraphics();
        NSGraphicsContext::setCurrentContext(prev_ctx.as_deref());

        let props = NSDictionary::new();
        let Some(png_data) = (unsafe {
            rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &props)
        }) else {
            return Ok(());
        };
        let bytes = unsafe { png_data.as_bytes_unchecked() };
        let tmp = out_path.with_extension(format!("tmp.{}", std::process::id()));
        fs::write(&tmp, bytes)?;
        fs::rename(&tmp, out_path)?;
        Ok(())
    })
}

#[derive(Default)]
struct DebounceState {
    dirty: bool,
    stopped: bool,
    first_event: Option<Instant>,
    last_event: Option<Instant>,
}

/// Trailing-edge debouncer with max-wait cap running on a dedicated background thread.
/// Guarantees that delete-then-recreate app replacements always trigger a scan AFTER
/// the replacement settles instead of dropping trailing events during a cooldown window.
struct TrailingDebouncer {
    state: Arc<(Mutex<DebounceState>, Condvar)>,
    worker: Option<JoinHandle<()>>,
}

impl TrailingDebouncer {
    fn new<F>(quiet: Duration, max_wait: Duration, on_fire: F) -> Self
    where
        F: Fn() + Send + Sync + 'static,
    {
        let state = Arc::new((Mutex::new(DebounceState::default()), Condvar::new()));
        let worker_state = Arc::clone(&state);
        let worker = std::thread::Builder::new()
            .name("beck-app-watch-debounce".into())
            .spawn(move || {
                let (lock, cvar) = &*worker_state;
                loop {
                    let mut guard = lock.lock();
                    while !guard.dirty && !guard.stopped {
                        cvar.wait(&mut guard);
                    }
                    if guard.stopped {
                        break;
                    }
                    let now = Instant::now();
                    let quiet_deadline = guard.last_event.unwrap_or(now) + quiet;
                    let max_deadline = guard.first_event.unwrap_or(now) + max_wait;
                    let deadline = quiet_deadline.min(max_deadline);

                    if now < deadline {
                        cvar.wait_until(&mut guard, deadline);
                        continue;
                    }

                    guard.dirty = false;
                    guard.first_event = None;
                    guard.last_event = None;
                    drop(guard);

                    on_fire();
                }
            })
            .ok();

        Self { state, worker }
    }

    fn trigger(&self) {
        let (lock, cvar) = &*self.state;
        let mut guard = lock.lock();
        if guard.stopped {
            return;
        }
        let now = Instant::now();
        if !guard.dirty {
            guard.first_event = Some(now);
        }
        guard.dirty = true;
        guard.last_event = Some(now);
        cvar.notify_one();
    }
}

impl Drop for TrailingDebouncer {
    fn drop(&mut self) {
        let (lock, cvar) = &*self.state;
        {
            let mut guard = lock.lock();
            guard.stopped = true;
            cvar.notify_all();
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

fn is_relevant_app_event(event: &Event) -> bool {
    if matches!(event.kind, EventKind::Access(_)) {
        return false;
    }
    if event.paths.is_empty() {
        return true;
    }
    event.paths.iter().any(|p| {
        let fname = p
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        fname != ".DS_Store" && fname != ".localized"
    })
}

/// Watches macOS Applications directories via recursive FSEvents (notify) with trailing-edge
/// debouncing to auto-refresh the app catalog after installs, replacements, and in-place updates.
pub struct AppDirectoryWatcher {
    _watcher: RecommendedWatcher,
    _debouncer: Arc<TrailingDebouncer>,
}

impl AppDirectoryWatcher {
    pub fn start<F>(on_change: F) -> Result<Self>
    where
        F: Fn() + Send + Sync + 'static,
    {
        let debouncer = Arc::new(TrailingDebouncer::new(
            WATCH_DEBOUNCE_QUIET,
            WATCH_DEBOUNCE_MAX_WAIT,
            on_change,
        ));
        let debouncer_cb = Arc::clone(&debouncer);

        let mut watcher = notify::recommended_watcher(move |res: notify::Result<Event>| {
            if let Ok(event) = res
                && is_relevant_app_event(&event)
            {
                debouncer_cb.trigger();
            }
        })?;

        for dir in [
            PathBuf::from("/Applications"),
            PathBuf::from("/System/Applications"),
        ] {
            if dir.exists() {
                let _ = watcher.watch(&dir, RecursiveMode::Recursive);
            }
        }
        if let Some(home) = dirs_home() {
            let user_apps = home.join("Applications");
            if user_apps.exists() {
                let _ = watcher.watch(&user_apps, RecursiveMode::Recursive);
            }
        }
        Ok(Self {
            _watcher: watcher,
            _debouncer: debouncer,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn write_solid_png(path: &Path, rgba: [u8; 4]) {
        let img = image::RgbaImage::from_pixel(64, 64, image::Rgba(rgba));
        img.save(path).unwrap();
    }

    fn write_test_bundle(app_dir: &Path, bundle_id: &str, version: &str, rgba: [u8; 4]) {
        let res = app_dir.join("Contents/Resources");
        fs::create_dir_all(&res).unwrap();
        let plist = format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleIdentifier</key>
  <string>{bundle_id}</string>
  <key>CFBundleName</key>
  <string>TestApp</string>
  <key>CFBundleVersion</key>
  <string>{version}</string>
  <key>CFBundleIconFile</key>
  <string>AppIcon.png</string>
</dict>
</plist>"#
        );
        fs::write(app_dir.join("Contents/Info.plist"), plist).unwrap();
        write_solid_png(&res.join("AppIcon.png"), rgba);
    }

    #[test]
    fn spotlight_app_discovery_and_64px_icon_extraction_are_fast_and_compact() {
        let tmp = std::env::temp_dir().join(format!("beck-apps-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        let start = Instant::now();
        let mut apps = discover_applications_fast(&tmp).unwrap();
        let discover_ms = start.elapsed().as_millis();
        assert!(
            apps.len() >= 5,
            "expected installed macOS apps, got {}",
            apps.len()
        );
        assert!(discover_ms < 3000, "fast discovery took {discover_ms}ms");

        // Extract icon for first 3 apps and verify each PNG is compact 64x64 (<40KB)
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

    #[test]
    fn replacing_app_bundle_invalidates_icon_cache_and_extracts_updated_icon() {
        let base = std::env::temp_dir().join(format!("beck-replace-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let cache_dir = base.join("icons");
        fs::create_dir_all(&cache_dir).unwrap();
        let app_dir = base.join("ReplaceMe.app");

        // Initial install with red icon
        write_test_bundle(&app_dir, "dev.beck.replace.test", "1.0", [235, 30, 30, 255]);
        let mut apps = vec![inspect_app_bundle(&app_dir, &cache_dir).expect("initial bundle")];
        assert!(apps[0].icon_path.is_none());
        assert!(populate_app_icons(&mut apps, &cache_dir));
        let first_icon = apps[0].icon_path.clone().expect("first icon cached");
        assert!(first_icon.exists());
        let first_img = image::open(&first_icon).unwrap().to_rgba8();
        let p1 = first_img.get_pixel(32, 32).0;
        assert!(p1[0] > 180 && p1[2] < 80, "expected red pixel, got {p1:?}");

        // Replace bundle completely at the exact same path & bundle ID with a blue icon
        fs::remove_dir_all(&app_dir).unwrap();
        write_test_bundle(&app_dir, "dev.beck.replace.test", "2.0", [30, 60, 235, 255]);

        // Re-inspecting should invalidate the old icon path immediately
        let mut refreshed =
            vec![inspect_app_bundle(&app_dir, &cache_dir).expect("replaced bundle")];
        assert!(
            refreshed[0].icon_path.is_none(),
            "expected cache miss after bundle replacement"
        );
        assert!(populate_app_icons(&mut refreshed, &cache_dir));
        let second_icon = refreshed[0].icon_path.clone().expect("second icon cached");
        assert_ne!(
            first_icon, second_icon,
            "versioned icon filename must change to bust WebView HTTP cache"
        );
        assert!(second_icon.exists());
        assert!(
            !first_icon.exists(),
            "superseded cached icon should be removed"
        );

        let second_img = image::open(&second_icon).unwrap().to_rgba8();
        let p2 = second_img.get_pixel(32, 32).0;
        assert!(p2[2] > 180 && p2[0] < 80, "expected blue pixel, got {p2:?}");

        // Second check without changes should be a pure cache hit
        assert!(!populate_app_icons(&mut refreshed, &cache_dir));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn trailing_debouncer_fires_after_delete_and_recreate_burst() {
        let seen_present = Arc::new(AtomicUsize::new(0));
        let fires = Arc::new(AtomicUsize::new(0));
        let present = Arc::new(std::sync::atomic::AtomicBool::new(false));

        let seen_cb = Arc::clone(&seen_present);
        let fires_cb = Arc::clone(&fires);
        let present_cb = Arc::clone(&present);

        let debouncer = TrailingDebouncer::new(
            Duration::from_millis(120),
            Duration::from_millis(1000),
            move || {
                fires_cb.fetch_add(1, Ordering::SeqCst);
                if present_cb.load(Ordering::SeqCst) {
                    seen_cb.fetch_add(1, Ordering::SeqCst);
                }
            },
        );

        // Simulate step 1: old app deleted (not present)
        present.store(false, Ordering::SeqCst);
        debouncer.trigger();

        // Simulate step 2: new app copied 60ms later (well within old 2s leading throttle!)
        std::thread::sleep(Duration::from_millis(60));
        present.store(true, Ordering::SeqCst);
        debouncer.trigger();

        // Wait for trailing quiet window to elapse
        std::thread::sleep(Duration::from_millis(240));
        assert_eq!(fires.load(Ordering::SeqCst), 1);
        assert_eq!(
            seen_present.load(Ordering::SeqCst),
            1,
            "debouncer must observe the post-replacement state"
        );
    }

    #[test]
    fn in_place_icon_file_update_invalidates_fingerprint_and_cache() {
        let base = std::env::temp_dir().join(format!("beck-inplace-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let cache_dir = base.join("icons");
        fs::create_dir_all(&cache_dir).unwrap();
        let app_dir = base.join("InPlace.app");

        write_test_bundle(&app_dir, "dev.beck.inplace.test", "1.0", [20, 210, 40, 255]);
        let mut apps = vec![inspect_app_bundle(&app_dir, &cache_dir).unwrap()];
        assert!(populate_app_icons(&mut apps, &cache_dir));
        let first_icon = apps[0].icon_path.clone().unwrap();

        // Modify ONLY the icon resource in-place without changing Info.plist or bundle version
        std::thread::sleep(Duration::from_millis(20));
        write_solid_png(
            &app_dir.join("Contents/Resources/AppIcon.png"),
            [240, 200, 20, 255],
        );

        let mut updated = vec![inspect_app_bundle(&app_dir, &cache_dir).unwrap()];
        assert!(updated[0].icon_path.is_none());
        assert!(populate_app_icons(&mut updated, &cache_dir));
        let second_icon = updated[0].icon_path.clone().unwrap();
        assert_ne!(first_icon, second_icon);
        assert!(!first_icon.exists());

        let img = image::open(&second_icon).unwrap().to_rgba8();
        let px = img.get_pixel(32, 32).0;
        assert!(px[0] > 180 && px[1] > 150 && px[2] < 80, "expected yellow pixel, got {px:?}");

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn force_quit_returns_zero_for_non_running_bundle() {
        let count = force_quit_application(
            Some("dev.beck.nonexistent.test.bundle"),
            Path::new("/Applications/NonExistentBeckTestApp.app"),
        )
        .expect("force_quit_application should not fail for non-running app");
        assert_eq!(count, 0);
    }
}
