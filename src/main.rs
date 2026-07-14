mod app;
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
        cosmic::app::run::<app::Shell>(cosmic::app::Settings::default(), ())
    }
}
