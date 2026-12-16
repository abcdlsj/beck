//! NOTE: macOS fullscreen overlay invariants for Beck's floating launcher panel.
//!
//! - `NSWindowStyleMask::NonactivatingPanel` MUST be declared at construction time via
//!   `initWithContentRect:styleMask:backing:defer:` on a real `NSPanel` subclass
//!   (`BeckFloatingPanel`). Mutating `styleMask` or swapping classes via `object_setClass`
//!   after window creation causes SkyLight to detach the window's Space membership so it
//!   cannot attach to native fullscreen Spaces (even with `CanJoinAllSpaces |
//!   FullScreenAuxiliary` and `level = 101`).
//! - Keep the original Tauri/Tao shell `NSWindow` parked/hidden and reparent its WebView
//!   into the birth-initialized `BeckFloatingPanel`, mapping the shell pointer in
//!   `HOSTED_PANELS` so all show/hide/geometry helpers target the real panel.

use anyhow::Result;
use std::path::Path;

/// Explicit focus-transfer intent when hiding the Beck launcher panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HideFocusPolicy {
    /// Return foreground focus to the app that was active right before Beck woke
    /// (e.g. Esc cancel, clipboard paste, snippet injection, window tiling).
    RestorePreviousApp,
    /// Hide the panel without re-activating the previous app, allowing a newly launched
    /// target application or user-clicked window to take foreground cleanly.
    YieldFocus,
}

/// Default panel width (760px balanced layout).
pub const PANEL_WIDTH: f64 = 760.0;
/// Default minimum panel height (340px so secondary ⌘K action popovers never clip).
pub const PANEL_MIN_HEIGHT: f64 = 340.0;
/// Default maximum panel height (504px = 56 + 414 + 34).
pub const PANEL_MAX_HEIGHT: f64 = 504.0;
/// Default top edge anchored at 20% of active screen height.
pub const PANEL_TOP_ANCHOR_RATIO: f64 = 0.20;

/// Unified window + typography preset geometry ("compact" | "default" | "large").
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PanelSizePreset {
    pub width: f64,
    pub min_height: f64,
    pub max_height: f64,
    pub top_anchor_ratio: f64,
    pub header_height: f64,
    pub footer_height: f64,
    pub row_height: f64,
    pub calc_height: f64,
    pub max_stage_height: f64,
}

impl PanelSizePreset {
    pub fn from_layout_size(size: &str) -> Self {
        match size.trim().to_ascii_lowercase().as_str() {
            "compact" => Self {
                width: 680.0,
                min_height: 300.0,
                max_height: 440.0,
                top_anchor_ratio: 0.22,
                header_height: 52.0,
                footer_height: 30.0,
                row_height: 40.0,
                calc_height: 72.0,
                max_stage_height: 358.0,
            },
            "large" => Self {
                width: 860.0,
                min_height: 384.0,
                max_height: 576.0,
                top_anchor_ratio: 0.18,
                header_height: 62.0,
                footer_height: 38.0,
                row_height: 50.0,
                calc_height: 88.0,
                max_stage_height: 476.0,
            },
            _ => Self {
                width: PANEL_WIDTH,
                min_height: PANEL_MIN_HEIGHT,
                max_height: PANEL_MAX_HEIGHT,
                top_anchor_ratio: PANEL_TOP_ANCHOR_RATIO,
                header_height: 56.0,
                footer_height: 34.0,
                row_height: 44.0,
                calc_height: 80.0,
                max_stage_height: 414.0,
            },
        }
    }

    /// Computes the exact Root view panel height matching frontend `LAYOUT_METRICS`
    /// so the native window opens at its final pixel height with zero post-show jump.
    pub fn root_height_for(&self, row_count: usize, has_calc: bool) -> f64 {
        let calc_h = if has_calc { self.calc_height } else { 0.0 };
        let stage_h = self
            .max_stage_height
            .min(12.0 + calc_h + (row_count.min(8) as f64) * self.row_height);
        (self.header_height + stage_h + self.footer_height)
            .clamp(self.min_height, self.max_height)
            .round()
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use core::ffi::c_void;
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, AnyObject, Bool, MessageReceiver};
    use objc2::{MainThreadOnly, define_class, msg_send, sel};
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationOptions, NSApplicationActivationPolicy,
        NSAutoresizingMaskOptions, NSBackingStoreType, NSColor, NSEvent, NSEventModifierFlags,
        NSEventType, NSPanel, NSResponder, NSRunningApplication, NSScreen, NSView, NSWindow,
        NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask, NSWorkspace,
    };
    use objc2_foundation::{
        MainThreadMarker, NSBundle, NSObject, NSObjectProtocol, NSPoint, NSRect, NSSize, NSString,
        NSURL,
    };
    use parking_lot::{Mutex, RwLock};
    use std::collections::HashMap;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicI32, Ordering};

    type ResignKeyHandler = Arc<dyn Fn() + Send + Sync>;

    /// Maps a Tauri/Tao shell `NSWindow*` pointer to its genuine, birth-initialized
    /// `BeckFloatingPanel` (`NSPanel*`) container so every platform helper operates on the real
    /// non-activating panel without ever mutating `styleMask` after initialization.
    static HOSTED_PANELS: std::sync::LazyLock<Mutex<HashMap<usize, usize>>> =
        std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));

    static RESIGN_KEY_HANDLER: std::sync::LazyLock<RwLock<Option<ResignKeyHandler>>> =
        std::sync::LazyLock::new(|| RwLock::new(None));

    pub fn set_panel_resign_key_handler(handler: impl Fn() + Send + Sync + 'static) {
        *RESIGN_KEY_HANDLER.write() = Some(Arc::new(handler));
    }

    fn notify_panel_resign_key() {
        let handler = RESIGN_KEY_HANDLER.read().clone();
        if let Some(cb) = handler {
            cb();
        }
    }

    unsafe fn resolve_panel_window<'a>(ns_window_ptr: *mut c_void) -> Option<&'a NSWindow> {
        if ns_window_ptr.is_null() {
            return None;
        }
        let resolved = HOSTED_PANELS
            .lock()
            .get(&(ns_window_ptr as usize))
            .copied()
            .unwrap_or(ns_window_ptr as usize);
        Some(unsafe { &*(resolved as *const NSWindow) })
    }

    /// Window level for Beck's floating command palette (`NSPopUpMenuWindowLevel` = 101),
    /// above normal windows, floating palettes, and native fullscreen app toolbars/menu bars.
    pub(super) const PANEL_WINDOW_LEVEL: isize = 101;

    define_class!(
        #[unsafe(super(NSPanel, NSWindow, NSResponder, NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "BeckFloatingPanel"]
        pub(super) struct BeckFloatingPanel;

        impl BeckFloatingPanel {
            #[unsafe(method(canBecomeKeyWindow))]
            fn can_become_key_window(&self) -> bool {
                true
            }

            #[unsafe(method(canBecomeMainWindow))]
            fn can_become_main_window(&self) -> bool {
                false
            }

            #[unsafe(method(performKeyEquivalent:))]
            fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
                unsafe {
                    let handled: bool = msg_send![super(self), performKeyEquivalent: event];
                    if handled {
                        true
                    } else {
                        dispatch_edit_key_equivalent(self, event)
                    }
                }
            }

            #[unsafe(method(resignKeyWindow))]
            fn resign_key_window(&self) {
                unsafe {
                    let _: () = msg_send![super(self), resignKeyWindow];
                }
                notify_panel_resign_key();
            }
        }
    );

    /// Fallback Edit-menu key-equivalent routing for `WKWebView` inside a `NonactivatingPanel`.
    /// When the owning app is not active, macOS does not route `NSApp.mainMenu` Edit shortcuts
    /// automatically; if `super.performKeyEquivalent:` did not consume the shortcut, dispatch
    /// standard editing selectors (`⌘C/⌘V/⌘X/⌘A/⌘Z/⇧⌘Z`) directly to the responder chain.
    unsafe fn dispatch_edit_key_equivalent(panel: &BeckFloatingPanel, event: &NSEvent) -> bool {
        if event.r#type() != NSEventType::KeyDown {
            return false;
        }
        let mods = event.modifierFlags()
            & (NSEventModifierFlags::Command
                | NSEventModifierFlags::Shift
                | NSEventModifierFlags::Option
                | NSEventModifierFlags::Control);
        let Some(chars) = event.charactersIgnoringModifiers() else {
            return false;
        };
        let key = chars.to_string().to_ascii_lowercase();
        let action = if mods == NSEventModifierFlags::Command {
            match key.as_str() {
                "c" => Some(sel!(copy:)),
                "v" => Some(sel!(paste:)),
                "x" => Some(sel!(cut:)),
                "a" => Some(sel!(selectAll:)),
                "z" => Some(sel!(undo:)),
                _ => None,
            }
        } else if mods == (NSEventModifierFlags::Command | NSEventModifierFlags::Shift)
            && key == "z"
        {
            Some(sel!(redo:))
        } else {
            None
        };
        let Some(action) = action else {
            return false;
        };
        let mtm = unsafe { MainThreadMarker::new_unchecked() };
        let app = NSApplication::sharedApplication(mtm);
        unsafe { app.sendAction_to_from(action, None, Some(panel)) }
    }

    #[link(name = "WebKit", kind = "framework")]
    unsafe extern "C" {}

    /// Remembers the frontmost application PID right before beck activates so focus restores cleanly.
    static PREVIOUS_APP_PID: AtomicI32 = AtomicI32::new(0);

    pub fn remember_previous_frontmost_app() {
        let my_pid = std::process::id() as i32;
        if let Some(app) = NSWorkspace::sharedWorkspace().frontmostApplication() {
            let pid = app.processIdentifier();
            if pid > 0 && pid != my_pid {
                PREVIOUS_APP_PID.store(pid, Ordering::SeqCst);
            }
        }
    }

    pub fn clear_previous_frontmost_app() {
        PREVIOUS_APP_PID.store(0, Ordering::SeqCst);
    }

    pub fn is_beck_frontmost() -> bool {
        let my_pid = std::process::id() as i32;
        NSWorkspace::sharedWorkspace()
            .frontmostApplication()
            .map(|app| app.processIdentifier() == my_pid)
            .unwrap_or(false)
    }

    /// Cooperatively yields macOS 14+ activation permission from Beck to a running application
    /// when supported by the OS, preventing focus-stealing rejections.
    unsafe fn yield_activation_to_running_app(
        mtm: MainThreadMarker,
        target: &NSRunningApplication,
    ) {
        let ns_app = NSApplication::sharedApplication(mtm);
        if ns_app.respondsToSelector(sel!(yieldActivationToApplication:)) {
            ns_app.yieldActivationToApplication(target);
        }
    }

    /// Cooperatively yields macOS 14+ activation permission from Beck to a target bundle ID.
    /// Yields to every non-terminated live `NSRunningApplication` AND also yields by bundle ID
    /// so a cold launch (or a freshly spawned process replacing a terminating PID) still receives
    /// activation permission.
    ///
    /// # Safety
    /// Must be called on the macOS main thread.
    pub unsafe fn yield_activation_to_bundle_id(bundle_id: &str) {
        let trimmed = bundle_id.trim();
        if trimmed.is_empty() {
            return;
        }
        let mtm = unsafe { MainThreadMarker::new_unchecked() };
        let ns_bid = NSString::from_str(trimmed);
        let running = NSRunningApplication::runningApplicationsWithBundleIdentifier(&ns_bid);
        for app in running.iter() {
            if !app.isTerminated() {
                unsafe {
                    yield_activation_to_running_app(mtm, &app);
                }
            }
        }
        let ns_app = NSApplication::sharedApplication(mtm);
        if ns_app.respondsToSelector(sel!(yieldActivationToApplicationWithBundleIdentifier:)) {
            ns_app.yieldActivationToApplicationWithBundleIdentifier(&ns_bid);
        }
    }

    pub fn restore_previous_frontmost_app() {
        let pid = PREVIOUS_APP_PID.load(Ordering::SeqCst);
        if pid > 0
            && let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
        {
            if let Some(mtm) = MainThreadMarker::new() {
                unsafe {
                    yield_activation_to_running_app(mtm, &app);
                }
            }
            #[allow(deprecated)]
            let opts = NSApplicationActivationOptions::ActivateIgnoringOtherApps;
            let _ = app.activateWithOptions(opts);
        }
    }

    /// Resolves the target application's bundle identifier for an `.app` bundle or document path.
    pub fn bundle_id_for_target_path(path: &Path) -> Option<String> {
        let path_str = path.to_str()?;
        let ns_path = NSString::from_str(path_str);
        let file_url = NSURL::fileURLWithPath(&ns_path);
        let is_app_bundle = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("app"));
        let app_url = if is_app_bundle {
            Some(file_url)
        } else {
            NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&file_url)
        }?;
        NSBundle::bundleWithURL(&app_url)
            .and_then(|bundle| bundle.bundleIdentifier())
            .map(|bid| bid.to_string())
    }

    /// Resolves the default handler application's bundle identifier for an external URL.
    pub fn bundle_id_for_url(url: &str) -> Option<String> {
        let ns_url = NSURL::URLWithString(&NSString::from_str(url))?;
        let app_url = NSWorkspace::sharedWorkspace().URLForApplicationToOpenURL(&ns_url)?;
        NSBundle::bundleWithURL(&app_url)
            .and_then(|bundle| bundle.bundleIdentifier())
            .map(|bid| bid.to_string())
    }

    /// Canonical Space/Fullscreen collection behavior so the launcher floats over regular
    /// desktops and native macOS fullscreen Spaces (e.g. fullscreen Chrome) without Space swipes.
    /// Deliberately omits `Stationary` because combining `Stationary` with `CanJoinAllSpaces` on
    /// an ordered-out `NSPanel` can cause SkyLight to pin its `CGWindowID` to a stale Space across
    /// sleep/wake or Mission Control Space churn.
    pub(super) fn panel_collection_behavior() -> NSWindowCollectionBehavior {
        NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::IgnoresCycle
    }

    /// Canonical birth-time style mask for Beck's borderless, non-activating floating `NSPanel`.
    /// Must ONLY be passed to `initWithContentRect:styleMask:backing:defer:`; mutating `styleMask`
    /// after initialization detaches the window from macOS fullscreen Spaces (`spaces=[]`) in a
    /// way SkyLight cannot recover.
    pub(super) fn panel_init_style_mask() -> NSWindowStyleMask {
        NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel
    }

    unsafe fn create_floating_panel(
        mtm: MainThreadMarker,
        initial_frame: NSRect,
    ) -> Retained<BeckFloatingPanel> {
        let panel: Retained<BeckFloatingPanel> = unsafe {
            let alloc = mtm.alloc::<BeckFloatingPanel>();
            msg_send![
                alloc,
                initWithContentRect: initial_frame,
                styleMask: panel_init_style_mask(),
                backing: NSBackingStoreType::Buffered,
                defer: false
            ]
        };

        panel.setFloatingPanel(true);
        panel.setWorksWhenModal(true);
        panel.setBecomesKeyOnlyIfNeeded(false);
        unsafe {
            panel.setReleasedWhenClosed(false);
        }
        // Float above normal & fullscreen windows (NSPopUpMenuWindowLevel = 101)
        panel.setLevel(PANEL_WINDOW_LEVEL);
        panel.setHidesOnDeactivate(false);
        panel.setOpaque(false);
        panel.setHasShadow(true);
        panel.setBackgroundColor(Some(&NSColor::clearColor()));
        panel.setAnimationBehavior(NSWindowAnimationBehavior::None);
        panel.setCollectionBehavior(panel_collection_behavior());
        panel
    }

    fn apply_content_view_corner_mask(content_view: &NSView) {
        content_view.setWantsLayer(true);
        let _: () = unsafe {
            let cv_layer: *mut AnyObject = msg_send![content_view, layer];
            if !cv_layer.is_null() {
                let clear = NSColor::clearColor();
                let cg_clear: *mut c_void = msg_send![&*clear, CGColor];
                let _: () = msg_send![cv_layer, setBackgroundColor: cg_clear];
                let _: () = msg_send![cv_layer, setCornerRadius: 12.0_f64];
                let _: () = msg_send![cv_layer, setMasksToBounds: true];
                if msg_send![cv_layer, respondsToSelector: sel!(setCornerCurve:)] {
                    let curve = NSString::from_str("circular");
                    let _: () = msg_send![cv_layer, setCornerCurve: &*curve];
                }
            }
        };
    }

    /// Replaces a hosted `BeckFloatingPanel` whose `CGWindowID` was pinned by SkyLight to a
    /// stale/inactive Space (e.g. after long uptime, display sleep/wake, or Space churn) with a
    /// fresh birth-initialized `BeckFloatingPanel`, reparenting the live `WryWebView` contentView
    /// with zero WebView reload.
    unsafe fn recreate_hosted_panel(ns_window_ptr: *mut c_void) -> Option<&'static NSWindow> {
        let tao_key = ns_window_ptr as usize;
        let old_raw = HOSTED_PANELS.lock().get(&tao_key).copied()?;
        let mtm = unsafe { MainThreadMarker::new_unchecked() };
        let old_panel: Retained<BeckFloatingPanel> =
            unsafe { Retained::from_raw(old_raw as *mut BeckFloatingPanel)? };

        let frame = old_panel.frame();
        let old_appearance: *mut AnyObject = unsafe { msg_send![&*old_panel, appearance] };
        let new_panel = unsafe { create_floating_panel(mtm, frame) };
        if !old_appearance.is_null() {
            let _: () = unsafe { msg_send![&*new_panel, setAppearance: old_appearance] };
        }

        if let Some(content_view) = old_panel.contentView() {
            let placeholder = NSView::initWithFrame(mtm.alloc::<NSView>(), NSRect::ZERO);
            old_panel.setContentView(Some(&placeholder));
            old_panel.orderOut(None);
            old_panel.close();

            content_view.setAutoresizingMask(
                NSAutoresizingMaskOptions::ViewWidthSizable
                    | NSAutoresizingMaskOptions::ViewHeightSizable,
            );
            new_panel.setContentView(Some(&content_view));
            apply_content_view_corner_mask(&content_view);
        } else {
            old_panel.orderOut(None);
            old_panel.close();
        }
        new_panel.invalidateShadow();

        let new_raw = Retained::into_raw(new_panel) as usize;
        HOSTED_PANELS.lock().insert(tao_key, new_raw);
        drop(old_panel);
        Some(unsafe { &*(new_raw as *const NSWindow) })
    }

    /// Hosts Tauri's `WryWebView` content view inside a genuine, birth-initialized
    /// `BeckFloatingPanel` (`NSPanel` subclass) created with `[.borderless, .nonactivatingPanel]`:
    /// - Never mutates `styleMask` after init (preserves native fullscreen Space eligibility)
    /// - `FullScreenAuxiliary | CanJoinAllSpaces | Stationary | IgnoresCycle`
    /// - `floatingPanel = true`, `worksWhenModal = true`, `becomesKeyOnlyIfNeeded = false`
    /// - Instant keyboard focus acceptance on wake & seamless key-focus return on hide
    /// - Clean 12px circular corner mask matching CSS `border-radius: 12px`
    ///
    /// # Safety
    /// `ns_window_ptr` must be a valid `NSWindow*` pointer on the main thread.
    pub unsafe fn configure_non_activating_panel(
        ns_window_ptr: *mut c_void,
        dark_mode: bool,
    ) -> Result<()> {
        if ns_window_ptr.is_null() {
            return Ok(());
        }
        let mtm = unsafe { MainThreadMarker::new_unchecked() };
        let app = NSApplication::sharedApplication(mtm);
        if app.activationPolicy() != NSApplicationActivationPolicy::Accessory {
            tracing::warn!(
                policy = ?app.activationPolicy(),
                "Beck NSApplication was not in Accessory policy before panel configuration; forcing Accessory"
            );
            app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        }

        let tao_key = ns_window_ptr as usize;
        let already_hosted = HOSTED_PANELS.lock().contains_key(&tao_key);
        if !already_hosted {
            let tao_win: &NSWindow = unsafe { &*(ns_window_ptr as *const NSWindow) };
            let initial_frame = tao_win.frame();
            let panel = unsafe { create_floating_panel(mtm, initial_frame) };

            // Reparent Tauri's contentView (containing WryWebView) into the genuine NSPanel
            // and keep the empty TaoWindow permanently hidden out of all Spaces.
            if let Some(content_view) = tao_win.contentView() {
                let placeholder = NSView::initWithFrame(mtm.alloc::<NSView>(), NSRect::ZERO);
                tao_win.setContentView(Some(&placeholder));
                tao_win.orderOut(None);
                tao_win.setCollectionBehavior(NSWindowCollectionBehavior::Default);

                content_view.setAutoresizingMask(
                    NSAutoresizingMaskOptions::ViewWidthSizable
                        | NSAutoresizingMaskOptions::ViewHeightSizable,
                );
                panel.setContentView(Some(&content_view));
            } else {
                tao_win.orderOut(None);
            }

            let panel_raw = Retained::into_raw(panel) as usize;
            HOSTED_PANELS.lock().insert(tao_key, panel_raw);
        }

        let Some(win) = (unsafe { resolve_panel_window(ns_window_ptr) }) else {
            return Ok(());
        };

        // Clip content view layer to a clean 12px circular corner mask matching CSS `border-radius: 12px`
        // (without an NSVisualEffectView backdrop that leaks corner artifacts over bright windows on macOS).
        if let Some(content_view) = win.contentView() {
            apply_content_view_corner_mask(&content_view);
            configure_native_webviews(&content_view);
        }

        unsafe {
            set_panel_vibrancy_mode(ns_window_ptr, dark_mode);
            reposition_panel_top_22_percent(ns_window_ptr, PANEL_MAX_HEIGHT);
            win.invalidateShadow();
        }
        Ok(())
    }

    fn configure_native_webviews(root: &NSView) {
        for subview in root.subviews().iter() {
            let cls_name = subview.class().name().to_string_lossy();
            if cls_name.contains("WebView") {
                let view_obj: &AnyObject = &subview;
                let _ = unlock_webview_120hz(view_obj);
                disable_webview_overscroll(view_obj);
            }
            configure_native_webviews(&subview);
        }
    }

    fn unlock_webview_120hz(web_view: &AnyObject) -> bool {
        unsafe {
            let has_config: bool = msg_send![web_view, respondsToSelector: sel!(configuration)];
            if !has_config {
                return false;
            }
            let config: *mut AnyObject = msg_send![web_view, configuration];
            if config.is_null() {
                return false;
            }
            let has_prefs: bool = msg_send![config, respondsToSelector: sel!(preferences)];
            if !has_prefs {
                return false;
            }
            let prefs: *mut AnyObject = msg_send![config, preferences];
            if prefs.is_null() {
                return false;
            }
            disable_60fps_cap_on_preferences(&*prefs)
        }
    }

    /// Disables WebKit's default 60fps cap (`PreferPageRenderingUpdatesNear60FPSEnabled`)
    /// so scrolling, filtering, and stream animations run at native 120Hz ProMotion.
    pub(super) fn disable_60fps_cap_on_preferences(prefs: &AnyObject) -> bool {
        let Some(prefs_cls) = AnyClass::get(c"WKPreferences") else {
            return false;
        };
        let Some(array_cls) = AnyClass::get(c"NSArray") else {
            return false;
        };
        let Some(string_cls) = AnyClass::get(c"NSString") else {
            return false;
        };

        let target_key = "PreferPageRenderingUpdatesNear60FPSEnabled";
        let variants = [
            (sel!(_features), sel!(_setEnabled:forFeature:)),
            (
                sel!(_experimentalFeatures),
                sel!(_setEnabled:forExperimentalFeature:),
            ),
        ];

        for (list_sel, set_sel) in variants {
            unsafe {
                let class_responds: bool = msg_send![prefs_cls, respondsToSelector: list_sel];
                let inst_responds: bool = msg_send![prefs, respondsToSelector: set_sel];
                if !class_responds || !inst_responds {
                    continue;
                }
                let features: *mut AnyObject = prefs_cls.send_message(list_sel, ());
                if features.is_null() {
                    continue;
                }
                let is_array: bool = msg_send![features, isKindOfClass: array_cls];
                if !is_array {
                    continue;
                }
                let count: usize = msg_send![features, count];
                for idx in 0..count {
                    let feature: *mut AnyObject = msg_send![features, objectAtIndex: idx];
                    if feature.is_null() {
                        continue;
                    }
                    let has_key: bool = msg_send![feature, respondsToSelector: sel!(key)];
                    if !has_key {
                        continue;
                    }
                    let key_obj: *mut AnyObject = msg_send![feature, key];
                    if key_obj.is_null() {
                        continue;
                    }
                    let is_str: bool = msg_send![key_obj, isKindOfClass: string_cls];
                    if !is_str {
                        continue;
                    }
                    let key_str: &NSString = &*(key_obj as *const NSString);
                    if key_str.to_string() == target_key {
                        let (): () = prefs.send_message(set_sel, (Bool::NO, feature));
                        return true;
                    }
                }
            }
        }
        false
    }

    fn disable_webview_overscroll(web_view: &AnyObject) {
        let setters = [
            sel!(setAllowsBackForwardNavigationGestures:),
            sel!(setAllowsMagnification:),
            sel!(_setRubberBandingEnabled:),
            sel!(_setAlwaysBounceVertical:),
            sel!(_setAlwaysBounceHorizontal:),
        ];
        for setter in setters {
            unsafe {
                let responds: bool = msg_send![web_view, respondsToSelector: setter];
                if responds {
                    let (): () = web_view.send_message(setter, (Bool::NO,));
                }
            }
        }
    }

    /// Updates native window appearance (Dark Aqua / Aqua) when theme toggles.
    ///
    /// # Safety
    /// Must be called on the main thread with a valid `NSWindow*`.
    pub unsafe fn set_panel_vibrancy_mode(ns_window_ptr: *mut c_void, dark_mode: bool) {
        let Some(win) = (unsafe { resolve_panel_window(ns_window_ptr) }) else {
            return;
        };
        let Some(appearance_cls) = AnyClass::get(c"NSAppearance") else {
            return;
        };
        let name = if dark_mode {
            NSString::from_str("NSAppearanceNameDarkAqua")
        } else {
            NSString::from_str("NSAppearanceNameAqua")
        };
        unsafe {
            let appearance: *mut AnyObject =
                msg_send![appearance_cls, appearanceNamed: &*name];
            if !appearance.is_null() {
                let _: () = msg_send![win, setAppearance: appearance];
            }
        }
    }

    /// Anchors panel top edge at the preset ratio of the active/cursor screen height,
    /// horizontally centered on integer screen coordinates to prevent WebView subpixel blur.
    /// Growing or shrinking `height` ONLY moves the bottom edge; top edge stays locked.
    ///
    /// # Safety
    /// Must be called on the main thread with a valid `NSWindow*`.
    pub unsafe fn reposition_panel_for_preset(
        ns_window_ptr: *mut c_void,
        preset: PanelSizePreset,
        height: f64,
    ) {
        let Some(win) = (unsafe { resolve_panel_window(ns_window_ptr) }) else {
            return;
        };
        let mtm = unsafe { MainThreadMarker::new_unchecked() };
        let clamped_h = height.clamp(preset.min_height, preset.max_height).round();
        let width = preset.width.round();

        let mouse = NSEvent::mouseLocation();
        let screens = NSScreen::screens(mtm);
        let screen = screens
            .iter()
            .find(|s| {
                let f = s.frame();
                mouse.x >= f.origin.x
                    && mouse.x <= f.origin.x + f.size.width
                    && mouse.y >= f.origin.y
                    && mouse.y <= f.origin.y + f.size.height
            })
            .or_else(|| NSScreen::mainScreen(mtm));

        let Some(screen) = screen else {
            return;
        };

        let f = screen.frame();
        let x = (f.origin.x + ((f.size.width - width) * 0.5)).round();
        let top_y = (f.origin.y + (f.size.height * (1.0 - preset.top_anchor_ratio))).round();
        let origin_y = (top_y - clamped_h).round();

        let rect = NSRect::new(
            NSPoint::new(x, origin_y),
            NSSize::new(width, clamped_h),
        );
        let cur = win.frame();
        if (cur.origin.x - x).abs() < 0.5
            && (cur.origin.y - origin_y).abs() < 0.5
            && (cur.size.width - width).abs() < 0.5
            && (cur.size.height - clamped_h).abs() < 0.5
        {
            return;
        }
        win.setFrame_display(rect, true);
        win.invalidateShadow();
    }

    /// Centers the panel on the active/cursor screen with explicit width/height bounds
    /// (clamped to fit inside the screen with comfortable margins). Used for wide showcase
    /// views such as Beck Wrapped.
    ///
    /// # Safety
    /// Must be called on the main thread with a valid `NSWindow*`.
    pub unsafe fn reposition_panel_custom(
        ns_window_ptr: *mut c_void,
        width: f64,
        height: f64,
        top_anchor_ratio: f64,
    ) {
        let Some(win) = (unsafe { resolve_panel_window(ns_window_ptr) }) else {
            return;
        };
        let mtm = unsafe { MainThreadMarker::new_unchecked() };
        let mouse = NSEvent::mouseLocation();
        let screens = NSScreen::screens(mtm);
        let screen = screens
            .iter()
            .find(|s| {
                let f = s.frame();
                mouse.x >= f.origin.x
                    && mouse.x <= f.origin.x + f.size.width
                    && mouse.y >= f.origin.y
                    && mouse.y <= f.origin.y + f.size.height
            })
            .or_else(|| NSScreen::mainScreen(mtm));

        let Some(screen) = screen else {
            return;
        };

        let f = screen.frame();
        let max_w = (f.size.width - 48.0).max(680.0);
        let max_h = (f.size.height - 96.0).max(340.0);
        let clamped_w = width.clamp(680.0, max_w).round();
        let clamped_h = height.clamp(300.0, max_h).round();
        let x = (f.origin.x + ((f.size.width - clamped_w) * 0.5)).round();
        let raw_top = (f.origin.y + (f.size.height * (1.0 - top_anchor_ratio))).round();
        let min_origin_y = (f.origin.y + 32.0).round();
        let origin_y = (raw_top - clamped_h).max(min_origin_y).round();

        let rect = NSRect::new(
            NSPoint::new(x, origin_y),
            NSSize::new(clamped_w, clamped_h),
        );
        let cur = win.frame();
        if (cur.origin.x - x).abs() < 0.5
            && (cur.origin.y - origin_y).abs() < 0.5
            && (cur.size.width - clamped_w).abs() < 0.5
            && (cur.size.height - clamped_h).abs() < 0.5
        {
            return;
        }
        win.setFrame_display(rect, true);
        win.invalidateShadow();
    }

    pub unsafe fn reposition_panel_top_22_percent(ns_window_ptr: *mut c_void, height: f64) {
        unsafe {
            reposition_panel_for_preset(
                ns_window_ptr,
                PanelSizePreset::from_layout_size("default"),
                height,
            );
        }
    }

    fn find_first_webview(root: &NSView) -> Option<objc2::rc::Retained<NSView>> {
        for subview in root.subviews().iter() {
            let cls_name = subview.class().name().to_string_lossy();
            if cls_name.contains("WebView") {
                return Some(subview);
            }
            if let Some(found) = find_first_webview(&subview) {
                return Some(found);
            }
        }
        None
    }

    /// Pure predicate for whether the launcher panel is genuinely visible and focused on the
    /// currently active macOS Space (guards against SkyLight pinning a hidden panel to another
    /// Space such as a native fullscreen Space).
    pub(super) fn panel_active_on_current_space(
        is_visible: bool,
        is_on_active_space: bool,
        is_key_window: bool,
        beck_frontmost: bool,
    ) -> bool {
        is_visible && is_on_active_space && (is_key_window || beck_frontmost)
    }

    /// Returns true when the launcher panel is visibly on-screen on the active Space and
    /// currently holds key focus (or Beck itself is frontmost). Works for `NonactivatingPanel`
    /// where the host app remains `frontmostApplication`.
    ///
    /// # Safety
    /// Must be called on the main thread with a valid `NSWindow*`.
    pub unsafe fn is_panel_visible_and_key(ns_window_ptr: *mut c_void) -> bool {
        let Some(win) = (unsafe { resolve_panel_window(ns_window_ptr) }) else {
            return false;
        };
        panel_active_on_current_space(
            win.isVisible(),
            win.isOnActiveSpace(),
            win.isKeyWindow(),
            is_beck_frontmost(),
        )
    }

    /// Shows the panel front-most over both regular desktops and native macOS fullscreen Spaces
    /// (e.g. fullscreen Chrome) and gives it key focus WITHOUT activating Beck or switching Spaces.
    /// Never mutates `styleMask` so SkyLight fullscreen Space membership remains intact.
    ///
    /// # Safety
    /// Must be called on the main thread with a valid `NSWindow*`.
    pub unsafe fn show_panel_non_activating(ns_window_ptr: *mut c_void) {
        let Some(mut win) = (unsafe { resolve_panel_window(ns_window_ptr) }) else {
            return;
        };
        let desired_behavior = panel_collection_behavior();
        // If a reused hidden panel ever lost active Space membership, detach via `orderOut` and
        // re-apply `collectionBehavior` before ordering front (never touching `styleMask`).
        if !win.isOnActiveSpace() {
            tracing::debug!(
                "Beck panel not on active Space before show; forcing orderOut + collectionBehavior rebind"
            );
            win.orderOut(None);
            win.setCollectionBehavior(NSWindowCollectionBehavior::Default);
            win.setCollectionBehavior(desired_behavior);
        } else if win.collectionBehavior() != desired_behavior {
            win.setCollectionBehavior(desired_behavior);
        }
        if win.level() != PANEL_WINDOW_LEVEL {
            win.setLevel(PANEL_WINDOW_LEVEL);
        }
        win.orderFrontRegardless();
        win.makeKeyAndOrderFront(None);

        // Self-heal if SkyLight permanently pinned the existing panel CGWindowID to a stale/dead
        // Space (observed after multi-day uptime / display sleep-wake / Space churn): allocate a
        // fresh birth-initialized BeckFloatingPanel and reparent the live WryWebView into it.
        if !win.isOnActiveSpace() || !win.isVisible() {
            tracing::warn!(
                on_active_space = win.isOnActiveSpace(),
                visible = win.isVisible(),
                "BeckFloatingPanel failed to appear on active Space after orderFront; recreating native NSPanel container"
            );
            if let Some(fresh_win) = unsafe { recreate_hosted_panel(ns_window_ptr) } {
                win = fresh_win;
                win.orderFrontRegardless();
                win.makeKeyAndOrderFront(None);
            }
        }

        // Explicitly bind the embedded WKWebView as firstResponder so immediate typing and IME
        // work reliably inside a NonactivatingPanel even when Beck is not the active application.
        if let Some(content_view) = win.contentView()
            && let Some(web_view) = find_first_webview(&content_view)
        {
            win.makeFirstResponder(Some(&web_view));
        }
    }

    /// Hides the panel without destroying the WebView, applying the explicit focus policy.
    ///
    /// # Safety
    /// Must be called on the main thread with a valid `NSWindow*`.
    pub unsafe fn hide_panel(ns_window_ptr: *mut c_void, policy: HideFocusPolicy) {
        let Some(win) = (unsafe { resolve_panel_window(ns_window_ptr) }) else {
            return;
        };
        win.orderOut(None);
        match policy {
            HideFocusPolicy::RestorePreviousApp => {
                // NonactivatingPanel keeps the previous app frontmost (including fullscreen Chrome),
                // so orderOut(None) already returns key focus cleanly without triggering a Space
                // re-evaluation. Only re-activate if Beck itself had become frontmost.
                if is_beck_frontmost() {
                    restore_previous_frontmost_app();
                } else {
                    clear_previous_frontmost_app();
                }
            }
            HideFocusPolicy::YieldFocus => clear_previous_frontmost_app(),
        }
    }
}

pub fn remember_previous_frontmost_app() {
    #[cfg(target_os = "macos")]
    mac::remember_previous_frontmost_app();
}

/// Resolves the target application's bundle identifier for an `.app` bundle or file path.
pub fn bundle_id_for_target_path(path: &Path) -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        mac::bundle_id_for_target_path(path)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        None
    }
}

/// Resolves the default handler application's bundle identifier for an external URL.
pub fn bundle_id_for_url(url: &str) -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        mac::bundle_id_for_url(url)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = url;
        None
    }
}

/// Cooperatively yields macOS 14+ activation permission from Beck to the target bundle ID.
///
/// # Safety
/// Must be called on the macOS main thread.
pub unsafe fn yield_activation_to_bundle_id(bundle_id: &str) {
    #[cfg(target_os = "macos")]
    unsafe {
        mac::yield_activation_to_bundle_id(bundle_id);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = bundle_id;
    }
}

/// Returns true only when Beck itself is currently the active frontmost application.
pub fn is_beck_frontmost() -> bool {
    #[cfg(target_os = "macos")]
    {
        mac::is_beck_frontmost()
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

/// Returns true when the launcher panel is visible on-screen and currently holds key focus.
///
/// # Safety
/// `ns_window_ptr` must be a valid `NSWindow*` on the macOS main thread.
pub unsafe fn is_panel_visible_and_key(ns_window_ptr: *mut core::ffi::c_void) -> bool {
    #[cfg(target_os = "macos")]
    {
        unsafe { mac::is_panel_visible_and_key(ns_window_ptr) }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = ns_window_ptr;
        true
    }
}

/// Registers a callback invoked whenever the native `BeckFloatingPanel` resigns key focus.
pub fn set_panel_resign_key_handler(handler: impl Fn() + Send + Sync + 'static) {
    #[cfg(target_os = "macos")]
    mac::set_panel_resign_key_handler(handler);
    #[cfg(not(target_os = "macos"))]
    let _ = handler;
}

/// # Safety
/// `ns_window_ptr` must be a valid `NSWindow*` on the macOS main thread.
pub unsafe fn configure_non_activating_panel(
    ns_window_ptr: *mut core::ffi::c_void,
    dark_mode: bool,
) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        unsafe { mac::configure_non_activating_panel(ns_window_ptr, dark_mode) }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (ns_window_ptr, dark_mode);
        Ok(())
    }
}

/// # Safety
/// `ns_window_ptr` must be a valid `NSWindow*` on the macOS main thread.
pub unsafe fn set_panel_vibrancy_mode(ns_window_ptr: *mut core::ffi::c_void, dark_mode: bool) {
    #[cfg(target_os = "macos")]
    unsafe {
        mac::set_panel_vibrancy_mode(ns_window_ptr, dark_mode);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (ns_window_ptr, dark_mode);
    }
}

/// # Safety
/// `ns_window_ptr` must be a valid `NSWindow*` on the macOS main thread.
pub unsafe fn reposition_panel_for_preset(
    ns_window_ptr: *mut core::ffi::c_void,
    preset: PanelSizePreset,
    height: f64,
) {
    #[cfg(target_os = "macos")]
    unsafe {
        mac::reposition_panel_for_preset(ns_window_ptr, preset, height);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (ns_window_ptr, preset, height);
    }
}

/// # Safety
/// `ns_window_ptr` must be a valid `NSWindow*` on the macOS main thread.
pub unsafe fn reposition_panel_custom(
    ns_window_ptr: *mut core::ffi::c_void,
    width: f64,
    height: f64,
    top_anchor_ratio: f64,
) {
    #[cfg(target_os = "macos")]
    unsafe {
        mac::reposition_panel_custom(ns_window_ptr, width, height, top_anchor_ratio);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (ns_window_ptr, width, height, top_anchor_ratio);
    }
}

/// # Safety
/// `ns_window_ptr` must be a valid `NSWindow*` on the macOS main thread.
pub unsafe fn reposition_panel_top_22_percent(ns_window_ptr: *mut core::ffi::c_void, height: f64) {
    unsafe {
        reposition_panel_for_preset(
            ns_window_ptr,
            PanelSizePreset::from_layout_size("default"),
            height,
        );
    }
}

/// # Safety
/// `ns_window_ptr` must be a valid `NSWindow*` on the macOS main thread.
pub unsafe fn show_panel_non_activating(ns_window_ptr: *mut core::ffi::c_void) {
    #[cfg(target_os = "macos")]
    unsafe {
        mac::show_panel_non_activating(ns_window_ptr);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = ns_window_ptr;
    }
}

/// Hides the panel with an explicit focus-handoff policy.
///
/// # Safety
/// `ns_window_ptr` must be a valid `NSWindow*` on the macOS main thread.
pub unsafe fn hide_panel_with_policy(
    ns_window_ptr: *mut core::ffi::c_void,
    policy: HideFocusPolicy,
) {
    #[cfg(target_os = "macos")]
    unsafe {
        mac::hide_panel(ns_window_ptr, policy);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (ns_window_ptr, policy);
    }
}

/// Hides the panel and restores focus to the previously active application.
///
/// # Safety
/// `ns_window_ptr` must be a valid `NSWindow*` on the macOS main thread.
pub unsafe fn hide_panel(ns_window_ptr: *mut core::ffi::c_void) {
    unsafe {
        hide_panel_with_policy(ns_window_ptr, HideFocusPolicy::RestorePreviousApp);
    }
}

/// Hides the panel without restoring the previous app (used when yielding focus to another app).
///
/// # Safety
/// `ns_window_ptr` must be a valid `NSWindow*` on the macOS main thread.
pub unsafe fn hide_panel_without_restoring(ns_window_ptr: *mut core::ffi::c_void) {
    unsafe {
        hide_panel_with_policy(ns_window_ptr, HideFocusPolicy::YieldFocus);
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::mac::{
        BeckFloatingPanel, PANEL_WINDOW_LEVEL, disable_60fps_cap_on_preferences,
        panel_active_on_current_space, panel_collection_behavior, panel_init_style_mask,
    };
    use objc2::ClassType;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2::{msg_send, sel};
    use objc2_app_kit::{NSPanel, NSWindowCollectionBehavior, NSWindowStyleMask};
    use objc2_foundation::MainThreadMarker;

    #[test]
    fn panel_collection_behavior_allows_all_spaces_and_fullscreen_overlay() {
        let behavior = panel_collection_behavior();
        assert!(behavior.contains(NSWindowCollectionBehavior::CanJoinAllSpaces));
        assert!(behavior.contains(NSWindowCollectionBehavior::FullScreenAuxiliary));
        assert!(!behavior.contains(NSWindowCollectionBehavior::Stationary));
        assert!(behavior.contains(NSWindowCollectionBehavior::IgnoresCycle));
    }

    #[test]
    fn panel_active_on_current_space_requires_active_space_membership() {
        assert!(panel_active_on_current_space(true, true, true, false));
        assert!(panel_active_on_current_space(true, true, false, true));
        // Visible + key on another Space (e.g. pinned to fullscreen Space) must NOT count as active.
        assert!(!panel_active_on_current_space(true, false, true, false));
        assert!(!panel_active_on_current_space(true, false, false, true));
        assert!(!panel_active_on_current_space(false, true, true, true));
        assert!(!panel_active_on_current_space(true, true, false, false));
    }

    #[test]
    fn panel_init_style_mask_is_borderless_nonactivating_without_runtime_mutation() {
        let mask = panel_init_style_mask();
        assert!(mask.contains(NSWindowStyleMask::NonactivatingPanel));
        assert!(!mask.contains(NSWindowStyleMask::Titled));
        assert!(!mask.contains(NSWindowStyleMask::FullSizeContentView));
        assert_eq!(PANEL_WINDOW_LEVEL, 101);
    }

    #[test]
    fn beck_floating_panel_class_is_nspanel_subclass_with_key_and_resign_hooks() {
        let panel_cls = BeckFloatingPanel::class();
        let nspanel_cls = NSPanel::class();
        assert_eq!(panel_cls.superclass(), Some(nspanel_cls));
        let responds_key: bool =
            unsafe { msg_send![panel_cls, instancesRespondToSelector: sel!(canBecomeKeyWindow)] };
        let responds_main: bool =
            unsafe { msg_send![panel_cls, instancesRespondToSelector: sel!(canBecomeMainWindow)] };
        let responds_equiv: bool =
            unsafe { msg_send![panel_cls, instancesRespondToSelector: sel!(performKeyEquivalent:)] };
        let responds_resign: bool =
            unsafe { msg_send![panel_cls, instancesRespondToSelector: sel!(resignKeyWindow)] };
        assert!(responds_key && responds_main && responds_equiv && responds_resign);
    }

    #[test]
    fn root_height_for_matches_frontend_layout_metrics_exactly() {
        let compact = super::PanelSizePreset::from_layout_size("compact");
        assert_eq!(compact.root_height_for(8, false), 414.0);
        assert_eq!(compact.root_height_for(1, false), 300.0);
        assert_eq!(compact.root_height_for(8, true), 440.0);

        let default = super::PanelSizePreset::from_layout_size("default");
        assert_eq!(default.root_height_for(8, false), 454.0);
        assert_eq!(default.root_height_for(1, false), 340.0);
        assert_eq!(default.root_height_for(8, true), 504.0);

        let large = super::PanelSizePreset::from_layout_size("large");
        assert_eq!(large.root_height_for(8, false), 512.0);
        assert_eq!(large.root_height_for(1, false), 384.0);
        assert_eq!(large.root_height_for(8, true), 576.0);
    }

    #[test]
    fn wkpreferences_120hz_unlock_selectors_and_toggle() {
        let prefs_cls =
            AnyClass::get(c"WKPreferences").expect("WKPreferences class should be linked on macOS");
        let has_features: bool =
            unsafe { msg_send![prefs_cls, respondsToSelector: sel!(_features)] };
        let has_experimental: bool =
            unsafe { msg_send![prefs_cls, respondsToSelector: sel!(_experimentalFeatures)] };
        assert!(
            has_features || has_experimental,
            "WKPreferences should expose _features or _experimentalFeatures"
        );
        let has_set_feature: bool = unsafe {
            msg_send![
                prefs_cls,
                instancesRespondToSelector: sel!(_setEnabled:forFeature:)
            ]
        };
        let has_set_experimental: bool = unsafe {
            msg_send![
                prefs_cls,
                instancesRespondToSelector: sel!(_setEnabled:forExperimentalFeature:)
            ]
        };
        assert!(
            has_set_feature || has_set_experimental,
            "WKPreferences instances should expose _setEnabled:forFeature:"
        );

        if MainThreadMarker::new().is_some() {
            unsafe {
                let raw: *mut AnyObject = msg_send![prefs_cls, alloc];
                let prefs: *mut AnyObject = msg_send![raw, init];
                assert!(!prefs.is_null());
                assert!(disable_60fps_cap_on_preferences(&*prefs));
            }
        }
    }

    #[test]
    fn bundle_id_resolution_handles_system_apps_and_http_urls() {
        let finder = std::path::Path::new("/System/Library/CoreServices/Finder.app");
        if finder.exists() {
            assert_eq!(
                super::bundle_id_for_target_path(finder).as_deref(),
                Some("com.apple.finder")
            );
        }
        assert!(super::bundle_id_for_url("https://example.com").is_some());
    }
}
