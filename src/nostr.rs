//! NIP-46 session management and NIP-38 status publishing.

use std::path::PathBuf;
use std::time::Duration;

use nostr_connect::client::NostrConnect;
use nostr_sdk::prelude::*;
use serde::{Deserialize, Serialize};

use crate::track::Track;

/// NIP-38 user status kind.
const STATUS_KIND: Kind = Kind::Custom(30315);

/// Timeout for signer requests once a session is established. Signing may
/// require manual approval on the phone, so leave room for that.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);

/// How long we wait for the phone to scan the QR code and connect.
pub const QR_WAIT_TIMEOUT: Duration = Duration::from_secs(300);

/// Fallback status lifetime when the player does not report track length.
const FALLBACK_EXPIRY: Duration = Duration::from_secs(600);

/// Persisted NIP-46 session. On Unix the file is created with 0600
/// permissions; on Windows it relies on the per-user `%APPDATA%` location.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Session {
    /// Hex secret key of the *local client* keypair (not the user's key).
    pub client_secret: String,
    /// bunker:// URI of the remote signer, learned during the first connect.
    pub bunker_uri: String,
    /// Hex public key of the signed-in user.
    pub user_pubkey: String,
}

fn session_path() -> PathBuf {
    dirs::data_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("noscrobble")
        .join("session.json")
}

pub fn load_session() -> Option<Session> {
    let raw = std::fs::read_to_string(session_path()).ok()?;
    serde_json::from_str(&raw).ok()
}

pub fn save_session(session: &Session) -> std::io::Result<()> {
    let path = session_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let raw = serde_json::to_string_pretty(session).expect("session serializes");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    use std::io::Write;
    options.open(path)?.write_all(raw.as_bytes())
}

pub fn delete_session() {
    let _ = std::fs::remove_file(session_path());
}

/// A signed-in Nostr client. Cheap to clone.
#[derive(Clone)]
pub struct Nostr {
    client: Client,
    pub user_pubkey: PublicKey,
}

impl std::fmt::Debug for Nostr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Nostr")
            .field("user_pubkey", &self.user_pubkey)
            .finish()
    }
}

impl Nostr {
    /// Sign in with a pasted bunker:// URI.
    pub async fn login_bunker(
        uri: String,
        relays: Vec<String>,
    ) -> Result<(Self, Session), String> {
        let uri = NostrConnectURI::parse(uri.trim()).map_err(|e| e.to_string())?;
        if !uri.is_bunker() {
            return Err("expected a bunker:// URI".to_owned());
        }
        let keys = Keys::generate();
        let connect = NostrConnect::new(uri, keys.clone(), REQUEST_TIMEOUT, None)
            .map_err(|e| e.to_string())?;
        Self::finish_login(connect, keys, relays).await
    }

    /// Complete a client-initiated (QR) login: waits until the phone signer
    /// scans the URI and connects, then returns a ready client + session.
    pub async fn login_nostrconnect(
        uri: NostrConnectURI,
        keys: Keys,
        relays: Vec<String>,
    ) -> Result<(Self, Session), String> {
        let connect = NostrConnect::new(uri, keys.clone(), QR_WAIT_TIMEOUT, None)
            .map_err(|e| e.to_string())?;
        Self::finish_login(connect, keys, relays).await
    }

    async fn finish_login(
        connect: NostrConnect,
        keys: Keys,
        relays: Vec<String>,
    ) -> Result<(Self, Session), String> {
        // First request bootstraps the connection (waits for the signer).
        let user_pubkey = connect.get_public_key().await.map_err(|e| e.to_string())?;
        let bunker_uri = connect.bunker_uri().await.map_err(|e| e.to_string())?;

        let session = Session {
            client_secret: keys.secret_key().to_secret_hex(),
            bunker_uri: bunker_uri.to_string(),
            user_pubkey: user_pubkey.to_hex(),
        };

        let nostr = Self::build(connect, user_pubkey, relays).await?;
        Ok((nostr, session))
    }

    /// Restore a previous session without any signer round-trip.
    pub async fn restore(session: Session, relays: Vec<String>) -> Result<Self, String> {
        let keys = Keys::parse(&session.client_secret).map_err(|e| e.to_string())?;
        let uri = NostrConnectURI::parse(&session.bunker_uri).map_err(|e| e.to_string())?;
        let user_pubkey = PublicKey::parse(&session.user_pubkey).map_err(|e| e.to_string())?;

        let connect =
            NostrConnect::new(uri, keys, REQUEST_TIMEOUT, None).map_err(|e| e.to_string())?;
        connect
            .non_secure_set_user_public_key(user_pubkey)
            .map_err(|e| e.to_string())?;

        Self::build(connect, user_pubkey, relays).await
    }

    async fn build(
        connect: NostrConnect,
        user_pubkey: PublicKey,
        relays: Vec<String>,
    ) -> Result<Self, String> {
        let client = Client::builder().signer(connect).build();
        let mut added = 0;
        for relay in &relays {
            match client.add_relay(relay).await {
                Ok(_) => added += 1,
                Err(err) => tracing::warn!(%relay, %err, "failed to add relay"),
            }
        }
        if added == 0 {
            return Err("no valid relays configured".to_owned());
        }
        client.connect().await;
        Ok(Self { client, user_pubkey })
    }

    pub fn npub(&self) -> String {
        self.user_pubkey
            .to_bech32()
            .unwrap_or_else(|_| self.user_pubkey.to_hex())
    }

    /// Publish the NIP-38 music status for a track.
    pub async fn publish_track(&self, track: Track) -> Result<(), String> {
        self.client
            .send_event_builder(status_builder(&track))
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    /// Clear the music status (NIP-38: empty content removes the status).
    pub async fn clear_status(&self) -> Result<(), String> {
        self.client
            .send_event_builder(clear_builder())
            .await
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

/// Kind 30315, d=music, content "Artist - Title", an `r` tag linking to a
/// YouTube Music search, and expiration matching the track length.
fn status_builder(track: &Track) -> EventBuilder {
    let query = if track.artist.is_empty() {
        track.title.clone()
    } else {
        format!("{} {}", track.artist, track.title)
    };
    let url = format!(
        "https://music.youtube.com/search?q={}",
        urlencoding::encode(&query)
    );
    let expiry = track.length.unwrap_or(FALLBACK_EXPIRY);

    EventBuilder::new(STATUS_KIND, track.display()).tags([
        Tag::identifier("music"),
        Tag::reference(url),
        Tag::expiration(Timestamp::now() + expiry),
    ])
}

fn clear_builder() -> EventBuilder {
    EventBuilder::new(STATUS_KIND, "").tags([
        Tag::identifier("music"),
        Tag::expiration(Timestamp::now() + Duration::from_secs(3600)),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track() -> Track {
        Track {
            player: "chromium.instance42".into(),
            artist: "Radiohead".into(),
            title: "Lucky".into(),
            album: Some("OK Computer".into()),
            length: Some(Duration::from_secs(259)),
            playing: true,
        }
    }

    #[tokio::test]
    async fn music_status_event_shape() {
        let keys = Keys::generate();
        let event = status_builder(&track()).sign(&keys).await.unwrap();

        assert_eq!(event.kind, Kind::Custom(30315));
        assert_eq!(event.content, "Radiohead - Lucky");
        assert_eq!(
            event.tags.identifier(),
            Some("music"),
            "d tag must be 'music'"
        );

        let r_tag = event
            .tags
            .iter()
            .find(|t| t.kind() == TagKind::SingleLetter(SingleLetterTag::lowercase(Alphabet::R)))
            .expect("r tag present");
        assert_eq!(
            r_tag.content(),
            Some("https://music.youtube.com/search?q=Radiohead%20Lucky")
        );

        let expiration = event.tags.expiration().expect("expiration tag present");
        let delta = expiration.as_secs() - Timestamp::now().as_secs();
        assert!((250..=265).contains(&delta), "expires with the track");

        event.verify().unwrap();
    }

    #[tokio::test]
    async fn clear_event_has_empty_content() {
        let keys = Keys::generate();
        let event = clear_builder().sign(&keys).await.unwrap();

        assert_eq!(event.kind, Kind::Custom(30315));
        assert_eq!(event.content, "");
        assert_eq!(event.tags.identifier(), Some("music"));
    }
}

/// Build a fresh client-initiated nostrconnect URI + keys for the QR flow.
pub fn new_qr_login(connect_relays: &[String]) -> Result<(NostrConnectURI, Keys), String> {
    let relays: Vec<RelayUrl> = connect_relays
        .iter()
        .filter_map(|r| RelayUrl::parse(r).ok())
        .collect();
    if relays.is_empty() {
        return Err("no valid connect relays configured".to_owned());
    }
    let keys = Keys::generate();
    let uri = NostrConnectURI::client(keys.public_key(), relays, "noscrobble");
    Ok((uri, keys))
}
