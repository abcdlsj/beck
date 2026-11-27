use anyhow::Result;

/// Panel width locked at 680px per DESIGN.md Section 5.2.
pub const PANEL_WIDTH: f64 = 680.0;
/// Minimum panel height locked at 300px so secondary ⌘K action popovers never clip.
pub const PANEL_MIN_HEIGHT: f64 = 300.0;
/// Maximum panel height locked at 440px (52 + 358 + 30).
pub const PANEL_MAX_HEIGHT: f64 = 440.0;
/// Top edge anchored at 22% of active screen height.
pub const PANEL_TOP_ANCHOR_RATIO: f64 = 0.22;

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use core::ffi::c_void;
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use objc2_app_kit::{
        NSApplication, NSApplicationActivationOptions, NSColor, NSEvent, NSRunningApplication,
        NSScreen, NSVisualEffectBlendingMode, NSVisualEffectMaterial, NSVisualEffectState,
        NSVisualEffectView, NSWindow, NSWindowCollectionBehavior, NSWindowStyleMask, NSWorkspace,
    };
    use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize};
    use std::sync::atomic::{AtomicI32, Ordering};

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

    pub fn restore_previous_frontmost_app() {
        let pid = PREVIOUS_APP_PID.load(Ordering::SeqCst);
        if pid > 0
            && let Some(app) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
        {
            #[allow(deprecated)]
            let opts = NSApplicationActivationOptions::ActivateIgnoringOtherApps;
            let _ = app.activateWithOptions(opts);
        }
    }

    /// Configures a Tauri NSWindow as a floating Accessory panel with:
    /// - FullScreenAuxiliary + CanJoinAllSpaces (never triggers macOS Space swipe even in fullscreen)
    /// - Instant keyboard focus acceptance on wake & seamless previous-app restoration on hide
    /// - Native HudWindow / Popover vibrancy with 12px rounded corners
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
        let win: &NSWindow = unsafe { &*(ns_window_ptr as *const NSWindow) };

        // Keep standard borderless full-size content mask so NSWindow accepts key focus cleanly
        let mut mask = win.styleMask();
        mask |= NSWindowStyleMask::FullSizeContentView;
        win.setStyleMask(mask);

        // Float above normal & fullscreen windows (NSPopUpMenuWindowLevel = 101)
        win.setLevel(101);
        win.setHidesOnDeactivate(false);
        win.setOpaque(false);
        win.setHasShadow(true);
        win.setBackgroundColor(Some(&NSColor::clearColor()));

        let behavior = NSWindowCollectionBehavior::CanJoinAllSpaces
            | NSWindowCollectionBehavior::FullScreenAuxiliary
            | NSWindowCollectionBehavior::Stationary
            | NSWindowCollectionBehavior::IgnoresCycle;
        win.setCollectionBehavior(behavior);

        // Attach native vibrancy behind the WebView with 12px continuous corner mask
        if let Some(content_view) = win.contentView() {
            let mtm = unsafe { MainThreadMarker::new_unchecked() };
            let bounds = content_view.bounds();
            let effect_view = NSVisualEffectView::initWithFrame(mtm.alloc(), bounds);
            let material = if dark_mode {
                NSVisualEffectMaterial::HUDWindow
            } else {
                NSVisualEffectMaterial::Popover
            };
            effect_view.setMaterial(material);
            effect_view.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
            effect_view.setState(NSVisualEffectState::Active);
            effect_view.setAutoresizingMask(
                objc2_app_kit::NSAutoresizingMaskOptions::ViewWidthSizable
                    | objc2_app_kit::NSAutoresizingMaskOptions::ViewHeightSizable,
            );
            effect_view.setWantsLayer(true);

            let _: () = unsafe {
                let layer: *mut AnyObject = msg_send![&*effect_view, layer];
                if !layer.is_null() {
                    let _: () = msg_send![layer, setCornerRadius: 12.0_f64];
                    let _: () = msg_send![layer, setMasksToBounds: true];
                }
            };

            let subviews = content_view.subviews();
            if let Some(first) = subviews.iter().next() {
                content_view.addSubview_positioned_relativeTo(
                    &effect_view,
                    objc2_app_kit::NSWindowOrderingMode::Below,
                    Some(&first),
                );
            } else {
                content_view.addSubview(&effect_view);
            }
        }

        unsafe {
            reposition_panel_top_22_percent(ns_window_ptr, PANEL_MAX_HEIGHT);
        }
        Ok(())
    }

    /// Updates vibrancy material dynamically when theme toggles between Dark HUD & Crisp Light.
    ///
    /// # Safety
    /// Must be called on the main thread with a valid `NSWindow*`.
    pub unsafe fn set_panel_vibrancy_mode(ns_window_ptr: *mut c_void, dark_mode: bool) {
        if ns_window_ptr.is_null() {
            return;
        }
        let win: &NSWindow = unsafe { &*(ns_window_ptr as *const NSWindow) };
        let Some(content_view) = win.contentView() else {
            return;
        };
        let target_cls = class!(NSVisualEffectView);
        for subview in content_view.subviews().iter() {
            let is_vev: bool = unsafe { msg_send![&*subview, isKindOfClass: target_cls] };
            if is_vev {
                let material = if dark_mode {
                    NSVisualEffectMaterial::HUDWindow
                } else {
                    NSVisualEffectMaterial::Popover
                };
                let _: () = unsafe { msg_send![&*subview, setMaterial: material] };
            }
        }
    }

    /// Anchors panel top edge at 22% of the active/cursor screen height, horizontally centered.
    /// Growing or shrinking `height` ONLY moves the bottom edge; top edge stays locked!
    ///
    /// # Safety
    /// Must be called on the main thread with a valid `NSWindow*`.
    pub unsafe fn reposition_panel_top_22_percent(ns_window_ptr: *mut c_void, height: f64) {
        if ns_window_ptr.is_null() {
            return;
        }
        let mtm = unsafe { MainThreadMarker::new_unchecked() };
        let win: &NSWindow = unsafe { &*(ns_window_ptr as *const NSWindow) };
        let clamped_h = height.clamp(PANEL_MIN_HEIGHT, PANEL_MAX_HEIGHT);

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
        let x = f.origin.x + ((f.size.width - PANEL_WIDTH) * 0.5).round();
        let top_y = f.origin.y + (f.size.height * (1.0 - PANEL_TOP_ANCHOR_RATIO)).round();
        let origin_y = top_y - clamped_h;

        let rect = NSRect::new(
            NSPoint::new(x, origin_y),
            NSSize::new(PANEL_WIDTH, clamped_h),
        );
        win.setFrame_display(rect, true);
    }

    /// Shows the panel front-most and transfers keyboard focus directly to it (without switching
    /// Spaces, because beck runs with `ActivationPolicy::Accessory` + `FullScreenAuxiliary`).
    ///
    /// # Safety
    /// Must be called on the main thread with a valid `NSWindow*`.
    pub unsafe fn show_panel_non_activating(ns_window_ptr: *mut c_void) {
        if ns_window_ptr.is_null() {
            return;
        }
        let mtm = unsafe { MainThreadMarker::new_unchecked() };
        let app = NSApplication::sharedApplication(mtm);
        #[allow(deprecated)]
        app.activateIgnoringOtherApps(true);

        let win: &NSWindow = unsafe { &*(ns_window_ptr as *const NSWindow) };
        win.makeKeyAndOrderFront(None);
        win.orderFrontRegardless();
    }

    /// Hides the panel without destroying the WebView and restores focus to the previous app.
    ///
    /// # Safety
    /// Must be called on the main thread with a valid `NSWindow*`.
    pub unsafe fn hide_panel(ns_window_ptr: *mut c_void, restore_prev_app: bool) {
        if ns_window_ptr.is_null() {
            return;
        }
        let win: &NSWindow = unsafe { &*(ns_window_ptr as *const NSWindow) };
        win.orderOut(None);
        if restore_prev_app {
            restore_previous_frontmost_app();
        }
    }
}

pub fn remember_previous_frontmost_app() {
    #[cfg(target_os = "macos")]
    mac::remember_previous_frontmost_app();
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
pub unsafe fn reposition_panel_top_22_percent(ns_window_ptr: *mut core::ffi::c_void, height: f64) {
    #[cfg(target_os = "macos")]
    unsafe {
        mac::reposition_panel_top_22_percent(ns_window_ptr, height);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (ns_window_ptr, height);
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

/// # Safety
/// `ns_window_ptr` must be a valid `NSWindow*` on the macOS main thread.
pub unsafe fn hide_panel(ns_window_ptr: *mut core::ffi::c_void) {
    #[cfg(target_os = "macos")]
    unsafe {
        mac::hide_panel(ns_window_ptr, true);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = ns_window_ptr;
    }
}

/// Hides the panel without restoring the previous app (used when user clicked into another app).
///
/// # Safety
/// `ns_window_ptr` must be a valid `NSWindow*` on the macOS main thread.
pub unsafe fn hide_panel_without_restoring(ns_window_ptr: *mut core::ffi::c_void) {
    #[cfg(target_os = "macos")]
    unsafe {
        mac::hide_panel(ns_window_ptr, false);
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = ns_window_ptr;
    }
}
