use anyhow::{Result, anyhow};
use beck_core::platform_api::{SystemAction, SystemActionOutcome};
use std::path::PathBuf;
use std::process::Command;

/// Executes built-in macOS system commands using native frameworks and OS utilities.
#[cfg(target_os = "macos")]
pub fn execute_system_action(action: SystemAction) -> Result<SystemActionOutcome> {
    match action {
        SystemAction::EmptyTrash => empty_trash(),
        SystemAction::OpenTrash => open_trash(),
        SystemAction::ToggleHiddenFiles => toggle_finder_bool(
            "AppleShowAllFiles",
            false,
            "Hidden files: Shown",
            "Hidden files: Hidden",
        ),
        SystemAction::EjectAllDisks => eject_all_disks(),
        SystemAction::RelaunchFinder => relaunch_finder(),
        SystemAction::LockScreen => lock_screen(),
        SystemAction::Sleep => run_pmset("sleepnow", "Mac going to sleep"),
        SystemAction::SleepDisplays => run_pmset("displaysleepnow", "Displays sleeping"),
        SystemAction::StartScreenSaver => start_screen_saver(),
        SystemAction::Restart => {
            run_osascript(&[r#"tell application "System Events" to restart"#])?;
            Ok(SystemActionOutcome {
                feedback: "Restarting Mac…".into(),
                hide_panel: true,
            })
        }
        SystemAction::ShutDown => {
            run_osascript(&[r#"tell application "System Events" to shut down"#])?;
            Ok(SystemActionOutcome {
                feedback: "Shutting down Mac…".into(),
                hide_panel: true,
            })
        }
        SystemAction::LogOut => {
            run_osascript(&[r#"tell application "System Events" to log out"#])?;
            Ok(SystemActionOutcome {
                feedback: "Logging out…".into(),
                hide_panel: true,
            })
        }
        SystemAction::ToggleAppearance => toggle_appearance(),
        SystemAction::ToggleMute => toggle_mute(),
        SystemAction::ToggleDesktopIcons => toggle_finder_bool(
            "CreateDesktop",
            true,
            "Desktop icons: Shown",
            "Desktop icons: Hidden",
        ),
        SystemAction::ToggleDockAutoHide => toggle_dock_autohide(),
    }
}

#[cfg(not(target_os = "macos"))]
pub fn execute_system_action(_action: SystemAction) -> Result<SystemActionOutcome> {
    Err(anyhow!("System commands are only supported on macOS"))
}

#[cfg(target_os = "macos")]
fn empty_trash() -> Result<SystemActionOutcome> {
    let out = run_osascript(&[
        r#"tell application "Finder""#,
        r#"set itemCount to count of items of trash"#,
        r#"if itemCount is 0 then return "0""#,
        r#"empty trash"#,
        r#"return itemCount as text"#,
        r#"end tell"#,
    ])?;
    let count = out.trim().parse::<usize>().unwrap_or(0);
    let feedback = if count == 0 {
        "Trash is already empty".to_string()
    } else if count == 1 {
        "Emptied Trash (1 item)".to_string()
    } else {
        format!("Emptied Trash ({count} items)")
    };
    Ok(SystemActionOutcome {
        feedback,
        hide_panel: false,
    })
}

#[cfg(target_os = "macos")]
fn open_trash() -> Result<SystemActionOutcome> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| anyhow!("HOME directory not found"))?;
    let trash_dir = home.join(".Trash");
    if !crate::mac_launch::launch_path(&trash_dir) {
        Command::new("open").arg(&trash_dir).spawn()?;
    }
    Ok(SystemActionOutcome {
        feedback: "Opened Trash".into(),
        hide_panel: true,
    })
}

#[cfg(target_os = "macos")]
fn eject_all_disks() -> Result<SystemActionOutcome> {
    let out = run_osascript(&[
        r#"tell application "Finder""#,
        r#"set ejectableDisks to (every disk whose ejectable is true)"#,
        r#"set diskCount to count of ejectableDisks"#,
        r#"if diskCount is 0 then return "0""#,
        r#"eject ejectableDisks"#,
        r#"return diskCount as text"#,
        r#"end tell"#,
    ])?;
    let count = out.trim().parse::<usize>().unwrap_or(0);
    let feedback = if count == 0 {
        "No ejectable disks found".to_string()
    } else if count == 1 {
        "Ejected 1 disk".to_string()
    } else {
        format!("Ejected {count} disks")
    };
    Ok(SystemActionOutcome {
        feedback,
        hide_panel: false,
    })
}

#[cfg(target_os = "macos")]
fn relaunch_finder() -> Result<SystemActionOutcome> {
    let status = Command::new("killall").arg("Finder").status()?;
    if !status.success() {
        let _ = Command::new("open").arg("-a").arg("Finder").spawn();
    }
    Ok(SystemActionOutcome {
        feedback: "Finder relaunched".into(),
        hide_panel: true,
    })
}

#[cfg(target_os = "macos")]
fn lock_screen() -> Result<SystemActionOutcome> {
    if lock_screen_immediate_private_api() {
        return Ok(SystemActionOutcome {
            feedback: "Screen locked".into(),
            hide_panel: true,
        });
    }
    // Fallback if Apple changes private symbol layout in a future macOS release
    run_osascript(&[
        r#"tell application "System Events" to keystroke "q" using {command down, control down}"#,
    ])?;
    Ok(SystemActionOutcome {
        feedback: "Screen locked".into(),
        hide_panel: true,
    })
}

#[cfg(target_os = "macos")]
fn lock_screen_immediate_private_api() -> bool {
    use std::ffi::CString;

    let Ok(path) = CString::new("/System/Library/PrivateFrameworks/login.framework/Versions/A/login")
    else {
        return false;
    };
    let Ok(sym_name) = CString::new("SACLockScreenImmediate") else {
        return false;
    };

    // SAFETY: `SACLockScreenImmediate` is a zero-argument C function exported by macOS login.framework.
    unsafe {
        let handle = libc::dlopen(path.as_ptr(), libc::RTLD_LAZY);
        if handle.is_null() {
            return false;
        }
        let sym = libc::dlsym(handle, sym_name.as_ptr());
        if sym.is_null() {
            libc::dlclose(handle);
            return false;
        }
        let func: extern "C" fn() = std::mem::transmute(sym);
        func();
        libc::dlclose(handle);
        true
    }
}

#[cfg(target_os = "macos")]
fn run_pmset(arg: &str, ok_msg: &str) -> Result<SystemActionOutcome> {
    let output = Command::new("/usr/bin/pmset").arg(arg).output()?;
    if !output.status.success() {
        let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(anyhow!(
            "{}",
            if err.is_empty() {
                format!("pmset {arg} failed")
            } else {
                err
            }
        ));
    }
    Ok(SystemActionOutcome {
        feedback: ok_msg.into(),
        hide_panel: true,
    })
}

#[cfg(target_os = "macos")]
fn start_screen_saver() -> Result<SystemActionOutcome> {
    Command::new("open")
        .arg("-a")
        .arg("ScreenSaverEngine")
        .spawn()?;
    Ok(SystemActionOutcome {
        feedback: "Screen saver started".into(),
        hide_panel: true,
    })
}

#[cfg(target_os = "macos")]
fn toggle_appearance() -> Result<SystemActionOutcome> {
    let out = run_osascript(&[
        r#"tell application "System Events""#,
        r#"tell appearance preferences"#,
        r#"set dark mode to not dark mode"#,
        r#"return dark mode"#,
        r#"end tell"#,
        r#"end tell"#,
    ])?;
    let is_dark = parse_defaults_bool(&out).unwrap_or(false);
    Ok(SystemActionOutcome {
        feedback: if is_dark {
            "Appearance: Dark".into()
        } else {
            "Appearance: Light".into()
        },
        hide_panel: false,
    })
}

#[cfg(target_os = "macos")]
fn toggle_mute() -> Result<SystemActionOutcome> {
    let out = run_osascript(&[
        r#"set cur to output muted of (get volume settings)"#,
        r#"set volume output muted (not cur)"#,
        r#"return (not cur)"#,
    ])?;
    let is_muted = parse_defaults_bool(&out).unwrap_or(false);
    Ok(SystemActionOutcome {
        feedback: if is_muted {
            "Audio muted".into()
        } else {
            "Audio unmuted".into()
        },
        hide_panel: false,
    })
}

#[cfg(target_os = "macos")]
fn toggle_finder_bool(
    key: &str,
    default_value: bool,
    on_label: &str,
    off_label: &str,
) -> Result<SystemActionOutcome> {
    let current = read_defaults_bool("com.apple.finder", key).unwrap_or(default_value);
    let next = !current;
    write_defaults_bool("com.apple.finder", key, next)?;
    let _ = Command::new("killall").arg("Finder").status();
    Ok(SystemActionOutcome {
        feedback: if next { on_label } else { off_label }.into(),
        hide_panel: false,
    })
}

#[cfg(target_os = "macos")]
fn toggle_dock_autohide() -> Result<SystemActionOutcome> {
    // Prefer System Events for instant smooth toggle without restarting the Dock.
    if let Ok(out) = run_osascript(&[
        r#"tell application "System Events""#,
        r#"tell dock preferences"#,
        r#"set autohide to not autohide"#,
        r#"return autohide"#,
        r#"end tell"#,
        r#"end tell"#,
    ]) {
        let on = parse_defaults_bool(&out).unwrap_or(false);
        return Ok(SystemActionOutcome {
            feedback: if on {
                "Dock auto-hide: On".into()
            } else {
                "Dock auto-hide: Off".into()
            },
            hide_panel: false,
        });
    }

    // Fallback when Automation permission for System Events has not been granted.
    let current = read_defaults_bool("com.apple.dock", "autohide").unwrap_or(false);
    let next = !current;
    write_defaults_bool("com.apple.dock", "autohide", next)?;
    let _ = Command::new("killall").arg("Dock").status();
    Ok(SystemActionOutcome {
        feedback: if next {
            "Dock auto-hide: On".into()
        } else {
            "Dock auto-hide: Off".into()
        },
        hide_panel: false,
    })
}

#[cfg(target_os = "macos")]
fn read_defaults_bool(domain: &str, key: &str) -> Option<bool> {
    let out = Command::new("/usr/bin/defaults")
        .args(["read", domain, key])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    parse_defaults_bool(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(target_os = "macos")]
fn write_defaults_bool(domain: &str, key: &str, value: bool) -> Result<()> {
    let val_str = if value { "true" } else { "false" };
    let out = Command::new("/usr/bin/defaults")
        .args(["write", domain, key, "-bool", val_str])
        .output()?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(anyhow!(
            "{}",
            if err.is_empty() {
                format!("defaults write {domain} {key} failed")
            } else {
                err
            }
        ));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn run_osascript(lines: &[&str]) -> Result<String> {
    let mut cmd = Command::new("/usr/bin/osascript");
    for line in lines {
        cmd.arg("-e").arg(line);
    }
    let output = cmd.output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(anyhow!("{}", format_osascript_error(&stderr)));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

pub(crate) fn parse_defaults_bool(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" => Some(true),
        "0" | "false" | "no" => Some(false),
        _ => None,
    }
}

pub(crate) fn format_osascript_error(stderr: &str) -> String {
    if stderr.contains("-1743")
        || stderr.contains("Not authorized to send Apple events")
        || stderr.contains("not allowed assistive access")
    {
        return "Automation permission required (System Settings → Privacy & Security → Automation)"
            .into();
    }
    if stderr.contains("-128") || stderr.contains("User canceled") {
        return "Action cancelled".into();
    }
    if stderr.is_empty() {
        return "macOS system command failed".into();
    }
    stderr.lines().next().unwrap_or(stderr).trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_macos_defaults_and_applescript_booleans() {
        assert_eq!(parse_defaults_bool("1\n"), Some(true));
        assert_eq!(parse_defaults_bool("TRUE"), Some(true));
        assert_eq!(parse_defaults_bool("yes "), Some(true));
        assert_eq!(parse_defaults_bool("0"), Some(false));
        assert_eq!(parse_defaults_bool("false\n"), Some(false));
        assert_eq!(parse_defaults_bool("NO"), Some(false));
        assert_eq!(parse_defaults_bool("maybe"), None);
    }

    #[test]
    fn formats_osascript_automation_denied_cleanly() {
        let msg = format_osascript_error(
            "27:39: execution error: Not authorized to send Apple events to Finder. (-1743)",
        );
        assert!(msg.contains("Automation permission required"));
        assert_eq!(
            format_osascript_error("execution error: User canceled. (-128)"),
            "Action cancelled"
        );
    }
}
