mod api;
mod config;
mod configedit;
mod dashy;
mod error;
mod history;
mod icon;
mod mcp;
mod metrics;
mod notify;
mod pbs;
mod proxmox;
mod services;
mod state;
mod util;
mod version;
mod web;

use std::future::IntoFuture;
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
            // Niveau par defaut : info. Le niveau debug noie le journal
            // systemd (une ligne par tentative d'icone) ; il reste disponible
            // avec RUST_LOG=debug.
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .with(fmt::layer().with_target(false))
        .init();

    let cli = Cli::parse();
    if cli.help {
        print_usage();
        return Ok(());
    }

    if let Some(source) = cli.import_dashy.clone() {
        let document = if source.as_os_str() == "-" {
            use std::io::Read;
            let mut buffer = String::new();
            std::io::stdin().read_to_string(&mut buffer)?;
            buffer
        } else {
            std::fs::read_to_string(&source).map_err(|e| {
                std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!("{}: {e}", source.display()),
                )
            })?
        };

        let services = dashy::convert(&document)
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        let config = dashy::to_config(&services);
        let destination = cli
            .output
            .clone()
            .unwrap_or_else(|| std::path::PathBuf::from("proxydash.toml"));
        std::fs::write(&destination, config)?;
        println!(
            "{} applications importees depuis {} -> {}",
            services.len(),
            source.display(),
            destination.display()
        );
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

    // L'historique est restaure avant le premier tour de supervision : sinon
    // le premier tour repart de zero et ecrase ce qui vient d'etre lu.
    if let Some(path) = state.history_path.clone() {
        match crate::history::load(&path) {
            Some(history) => {
                let applications = history.services.len();
                let incidents = history.incidents.len();
                state.restore_history(history).await;
                tracing::info!(
                    "historique restaure : {applications} applications, {incidents} incidents"
                );
            }
            None => {
                tracing::info!("aucun historique a restaurer : l'historique repart a zero");
            }
        }
        crate::history::spawn_saver(state.clone());
    }

    tokio::spawn(state.clone().spawn_metrics_collector());
    tokio::spawn(state.clone().spawn_config_watcher());
    tokio::spawn(state.clone().spawn_summary());
    tokio::spawn(state.clone().spawn_guest_watcher());
    tokio::spawn(state.clone().spawn_task_watcher());
    services::spawn_monitor(state.clone());

    let app = api::router(state.clone());
    let listener = TcpListener::bind(addr).await?;
    tracing::info!(
        "proxydash {} listening on http://{}",
        env!("CARGO_PKG_VERSION"),
        addr
    );

    // Le tableau de bord porte des secrets et permet d'ecrire la
    // configuration : sans protection, il est ouvert a tout le reseau.
    {
        let config = { state.config.read().await.clone() };
        let has_token = !config.server.accepted_tokens().is_empty();
        if !has_token && config.server.basic_auth.is_none() {
            tracing::warn!(
                "aucune protection active : definissez server.api_token ou server.basic_auth, sinon le tableau de bord est lisible et modifiable par tout le reseau local"
            );
        }
    }
    tracing::info!("serveur MCP disponible sur POST /mcp");

    // La fermeture propre ne doit jamais bloquer : une connexion encore
    // ouverte ferait attendre le serveur indefiniment, et un service
    // systemd ou Docker se retrouverait a tue dans l'urgence.
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel::<()>();
    let server = axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            let _ = stop_rx.await;
        })
        .into_future();
    tokio::pin!(server);
    tokio::select! {
        result = &mut server => {
            result?;
        }
        _ = shutdown_signal() => {
            let _ = stop_tx.send(());
            let waited = tokio::time::timeout(std::time::Duration::from_secs(8), &mut server).await;
            if waited.is_err() {
                tracing::warn!("arret force : des connexions etaient encore ouvertes");
            }
            // L'historique est ecrit une derniere fois : un arret propre ne
            // doit pas perdre les derniers controles.
            if let Err(failure) = state.persist_history().await {
                tracing::warn!("historique non enregistre: {failure}");
            }
        }
    }
    Ok(())
}

/// Command line options.
#[derive(Debug, Default)]
struct Cli {
    config: Option<std::path::PathBuf>,
    host: Option<String>,
    port: Option<u16>,
    demo: Option<bool>,
    import_dashy: Option<std::path::PathBuf>,
    output: Option<std::path::PathBuf>,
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
                "--import-dashy" => {
                    if let Some(value) = args.next() {
                        cli.import_dashy = Some(std::path::PathBuf::from(value));
                    }
                }
                "-o" | "--output" => {
                    if let Some(value) = args.next() {
                        cli.output = Some(std::path::PathBuf::from(value));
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
      --import-dashy <file>  Convertit une config Dashy (YAML) en proxydash.toml
  -o, --output <file>      Fichier de sortie de l'import Dashy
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
