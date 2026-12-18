mod api;
mod checks;
mod config;
mod error;
mod proxmox;
mod state;
mod web;

use std::net::SocketAddr;
use std::sync::Arc;

use tokio::net::TcpListener;
use tracing_subscriber::{fmt, prelude::*, EnvFilter};

use crate::config::Config;
use crate::proxmox::Backend;
use crate::state::AppState;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::registry()
        .with(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| EnvFilter::new("info,proxydash=debug")),
        )
        .with(fmt::layer().with_target(false))
        .init();

    let explicit = std::env::args()
        .nth(1)
        .map(std::path::PathBuf::from)
        .or_else(|| std::env::var("PROXYDASH_CONFIG").ok().map(std::path::PathBuf::from));

    let config = Config::load(explicit.as_deref())?;
    let addr: SocketAddr = format!("{}:{}", config.server.host, config.server.port).parse()?;

    let backend = if config.proxmox.demo {
        tracing::warn!("demo mode enabled: serving simulated cluster data");
        Backend::demo()
    } else {
        Backend::live(&config.proxmox)?
    };

    let state = AppState::new(Arc::new(config), backend);

    tokio::spawn(state.clone().spawn_metrics_collector());
    tokio::spawn(state.clone().spawn_guest_watcher());
    tokio::spawn(state.clone().spawn_task_watcher());
    checks::spawn_monitor(state.clone());

    let app = api::router(state);
    let listener = TcpListener::bind(addr).await?;
    tracing::info!(
        "proxydash {} listening on http://{}",
        env!("CARGO_PKG_VERSION"),
        addr
    );

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };

    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut signal) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            signal.recv().await;
        }
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {}
        _ = terminate => {}
    }
    tracing::info!("shutting down");
}
