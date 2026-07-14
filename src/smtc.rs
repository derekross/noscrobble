//! Windows now-playing source via SMTC (System Media Transport Controls).
//!
//! Mirrors the MPRIS model: poll every 2 seconds and emit a [`Snapshot`] only
//! when the state changes. SMTC's async WinRT calls block and need a COM
//! apartment, so the poll runs on a dedicated thread (initialised MTA) and its
//! readings are bridged back to the iced subscription over a channel.

use std::time::Duration;

use cosmic::iced::Subscription;
use cosmic::iced::futures::{SinkExt, Stream};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as MediaSession,
    GlobalSystemMediaTransportControlsSessionManager as SessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as PlaybackStatus,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

use crate::track::{Snapshot, Track};

const POLL_INTERVAL: Duration = Duration::from_secs(2);

/// SMTC timeline lengths below this floor are treated as noise (often zero or
/// nonsense for browser sources) rather than a real track length.
/// See OPEN-QUESTIONS.md (Q-length-threshold).
const MIN_TRUSTWORTHY_LEN: Duration = Duration::from_secs(5);

/// Iced subscription emitting a [`Snapshot`] whenever the state changes.
pub fn subscription() -> Subscription<Snapshot> {
    Subscription::run(stream)
}

fn stream() -> impl Stream<Item = Snapshot> {
    cosmic::iced::stream::channel(
        8,
        |mut tx: cosmic::iced::futures::channel::mpsc::Sender<Snapshot>| async move {
            let (async_tx, mut async_rx) = tokio::sync::mpsc::channel::<Snapshot>(8);

            std::thread::spawn(move || {
                // SAFETY: FFI. Initialise this thread's COM apartment (MTA) so
                // the WinRT session-manager activation and async `.get()` calls
                // work. Ignoring the HRESULT is fine: a fresh thread succeeds,
                // and an already-initialised one is harmless.
                unsafe {
                    let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                }

                let manager = match SessionManager::RequestAsync().and_then(|op| op.join()) {
                    Ok(manager) => manager,
                    Err(err) => {
                        tracing::error!(%err, "SMTC session manager unavailable");
                        return;
                    }
                };

                let mut last: Option<Snapshot> = None;
                loop {
                    let snapshot = poll(&manager).unwrap_or_else(|err| {
                        tracing::warn!(%err, "SMTC poll failed");
                        Snapshot { players: Vec::new(), tracks: Vec::new() }
                    });

                    if last.as_ref() != Some(&snapshot) {
                        tracing::debug!(?snapshot, "smtc state changed");
                        last = Some(snapshot.clone());
                        if async_tx.blocking_send(snapshot).is_err() {
                            return;
                        }
                    }

                    std::thread::sleep(POLL_INTERVAL);
                }
            });

            while let Some(snapshot) = async_rx.recv().await {
                if tx.send(snapshot).await.is_err() {
                    return;
                }
            }
        },
    )
}

fn poll(manager: &SessionManager) -> windows::core::Result<Snapshot> {
    let sessions = manager.GetSessions()?;
    let mut players = Vec::new();
    let mut tracks: Vec<Track> = Vec::new();

    for i in 0..sessions.Size()? {
        let session = sessions.GetAt(i)?;
        let player = friendly_name(&session.SourceAppUserModelId()?.to_string());
        players.push(player.clone());

        let status = session.GetPlaybackInfo()?.PlaybackStatus()?;
        // Stopped/closed apps have nothing to report.
        if status == PlaybackStatus::Closed || status == PlaybackStatus::Stopped {
            continue;
        }

        let props = session.TryGetMediaPropertiesAsync()?.join()?;
        let title = props.Title().unwrap_or_default().to_string();
        let artist = props.Artist().unwrap_or_default().to_string();
        if title.is_empty() && artist.is_empty() {
            continue;
        }
        let album = props
            .AlbumTitle()
            .map(|h| h.to_string())
            .ok()
            .filter(|s| !s.is_empty());

        tracks.push(Track {
            player,
            artist,
            title,
            album,
            length: track_length(&session),
            playing: status == PlaybackStatus::Playing,
        });
    }

    players.sort();
    players.dedup();
    // Playing tracks first so "first match" picks an active player.
    tracks.sort_by_key(|t| !t.playing);

    Ok(Snapshot { players, tracks })
}

/// Track length from the SMTC timeline, used only when trustworthy.
fn track_length(session: &MediaSession) -> Option<Duration> {
    let timeline = session.GetTimelineProperties().ok()?;
    let start = timeline.StartTime().ok()?.Duration;
    let end = timeline.EndTime().ok()?.Duration;
    let ticks = end - start;
    if ticks <= 0 {
        return None;
    }
    // A WinRT TimeSpan is measured in 100-nanosecond ticks.
    let length = Duration::from_nanos(ticks as u64 * 100);
    (length >= MIN_TRUSTWORTHY_LEN).then_some(length)
}

/// Friendly player label from an SMTC app id, with the raw id as fallback.
/// Seeded from common apps; see OPEN-QUESTIONS.md (Q-player-name-table).
fn friendly_name(aumid: &str) -> String {
    // Packaged Spotify's id carries a per-install suffix.
    if aumid.starts_with("SpotifyAB.SpotifyMusic") {
        return "Spotify".to_owned();
    }
    match aumid {
        "Spotify.exe" => "Spotify",
        "chrome.exe" => "Google Chrome",
        "msedge.exe" => "Microsoft Edge",
        "firefox.exe" => "Firefox",
        "com.apple.Music" => "Apple Music",
        _ => return aumid.to_owned(),
    }
    .to_owned()
}
