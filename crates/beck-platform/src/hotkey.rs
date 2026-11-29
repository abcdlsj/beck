use crate::event_tap::HotkeySpec;
use anyhow::{Result, anyhow};
use std::sync::Arc;

/// Indicates whether macOS Carbon `RegisterEventHotKey` secured exclusive ownership.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarbonHotkeyMode {
    /// Registered with `kEventHotKeyExclusive`, preventing non-exclusive registrants from stealing notifications.
    Exclusive,
    /// Another process already held a non-exclusive registration; fell back to shared registration.
    Shared,
}

/// Native macOS Carbon `RegisterEventHotKey` manager.
/// Runs alongside `CGEventTap` as the Secure Input (password field) and no-Accessibility fallback.
#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use core::ffi::c_void;
    use parking_lot::Mutex;
    use std::ptr;
    use std::sync::OnceLock;

    type OSStatus = i32;
    type EventHandlerCallRef = *mut c_void;
    type EventRef = *mut c_void;
    type EventTargetRef = *mut c_void;
    type EventHandlerRef = *mut c_void;
    type EventHotKeyRef = *mut c_void;

    const K_EVENT_CLASS_KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
    const K_EVENT_HOT_KEY_PRESSED: u32 = 5;

    const K_EVENT_HOT_KEY_NO_OPTIONS: u32 = 0;
    const K_EVENT_HOT_KEY_EXCLUSIVE: u32 = 1 << 0;

    const CMD_KEY: u32 = 1 << 8;
    const SHIFT_KEY: u32 = 1 << 9;
    const OPTION_KEY: u32 = 1 << 11;
    const CONTROL_KEY: u32 = 1 << 12;

    const HOTKEY_SIGNATURE: u32 = u32::from_be_bytes(*b"BECK");
    const HOTKEY_ID: u32 = 1;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct EventTypeSpec {
        event_class: u32,
        event_kind: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct EventHotKeyID {
        signature: u32,
        id: u32,
    }

    type EventHandlerUPP = unsafe extern "C" fn(
        next_handler: EventHandlerCallRef,
        event: EventRef,
        user_data: *mut c_void,
    ) -> OSStatus;

    #[link(name = "Carbon", kind = "framework")]
    unsafe extern "C" {
        fn GetApplicationEventTarget() -> EventTargetRef;
        fn InstallEventHandler(
            in_target: EventTargetRef,
            in_handler: EventHandlerUPP,
            in_num_types: u32,
            in_list: *const EventTypeSpec,
            in_user_data: *mut c_void,
            out_ref: *mut EventHandlerRef,
        ) -> OSStatus;
        fn RegisterEventHotKey(
            in_hot_key_code: u32,
            in_hot_key_modifiers: u32,
            in_hot_key_id: EventHotKeyID,
            in_target: EventTargetRef,
            in_options: u32,
            out_ref: *mut EventHotKeyRef,
        ) -> OSStatus;
        fn UnregisterEventHotKey(in_hot_key: EventHotKeyRef) -> OSStatus;
    }

    struct HotkeySlot {
        handle: usize, // EventHotKeyRef stored as usize for Send+Sync under Mutex
        handler_installed: bool,
        callback: Option<Arc<dyn Fn() + Send + Sync>>,
    }

    static SLOT: OnceLock<Mutex<HotkeySlot>> = OnceLock::new();

    fn slot() -> &'static Mutex<HotkeySlot> {
        SLOT.get_or_init(|| {
            Mutex::new(HotkeySlot {
                handle: 0,
                handler_installed: false,
                callback: None,
            })
        })
    }

    unsafe extern "C" fn hotkey_handler(
        _next_handler: EventHandlerCallRef,
        _event: EventRef,
        _user_data: *mut c_void,
    ) -> OSStatus {
        let cb = slot().lock().callback.clone();
        if let Some(cb) = cb {
            cb();
        }
        0
    }

    /// Registers or re-registers the global Carbon hotkey. Must be called on the macOS main thread.
    /// Attempts exclusive registration (`kEventHotKeyExclusive`) first and falls back to shared mode
    /// if another process already holds a registration for the same key combination.
    pub fn register_on_main_thread(
        spec: HotkeySpec,
        on_press: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Result<CarbonHotkeyMode> {
        let mut guard = slot().lock();
        if let Some(cb) = on_press {
            guard.callback = Some(cb);
        }

        unsafe {
            let target = GetApplicationEventTarget();
            if !guard.handler_installed {
                let spec_type = EventTypeSpec {
                    event_class: K_EVENT_CLASS_KEYBOARD,
                    event_kind: K_EVENT_HOT_KEY_PRESSED,
                };
                let mut handler_ref: EventHandlerRef = ptr::null_mut();
                let status = InstallEventHandler(
                    target,
                    hotkey_handler,
                    1,
                    &spec_type,
                    ptr::null_mut(),
                    &mut handler_ref,
                );
                if status != 0 {
                    return Err(anyhow!("InstallEventHandler failed (OSStatus {status})"));
                }
                guard.handler_installed = true;
            }

            if guard.handle != 0 {
                let _ = UnregisterEventHotKey(guard.handle as EventHotKeyRef);
                guard.handle = 0;
            }

            let mut mods: u32 = 0;
            if spec.command {
                mods |= CMD_KEY;
            }
            if spec.option {
                mods |= OPTION_KEY;
            }
            if spec.control {
                mods |= CONTROL_KEY;
            }
            if spec.shift {
                mods |= SHIFT_KEY;
            }

            let hk_id = EventHotKeyID {
                signature: HOTKEY_SIGNATURE,
                id: HOTKEY_ID,
            };
            let mut hk_ref: EventHotKeyRef = ptr::null_mut();
            let exclusive_status = RegisterEventHotKey(
                spec.keycode as u32,
                mods,
                hk_id,
                target,
                K_EVENT_HOT_KEY_EXCLUSIVE,
                &mut hk_ref,
            );
            if exclusive_status == 0 {
                guard.handle = hk_ref as usize;
                return Ok(CarbonHotkeyMode::Exclusive);
            }

            hk_ref = ptr::null_mut();
            let shared_status = RegisterEventHotKey(
                spec.keycode as u32,
                mods,
                hk_id,
                target,
                K_EVENT_HOT_KEY_NO_OPTIONS,
                &mut hk_ref,
            );
            if shared_status != 0 {
                return Err(anyhow!(
                    "RegisterEventHotKey failed (exclusive={exclusive_status}, shared={shared_status}) — shortcut may be reserved by macOS (e.g. Spotlight)"
                ));
            }
            guard.handle = hk_ref as usize;
        }
        Ok(CarbonHotkeyMode::Shared)
    }
}

/// Registers (or updates) the macOS Carbon global hotkey. Must be called on the main thread.
pub fn register_global_hotkey_on_main_thread(
    spec_str: &str,
    on_press: Option<Arc<dyn Fn() + Send + Sync>>,
) -> Result<CarbonHotkeyMode> {
    let spec = HotkeySpec::parse(spec_str);
    #[cfg(target_os = "macos")]
    {
        mac::register_on_main_thread(spec, on_press)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = (spec, on_press);
        Ok(CarbonHotkeyMode::Exclusive)
    }
}
