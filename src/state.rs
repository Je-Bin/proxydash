use std::collections::HashMap;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Timelike, Utc};
use serde::{Deserialize, Serialize};
use tokio::sync::{broadcast, RwLock};

use crate::config::Config;
use crate::error::AppError;
use crate::proxmox::Backend;
use crate::services::ServiceState;

pub fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Cache de la liste des machines du cluster.
pub type GuestCache =
    Arc<tokio::sync::Mutex<Option<(std::time::Instant, Vec<crate::proxmox::types::Guest>)>>>;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<RwLock<Config>>,
    /// Effective service list: the file configuration, or the demo stack.
    pub service_configs: Arc<RwLock<Vec<crate::config::ServiceConfig>>>,
    /// Cluster Proxmox, echangeable a chaud quand la connexion change.
    pub backend: Arc<std::sync::RwLock<Backend>>,
    /// Derniere erreur rencontree en interrogeant le cluster.
    pub proxmox_error: Arc<std::sync::RwLock<Option<String>>>,
    /// Memoire utilisee par le processus.
    pub rss: crate::metrics::RssCache,
    pub metrics: Arc<RwLock<HashMap<String, MetricHistory>>>,
    pub services: Arc<RwLock<Vec<ServiceState>>>,
    pub guest_states: Arc<RwLock<HashMap<(String, u64), String>>>,
    pub icons: crate::icon::IconCache,
    /// Derniere liste des machines du cluster, partagee par le moniteur et
    /// le suiveur d'invites : sans ce cache, le cluster etait interroge
    /// toutes les trois secondes pour la meme information.
    pub guest_cache: GuestCache,

    /// History of the outages, one entry per incident.
    pub incidents: Arc<RwLock<Vec<Incident>>>,
    /// Moments of the last state changes, per application.
    ///
    /// They tell whether an application is unstable: three changes in a
    /// quarter of an hour make one alert, not three.
    pub transitions: Arc<RwLock<HashMap<String, Vec<i64>>>>,
    /// Fichier ou l'historique est conserve, quand il y a une configuration.
    pub history_path: Option<std::path::PathBuf>,
    pub http: reqwest::Client,
    /// Client qui accepte les certificats auto-signes, reserve aux
    /// applications qui en utilisent.
    pub http_insecure: reqwest::Client,
    pub events: broadcast::Sender<ServerEvent>,
    pub started_at: DateTime<Utc>,
    config_stamp: Arc<Mutex<Option<SystemTime>>>,
}

/// One outage of a service.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Incident {
    pub service: String,
    pub start: i64,
    pub end: Option<i64>,
    pub duration: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Sample {
    pub ts: i64,
    pub cpu: f64,
    pub mem: f64,
    pub disk: f64,
    pub load1: f64,
}

#[derive(Debug, Clone, Default)]
pub struct MetricHistory {
    pub samples: VecDeque<Sample>,
}

impl MetricHistory {
    pub fn push(&mut self, sample: Sample, limit: usize) {
        self.samples.push_back(sample);
        while self.samples.len() > limit {
            self.samples.pop_front();
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ServerEvent {
    Task {
        upid: String,
        node: String,
        task_type: String,
        status: String,
        message: String,
        ts: i64,
    },
    Guest {
        vmid: u64,
        name: String,
        guest_kind: String,
        node: String,
        status: String,
        ts: i64,
    },
    Service {
        name: String,
        status: String,
        latency_ms: Option<u64>,
        ts: i64,
    },
    Config {
        services: usize,
        ts: i64,
    },
}

/// Format a duration in a readable way.
pub fn human_duration(seconds: i64) -> String {
    let seconds = seconds.max(0);
    if seconds < 60 {
        return format!("{} s", seconds);
    }
    let minutes = seconds / 60;
    if minutes < 60 {
        return format!("{} min", minutes);
    }
    let hours = minutes / 60;
    let rest = minutes % 60;
    if hours < 24 {
        return format!("{} h {:02}", hours, rest);
    }
    format!("{} j {:02} h", hours / 24, hours % 24)
}

impl AppState {
    pub fn new(config: Arc<Config>, backend: Backend) -> Self {
        let (events, _) = broadcast::channel(256);

        let mut service_configs = config.services.clone();
        if service_configs.is_empty() && backend.is_demo() {
            service_configs = crate::proxmox::demo::demo_services();
        }

        let services = service_configs
            .iter()
            .map(ServiceState::from_config)
            .collect::<Vec<_>>();

        // Deux clients : l'un verifie les certificats (par defaut),
        // l'autre les accepte pour les applications a certificat
        // auto-signe. Le client strict est utilise par defaut : il emporte
        // les cles d'API et les jetons, qui ne doivent pas circuler en
        // clair vers un intrus.
        let strict = reqwest::Client::builder()
            .danger_accept_invalid_certs(false)
            .user_agent(concat!("proxydash/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(15))
            .build()
            .unwrap_or_default();
        let permissive = reqwest::Client::builder()
            .danger_accept_invalid_certs(true)
            .user_agent(concat!("proxydash/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(15))
            .build()
            .unwrap_or_default();

        let stamp = config
            .source_path
            .as_ref()
            .and_then(|path| std::fs::metadata(path).and_then(|m| m.modified()).ok());

        Self {
            config: Arc::new(RwLock::new(config.as_ref().clone())),
            service_configs: Arc::new(RwLock::new(service_configs)),
            backend: Arc::new(std::sync::RwLock::new(backend)),
            proxmox_error: Arc::new(std::sync::RwLock::new(None)),
            rss: crate::metrics::RssCache::default(),
            metrics: Arc::new(RwLock::new(HashMap::new())),
            services: Arc::new(RwLock::new(services)),
            guest_states: Arc::new(RwLock::new(HashMap::new())),
            icons: crate::icon::IconCache::new(),
            guest_cache: Arc::new(tokio::sync::Mutex::new(None)),
            incidents: Arc::new(RwLock::new(Vec::new())),
            transitions: Arc::new(RwLock::new(HashMap::new())),
            history_path: crate::history::path_for(config.source_path.as_deref()),
            http: strict,
            http_insecure: permissive,
            events,
            started_at: Utc::now(),
            config_stamp: Arc::new(Mutex::new(stamp)),
        }
    }

    pub fn emit(&self, event: ServerEvent) {
        let _ = self.events.send(event);
    }

    /// Copie du backend courant, pour l'interroger sans bloquer.
    pub fn backend(&self) -> Backend {
        self.backend
            .read()
            .map(|guard| guard.clone())
            .unwrap_or_else(|_| Backend::unavailable())
    }

    /// Machines du cluster, relues seulement quand le cache a expire.
    pub async fn guests_cached(
        &self,
        ttl: Duration,
    ) -> Result<Vec<crate::proxmox::types::Guest>, AppError> {
        {
            let guard = self.guest_cache.lock().await;
            if let Some((at, guests)) = guard.as_ref() {
                if at.elapsed() < ttl {
                    return Ok(guests.clone());
                }
            }
        }
        let guests = self.backend().guests().await?;
        let mut guard = self.guest_cache.lock().await;
        *guard = Some((std::time::Instant::now(), guests.clone()));
        Ok(guests)
    }

    /// Copie de l'historique courant, prete a etre ecrite sur disque.
    pub async fn history_snapshot(&self) -> crate::history::History {
        let entries = {
            let services = self.services.read().await;
            services
                .iter()
                .map(|service| {
                    crate::history::ServiceHistory::new(
                        &service.name,
                        service.ok_count,
                        service.total_count,
                        &service.buckets,
                        &service.history,
                        &service.widgets,
                    )
                })
                .collect()
        };
        let incidents = { self.incidents.read().await.clone() };
        crate::history::History {
            version: crate::history::FORMAT_VERSION,
            saved_at: now_ts(),
            services: entries,
            incidents,
        }
    }

    /// Restaure l'historique lu sur disque.
    ///
    /// Les compteurs, les seaux de disponibilite et la serie recente
    /// reprennent leur valeur. La derniere sonde est remise a zero : la
    /// supervision reprend immediatement au lieu d'attendre un intervalle
    /// entier. Les incidents d'une application disparue du fichier de
    /// configuration sont oublies.
    pub async fn restore_history(&self, history: crate::history::History) {
        let limit = { self.config.read().await.dashboard.history_limit.min(180) };
        {
            let mut services = self.services.write().await;
            for service in services.iter_mut() {
                let Some(saved) = history
                    .services
                    .iter()
                    .find(|item| item.name == service.name)
                else {
                    continue;
                };
                service.ok_count = saved.ok_count;
                service.total_count = saved.total_count;
                service.uptime_pct = if saved.total_count > 0 {
                    Some(saved.ok_count as f64 / saved.total_count as f64 * 100.0)
                } else {
                    None
                };
                service.buckets = saved.buckets().into_iter().collect();
                // Les series des widgets reprennent leur valeur : le
                // graphique ne repart pas a zero.
                for saved_widget in saved.widgets.iter() {
                    if let Some(widget) = service
                        .widgets
                        .iter_mut()
                        .find(|widget| widget.label == saved_widget.label)
                    {
                        widget.series = saved_widget.series.iter().copied().collect();
                    }
                }
                service.history = saved.series.iter().copied().collect();
                while service.history.len() > limit {
                    service.history.pop_front();
                }
                // La derniere sonde n'est pas rejouee : la supervision
                // reprend immediatement.
                service.last_check = None;
            }
        }
        let names: Vec<String> = {
            self.services
                .read()
                .await
                .iter()
                .map(|service| service.name.clone())
                .collect()
        };
        let mut kept: Vec<Incident> = history
            .incidents
            .into_iter()
            .filter(|incident| names.contains(&incident.service))
            .collect();
        while kept.len() > 1000 {
            kept.remove(0);
        }
        *self.incidents.write().await = kept;
    }

    /// Ecrit l'historique sur disque.
    ///
    /// L'ecriture sort de la boucle d'evenements : elle ne bloque pas la
    /// supervision.
    pub async fn persist_history(&self) -> Result<(), String> {
        let Some(path) = self.history_path.clone() else {
            return Ok(());
        };
        let history = self.history_snapshot().await;
        tokio::task::spawn_blocking(move || crate::history::save(&path, &history))
            .await
            .map_err(|failure| failure.to_string())?
    }

    /// Remplace le backend Proxmox, par exemple apres une connexion.
    pub fn set_backend(&self, backend: Backend) {
        if let Ok(mut guard) = self.backend.write() {
            *guard = backend;
        }
    }

    /// Memoire du processus, en octets.
    pub fn rss_bytes(&self) -> Option<u64> {
        self.rss.get()
    }

    /// Note l'erreur du cluster pour l'afficher dans l'interface.
    pub fn set_proxmox_error(&self, error: Option<String>) {
        if let Ok(mut guard) = self.proxmox_error.write() {
            *guard = error;
        }
    }

    /// Derniere erreur du cluster.
    pub fn proxmox_error(&self) -> Option<String> {
        self.proxmox_error
            .read()
            .ok()
            .and_then(|guard| guard.clone())
    }

    /// Relit le fichier de configuration et applique les changements.
    ///
    /// Le backend Proxmox est reconstruit : ajouter une section [proxmox]
    /// dans le fichier suffit ainsi, sans redemarrage.
    pub async fn reload_from_disk(&self) -> Result<(), crate::error::AppError> {
        let path = { self.config.read().await.source_path.clone() };
        let Some(path) = path else {
            return Err(crate::error::AppError::BadRequest(
                "configuration sans fichier".to_string(),
            ));
        };
        let config = crate::config::Config::from_file(&path)
            .map_err(|e| crate::error::AppError::Internal(e.to_string()))?;
        // apply_config reconstruit deja le backend : le faire ici une
        // seconde fois creait deux clients HTTP a chaque rechargement.
        self.apply_config(std::sync::Arc::new(config)).await;
        Ok(())
    }

    /// Reconstruit le backend Proxmox a partir de la configuration.
    pub async fn rebuild_backend(&self) {
        let config = { self.config.read().await.clone() };
        let backend = if config.proxmox.demo {
            crate::proxmox::Backend::demo()
        } else if config.proxmox.endpoint.trim().is_empty() {
            crate::proxmox::Backend::unavailable()
        } else {
            match crate::proxmox::client::ProxmoxClient::new(&config.proxmox) {
                Ok(client) => crate::proxmox::Backend::Live(client),
                Err(failure) => {
                    tracing::warn!("cluster Proxmox indisponible: {failure}");
                    crate::proxmox::Backend::unavailable()
                }
            }
        };
        self.set_backend(backend);
    }

    /// Apply a new configuration, keeping the history of the services that stay.
    pub async fn apply_config(&self, config: Arc<Config>) {
        let mut configs = config.services.clone();
        if configs.is_empty() && self.backend().is_demo() {
            configs = crate::proxmox::demo::demo_services();
        }

        // Une application dont la facon de lire la version change doit
        // etre relue : sinon l'ancienne version restait affichee jusqu'a
        // une heure apres la modification.
        {
            let previous = self.service_configs.read().await.clone();
            for cfg in &configs {
                let changed = match previous.iter().find(|old| old.name == cfg.name) {
                    Some(old) => {
                        old.version_url != cfg.version_url
                            || old.version_path != cfg.version_path
                            || old.version_header != cfg.version_header
                            || old.url != cfg.url
                            || old.target != cfg.target
                    }
                    None => true,
                };
                if changed {
                    crate::version::forget(&cfg.name);
                }
            }
        }

        {
            let mut guard = self.services.write().await;
            let mut rebuilt: Vec<ServiceState> = Vec::new();
            for cfg in &configs {
                let mut entry = ServiceState::from_config(cfg);
                if let Some(previous) = guard.iter().find(|item| item.name == cfg.name) {
                    entry.status = previous.status.clone();
                    entry.latency_ms = previous.latency_ms;
                    entry.uptime_pct = previous.uptime_pct;
                    entry.ok_count = previous.ok_count;
                    entry.total_count = previous.total_count;
                    entry.history = previous.history.clone();
                    // Les seaux de disponibilite font le heatmap et le
                    // rapport mensuel : sans cette copie, chaque
                    // modification d'une tuile les remettait a zero.
                    entry.buckets = previous.buckets.clone();
                    entry.last_check = previous.last_check;
                    // Les valeurs sont reprises par libelle : par position,
                    // un widget supprime ou deplace affichait la valeur
                    // d'un autre.
                    for widget in entry.widgets.iter_mut() {
                        if let Some(old) = previous
                            .widgets
                            .iter()
                            .find(|candidate| candidate.label == widget.label)
                        {
                            widget.value = old.value.clone();
                            widget.error = old.error.clone();
                        }
                    }
                }
                rebuilt.push(entry);
            }
            *guard = rebuilt;
        }

        {
            let mut guard = self.service_configs.write().await;
            *guard = configs;
        }

        *self.config.write().await = config.as_ref().clone();
        self.rebuild_backend().await;
    }

    /// Reload the configuration file when it changes on disk.
    pub async fn spawn_config_watcher(self) {
        let path = { self.config.read().await.source_path.clone() };
        let Some(path) = path else {
            return;
        };

        let mut ticker = tokio::time::interval(Duration::from_secs(4));
        loop {
            ticker.tick().await;
            let stamp = std::fs::metadata(&path)
                .and_then(|meta| meta.modified())
                .ok();
            {
                let Ok(mut guard) = self.config_stamp.lock() else {
                    return;
                };
                if stamp == *guard {
                    continue;
                }
                *guard = stamp;
            }

            match crate::config::Config::from_file(&path) {
                Ok(config) => {
                    let count = config.services.len();
                    tracing::info!("configuration reloaded from {}", path.display());
                    self.apply_config(Arc::new(config)).await;
                    self.emit(ServerEvent::Config {
                        services: count,
                        ts: now_ts(),
                    });
                }
                Err(e) => tracing::error!("configuration reload failed: {e}"),
            }
        }
    }

    /// Send a daily summary of the outages through the webhook.
    pub async fn spawn_summary(self) {
        let mut ticker = tokio::time::interval(Duration::from_secs(60));
        let mut last_sent: Option<String> = None;
        loop {
            ticker.tick().await;

            let config = { self.config.read().await.notify.clone() };
            if !config.enabled || config.url.trim().is_empty() {
                continue;
            }

            let now = chrono::Local::now();
            if now.hour() != config.summary_hour.min(23) {
                continue;
            }
            let day = now.format("%Y-%m-%d").to_string();
            if last_sent.as_deref() == Some(day.as_str()) {
                continue;
            }
            last_sent = Some(day);

            let since = now - chrono::Duration::hours(24);
            let incidents = { self.incidents.read().await.clone() };
            let services = { self.services.read().await.clone() };
            let recent: Vec<&crate::state::Incident> = incidents
                .iter()
                .filter(|incident| incident.start >= since.timestamp())
                .collect();

            let mut lines = vec![format!(
                "{} service(s) surveilles sur les dernieres 24 h.",
                services.len()
            )];
            if recent.is_empty() {
                lines.push("Aucune panne.".to_string());
            } else {
                for incident in &recent {
                    let duration = incident
                        .duration
                        .unwrap_or_else(|| chrono::Local::now().timestamp() - incident.start);
                    lines.push(format!(
                        "{} : hors ligne pendant {}",
                        incident.service,
                        human_duration(duration)
                    ));
                }
            }

            crate::notify::send(
                &self.http,
                &config,
                "resume",
                "up",
                "Resume Proxydash",
                &lines.join("\n"),
            )
            .await;
        }
    }

    /// Sample the CPU, memory and disk usage of every node every few seconds.
    pub async fn spawn_metrics_collector(self) {
        let mut ticker = tokio::time::interval(Duration::from_secs(5));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            if let Err(e) = self.collect_metrics().await {
                tracing::debug!("metrics collection failed: {e}");
            }
        }
    }

    async fn collect_metrics(&self) -> Result<(), AppError> {
        let nodes = self.backend().nodes().await?;
        for node in &nodes {
            let name = match &node.node {
                Some(n) => n.clone(),
                None => continue,
            };
            let status = match self.backend().node_status(&name).await {
                Ok(s) => s,
                Err(e) => {
                    tracing::debug!("node status {name} failed: {e}");
                    continue;
                }
            };

            let mem_total = status.memory.total.max(1) as f64;
            let disk_total = status.rootfs.total.max(1) as f64;
            let sample = Sample {
                ts: now_ts(),
                cpu: status.cpu.clamp(0.0, 1.0),
                mem: (status.memory.used as f64 / mem_total).clamp(0.0, 1.0),
                disk: (status.rootfs.used as f64 / disk_total).clamp(0.0, 1.0),
                load1: status
                    .loadavg
                    .first()
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(0.0),
            };

            let limit = self.config.read().await.dashboard.history_limit;
            let mut guard = self.metrics.write().await;
            guard.entry(name).or_default().push(sample, limit);
        }
        Ok(())
    }

    /// Watch the guest states and emit an event whenever one changes.
    pub async fn spawn_guest_watcher(self) {
        let mut ticker = tokio::time::interval(Duration::from_secs(6));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            let guests = match self.guests_cached(Duration::from_secs(5)).await {
                Ok(g) => g,
                Err(e) => {
                    tracing::debug!("guest watch failed: {e}");
                    continue;
                }
            };
            let mut guard = self.guest_states.write().await;
            let mut pending: Vec<ServerEvent> = Vec::new();
            for guest in guests {
                let key = (guest.kind.clone(), guest.vmid);
                let previous = guard.get(&key).cloned();
                match previous {
                    Some(previous) if previous != guest.status => {
                        pending.push(ServerEvent::Guest {
                            vmid: guest.vmid,
                            name: guest.name.clone(),
                            guest_kind: guest.kind.clone(),
                            node: guest.node.clone(),
                            status: guest.status.clone(),
                            ts: now_ts(),
                        });
                        guard.insert(key, guest.status.clone());
                    }
                    Some(_) => {}
                    None => {
                        guard.insert(key, guest.status.clone());
                    }
                }
            }
            drop(guard);
            for event in pending {
                self.emit(event);
            }
        }
    }

    /// Emit an event for every task that reaches a final state.
    pub async fn spawn_task_watcher(self) {
        let mut ticker = tokio::time::interval(Duration::from_secs(10));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut seen: Vec<String> = Vec::new();
        loop {
            ticker.tick().await;
            let nodes = match self.backend().nodes().await {
                Ok(n) => n,
                Err(_) => continue,
            };
            let mut fresh = Vec::new();
            for node in nodes {
                let name = match node.node.clone() {
                    Some(n) => n,
                    None => continue,
                };
                let tasks = match self.backend().tasks(&name, 20).await {
                    Ok(t) => t,
                    Err(_) => continue,
                };
                for task in tasks {
                    let running = task.status.as_deref() == Some("running");
                    if !running && !seen.contains(&task.upid) {
                        fresh.push(task);
                    }
                }
            }
            for task in fresh {
                seen.push(task.upid.clone());
                self.emit(ServerEvent::Task {
                    upid: task.upid.clone(),
                    node: task.node.clone(),
                    task_type: task.kind.clone(),
                    status: task.status.clone().unwrap_or_else(|| "unknown".to_string()),
                    message: task.id.clone().unwrap_or_default(),
                    ts: now_ts(),
                });
            }
            if seen.len() > 400 {
                seen.drain(0..seen.len() - 400);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn etat_avec_service(nom: &str) -> AppState {
        let mut config = crate::config::Config::default();
        config.services.push(crate::config::ServiceConfig {
            name: nom.to_string(),
            ..Default::default()
        });
        AppState::new(Arc::new(config), crate::proxmox::Backend::unavailable())
    }

    #[tokio::test]
    async fn un_historique_restaure_les_compteurs_et_les_incidents() {
        let state = etat_avec_service("Demo");
        {
            let mut services = state.services.write().await;
            let service = services.first_mut().expect("application presente");
            service.ok_count = 12;
            service.total_count = 13;
            service.buckets.push_back(crate::services::CheckBucket {
                ts: 1_700_000_000,
                ok: 1,
                total: 1,
            });
            service.buckets.push_back(crate::services::CheckBucket {
                ts: 1_700_000_300,
                ok: 0,
                total: 1,
            });
            service.history.push_back(1.0);
        }
        state.incidents.write().await.push(Incident {
            service: "Demo".to_string(),
            start: 1_700_000_000,
            end: Some(1_700_000_100),
            duration: Some(100),
        });

        let snapshot = state.history_snapshot().await;

        // Un etat neuf, comme apres un redemarrage du service.
        let neuf = etat_avec_service("Demo");
        assert_eq!(neuf.services.read().await[0].total_count, 0);
        neuf.restore_history(snapshot).await;

        let services = neuf.services.read().await;
        assert_eq!(services[0].ok_count, 12);
        assert_eq!(services[0].total_count, 13);
        assert_eq!(services[0].buckets.len(), 2);
        assert_eq!(services[0].buckets[0].ts, 1_700_000_000);
        assert_eq!(services[0].history.len(), 1);
        // La derniere sonde n'est pas rejouee : la supervision reprend
        // immediatement.
        assert!(services[0].last_check.is_none());
        drop(services);
        assert_eq!(neuf.incidents.read().await.len(), 1);
    }

    #[tokio::test]
    async fn un_historique_d_une_application_disparue_est_ignore() {
        let state = etat_avec_service("Demo");
        let mut history = crate::history::History {
            version: crate::history::FORMAT_VERSION,
            saved_at: 0,
            services: Vec::new(),
            incidents: Vec::new(),
        };
        history.services.push(crate::history::ServiceHistory::new(
            "Partie",
            5,
            5,
            &VecDeque::new(),
            &VecDeque::new(),
            &[],
        ));
        history.incidents.push(Incident {
            service: "Partie".to_string(),
            start: 1,
            end: None,
            duration: None,
        });
        state.restore_history(history).await;

        // L'application n'existe plus : son historique n'est pas conserve.
        assert!(state.incidents.read().await.is_empty());
        assert_eq!(state.services.read().await[0].total_count, 0);
    }
}
