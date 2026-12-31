use std::collections::BTreeMap;
use std::convert::Infallible;

use axum::extract::{Path, Query, Request, State};
use axum::http::{header, HeaderMap, Method, StatusCode};
use axum::middleware::Next;
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use chrono::Utc;
use futures_util::stream::Stream;
use serde_json::{json, Map, Value};
use tokio::sync::broadcast;

use crate::error::AppError;
use crate::proxmox::client::{ProxmoxClient, ProxmoxCredentials};
use crate::proxmox::types::{NodeStatus, Task};
use crate::state::AppState;
use crate::web;

pub fn router(state: AppState) -> Router {
    let api = Router::new()
        .route("/api/overview", get(overview))
        .route("/api/services", get(services_endpoint))
        .route("/api/incidents", get(incidents_endpoint))
        .route("/api/report", get(report_endpoint))
        .route("/api/config", get(config_endpoint))
        .route("/api/config/export", get(export_config))
        .route("/api/config/import", post(import_config))
        .route(
            "/api/config/services",
            get(config_services).post(create_service),
        )
        .route("/api/config/services/order", post(reorder_services))
        .route(
            "/api/config/services/{name}",
            put(update_service).delete(delete_service),
        )
        .route("/api/nodes", get(nodes_endpoint))
        .route("/api/proxmox/status", get(proxmox_status))
        .route("/api/backups", get(backups_endpoint))
        .route("/api/proxmox/test", post(proxmox_test))
        .route("/api/proxmox/connect", post(proxmox_connect))
        .route("/api/services/{name}/heatmap", get(service_heatmap))
        .route("/api/report.csv", get(report_csv))
        .route("/api/icon", get(icon_endpoint))
        .route("/api/guests", get(guests_endpoint))
        .route("/api/health", get(health))
        .route("/api/events", get(events_stream))
        .route("/api/nodes/{node}/journal", get(journal_endpoint))
        .route("/api/guests/{kind}/{vmid}/config", get(guest_config))
        .route("/api/guests/{kind}/{vmid}/{action}", post(guest_action))
        .route("/mcp", post(crate::mcp::handle));

    Router::new()
        .merge(web::routes().layer(tower_http::compression::CompressionLayer::new()))
        .merge(api)
        // Point de controle unique : toute requete qui modifie l'etat
        // passe par le jeton, avant meme d'atteindre le gestionnaire.
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_write_token,
        ))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            require_basic_auth,
        ))
        .layer(tower_http::trace::TraceLayer::new_for_http())
        .with_state(state)
}

/// Optional HTTP basic authentication for the whole dashboard.
async fn require_basic_auth(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Response {
    let auth = {
        let config = state.config.read().await;
        config.server.basic_auth.clone()
    };
    let auth = match auth {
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
        [(
            header::WWW_AUTHENTICATE,
            "Basic realm=\"Proxydash\", charset=\"UTF-8\"",
        )],
        "Authentication required",
    )
        .into_response()
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    crate::util::constant_time_eq(left, right)
}

fn base64_encode(input: &[u8]) -> String {
    crate::util::base64_encode(input)
}

/// Version de Proxmox VE annoncee par un noeud.
///
/// Le noeud repond "pve-manager/7.0-14/9002ab8a" : seule la partie
/// version est utile.
fn pve_version(details: &[Result<NodeStatus, AppError>]) -> Option<String> {
    details.iter().find_map(|result| {
        let status = result.as_ref().ok()?;
        let raw = status.pveversion.trim();
        if raw.is_empty() {
            return None;
        }
        let partie = raw.split('/').nth(1).unwrap_or(raw).trim();
        if partie.is_empty() {
            None
        } else {
            Some(partie.to_string())
        }
    })
}

/// Complete la version des applications qui pointent sur le cluster.
///
/// La connexion au cluster donne deja sa version : l application qui y renvoie
/// n'a pas d autre moyen de l'apprendre.
fn complete_cluster_version(services: &mut Value, endpoint: &str, version: Option<&str>) {
    let Some(version) = version else {
        return;
    };
    if endpoint.is_empty() {
        return;
    }
    let Some(items) = services.as_array_mut() else {
        return;
    };
    for item in items {
        let url = item
            .get("url")
            .and_then(|value| value.as_str())
            .unwrap_or_default();
        if !url.starts_with(endpoint) {
            continue;
        }
        let sans_version = item
            .get("version")
            .map(|value| value.is_null())
            .unwrap_or(true);
        if !sans_version {
            continue;
        }
        if let Some(object) = item.as_object_mut() {
            object.insert("version".to_string(), json!(version));
            object.insert("version_source".to_string(), json!("cluster"));
        }
    }
}

async fn overview(State(state): State<AppState>) -> Result<Json<Value>, AppError> {
    let backend = state.backend();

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

    // Les versions recentes de Proxmox ne renvoient pas la version du
    // cluster : elle est prise sur le noeud, qui annonce "pve-manager/...".
    // L API du cluster ne publie pas sa version sur une page lisible sans
    // authentification : le noeud, lui, l annonce.
    let version_pve: Option<String> = match cluster.version {
        Some(_) => None,
        None => pve_version(&details),
    };
    let version_cluster: Value = match cluster.version {
        Some(version) => json!(version),
        None => match &version_pve {
            Some(version) => json!(version),
            None => Value::Null,
        },
    };

    let task_lists = futures_util::future::join_all(
        nodes
            .iter()
            .map(|n| backend.tasks(n.node.as_deref().unwrap_or(""), 25)),
    )
    .await;

    let mut tasks: Vec<Task> = Vec::new();
    for list in task_lists.into_iter().flatten() {
        tasks.extend(list);
    }
    tasks.sort_by_key(|task| std::cmp::Reverse(task.starttime));
    tasks.truncate(50);

    let metrics: Map<String, Value> = {
        let guard = state.metrics.read().await;
        guard
            .iter()
            .map(|(node, history)| (node.clone(), json!(history.samples)))
            .collect()
    };

    // Les tuiles sont.serialisees sous le verrou, sans copie complete :
    // chaque tuile conserve sept jours de mesures, la copie coutait cher.
    let (mut services, groups, services_total, services_up, services_down) = {
        let guard = state.services.read().await;
        let mut groups: BTreeMap<String, usize> = BTreeMap::new();
        let mut up = 0usize;
        let mut down = 0usize;
        for service in guard.iter() {
            *groups.entry(service.group.clone()).or_insert(0) += 1;
            match service.status.as_str() {
                "up" => up += 1,
                "down" => down += 1,
                _ => {}
            }
        }
        let groups: Vec<Value> = groups
            .into_iter()
            .map(|(name, count)| json!({ "name": name, "count": count }))
            .collect();
        let total = guard.len();
        let services = serde_json::to_value(&*guard).unwrap_or(Value::Null);
        (services, groups, total, up, down)
    };

    // L application qui pointe sur le cluster affiche sa version.
    let endpoint = {
        let config = state.config.read().await;
        config.proxmox.endpoint.clone()
    };
    complete_cluster_version(&mut services, &endpoint, version_pve.as_deref());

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
    if let Some(list) = services.as_array() {
        for service in list {
            if service.get("status").and_then(|value| value.as_str()) == Some("down") {
                alerts.push(json!({
                    "level": "critical",
                    "kind": "service",
                    "target": service.get("name").cloned().unwrap_or(Value::Null),
                    "message": service.get("message").cloned().unwrap_or(Value::Null),
                }));
            }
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
        let fraction = entry.used_fraction.unwrap_or({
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

    let (title, refresh_seconds, endpoint, protected) = {
        let config = state.config.read().await;
        (
            config.dashboard.title.clone(),
            config.dashboard.refresh_seconds,
            config.proxmox.endpoint.clone(),
            !config.server.accepted_tokens().is_empty(),
        )
    };

    let categories = { state.config.read().await.categories.clone() };

    // Etat de la connexion au cluster, pour l'interface.
    let (proxmox_connected, proxmox_error) = if state.backend().is_demo() {
        (true, None)
    } else if state.backend().is_available() {
        match state.backend().cluster_status().await {
            Ok(_) => (true, None),
            Err(failure) => (false, Some(failure.to_string())),
        }
    } else {
        (false, None)
    };

    let payload = json!({
        "server": {
            "version": env!("CARGO_PKG_VERSION"),
            "demo": state.backend().is_demo(),
            "title": title,
            "refresh_seconds": refresh_seconds,
            "started_at": state.started_at.to_rfc3339(),
            "uptime_seconds": (Utc::now() - state.started_at).num_seconds(),
            "endpoint": endpoint,
            "protected": protected,
            "proxmox": state.backend().is_available(),
            "proxmox_connected": proxmox_connected,
            "proxmox_error": proxmox_error,
            "rss_bytes": state.rss_bytes(),
        },
        "cluster": {
            "name": cluster.name.clone().unwrap_or_else(|| "standalone".to_string()),
            "version": version_cluster,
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
            "services": services_total,
            "services_up": services_up,
            "services_down": services_down,
            "cpu": if online > 0 { cpu_sum / online as f64 } else { 0.0 },
            "mem": if mem_total > 0 { mem_used as f64 / mem_total as f64 } else { 0.0 },
            "disk": if disk_total > 0 { disk_used as f64 / disk_total as f64 } else { 0.0 },
        },
        "groups": groups,
        "categories": categories,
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
    let guard = state.services.read().await;
    let services = serde_json::to_value(&*guard).unwrap_or(Value::Null);
    Ok(Json(services))
}

#[derive(Debug, serde::Deserialize)]
struct IconQuery {
    url: String,
}

/// Serve the favicon of an application, fetched and cached by the server.
/// Reponse d'une icone servie depuis le cache.
fn icon_response(found: crate::icon::Icon) -> Response {
    let content_type = found.content_type.clone();
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "public, max-age=86400".to_string()),
        ],
        found.data.to_vec(),
    )
        .into_response()
}

/// Reponse d'une application sans icone.
///
/// Le resultat negatif est mis en cache par le navigateur comme par le
/// serveur : une application sans icone ne doit pas etre interrogee de
/// nouveau a chaque affichage du tableau de bord.
fn icon_missing() -> Response {
    (
        StatusCode::NOT_FOUND,
        [(header::CACHE_CONTROL, "public, max-age=1800")],
        "icone introuvable",
    )
        .into_response()
}

async fn icon_endpoint(State(state): State<AppState>, Query(query): Query<IconQuery>) -> Response {
    let favicons = state.config.read().await.dashboard.favicons;
    if !favicons || state.backend().is_demo() {
        return (StatusCode::NOT_FOUND, "icones desactivees").into_response();
    }

    let key = crate::icon::base_url(&query.url);
    if key.is_empty() {
        return (StatusCode::BAD_REQUEST, "url invalide").into_response();
    }

    // Seules les applications declarees peuvent etre interrogees. Sans
    // cette liste, la route emettait une requete vers n'importe quelle
    // adresse joignable depuis le serveur, alors que les lectures sont
    // libres : le tableau de bord devenait un relais vers le reseau
    // interne.
    let declaree = {
        let services = state.service_configs.read().await;
        services.iter().any(|service| {
            [
                service.url.as_deref(),
                service.target.as_deref(),
                service.icon.as_deref(),
            ]
            .into_iter()
            .flatten()
            .filter(|valeur| crate::icon::is_http_url(valeur))
            .any(|valeur| crate::icon::base_url(valeur) == key)
        })
    };
    if !declaree {
        return (StatusCode::BAD_REQUEST, "application non declaree").into_response();
    }

    if let Some(found) = state.icons.get(&key) {
        return icon_response(found);
    }
    if state.icons.is_missing(&key) {
        return icon_missing();
    }

    // Une seule recherche par application : les requetes concurrentes
    // attendent celle qui est en cours au lieu d'en lancer une chacune.
    let _flight = state.icons.acquire(&key).await;
    let response = match state.icons.get(&key) {
        Some(found) => icon_response(found),
        None if state.icons.is_missing(&key) => icon_missing(),
        None => match crate::icon::fetch(&state.http, &key).await {
            Ok(found) => {
                state.icons.put(&key, found.clone());
                icon_response(found)
            }
            Err(e) => {
                state.icons.mark_missing(&key);
                tracing::debug!("icon {key}: {e}");
                icon_missing()
            }
        },
    };
    state.icons.release(&key);
    response
}

async fn config_endpoint(State(state): State<AppState>) -> Result<Json<Value>, AppError> {
    let (path, writable) = {
        let config = state.config.read().await;
        let path = config.source_path.clone();
        let writable = path
            .as_ref()
            .map(|path| {
                std::fs::metadata(path)
                    .map(|meta| !meta.permissions().readonly())
                    .unwrap_or(false)
            })
            .unwrap_or(false);
        (path, writable)
    };
    Ok(Json(json!({
        "path": path.map(|p| p.display().to_string()),
        "writable": writable,
    })))
}

/// Export the configuration file.
///
/// The file holds secrets (passwords, API keys, tokens): the token is
/// required, like for the other writes.
async fn export_config(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Result<Response, AppError> {
    authorize(&state, &headers).await?;
    let path = { state.config.read().await.source_path.clone() }
        .ok_or_else(|| AppError::BadRequest("configuration without file".to_string()))?;
    let text = std::fs::read_to_string(&path)
        .map_err(|failure| AppError::Internal(failure.to_string()))?;
    Ok((
        [
            (
                header::CONTENT_TYPE,
                "text/plain; charset=utf-8".to_string(),
            ),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"proxydash.toml\"".to_string(),
            ),
        ],
        text,
    )
        .into_response())
}

/// Import a configuration file.
///
/// The content is validated before being written: an unreadable TOML
/// would leave the dashboard without any tile. The previous version is kept
/// as a backup.
async fn import_config(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Result<Json<Value>, AppError> {
    authorize(&state, &headers).await?;
    let path = { state.config.read().await.source_path.clone() }
        .ok_or_else(|| AppError::BadRequest("configuration without file".to_string()))?;
    let text = String::from_utf8_lossy(&body).to_string();
    toml::from_str::<toml::Value>(&text)
        .map_err(|failure| AppError::BadRequest(format!("invalid TOML: {failure}")))?;
    crate::configedit::write_config(&path, &text).map_err(AppError::Internal)?;
    reload_config(&state).await?;
    Ok(Json(json!({ "ok": true })))
}

/// Etat des sauvegardes.
///
/// Deux sources : le cluster donne l'espace des datastores et les dernieres
/// executions de sauvegarde ; le serveur de sauvegardes lui-meme donne la
/// derniere sauvegarde de chaque machine, quand un jeton est configure.
async fn backups_endpoint(State(state): State<AppState>) -> Result<Json<Value>, AppError> {
    let config = { state.config.read().await.clone() };

    // Les datastores de sauvegarde, et l'espace qui leur reste.
    // Un stockage est vu depuis chaque noeud : il ne doit apparaitre qu'une fois.
    let mut vus: Vec<String> = Vec::new();
    let datastores: Vec<Value> = state
        .backend()
        .storage()
        .await
        .unwrap_or_default()
        .iter()
        .filter(|entry| {
            entry.kind == "pbs"
                || entry
                    .content
                    .as_deref()
                    .unwrap_or_default()
                    .split(',')
                    .any(|kind| kind.trim() == "backup")
        })
        .filter(|entry| {
            if vus.contains(&entry.storage) {
                return false;
            }
            vus.push(entry.storage.clone());
            true
        })
        .map(|entry| {
            json!({
                "storage": entry.storage,
                "type": entry.kind,
                "node": entry.node,
                "total": entry.total,
                "used": entry.used,
                "avail": entry.avail,
                "status": entry.status,
            })
        })
        .collect();

    // Les dernieres executions de sauvegarde, sur tous les noeuds.
    let mut runs: Vec<Value> = Vec::new();
    if let Ok(nodes) = state.backend().nodes().await {
        for node in nodes {
            let Some(name) = node.node.clone() else {
                continue;
            };
            let Ok(tasks) = state.backend().tasks(&name, 200).await else {
                continue;
            };
            for task in tasks {
                if task.kind != "vzdump" {
                    continue;
                }
                runs.push(json!({
                    "node": task.node,
                    "status": task.status,
                    "starttime": task.starttime,
                    "endtime": task.endtime,
                    "duration": task
                        .endtime
                        .map(|end| end.saturating_sub(task.starttime)),
                    "upid": task.upid,
                }));
            }
        }
    }
    runs.sort_by_key(|run| {
        run.get("starttime")
            .and_then(|value| value.as_u64())
            .unwrap_or_default()
    });
    runs.reverse();
    runs.truncate(40);

    // Le serveur de sauvegardes : la derniere sauvegarde de chaque machine.
    let mut machines: Vec<Value> = Vec::new();
    let mut pbs_datastores: Vec<Value> = Vec::new();
    let mut pbs_error: Option<String> = None;
    let mut pbs_configured = false;
    if crate::pbs::PbsClient::is_configured(&config.pbs) {
        pbs_configured = true;
        let datastore = if config.pbs.datastore.trim().is_empty() {
            "pbs"
        } else {
            config.pbs.datastore.trim()
        };
        match crate::pbs::PbsClient::new(&config.pbs) {
            Ok(client) => match client.summary(datastore).await {
                Ok(resume) => {
                    for entrepot in &resume.datastores {
                        pbs_datastores.push(json!({
                            "storeid": entrepot.storeid,
                            "name": entrepot.name,
                            "total": entrepot.total,
                            "used": entrepot.used,
                            "available": entrepot.available,
                        }));
                    }
                    // Chaque machine du cluster, avec ou sans sauvegarde :
                    // c'est la couverture qui compte.
                    let guests = state.backend().guests().await.unwrap_or_default();
                    for guest in &guests {
                        let couverture = resume.machine(guest.vmid as u32);
                        machines.push(json!({
                            "vmid": guest.vmid,
                            "name": guest.name,
                            "kind": guest.kind,
                            "snapshots": couverture.map(|m| m.snapshots).unwrap_or(0),
                            "last": couverture.map(|m| m.last).unwrap_or(0),
                            "size": couverture.map(|m| m.size).unwrap_or(0),
                            "snapshot": couverture.map(|m| m.name.clone()).unwrap_or_default(),
                        }));
                    }
                }
                Err(failure) => pbs_error = Some(failure),
            },
            Err(failure) => pbs_error = Some(failure),
        }
    }

    Ok(Json(json!({
        "datastores": datastores,
        "runs": runs,
        "machines": machines,
        "pbs": {
            "configured": pbs_configured,
            "error": pbs_error,
            "datastores": pbs_datastores,
        },
    })))
}

/// Reload the configuration file after an edit.
///
/// The Proxmox backend is rebuilt as well: adding a [proxmox] section to
/// the file is enough, no restart needed.
async fn reload_config(state: &AppState) -> Result<(), AppError> {
    state.reload_from_disk().await
}

/// Liste les applications configurees.
///
/// Les secrets ne sont jamais renvoyes : le mot de passe de l'authentification
/// basic, le jeton Home Assistant et la cle d'API de version sont retires.
async fn config_services(State(state): State<AppState>) -> Result<Json<Value>, AppError> {
    let services = { state.service_configs.read().await.clone() };
    let mut list = Vec::with_capacity(services.len());
    for service in services {
        let mut redacted = serde_json::to_value(&service).unwrap_or(Value::Null);
        if let Some(object) = redacted.as_object_mut() {
            object.remove("auth");
            object.remove("ha_token");
            object.remove("version_header");
            // Les widgets portent leurs propres secrets : un en-tete ou une
            // authentification de widget ne doit jamais quitter le serveur.
            if let Some(widgets) = object
                .get_mut("widgets")
                .and_then(|value| value.as_array_mut())
            {
                for widget in widgets {
                    if let Some(widget) = widget.as_object_mut() {
                        widget.remove("auth");
                        widget.remove("header");
                    }
                }
            }
        }
        list.push(redacted);
    }
    Ok(Json(json!(list)))
}

async fn create_service(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(service): Json<crate::config::ServiceConfig>,
) -> Result<Json<Value>, AppError> {
    authorize(&state, &headers).await?;
    if service.name.trim().is_empty() {
        return Err(AppError::BadRequest("nom manquant".to_string()));
    }
    let path = { state.config.read().await.source_path.clone() }
        .ok_or_else(|| AppError::BadRequest("configuration sans fichier".to_string()))?;
    crate::configedit::upsert(&path, &service).map_err(|e| AppError::Internal(e.to_string()))?;
    reload_config(&state).await?;
    Ok(Json(json!({ "ok": true, "name": service.name })))
}

/// Modifie une application, champ par champ.
///
/// Seuls les champs presents dans la requete changent : le reste de
/// l'application est conserve. Sans cette fusion, un client qui n'envoie
/// qu'une partie des champs (le formulaire de l'interface, par exemple)
/// effaçait les widgets, les tags, le jeton Home Assistant, l'hote Proxmox
/// et les reglages de sonde de l'application modifiee. Un champ envoye
/// explicitement a `null` est efface.
async fn update_service(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
    Json(patch): Json<Map<String, Value>>,
) -> Result<Json<Value>, AppError> {
    authorize(&state, &headers).await?;
    let path = { state.config.read().await.source_path.clone() }
        .ok_or_else(|| AppError::BadRequest("configuration sans fichier".to_string()))?;

    let existant = {
        let services = state.service_configs.read().await;
        services
            .iter()
            .find(|service| service.name == name)
            .cloned()
    };
    let base = existant.unwrap_or_else(|| crate::config::ServiceConfig {
        name: name.clone(),
        ..Default::default()
    });
    let (updated, nouveau_nom) = merge_patch(&base, &name, patch).map_err(AppError::BadRequest)?;
    crate::configedit::upsert_renamed(&path, &updated, Some(name.as_str()))
        .map_err(|e| AppError::Internal(e.to_string()))?;
    reload_config(&state).await?;
    Ok(Json(json!({ "ok": true, "name": nouveau_nom })))
}

/// Fusionne une requete partielle avec une application existante.
///
/// Seuls les champs presents dans la requete changent : un champ absent est
/// conserve, un champ envoye a `null` est efface. Un nom envoye dans la
/// requete renomme l'application ; le nom de l'URL reste la reference du
/// bloc a remplacer.
fn merge_patch(
    base: &crate::config::ServiceConfig,
    name: &str,
    patch: Map<String, Value>,
) -> Result<(crate::config::ServiceConfig, String), String> {
    let mut fusion =
        serde_json::to_value(base).map_err(|e| format!("configuration illisible: {e}"))?;
    let objet = fusion
        .as_object_mut()
        .ok_or_else(|| "configuration illisible".to_string())?;
    let mut nouveau_nom = name.to_string();
    for (cle, valeur) in patch {
        if cle == "name" {
            if let Some(renom) = valeur.as_str() {
                let renomme = renom.trim();
                if !renomme.is_empty() {
                    nouveau_nom = renomme.to_string();
                }
            }
            continue;
        }
        objet.insert(cle, valeur);
    }
    objet.insert("name".to_string(), json!(nouveau_nom));
    let updated = serde_json::from_value(fusion).map_err(|e| format!("champ invalide: {e}"))?;
    Ok((updated, nouveau_nom))
}

async fn delete_service(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(name): Path<String>,
) -> Result<Json<Value>, AppError> {
    authorize(&state, &headers).await?;
    let path = { state.config.read().await.source_path.clone() }
        .ok_or_else(|| AppError::BadRequest("configuration sans fichier".to_string()))?;
    let removed =
        crate::configedit::remove(&path, &name).map_err(|e| AppError::Internal(e.to_string()))?;
    if removed {
        reload_config(&state).await?;
    }
    Ok(Json(json!({ "ok": removed })))
}

async fn reorder_services(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<Value>,
) -> Result<Json<Value>, AppError> {
    authorize(&state, &headers).await?;
    let names: Vec<String> = payload
        .get("names")
        .and_then(|value| value.as_array())
        .map(|list| {
            list.iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let path = { state.config.read().await.source_path.clone() }
        .ok_or_else(|| AppError::BadRequest("configuration sans fichier".to_string()))?;
    crate::configedit::reorder(&path, &names).map_err(|e| AppError::Internal(e.to_string()))?;
    reload_config(&state).await?;
    Ok(Json(json!({ "ok": true })))
}

/// Availability report for one month, per service.
async fn report_endpoint(
    State(state): State<AppState>,
    Query(query): Query<std::collections::HashMap<String, String>>,
) -> Result<Json<Value>, AppError> {
    let month = query.get("month").cloned().unwrap_or_default();
    let rows = crate::services::monthly_report(&state, &month).await;
    Ok(Json(json!({
        "month": month,
        "rows": rows,
    })))
}

#[allow(dead_code)]
async fn report_endpoint_legacy(
    State(state): State<AppState>,
    Query(query): Query<std::collections::HashMap<String, String>>,
) -> Result<Json<Value>, AppError> {
    let month = query.get("month").cloned().unwrap_or_default();
    let rows = crate::services::monthly_report(&state, &month).await;
    Ok(Json(json!({
        "month": month,
        "rows": rows,
    })))
}

async fn incidents_endpoint(State(state): State<AppState>) -> Result<Json<Value>, AppError> {
    let incidents = {
        let guard = state.incidents.read().await;
        guard.clone()
    };
    Ok(Json(json!(incidents)))
}

/// Identifiants Proxmox envoyes par l'interface.
#[derive(Debug, serde::Deserialize, Default)]
struct ProxmoxRequest {
    #[serde(default)]
    endpoint: String,
    #[serde(default)]
    token_id: String,
    #[serde(default)]
    secret: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    password: String,
    #[serde(default)]
    verify_tls: bool,
}

impl ProxmoxRequest {
    fn credentials(&self) -> ProxmoxCredentials {
        ProxmoxCredentials {
            endpoint: self.endpoint.trim().to_string(),
            token_id: self.token_id.trim().to_string(),
            secret: self.secret.trim().to_string(),
            username: self.username.trim().to_string(),
            password: self.password.clone(),
            verify_tls: self.verify_tls,
        }
    }
}

/// Etat de la connexion au cluster Proxmox.
/// Nom du cluster, noeuds et nombre de noeuds.
///
/// Les versions recentes de Proxmox renvoient une entree par noeud, les
/// anciennes un objet unique avec un compte. Les deux formes sont lues.
fn cluster_identity(payload: &Value) -> (String, Vec<String>, u64) {
    if let Some(liste) = payload.as_array() {
        let noms: Vec<String> = liste
            .iter()
            .filter_map(|noeud| {
                noeud
                    .get("name")
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
            })
            .collect();
        let nom = noms
            .first()
            .cloned()
            .or_else(|| {
                liste
                    .first()
                    .and_then(|n| n.get("cluster-id"))
                    .and_then(|v| v.as_str())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| "Proxmox".to_string());
        let total = liste.len() as u64;
        return (nom, noms, total);
    }

    let nom = payload
        .get("name")
        .and_then(|value| value.as_str())
        .unwrap_or("Proxmox")
        .to_string();
    let total = payload
        .get("nodes")
        .and_then(|value| value.as_u64())
        .unwrap_or(0);
    (nom, Vec::new(), total)
}

async fn proxmox_status(State(state): State<AppState>) -> Json<Value> {
    let config = { state.config.read().await.clone() };
    let credentials = ProxmoxCredentials::from(&config.proxmox);
    let backend = state.backend();

    if backend.is_demo() {
        return Json(json!({
            "configured": true,
            "connected": true,
            "demo": true,
            "endpoint": credentials.endpoint,
            "error": Value::Null,
            "cluster": { "name": "demo", "nodes": [] },
        }));
    }

    if !credentials.is_complete() {
        return Json(json!({
            "configured": false,
            "connected": false,
            "demo": false,
            "endpoint": credentials.endpoint,
            "error": Value::Null,
            "cluster": Value::Null,
        }));
    }

    let mut connected = false;
    let mut error = state.proxmox_error();
    let mut cluster = Value::Null;

    tracing::info!(
        "cluster Proxmox {} (mode {})",
        credentials.describe(),
        if credentials.uses_ticket() {
            "ticket"
        } else {
            "jeton"
        }
    );

    if let Ok(client) = ProxmoxClient::with_credentials(&credentials) {
        tracing::debug!("endpoint Proxmox: {}", client.credentials().endpoint);
        match client.verify().await {
            Ok(payload) => {
                connected = true;
                error = None;
                let (name, nodes, count) = cluster_identity(&payload);
                cluster = json!({ "name": name, "nodes": nodes, "node_count": count });
            }
            Err(failure) => {
                error = Some(failure.to_string());
            }
        }
    }

    Json(json!({
        "configured": true,
        "connected": connected,
        "demo": false,
        "endpoint": credentials.endpoint,
        "error": error,
        "cluster": cluster,
    }))
}

/// Verifie des identifiants sans rien enregistrer.
async fn proxmox_test(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<ProxmoxRequest>,
) -> Result<Json<Value>, AppError> {
    authorize(&state, &headers).await?;
    let credentials = payload.credentials();
    if !credentials.is_complete() {
        return Ok(Json(json!({
            "ok": false,
            "error": "Renseignez l'endpoint puis le jeton, ou l'identifiant et le mot de passe.",
        })));
    }

    let client = match ProxmoxClient::with_credentials(&credentials) {
        Ok(client) => client,
        Err(failure) => return Ok(Json(json!({ "ok": false, "error": failure.to_string() }))),
    };

    match client.verify().await {
        Ok(payload) => {
            let name = payload
                .get("name")
                .and_then(|value| value.as_str())
                .unwrap_or("Proxmox")
                .to_string();
            let nodes = payload
                .get("nodes")
                .and_then(|value| value.as_u64())
                .unwrap_or(0);
            Ok(Json(json!({
                "ok": true,
                "error": Value::Null,
                "cluster": { "name": name, "nodes": nodes },
            })))
        }
        Err(failure) => Ok(Json(json!({ "ok": false, "error": failure.to_string() }))),
    }
}

/// Enregistre la connexion Proxmox et l'applique immediatement.
async fn proxmox_connect(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(payload): Json<ProxmoxRequest>,
) -> Result<Json<Value>, AppError> {
    authorize(&state, &headers).await?;
    let credentials = payload.credentials();
    if !credentials.is_complete() {
        return Ok(Json(json!({
            "ok": false,
            "error": "Renseignez l'endpoint puis le jeton, ou l'identifiant et le mot de passe.",
        })));
    }

    let client = match ProxmoxClient::with_credentials(&credentials) {
        Ok(client) => client,
        Err(failure) => return Ok(Json(json!({ "ok": false, "error": failure.to_string() }))),
    };

    if let Err(failure) = client.verify().await {
        return Ok(Json(json!({ "ok": false, "error": failure.to_string() })));
    }

    // Ecriture dans le fichier de configuration, pour survivre au redemarrage.
    // L'echec d'ecriture n'empeche pas la connexion : elle reste active
    // jusqu'au redemarrage, et l'interface le signale.
    let mut persisted = true;
    let path = { state.config.read().await.source_path.clone() };
    if let Some(path) = path {
        let mut proxmox = { state.config.read().await.proxmox.clone() };
        proxmox.endpoint = credentials.endpoint.clone();
        proxmox.token_id = credentials.token_id.clone();
        proxmox.secret = credentials.secret.clone();
        proxmox.username = credentials.username.clone();
        proxmox.password = credentials.password.clone();
        proxmox.verify_tls = credentials.verify_tls;
        proxmox.demo = false;
        if let Err(failure) = crate::configedit::set_proxmox(&path, &proxmox) {
            tracing::warn!("connexion Proxmox appliquee mais non enregistree: {failure}");
            persisted = false;
        }
    } else {
        persisted = false;
    }

    // Application immediate, sans redemarrage. Le rechargement vient
    // d'abord : il reconstruit le backend depuis le fichier, qu'on remplace
    // ensuite par le client deja verifie.
    let _ = reload_config(&state).await;
    state.set_backend(crate::proxmox::Backend::Live(client));
    state.set_proxmox_error(None);

    Ok(Json(json!({
        "ok": true,
        "error": Value::Null,
        "persisted": persisted,
    })))
}

/// Grille de disponibilite d'un service, calculee par le serveur.
async fn service_heatmap(
    State(state): State<AppState>,
    Path(name): Path<String>,
    Query(query): Query<std::collections::HashMap<String, String>>,
) -> Result<Json<Value>, AppError> {
    let hours: usize = query
        .get("hours")
        .and_then(|value| value.parse().ok())
        .unwrap_or(168)
        .clamp(1, 24 * 31);

    let grid = {
        let guard = state.services.read().await;
        let service = guard
            .iter()
            .find(|service| service.name == name)
            .ok_or_else(|| AppError::NotFound(format!("unknown service: {name}")))?;
        crate::services::heatmap_grid(&service.buckets, hours)
    };
    Ok(Json(json!({ "name": name, "hours": hours, "grid": grid })))
}

/// Rapport de disponibilite au format CSV.
async fn report_csv(
    State(state): State<AppState>,
    Query(query): Query<std::collections::HashMap<String, String>>,
) -> Result<Response, AppError> {
    let month = query.get("month").cloned().unwrap_or_default();
    let rows = crate::services::monthly_report(&state, &month).await;

    let mut csv =
        String::from("service;groupe;disponibilite;controles;incidents;indisponible;etat\n");
    for row in rows {
        // Sans mesure, la disponibilite est inconnue : une cellule vide
        // vaut mieux qu'un 0,00 % qui ferait croire a une panne totale.
        let availability = match row.get("availability").and_then(|value| value.as_f64()) {
            Some(value) => format!("{value:.2}"),
            None => String::new(),
        };
        csv.push_str(&format!(
            "{};{};{};{};{};{};{}\n",
            csv_field(row.get("service").and_then(|v| v.as_str()).unwrap_or("")),
            csv_field(row.get("group").and_then(|v| v.as_str()).unwrap_or("")),
            availability,
            row.get("checks").and_then(|v| v.as_u64()).unwrap_or(0),
            row.get("incidents").and_then(|v| v.as_u64()).unwrap_or(0),
            row.get("downtime").and_then(|v| v.as_i64()).unwrap_or(0),
            csv_field(row.get("current").and_then(|v| v.as_str()).unwrap_or("")),
        ));
    }

    Ok((
        [
            (header::CONTENT_TYPE, "text/csv; charset=utf-8"),
            (
                header::CONTENT_DISPOSITION,
                "attachment; filename=\"proxydash-disponibilite.csv\"",
            ),
        ],
        csv,
    )
        .into_response())
}

/// Echappe une valeur pour un export CSV.
fn csv_field(value: &str) -> String {
    if value.contains(';') || value.contains('"') || value.contains('\n') {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_string()
    }
}

async fn nodes_endpoint(State(state): State<AppState>) -> Result<Json<Value>, AppError> {
    let nodes = state.backend().nodes().await?;
    Ok(Json(json!(nodes)))
}

async fn guests_endpoint(State(state): State<AppState>) -> Result<Json<Value>, AppError> {
    let guests = state.backend().guests().await?;
    Ok(Json(json!(guests)))
}

async fn journal_endpoint(
    State(state): State<AppState>,
    Path(node): Path<String>,
) -> Result<Json<Value>, AppError> {
    let entries = state.backend().journal(&node, 30).await?;
    Ok(Json(json!({ "node": node, "entries": entries })))
}

async fn health() -> impl IntoResponse {
    (StatusCode::OK, Json(json!({ "status": "ok" })))
}

/// Configuration d'une machine du cluster.
///
/// Elle exige le jeton d'API, comme les ecritures : une configuration de
/// machine peut contenir des secrets (mot de passe cloud-init, cles SSH).
/// L'interface joint le jeton a chaque requete, le panneau de configuration
/// fonctionne donc sans changement.
async fn guest_config(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path((kind, vmid)): Path<(String, u64)>,
) -> Result<Json<Value>, AppError> {
    authorize(&state, &headers).await?;
    let kind = kind.to_lowercase();
    if kind != "qemu" && kind != "lxc" {
        return Err(AppError::BadRequest("unknown guest type".to_string()));
    }
    let guests = state.backend().guests().await?;
    let guest = guests
        .iter()
        .find(|g| g.vmid == vmid && g.kind == kind)
        .ok_or_else(|| AppError::NotFound(format!("guest {kind}/{vmid}")))?;
    let config = state
        .backend()
        .guest_config(&guest.node, &kind, vmid)
        .await?;
    Ok(Json(json!({ "guest": guest, "config": config })))
}

async fn guest_action(
    State(state): State<AppState>,
    Path((kind, vmid, action)): Path<(String, u64, String)>,
    headers: HeaderMap,
) -> Result<Json<Value>, AppError> {
    authorize(&state, &headers).await?;

    let kind = kind.to_lowercase();
    if kind != "qemu" && kind != "lxc" {
        return Err(AppError::BadRequest("unknown guest type".to_string()));
    }

    const ALLOWED: [&str; 7] = [
        "start", "stop", "shutdown", "reboot", "suspend", "resume", "reset",
    ];
    if !ALLOWED.contains(&action.as_str()) {
        return Err(AppError::BadRequest(format!(
            "unsupported action: {action}"
        )));
    }

    let guests = state.backend().guests().await?;
    let guest = guests
        .iter()
        .find(|g| g.vmid == vmid && g.kind == kind)
        .ok_or_else(|| AppError::NotFound(format!("guest {kind}/{vmid}")))?;

    state
        .backend()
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

pub(crate) async fn authorize(state: &AppState, headers: &HeaderMap) -> Result<(), AppError> {
    let expected = {
        let config = state.config.read().await;
        config.server.accepted_tokens()
    };

    if token_matches_any(&expected, headers) {
        Ok(())
    } else {
        Err(AppError::Unauthorized)
    }
}

/// Jeton transmis par l'appelant : en-tete dedie ou Bearer.
fn provided_token(headers: &HeaderMap) -> Option<String> {
    headers
        .get("x-api-token")
        .and_then(|value| value.to_str().ok())
        .map(str::to_string)
        .or_else(|| {
            headers
                .get(header::AUTHORIZATION)
                .and_then(|value| value.to_str().ok())
                .and_then(|value| value.strip_prefix("Bearer "))
                .map(str::to_string)
        })
}

/// Une requete est acceptee si elle porte l un des jetons configures :
/// chaque utilisateur a sa propre cle, revocable sans toucher les autres.
/// Sans jeton configure, tout le monde passe : c'est le mode ouvert
/// par defaut, signale au demarrage.
fn token_matches_any(expected: &[String], headers: &HeaderMap) -> bool {
    let attendus: Vec<&str> = expected
        .iter()
        .map(|token| token.trim())
        .filter(|token| !token.is_empty())
        .collect();
    if attendus.is_empty() {
        return true;
    }
    match provided_token(headers) {
        Some(value) => attendus
            .iter()
            .any(|token| crate::util::constant_time_eq(token.as_bytes(), value.as_bytes())),
        None => false,
    }
}

/// Point de controle unique : toute requete qui modifie l'etat passe
/// par le jeton, avant meme d'atteindre le gestionnaire. Une nouvelle
/// route d'ecriture ne peut donc pas oublier la protection.
async fn require_write_token(
    State(state): State<AppState>,
    request: Request,
    next: Next,
) -> Result<Response, AppError> {
    if !is_write(request.method()) {
        return Ok(next.run(request).await);
    }
    let headers = request.headers().clone();
    authorize(&state, &headers).await?;
    Ok(next.run(request).await)
}

/// Une requete est une ecriture si elle n'est ni lecture ni preflight.
fn is_write(method: &Method) -> bool {
    !matches!(method, &Method::GET | &Method::HEAD | &Method::OPTIONS)
}

async fn events_stream(
    State(state): State<AppState>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let receiver = state.events.subscribe();
    // Une connexion SSE reste ouverte longtemps. On lui donne une duree de
    // vie maximale : le navigateur se reconnecte seul, et surtout l'arret
    // du serveur n'attend pas une connexion qui ne se termine jamais.
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(600);
    let stream = futures_util::stream::unfold(receiver, move |mut receiver| async move {
        loop {
            if tokio::time::Instant::now() >= deadline {
                return None;
            }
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

#[cfg(test)]
// Les tests construisent un objet champ par champ : c'est plus lisible
// qu'un long bloc d'initialisation.
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn l_export_de_la_configuration_exige_le_jeton() {
        use crate::config::ServerConfig;
        let mut config = crate::config::Config::default();
        config.server = ServerConfig {
            api_token: Some("jeton".to_string()),
            ..ServerConfig::default()
        };
        let state = AppState::new(
            std::sync::Arc::new(config),
            crate::proxmox::Backend::unavailable(),
        );

        // Sans jeton : refuse, comme toute ecriture.
        let erreur = export_config(State(state.clone()), HeaderMap::new())
            .await
            .unwrap_err();
        assert!(matches!(erreur, AppError::Unauthorized));

        // Avec le jeton : l'authentification passe ; le refus vient alors
        // de l'absence de fichier de configuration.
        let headers = headers_with(&[("x-api-token", "jeton")]);
        let erreur = export_config(State(state), headers).await.unwrap_err();
        assert!(matches!(erreur, AppError::BadRequest(_)));
    }

    #[test]
    fn une_version_pve_est_lue_sur_le_noeud() {
        let details = vec![
            Err(AppError::NotFound("noeud".to_string())),
            Ok(NodeStatus {
                pveversion: "pve-manager/7.0-14/9002ab8a".to_string(),
                ..Default::default()
            }),
        ];
        assert_eq!(pve_version(&details).as_deref(), Some("7.0-14"));
        assert_eq!(pve_version(&[]), None);
    }
    use axum::http::{HeaderName, HeaderValue};

    fn headers_with(pairs: &[(&str, &str)]) -> HeaderMap {
        let mut headers = HeaderMap::new();
        for (name, value) in pairs {
            headers.insert(
                HeaderName::from_bytes(name.as_bytes()).unwrap(),
                HeaderValue::from_str(value).unwrap(),
            );
        }
        headers
    }

    #[test]
    fn sans_jeton_configure_tout_est_autorise() {
        assert!(token_matches_any(&[], &HeaderMap::new()));
        assert!(token_matches_any(&[String::new()], &HeaderMap::new()));
    }

    #[test]
    fn le_jeton_correct_est_accepte() {
        let expected = vec!["bon-jeton".to_string()];
        let headers = headers_with(&[("x-api-token", "bon-jeton")]);
        assert!(token_matches_any(&expected, &headers));
    }

    #[test]
    fn le_jeton_bearer_est_accepte() {
        let expected = vec!["bon-jeton".to_string()];
        let headers = headers_with(&[("authorization", "Bearer bon-jeton")]);
        assert!(token_matches_any(&expected, &headers));
    }

    #[test]
    fn un_mauvais_jeton_est_refuse() {
        let expected = vec!["bon-jeton".to_string()];
        let wrong = headers_with(&[("x-api-token", "mauvais")]);
        assert!(!token_matches_any(&expected, &wrong));
        assert!(!token_matches_any(&expected, &HeaderMap::new()));
        let bearer = headers_with(&[("authorization", "Bearer mauvais")]);
        assert!(!token_matches_any(&expected, &bearer));
    }

    #[test]
    fn chaque_jeton_de_la_liste_est_accepte() {
        let expected = vec!["cle-a".to_string(), "cle-b".to_string()];
        assert!(token_matches_any(
            &expected,
            &headers_with(&[("x-api-token", "cle-a")])
        ));
        assert!(token_matches_any(
            &expected,
            &headers_with(&[("x-api-token", "cle-b")])
        ));
        assert!(token_matches_any(
            &expected,
            &headers_with(&[("authorization", "Bearer cle-b")])
        ));
        assert!(!token_matches_any(
            &expected,
            &headers_with(&[("x-api-token", "cle-c")])
        ));
        assert!(!token_matches_any(&expected, &HeaderMap::new()));
    }

    #[test]
    fn le_jeton_historique_reste_valide_a_cote_des_cles_supplementaires() {
        use crate::config::ServerConfig;
        let mut config = ServerConfig::default();
        config.api_token = Some("ancienne-cle".to_string());
        config.api_tokens = vec!["nouvelle-cle".to_string()];
        let attendus = config.accepted_tokens();
        assert_eq!(attendus.len(), 2);
        assert!(attendus.contains(&"ancienne-cle".to_string()));
        assert!(attendus.contains(&"nouvelle-cle".to_string()));
        assert!(token_matches_any(
            &attendus,
            &headers_with(&[("x-api-token", "ancienne-cle")])
        ));
        assert!(token_matches_any(
            &attendus,
            &headers_with(&[("x-api-token", "nouvelle-cle")])
        ));
    }

    #[test]
    fn les_cles_en_double_ou_vides_sont_ignorees() {
        use crate::config::ServerConfig;
        let mut config = ServerConfig::default();
        config.api_token = Some("cle".to_string());
        config.api_tokens = vec!["cle".to_string(), "  ".to_string(), "autre".to_string()];
        let attendus = config.accepted_tokens();
        assert_eq!(attendus, vec!["cle".to_string(), "autre".to_string()]);
    }

    fn application_avec_secret() -> crate::config::ServiceConfig {
        crate::config::ServiceConfig {
            name: "App".to_string(),
            url: Some("http://app.lan".to_string()),
            tags: vec!["media".to_string()],
            auth: Some("user:secret".to_string()),
            proxmox_guest: Some("lxc-media".to_string()),
            ha_token: Some("jeton-ha".to_string()),
            widgets: vec![crate::config::WidgetConfig {
                label: "Films".to_string(),
                url: "http://app.lan/api".to_string(),
                header: Some("X-Api-Key: abc".to_string()),
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    fn patch(valeur: Value) -> Map<String, Value> {
        valeur.as_object().cloned().unwrap_or_default()
    }

    #[test]
    fn un_champ_absent_est_conserve() {
        // Le formulaire n'envoie que les champs qu'il affiche : tout le reste
        // doit survivre a l'enregistrement.
        let (fusion, nom) = merge_patch(
            &application_avec_secret(),
            "App",
            patch(json!({ "description": "Nouvelle description" })),
        )
        .unwrap();
        assert_eq!(nom, "App");
        assert_eq!(fusion.description.as_deref(), Some("Nouvelle description"));
        assert_eq!(fusion.tags, vec!["media".to_string()]);
        assert_eq!(fusion.auth.as_deref(), Some("user:secret"));
        assert_eq!(fusion.proxmox_guest.as_deref(), Some("lxc-media"));
        assert_eq!(fusion.ha_token.as_deref(), Some("jeton-ha"));
        assert_eq!(fusion.widgets.len(), 1);
        assert_eq!(fusion.widgets[0].header.as_deref(), Some("X-Api-Key: abc"));
    }

    #[test]
    fn un_champ_a_null_est_efface() {
        let (fusion, _) = merge_patch(
            &application_avec_secret(),
            "App",
            patch(json!({ "url": null, "description": null })),
        )
        .unwrap();
        assert_eq!(fusion.url, None);
        assert_eq!(fusion.description, None);
        // Le reste est intact.
        assert_eq!(fusion.tags, vec!["media".to_string()]);
        assert_eq!(fusion.widgets.len(), 1);
    }

    #[test]
    fn un_nom_envoye_renomme() {
        let (fusion, nom) = merge_patch(
            &application_avec_secret(),
            "App",
            patch(json!({ "name": "  Nouveau nom  ", "group": "Stockage" })),
        )
        .unwrap();
        assert_eq!(nom, "Nouveau nom");
        assert_eq!(fusion.name, "Nouveau nom");
        assert_eq!(fusion.group, "Stockage");
        // Un nom vide ne renomme pas.
        let (_, nom) = merge_patch(
            &application_avec_secret(),
            "App",
            patch(json!({ "name": "   " })),
        )
        .unwrap();
        assert_eq!(nom, "App");
    }

    #[test]
    fn un_champ_invalide_est_refuse() {
        let erreur = merge_patch(
            &application_avec_secret(),
            "App",
            patch(json!({ "interval_seconds": "bientot" })),
        )
        .unwrap_err();
        assert!(erreur.contains("champ invalide"), "{erreur}");
    }

    #[test]
    fn seules_les_ecritures_sont_verrouillees() {
        assert!(!is_write(&Method::GET));
        assert!(!is_write(&Method::HEAD));
        assert!(!is_write(&Method::OPTIONS));
        assert!(is_write(&Method::POST));
        assert!(is_write(&Method::PUT));
        assert!(is_write(&Method::DELETE));
        assert!(is_write(&Method::PATCH));
    }
}
