mod app;
mod config;
mod mpris;
mod nostr;
mod qr;

fn main() -> cosmic::iced::Result {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "noscrobble=info".into()),
        )
        .init();

    cosmic::applet::run::<app::AppModel>(())
}
