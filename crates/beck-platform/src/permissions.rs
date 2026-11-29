use anyhow::Result;

#[cfg(target_os = "macos")]
mod mac {
    use anyhow::Result;
    use core::ffi::c_void;
    use std::process::Command;
    use std::ptr;

    type CFTypeRef = *const c_void;
    type CFStringRef = *const c_void;
    type CFDictionaryRef = *const c_void;

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        static kAXTrustedCheckOptionPrompt: CFStringRef;
        fn AXIsProcessTrusted() -> u8;
        fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> u8;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFBooleanTrue: CFTypeRef;
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        fn CFDictionaryCreate(
            allocator: *const c_void,
            keys: *const *const c_void,
            values: *const *const c_void,
            num_values: isize,
            key_callbacks: *const c_void,
            value_callbacks: *const c_void,
        ) -> CFDictionaryRef;
        fn CFRelease(cf: CFTypeRef);
    }

    /// Checks whether Beck currently holds macOS Accessibility trust without prompting.
    pub fn is_accessibility_trusted() -> bool {
        unsafe { AXIsProcessTrusted() != 0 }
    }

    /// Prompts macOS to register Beck in Accessibility settings (if not already trusted)
    /// and returns the current trust status.
    pub fn request_accessibility_prompt() -> bool {
        unsafe {
            let keys = [kAXTrustedCheckOptionPrompt as *const c_void];
            let values = [kCFBooleanTrue];
            let dict = CFDictionaryCreate(
                ptr::null(),
                keys.as_ptr(),
                values.as_ptr(),
                1,
                &kCFTypeDictionaryKeyCallBacks as *const c_void,
                &kCFTypeDictionaryValueCallBacks as *const c_void,
            );
            if dict.is_null() {
                return AXIsProcessTrusted() != 0;
            }
            let trusted = AXIsProcessTrustedWithOptions(dict) != 0;
            CFRelease(dict);
            trusted
        }
    }

    /// Opens macOS System Settings -> Privacy & Security -> Accessibility.
    pub fn open_accessibility_settings() -> Result<()> {
        Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility")
            .spawn()?;
        Ok(())
    }

    /// Opens macOS System Settings -> Keyboard Shortcuts (useful for disabling Spotlight Cmd+Space).
    pub fn open_keyboard_shortcuts_settings() -> Result<()> {
        Command::new("open")
            .arg("x-apple.systempreferences:com.apple.preference.keyboard?Shortcuts")
            .spawn()?;
        Ok(())
    }
}

/// Checks whether Beck currently holds macOS Accessibility permission (never prompts).
pub fn is_accessibility_trusted() -> bool {
    #[cfg(target_os = "macos")]
    {
        mac::is_accessibility_trusted()
    }
    #[cfg(not(target_os = "macos"))]
    {
        true
    }
}

/// Requests macOS Accessibility permission (shows native prompt + opens Privacy_Accessibility
/// when not yet trusted) and returns the current trust state.
pub fn request_accessibility_permission() -> Result<bool> {
    #[cfg(target_os = "macos")]
    {
        let trusted = mac::request_accessibility_prompt();
        if !trusted {
            let _ = mac::open_accessibility_settings();
        }
        Ok(trusted)
    }
    #[cfg(not(target_os = "macos"))]
    {
        Ok(true)
    }
}

/// Opens macOS System Settings -> Privacy & Security -> Accessibility directly.
pub fn open_accessibility_settings() -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        mac::open_accessibility_settings()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Ok(())
    }
}

/// Opens macOS System Settings -> Keyboard -> Keyboard Shortcuts.
pub fn open_keyboard_shortcuts_settings() -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        mac::open_keyboard_shortcuts_settings()
    }
    #[cfg(not(target_os = "macos"))]
    {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accessibility_check_executes_without_prompting() {
        let _ = is_accessibility_trusted();
    }
}
