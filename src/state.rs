use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Utc};
use serde::Serialize;
use tokio::sync::{broadcast, RwLock};

use crate::checks::CheckState;
use crate::config::Config;
use crate::error::AppError;
use crate::proxmox::Backend;

pub fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub backend: Backend,
    pub metrics: Arc<RwLock<HashMap<String, MetricHistory>>>,
    pub checks: Arc<RwLock<HashMap<String, CheckState>>>,
    pub guest_states: Arc<RwLock<HashMap<(String, u64), String>>>,
    pub events: broadcast::Sender<ServerEvent>,
    pub started_at: DateTime<Utc>,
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
    Check {
        name: String,
        status: String,
        latency_ms: Option<u64>,
        ts: i64,
    },
}

impl AppState {
    pub fn new(config: Arc<Config>, backend: Backend) -> Self {
        let (events, _) = broadcast::channel(256);
        let mut checks = HashMap::new();
        for check in &config.checks {
            checks.insert(check.name.clone(), CheckState::from_config(check));
        }
        if backend.is_demo() && config.checks.is_empty() {
            checks.insert(
                "Homepage".to_string(),
                CheckState::demo("Homepage", "http", "https://nextcloud.lan"),
            );
            checks.insert(
                "Passerelle".to_string(),
                CheckState::demo("Passerelle", "tcp", "192.168.1.1:443"),
            );
            checks.insert(
                "DNS interne".to_string(),
                CheckState::demo("DNS interne", "dns", "nas.lan"),
            );
        }
        Self {
            config,
            backend,
            metrics: Arc::new(RwLock::new(HashMap::new())),
            checks: Arc::new(RwLock::new(checks)),
            guest_states: Arc::new(RwLock::new(HashMap::new())),
            events,
            started_at: Utc::now(),
        }
    }

    pub fn emit(&self, event: ServerEvent) {
        let _ = self.events.send(event);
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
        let nodes = self.backend.nodes().await?;
        for node in &nodes {
            let name = match &node.node {
                Some(n) => n.clone(),
                None => continue,
            };
            let status = match self.backend.node_status(&name).await {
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

            let limit = self.config.dashboard.history_limit;
            let mut guard = self.metrics.write().await;
            guard.entry(name).or_default().push(sample, limit);
        }

        if self.backend.is_demo() && self.config.checks.is_empty() {
            let stamp = now_ts();
            let mut guard = self.checks.write().await;
            for entry in guard.values_mut() {
                let flapping = entry.name == "DNS interne" && (stamp / 180) % 3 == 0;
                entry.status = if flapping { "down".to_string() } else { "up".to_string() };
                entry.message = if flapping {
                    Some("no record".to_string())
                } else {
                    None
                };
                entry.latency_ms = Some(18 + ((stamp * 7 + entry.name.len() as i64 * 23) % 210) as u64);
                entry.last_check = Some(stamp);
                entry.total_count += 1;
                if !flapping {
                    entry.ok_count += 1;
                }
                entry.uptime_pct = Some(entry.ok_count as f64 / entry.total_count as f64 * 100.0);
                entry.history.push(if flapping { 0.0 } else { 1.0 });
                while entry.history.len() > 120 {
                    entry.history.remove(0);
                }
            }
        }
        Ok(())
    }

    /// Watch the guest states and emit an event whenever one changes.
    pub async fn spawn_guest_watcher(self) {
        let mut ticker = tokio::time::interval(Duration::from_secs(6));
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            let guests = match self.backend.guests().await {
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
            let nodes = match self.backend.nodes().await {
                Ok(n) => n,
                Err(_) => continue,
            };
            let mut fresh = Vec::new();
            for node in nodes {
                let name = match node.node.clone() {
                    Some(n) => n,
                    None => continue,
                };
                let tasks = match self.backend.tasks(&name, 20).await {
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
