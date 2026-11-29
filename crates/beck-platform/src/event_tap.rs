use parking_lot::{Mutex, RwLock};
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Parsed global hotkey specification (e.g. "Option+Space", "Command+Space").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HotkeySpec {
    pub keycode: u16,
    pub command: bool,
    pub option: bool,
    pub control: bool,
    pub shift: bool,
}

impl HotkeySpec {
    pub fn parse(spec: &str) -> Self {
        let mut cmd = false;
        let mut opt = false;
        let mut ctrl = false;
        let mut shift = false;
        let mut keycode = 0x31u16; // Space

        for part in spec.split('+') {
            match part.trim().to_ascii_lowercase().as_str() {
                "cmd" | "command" | "meta" | "super" => cmd = true,
                "opt" | "option" | "alt" => opt = true,
                "ctrl" | "control" => ctrl = true,
                "shift" => shift = true,
                "space" => keycode = 0x31,
                "tab" => keycode = 0x30,
                "return" | "enter" => keycode = 0x24,
                "a" => keycode = 0x00,
                "s" => keycode = 0x01,
                "d" => keycode = 0x02,
                "f" => keycode = 0x03,
                "h" => keycode = 0x04,
                "g" => keycode = 0x05,
                "z" => keycode = 0x06,
                "x" => keycode = 0x07,
                "c" => keycode = 0x08,
                "v" => keycode = 0x09,
                "b" => keycode = 0x0B,
                "q" => keycode = 0x0C,
                "w" => keycode = 0x0D,
                "e" => keycode = 0x0E,
                "r" => keycode = 0x0F,
                "y" => keycode = 0x10,
                "t" => keycode = 0x11,
                "1" => keycode = 0x12,
                "2" => keycode = 0x13,
                "3" => keycode = 0x14,
                "4" => keycode = 0x15,
                "6" => keycode = 0x16,
                "5" => keycode = 0x17,
                "=" | "equal" => keycode = 0x18,
                "9" => keycode = 0x19,
                "7" => keycode = 0x1A,
                "-" | "minus" => keycode = 0x1B,
                "8" => keycode = 0x1C,
                "0" => keycode = 0x1D,
                "o" => keycode = 0x1F,
                "u" => keycode = 0x20,
                "i" => keycode = 0x22,
                "p" => keycode = 0x23,
                "l" => keycode = 0x25,
                "j" => keycode = 0x26,
                "k" => keycode = 0x28,
                ";" | "semicolon" => keycode = 0x29,
                "," | "comma" => keycode = 0x2B,
                "/" | "slash" => keycode = 0x2C,
                "n" => keycode = 0x2D,
                "m" => keycode = 0x2E,
                "." | "period" => keycode = 0x2F,
                "`" | "backquote" => keycode = 0x32,
                "f1" => keycode = 0x7A,
                "f2" => keycode = 0x78,
                "f3" => keycode = 0x63,
                "f4" => keycode = 0x76,
                "f5" => keycode = 0x60,
                "f6" => keycode = 0x61,
                "f7" => keycode = 0x62,
                "f8" => keycode = 0x64,
                "f9" => keycode = 0x65,
                "f10" => keycode = 0x6D,
                "f11" => keycode = 0x67,
                "f12" => keycode = 0x6F,
                _ => {}
            }
        }
        if !cmd && !opt && !ctrl {
            opt = true;
        }
        Self {
            keycode,
            command: cmd,
            option: opt,
            control: ctrl,
            shift,
        }
    }
}

/// 16-byte sliding ASCII window for zero-latency silent snippet abbreviation detection (Section 3.3).
#[derive(Debug, Default)]
pub struct SlidingAbbrevBuffer {
    buf: VecDeque<u8>,
}

impl SlidingAbbrevBuffer {
    pub const MAX_LEN: usize = 16;

    pub fn push_char(&mut self, ch: char) {
        if !ch.is_ascii() || ch.is_ascii_control() {
            self.clear();
            return;
        }
        if self.buf.len() >= Self::MAX_LEN {
            self.buf.pop_front();
        }
        self.buf.push_back(ch as u8);
    }

    pub fn backspace(&mut self) {
        self.buf.pop_back();
    }

    pub fn clear(&mut self) {
        self.buf.clear();
    }

    pub fn as_str(&self) -> String {
        self.buf.iter().map(|&b| b as char).collect()
    }

    /// Checks whether the sliding suffix matches any registered keyword; returns matched keyword.
    pub fn match_suffix<'a>(&self, keywords: &'a [String]) -> Option<&'a str> {
        if self.buf.is_empty() {
            return None;
        }
        let current = self.as_str();
        keywords
            .iter()
            .find(|kw| !kw.is_empty() && current.ends_with(kw.as_str()))
            .map(|s| s.as_str())
    }
}

/// Ring pre-buffer capturing printable keystrokes during the <15ms panel wake window (Section 3.1).
#[derive(Debug, Default)]
pub struct WakePreBuffer {
    active_until: Option<Instant>,
    chars: VecDeque<char>,
}

impl WakePreBuffer {
    pub fn arm(&mut self, max_window: Duration) {
        self.chars.clear();
        self.active_until = Some(Instant::now() + max_window);
    }

    pub fn is_armed(&self) -> bool {
        self.active_until
            .map(|deadline| Instant::now() < deadline)
            .unwrap_or(false)
    }

    pub fn push(&mut self, ch: char) -> bool {
        if !self.is_armed() {
            return false;
        }
        if self.chars.len() >= 32 {
            self.chars.pop_front();
        }
        self.chars.push_back(ch);
        true
    }

    pub fn drain_and_disarm(&mut self) -> String {
        self.active_until = None;
        self.chars.drain(..).collect()
    }
}

/// Shared deduplication window preventing duplicate triggers if both CGEventTap and Carbon fire.
pub const HOTKEY_DEDUP_WINDOW: Duration = Duration::from_millis(80);

/// Shared runtime state between the CGEventTap thread and the Tauri app daemon.
pub struct EventTapState {
    pub hotkey: RwLock<HotkeySpec>,
    pub tap_active: AtomicBool,
    pub panel_visible: AtomicBool,
    last_hotkey_trigger: Mutex<Option<Instant>>,
    pub prebuffer: Mutex<WakePreBuffer>,
    pub abbrev_buf: Mutex<SlidingAbbrevBuffer>,
    pub snippet_keywords: RwLock<Vec<String>>,
    pub on_toggle_hotkey: Arc<dyn Fn() + Send + Sync>,
    pub on_snippet_trigger: Arc<dyn Fn(String) + Send + Sync>,
}

impl EventTapState {
    pub fn is_tap_active(&self) -> bool {
        self.tap_active.load(Ordering::SeqCst)
    }

    /// Claims a global hotkey press once within `HOTKEY_DEDUP_WINDOW` across both
    /// `CGEventTap` (primary) and Carbon `RegisterEventHotKey` (Secure Input / fallback).
    pub fn try_claim_hotkey_trigger(&self) -> bool {
        self.try_claim_hotkey_trigger_at(Instant::now(), HOTKEY_DEDUP_WINDOW)
    }

    pub fn try_claim_hotkey_trigger_at(&self, now: Instant, window: Duration) -> bool {
        let mut last = self.last_hotkey_trigger.lock();
        if let Some(prev) = *last
            && now.saturating_duration_since(prev) < window
        {
            return false;
        }
        *last = Some(now);
        true
    }

    pub fn arm_wake_prebuffer(&self) {
        self.prebuffer.lock().arm(Duration::from_millis(120));
    }

    pub fn set_panel_visible(&self, visible: bool) {
        self.panel_visible.store(visible, Ordering::SeqCst);
        if !visible {
            self.prebuffer.lock().drain_and_disarm();
        }
    }

    pub fn flush_prebuffer(&self) -> String {
        self.prebuffer.lock().drain_and_disarm()
    }

    pub fn update_hotkey(&self, spec: &str) {
        *self.hotkey.write() = HotkeySpec::parse(spec);
    }

    pub fn update_snippet_keywords(&self, keywords: Vec<String>) {
        *self.snippet_keywords.write() = keywords;
    }
}

pub struct GlobalEventTap {
    state: Arc<EventTapState>,
    stop: Arc<AtomicBool>,
    #[cfg(target_os = "macos")]
    run_loop: Arc<Mutex<usize>>,
}

impl GlobalEventTap {
    pub fn start(
        hotkey_spec: &str,
        snippet_keywords: Vec<String>,
        on_toggle_hotkey: impl Fn() + Send + Sync + 'static,
        on_snippet_trigger: impl Fn(String) + Send + Sync + 'static,
    ) -> Self {
        let state = Arc::new(EventTapState {
            hotkey: RwLock::new(HotkeySpec::parse(hotkey_spec)),
            tap_active: AtomicBool::new(false),
            panel_visible: AtomicBool::new(false),
            last_hotkey_trigger: Mutex::new(None),
            prebuffer: Mutex::new(WakePreBuffer::default()),
            abbrev_buf: Mutex::new(SlidingAbbrevBuffer::default()),
            snippet_keywords: RwLock::new(snippet_keywords),
            on_toggle_hotkey: Arc::new(on_toggle_hotkey),
            on_snippet_trigger: Arc::new(on_snippet_trigger),
        });
        let stop = Arc::new(AtomicBool::new(false));

        #[cfg(target_os = "macos")]
        let run_loop = Arc::new(Mutex::new(0usize));

        #[cfg(target_os = "macos")]
        {
            let thread_state = Arc::clone(&state);
            let thread_stop = Arc::clone(&stop);
            let thread_run_loop = Arc::clone(&run_loop);
            std::thread::Builder::new()
                .name("beck-cgeventtap".into())
                .spawn(move || {
                    mac::run_event_tap_loop(thread_state, thread_stop, thread_run_loop);
                })
                .ok();
        }

        Self {
            state,
            stop,
            #[cfg(target_os = "macos")]
            run_loop,
        }
    }

    pub fn state(&self) -> &Arc<EventTapState> {
        &self.state
    }
}

impl Drop for GlobalEventTap {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        #[cfg(target_os = "macos")]
        mac::stop_run_loop(&self.run_loop);
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use core::ffi::c_void;
    use std::ptr;

    type CGEventTapProxy = *mut c_void;
    type CGEventRef = *mut c_void;
    type CFMachPortRef = *mut c_void;
    type CFRunLoopSourceRef = *mut c_void;
    type CFRunLoopRef = *mut c_void;
    type CFStringRef = *const c_void;

    const K_CG_HID_EVENT_TAP: u32 = 0;
    const K_CG_SESSION_EVENT_TAP: u32 = 1;
    const K_CG_HEAD_INSERT_EVENT_TAP: u32 = 0;
    const K_CG_EVENT_TAP_OPTION_DEFAULT: u32 = 0;

    const K_CG_EVENT_KEY_DOWN: u32 = 10;
    const K_CG_EVENT_LEFT_MOUSE_DOWN: u32 = 1;
    const K_CG_EVENT_RIGHT_MOUSE_DOWN: u32 = 3;
    const K_CG_EVENT_TAP_DISABLED_BY_TIMEOUT: u32 = 0xFFFF_FFFE;
    const K_CG_EVENT_TAP_DISABLED_BY_USER_INPUT: u32 = 0xFFFF_FFFF;

    const K_CG_KEYBOARD_EVENT_AUTOREPEAT: u32 = 8;
    const K_CG_KEYBOARD_EVENT_KEYCODE: u32 = 9;
    const K_CG_EVENT_FLAG_MASK_SHIFT: u64 = 0x0002_0000;
    const K_CG_EVENT_FLAG_MASK_CONTROL: u64 = 0x0004_0000;
    const K_CG_EVENT_FLAG_MASK_ALTERNATE: u64 = 0x0008_0000;
    const K_CG_EVENT_FLAG_MASK_COMMAND: u64 = 0x0010_0000;

    type CGEventTapCallBack = unsafe extern "C" fn(
        proxy: CGEventTapProxy,
        event_type: u32,
        event: CGEventRef,
        user_info: *mut c_void,
    ) -> CGEventRef;

    #[link(name = "ApplicationServices", kind = "framework")]
    unsafe extern "C" {
        fn AXIsProcessTrusted() -> u8;
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    unsafe extern "C" {
        fn CGEventTapCreate(
            tap: u32,
            place: u32,
            options: u32,
            events_of_interest: u64,
            callback: CGEventTapCallBack,
            user_info: *mut c_void,
        ) -> CFMachPortRef;
        fn CGEventTapEnable(tap: CFMachPortRef, enable: bool);
        fn CGEventGetFlags(event: CGEventRef) -> u64;
        fn CGEventGetIntegerValueField(event: CGEventRef, field: u32) -> i64;
        fn CGEventKeyboardGetUnicodeString(
            event: CGEventRef,
            max_string_length: usize,
            actual_string_length: *mut usize,
            unicode_string: *mut u16,
        );
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFRunLoopCommonModes: CFStringRef;
        fn CFRetain(cf: *const c_void) -> *const c_void;
        fn CFRelease(cf: *const c_void);
        fn CFMachPortInvalidate(port: CFMachPortRef);
        fn CFMachPortCreateRunLoopSource(
            allocator: *const c_void,
            port: CFMachPortRef,
            order: isize,
        ) -> CFRunLoopSourceRef;
        fn CFRunLoopGetCurrent() -> CFRunLoopRef;
        fn CFRunLoopAddSource(rl: CFRunLoopRef, source: CFRunLoopSourceRef, mode: CFStringRef);
        fn CFRunLoopRemoveSource(rl: CFRunLoopRef, source: CFRunLoopSourceRef, mode: CFStringRef);
        fn CFRunLoopRun();
        fn CFRunLoopStop(rl: CFRunLoopRef);
    }

    struct TapContext {
        state: Arc<EventTapState>,
        port: std::sync::atomic::AtomicPtr<c_void>,
    }

    pub fn stop_run_loop(run_loop_slot: &Mutex<usize>) {
        let guard = run_loop_slot.lock();
        if *guard != 0 {
            unsafe { CFRunLoopStop(*guard as CFRunLoopRef) };
        }
    }

    unsafe extern "C" fn tap_callback(
        _proxy: CGEventTapProxy,
        event_type: u32,
        event: CGEventRef,
        user_info: *mut c_void,
    ) -> CGEventRef {
        if user_info.is_null() {
            return event;
        }
        let ctx = unsafe { &*(user_info as *const TapContext) };

        // Re-enable automatically if macOS disabled the tap on timeout or user input
        if event_type == K_CG_EVENT_TAP_DISABLED_BY_TIMEOUT
            || event_type == K_CG_EVENT_TAP_DISABLED_BY_USER_INPUT
        {
            let port = ctx.port.load(Ordering::Relaxed);
            if !port.is_null() {
                unsafe { CGEventTapEnable(port, true) };
            }
            return event;
        }

        // Any mouse click resets the 16-byte sliding abbreviation buffer
        if event_type == K_CG_EVENT_LEFT_MOUSE_DOWN || event_type == K_CG_EVENT_RIGHT_MOUSE_DOWN {
            ctx.state.abbrev_buf.lock().clear();
            return event;
        }

        if event_type != K_CG_EVENT_KEY_DOWN {
            return event;
        }

        let keycode = unsafe { CGEventGetIntegerValueField(event, K_CG_KEYBOARD_EVENT_KEYCODE) } as u16;
        let flags = unsafe { CGEventGetFlags(event) };
        let has_cmd = (flags & K_CG_EVENT_FLAG_MASK_COMMAND) != 0;
        let has_opt = (flags & K_CG_EVENT_FLAG_MASK_ALTERNATE) != 0;
        let has_ctrl = (flags & K_CG_EVENT_FLAG_MASK_CONTROL) != 0;
        let has_shift = (flags & K_CG_EVENT_FLAG_MASK_SHIFT) != 0;

        // 1. Primary highest-priority global hotkey interception:
        //    Consumes the event at HID/Session head before Carbon or the frontmost app (e.g. Chrome)
        //    can swallow it. Carbon RegisterEventHotKey stays registered as Secure Input / no-AX fallback.
        let hk = *ctx.state.hotkey.read();
        if keycode == hk.keycode
            && has_cmd == hk.command
            && has_opt == hk.option
            && has_ctrl == hk.control
            && has_shift == hk.shift
        {
            let is_repeat =
                unsafe { CGEventGetIntegerValueField(event, K_CG_KEYBOARD_EVENT_AUTOREPEAT) } != 0;
            if is_repeat {
                return ptr::null_mut();
            }
            if ctx.state.try_claim_hotkey_trigger() {
                let was_visible = ctx.state.panel_visible.load(Ordering::SeqCst);
                if !was_visible {
                    ctx.state.prebuffer.lock().arm(Duration::from_millis(120));
                }
                ctx.state.abbrev_buf.lock().clear();
                let cb = Arc::clone(&ctx.state.on_toggle_hotkey);
                std::thread::spawn(move || cb());
            }
            return ptr::null_mut();
        }

        // Extract typed Unicode character
        let mut buf = [0u16; 4];
        let mut len = 0usize;
        unsafe {
            CGEventKeyboardGetUnicodeString(event, buf.len(), &mut len, buf.as_mut_ptr());
        }
        let typed_char = if len == 1 {
            char::from_u32(buf[0] as u32)
        } else {
            None
        };

        // 2. If ring pre-buffer is armed during panel wake, intercept printable chars
        if !has_cmd && !has_ctrl && !has_opt {
            if let Some(ch) = typed_char
                && !ch.is_control()
            {
                let mut pre = ctx.state.prebuffer.lock();
                if pre.push(ch) {
                    return ptr::null_mut();
                }
            }
        }

        // 3. While panel is hidden, run 16-byte sliding snippet abbreviation detector
        if !ctx.state.panel_visible.load(Ordering::Relaxed) {
            if has_cmd || has_ctrl || has_opt || matches!(keycode, 0x7B..=0x7E | 0x24 | 0x35 | 0x30) {
                ctx.state.abbrev_buf.lock().clear();
            } else if keycode == 0x33 {
                ctx.state.abbrev_buf.lock().backspace();
            } else if let Some(ch) = typed_char {
                let mut abbrev = ctx.state.abbrev_buf.lock();
                abbrev.push_char(ch);
                let keywords = ctx.state.snippet_keywords.read();
                if let Some(matched) = abbrev.match_suffix(&keywords).map(str::to_string) {
                    abbrev.clear();
                    drop(abbrev);
                    drop(keywords);
                    let cb = Arc::clone(&ctx.state.on_snippet_trigger);
                    std::thread::spawn(move || cb(matched));
                }
            }
        }

        event
    }

    fn sleep_interruptible(stop: &AtomicBool, total: Duration) {
        let step = Duration::from_millis(200);
        let mut elapsed = Duration::ZERO;
        while elapsed < total && !stop.load(Ordering::SeqCst) {
            let chunk = (total - elapsed).min(step);
            std::thread::sleep(chunk);
            elapsed += chunk;
        }
    }

    pub fn run_event_tap_loop(
        state: Arc<EventTapState>,
        stop: Arc<AtomicBool>,
        run_loop_slot: Arc<Mutex<usize>>,
    ) {
        let mask: u64 = (1u64 << K_CG_EVENT_KEY_DOWN)
            | (1u64 << K_CG_EVENT_LEFT_MOUSE_DOWN)
            | (1u64 << K_CG_EVENT_RIGHT_MOUSE_DOWN);

        let mut logged_untrusted = false;
        let mut logged_create_failed = false;

        while !stop.load(Ordering::SeqCst) {
            // Check AXIsProcessTrusted() without prompting before calling CGEventTapCreate
            // so retrying while awaiting Accessibility permission never spams TCC dialogs.
            if unsafe { AXIsProcessTrusted() } == 0 {
                if !logged_untrusted {
                    tracing::warn!(
                        "Accessibility permission not granted yet — using Carbon hotkey fallback and waiting to attach high-priority CGEventTap"
                    );
                    logged_untrusted = true;
                }
                sleep_interruptible(&stop, Duration::from_secs(2));
                continue;
            }
            logged_untrusted = false;

            let ctx = Box::into_raw(Box::new(TapContext {
                state: Arc::clone(&state),
                port: std::sync::atomic::AtomicPtr::new(ptr::null_mut()),
            }));

            // Prefer kCGHIDEventTap (highest user-space priority) and fall back to kCGSessionEventTap.
            let mut tap_name = "kCGHIDEventTap";
            let mut port = unsafe {
                CGEventTapCreate(
                    K_CG_HID_EVENT_TAP,
                    K_CG_HEAD_INSERT_EVENT_TAP,
                    K_CG_EVENT_TAP_OPTION_DEFAULT,
                    mask,
                    tap_callback,
                    ctx as *mut c_void,
                )
            };
            if port.is_null() {
                tap_name = "kCGSessionEventTap";
                port = unsafe {
                    CGEventTapCreate(
                        K_CG_SESSION_EVENT_TAP,
                        K_CG_HEAD_INSERT_EVENT_TAP,
                        K_CG_EVENT_TAP_OPTION_DEFAULT,
                        mask,
                        tap_callback,
                        ctx as *mut c_void,
                    )
                };
            }

            if port.is_null() {
                if !logged_create_failed {
                    tracing::warn!(
                        "CGEventTapCreate returned null despite Accessibility trust — retrying in background"
                    );
                    logged_create_failed = true;
                }
                unsafe {
                    drop(Box::from_raw(ctx));
                }
                sleep_interruptible(&stop, Duration::from_secs(2));
                continue;
            }
            logged_create_failed = false;

            unsafe {
                (*ctx).port.store(port, Ordering::SeqCst);
                let source = CFMachPortCreateRunLoopSource(ptr::null(), port, 0);
                let run_loop = CFRunLoopGetCurrent();
                CFRunLoopAddSource(run_loop, source, kCFRunLoopCommonModes);
                CGEventTapEnable(port, true);

                {
                    let mut guard = run_loop_slot.lock();
                    CFRetain(run_loop as *const c_void);
                    *guard = run_loop as usize;
                }
                state.tap_active.store(true, Ordering::SeqCst);
                tracing::info!("Attached macOS CGEventTap ({tap_name}) at head priority");

                if !stop.load(Ordering::SeqCst) {
                    CFRunLoopRun();
                }

                state.tap_active.store(false, Ordering::SeqCst);
                {
                    let mut guard = run_loop_slot.lock();
                    if *guard != 0 {
                        CFRelease(*guard as *const c_void);
                        *guard = 0;
                    }
                }
                CGEventTapEnable(port, false);
                CFRunLoopRemoveSource(run_loop, source, kCFRunLoopCommonModes);
                CFMachPortInvalidate(port);
                CFRelease(source as *const c_void);
                CFRelease(port as *const c_void);
                drop(Box::from_raw(ctx));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sliding_abbrev_and_prebuffer_behave_deterministically() {
        let mut abbrev = SlidingAbbrevBuffer::default();
        for ch in "hello ;date".chars() {
            abbrev.push_char(ch);
        }
        let kws = vec![";date".to_string(), ";now".to_string()];
        assert_eq!(abbrev.match_suffix(&kws), Some(";date"));
        abbrev.clear();
        assert_eq!(abbrev.match_suffix(&kws), None);

        let mut pre = WakePreBuffer::default();
        pre.arm(Duration::from_secs(1));
        assert!(pre.push('t'));
        assert!(pre.push('r'));
        assert_eq!(pre.drain_and_disarm(), "tr");
        assert!(!pre.push('x'));
    }

    #[test]
    fn hotkey_dedup_suppresses_dual_layer_double_fire_but_allows_subsequent_toggle() {
        let state = EventTapState {
            hotkey: RwLock::new(HotkeySpec::parse("Command+Space")),
            tap_active: AtomicBool::new(true),
            panel_visible: AtomicBool::new(false),
            last_hotkey_trigger: Mutex::new(None),
            prebuffer: Mutex::new(WakePreBuffer::default()),
            abbrev_buf: Mutex::new(SlidingAbbrevBuffer::default()),
            snippet_keywords: RwLock::new(Vec::new()),
            on_toggle_hotkey: Arc::new(|| {}),
            on_snippet_trigger: Arc::new(|_| {}),
        };

        let t0 = Instant::now();
        assert!(state.try_claim_hotkey_trigger_at(t0, HOTKEY_DEDUP_WINDOW));
        // Duplicate delivery from Carbon right after CGEventTap is suppressed
        assert!(!state.try_claim_hotkey_trigger_at(
            t0 + Duration::from_millis(15),
            HOTKEY_DEDUP_WINDOW
        ));
        // Subsequent human toggle after dedup window succeeds
        assert!(state.try_claim_hotkey_trigger_at(
            t0 + HOTKEY_DEDUP_WINDOW + Duration::from_millis(1),
            HOTKEY_DEDUP_WINDOW
        ));
    }
}
