use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::config::CheckConfig;
use crate::state::{AppState, ServerEvent};

fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

#[derive(Debug, Clone, Serialize)]
pub struct CheckState {
    pub name: String,
    pub kind: String,
    pub target: String,
    pub status: String,
    pub latency_ms: Option<u64>,
    pub message: Option<String>,
    pub last_check: Option<i64>,
    pub uptime_pct: Option<f64>,
    pub history: Vec<f64>,
    pub ok_count: u64,
    pub total_count: u64,
    pub interval_seconds: u64,
    #[serde(skip)]
    pub next_due: Instant,
}

impl CheckState {
    /// A synthetic service used by the demo backend.
    pub fn demo(name: &str, kind: &str, target: &str) -> Self {
        Self {
            name: name.to_string(),
            kind: kind.to_string(),
            target: target.to_string(),
            status: "up".to_string(),
            latency_ms: Some(42),
            message: None,
            last_check: Some(now_ts()),
            uptime_pct: Some(99.9),
            history: vec![1.0; 40],
            ok_count: 40,
            total_count: 40,
            interval_seconds: 60,
            next_due: Instant::now(),
        }
    }

    pub fn from_config(cfg: &CheckConfig) -> Self {
        let target = match cfg.kind.to_lowercase().as_str() {
            "tcp" => format!("{}:{}", cfg.host.clone().unwrap_or_default(), cfg.port.unwrap_or(0)),
            "dns" => cfg.host.clone().unwrap_or_default(),
            _ => cfg.url.clone().unwrap_or_default(),
        };
        Self {
            name: cfg.name.clone(),
            kind: cfg.kind.clone(),
            target,
            status: "pending".to_string(),
            latency_ms: None,
            message: None,
            last_check: None,
            uptime_pct: None,
            history: Vec::new(),
            ok_count: 0,
            total_count: 0,
            interval_seconds: cfg.interval_seconds.max(5),
            next_due: Instant::now(),
        }
    }

    fn apply(&mut self, result: ProbeResult, limit: usize) -> bool {
        let changed = self.status != "pending" && self.status != result.status;
        self.status = result.status;
        self.latency_ms = result.latency_ms;
        self.message = result.message;
        self.last_check = Some(now_ts());
        self.total_count += 1;
        if self.status == "up" {
            self.ok_count += 1;
        }
        self.uptime_pct = Some(self.ok_count as f64 / self.total_count as f64 * 100.0);
        self.history.push(if self.status == "up" { 1.0 } else { 0.0 });
        while self.history.len() > limit {
            self.history.remove(0);
        }
        changed
    }
}

#[derive(Debug, Clone)]
struct ProbeResult {
    status: String,
    latency_ms: Option<u64>,
    message: Option<String>,
}

impl ProbeResult {
    fn up(latency_ms: u64) -> Self {
        Self {
            status: "up".to_string(),
            latency_ms: Some(latency_ms),
            message: None,
        }
    }

    fn down(message: impl Into<String>) -> Self {
        Self {
            status: "down".to_string(),
            latency_ms: None,
            message: Some(message.into()),
        }
    }
}

async fn probe(client: &reqwest::Client, cfg: &CheckConfig) -> ProbeResult {
    let timeout = Duration::from_millis(cfg.timeout_ms.max(500));
    match cfg.kind.to_lowercase().as_str() {
        "tcp" => {
            let host = cfg.host.clone().unwrap_or_default();
            let port = cfg.port.unwrap_or(0);
            let started = Instant::now();
            match tokio::time::timeout(
                timeout,
                tokio::net::TcpStream::connect((host.clone(), port)),
            )
            .await
            {
                Ok(Ok(_stream)) => ProbeResult::up(started.elapsed().as_millis() as u64),
                Ok(Err(e)) => ProbeResult::down(e.to_string()),
                Err(_) => ProbeResult::down("timeout"),
            }
        }
        "dns" => {
            let host = cfg.host.clone().unwrap_or_default();
            let started = Instant::now();
            match tokio::time::timeout(timeout, tokio::net::lookup_host((host.clone(), 0))).await {
                Ok(Ok(mut addrs)) => {
                    if addrs.next().is_some() {
                        ProbeResult::up(started.elapsed().as_millis() as u64)
                    } else {
                        ProbeResult::down("no record")
                    }
                }
                Ok(Err(e)) => ProbeResult::down(e.to_string()),
                Err(_) => ProbeResult::down("timeout"),
            }
        }
        "http" => {
            let url = cfg.url.clone().unwrap_or_default();
            let method = cfg
                .method
                .clone()
                .unwrap_or_else(|| "GET".to_string())
                .to_uppercase();
            let method = reqwest::Method::from_bytes(method.as_bytes()).unwrap_or(reqwest::Method::GET);
            let expected = cfg.expect_status.unwrap_or(200);
            let started = Instant::now();
            match tokio::time::timeout(timeout, client.request(method, &url).send()).await {
                Ok(Ok(response)) => {
                    let code = response.status().as_u16();
                    let latency = started.elapsed().as_millis() as u64;
                    if code == expected {
                        ProbeResult::up(latency)
                    } else {
                        ProbeResult {
                            status: "down".to_string(),
                            latency_ms: Some(latency),
                            message: Some(format!("HTTP {code} instead of {expected}")),
                        }
                    }
                }
                Ok(Err(e)) => ProbeResult::down(e.to_string()),
                Err(_) => ProbeResult::down("timeout"),
            }
        }
        other => ProbeResult {
            status: "unknown".to_string(),
            latency_ms: None,
            message: Some(format!("unsupported check kind: {other}")),
        },
    }
}

/// Background task probing every configured service on its own interval.
pub fn spawn_monitor(state: AppState) {
    tokio::spawn(async move {
        let client = match reqwest::Client::builder()
            .danger_accept_invalid_certs(true)
            .user_agent(concat!("proxydash/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(30))
            .build()
        {
            Ok(client) => client,
            Err(e) => {
                tracing::error!("cannot build check client: {e}");
                return;
            }
        };

        let mut ticker = tokio::time::interval(Duration::from_secs(3));
        loop {
            ticker.tick().await;
            let configs = state.config.checks.clone();
            if configs.is_empty() {
                continue;
            }

            let mut due: Vec<CheckConfig> = Vec::new();
            {
                let mut guard = state.checks.write().await;
                for cfg in &configs {
                    let now = Instant::now();
                    if let Some(entry) = guard.get_mut(&cfg.name) {
                        if entry.next_due <= now {
                            entry.next_due = now + Duration::from_secs(entry.interval_seconds);
                            due.push(cfg.clone());
                        }
                    }
                }
            }

            if due.is_empty() {
                continue;
            }

            let handles = due.into_iter().map(|cfg| {
                let client = client.clone();
                async move {
                    let result = probe(&client, &cfg).await;
                    (cfg, result)
                }
            });
            let results = futures_util::future::join_all(handles).await;

            let mut events = Vec::new();
            {
                let mut guard = state.checks.write().await;
                for (cfg, result) in results {
                    if let Some(entry) = guard.get_mut(&cfg.name) {
                        if entry.apply(result, 120) {
                            events.push((
                                entry.name.clone(),
                                entry.status.clone(),
                                entry.latency_ms,
                            ));
                        }
                    }
                }
            }

            for (name, status, latency_ms) in events {
                state.emit(ServerEvent::Check {
                    name,
                    status,
                    latency_ms,
                    ts: now_ts(),
                });
            }
        }
    });
}
