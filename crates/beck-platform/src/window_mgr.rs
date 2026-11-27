use anyhow::{Result, anyhow};
use beck_core::platform_api::WindowTileAction;

/// Zero-lag AXUIElement window tiling & multi-display movement (DESIGN.md Section 4.1).
#[cfg(target_os = "macos")]
pub fn tile_frontmost_window(action: WindowTileAction) -> Result<()> {
    use core::ffi::c_void;
    use objc2_app_kit::{NSScreen, NSWorkspace};
    use objc2_foundation::MainThreadMarker;
    use std::ptr;

    type CFTypeRef = *const c_void;
    type CFStringRef = *const c_void;
    type AXUIElementRef = *const c_void;
    type AXValueRef = *const c_void;
    type AXError = i32;

    const K_AX_ERROR_SUCCESS: AXError = 0;
    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    const K_AX_VALUE_CGPOINT_TYPE: u32 = 1;
    const K_AX_VALUE_CGSIZE_TYPE: u32 = 2;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGPoint {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct CGSize {
        width: f64,
        height: f64,
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXUIElementCreateApplication(pid: i32) -> AXUIElementRef;
        fn AXUIElementCopyAttributeValue(
            element: AXUIElementRef,
            attribute: CFStringRef,
            value: *mut CFTypeRef,
        ) -> AXError;
        fn AXUIElementSetAttributeValue(
            element: AXUIElementRef,
            attribute: CFStringRef,
            value: CFTypeRef,
        ) -> AXError;
        fn AXValueCreate(value_type: u32, value_ptr: *const c_void) -> AXValueRef;
        fn AXValueGetValue(value: AXValueRef, value_type: u32, value_ptr: *mut c_void) -> bool;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        fn CFStringCreateWithBytes(
            alloc: *const c_void,
            bytes: *const u8,
            num_bytes: isize,
            encoding: u32,
            is_external: bool,
        ) -> CFStringRef;
        fn CFRelease(cf: CFTypeRef);
    }

    unsafe fn cf_string(s: &str) -> CFStringRef {
        unsafe {
            CFStringCreateWithBytes(
                ptr::null(),
                s.as_ptr(),
                s.len() as isize,
                K_CF_STRING_ENCODING_UTF8,
                false,
            )
        }
    }

    let ws = NSWorkspace::sharedWorkspace();
    let app = ws
        .frontmostApplication()
        .ok_or_else(|| anyhow!("no frontmost application"))?;
    let pid = app.processIdentifier();

    // Collect display visible rects converted from Cocoa bottom-left to AX top-left coordinates.
    // Main screen height anchors the Cocoa->Quartz Y inversion.
    let screens: Vec<(f64, f64, f64, f64)> = {
        let mtm = unsafe { MainThreadMarker::new_unchecked() };
        let ns_screens = NSScreen::screens(mtm);
        let primary_height = ns_screens
            .iter()
            .next()
            .map(|s| s.frame().size.height)
            .unwrap_or(1080.0);
        ns_screens
            .iter()
            .map(|s| {
                let vf = s.visibleFrame();
                let ax_y = primary_height - (vf.origin.y + vf.size.height);
                (vf.origin.x, ax_y, vf.size.width, vf.size.height)
            })
            .collect()
    };
    if screens.is_empty() {
        return Err(anyhow!("no displays detected"));
    }

    unsafe {
        let app_el = AXUIElementCreateApplication(pid);
        if app_el.is_null() {
            return Err(anyhow!("failed to access AX application for pid {pid}"));
        }
        let win_attr = cf_string("AXFocusedWindow");
        let mut win_el: CFTypeRef = ptr::null();
        let err = AXUIElementCopyAttributeValue(app_el, win_attr, &mut win_el);
        CFRelease(win_attr);
        CFRelease(app_el);
        if err != K_AX_ERROR_SUCCESS || win_el.is_null() {
            return Err(anyhow!(
                "cannot access focused window (enable Accessibility permission for beck)"
            ));
        }

        // Read current window position/size to identify which screen it sits on
        let pos_attr = cf_string("AXPosition");
        let size_attr = cf_string("AXSize");
        let mut pos_val: CFTypeRef = ptr::null();
        let mut size_val: CFTypeRef = ptr::null();
        let mut cur_pos = CGPoint { x: 0.0, y: 0.0 };
        let mut cur_size = CGSize {
            width: 800.0,
            height: 600.0,
        };
        if AXUIElementCopyAttributeValue(win_el, pos_attr, &mut pos_val) == K_AX_ERROR_SUCCESS
            && !pos_val.is_null()
        {
            AXValueGetValue(
                pos_val,
                K_AX_VALUE_CGPOINT_TYPE,
                &mut cur_pos as *mut CGPoint as *mut c_void,
            );
            CFRelease(pos_val);
        }
        if AXUIElementCopyAttributeValue(win_el, size_attr, &mut size_val) == K_AX_ERROR_SUCCESS
            && !size_val.is_null()
        {
            AXValueGetValue(
                size_val,
                K_AX_VALUE_CGSIZE_TYPE,
                &mut cur_size as *mut CGSize as *mut c_void,
            );
            CFRelease(size_val);
        }

        let center_x = cur_pos.x + cur_size.width * 0.5;
        let center_y = cur_pos.y + cur_size.height * 0.5;
        let cur_idx = screens
            .iter()
            .position(|(sx, sy, sw, sh)| {
                center_x >= *sx && center_x <= sx + sw && center_y >= *sy && center_y <= sy + sh
            })
            .unwrap_or(0);

        let (sx, sy, sw, sh) = screens[cur_idx];
        let (target_pos, target_size) = match action {
            WindowTileAction::LeftHalf => (
                CGPoint { x: sx, y: sy },
                CGSize {
                    width: (sw * 0.5).floor(),
                    height: sh,
                },
            ),
            WindowTileAction::RightHalf => (
                CGPoint {
                    x: sx + (sw * 0.5).floor(),
                    y: sy,
                },
                CGSize {
                    width: (sw * 0.5).ceil(),
                    height: sh,
                },
            ),
            WindowTileAction::TopHalf => (
                CGPoint { x: sx, y: sy },
                CGSize {
                    width: sw,
                    height: (sh * 0.5).floor(),
                },
            ),
            WindowTileAction::BottomHalf => (
                CGPoint {
                    x: sx,
                    y: sy + (sh * 0.5).floor(),
                },
                CGSize {
                    width: sw,
                    height: (sh * 0.5).ceil(),
                },
            ),
            WindowTileAction::Center75 => {
                let w = (sw * 0.75).round();
                let h = (sh * 0.75).round();
                (
                    CGPoint {
                        x: sx + ((sw - w) * 0.5).round(),
                        y: sy + ((sh - h) * 0.5).round(),
                    },
                    CGSize {
                        width: w,
                        height: h,
                    },
                )
            }
            WindowTileAction::Maximize => (
                CGPoint { x: sx, y: sy },
                CGSize {
                    width: sw,
                    height: sh,
                },
            ),
            WindowTileAction::NextDisplay => {
                let next_idx = (cur_idx + 1) % screens.len();
                let (nx, ny, nw, nh) = screens[next_idx];
                let w = cur_size.width.min(nw);
                let h = cur_size.height.min(nh);
                (
                    CGPoint {
                        x: nx + ((nw - w) * 0.5).round(),
                        y: ny + ((nh - h) * 0.5).round(),
                    },
                    CGSize {
                        width: w,
                        height: h,
                    },
                )
            }
            WindowTileAction::PrevDisplay => {
                let prev_idx = (cur_idx + screens.len() - 1) % screens.len();
                let (nx, ny, nw, nh) = screens[prev_idx];
                let w = cur_size.width.min(nw);
                let h = cur_size.height.min(nh);
                (
                    CGPoint {
                        x: nx + ((nw - w) * 0.5).round(),
                        y: ny + ((nh - h) * 0.5).round(),
                    },
                    CGSize {
                        width: w,
                        height: h,
                    },
                )
            }
        };

        let new_pos = AXValueCreate(
            K_AX_VALUE_CGPOINT_TYPE,
            &target_pos as *const CGPoint as *const c_void,
        );
        let new_size = AXValueCreate(
            K_AX_VALUE_CGSIZE_TYPE,
            &target_size as *const CGSize as *const c_void,
        );

        let _ = AXUIElementSetAttributeValue(win_el, pos_attr, new_pos);
        let _ = AXUIElementSetAttributeValue(win_el, size_attr, new_size);
        // Second position pass ensures macOS honors cross-display bounds clamping cleanly
        let _ = AXUIElementSetAttributeValue(win_el, pos_attr, new_pos);

        CFRelease(new_pos);
        CFRelease(new_size);
        CFRelease(pos_attr);
        CFRelease(size_attr);
        CFRelease(win_el);
    }

    Ok(())
}

#[cfg(not(target_os = "macos"))]
pub fn tile_frontmost_window(_action: WindowTileAction) -> Result<()> {
    Ok(())
}
