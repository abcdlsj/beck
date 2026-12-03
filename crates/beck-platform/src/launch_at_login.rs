//! macOS native Launch at Login management via `SMAppService.mainApp` (macOS 13.0+).

use anyhow::Result;

/// Current registration state reported by macOS `SMAppService.mainApp`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LaunchAtLoginStatus {
    /// Registered and enabled to launch at login.
    Enabled,
    /// Registered, but awaiting user approval in System Settings -> General -> Login Items.
    RequiresApproval,
    /// Not registered for launch at login.
    Disabled,
    /// Current binary is not inside a registrable macOS `.app` bundle (or unsupported platform).
    Unavailable,
}

impl LaunchAtLoginStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Enabled => "enabled",
            Self::RequiresApproval => "requires_approval",
            Self::Disabled => "disabled",
            Self::Unavailable => "unavailable",
        }
    }

    pub fn is_enabled(self) -> bool {
        matches!(self, Self::Enabled)
    }
}

#[cfg(target_os = "macos")]
mod mac {
    use super::LaunchAtLoginStatus;
    use anyhow::{Result, anyhow};
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    use objc2_foundation::NSError;
    use std::process::Command;

    #[link(name = "ServiceManagement", kind = "framework")]
    unsafe extern "C" {}

    fn main_app_service() -> Option<*mut AnyObject> {
        let cls = class!(SMAppService);
        let service: *mut AnyObject = unsafe { msg_send![cls, mainAppService] };
        if service.is_null() {
            None
        } else {
            Some(service)
        }
    }

    fn status_from_raw(raw: isize) -> LaunchAtLoginStatus {
        match raw {
            1 => LaunchAtLoginStatus::Enabled,
            2 => LaunchAtLoginStatus::RequiresApproval,
            3 => LaunchAtLoginStatus::Unavailable,
            _ => LaunchAtLoginStatus::Disabled,
        }
    }

    pub fn current_status() -> LaunchAtLoginStatus {
        let Some(service) = main_app_service() else {
            return LaunchAtLoginStatus::Unavailable;
        };
        let raw: isize = unsafe { msg_send![service, status] };
        status_from_raw(raw)
    }

    pub fn set_enabled(enabled: bool) -> Result<LaunchAtLoginStatus> {
        let Some(service) = main_app_service() else {
            return Err(anyhow!(
                "SMAppService is unavailable on this macOS version"
            ));
        };

        let before = current_status();
        if enabled && before == LaunchAtLoginStatus::Enabled {
            return Ok(before);
        }
        if !enabled && matches!(before, LaunchAtLoginStatus::Disabled | LaunchAtLoginStatus::Unavailable) {
            return Ok(before);
        }

        let mut err: *mut NSError = std::ptr::null_mut();
        let ok: bool = unsafe {
            if enabled {
                msg_send![service, registerAndReturnError: &mut err]
            } else {
                msg_send![service, unregisterAndReturnError: &mut err]
            }
        };

        let after = current_status();
        if ok {
            return Ok(after);
        }

        if enabled && after == LaunchAtLoginStatus::RequiresApproval {
            return Ok(after);
        }

        let msg = if !err.is_null() {
            unsafe { (*err).localizedDescription().to_string() }
        } else {
            "unknown ServiceManagement error".to_string()
        };

        Err(anyhow!(
            "Failed to {} Launch at Login: {}",
            if enabled { "enable" } else { "disable" },
            msg
        ))
    }

    pub fn open_login_items_settings() -> Result<()> {
        let cls = class!(SMAppService);
        let responds: bool =
            unsafe { msg_send![cls, respondsToSelector: objc2::sel!(openSystemSettingsLoginItems)] };
        if responds {
            let _: () = unsafe { msg_send![cls, openSystemSettingsLoginItems] };
            return Ok(());
        }
        Command::new("open")
            .arg("x-apple.systempreferences:com.apple.LoginItems-Settings.extension")
            .spawn()?;
        Ok(())
    }
}

/// Returns the current system Launch at Login status for Beck.
pub fn status() -> LaunchAtLoginStatus {
    #[cfg(target_os = "macos")]
    {
        mac::current_status()
    }
    #[cfg(not(target_os = "macos"))]
    {
        LaunchAtLoginStatus::Unavailable
    }
}

/// Registers or unregisters Beck as a macOS Login Item and returns the updated status.
pub fn set_enabled(enabled: bool) -> Result<LaunchAtLoginStatus> {
    #[cfg(target_os = "macos")]
    {
        mac::set_enabled(enabled)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = enabled;
        Ok(LaunchAtLoginStatus::Unavailable)
    }
}

/// Opens macOS System Settings -> General -> Login Items.
pub fn open_login_items_settings() -> Result<()> {
    #[cfg(target_os = "macos")]
    {
        mac::open_login_items_settings()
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
    fn status_query_does_not_panic() {
        let st = status();
        assert!(matches!(
            st,
            LaunchAtLoginStatus::Enabled
                | LaunchAtLoginStatus::RequiresApproval
                | LaunchAtLoginStatus::Disabled
                | LaunchAtLoginStatus::Unavailable
        ));
    }

    #[test]
    fn status_string_mapping_is_stable() {
        assert_eq!(LaunchAtLoginStatus::Enabled.as_str(), "enabled");
        assert_eq!(
            LaunchAtLoginStatus::RequiresApproval.as_str(),
            "requires_approval"
        );
        assert_eq!(LaunchAtLoginStatus::Disabled.as_str(), "disabled");
        assert_eq!(LaunchAtLoginStatus::Unavailable.as_str(), "unavailable");
    }
}
