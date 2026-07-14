use std::time::Duration;

use cosmic::iced::window::Id;
use cosmic::iced::{Alignment, Subscription};
use cosmic::prelude::*;
use cosmic::widget;
use nostr_sdk::prelude::{Keys, NostrConnectURI};

use crate::config::{APP_ID, Config, ConfigStore};
use crate::nostr::{self, Nostr, Session};
use crate::qr;
use crate::track::{Snapshot, Track};

/// Delay between detecting a track change and publishing, so rapidly
/// skipping through tracks doesn't spam the relays.
const PUBLISH_DEBOUNCE: Duration = Duration::from_secs(3);

/// Platform-neutral application state and logic. Holds everything the UI needs
/// and every domain transition; the platform shells below own only the window
/// wiring (applet panel + popup on Linux, a window on Windows).
pub struct AppCore {
    config_store: Option<ConfigStore>,
    config: Config,

    account: Account,
    bunker_input: String,
    connecting: bool,
    login_error: Option<String>,
    qr: Option<Qr>,
    qr_waiting: bool,

    /// Deduplicated player base names currently visible to the source.
    players: Vec<String>,
    /// Dropdown entries: "Any player" followed by `players`.
    player_options: Vec<String>,
    tracks: Vec<Track>,

    /// Start-at-login state, or `None` where unsupported (hides the toggle).
    autostart: Option<bool>,

    /// Key of the track currently published as our status, if any.
    last_published: Option<String>,
    /// Generation counter used to cancel stale debounced publishes.
    publish_gen: u64,
    publish_note: Option<String>,
}

enum Account {
    SignedOut,
    Restoring,
    Ready(Nostr),
}

struct Qr {
    uri: String,
    svg: widget::icon::Handle,
}

#[derive(Debug, Clone)]
pub enum Message {
    TogglePopup,
    PopupClosed(Id),
    UpdateConfig(Config),
    NowPlaying(Snapshot),
    ToggleEnabled(bool),
    ToggleAutostart(bool),
    PlayerFilterSelected(usize),
    BunkerInput(String),
    SubmitBunker,
    NewQr,
    CopyQrUri,
    LoggedIn(Result<(Nostr, Session), String>),
    Restored(Result<Nostr, String>),
    SignOut,
    DebouncedPublish(u64),
    PublishResult(String, Result<(), String>),
    ClearResult(Result<(), String>),

    // Windows tray shell.
    #[cfg(not(target_os = "linux"))]
    TrayActivate,
    #[cfg(not(target_os = "linux"))]
    TrayShow,
    #[cfg(not(target_os = "linux"))]
    TrayQuit,
    #[cfg(not(target_os = "linux"))]
    QuitNow,
    #[cfg(not(target_os = "linux"))]
    WindowOpened(Id),
    #[cfg(not(target_os = "linux"))]
    WindowShown(Id),
    #[cfg(not(target_os = "linux"))]
    WindowClosed(Id),
    #[cfg(not(target_os = "linux"))]
    WindowCloseRequested(Id),
}

impl AppCore {
    /// Build the initial state and the task that starts sign-in (restore a
    /// saved session, or begin a fresh QR login).
    fn new() -> (Self, Task<cosmic::Action<Message>>) {
        let (config_store, config) = ConfigStore::load();

        let mut app = AppCore {
            config_store,
            config,
            account: Account::SignedOut,
            bunker_input: String::new(),
            connecting: false,
            login_error: None,
            qr: None,
            qr_waiting: false,
            players: Vec::new(),
            player_options: vec!["Any player".to_owned()],
            tracks: Vec::new(),
            autostart: crate::autostart::current(),
            last_published: None,
            publish_gen: 0,
            publish_note: None,
        };

        let task = if let Some(session) = nostr::load_session() {
            app.account = Account::Restoring;
            let relays = app.config.relays.clone();
            cosmic::task::future(async move {
                Message::Restored(Nostr::restore(session, relays).await)
            })
        } else {
            app.start_qr_login()
        };

        (app, task)
    }

    /// Handle every domain message. Popup lifecycle (`TogglePopup`,
    /// `PopupClosed`) is owned by the Linux shell and never reaches here.
    fn update(&mut self, message: Message) -> Task<cosmic::Action<Message>> {
        match message {
            Message::TogglePopup | Message::PopupClosed(_) => {}
            // Tray-shell messages are handled by the Windows shell, never here.
            #[cfg(not(target_os = "linux"))]
            Message::TrayActivate
            | Message::TrayShow
            | Message::TrayQuit
            | Message::QuitNow
            | Message::WindowOpened(_)
            | Message::WindowShown(_)
            | Message::WindowClosed(_)
            | Message::WindowCloseRequested(_) => {}
            Message::UpdateConfig(config) => {
                let changed = self.config != config;
                self.config = config;
                if changed {
                    return self.sync_status();
                }
            }
            Message::NowPlaying(snapshot) => {
                self.players = snapshot
                    .players
                    .iter()
                    .map(|p| base_player_name(p).to_owned())
                    .collect::<std::collections::BTreeSet<_>>()
                    .into_iter()
                    .collect();
                self.player_options = std::iter::once("Any player".to_owned())
                    .chain(self.players.iter().cloned())
                    .collect();
                self.tracks = snapshot.tracks;
                return self.sync_status();
            }
            Message::ToggleEnabled(enabled) => {
                self.set_config(|config| config.enabled = enabled);
                return self.sync_status();
            }
            Message::ToggleAutostart(enabled) => match crate::autostart::set(enabled) {
                Ok(()) => self.autostart = Some(enabled),
                Err(err) => {
                    tracing::warn!(%err, "failed to update start-at-login");
                    self.publish_note = Some(format!("Start-at-login failed: {err}"));
                }
            },
            Message::PlayerFilterSelected(index) => {
                let filter = if index == 0 {
                    String::new()
                } else {
                    self.player_options
                        .get(index)
                        .cloned()
                        .unwrap_or_default()
                };
                self.set_config(|config| config.player_filter = filter);
                return self.sync_status();
            }
            Message::BunkerInput(value) => {
                self.bunker_input = value;
            }
            Message::SubmitBunker => {
                if self.connecting || self.bunker_input.trim().is_empty() {
                    return Task::none();
                }
                self.connecting = true;
                self.login_error = None;
                let uri = self.bunker_input.clone();
                let relays = self.config.relays.clone();
                return cosmic::task::future(async move {
                    Message::LoggedIn(Nostr::login_bunker(uri, relays).await)
                });
            }
            Message::NewQr => {
                if !self.qr_waiting {
                    return self.start_qr_login();
                }
            }
            Message::CopyQrUri => {
                if let Some(qr) = &self.qr {
                    return cosmic::iced::clipboard::write(qr.uri.clone());
                }
            }
            Message::LoggedIn(result) => {
                if matches!(self.account, Account::Ready(_)) {
                    // Another login path won the race; ignore this one.
                    return Task::none();
                }
                match result {
                    Ok((nostr, session)) => {
                        if let Err(err) = nostr::save_session(&session) {
                            tracing::error!(%err, "failed to persist session");
                        }
                        self.account = Account::Ready(nostr);
                        self.connecting = false;
                        self.qr_waiting = false;
                        self.qr = None;
                        self.login_error = None;
                        self.bunker_input.clear();
                        return self.sync_status();
                    }
                    Err(err) => {
                        self.connecting = false;
                        self.qr_waiting = false;
                        self.login_error = Some(err);
                    }
                }
            }
            Message::Restored(result) => match result {
                Ok(nostr) => {
                    self.account = Account::Ready(nostr);
                    return self.sync_status();
                }
                Err(err) => {
                    tracing::warn!(%err, "session restore failed");
                    self.login_error = Some(format!("Session restore failed: {err}"));
                    self.account = Account::SignedOut;
                    nostr::delete_session();
                    return self.start_qr_login();
                }
            },
            Message::SignOut => {
                nostr::delete_session();
                let previous = std::mem::replace(&mut self.account, Account::SignedOut);
                self.last_published = None;
                self.publish_gen += 1;
                self.publish_note = None;
                let mut tasks = vec![self.start_qr_login()];
                if let Account::Ready(nostr) = previous {
                    // Best-effort: clear the status before dropping the session.
                    tasks.push(cosmic::task::future(async move {
                        Message::ClearResult(nostr.clear_status().await)
                    }));
                }
                return Task::batch(tasks);
            }
            Message::DebouncedPublish(generation) => {
                if generation != self.publish_gen {
                    return Task::none();
                }
                let Account::Ready(nostr) = &self.account else {
                    return Task::none();
                };
                if let Some(track) = self.desired_track() {
                    let key = track.key();
                    self.last_published = Some(key.clone());
                    let nostr = nostr.clone();
                    return cosmic::task::future(async move {
                        let result = nostr.publish_track(track).await;
                        Message::PublishResult(key, result)
                    });
                }
            }
            Message::PublishResult(key, result) => match result {
                Ok(()) => {
                    self.publish_note = Some("Status updated".to_owned());
                }
                Err(err) => {
                    tracing::warn!(%err, "publish failed");
                    if self.last_published.as_deref() == Some(&key) {
                        self.last_published = None;
                    }
                    self.publish_note = Some(format!("Publish failed: {err}"));
                }
            },
            Message::ClearResult(result) => match result {
                Ok(()) => {
                    self.publish_note = Some("Status cleared".to_owned());
                }
                Err(err) => {
                    tracing::warn!(%err, "clear failed");
                    self.publish_note = Some(format!("Clear failed: {err}"));
                }
            },
        }
        Task::none()
    }

    /// Whether the applet is actively publishing: signed in and enabled.
    /// Drives the state-reflecting icon on both platforms.
    fn publishing_active(&self) -> bool {
        self.config.enabled && matches!(self.account, Account::Ready(_))
    }

    /// The track that should currently be our published status, if any.
    fn desired_track(&self) -> Option<Track> {
        if !self.config.enabled {
            return None;
        }
        self.tracks
            .iter()
            .find(|t| t.playing && self.matches_filter(t))
            .cloned()
    }

    /// The track shown in the popup: the publishable one if any, else the
    /// first (filter-matching preferred) track so the user sees why nothing
    /// is being published.
    fn display_track(&self) -> Option<&Track> {
        self.tracks
            .iter()
            .find(|t| t.playing && self.matches_filter(t))
            .or_else(|| self.tracks.iter().find(|t| self.matches_filter(t)))
            .or_else(|| self.tracks.first())
    }

    fn matches_filter(&self, track: &Track) -> bool {
        self.config.player_filter.is_empty()
            || base_player_name(&track.player) == self.config.player_filter
    }

    /// Reconcile the published status with the desired one.
    fn sync_status(&mut self) -> Task<cosmic::Action<Message>> {
        let Account::Ready(nostr) = &self.account else {
            return Task::none();
        };

        match self.desired_track() {
            Some(track) => {
                let key = track.key();
                if self.last_published.as_deref() == Some(&key) {
                    return Task::none();
                }
                self.publish_gen += 1;
                let generation = self.publish_gen;
                cosmic::task::future(async move {
                    tokio::time::sleep(PUBLISH_DEBOUNCE).await;
                    Message::DebouncedPublish(generation)
                })
            }
            None => {
                self.publish_gen += 1;
                if self.last_published.take().is_some() {
                    let nostr = nostr.clone();
                    cosmic::task::future(async move {
                        Message::ClearResult(nostr.clear_status().await)
                    })
                } else {
                    Task::none()
                }
            }
        }
    }

    fn set_config(&mut self, mutate: impl FnOnce(&mut Config)) {
        mutate(&mut self.config);
        match &self.config_store {
            Some(store) => {
                if let Err(err) = store.persist(&self.config) {
                    tracing::warn!(%err, "failed to persist config");
                }
            }
            None => tracing::warn!("no config store; changes will not persist"),
        }
    }

    fn start_qr_login(&mut self) -> Task<cosmic::Action<Message>> {
        match nostr::new_qr_login(&self.config.connect_relays) {
            Ok((uri, keys)) => {
                let uri_string = uri.to_string();
                match qr::svg_bytes(&uri_string) {
                    Some(svg) => {
                        self.qr = Some(Qr {
                            uri: uri_string,
                            svg: widget::icon::from_svg_bytes(svg),
                        });
                        self.qr_waiting = true;
                        self.login_error = None;
                        let relays = self.config.relays.clone();
                        return cosmic::task::future(async move {
                            Message::LoggedIn(login_qr(uri, keys, relays).await)
                        });
                    }
                    None => {
                        self.login_error = Some("Failed to render QR code".to_owned());
                    }
                }
            }
            Err(err) => {
                self.login_error = Some(format!("QR login unavailable: {err}"));
            }
        }
        Task::none()
    }

    /// The popup/window body: sign-in, reconnecting, or the ready controls.
    /// Shared verbatim by both platform shells.
    fn content(&self) -> Element<'_, Message> {
        match &self.account {
            Account::Ready(nostr) => self.view_ready(nostr),
            Account::Restoring => widget::Column::with_children(vec![Element::from(
                widget::text::body("Reconnecting to your signer…"),
            )])
            .padding(12)
            .into(),
            Account::SignedOut => self.view_signed_out(),
        }
    }

    fn view_signed_out(&self) -> Element<'_, Message> {
        let mut children: Vec<Element<'_, Message>> =
            vec![widget::text::title4("Sign in with Nostr").into()];

        if let Some(qr) = &self.qr {
            children.push(widget::icon::icon(qr.svg.clone()).size(240).into());
            children.push(
                widget::text::caption("Scan with a NIP-46 signer on your phone (e.g. Amber)")
                    .into(),
            );
            children.push(
                widget::Row::with_children(vec![
                    widget::button::standard("Copy URI")
                        .on_press(Message::CopyQrUri)
                        .into(),
                    if self.qr_waiting {
                        Element::from(widget::text::caption("Waiting for signer…"))
                    } else {
                        widget::button::standard("New QR code")
                            .on_press(Message::NewQr)
                            .into()
                    },
                ])
                .spacing(8)
                .align_y(Alignment::Center)
                .into(),
            );
        } else {
            children.push(
                widget::button::standard("Show QR code")
                    .on_press(Message::NewQr)
                    .into(),
            );
        }

        children.push(widget::divider::horizontal::default().into());
        children.push(widget::text::caption("Or paste a bunker URI:").into());
        children.push(
            widget::text_input("bunker://…", &self.bunker_input)
                .on_input(Message::BunkerInput)
                .on_submit(|_| Message::SubmitBunker)
                .into(),
        );
        children.push(if self.connecting {
            Element::from(widget::text::caption("Connecting…"))
        } else {
            widget::button::suggested("Connect")
                .on_press(Message::SubmitBunker)
                .into()
        });

        if let Some(error) = &self.login_error {
            children.push(widget::text::caption(error.clone()).into());
        }

        widget::Column::with_children(children)
            .padding(12)
            .spacing(12)
            .align_x(Alignment::Center)
            .into()
    }

    fn view_ready(&self, nostr: &Nostr) -> Element<'_, Message> {
        let now_playing: Element<'_, Message> = match self.display_track() {
            Some(track) => {
                let state = if !track.playing {
                    "Paused"
                } else if self.matches_filter(track) {
                    if self.config.enabled { "Playing" } else { "Playing (publishing off)" }
                } else {
                    "Playing (filtered out)"
                };
                widget::Column::with_children(vec![
                    Element::from(widget::text::body(track.display())),
                    widget::text::caption(format!("{state} · {}", track.player)).into(),
                ])
                .spacing(4)
                .into()
            }
            None => widget::text::caption("Nothing playing").into(),
        };

        let selected_player = if self.config.player_filter.is_empty() {
            Some(0)
        } else {
            self.player_options
                .iter()
                .position(|p| p == &self.config.player_filter)
        };

        let npub = nostr.npub();
        let npub_short = if npub.len() > 20 {
            format!("{}…{}", &npub[..12], &npub[npub.len() - 6..])
        } else {
            npub
        };

        let mut list = widget::list_column().add(widget::settings::item(
            "Publish now playing",
            widget::toggler(self.config.enabled).on_toggle(Message::ToggleEnabled),
        ));

        if let Some(on) = self.autostart {
            list = list.add(widget::settings::item(
                "Start at login",
                widget::toggler(on).on_toggle(Message::ToggleAutostart),
            ));
        }

        list = list
            .add(widget::settings::item(
                "Player",
                widget::dropdown(
                    &self.player_options,
                    selected_player,
                    Message::PlayerFilterSelected,
                ),
            ))
            .add(now_playing);

        if let Some(note) = &self.publish_note {
            list = list.add(widget::text::caption(note.clone()));
        }

        list = list.add(widget::settings::item(
            npub_short,
            widget::button::destructive("Sign out").on_press(Message::SignOut),
        ));

        list.into()
    }
}

/// `chromium.instance1314071` → `chromium` (the instance id changes on
/// every browser restart, so the filter stores the stable base name).
fn base_player_name(player: &str) -> &str {
    player.split(".instance").next().unwrap_or(player)
}

async fn login_qr(
    uri: NostrConnectURI,
    keys: Keys,
    relays: Vec<String>,
) -> Result<(Nostr, Session), String> {
    Nostr::login_nostrconnect(uri, keys, relays).await
}

// ---------------------------------------------------------------------------
// Shell wiring — one thin `cosmic::Application` per platform. All `cfg` gating
// for the shell lives here; `AppCore` above is platform-neutral.
// ---------------------------------------------------------------------------

#[cfg(target_os = "linux")]
pub use linux::Shell;
#[cfg(not(target_os = "linux"))]
pub use windows::Shell;

/// Linux: a COSMIC panel applet with a popup holding the controls.
#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use cosmic::iced::Limits;
    use cosmic::iced::platform_specific::shell::wayland::commands::popup::{
        destroy_popup, get_popup,
    };

    pub struct Shell {
        core: cosmic::Core,
        popup: Option<Id>,
        app: AppCore,
    }

    impl cosmic::Application for Shell {
        type Executor = cosmic::executor::Default;
        type Flags = ();
        type Message = Message;

        const APP_ID: &'static str = APP_ID;

        fn core(&self) -> &cosmic::Core {
            &self.core
        }

        fn core_mut(&mut self) -> &mut cosmic::Core {
            &mut self.core
        }

        fn init(core: cosmic::Core, _flags: Self::Flags) -> (Self, Task<cosmic::Action<Message>>) {
            let (app, task) = AppCore::new();
            (Shell { core, popup: None, app }, task)
        }

        fn on_close_requested(&self, id: Id) -> Option<Message> {
            Some(Message::PopupClosed(id))
        }

        fn view(&self) -> Element<'_, Message> {
            // Music note while active; stop glyph when publishing is off or
            // we're signed out, so the panel shows the state at a glance.
            let icon = if self.app.publishing_active() {
                "emblem-music-symbolic"
            } else {
                "media-playback-stop-symbolic"
            };
            self.core
                .applet
                .icon_button(icon)
                .on_press(Message::TogglePopup)
                .into()
        }

        fn view_window(&self, _id: Id) -> Element<'_, Message> {
            self.core.applet.popup_container(self.app.content()).into()
        }

        fn subscription(&self) -> Subscription<Message> {
            Subscription::batch(vec![
                crate::source::subscription().map(Message::NowPlaying),
                self.core()
                    .watch_config::<Config>(APP_ID)
                    .map(|update| Message::UpdateConfig(update.config)),
            ])
        }

        fn update(&mut self, message: Message) -> Task<cosmic::Action<Message>> {
            match message {
                Message::TogglePopup => {
                    if let Some(p) = self.popup.take() {
                        destroy_popup(p)
                    } else {
                        let new_id = Id::unique();
                        self.popup.replace(new_id);
                        let mut popup_settings = self.core.applet.get_popup_settings(
                            self.core.main_window_id().unwrap(),
                            new_id,
                            None,
                            None,
                            None,
                        );
                        popup_settings.positioner.size_limits = Limits::NONE
                            .max_width(400.0)
                            .min_width(320.0)
                            .min_height(160.0)
                            .max_height(800.0);

                        // Offer a fresh QR if the previous one expired.
                        let mut tasks = vec![get_popup(popup_settings)];
                        if matches!(self.app.account, Account::SignedOut)
                            && !self.app.qr_waiting
                            && !self.app.connecting
                        {
                            tasks.push(self.app.start_qr_login());
                        }
                        Task::batch(tasks)
                    }
                }
                Message::PopupClosed(id) => {
                    if self.popup.as_ref() == Some(&id) {
                        self.popup = None;
                    }
                    Task::none()
                }
                other => self.app.update(other),
            }
        }

        fn style(&self) -> Option<cosmic::iced::theme::Style> {
            Some(cosmic::applet::style())
        }
    }
}

/// Windows: a system-tray presence with a window holding the controls. The tray
/// icon reflects publishing state; left-click toggles the window; the menu shows
/// or quits (clearing the status first).
#[cfg(not(target_os = "linux"))]
mod windows {
    use std::time::Duration;

    use cosmic::iced::futures::{SinkExt, Stream};
    use cosmic::iced::{event, window};
    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{
        Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    };

    use super::*;

    pub struct Shell {
        core: cosmic::Core,
        app: AppCore,
        /// Kept alive for the app's lifetime; dropping it removes the icon.
        tray: Option<TrayIcon>,
        /// The open popup window, if any. Closing (X) destroys it on this
        /// platform, so the shell reopens a fresh one on demand.
        popup: Option<Id>,
        /// Boot window to close on its first `Opened` event, for a tray-only
        /// auto-started launch. `None` once hidden or when not auto-started.
        hide_on_show: Option<Id>,
        icon_active: bool,
    }

    impl cosmic::Application for Shell {
        type Executor = cosmic::executor::Default;
        type Flags = ();
        type Message = Message;

        const APP_ID: &'static str = APP_ID;

        fn core(&self) -> &cosmic::Core {
            &self.core
        }

        fn core_mut(&mut self) -> &mut cosmic::Core {
            &mut self.core
        }

        fn init(core: cosmic::Core, _flags: Self::Flags) -> (Self, Task<cosmic::Action<Message>>) {
            let (app, task) = AppCore::new();
            let active = app.publishing_active();
            // The tray must be created on the event-loop thread, which is here.
            let tray = match build_tray(active) {
                Ok(tray) => Some(tray),
                Err(err) => {
                    tracing::error!(%err, "failed to create tray icon");
                    None
                }
            };
            // An auto-started instance starts tray-only: the boot window is
            // closed as soon as it opens (see `WindowShown`), leaving no popup.
            // Otherwise the boot window is the initial popup. The runtime creates
            // the main window after `init` returns, so closing it here would race
            // its creation; we wait for its `Opened` event instead.
            let autostarted = std::env::args().any(|a| a == crate::autostart::AUTOSTART_FLAG);
            let main_id = core.main_window_id();
            let (popup, hide_on_show) = if autostarted {
                (None, main_id)
            } else {
                (main_id, None)
            };
            let shell = Shell {
                core,
                app,
                tray,
                popup,
                hide_on_show,
                icon_active: active,
            };
            (shell, task)
        }

        fn view(&self) -> Element<'_, Message> {
            // Fallback; each popup window renders through `view_window`.
            widget::container(self.app.content()).padding(12).into()
        }

        fn view_window(&self, _id: Id) -> Element<'_, Message> {
            widget::container(self.app.content()).padding(12).into()
        }

        fn subscription(&self) -> Subscription<Message> {
            Subscription::batch(vec![
                crate::source::subscription().map(Message::NowPlaying),
                tray_subscription(),
                window_close_events(),
            ])
        }

        fn update(&mut self, message: Message) -> Task<cosmic::Action<Message>> {
            match message {
                Message::TrayActivate => self.toggle_popup(),
                Message::TrayShow => self.open_popup(),
                Message::TrayQuit => self.quit(),
                Message::QuitNow => {
                    self.tray = None;
                    std::process::exit(0)
                }
                Message::WindowOpened(id) => window::gain_focus(id),
                Message::WindowShown(id) => {
                    // A tray-only auto-started launch closes its boot window the
                    // moment it opens, so the app lives purely in the tray.
                    if self.hide_on_show == Some(id) {
                        self.hide_on_show = None;
                        self.popup = None;
                        window::close(id)
                    } else {
                        Task::none()
                    }
                }
                Message::WindowClosed(id) => {
                    if self.popup == Some(id) {
                        self.popup = None;
                    }
                    Task::none()
                }
                // The X button only requests a close (windows use
                // `exit_on_close_request: false`); close the window ourselves.
                // The app stays alive because `exit_on_main_window_closed` is off.
                Message::WindowCloseRequested(id) => window::close(id),
                other => {
                    let task = self.app.update(other);
                    self.refresh_icon();
                    task
                }
            }
        }
    }

    impl Shell {
        /// Show the popup, opening a fresh window if none is open.
        fn open_popup(&mut self) -> Task<cosmic::Action<Message>> {
            if let Some(id) = self.popup {
                return window::gain_focus(id);
            }
            let (id, task) = window::open(window::Settings {
                size: cosmic::iced::Size::new(400.0, 600.0),
                // Fixed-size tray popup: no resize (disables maximize) and no
                // minimize button. The X button is handled via CloseRequested.
                resizable: false,
                minimizable: false,
                exit_on_close_request: false,
                ..Default::default()
            });
            self.popup = Some(id);
            task.map(|id| cosmic::Action::App(Message::WindowOpened(id)))
        }

        fn close_popup(&mut self) -> Task<cosmic::Action<Message>> {
            match self.popup.take() {
                Some(id) => window::close(id),
                None => Task::none(),
            }
        }

        fn toggle_popup(&mut self) -> Task<cosmic::Action<Message>> {
            if self.popup.is_some() {
                self.close_popup()
            } else {
                self.open_popup()
            }
        }

        fn quit(&self) -> Task<cosmic::Action<Message>> {
            // Clear the published status before exiting, if we have one.
            if let Account::Ready(nostr) = &self.app.account {
                if self.app.last_published.is_some() {
                    let nostr = nostr.clone();
                    return cosmic::task::future(async move {
                        let _ = nostr.clear_status().await;
                        Message::QuitNow
                    });
                }
            }
            cosmic::task::future(async { Message::QuitNow })
        }

        fn refresh_icon(&mut self) {
            let active = self.app.publishing_active();
            if active != self.icon_active {
                self.icon_active = active;
                if let (Some(tray), Ok(icon)) = (self.tray.as_ref(), make_icon(active)) {
                    let _ = tray.set_icon(Some(icon));
                }
            }
        }
    }

    fn build_tray(active: bool) -> Result<TrayIcon, String> {
        let menu = Menu::new();
        menu.append(&MenuItem::with_id("show", "Show noscrobble", true, None))
            .map_err(|e| e.to_string())?;
        menu.append(&MenuItem::with_id("quit", "Quit", true, None))
            .map_err(|e| e.to_string())?;
        TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            // Menu on right-click only; left-click toggles the window.
            .with_menu_on_left_click(false)
            .with_tooltip("noscrobble")
            .with_icon(make_icon(active)?)
            .build()
            .map_err(|e| e.to_string())
    }

    /// The app icon (`resources/icon.svg`) rasterised to a 32×32 tray icon:
    /// full opacity when publishing is active, dimmed when idle, so the tray
    /// shows the state at a glance.
    fn make_icon(active: bool) -> Result<Icon, String> {
        use resvg::{tiny_skia, usvg};

        const SVG: &[u8] = include_bytes!("../resources/icon.svg");
        const S: u32 = 32;

        let tree = usvg::Tree::from_data(SVG, &usvg::Options::default())
            .map_err(|e| e.to_string())?;
        let mut pixmap = tiny_skia::Pixmap::new(S, S).ok_or("pixmap allocation failed")?;

        // Fit the SVG's viewBox into the square, centred.
        let size = tree.size();
        let scale = (S as f32 / size.width()).min(S as f32 / size.height());
        let tx = (S as f32 - size.width() * scale) / 2.0;
        let ty = (S as f32 - size.height() * scale) / 2.0;
        let transform = tiny_skia::Transform::from_scale(scale, scale).post_translate(tx, ty);
        resvg::render(&tree, transform, &mut pixmap.as_mut());

        // tray-icon wants straight (un-premultiplied) RGBA.
        let mut rgba = Vec::with_capacity((S * S * 4) as usize);
        for px in pixmap.pixels() {
            let c = px.demultiply();
            let alpha = if active { c.alpha() } else { c.alpha() / 3 };
            rgba.extend_from_slice(&[c.red(), c.green(), c.blue(), alpha]);
        }
        Icon::from_rgba(rgba, S, S).map_err(|e| e.to_string())
    }

    /// Track window lifecycle: `Opened` lets an auto-started launch hide its
    /// boot window; `CloseRequested` (the user clicks X) fires because windows
    /// use `exit_on_close_request: false`, and we close the window in response;
    /// `Closed` then lets the next activation reopen a fresh popup.
    fn window_close_events() -> Subscription<Message> {
        event::listen_with(|event, _status, id| match event {
            cosmic::iced::Event::Window(window::Event::Opened { .. }) => {
                Some(Message::WindowShown(id))
            }
            cosmic::iced::Event::Window(window::Event::CloseRequested) => {
                Some(Message::WindowCloseRequested(id))
            }
            cosmic::iced::Event::Window(window::Event::Closed) => {
                Some(Message::WindowClosed(id))
            }
            _ => None,
        })
    }

    fn tray_subscription() -> Subscription<Message> {
        Subscription::run(tray_stream)
    }

    fn tray_stream() -> impl Stream<Item = Message> {
        cosmic::iced::stream::channel(
            16,
            |mut tx: cosmic::iced::futures::channel::mpsc::Sender<Message>| async move {
                // The tray-icon crate delivers events over global channels; poll
                // them and translate into app messages.
                loop {
                    while let Ok(event) = TrayIconEvent::receiver().try_recv() {
                        if let TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } = event
                        {
                            let _ = tx.send(Message::TrayActivate).await;
                        }
                    }
                    while let Ok(event) = MenuEvent::receiver().try_recv() {
                        if event.id == "show" {
                            let _ = tx.send(Message::TrayShow).await;
                        } else if event.id == "quit" {
                            let _ = tx.send(Message::TrayQuit).await;
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(150)).await;
                }
            },
        )
    }
}
