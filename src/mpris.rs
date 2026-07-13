//! Watches MPRIS players on the session bus and reports what is playing.
//!
//! Polls every 2 seconds instead of wiring PropertiesChanged per player:
//! players (browser tabs especially) come and go, and a poll of one or two
//! bus names is negligible traffic. Events are only emitted on change.

use std::collections::HashMap;
use std::time::Duration;

use cosmic::iced::Subscription;
use cosmic::iced::futures::{SinkExt, Stream};
use zbus::zvariant::OwnedValue;

const MPRIS_PREFIX: &str = "org.mpris.MediaPlayer2.";
const POLL_INTERVAL: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    /// Player identifier: bus name without the MPRIS prefix,
    /// e.g. `chromium.instance1314071`.
    pub player: String,
    pub artist: String,
    pub title: String,
    pub album: Option<String>,
    /// Track length, when the player reports it.
    pub length: Option<Duration>,
    pub playing: bool,
}

impl Track {
    pub fn display(&self) -> String {
        if self.artist.is_empty() {
            self.title.clone()
        } else {
            format!("{} - {}", self.artist, self.title)
        }
    }

    /// Key identifying "the same song" across polls.
    pub fn key(&self) -> String {
        format!("{}\u{1f}{}", self.artist, self.title)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    /// All MPRIS players currently on the bus (for the filter dropdown).
    pub players: Vec<String>,
    /// Current track of every player that has one (playing or paused).
    pub tracks: Vec<Track>,
}

/// Iced subscription emitting a [`Snapshot`] whenever the state changes.
pub fn subscription() -> Subscription<Snapshot> {
    Subscription::run(stream)
}

fn stream() -> impl Stream<Item = Snapshot> {
    cosmic::iced::stream::channel(
        8,
        |mut tx: cosmic::iced::futures::channel::mpsc::Sender<Snapshot>| async move {
        let mut last: Option<Snapshot> = None;

        let conn = loop {
            match zbus::Connection::session().await {
                Ok(conn) => break conn,
                Err(err) => {
                    tracing::error!(%err, "cannot connect to session bus; retrying");
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
            }
        };

        loop {
            let snapshot = poll(&conn).await.unwrap_or_else(|err| {
                tracing::warn!(%err, "mpris poll failed");
                Snapshot { players: Vec::new(), tracks: Vec::new() }
            });

            if last.as_ref() != Some(&snapshot) {
                tracing::debug!(?snapshot, "mpris state changed");
                last = Some(snapshot.clone());
                if tx.send(snapshot).await.is_err() {
                    return;
                }
            }

            tokio::time::sleep(POLL_INTERVAL).await;
        }
    },
    )
}

async fn poll(conn: &zbus::Connection) -> zbus::Result<Snapshot> {
    let dbus = zbus::fdo::DBusProxy::new(conn).await?;
    let names: Vec<String> = dbus
        .list_names()
        .await?
        .into_iter()
        .map(|n| n.to_string())
        .filter(|n| {
            // playerctld mirrors other players; including it would duplicate.
            n.starts_with(MPRIS_PREFIX) && !n.contains("playerctld")
        })
        .collect();

    let mut players = Vec::new();
    let mut tracks: Vec<Track> = Vec::new();

    for name in &names {
        let player = name.trim_start_matches(MPRIS_PREFIX).to_owned();
        players.push(player.clone());

        match read_player(conn, name, player).await {
            Ok(Some(track)) => tracks.push(track),
            Ok(None) => {}
            Err(err) => tracing::debug!(%name, %err, "failed to read player"),
        }
    }

    players.sort();
    // Playing tracks first so "first match" picks an active player.
    tracks.sort_by_key(|t| !t.playing);

    Ok(Snapshot { players, tracks })
}

async fn read_player(
    conn: &zbus::Connection,
    bus_name: &str,
    player: String,
) -> zbus::Result<Option<Track>> {
    let proxy: zbus::Proxy = zbus::proxy::Builder::new(conn)
        .destination(bus_name.to_owned())?
        .path("/org/mpris/MediaPlayer2")?
        .interface("org.mpris.MediaPlayer2.Player")?
        .cache_properties(zbus::proxy::CacheProperties::No)
        .build()
        .await?;

    let status: String = proxy.get_property("PlaybackStatus").await?;
    if status == "Stopped" {
        return Ok(None);
    }

    let meta: HashMap<String, OwnedValue> = proxy.get_property("Metadata").await?;

    let title = string_value(meta.get("xesam:title")).unwrap_or_default();
    let artist = meta
        .get("xesam:artist")
        .and_then(|v| {
            Vec::<String>::try_from(v.try_clone().ok()?)
                .ok()
                .map(|artists| artists.join(", "))
                .or_else(|| string_value(Some(v)))
        })
        .unwrap_or_default();

    if title.is_empty() && artist.is_empty() {
        return Ok(None);
    }

    let length = meta.get("mpris:length").and_then(|v| {
        let micros = i64::try_from(v.try_clone().ok()?)
            .ok()
            .or_else(|| u64::try_from(v.try_clone().ok()?).ok().map(|u| u as i64))?;
        (micros > 0).then(|| Duration::from_micros(micros as u64))
    });

    Ok(Some(Track {
        player,
        artist,
        title,
        album: string_value(meta.get("xesam:album")).filter(|s| !s.is_empty()),
        length,
        playing: status == "Playing",
    }))
}

fn string_value(value: Option<&OwnedValue>) -> Option<String> {
    String::try_from(value?.try_clone().ok()?).ok()
}
