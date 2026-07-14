//! Start-at-login seam.
//!
//! On Windows this registers the executable under the per-user `Run` key
//! (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`), which launches it at
//! login with no installer or administrator rights. Other platforms don't
//! support it here and the UI hides the toggle.

/// Flag the registered launch command carries so an auto-started instance
/// starts tray-only instead of popping the window (see the Windows shell).
/// Only the non-Linux shell reads it; the Linux applet has no autostart path.
#[cfg(not(target_os = "linux"))]
pub const AUTOSTART_FLAG: &str = "--autostart";

/// Current start-at-login state, or `None` where the feature is unsupported
/// (the caller then hides the toggle).
pub fn current() -> Option<bool> {
    imp::current()
}

/// Enable or disable start-at-login. Only called where [`current`] is `Some`.
pub fn set(enabled: bool) -> Result<(), String> {
    imp::set(enabled)
}

#[cfg(windows)]
mod imp {
    use winreg::RegKey;
    use winreg::enums::HKEY_CURRENT_USER;

    const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    const VALUE: &str = "noscrobble";

    pub fn current() -> Option<bool> {
        let run = RegKey::predef(HKEY_CURRENT_USER).open_subkey(RUN_KEY).ok()?;
        Some(run.get_value::<String, _>(VALUE).is_ok())
    }

    pub fn set(enabled: bool) -> Result<(), String> {
        let (run, _) = RegKey::predef(HKEY_CURRENT_USER)
            .create_subkey(RUN_KEY)
            .map_err(|e| e.to_string())?;
        if enabled {
            run.set_value(VALUE, &launch_command()?)
                .map_err(|e| e.to_string())
        } else {
            match run.delete_value(VALUE) {
                // Already absent counts as disabled.
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(e.to_string()),
            }
        }
    }

    /// `"C:\path\noscrobble.exe" --autostart`, quoted so a path with spaces
    /// survives the Run key. The flag makes the auto-started instance start
    /// tray-only.
    fn launch_command() -> Result<String, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        Ok(format!("\"{}\" {}", exe.display(), super::AUTOSTART_FLAG))
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn current() -> Option<bool> {
        None
    }

    pub fn set(_enabled: bool) -> Result<(), String> {
        Err("start-at-login is not supported on this platform".to_owned())
    }
}
