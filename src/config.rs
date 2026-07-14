//! Application settings and their persistence seam.
//!
//! [`Config`] is the platform-neutral settings model. [`ConfigStore`] persists
//! it: cosmic-config on Linux (keeping live reload), and a per-user JSON file in
//! the user's roaming profile (`%APPDATA%`) on Windows.

#[cfg(target_os = "linux")]
use cosmic::cosmic_config::{self, CosmicConfigEntry, cosmic_config_derive::CosmicConfigEntry};
#[cfg(not(target_os = "linux"))]
use std::path::{Path, PathBuf};

pub const APP_ID: &str = "io.github.derekross.noscrobble";

#[derive(Debug, Clone, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(target_os = "linux", derive(CosmicConfigEntry))]
#[cfg_attr(target_os = "linux", version = 1)]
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

/// Persistence seam for [`Config`]. `load` returns the store handle (if one is
/// available) and the current settings; `persist` writes the whole config back.
pub struct ConfigStore {
    #[cfg(target_os = "linux")]
    handler: cosmic_config::Config,
    #[cfg(not(target_os = "linux"))]
    path: PathBuf,
}

#[cfg(target_os = "linux")]
impl ConfigStore {
    pub fn load() -> (Option<ConfigStore>, Config) {
        match cosmic_config::Config::new(APP_ID, Config::VERSION) {
            Ok(handler) => {
                let config = Config::get_entry(&handler).unwrap_or_else(|(errors, config)| {
                    for why in errors {
                        tracing::warn!(%why, "error loading config entry");
                    }
                    config
                });
                (Some(ConfigStore { handler }), config)
            }
            Err(err) => {
                tracing::error!(%err, "failed to open cosmic-config; using defaults");
                (None, Config::default())
            }
        }
    }

    pub fn persist(&self, config: &Config) -> Result<(), String> {
        config.write_entry(&self.handler).map_err(|e| e.to_string())
    }
}

#[cfg(not(target_os = "linux"))]
impl ConfigStore {
    pub fn load() -> (Option<ConfigStore>, Config) {
        let Some(path) = config_path() else {
            tracing::error!("no config directory available; using defaults");
            return (None, Config::default());
        };
        let config = read_config(&path);
        (Some(ConfigStore { path }), config)
    }

    pub fn persist(&self, config: &Config) -> Result<(), String> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let raw = serde_json::to_string_pretty(config).map_err(|e| e.to_string())?;
        std::fs::write(&self.path, raw).map_err(|e| e.to_string())
    }
}

/// Read a config file, falling back to defaults if it is missing or unreadable.
#[cfg(not(target_os = "linux"))]
fn read_config(path: &Path) -> Config {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

#[cfg(not(target_os = "linux"))]
fn config_path() -> Option<PathBuf> {
    // Per-user roaming profile (`%APPDATA%` on Windows).
    Some(dirs::config_dir()?.join("noscrobble").join("config.json"))
}

#[cfg(all(test, not(target_os = "linux")))]
mod tests {
    use super::*;

    #[test]
    fn changed_settings_persist_across_restart() {
        let dir = std::env::temp_dir().join(format!("noscrobble-cfgtest-{}", std::process::id()));
        let path = dir.join("config.json");
        let _ = std::fs::remove_dir_all(&dir);

        // Missing file loads defaults.
        assert_eq!(read_config(&path), Config::default());

        // Priya restricts to Spotify and turns publishing off.
        let store = ConfigStore { path: path.clone() };
        let mut config = Config::default();
        config.enabled = false;
        config.player_filter = "Spotify".to_owned();
        store.persist(&config).unwrap();

        // After a restart the same settings load back.
        let reloaded = read_config(&path);
        assert_eq!(reloaded, config);
        assert!(!reloaded.enabled);
        assert_eq!(reloaded.player_filter, "Spotify");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
