//! Platform-neutral now-playing types shared by every [`crate::source`]
//! implementation (MPRIS on Linux, SMTC on Windows) and by the publish logic.

use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Track {
    /// Player identifier. On Linux this is the MPRIS bus name without its
    /// prefix, e.g. `chromium.instance1314071`; on Windows it is the SMTC
    /// source's friendly-mapped app id.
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
    /// All players currently visible to the source (for the filter dropdown).
    pub players: Vec<String>,
    /// Current track of every player that has one (playing or paused).
    pub tracks: Vec<Track>,
}
