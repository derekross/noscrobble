use cosmic::cosmic_config::{self, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry};

pub const APP_ID: &str = "io.github.derekross.noscrobble";

#[derive(Debug, Clone, CosmicConfigEntry, Eq, PartialEq)]
#[version = 1]
pub struct Config {
    /// Whether to publish now-playing statuses.
    pub enabled: bool,
    /// Relays the status events are published to.
    pub relays: Vec<String>,
    /// Relays used for the NIP-46 nostrconnect handshake (must be reachable
    /// by the phone signer as well).
    pub connect_relays: Vec<String>,
    /// Only publish for players whose name contains this string.
    /// Empty string means any player.
    pub player_filter: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            enabled: true,
            relays: vec![
                "wss://relay.ditto.pub".into(),
                "wss://relay.primal.net".into(),
                "wss://nos.lol".into(),
            ],
            connect_relays: vec!["wss://relay.primal.net".into(), "wss://nos.lol".into()],
            player_filter: String::new(),
        }
    }
}

impl Config {
    pub fn load() -> (Option<cosmic_config::Config>, Self) {
        match cosmic_config::Config::new(APP_ID, Self::VERSION) {
            Ok(context) => {
                let config = Config::get_entry(&context).unwrap_or_else(|(errors, config)| {
                    for why in errors {
                        tracing::warn!(%why, "error loading config entry");
                    }
                    config
                });
                (Some(context), config)
            }
            Err(err) => {
                tracing::error!(%err, "failed to open cosmic-config; using defaults");
                (None, Self::default())
            }
        }
    }
}
