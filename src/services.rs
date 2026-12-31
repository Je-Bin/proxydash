use std::collections::VecDeque;
use std::sync::OnceLock;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use chrono::Datelike;
use serde::{Deserialize, Serialize};

use crate::config::{ServiceConfig, WidgetConfig};
use crate::state::{AppState, ServerEvent};

/// Nombre de releves conserves par widget.
const WIDGET_SERIES_MAX: usize = 60;

/// Nombre d'essais supplementaires quand la sonde expire.
///
/// Une application qui dort peut mettre plus de temps a repondre que le
/// delai de la sonde : le second essai tombe sur un serveur rechauffe et
/// evite la panne fantome.
const PROBE_RETRIES: u8 = 1;

/// Trente-deux jours de seaux de cinq minutes.
///
/// La retention couvre un mois entier : le rapport mensuel mesure un mois,
/// pas la semaine qui precedait le redemarrage.
pub const MAX_BUCKETS: usize = crate::history::MAX_BUCKETS;

/// Number of redirections a probe is allowed to follow.
const MAX_REDIRECTS: usize = 3;

/// Build a client for the probes.
///
/// The probes do not follow the redirections by themselves : the probe
/// follows them one by one, with a bounded count.
fn build_probe_client(insecure: bool) -> reqwest::Client {
    reqwest::Client::builder()
        .danger_accept_invalid_certs(insecure)
        .redirect(reqwest::redirect::Policy::none())
        .user_agent(concat!("proxydash/", env!("CARGO_PKG_VERSION")))
        .timeout(Duration::from_secs(15))
        .build()
        .unwrap_or_default()
}

/// Strict client, used by default: the certificates are verified.
///
/// The dashboard carries API keys, they must not travel in clear.
pub(crate) fn strict_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::Client::builder()
            .user_agent(concat!("proxydash/", env!("CARGO_PKG_VERSION")))
            .timeout(Duration::from_secs(15))
            .build()
            .unwrap_or_default()
    })
}

/// Strict client used by the probes.
fn strict_probe_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| build_probe_client(false))
}

/// Client used by the probes for an application that accepts a self
/// signed certificate.
fn insecure_probe_client() -> &'static reqwest::Client {
    static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
    CLIENT.get_or_init(|| build_probe_client(true))
}

/// Client used to probe an application.
///
/// The strict client is the default; the permissive one is only used
/// when the application explicitly accepts a self signed certificate.
fn probe_client(cfg: &ServiceConfig) -> &'static reqwest::Client {
    if cfg.verify_tls == Some(false) {
        insecure_probe_client()
    } else {
        strict_probe_client()
    }
}

/// Client used to read the data of an application.
///
/// The strict client is the default; the permissive one is only used
/// when the application explicitly accepts a self signed certificate.
fn client_for<'a>(state: &'a AppState, cfg: &ServiceConfig) -> &'a reqwest::Client {
    if cfg.verify_tls == Some(false) {
        &state.http_insecure
    } else {
        &state.http
    }
}

/// Compute the next address to follow after a redirection.
///
/// Only web addresses are followed and their number is bounded : a
/// service must not send the dashboard to a local file.
fn redirect_target(current: &str, location: &str, redirects: usize) -> Option<String> {
    if redirects >= MAX_REDIRECTS {
        return None;
    }
    let next = reqwest::Url::parse(current).ok()?.join(location).ok()?;
    if next.scheme() != "http" && next.scheme() != "https" {
        return None;
    }
    Some(next.to_string())
}

pub fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Nettoie un message d'erreur avant de l'afficher ou de l'envoyer.
///
/// Les erreurs de reqwest contiennent l'URL complete : une cle d'API ou
/// un jeton passes en parametre apparaitrait dans la reponse JSON
/// envoyee au navigateur.
pub(crate) fn sanitize_error(message: &str) -> String {
    let mut cleaned = String::with_capacity(message.len());
    let mut rest = message;
    // Les deux formes sont cherchees et la plus proche est retenue :
    // tester "https://" seulement quand "http://" est absent laissait
    // passer une URL https placee avant une URL http, et donc sa chaine
    // de requete.
    while let Some(position) = rest
        .find("http://")
        .into_iter()
        .chain(rest.find("https://"))
        .min()
    {
        let (head, tail) = rest.split_at(position);
        cleaned.push_str(head);
        let end = tail
            .find(|c: char| c.is_whitespace() || c == '"' || c == '\'')
            .unwrap_or(tail.len());
        let url = &tail[..end];
        let after_scheme = url.find("://").map(|index| index + 3).unwrap_or(0);
        let host_end = url[after_scheme..]
            .find('/')
            .map(|index| after_scheme + index)
            .unwrap_or(url.len());
        cleaned.push_str(&url[..host_end]);
        cleaned.push_str("/...");
        rest = &tail[end..];
    }
    cleaned.push_str(rest);
    cleaned.chars().take(240).collect()
}

/// Plafond d'octets pour le corps d'une reponse de widget ou de version.
pub(crate) const MAX_BODY_BYTES: usize = 1024 * 1024;

/// Lit le corps d'une reponse sous un delai et un plafond d'octets.
///
/// Le delai configure ne couvrait que l'envoi de la requete : la lecture du
/// corps pouvait retenir le tour de supervision bien plus longtemps et
/// charger une reponse sans limite en memoire. Le corps est lu par morceaux,
/// comme celui des icones.
pub(crate) async fn read_body_limited(
    response: reqwest::Response,
    timeout: Duration,
    max_bytes: usize,
) -> Result<String, String> {
    let read = async {
        let mut response = response;
        let mut data: Vec<u8> = Vec::new();
        loop {
            match response.chunk().await {
                Ok(Some(chunk)) => {
                    if data.len() + chunk.len() > max_bytes {
                        return Err("reponse trop volumineuse".to_string());
                    }
                    data.extend_from_slice(&chunk);
                }
                Ok(None) => break,
                Err(e) => return Err(sanitize_error(&e.to_string())),
            }
        }
        Ok(String::from_utf8_lossy(&data).to_string())
    };
    match tokio::time::timeout(timeout, read).await {
        Ok(result) => result,
        Err(_) => Err("timeout".to_string()),
    }
}

/// A live value displayed on a tile.
/// A virtual machine or container backing an application.
#[derive(Debug, Clone, Serialize)]
pub struct GuestRef {
    pub vmid: u64,
    pub kind: String,
    pub node: String,
    pub name: String,
}

/// Five minute bucket used to draw the availability heatmap.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckBucket {
    pub ts: i64,
    pub ok: u32,
    pub total: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct WidgetState {
    pub label: String,
    pub value: Option<String>,
    pub unit: Option<String>,
    pub error: Option<String>,
    /// Last values of the widget, oldest first.
    ///
    /// The series is what the tile draws as a sparkline, and what tells
    /// that a value is climbing.
    pub series: VecDeque<f64>,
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
    /// Recent probes, oldest first. A deque keeps the removal of the
    /// oldest value cheap.
    pub history: VecDeque<f64>,
    /// Availability buckets, five minutes each, thirty-two days of history.
    /// They stay on the server: the heatmap is computed there and the
    /// browser only receives the finished grid.
    #[serde(skip)]
    pub buckets: VecDeque<CheckBucket>,
    pub ok_count: u64,
    pub total_count: u64,
    /// Consecutive failures, used by the failure threshold.
    ///
    /// A service that fails once is not necessarily down: the threshold
    /// decides how many failures in a row confirm the outage.
    pub consecutive_failures: u32,
    pub widgets: Vec<WidgetState>,
    /// Version of the application, read from its API when configured.
    pub version: Option<String>,
    /// Latest version published upstream, used to detect updates.
    pub version_latest: Option<String>,
    /// Where the version was read from.
    pub version_source: Option<String>,
    /// True when the application reports that an update is available.
    pub update_available: Option<bool>,
    /// Proxmox guest hosting this application, when one is configured.
    pub guest: Option<GuestRef>,
    /// Number of Home Assistant objects in trouble.
    pub ha_problems: Option<usize>,
    /// Total number of Home Assistant objects.
    pub ha_entities: Option<usize>,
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
                series: VecDeque::new(),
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
            history: VecDeque::new(),
            buckets: VecDeque::new(),
            ok_count: 0,
            total_count: 0,
            consecutive_failures: 0,
            widgets,
            version: None,
            version_latest: None,
            version_source: None,
            update_available: None,
            guest: None,
            ha_problems: None,
            ha_entities: None,
            next_due: Instant::now(),
            interval_seconds: cfg.interval_seconds.max(5),
        }
    }

    fn apply_probe(&mut self, outcome: Probe, limit: usize, threshold: u32) -> bool {
        // Une sonde ignoree ne dit rien de l'etat du service : elle ne
        // doit pas compter comme un echec dans la disponibilite, et elle ne
        // doit pas non plus effacer un etat deja mesure. Sinon une
        // application en panne dont la sonde est desactivee passait a
        // "none" alors que son incident restait ouvert.
        if outcome.status == "none" {
            if self.total_count == 0 && self.status == "pending" {
                // Jamais sondee : l'application est affichee sans
                // surveillance.
                self.status = "none".to_string();
            }
            return false;
        }
        // Un echec isole ne prouve rien : il faut plusieurs echecs
        // consecutifs pour declarer le service hors ligne. Le seuil evite
        // la panne fantome d'un service qui met du temps a repondre.
        if outcome.status != "up" {
            self.consecutive_failures += 1;
            if self.consecutive_failures < threshold.max(1) {
                // L'echec n'est pas confirme : l'etat ne change pas, la
                // disponibilite non plus, aucun incident n'est ouvert.
                self.latency_ms = outcome.latency_ms;
                self.message = outcome.message;
                self.last_check = Some(now_ts());
                return false;
            }
        } else {
            // Le moindre succes confirme le retour.
            self.consecutive_failures = 0;
        }
        let measured = true;
        let previous = self.status.clone();
        // Le tout premier controle ne compte que si le service est deja
        // tombe : un service qui repond a la premiere sonde ne vient pas
        // de revenir. Un service ignore puis tombe est bien en panne.
        let changed = if outcome.status == "down" {
            previous != "down"
        } else if outcome.status == "up" {
            previous == "down"
        } else {
            false
        };
        self.status = outcome.status;
        self.latency_ms = outcome.latency_ms;
        self.message = outcome.message;
        self.last_check = Some(now_ts());
        if measured {
            self.total_count += 1;
            if self.status == "up" {
                self.ok_count += 1;
            }
            self.uptime_pct = Some(self.ok_count as f64 / self.total_count as f64 * 100.0);
            let ok = self.status == "up";
            self.history.push_back(if ok { 1.0 } else { 0.0 });
            while self.history.len() > limit {
                self.history.pop_front();
            }

            let bucket = now_ts() / 300 * 300;
            let mut push = true;
            if let Some(last) = self.buckets.back_mut() {
                if last.ts == bucket {
                    last.total += 1;
                    if ok {
                        last.ok += 1;
                    }
                    push = false;
                }
            }
            if push {
                self.buckets.push_back(CheckBucket {
                    ts: bucket,
                    ok: if ok { 1 } else { 0 },
                    total: 1,
                });
            }
            while self.buckets.len() > MAX_BUCKETS {
                self.buckets.pop_front();
            }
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

/// Parse the round trip time out of a ping output.
///
/// Le separateur decimal depend de la locale du systeme : la virgule
/// doit etre lue comme un point. Certaines versions de ping ecrivent
/// "time<1ms" quand la reponse est trop rapide, et d'autres donnent la
/// mesure en secondes.
fn parse_ping_time(text: &str) -> Option<u64> {
    let index = text
        .find("time=")
        .map(|index| index + 5)
        .or_else(|| text.find("time<").map(|index| index + 5))?;
    let rest = text[index..].trim_start();
    let end = rest.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == ','))?;
    let raw = &rest[..end];
    if raw.is_empty() {
        return None;
    }
    let value: f64 = raw.replace(',', ".").parse().ok()?;
    let unit = rest[end..].trim_start();
    let millis = if unit.starts_with('s') && !unit.starts_with("ms") {
        value * 1000.0
    } else {
        value
    };
    Some(millis.round() as u64)
}

/// Measure the ICMP round trip time with the system ping.
async fn icmp_ping(host: &str, timeout_ms: u64) -> Result<u64, String> {
    if host.is_empty() {
        return Err("cible manquante".to_string());
    }
    // Une cible qui commence par un tiret serait lue comme une option
    // par la commande ping.
    if host.starts_with('-') {
        return Err("cible invalide".to_string());
    }

    let mut command = tokio::process::Command::new("ping");
    command.arg("-c").arg("1");
    if cfg!(target_os = "macos") {
        command.arg("-W").arg(timeout_ms.max(100).to_string());
    } else {
        command
            .arg("-W")
            .arg((timeout_ms / 1000).max(1).to_string());
    }
    command.arg(host);
    // Sans cette option, un ping interrompu continue de tourner en fond.
    command.kill_on_drop(true);

    let timeout = Duration::from_millis(timeout_ms.max(100));
    let output = tokio::time::timeout(timeout, command.output())
        .await
        .map_err(|_| "timeout".to_string())?
        .map_err(|e| e.to_string())?;
    let text = String::from_utf8_lossy(&output.stdout);
    parse_ping_time(&text).ok_or_else(|| {
        let error = String::from_utf8_lossy(&output.stderr);
        if error.trim().is_empty() {
            "ping sans reponse".to_string()
        } else {
            sanitize_error(&error.trim().chars().take(60).collect::<String>())
        }
    })
}

async fn probe(client: &reqwest::Client, cfg: &ServiceConfig) -> Probe {
    let kind = cfg.check.clone().unwrap_or_default().to_lowercase();
    let timeout = Duration::from_millis(cfg.timeout_ms.max(500));
    let target = cfg.target.clone().unwrap_or_default();

    match kind.as_str() {
        "" | "none" => Probe::skipped(),
        "tcp" => {
            let (host, port) = match target.rsplit_once(':') {
                Some((host, port)) => {
                    // Les adresses IPv6 sont ecrites entre crochets.
                    let host = host.trim_start_matches('[').trim_end_matches(']');
                    (host.to_string(), port.parse::<u16>().unwrap_or(0))
                }
                None => (target.clone(), 0),
            };
            if host.is_empty() {
                return Probe::down("cible manquante");
            }
            if port == 0 {
                return Probe::down("port manquant");
            }
            let started = Instant::now();
            match tokio::time::timeout(
                timeout,
                tokio::net::TcpStream::connect((host.clone(), port)),
            )
            .await
            {
                Ok(Ok(_stream)) => Probe::up(started.elapsed().as_millis() as u64),
                Ok(Err(e)) => Probe::down(e.to_string()),
                Err(_) => Probe::down("timeout"),
            }
        }
        "dns" => {
            let started = Instant::now();
            match tokio::time::timeout(timeout, tokio::net::lookup_host((target.clone(), 0))).await
            {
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
        "icmp" => {
            let host = target
                .split_whitespace()
                .next()
                .unwrap_or(&target)
                .to_string();
            match icmp_ping(&host, cfg.timeout_ms).await {
                Ok(latency) => Probe::up(latency),
                Err(e) => Probe::down(e),
            }
        }
        "http" | "https" => {
            // Sans cible explicite, la sonde vise l'URL du service : une
            // cible vide ferait echouer toutes les sondes.
            let target = if target.is_empty() {
                cfg.url.clone().unwrap_or_default()
            } else {
                target
            };
            if target.is_empty() {
                return Probe::down("aucune cible configuree");
            }
            // Un service qui dort peut mettre plus de temps a repondre que
            // le delai de la sonde : un essai de plus evite la panne
            // fantome. Le second appel tombe sur un serveur deja rechauffe.
            let mut essai = 0;
            loop {
                let outcome = http_probe_once(client, cfg, &target, timeout).await;
                if outcome.message.as_deref() != Some("timeout") || essai >= PROBE_RETRIES {
                    return outcome;
                }
                essai += 1;
            }
        }
        other => Probe::down(format!("unsupported check kind: {other}")),
    }
}

/// One HTTP probe: the request, the redirects it follows and the answer.
///
/// The timeout covers each request, the last one included.
async fn http_probe_once(
    client: &reqwest::Client,
    cfg: &ServiceConfig,
    target: &str,
    timeout: Duration,
) -> Probe {
    let started = Instant::now();
    let mut address = target.to_string();
    let mut redirects = 0usize;
    // Les redirections sont suivies a la main : le client ne les suit
    // pas, la sonde compte les sauts et les limite.
    let response = loop {
        let mut request = client.get(&address);
        if let Some(credentials) = &cfg.auth {
            request = request.header(
                reqwest::header::AUTHORIZATION,
                crate::util::basic_auth_value(credentials),
            );
        }
        let response = match tokio::time::timeout(timeout, request.send()).await {
            Ok(Ok(response)) => response,
            Ok(Err(e)) => return Probe::down(sanitize_error(&e.to_string())),
            Err(_) => return Probe::down("timeout"),
        };
        let location = response
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|value| value.to_str().ok())
            .map(|value| value.to_string());
        let next = match location {
            Some(location) if response.status().is_redirection() => {
                redirect_target(&address, &location, redirects)
            }
            _ => None,
        };
        match next {
            Some(next) => {
                redirects += 1;
                address = next;
            }
            None => break response,
        }
    };
    let code = response.status().as_u16();
    let latency = started.elapsed().as_millis() as u64;
    if code == 401 || code == 403 {
        Probe::protected(latency)
    } else if let Some(expected) = cfg.expect_status {
        if code == expected {
            Probe::up(latency)
        } else {
            Probe {
                status: "down".to_string(),
                latency_ms: Some(latency),
                message: Some(format!("HTTP {code} instead of {expected}")),
            }
        }
    } else if (200..300).contains(&code) {
        // Sans code attendu, toute reponse 2xx prouve que
        // l'application repond.
        Probe::up(latency)
    } else {
        Probe {
            status: "down".to_string(),
            latency_ms: Some(latency),
            message: Some(format!("HTTP {code}")),
        }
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
    Probe::up(12 + ((stamp * 7 + seed) % 180))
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
            let body = match read_body_limited(response, timeout, MAX_BODY_BYTES).await {
                Ok(body) => body,
                Err(e) => return (None, Some(e)),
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
        Ok(Err(e)) => (None, Some(sanitize_error(&e.to_string()))),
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
        l if l.contains("disk") || l.contains("espace") => {
            format!("{}.{} Go", seed / 10, seed % 10)
        }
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
        return extract_json_path(payload, path).and_then(|value| parse_flag(&value));
    }
    for candidate in UPDATE_PATHS {
        if let Some(value) = extract_json_path(payload, candidate) {
            // Un candidat vide ne doit pas masquer les suivants.
            if let Some(flag) = parse_flag(&value) {
                return Some(flag);
            }
        }
    }
    None
}

/// Lit un booleen ecrit sous differentes formes.
fn parse_flag(value: &str) -> Option<bool> {
    match value.trim().to_lowercase().as_str() {
        "true" | "1" | "yes" | "oui" => Some(true),
        "false" | "0" | "no" | "non" => Some(false),
        _ => None,
    }
}

/// Count the Home Assistant objects that are in trouble.
///
/// An object is in trouble when its state is unavailable or unknown, or when
/// it belongs to the "problem" domain created by Home Assistant itself.
pub fn count_ha_problems(payload: &serde_json::Value) -> (usize, usize) {
    let entities = match payload.as_array() {
        Some(list) => list,
        None => return (0, 0),
    };
    let mut problems = 0usize;
    for entity in entities {
        let state = entity.get("state").and_then(|v| v.as_str()).unwrap_or("");
        let domain = entity
            .get("entity_id")
            .and_then(|v| v.as_str())
            .and_then(|id| id.split('.').next())
            .unwrap_or("");
        if state == "unavailable" || state == "unknown" || domain == "problem" {
            problems += 1;
        }
    }
    (problems, entities.len())
}

/// Read the Home Assistant counters of a service.
async fn fetch_home_assistant(
    client: &reqwest::Client,
    cfg: &ServiceConfig,
) -> (Option<usize>, Option<usize>) {
    let base = match &cfg.ha_url {
        Some(url) => url.trim_end_matches('/'),
        None => return (None, None),
    };
    let timeout = Duration::from_millis(cfg.timeout_ms.max(500));
    let mut request = client.get(format!("{}/api/states", base));
    if let Some(token) = &cfg.ha_token {
        request = request.bearer_auth(token.trim());
    }
    match tokio::time::timeout(timeout, request.send()).await {
        Ok(Ok(response)) => {
            if !response.status().is_success() {
                return (None, None);
            }
            match response.json::<serde_json::Value>().await {
                Ok(payload) => {
                    let (problems, total) = count_ha_problems(&payload);
                    (Some(problems), Some(total))
                }
                Err(_) => (None, None),
            }
        }
        _ => (None, None),
    }
}

/// Calcule la grille de disponibilite d'un service.
///
/// La grille contient des lignes de 24 cases, une par heure, de la plus
/// ancienne a la plus recente. Une case vaut None quand aucune mesure n'a
/// ete prise pendant cette heure.
pub fn heatmap_grid(buckets: &VecDeque<CheckBucket>, hours: usize) -> Vec<Vec<Option<f64>>> {
    let now = now_ts();
    let mut cells: Vec<Option<f64>> = Vec::with_capacity(hours);

    for index in (0..hours).rev() {
        let start = now - (index as i64 + 1) * 3600;
        let end = now - index as i64 * 3600;
        let mut ok = 0u32;
        let mut total = 0u32;
        for bucket in buckets {
            if bucket.ts >= start && bucket.ts < end {
                ok += bucket.ok;
                total += bucket.total;
            }
        }
        cells.push(if total == 0 {
            None
        } else {
            Some(ok as f64 / total as f64)
        });
    }

    cells.chunks(24).map(|chunk| chunk.to_vec()).collect()
}

/// Analyse un mois ecrit "AAAA-MM".
///
/// Un mois illisible ou hors bornes retombe sur le mois courant : un
/// rapport porte sur 1970 ne voudrait rien dire.
fn parse_month(month: &str) -> (i32, u32) {
    let now = chrono::Local::now();
    let current = (now.year(), now.month());
    let trimmed = month.trim();
    let Some((year, number)) = trimmed.split_once('-') else {
        return current;
    };
    let Ok(year) = year.parse::<i32>() else {
        return current;
    };
    let Ok(number) = number.parse::<u32>() else {
        return current;
    };
    if !(1..=12).contains(&number) {
        return current;
    }
    (year, number)
}

/// Calcule le rapport de disponibilite d'un mois.
///
/// Chaque ligne contient la disponibilite, le nombre de controles, les
/// incidents et le temps d'indisponibilite de chaque service.
pub async fn monthly_report(state: &AppState, month: &str) -> Vec<serde_json::Value> {
    let (year, month_number) = parse_month(month);
    let start = chrono::NaiveDate::from_ymd_opt(year, month_number, 1)
        .and_then(|date| date.and_hms_opt(0, 0, 0))
        .and_then(|date| date.and_local_timezone(chrono::Local).single())
        .map(|date| date.timestamp())
        .unwrap_or(0);
    let end = chrono::NaiveDate::from_ymd_opt(
        if month_number == 12 { year + 1 } else { year },
        if month_number == 12 {
            1
        } else {
            month_number + 1
        },
        1,
    )
    .and_then(|date| date.and_hms_opt(0, 0, 0))
    .and_then(|date| date.and_local_timezone(chrono::Local).single())
    .map(|date| date.timestamp())
    .unwrap_or(start);

    let services = { state.services.read().await.clone() };
    let incidents = { state.incidents.read().await.clone() };

    services
        .iter()
        .map(|service| {
            let mut ok = 0u32;
            let mut total = 0u32;
            for bucket in &service.buckets {
                if bucket.ts >= start && bucket.ts < end {
                    ok += bucket.ok;
                    total += bucket.total;
                }
            }
            let related: Vec<&crate::state::Incident> = incidents
                .iter()
                .filter(|incident| {
                    incident.service == service.name
                        && incident.start >= start
                        && incident.start < end
                })
                .collect();
            // Un incident encore ouvert compte jusqu'a maintenant.
            let now = now_ts();
            let downtime: i64 = related
                .iter()
                .map(|incident| {
                    incident
                        .duration
                        .unwrap_or_else(|| (now - incident.start).max(0))
                })
                .sum();
            serde_json::json!({
                "service": service.name,
                "group": service.group,
                // Sans aucune mesure la disponibilite est inconnue :
                // afficher 100 % ferait passer une application jamais
                // sondee pour une application parfaite.
                "availability": if total > 0 {
                    serde_json::json!(ok as f64 / total as f64 * 100.0)
                } else {
                    serde_json::Value::Null
                },
                "checks": total,
                "incidents": related.len(),
                "downtime": downtime,
                "current": service.status,
            })
        })
        .collect()
}

/// Background task probing every service and refreshing its widgets.
pub fn spawn_monitor(state: AppState) {
    tokio::spawn(async move {
        let mut ticker = tokio::time::interval(Duration::from_secs(3));
        // Un tour lent ne doit pas declencher une rafale de tours de
        // sondes : les ticks manques sont abandonnes, comme dans les
        // autres boucles de l'application.
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;

            // Le mode demonstration est relu a chaque cycle : une
            // connexion au cluster doit rester visible.
            let demo = state.backend().is_demo();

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
                let state = state.clone();
                async move {
                    // Chaque application a son client : strict par
                    // defaut, permissif seulement si elle l'a demande.
                    let client = client_for(&state, &cfg).clone();
                    let outcome = if demo {
                        demo_probe(&cfg, now_ts() as u64)
                    } else {
                        probe(probe_client(&cfg), &cfg).await
                    };
                    let (version, version_latest, version_source, update) = if demo {
                        (None, None, None, None)
                    } else {
                        let detected = crate::version::detect_with_html(
                            &client,
                            &cfg,
                            Duration::from_millis(cfg.timeout_ms.max(500)),
                        )
                        .await;
                        (
                            detected.version,
                            detected.latest,
                            detected.source,
                            detected.update_available,
                        )
                    };
                    let (problems, entities) = if demo {
                        (None, None)
                    } else {
                        fetch_home_assistant(&client, &cfg).await
                    };
                    (
                        cfg,
                        outcome,
                        version,
                        version_latest,
                        version_source,
                        update,
                        problems,
                        entities,
                    )
                }
            });
            let results = futures_util::future::join_all(handles).await;

            // Resolve the Proxmox guests so the tiles can offer a reboot.
            if state.backend().is_available() {
                let wanted: Vec<(String, Option<String>)> = state
                    .service_configs
                    .read()
                    .await
                    .iter()
                    .map(|cfg| (cfg.name.clone(), cfg.proxmox_guest.clone()))
                    .collect();
                if let Ok(guests) = state.guests_cached(Duration::from_secs(30)).await {
                    let mut guard = state.services.write().await;
                    for service in guard.iter_mut() {
                        let target = wanted
                            .iter()
                            .find(|(name, _)| *name == service.name)
                            .and_then(|(_, guest)| guest.clone());
                        service.guest = target.and_then(|wanted| {
                            // Seul le nom de la machine est accepte (ou son
                            // identifiant numerique). Le nom du noeud
                            // pouvait designer le premier invite de ce
                            // noeud, et le bouton de redemarrage visait
                            // alors une autre machine.
                            let vmid = wanted.trim().parse::<u64>().ok();
                            guests
                                .iter()
                                .find(|guest| {
                                    guest.name.eq_ignore_ascii_case(wanted.trim())
                                        || vmid.map(|id| guest.vmid == id).unwrap_or(false)
                                })
                                .map(|guest| GuestRef {
                                    vmid: guest.vmid,
                                    kind: guest.kind.clone(),
                                    node: guest.node.clone(),
                                    name: guest.name.clone(),
                                })
                        });
                    }
                }
            }

            let mut events: Vec<(String, String, Option<u64>)> = Vec::new();
            let mut transitions: Vec<(String, String, String)> = Vec::new();
            // La limite est lue avant de prendre le verrou des services :
            // inutile de tenir deux verrous en meme temps.
            let limit = state.config.read().await.dashboard.history_limit.min(180);
            {
                let mut guard = state.services.write().await;
                for (
                    cfg,
                    outcome,
                    version,
                    version_latest,
                    version_source,
                    update,
                    problems,
                    entities,
                ) in results
                {
                    if let Some(entry) = guard.iter_mut().find(|s| s.name == cfg.name) {
                        if version.is_some() {
                            entry.version = version;
                        }
                        if version_latest.is_some() {
                            entry.version_latest = version_latest;
                        }
                        if version_source.is_some() {
                            entry.version_source = version_source;
                        }
                        if update.is_some() {
                            entry.update_available = update;
                        }
                        if problems.is_some() {
                            entry.ha_problems = problems;
                            entry.ha_entities = entities;
                        }
                        let previous = entry.status.clone();
                        let threshold = cfg.failure_threshold.unwrap_or(1);
                        if entry.apply_probe(outcome, limit, threshold) {
                            transitions.push((entry.name.clone(), previous, entry.status.clone()));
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

            // Record every outage so the incident timeline stays accurate.
            if !transitions.is_empty() {
                let now = now_ts();
                let mut incidents = state.incidents.write().await;
                for (name, _previous, current) in &transitions {
                    if current == "down" {
                        incidents.push(crate::state::Incident {
                            service: name.clone(),
                            start: now,
                            end: None,
                            duration: None,
                        });
                    } else if current == "up" {
                        if let Some(incident) = incidents
                            .iter_mut()
                            .rev()
                            .find(|item| item.service == *name && item.end.is_none())
                        {
                            incident.end = Some(now);
                            incident.duration = incident.end.map(|end| end - incident.start);
                        }
                    }
                }
                while incidents.len() > 1000 {
                    incidents.remove(0);
                }
            }

            // Un incident est une donnee precieuse : il est ecrit aussitot,
            // sans attendre la sauvegarde periodique. Un arret brutal entre
            // deux tours ne doit pas perdre une panne.
            if !transitions.is_empty() {
                if let Err(failure) = state.persist_history().await {
                    tracing::warn!("historique non enregistre: {failure}");
                }
            }

            // Send the webhook notifications.
            let notify_config = { state.config.read().await.notify.clone() };
            let quiet = notify_config.is_quiet();
            let service_configs = { state.service_configs.read().await.clone() };
            // Un service qui oscille ne doit pas produire une alerte par
            // passage : au bout de trois bascules en quinze minutes, une
            // seule alerte dit que le service est instable.
            let mut bascules: std::collections::HashMap<String, usize> =
                std::collections::HashMap::new();
            {
                let mut seen = state.transitions.write().await;
                let now = now_ts();
                for (name, _previous, _current) in &transitions {
                    let entry = seen.entry(name.clone()).or_default();
                    let (count, _instable) = crate::notify::count_transitions(entry, now);
                    bascules.insert(name.clone(), count);
                }
            }

            for (name, _previous, current) in &transitions {
                let application = service_configs.iter().find(|service| service.name == *name);
                let wanted = application.map(|service| service.notify).unwrap_or(true);
                // Une exclusion temporaire : l'etat change, l'alerte part.
                let muet = application
                    .and_then(|service| service.mute_until_epoch())
                    .map(|jusqu_a| jusqu_a > now_ts())
                    .unwrap_or(false);
                if !wanted || muet || (quiet && current != "down") {
                    continue;
                }
                let bascule = bascules.get(name).copied().unwrap_or(0);
                if bascule >= crate::notify::FLAP_COUNT {
                    // Une seule alerte par fenetre : le service oscille.
                    if bascule == crate::notify::FLAP_COUNT {
                        let title = format!("{} est instable", name);
                        let message = format!(
                            "{} · {} bascules en {} minutes",
                            name,
                            bascule,
                            crate::notify::FLAP_WINDOW_SECONDS / 60
                        );
                        crate::notify::send(
                            &state.http,
                            &notify_config,
                            name,
                            "flap",
                            &title,
                            &message,
                        )
                        .await;
                    }
                    continue;
                }
                let title = if current == "down" {
                    format!("{} est hors ligne", name)
                } else {
                    format!("{} est de nouveau en ligne", name)
                };
                let message = format!("{} · {}", name, current);
                crate::notify::send(&state.http, &notify_config, name, current, &title, &message)
                    .await;
            }

            // Widgets are refreshed on their own schedule.
            let widget_jobs = {
                let mut jobs = Vec::new();
                let mut guard = state.services.write().await;
                for service in guard.iter_mut() {
                    let now = Instant::now();
                    let name = service.name.clone();
                    for (widget_index, widget) in service.widgets.iter_mut().enumerate() {
                        if widget.next_due > now {
                            continue;
                        }
                        let cfg = configs
                            .iter()
                            .find(|c| c.name == name)
                            .and_then(|c| c.widgets.get(widget_index))
                            .cloned();
                        if let Some(cfg) = cfg {
                            widget.next_due =
                                now + Duration::from_secs(cfg.interval_seconds.max(10));
                            jobs.push((name.clone(), widget_index, cfg));
                        }
                    }
                }
                jobs
            };

            for (name, widget_index, cfg) in widget_jobs {
                // Le client suit la configuration du service, pas celle
                // du widget.
                let client = configs
                    .iter()
                    .find(|service| service.name == name)
                    .map(|service| client_for(&state, service).clone())
                    .unwrap_or_else(|| state.http.clone());
                let (value, error) = if demo {
                    (Some(demo_widget_value(&cfg.label, widget_index)), None)
                } else {
                    fetch_widget(&client, &cfg).await
                };
                let mut guard = state.services.write().await;
                // Le service est cherche par son nom : un rechargement de
                // la configuration a pu changer l'ordre de la liste.
                if let Some(service) = guard.iter_mut().find(|s| s.name == name) {
                    if let Some(widget) = service.widgets.get_mut(widget_index) {
                        // La serie garde les derniers releves : une
                        // valeur qui monte dans le temps se voit d'un
                        // coup d'oeil.
                        let nombre = value
                            .as_deref()
                            .and_then(|texte| texte.trim().parse::<f64>().ok());
                        widget.value = value;
                        widget.error = error;
                        if let Some(nombre) = nombre {
                            widget.series.push_back(nombre);
                            while widget.series.len() > WIDGET_SERIES_MAX {
                                widget.series.pop_front();
                            }
                        }
                    }
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn service_config(name: &str) -> ServiceConfig {
        ServiceConfig {
            name: name.to_string(),
            ..ServiceConfig::default()
        }
    }

    #[test]
    fn un_seuil_de_trois_echecs_confirme_la_panne() {
        let mut state = ServiceState::from_config(&service_config("Demo"));
        // Un echec isole ne change rien : l'etat reste en attente et la
        // disponibilite ne compte pas l'echec.
        assert!(!state.apply_probe(Probe::down("panne"), 180, 3));
        assert_eq!(state.status, "pending");
        assert_eq!(state.total_count, 0);
        assert_eq!(state.consecutive_failures, 1);
        assert!(!state.apply_probe(Probe::down("panne"), 180, 3));
        assert_eq!(state.status, "pending");
        // Le troisieme echec consecutif confirme la panne.
        assert!(state.apply_probe(Probe::down("panne"), 180, 3));
        assert_eq!(state.status, "down");
        assert_eq!(state.total_count, 1);
        // Le moindre succes rend le service en ligne et reinitialise le
        // compteur : pas d'attente du seuil pour le retour.
        assert!(state.apply_probe(Probe::up(12), 180, 3));
        assert_eq!(state.status, "up");
        assert_eq!(state.consecutive_failures, 0);
    }

    #[test]
    fn skipped_probe_is_not_a_failure() {
        let mut state = ServiceState::from_config(&service_config("Demo"));
        state.apply_probe(Probe::skipped(), 180, 1);
        assert_eq!(state.status, "none");
        assert_eq!(state.total_count, 0);
        assert_eq!(state.ok_count, 0);
        assert!(state.uptime_pct.is_none());
        assert!(state.history.is_empty());
        assert!(state.buckets.is_empty());
    }

    #[test]
    fn outage_after_a_skipped_probe_is_reported() {
        let mut state = ServiceState::from_config(&service_config("Demo"));
        state.apply_probe(Probe::skipped(), 180, 1);
        assert!(state.apply_probe(Probe::down("panne"), 180, 1));
        assert_eq!(state.status, "down");
    }

    #[test]
    fn first_successful_probe_is_not_a_recovery() {
        let mut state = ServiceState::from_config(&service_config("Demo"));
        assert!(!state.apply_probe(Probe::up(12), 180, 1));
        assert!(state.apply_probe(Probe::down("panne"), 180, 1));
        assert!(state.apply_probe(Probe::up(9), 180, 1));
    }

    #[test]
    fn uptime_ignores_skipped_probes() {
        let mut state = ServiceState::from_config(&service_config("Demo"));
        state.apply_probe(Probe::up(12), 180, 1);
        state.apply_probe(Probe::skipped(), 180, 1);
        state.apply_probe(Probe::down("panne"), 180, 1);
        assert_eq!(state.total_count, 2);
        assert_eq!(state.ok_count, 1);
        assert_eq!(state.uptime_pct, Some(50.0));
        assert_eq!(state.history, VecDeque::from([1.0, 0.0]));
    }

    #[test]
    fn history_is_bounded() {
        let mut state = ServiceState::from_config(&service_config("Demo"));
        for _ in 0..10 {
            state.apply_probe(Probe::up(12), 4, 1);
        }
        assert_eq!(state.history.len(), 4);
    }

    #[test]
    fn buckets_aggregate_the_probes() {
        let mut state = ServiceState::from_config(&service_config("Demo"));
        state.apply_probe(Probe::up(12), 180, 1);
        state.apply_probe(Probe::down("panne"), 180, 1);
        let total: u32 = state.buckets.iter().map(|bucket| bucket.total).sum();
        let ok: u32 = state.buckets.iter().map(|bucket| bucket.ok).sum();
        assert_eq!(total, 2);
        assert_eq!(ok, 1);
        assert!(state.buckets.len() <= 2);
    }

    #[test]
    fn parse_ping_output() {
        assert_eq!(
            parse_ping_time("64 bytes from 192.0.2.1: icmp_seq=0 time=12.5 ms"),
            Some(13)
        );
        assert_eq!(
            parse_ping_time("64 bytes from 10.0.0.1: icmp_seq=0 time=12,5 ms"),
            Some(13)
        );
        assert_eq!(
            parse_ping_time("64 bytes from 10.0.0.1: icmp_seq=0 time<1ms"),
            Some(1)
        );
        assert_eq!(
            parse_ping_time("64 bytes from 10.0.0.1: icmp_seq=0 time=0.5 s"),
            Some(500)
        );
        assert_eq!(parse_ping_time("Request timeout for icmp_seq 0"), None);
    }

    #[test]
    fn extract_update_skips_empty_candidates() {
        let payload = serde_json::json!({ "updateAvailable": null, "update_available": true });
        assert_eq!(extract_update(&payload, None), Some(true));
    }

    #[test]
    fn extract_update_reads_numbers() {
        let payload = serde_json::json!({ "updateAvailable": 1 });
        assert_eq!(extract_update(&payload, None), Some(true));
        let payload = serde_json::json!({ "updateAvailable": 0 });
        assert_eq!(extract_update(&payload, None), Some(false));
    }

    #[test]
    fn sanitize_error_removes_the_query_string() {
        let cleaned =
            sanitize_error("error sending request for url (http://host/api?token=secret)");
        assert!(!cleaned.contains("secret"));
        assert!(cleaned.contains("http://host"));
    }

    #[test]
    fn sanitize_error_removes_an_https_url_placed_first() {
        // La recherche doit retenir la position la plus proche : tester
        // « http:// » seulement quand « https:// » est absent laissait passer
        // la chaine de requete de l'URL https.
        let cleaned =
            sanitize_error("erreur (https://host/api?token=secret) puis http://autre/cle=autre");
        assert!(!cleaned.contains("secret"));
        assert!(!cleaned.contains("cle=autre"));
        assert!(cleaned.contains("https://host/..."));
        assert!(cleaned.contains("http://autre/..."));
    }

    #[test]
    fn json_path_reads_nested_values() {
        let payload = serde_json::json!({ "data": { "items": [1, 2, 3] } });
        assert_eq!(
            extract_json_path(&payload, "data.items.length").as_deref(),
            Some("3")
        );
        assert_eq!(extract_json_path(&payload, "data.missing"), None);
    }

    #[test]
    fn ha_problem_count() {
        let payload = serde_json::json!([
            { "state": "on", "entity_id": "light.kitchen" },
            { "state": "unavailable", "entity_id": "sensor.temp" },
            { "state": "off", "entity_id": "problem.disk" }
        ]);
        assert_eq!(count_ha_problems(&payload), (2, 3));
    }

    #[test]
    fn heatmap_leaves_empty_hours_empty() {
        let mut buckets = VecDeque::new();
        let now = now_ts();
        buckets.push_back(CheckBucket {
            ts: now - 120,
            ok: 1,
            total: 1,
        });
        let grid = heatmap_grid(&buckets, 24);
        assert_eq!(grid.len(), 1);
        assert_eq!(grid[0].len(), 24);
        assert_eq!(grid[0][23], Some(1.0));
        assert_eq!(grid[0][0], None);
    }

    #[tokio::test]
    async fn monthly_report_ignores_incidents_outside_the_month() {
        let state = AppState::new(
            Arc::new(crate::config::Config::default()),
            crate::proxmox::Backend::unavailable(),
        );
        let now = now_ts();
        let mut service = ServiceState::from_config(&service_config("Demo"));
        service.buckets.push_back(CheckBucket {
            ts: now - 60,
            ok: 1,
            total: 1,
        });
        state.services.write().await.push(service);
        state.incidents.write().await.push(crate::state::Incident {
            service: "Demo".to_string(),
            start: now - 400 * 24 * 3600,
            end: Some(now - 400 * 24 * 3600 + 60),
            duration: Some(60),
        });

        let month = chrono::Local::now().format("%Y-%m").to_string();
        let rows = monthly_report(&state, &month).await;
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].get("checks").and_then(|value| value.as_u64()),
            Some(1)
        );
        assert_eq!(
            rows[0].get("incidents").and_then(|value| value.as_u64()),
            Some(0)
        );
    }

    #[tokio::test]
    async fn availability_is_unknown_without_any_measure() {
        let state = AppState::new(
            Arc::new(crate::config::Config::default()),
            crate::proxmox::Backend::unavailable(),
        );
        state
            .services
            .write()
            .await
            .push(ServiceState::from_config(&service_config("Demo")));

        let month = chrono::Local::now().format("%Y-%m").to_string();
        let rows = monthly_report(&state, &month).await;
        assert_eq!(rows.len(), 1);
        assert_eq!(
            rows[0].get("checks").and_then(|value| value.as_u64()),
            Some(0)
        );
        // Sans mesure, la disponibilite est inconnue, pas parfaite.
        assert!(rows[0].get("availability").unwrap().is_null());
    }

    #[test]
    fn redirections_are_limited() {
        let url = "http://host/app";
        assert_eq!(
            redirect_target(url, "/other", 0).as_deref(),
            Some("http://host/other")
        );
        assert_eq!(
            redirect_target(url, "http://elsewhere/x", 1).as_deref(),
            Some("http://elsewhere/x")
        );
        // Au-dela du maximum, la redirection n'est plus suivie.
        assert!(redirect_target(url, "/other", MAX_REDIRECTS).is_none());
        // Une adresse qui n'est pas web n'est jamais suivie.
        assert!(redirect_target(url, "file:///etc/passwd", 0).is_none());
        assert!(redirect_target(url, "ftp://host/x", 0).is_none());
    }

    #[tokio::test]
    async fn icmp_ping_does_not_block_the_loop() {
        // Une cible invalide est refusee sans lancer la commande.
        assert!(icmp_ping("", 500).await.is_err());
        assert!(icmp_ping("-f", 500).await.is_err());
        // Un ping qui ne repond pas rend la main avant la fin du delai.
        let started = Instant::now();
        let result = icmp_ping("192.0.2.1", 300).await;
        assert!(result.is_err());
        assert!(started.elapsed() < Duration::from_secs(3));
    }

    #[test]
    fn the_permissive_client_is_used_only_on_demand() {
        let state = AppState::new(
            Arc::new(crate::config::Config::default()),
            crate::proxmox::Backend::unavailable(),
        );
        let mut cfg = service_config("Demo");
        // Par defaut les certificats sont verifies.
        assert!(std::ptr::eq(client_for(&state, &cfg), &state.http));
        cfg.verify_tls = Some(true);
        assert!(std::ptr::eq(client_for(&state, &cfg), &state.http));
        // Le client permissif ne sert que sur demande explicite.
        cfg.verify_tls = Some(false);
        assert!(std::ptr::eq(client_for(&state, &cfg), &state.http_insecure));
    }

    #[test]
    fn the_probe_client_is_strict_by_default() {
        let mut cfg = service_config("Demo");
        assert!(std::ptr::eq(probe_client(&cfg), strict_probe_client()));
        cfg.verify_tls = Some(false);
        assert!(std::ptr::eq(probe_client(&cfg), insecure_probe_client()));
    }

    #[test]
    fn a_prefixed_version_is_compared_correctly() {
        let payload = serde_json::json!({ "version": "v0.29.8" });
        let detected = extract_version(&payload, None).unwrap();
        assert_eq!(crate::version::clean_version(&detected), "0.29.8");
        assert_eq!(crate::version::is_newer("v0.29.8", "0.29.8"), Some(false));
        assert_eq!(crate::version::is_newer("v0.29.9", "0.29.8"), Some(true));
    }
}
