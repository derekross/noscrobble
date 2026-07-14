//! The now-playing `Source` seam. One implementation per platform emits the
//! shared [`crate::track::Snapshot`]; the app logic never depends on which one
//! is active. MPRIS on Linux; SMTC on Windows (not yet implemented).

use cosmic::iced::Subscription;

use crate::track::Snapshot;

/// Subscription emitting a [`Snapshot`] whenever the now-playing state changes.
pub fn subscription() -> Subscription<Snapshot> {
    #[cfg(target_os = "linux")]
    {
        crate::mpris::subscription()
    }
    #[cfg(target_os = "windows")]
    {
        crate::smtc::subscription()
    }
    #[cfg(not(any(target_os = "linux", target_os = "windows")))]
    {
        Subscription::none()
    }
}
