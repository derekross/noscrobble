// A tray-resident GUI app: don't spawn a console window on Windows.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod autostart;
mod config;
mod nostr;
mod qr;
mod source;
mod track;

#[cfg(target_os = "linux")]
mod mpris;

#[cfg(target_os = "windows")]
mod smtc;

fn main() -> cosmic::iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "noscrobble=info".into()),
        )
        .init();

    #[cfg(target_os = "linux")]
    {
        cosmic::applet::run::<app::Shell>(())
    }
    #[cfg(not(target_os = "linux"))]
    {
        // Tray-resident: closing the window hides to the tray instead of
        // quitting; the app exits from the tray's Quit item.
        let settings = cosmic::app::Settings::default()
            .exit_on_close(false)
            .size(cosmic::iced::Size::new(400.0, 600.0));
        cosmic::app::run::<app::Shell>(settings, ())
    }
}
