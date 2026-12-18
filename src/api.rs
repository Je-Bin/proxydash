use std::collections::BTreeMap;
use std::convert::Infallible;

use axum::extract::{Path, Query, Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use futures_util::stream::Stream;
use serde_json::{json, Map, Value};
use tokio::sync::broadcast;

use crate::error::AppError;
use crate::proxmox::types::Task;
use crate::state::AppState;
use crate::web;

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/api/overview", get(overview))
        .route("/api/services", get(services_endpoint))
        .route("/api/nodes", get(nodes_endpoint))
        .route("/api/icon", get(icon_endpoint))
        .route("/api/guests", get(guests_endpoint))
        .route("/api/health", get(health))
        .route("/api/events", get(events_stream))
        .route("/api/nodes/{node}/journal", get(journal_endpoint))
        .route("/api/guests/{kind}/{vmid}/config", get(guest_config))
        .route("/api/guests/{kind}/{vmid}/{action}", post(guest_action));

    let protected = Router::new()
        .merge(web::routes().layer(tower_http::compression::CompressionLayer::new()))
        .merge(api)
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_basic_auth,
        ))
        .layer(tower_http::trace::TraceLayer::new_for_http())
        .with_state(state);

    protected
}

/// Optional HTTP basic authentication for the whole dashboard.
async fn require_basic_auth(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let auth = match &state.config.server.basic_auth {
        Some(auth) => auth,
        None => return next.run(request).await,
    };

    let expected = format!(
        "Basic {}",
        base64_encode(format!("{}:{}", auth.username, auth.password).as_bytes())
    );
    let provided = request
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");

    if constant_time_eq(provided.as_bytes(), expected.as_bytes()) {
        return next.run(request).await;
    }

    (
        StatusCode::UNAUTHORIZED,
        [(header::WWW_AUTHENTICATE, "Basic realm=\"Proxydash\", charset=\"UTF-8\"")],
        "Authentication required",
    )
        .into_response()
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    if left.len() != right.len() {
        return false;
    }
    let mut diff = 0u8;
    for (a, b) in left.iter().zip(right.iter()) {
        diff |= a ^ b;
    }
    diff == 0
}

fn base64_encode(input: &[u8]) -> String {
    const TABLE: &[u8; 64] =
        b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = *chunk.get(1).unwrap_or(&0) as u32;
        let b2 = *chunk.get(2).unwrap_or(&0) as u32;
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(TABLE[((triple >> 18) & 0x3F) as usize] as char);
        out.push(TABLE[((triple >> 12) & 0x3F) as usize] as char);
        out.push(if chunk.len() > 1 {
            TABLE[((triple >> 6) & 0x3F) as usize] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[(triple & 0x3F) as usize] as char
        } else {
            '='
        });
    }
    out
}

async fn overview(State(state): State<AppState>) -> Result<Json<Value>, AppError> {
    let backend = state.backend.clone();

    let (cluster_res, nodes_res, guests_res, storage_res) = tokio::join!(
        backend.cluster_status(),
        backend.nodes(),
        backend.guests(),
        backend.storage(),
    );

    let cluster = cluster_res.unwrap_or_default();
    let nodes = nodes_res?;
    let guests = guests_res?;
    let storage = storage_res?;

    let details = futures_util::future::join_all(
        nodes
            .iter()
            .map(|n| backend.node_status(n.node.as_deref().unwrap_or(""))),
    )
    .await;

    let task_lists = futures_util::future::join_all(
        nodes
            .iter()
            .map(|n| backend.tasks(n.node.as_deref().unwrap_or(""), 25)),
    )
    .await;

    let mut tasks: Vec<Task> = Vec::new();
    for list in task_lists {
        if let Ok(list) = list {
            tasks.extend(list);
        }
    }
    tasks.sort_by(|a, b| b.starttime.cmp(&a.starttime));
    tasks.truncate(50);

    let metrics: Map<String, Value> = {
        let guard = state.metrics.read().await;
        guard
            .iter()
            .map(|(node, history)| (node.clone(), json!(history.samples)))
            .collect()
    };

    let services = {
        let guard = state.services.read().await;
        guard.clone()
    };

    let mut groups: BTreeMap<String, usize> = BTreeMap::new();
    for service in &services {
        *groups.entry(service.group.clone()).or_insert(0) += 1;
    }
    let groups: Vec<Value> = groups
        .into_iter()
        .map(|(name, count)| json!({ "name": name, "count": count }))
        .collect();

    let storage_items: Vec<Value> = storage
        .iter()
        .map(|entry| {
            json!({
                "node": entry.node,
                "storage": entry.storage,
                "type": entry.kind,
                "plugintype": entry.plugintype,
                "content": entry.content,
                "total": entry.total,
                "used": entry.used,
                "avail": entry.avail,
                "used_fraction": entry.used_fraction,
                "shared": entry.is_shared(),
                "active": entry.active,
                "enabled": entry.enabled,
                "status": entry.status,
            })
        })
        .collect();

    let mut node_items: Vec<Value> = Vec::new();
    let mut online = 0usize;
    let mut cpu_sum = 0.0f64;
    let mut mem_used = 0u64;
    let mut mem_total = 0u64;
    let mut disk_used = 0u64;
    let mut disk_total = 0u64;

    for (index, node) in nodes.iter().enumerate() {
        let name = node.node.clone().unwrap_or_default();
        let status = node.status.clone().unwrap_or_else(|| "unknown".to_string());
        let detail = details.get(index).and_then(|d| d.as_ref().ok());
        let node_cpu = node.cpu.unwrap_or(0.0);
        let node_mem = node.mem.unwrap_or(0);
        let node_maxmem = node.maxmem.unwrap_or(0);
        let node_disk = node.disk.unwrap_or(0);
        let node_maxdisk = node.maxdisk.unwrap_or(0);

        if status == "online" {
            online += 1;
            cpu_sum += node_cpu;
            mem_used += node_mem;
            mem_total += node_maxmem;
            disk_used += node_disk;
            disk_total += node_maxdisk;
        }

        node_items.push(json!({
            "node": name,
            "status": status,
            "cpu": node_cpu,
            "maxcpu": node.maxcpu.unwrap_or(0),
            "mem": node_mem,
            "maxmem": node_maxmem,
            "disk": node_disk,
            "maxdisk": node_maxdisk,
            "uptime": node.uptime.unwrap_or(0),
            "loadavg": detail
                .map(|d| d.loadavg.iter().filter_map(|v| v.parse::<f64>().ok()).collect::<Vec<f64>>())
                .unwrap_or_default(),
            "kversion": detail.map(|d| d.kversion.clone()).unwrap_or_default(),
            "pveversion": detail.map(|d| d.pveversion.clone()).unwrap_or_default(),
            "cpu_model": detail.map(|d| d.cpuinfo.model.clone()).unwrap_or_default(),
            "cores": detail.map(|d| d.cpuinfo.cores).unwrap_or(0),
        }));
    }

    let running = guests.iter().filter(|g| g.status == "running").count();
    let stopped = guests.iter().filter(|g| g.status == "stopped").count();
    let vms = guests.iter().filter(|g| g.kind == "qemu").count();
    let containers = guests.iter().filter(|g| g.kind == "lxc").count();

    let mut alerts: Vec<Value> = Vec::new();
    for service in &services {
        if service.status == "down" {
            alerts.push(json!({
                "level": "critical",
                "kind": "service",
                "target": service.name.clone(),
                "message": service.message.clone().unwrap_or_default(),
            }));
        }
    }
    for node in &nodes {
        let status = node.status.clone().unwrap_or_default();
        if status != "online" {
            alerts.push(json!({
                "level": "critical",
                "kind": "node",
                "target": node.node.clone().unwrap_or_default(),
                "message": "noeud hors ligne",
            }));
        }
    }
    for entry in &storage {
        let fraction = entry.used_fraction.unwrap_or_else(|| {
            if entry.total > 0 {
                entry.used as f64 / entry.total as f64
            } else {
                0.0
            }
        });
        if fraction >= 0.9 {
            alerts.push(json!({
                "level": "warning",
                "kind": "storage",
                "target": format!("{}/{}", entry.node, entry.storage),
                "message": format!("stockage a {} %", (fraction * 100.0).round()),
            }));
        }
    }

    let payload = json!({
        "server": {
            "version": env!("CARGO_PKG_VERSION"),
            "demo": state.backend.is_demo(),
            "title": state.config.dashboard.title.clone(),
            "refresh_seconds": state.config.dashboard.refresh_seconds,
            "started_at": state.started_at.to_rfc3339(),
            "uptime_seconds": (Utc::now() - state.started_at).num_seconds(),
            "endpoint": state.config.proxmox.endpoint.clone(),
            "protected": state.config.server.api_token.is_some(),
            "proxmox": state.backend.is_available(),
        },
        "cluster": {
            "name": cluster.name.clone().unwrap_or_else(|| "standalone".to_string()),
            "version": cluster.version,
            "quorum": cluster.quorum,
            "nodes": cluster.nodes,
            "clusterid": cluster.clusterid,
        },
        "totals": {
            "nodes": nodes.len(),
            "online": online,
            "guests": guests.len(),
            "running": running,
            "stopped": stopped,
            "vms": vms,
            "containers": containers,
            "services": services.len(),
            "services_up": services.iter().filter(|s| s.status == "up").count(),
            "services_down": services.iter().filter(|s| s.status == "down").count(),
            "cpu": if online > 0 { cpu_sum / online as f64 } else { 0.0 },
            "mem": if mem_total > 0 { mem_used as f64 / mem_total as f64 } else { 0.0 },
            "disk": if disk_total > 0 { disk_used as f64 / disk_total as f64 } else { 0.0 },
        },
        "groups": groups,
        "services": services,
        "nodes": node_items,
        "guests": guests,
        "storage": storage_items,
        "tasks": tasks,
        "metrics": metrics,
        "alerts": alerts,
    });

    Ok(Json(payload))
}

async fn services_endpoint(State(state): State<AppState>) -> Result<Json<Value>, AppError> {
    let services = {
        let guard = state.services.read().await;
        guard.clone()
    };
    Ok(Json(json!(services)))
}

#[derive(Debug, serde::Deserialize)]
struct IconQuery {
    url: String,
}

/// Serve the favicon of an application, fetched and cached by the server.
async fn icon_endpoint(State(state): State<AppState>, Query(query): Query<IconQuery>) -> Response {
    if !state.config.dashboard.favicons || state.backend.is_demo() {
        return (StatusCode::NOT_FOUND, "icones desactivees").into_response();
    }

    let key = crate::icon::base_url(&query.url);
    if key.is_empty() {
        return (StatusCode::BAD_REQUEST, "url invalide").into_response();
    }

    if let Some(found) = state.icons.get(&key) {
        return (
            [
                (header::CONTENT_TYPE, found.content_type.as_str()),
                (header::CACHE_CONTROL, "public, max-age=86400"),
            ],
            found.data.to_vec(),
        )
            .into_response();
    }

    match crate::icon::fetch(&state.http, &key).await {
        Ok(found) => {
            let content_type = found.content_type.clone();
            let data = found.data.clone();
            state.icons.put(&key, found);
            (
                [
                    (header::CONTENT_TYPE, content_type.as_str()),
                    (header::CACHE_CONTROL, "public, max-age=86400"),
                ],
                data.to_vec(),
            )
                .into_response()
        }
        Err(e) => {
            tracing::debug!("icon {key}: {e}");
            (StatusCode::NOT_FOUND, "icone introuvable").into_response()
        }
    }
}

async fn nodes_endpoint(State(state): State<AppState>) -> Result<Json<Value>, AppError> {
    let nodes = state.backend.nodes().await?;
    Ok(Json(json!(nodes)))
}

async fn guests_endpoint(State(state): State<AppState>) -> Result<Json<Value>, AppError> {
    let guests = state.backend.guests().await?;
    Ok(Json(json!(guests)))
}

async fn journal_endpoint(
    State(state): State<AppState>,
    Path(node): Path<String>,
) -> Result<Json<Value>, AppError> {
    let entries = state.backend.journal(&node, 30).await?;
    Ok(Json(json!({ "node": node, "entries": entries })))
}

async fn health() -> impl IntoResponse {
    (StatusCode::OK, Json(json!({ "status": "ok" })))
}

async fn guest_config(
    State(state): State<AppState>,
    Path((kind, vmid)): Path<(String, u64)>,
) -> Result<Json<Value>, AppError> {
    let kind = kind.to_lowercase();
    if kind != "qemu" && kind != "lxc" {
        return Err(AppError::BadRequest("unknown guest type".to_string()));
    }
    let guests = state.backend.guests().await?;
    let guest = guests
        .iter()
        .find(|g| g.vmid == vmid && g.kind == kind)
        .ok_or_else(|| AppError::NotFound(format!("guest {kind}/{vmid}")))?;
    let config = state.backend.guest_config(&guest.node, &kind, vmid).await?;
    Ok(Json(json!({ "guest": guest, "config": config })))
}

async fn guest_action(
    State(state): State<AppState>,
    Path((kind, vmid, action)): Path<(String, u64, String)>,
    headers: HeaderMap,
) -> Result<Json<Value>, AppError> {
    authorize(&state, &headers)?;

    let kind = kind.to_lowercase();
    if kind != "qemu" && kind != "lxc" {
        return Err(AppError::BadRequest("unknown guest type".to_string()));
    }

    const ALLOWED: [&str; 7] = [
        "start",
        "stop",
        "shutdown",
        "reboot",
        "suspend",
        "resume",
        "reset",
    ];
    if !ALLOWED.contains(&action.as_str()) {
        return Err(AppError::BadRequest(format!("unsupported action: {action}")));
    }

    let guests = state.backend.guests().await?;
    let guest = guests
        .iter()
        .find(|g| g.vmid == vmid && g.kind == kind)
        .ok_or_else(|| AppError::NotFound(format!("guest {kind}/{vmid}")))?;

    state
        .backend
        .action(&guest.node, &kind, vmid, &action)
        .await?;

    state.emit(crate::state::ServerEvent::Guest {
        vmid,
        name: guest.name.clone(),
        guest_kind: kind.clone(),
        node: guest.node.clone(),
        status: action.clone(),
        ts: crate::state::now_ts(),
    });

    Ok(Json(json!({
        "ok": true,
        "vmid": vmid,
        "kind": kind,
        "action": action,
        "node": guest.node,
    })))
}

fn authorize(state: &AppState, headers: &HeaderMap) -> Result<(), AppError> {
    let expected = match &state.config.server.api_token {
        Some(token) if !token.is_empty() => token,
        _ => return Ok(()),
    };

    let provided = headers
        .get("x-api-token")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
        .or_else(|| {
            headers
                .get(header::AUTHORIZATION)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.strip_prefix("Bearer "))
                .map(str::to_string)
        });

    match provided {
        Some(value) if value == *expected => Ok(()),
        _ => Err(AppError::Unauthorized),
    }
}

async fn events_stream(
    State(state): State<AppState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let receiver = state.events.subscribe();
    let stream = futures_util::stream::unfold(receiver, |mut receiver| async move {
        loop {
            match receiver.recv().await {
                Ok(payload) => {
                    let event = Event::default()
                        .event("message")
                        .json_data(payload)
                        .unwrap_or_else(|_| Event::default().event("message"));
                    return Some((Ok(event), receiver));
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    });

    Sse::new(stream).keep_alive(KeepAlive::default())
}
