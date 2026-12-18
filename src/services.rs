use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;

use crate::config::{ServiceConfig, WidgetConfig};
use crate::state::{AppState, ServerEvent};

pub fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// A live value displayed on a tile.
#[derive(Debug, Clone, Serialize)]
pub struct WidgetState {
    pub label: String,
    pub value: Option<String>,
    pub unit: Option<String>,
    pub error: Option<String>,
    #[serde(skip)]
    pub next_due: Instant,
}

/// A tile: one application, its status and its widgets.
#[derive(Debug, Clone, Serialize)]
pub struct ServiceState {
    pub name: String,
    pub url: Option<String>,
    pub icon: Option<String>,
    pub group: String,
    pub description: Option<String>,
    pub tags: Vec<String>,
    pub status: String,
    pub latency_ms: Option<u64>,
    pub uptime_pct: Option<f64>,
    pub message: Option<String>,
    pub last_check: Option<i64>,
    pub history: Vec<f64>,
    pub ok_count: u64,
    pub total_count: u64,
    pub widgets: Vec<WidgetState>,
    /// Version of the application, read from its API when configured.
    pub version: Option<String>,
    /// True when the application reports that an update is available.
    pub update_available: Option<bool>,
    #[serde(skip)]
    pub next_due: Instant,
    #[serde(skip)]
    pub interval_seconds: u64,
}

impl ServiceState {
    pub fn from_config(cfg: &ServiceConfig) -> Self {
        let widgets = cfg
            .widgets
            .iter()
            .map(|widget| WidgetState {
                label: widget.label.clone(),
                value: None,
                unit: widget.unit.clone(),
                error: None,
                next_due: Instant::now(),
            })
            .collect();

        Self {
            name: cfg.name.clone(),
            url: cfg.url.clone(),
            icon: cfg.icon.clone(),
            group: cfg.group.clone(),
            description: cfg.description.clone(),
            tags: cfg.tags.clone(),
            status: "pending".to_string(),
            latency_ms: None,
            uptime_pct: None,
            message: None,
            last_check: None,
            history: Vec::new(),
            ok_count: 0,
            total_count: 0,
            widgets,
            version: None,
            update_available: None,
            next_due: Instant::now(),
            interval_seconds: cfg.interval_seconds.max(5),
        }
    }

    fn apply_probe(&mut self, outcome: Probe, limit: usize) -> bool {
        let changed = self.status != "pending" && self.status != outcome.status;
        self.status = outcome.status;
        self.latency_ms = outcome.latency_ms;
        self.message = outcome.message;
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
struct Probe {
    status: String,
    latency_ms: Option<u64>,
    message: Option<String>,
}

impl Probe {
    fn up(latency_ms: u64) -> Self {
        Self {
            status: "up".to_string(),
            latency_ms: Some(latency_ms),
            message: None,
        }
    }

    /// The service answers but asks for credentials: it is alive, not broken.
    fn protected(latency_ms: u64) -> Self {
        Self {
            status: "up".to_string(),
            latency_ms: Some(latency_ms),
            message: Some("acces protege (401/403)".to_string()),
        }
    }

    fn down(message: impl Into<String>) -> Self {
        Self {
            status: "down".to_string(),
            latency_ms: None,
            message: Some(message.into()),
        }
    }

    fn skipped() -> Self {
        Self {
            status: "none".to_string(),
            latency_ms: None,
            message: None,
        }
    }
}

async fn probe(client: &reqwest::Client, cfg: &ServiceConfig) -> Probe {
    let kind = cfg.check.clone().unwrap_or_default().to_lowercase();
    let timeout = Duration::from_millis(cfg.timeout_ms.max(500));
    let target = cfg.target.clone().unwrap_or_default();

    match kind.as_str() {
        "" | "none" => Probe::skipped(),
        "tcp" => {
            let (host, port) = match target.rsplit_once(':') {
                Some((host, port)) => (host.to_string(), port.parse::<u16>().unwrap_or(0)),
                None => (target.clone(), 0),
            };
            let started = Instant::now();
            match tokio::time::timeout(timeout, tokio::net::TcpStream::connect((host.clone(), port))).await
            {
                Ok(Ok(_stream)) => Probe::up(started.elapsed().as_millis() as u64),
                Ok(Err(e)) => Probe::down(e.to_string()),
                Err(_) => Probe::down("timeout"),
            }
        }
        "dns" => {
            let started = Instant::now();
            match tokio::time::timeout(timeout, tokio::net::lookup_host((target.clone(), 0))).await {
                Ok(Ok(mut addrs)) => {
                    if addrs.next().is_some() {
                        Probe::up(started.elapsed().as_millis() as u64)
                    } else {
                        Probe::down("no record")
                    }
                }
                Ok(Err(e)) => Probe::down(e.to_string()),
                Err(_) => Probe::down("timeout"),
            }
        }
        "http" | "https" => {
            let started = Instant::now();
            let mut request = client.get(&target);
            if let Some(credentials) = &cfg.auth {
                request = request.header(
                    reqwest::header::AUTHORIZATION,
                    crate::util::basic_auth_value(credentials),
                );
            }
            match tokio::time::timeout(timeout, request.send()).await {
                Ok(Ok(response)) => {
                    let code = response.status().as_u16();
                    let latency = started.elapsed().as_millis() as u64;
                    let expected = cfg.expect_status.unwrap_or(200);
                    if code == 401 || code == 403 {
                        Probe::protected(latency)
                    } else if code == expected {
                        Probe::up(latency)
                    } else {
                        Probe {
                            status: "down".to_string(),
                            latency_ms: Some(latency),
                            message: Some(format!("HTTP {code} instead of {expected}")),
                        }
                    }
                }
                Ok(Err(e)) => Probe::down(e.to_string()),
                Err(_) => Probe::down("timeout"),
            }
        }
        other => Probe::down(format!("unsupported check kind: {other}")),
    }
}

/// Synthetic probe used by the demo backend, so the demo shows a healthy stack
/// with the occasional outage.
fn demo_probe(cfg: &ServiceConfig, stamp: u64) -> Probe {
    let kind = cfg.check.clone().unwrap_or_default().to_lowercase();
    if kind.is_empty() || kind == "none" {
        return Probe::skipped();
    }
    let seed: u64 = cfg.name.bytes().map(|b| b as u64).sum();
    if (stamp / 240 + seed) % 13 == 0 {
        return Probe::down("connexion refusee (simulation)");
    }
    Probe::up(12 + ((stamp * 7 + seed) % 180) as u64)
}

/// Read a dot separated path inside a JSON payload.
///
/// The special segment "length" returns the number of elements of an array or
/// of the keys of an object, which covers "how many items" widgets.
pub fn extract_json_path(value: &serde_json::Value, path: &str) -> Option<String> {
    if path.is_empty() {
        return Some(value_to_string(value));
    }
    let mut current = value;
    for part in path.split('.') {
        if part == "length" {
            let count = match current {
                serde_json::Value::Array(items) => items.len(),
                serde_json::Value::Object(map) => map.len(),
                serde_json::Value::String(text) => text.chars().count(),
                _ => return None,
            };
            return Some(count.to_string());
        }
        current = match current {
            serde_json::Value::Object(map) => map.get(part)?,
            serde_json::Value::Array(items) => {
                let index: usize = part.parse().ok()?;
                items.get(index)?
            }
            _ => return None,
        };
    }
    Some(value_to_string(current))
}

fn value_to_string(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(text) => text.clone(),
        serde_json::Value::Number(number) => number.to_string(),
        serde_json::Value::Bool(flag) => flag.to_string(),
        serde_json::Value::Null => "-".to_string(),
        other => other.to_string(),
    }
}

async fn fetch_widget(
    client: &reqwest::Client,
    cfg: &WidgetConfig,
) -> (Option<String>, Option<String>) {
    let timeout = Duration::from_millis(cfg.timeout_ms.max(500));
    let mut request = client.get(&cfg.url);
    if let Some(header) = &cfg.header {
        if let Some((name, value)) = header.split_once(':') {
            request = request.header(name.trim(), value.trim());
        }
    }
    if let Some(credentials) = &cfg.auth {
        request = request.header(
            reqwest::header::AUTHORIZATION,
            crate::util::basic_auth_value(credentials),
        );
    }

    match tokio::time::timeout(timeout, request.send()).await {
        Ok(Ok(response)) => {
            if !response.status().is_success() {
                return (None, Some(format!("HTTP {}", response.status().as_u16())));
            }
            let body = match response.text().await {
                Ok(body) => body,
                Err(e) => return (None, Some(e.to_string())),
            };
            match serde_json::from_str::<serde_json::Value>(&body) {
                Ok(payload) => {
                    let value = match &cfg.json_path {
                        Some(path) => extract_json_path(&payload, path),
                        None => Some(value_to_string(&payload)),
                    };
                    match value {
                        Some(text) => (Some(text), None),
                        None => (None, Some("cle absente".to_string())),
                    }
                }
                // Not JSON: a plain text endpoint is a valid widget too.
                Err(_) => {
                    let text = body.trim().replace('\n', " ");
                    if text.is_empty() {
                        (None, Some("reponse vide".to_string()))
                    } else {
                        let trimmed: String = text.chars().take(80).collect();
                        (Some(trimmed), None)
                    }
                }
            }
        }
        Ok(Err(e)) => (None, Some(e.to_string())),
        Err(_) => (None, Some("timeout".to_string())),
    }
}

/// Synthetic widget value used by the demo backend.
fn demo_widget_value(label: &str, index: usize) -> String {
    let seed = (label.len() as u64 * 7 + index as u64 * 13) % 90;
    match label.to_lowercase().as_str() {
        l if l.contains("session") => (seed % 7).to_string(),
        l if l.contains("file") => format!("{}", 1200 + seed * 13),
        l if l.contains("queue") || l.contains("torrent") => (seed % 5).to_string(),
        l if l.contains("disk") || l.contains("espace") => format!("{}.{} Go", seed / 10, seed % 10),
        l if l.contains("uptime") => format!("{} j", 3 + seed % 40),
        l if l.contains("temp") || l.contains("cpu") => format!("{} °C", 30 + seed % 25),
        l if l.contains("docker") || l.contains("container") => (seed % 18).to_string(),
        _ => format!("{}", seed),
    }
}

/// Paths tried when the version field is not given explicitly.
const VERSION_PATHS: [&str; 8] = [
    "version",
    "Version",
    "versionstring",
    "tag_name",
    "productVersion",
    "data.version",
    "ocs.data.versionstring",
    "serverVersion",
];

const UPDATE_PATHS: [&str; 4] = [
    "updateAvailable",
    "UpdateAvailable",
    "update_available",
    "data.updateAvailable",
];

/// Extract the version of an application from its JSON answer.
pub fn extract_version(payload: &serde_json::Value, path: Option<&str>) -> Option<String> {
    if let Some(path) = path {
        return extract_json_path(payload, path).filter(|value| !value.is_empty());
    }
    for candidate in VERSION_PATHS {
        if let Some(value) = extract_json_path(payload, candidate) {
            if !value.is_empty() && value != "-" {
                return Some(value);
            }
        }
    }
    None
}

/// Extract the "an update is available" flag from an application answer.
pub fn extract_update(payload: &serde_json::Value, path: Option<&str>) -> Option<bool> {
    if let Some(path) = path {
        return extract_json_path(payload, path).and_then(|value| match value.to_lowercase().as_str() {
            "true" => Some(true),
            "false" => Some(false),
            _ => None,
        });
    }
    for candidate in UPDATE_PATHS {
        if let Some(value) = extract_json_path(payload, candidate) {
            return match value.to_lowercase().as_str() {
                "true" => Some(true),
                "false" => Some(false),
                _ => None,
            };
        }
    }
    None
}

/// Read the version and update status of an application.
async fn fetch_version(client: &reqwest::Client, cfg: &ServiceConfig) -> (Option<String>, Option<bool>) {
    let url = match &cfg.version_url {
        Some(url) => url,
        None => return (None, None),
    };
    let timeout = Duration::from_millis(cfg.timeout_ms.max(500));
    let mut request = client.get(url);
    if let Some(header) = &cfg.version_header {
        if let Some((name, value)) = header.split_once(':') {
            request = request.header(name.trim(), value.trim());
        }
    }

    match tokio::time::timeout(timeout, request.send()).await {
        Ok(Ok(response)) => {
            if !response.status().is_success() {
                return (None, None);
            }
            let body = match response.text().await {
                Ok(body) => body,
                Err(_) => return (None, None),
            };
            let payload: serde_json::Value = match serde_json::from_str(&body) {
                Ok(payload) => payload,
                Err(_) => return (None, None),
            };
            (
                extract_version(&payload, cfg.version_path.as_deref()),
                extract_update(&payload, cfg.update_path.as_deref()),
            )
        }
        _ => (None, None),
    }
}

/// Background task probing every service and refreshing its widgets.
pub fn spawn_monitor(state: AppState) {
    tokio::spawn(async move {
        let client = state.http.clone();

        let demo = state.backend.is_demo();
        let mut ticker = tokio::time::interval(Duration::from_secs(3));
        loop {
            ticker.tick().await;

            let configs = state.service_configs.read().await.clone();
            if configs.is_empty() {
                continue;
            }

            let mut due: Vec<ServiceConfig> = Vec::new();
            {
                let mut guard = state.services.write().await;
                for cfg in configs.iter() {
                    let now = Instant::now();
                    if let Some(entry) = guard.iter_mut().find(|s| s.name == cfg.name) {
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
                    let outcome = if demo {
                        demo_probe(&cfg, now_ts() as u64)
                    } else {
                        probe(&client, &cfg).await
                    };
                    let (version, update) = if demo {
                        (None, None)
                    } else {
                        fetch_version(&client, &cfg).await
                    };
                    (cfg, outcome, version, update)
                }
            });
            let results = futures_util::future::join_all(handles).await;

            let mut events: Vec<(String, String, Option<u64>)> = Vec::new();
            {
                let mut guard = state.services.write().await;
                for (cfg, outcome, version, update) in results {
                    if let Some(entry) = guard.iter_mut().find(|s| s.name == cfg.name) {
                        let limit = state.config.read().await.dashboard.history_limit.min(180);
                        if version.is_some() {
                            entry.version = version;
                        }
                        if update.is_some() {
                            entry.update_available = update;
                        }
                        if entry.apply_probe(outcome, limit) {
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
                state.emit(ServerEvent::Service {
                    name,
                    status,
                    latency_ms,
                    ts: now_ts(),
                });
            }

            // Widgets are refreshed on their own schedule.
            let widget_jobs = {
                let mut jobs = Vec::new();
                let mut guard = state.services.write().await;
                for (index, service) in guard.iter_mut().enumerate() {
                    let now = Instant::now();
                    for (widget_index, widget) in service.widgets.iter_mut().enumerate() {
                        if widget.next_due > now {
                            continue;
                        }
                        let cfg = configs
                            .iter()
                            .find(|c| c.name == service.name)
                            .and_then(|c| c.widgets.get(widget_index))
                            .cloned();
                        if let Some(cfg) = cfg {
                            widget.next_due = now + Duration::from_secs(cfg.interval_seconds.max(10));
                            jobs.push((index, widget_index, cfg));
                        }
                    }
                }
                jobs
            };

            for (index, widget_index, cfg) in widget_jobs {
                let (value, error) = if demo {
                    (Some(demo_widget_value(&cfg.label, widget_index)), None)
                } else {
                    fetch_widget(&client, &cfg).await
                };
                let mut guard = state.services.write().await;
                if let Some(service) = guard.get_mut(index) {
                    if let Some(widget) = service.widgets.get_mut(widget_index) {
                        widget.value = value;
                        widget.error = error;
                    }
                }
            }
        }
    });
}
