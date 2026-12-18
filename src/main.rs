mod api;
mod config;
mod error;
mod proxmox;
mod services;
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

    let cli = Cli::parse();
    if cli.help {
        print_usage();
        return Ok(());
    }

    let mut config = Config::load(cli.config.as_deref())?;
    if let Some(host) = cli.host {
        config.server.host = host;
    }
    if let Some(port) = cli.port {
        config.server.port = port;
    }
    if let Some(demo) = cli.demo {
        config.proxmox.demo = demo;
    }
    config.validate()?;

    let addr: SocketAddr = format!("{}:{}", config.server.host, config.server.port).parse()?;

    let backend = if config.proxmox.demo {
        tracing::warn!("demo mode enabled: serving simulated cluster data");
        Backend::demo()
    } else if config.proxmox.endpoint.is_empty()
        || config.proxmox.token_id.is_empty()
        || config.proxmox.secret.is_empty()
    {
        tracing::info!("no Proxmox cluster configured: applications only mode");
        Backend::unavailable()
    } else {
        Backend::live(&config.proxmox)?
    };

    let state = AppState::new(Arc::new(config), backend);

    tokio::spawn(state.clone().spawn_metrics_collector());
    tokio::spawn(state.clone().spawn_guest_watcher());
    tokio::spawn(state.clone().spawn_task_watcher());
    services::spawn_monitor(state.clone());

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


/// Command line options.
#[derive(Debug, Default)]
struct Cli {
    config: Option<std::path::PathBuf>,
    host: Option<String>,
    port: Option<u16>,
    demo: Option<bool>,
    help: bool,
}

impl Cli {
    fn parse() -> Cli {
        let mut cli = Cli::default();
        let mut args = std::env::args().skip(1);
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--config" | "-c" => {
                    if let Some(value) = args.next() {
                        cli.config = Some(std::path::PathBuf::from(value));
                    }
                }
                "--host" => {
                    if let Some(value) = args.next() {
                        cli.host = Some(value);
                    }
                }
                "--port" => {
                    if let Some(value) = args.next() {
                        cli.port = value.parse().ok();
                    }
                }
                "--demo" => cli.demo = Some(true),
                "--no-demo" => cli.demo = Some(false),
                "--help" | "-h" => cli.help = true,
                other if other.starts_with("--config=") => {
                    cli.config = Some(std::path::PathBuf::from(&other[9..]))
                }
                other if other.starts_with("--host=") => cli.host = Some(other[7..].to_string()),
                other if other.starts_with("--port=") => cli.port = other[7..].parse().ok(),
                other if other.starts_with('-') => {}
                other => {
                    if cli.config.is_none() {
                        cli.config = Some(std::path::PathBuf::from(other));
                    }
                }
            }
        }
        cli
    }
}

fn print_usage() {
    println!(
        "proxydash {} — dashboard Proxmox VE

Usage:
  proxydash [options] [config.toml]

Options:
  -c, --config <path>   Fichier de configuration TOML
      --host <addr>     Interface d'ecoute (defaut: 0.0.0.0)
      --port <port>     Port d'ecoute (defaut: 8080)
      --demo            Force le mode demonstration
      --no-demo         Force la connexion a un cluster reel
  -h, --help            Affiche cette aide

Variables d'environnement:
  PROXYDASH_CONFIG, PROXYDASH_HOST, PROXYDASH_PORT, PROXYDASH_API_TOKEN,
  PROXYDASH_ENDPOINT, PROXYDASH_TOKEN_ID, PROXYDASH_SECRET, PROXYDASH_DEMO,
  PROXYDASH_VERIFY_TLS",
        env!("CARGO_PKG_VERSION")
    );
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
