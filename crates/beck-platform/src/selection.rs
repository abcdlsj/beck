use crate::clipboard::{
    backup_pasteboard, pasteboard_change_count, read_clipboard_text, restore_pasteboard,
    write_clipboard_image, write_clipboard_text,
};
use anyhow::Result;
use std::time::Duration;

#[cfg(target_os = "macos")]
mod mac {
    use core::ffi::c_void;
    use std::ptr;

    type CFTypeRef = *const c_void;
    type CFStringRef = *const c_void;
    type AXUIElementRef = *const c_void;
    type AXError = i32;
    type CGEventRef = *mut c_void;
    type CGEventSourceRef = *const c_void;

    const K_AX_ERROR_SUCCESS: AXError = 0;
    const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
    const K_CG_HID_EVENT_TAP: u32 = 0;
    const K_CG_EVENT_FLAG_MASK_COMMAND: u64 = 0x0010_0000;

    // Virtual key codes (US ANSI layout)
    pub const KEY_C: u16 = 0x08;
    pub const KEY_V: u16 = 0x09;
    pub const KEY_BACKSPACE: u16 = 0x33;
    pub const KEY_LEFT_ARROW: u16 = 0x7B;

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXUIElementCreateSystemWide() -> AXUIElementRef;
        fn AXUIElementCopyAttributeValue(
            element: AXUIElementRef,
            attribute: CFStringRef,
            value: *mut CFTypeRef,
        ) -> AXError;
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
        fn CFStringGetLength(the_string: CFStringRef) -> isize;
        fn CFStringGetMaximumSizeForEncoding(length: isize, encoding: u32) -> isize;
        fn CFStringGetCString(
            the_string: CFStringRef,
            buffer: *mut u8,
            buffer_size: isize,
            encoding: u32,
        ) -> bool;
        fn CFGetTypeID(cf: CFTypeRef) -> usize;
        fn CFStringGetTypeID() -> usize;
        fn CFRelease(cf: CFTypeRef);
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventCreateKeyboardEvent(
            source: CGEventSourceRef,
            virtual_key: u16,
            key_down: bool,
        ) -> CGEventRef;
        fn CGEventSetFlags(event: CGEventRef, flags: u64);
        fn CGEventPost(tap: u32, event: CGEventRef);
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

    unsafe fn cf_string_to_rust(cf: CFTypeRef) -> Option<String> {
        unsafe {
            if cf.is_null() || CFGetTypeID(cf) != CFStringGetTypeID() {
                return None;
            }
            let len = CFStringGetLength(cf);
            let max_size = CFStringGetMaximumSizeForEncoding(len, K_CF_STRING_ENCODING_UTF8) + 1;
            let mut buf = vec![0u8; max_size as usize];
            if CFStringGetCString(cf, buf.as_mut_ptr(), max_size, K_CF_STRING_ENCODING_UTF8) {
                let nul = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
                String::from_utf8(buf[..nul].to_vec()).ok()
            } else {
                None
            }
        }
    }

    /// Path 1: Zero-side-effect AXUIElement selected text query (<1ms).
    pub fn read_selection_ax() -> Option<String> {
        unsafe {
            let sys = AXUIElementCreateSystemWide();
            if sys.is_null() {
                return None;
            }
            let focused_attr = cf_string("AXFocusedUIElement");
            let mut focused: CFTypeRef = ptr::null();
            let err = AXUIElementCopyAttributeValue(sys, focused_attr, &mut focused);
            CFRelease(focused_attr);
            CFRelease(sys);

            if err != K_AX_ERROR_SUCCESS || focused.is_null() {
                return None;
            }

            let sel_attr = cf_string("AXSelectedText");
            let mut sel_val: CFTypeRef = ptr::null();
            let err2 = AXUIElementCopyAttributeValue(focused, sel_attr, &mut sel_val);
            CFRelease(sel_attr);
            CFRelease(focused);

            if err2 != K_AX_ERROR_SUCCESS || sel_val.is_null() {
                return None;
            }

            let text = cf_string_to_rust(sel_val);
            CFRelease(sel_val);
            text.filter(|s| !s.is_empty())
        }
    }

    pub fn post_key_chord(keycode: u16, command: bool) {
        unsafe {
            let flags = if command {
                K_CG_EVENT_FLAG_MASK_COMMAND
            } else {
                0
            };
            let down = CGEventCreateKeyboardEvent(ptr::null(), keycode, true);
            if !down.is_null() {
                CGEventSetFlags(down, flags);
                CGEventPost(K_CG_HID_EVENT_TAP, down);
                CFRelease(down as CFTypeRef);
            }
            let up = CGEventCreateKeyboardEvent(ptr::null(), keycode, false);
            if !up.is_null() {
                CGEventSetFlags(up, flags);
                CGEventPost(K_CG_HID_EVENT_TAP, up);
                CFRelease(up as CFTypeRef);
            }
        }
    }

    pub fn send_backspaces(count: usize) {
        for _ in 0..count {
            post_key_chord(KEY_BACKSPACE, false);
        }
    }

    pub fn send_left_arrows(count: usize) {
        for _ in 0..count {
            post_key_chord(KEY_LEFT_ARROW, false);
        }
    }
}

/// Dual-path selection capture per DESIGN.md Section 3.3:
/// 1. Try AXUIElement directly (<1ms, zero side effects).
/// 2. Optional fallback (Cmd+C with full pasteboard backup/restore) when explicitly allowed.
pub fn capture_selected_text(allow_clipboard_fallback: bool) -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        if let Some(ax_text) = mac::read_selection_ax() {
            return Some(ax_text);
        }
        if !allow_clipboard_fallback {
            return None;
        }
        // Fallback path for non-AX apps (custom canvas/Electron): backup -> Cmd+C -> read -> restore
        let snapshot = backup_pasteboard();
        let before = pasteboard_change_count();
        mac::post_key_chord(mac::KEY_C, true);

        let mut captured = None;
        for _ in 0..8 {
            std::thread::sleep(Duration::from_millis(8));
            if pasteboard_change_count() != before {
                captured = read_clipboard_text().filter(|s| !s.is_empty());
                break;
            }
        }
        restore_pasteboard(&snapshot);
        captured
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = allow_clipboard_fallback;
        None
    }
}

/// Anti-loop cursor injection (Section 3.3):
/// Writes transient-marked text -> posts Cmd+V -> optional Left Arrows -> restores pasteboard after 150ms.
pub fn inject_text_at_cursor(text: &str, cursor_left_steps: usize) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        let snapshot = backup_pasteboard();
        write_clipboard_text(text, true)?;
        mac::post_key_chord(mac::KEY_V, true);

        if cursor_left_steps > 0 {
            // Brief settle before moving caret back into template placeholder
            std::thread::sleep(Duration::from_millis(25));
            mac::send_left_arrows(cursor_left_steps);
        }

        // Restore original user pasteboard after 150ms once target app has consumed paste
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(150));
            restore_pasteboard(&snapshot);
        });
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (text, cursor_left_steps);
        Ok(())
    }
}

/// Anti-loop PNG image injection: writes transient PNG -> posts Cmd+V -> restores pasteboard.
pub fn inject_image_at_cursor(png_bytes: &[u8]) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        let snapshot = backup_pasteboard();
        write_clipboard_image(png_bytes, true)?;
        mac::post_key_chord(mac::KEY_V, true);
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(200));
            restore_pasteboard(&snapshot);
        });
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = png_bytes;
        Ok(())
    }
}

/// Erases `backspace_count` characters and injects expanded snippet text with cursor backtrack.
pub fn expand_abbreviation_at_cursor(
    backspace_count: usize,
    expanded: &str,
    cursor_left_steps: usize,
) -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        mac::send_backspaces(backspace_count);
        std::thread::sleep(Duration::from_millis(15));
        inject_text_at_cursor(expanded, cursor_left_steps)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (backspace_count, expanded, cursor_left_steps);
        Ok(())
    }
}
