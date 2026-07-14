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
    #[cfg(not(target_os = "linux"))]
    {
        // TODO(smtc): Windows now-playing source. Until then, nothing plays.
        Subscription::none()
    }
}
