//! Serveur MCP integre, expose sur HTTP.
//!
//! Le tableau de bord devient pilotable par une IA : les outils MCP
//! permettent de lire l'etat des applications et de les administrer
//! (ajout, modification, suppression, reordonancement), de consulter les
//! incidents et la disponibilite, et de piloter le cluster Proxmox.
//!
//! Le transport est "Streamable HTTP" : une seule route POST, des reponses
//! JSON-RPC 2.0. Le serveur est sans etat, ce qui le rend robuste face aux
//! clients qui ouvrent plusieurs connexions.

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Map, Value};

use crate::config::ServiceConfig;
use crate::state::AppState;

/// Version du protocole MCP annoncee au client.
const PROTOCOL_VERSION: &str = "2025-06-18";

/// Version du protocole demandee par le client, si elle est connue.
fn negotiate_protocol(requested: Option<&str>) -> String {
    match requested {
        Some("2024-11-05") | Some("2025-03-26") | Some("2025-06-18") => {
            requested.unwrap_or(PROTOCOL_VERSION).to_string()
        }
        _ => PROTOCOL_VERSION.to_string(),
    }
}

/// Point d'entree HTTP du serveur MCP.
pub async fn handle(State(state): State<AppState>, headers: HeaderMap, body: Bytes) -> Response {
    // Un jeton peut etre exige pour le pilotage, comme sur les autres
    // ecritures de l'API.
    if let Err(failure) = crate::api::authorize(&state, &headers).await {
        return failure.into_response();
    }

    // Un corps enorme n'apporte rien et saturerait la memoire.
    if body.len() > 2 * 1024 * 1024 {
        return jsonrpc_error(Value::Null, -32600, "corps de requete trop volumineux")
            .into_response();
    }

    let request: Value = match serde_json::from_slice(&body) {
        Ok(value) => value,
        Err(failure) => {
            return jsonrpc_error(Value::Null, -32700, &format!("JSON invalide: {failure}"))
                .into_response();
        }
    };

    // Une notification (sans identifiant) ne recoit pas de reponse.
    let id = request.get("id").cloned();
    let method = request
        .get("method")
        .and_then(|value| value.as_str())
        .unwrap_or_default()
        .to_string();
    let params = request.get("params").cloned().unwrap_or(Value::Null);

    let id = match id {
        Some(id) => id,
        None => return StatusCode::ACCEPTED.into_response(),
    };

    let result = match method.as_str() {
        "initialize" => {
            let requested = params
                .get("protocolVersion")
                .and_then(|value| value.as_str());
            json!({
                "protocolVersion": negotiate_protocol(requested),
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "subscribe": false, "listChanged": false },
                },
                "serverInfo": {
                    "name": "proxydash",
                    "title": "Proxydash",
                    "version": env!("CARGO_PKG_VERSION"),
                },
                "instructions": "Proxydash gere les applications auto-hebergees. Utilise list_services pour l'inventaire, add_service et update_service pour la configuration, list_incidents et availability_report pour la surveillance, proxmox_action pour demarrer ou arreter une machine.",
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": tool_definitions() }),
        "resources/list" => {
            let resources = list_resources(&state).await;
            json!({ "resources": resources })
        }
        "resources/read" => match read_resource(&state, &params).await {
            Ok(contents) => contents,
            Err(message) => {
                return jsonrpc_error(id, -32001, &message).into_response();
            }
        },
        "prompts/list" => json!({ "prompts": [] }),
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(|value| value.as_str())
                .unwrap_or_default()
                .to_string();
            let arguments = params.get("arguments").cloned().unwrap_or(Value::Null);
            if name.is_empty() {
                return jsonrpc_error(id, -32602, "nom d'outil manquant").into_response();
            }
            // Une erreur d'execution de l'outil est un resultat, pas une
            // erreur de protocole : le client doit pouvoir la lire.
            match call_tool(&state, &name, &arguments).await {
                Ok(value) => tool_result(value),
                Err(message) => tool_error(&message),
            }
        }
        other => {
            return jsonrpc_error(id, -32601, &format!("methode inconnue: {other}"))
                .into_response();
        }
    };

    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        Json(json!({ "jsonrpc": "2.0", "id": id, "result": result })),
    )
        .into_response()
}

/// Reponse d'erreur JSON-RPC.
fn jsonrpc_error(id: Value, code: i32, message: &str) -> Response {
    (
        StatusCode::OK,
        Json(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": message },
        })),
    )
        .into_response()
}

/// Resultat d'un outil en erreur : l'IA recoit le message et peut
/// corriger son appel.
fn tool_error(message: &str) -> Value {
    json!({
        "content": [{ "type": "text", "text": message }],
        "isError": true,
    })
}

/// Resultat d'un outil : du texte lisible et la donnee structuree.
fn tool_result(value: Value) -> Value {
    let text = serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string());
    json!({
        "content": [{ "type": "text", "text": text }],
        "structuredContent": value,
        "isError": false,
    })
}

/// Liste des outils exposes.
fn tool_definitions() -> Vec<Value> {
    vec![
        json!({
            "name": "list_services",
            "description": "Liste les applications suivies par le tableau de bord, avec leur etat, leur version et leur disponibilite.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
        }),
        json!({
            "name": "get_service",
            "description": "Detail d'une application : etat, message de panne, latence, disponibilite, version, widgets et incidents.",
            "inputSchema": {
                "type": "object",
                "properties": { "name": { "type": "string", "description": "Nom exact de l'application" } },
                "required": ["name"],
                "additionalProperties": false,
            },
        }),
        json!({
            "name": "add_service",
            "description": "Ajoute une application au tableau de bord. La tuile est ecritue dans le fichier de configuration.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Nom affiche" },
                    "url": { "type": "string", "description": "Adresse ouverte au clic" },
                    "group": { "type": "string", "description": "Categorie (Infrastructure, Media, Outils...)" },
                    "description": { "type": "string" },
                    "icon": { "type": "string", "description": "Emoji ou URL d'icone" },
                    "tags": { "type": "array", "items": { "type": "string" } },
                    "check": { "type": "string", "enum": ["http", "tcp", "dns", "icmp", "none"], "description": "Type de sonde" },
                    "target": { "type": "string", "description": "Cible de la sonde" },
                    "interval_seconds": { "type": "integer", "minimum": 5 },
                    "version_url": { "type": "string", "description": "URL exposant la version" },
                    "version_path": { "type": "string" },
                    "version_header": { "type": "string", "description": "En-tete de la requete de version, par exemple X-Api-Key: ..." },
                    "notify": { "type": "boolean" }
                },
                "required": ["name"],
                "additionalProperties": false,
            },
        }),
        json!({
            "name": "update_service",
            "description": "Modifie une application existante. Seuls les champs fournis sont changes.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "name": { "type": "string", "description": "Nom actuel de l'application" },
                    "new_name": { "type": "string", "description": "Nouveau nom" },
                    "url": { "type": "string" },
                    "group": { "type": "string" },
                    "description": { "type": "string" },
                    "icon": { "type": "string" },
                    "tags": { "type": "array", "items": { "type": "string" } },
                    "check": { "type": "string", "enum": ["http", "tcp", "dns", "icmp", "none"] },
                    "target": { "type": "string" },
                    "interval_seconds": { "type": "integer", "minimum": 5 },
                    "version_url": { "type": "string" },
                    "version_path": { "type": "string" },
                    "version_header": { "type": "string" },
                    "notify": { "type": "boolean" }
                },
                "required": ["name"],
                "additionalProperties": false,
            },
        }),
        json!({
            "name": "remove_service",
            "description": "Supprime une application du tableau de bord.",
            "inputSchema": {
                "type": "object",
                "properties": { "name": { "type": "string" } },
                "required": ["name"],
                "additionalProperties": false,
            },
        }),
        json!({
            "name": "reorder_services",
            "description": "Fixe l'ordre d'affichage des applications. Les noms non listes restent a la suite.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "names": { "type": "array", "items": { "type": "string" } }
                },
                "required": ["names"],
                "additionalProperties": false,
            },
        }),
        json!({
            "name": "list_incidents",
            "description": "Liste les incidents de disponibilite, du plus recent au plus ancien, avec leur duree.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "limit": { "type": "integer", "minimum": 1, "maximum": 200 },
                    "service": { "type": "string" }
                },
                "additionalProperties": false,
            },
        }),
        json!({
            "name": "availability_report",
            "description": "Rapport de disponibilite par application sur un mois, au format AAAAMM.",
            "inputSchema": {
                "type": "object",
                "properties": { "month": { "type": "string", "description": "Mois au format AAAA-MM, par defaut le mois courant" } },
                "additionalProperties": false,
            },
        }),
        json!({
            "name": "dashboard_summary",
            "description": "Resume global : nombre d'applications, pannes, memoire du tableau de bord, version, categorie et connexion Proxmox.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
        }),
        json!({
            "name": "list_categories",
            "description": "Liste les categories avec leur icone et leur couleur.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
        }),
        json!({
            "name": "proxmox_status",
            "description": "Etat de la connexion au cluster Proxmox : configure, connecte, version, nombre de noeuds.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
        }),
        json!({
            "name": "proxmox_guests",
            "description": "Liste les machines virtuelles et conteneurs du cluster, avec leur etat.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false },
        }),
        json!({
            "name": "proxmox_action",
            "description": "Demarre, arrete ou redemarre une machine du cluster. Action destructive : a n'utiliser que sur demande explicite.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "kind": { "type": "string", "enum": ["qemu", "lxc"] },
                    "vmid": { "type": "integer" },
                    "action": { "type": "string", "enum": ["start", "stop", "shutdown", "reboot", "suspend", "resume", "reset"] }
                },
                "required": ["kind", "vmid", "action"],
                "additionalProperties": false,
            },
        }),
    ]
}

/// Liste les applications sous forme de ressources MCP.
async fn list_resources(state: &AppState) -> Vec<Value> {
    let services = { state.services.read().await.clone() };
    services
        .iter()
        .map(|service| {
            json!({
                "uri": format!("proxydash://service/{}", encode_uri(&service.name)),
                "name": service.name,
                "title": service.name,
                "description": service.description.clone().unwrap_or_default(),
                "mimeType": "application/json",
            })
        })
        .collect()
}

/// Encode un nom pour une URI.
fn encode_uri(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// Decode un nom depuis une URI.
fn decode_uri(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'%' && index + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[index + 1..index + 3]).unwrap_or("");
            if let Ok(value) = u8::from_str_radix(hex, 16) {
                out.push(value);
                index += 3;
                continue;
            }
        }
        out.push(bytes[index]);
        index += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Lit le contenu d'une ressource.
async fn read_resource(state: &AppState, params: &Value) -> Result<Value, String> {
    let uri = params
        .get("uri")
        .and_then(|value| value.as_str())
        .ok_or_else(|| "uri manquant".to_string())?;
    let name = uri
        .strip_prefix("proxydash://service/")
        .ok_or_else(|| format!("uri non supportee: {uri}"))?;
    let name = decode_uri(name);
    let services = { state.services.read().await.clone() };
    let service = services
        .iter()
        .find(|service| service.name == name)
        .ok_or_else(|| format!("application inconnue: {name}"))?;
    Ok(serde_json::to_value(service).unwrap_or(Value::Null))
}

/// Execute un outil.
async fn call_tool(state: &AppState, name: &str, arguments: &Value) -> Result<Value, String> {
    match name {
        "list_services" => {
            let services = { state.services.read().await.clone() };
            Ok(json!(services
                .iter()
                .map(|service| {
                    json!({
                        "name": service.name,
                        "group": service.group,
                        "url": service.url,
                        "status": service.status,
                        "message": service.message,
                        "latency_ms": service.latency_ms,
                        "uptime_pct": service.uptime_pct,
                        "version": service.version,
                        "version_latest": service.version_latest,
                        "update_available": service.update_available,
                        "last_check": service.last_check,
                    })
                })
                .collect::<Vec<_>>()))
        }
        "get_service" => {
            let wanted = string_arg(arguments, "name")?;
            let services = { state.services.read().await.clone() };
            let service = services
                .iter()
                .find(|service| service.name == wanted)
                .ok_or_else(|| format!("application inconnue: {wanted}"))?;
            let incidents = { state.incidents.read().await.clone() };
            let related: Vec<Value> = incidents
                .iter()
                .filter(|incident| incident.service == wanted)
                .map(|incident| {
                    json!({
                        "start": incident.start,
                        "end": incident.end,
                        "duration": incident.duration,
                    })
                })
                .collect();
            Ok(json!({
                "service": service,
                "incidents": related,
            }))
        }
        "add_service" => {
            let service = service_from_arguments(arguments, None)?;
            let path = config_path(state).await?;
            crate::configedit::upsert(&path, &service).map_err(|e| e.to_string())?;
            state.reload_from_disk().await.map_err(|e| e.to_string())?;
            Ok(json!({ "ok": true, "name": service.name }))
        }
        "update_service" => {
            let wanted = string_arg(arguments, "name")?;
            let path = config_path(state).await?;
            let existing = read_service_config(state, &wanted).await?;
            let updated = service_from_arguments(arguments, Some(existing))?;
            // Un renommage doit remplacer le bloc de l'ancien nom, sinon la
            // tuile etait dupliquee.
            let previous = (updated.name != wanted).then(|| wanted.clone());
            crate::configedit::upsert_renamed(&path, &updated, previous.as_deref())
                .map_err(|e| e.to_string())?;
            state.reload_from_disk().await.map_err(|e| e.to_string())?;
            Ok(json!({ "ok": true, "name": updated.name }))
        }
        "remove_service" => {
            let wanted = string_arg(arguments, "name")?;
            let path = config_path(state).await?;
            let removed = crate::configedit::remove(&path, &wanted).map_err(|e| e.to_string())?;
            if removed {
                state.reload_from_disk().await.map_err(|e| e.to_string())?;
            }
            Ok(json!({ "ok": removed }))
        }
        "reorder_services" => {
            let names = arguments
                .get("names")
                .and_then(|value| value.as_array())
                .map(|list| {
                    list.iter()
                        .filter_map(|item| item.as_str().map(str::to_string))
                        .collect::<Vec<String>>()
                })
                .ok_or_else(|| "liste names manquante".to_string())?;
            let path = config_path(state).await?;
            crate::configedit::reorder(&path, &names).map_err(|e| e.to_string())?;
            state.reload_from_disk().await.map_err(|e| e.to_string())?;
            Ok(json!({ "ok": true, "count": names.len() }))
        }
        "list_incidents" => {
            let incidents = { state.incidents.read().await.clone() };
            let service = arguments.get("service").and_then(|value| value.as_str());
            let limit = arguments
                .get("limit")
                .and_then(|value| value.as_u64())
                .unwrap_or(50)
                .clamp(1, 200) as usize;
            let mut list: Vec<Value> = incidents
                .iter()
                .filter(|incident| match service {
                    Some(name) => incident.service == name,
                    None => true,
                })
                .map(|incident| {
                    json!({
                        "service": incident.service,
                        "start": incident.start,
                        "end": incident.end,
                        "duration": incident.duration,
                    })
                })
                .collect();
            list.sort_by(|left, right| {
                let a = left
                    .get("start")
                    .and_then(|value| value.as_i64())
                    .unwrap_or(0);
                let b = right
                    .get("start")
                    .and_then(|value| value.as_i64())
                    .unwrap_or(0);
                b.cmp(&a)
            });
            list.truncate(limit);
            Ok(json!(list))
        }
        "availability_report" => {
            let month = arguments
                .get("month")
                .and_then(|value| value.as_str())
                .map(str::to_string)
                .unwrap_or_else(crate::mcp::current_month);
            let rows = crate::services::monthly_report(state, &month).await;
            Ok(json!({ "month": month, "rows": rows }))
        }
        "dashboard_summary" => {
            let services = { state.services.read().await.clone() };
            let totals = json!({
                "services": services.len(),
                "up": services.iter().filter(|s| s.status == "up").count(),
                "down": services.iter().filter(|s| s.status == "down").count(),
                "unstable": services
                    .iter()
                    .filter(|s| s.uptime_pct.map(|value| value < 99.5).unwrap_or(false))
                    .count(),
            });
            let backend = state.backend();
            Ok(json!({
                "version": env!("CARGO_PKG_VERSION"),
                "totals": totals,
                "rss_bytes": state.rss_bytes(),
                "proxmox": {
                    "configured": backend.is_available(),
                    "demo": backend.is_demo(),
                    "error": state.proxmox_error(),
                },
            }))
        }
        "list_categories" => {
            let categories = { state.config.read().await.categories.clone() };
            Ok(json!(categories))
        }
        "proxmox_status" => {
            let backend = state.backend();
            if backend.is_demo() {
                return Ok(json!({ "configured": true, "connected": true, "demo": true }));
            }
            if !backend.is_available() {
                return Ok(json!({
                    "configured": false,
                    "connected": false,
                    "error": state.proxmox_error(),
                }));
            }
            match backend.cluster_status().await {
                Ok(cluster) => Ok(json!({
                    "configured": true,
                    "connected": true,
                    "cluster": cluster,
                })),
                Err(failure) => Ok(json!({
                    "configured": true,
                    "connected": false,
                    "error": failure.to_string(),
                })),
            }
        }
        "proxmox_guests" => {
            let backend = state.backend();
            let guests = backend.guests().await.map_err(|e| e.to_string())?;
            Ok(json!(guests))
        }
        "proxmox_action" => {
            let kind = string_arg(arguments, "kind")?;
            let vmid = arguments
                .get("vmid")
                .and_then(|value| value.as_u64())
                .ok_or_else(|| "vmid manquant".to_string())?;
            let action = string_arg(arguments, "action")?;
            const ALLOWED: [&str; 7] = [
                "start", "stop", "shutdown", "reboot", "suspend", "resume", "reset",
            ];
            if !ALLOWED.contains(&action.as_str()) {
                return Err(format!("action non autorisee: {action}"));
            }
            if kind != "qemu" && kind != "lxc" {
                return Err(format!("type de machine inconnu: {kind}"));
            }
            let backend = state.backend();
            let guests = backend.guests().await.map_err(|e| e.to_string())?;
            let guest = guests
                .iter()
                .find(|guest| guest.vmid == vmid && guest.kind == kind)
                .ok_or_else(|| format!("machine inconnue: {kind}/{vmid}"))?;
            backend
                .action(&guest.node, &kind, vmid, &action)
                .await
                .map_err(|e| e.to_string())?;
            Ok(json!({ "ok": true, "vmid": vmid, "kind": kind, "action": action }))
        }
        other => Err(format!("outil inconnu: {other}")),
    }
}

/// Mois courant au format AAAA-MM.
pub fn current_month() -> String {
    let now = chrono::Local::now();
    format!("{}-{:02}", now.format("%Y"), now.format("%m"))
}

/// Chemin du fichier de configuration.
async fn config_path(state: &AppState) -> Result<std::path::PathBuf, String> {
    state
        .config
        .read()
        .await
        .source_path
        .clone()
        .ok_or_else(|| "le tableau de bord n'a pas de fichier de configuration".to_string())
}

/// Lit la configuration d'une application.
async fn read_service_config(state: &AppState, name: &str) -> Result<ServiceConfig, String> {
    let services = { state.service_configs.read().await.clone() };
    services
        .iter()
        .find(|service| service.name == name)
        .cloned()
        .ok_or_else(|| format!("application inconnue: {name}"))
}

/// Lit un argument chaine.
fn string_arg(arguments: &Value, key: &str) -> Result<String, String> {
    arguments
        .get(key)
        .and_then(|value| value.as_str())
        .map(str::to_string)
        .ok_or_else(|| format!("argument manquant: {key}"))
}

/// Construit une configuration d'application a partir des arguments.
///
/// Quand une configuration existante est fournie, seuls les champs presents
/// dans les arguments sont modifies.
fn service_from_arguments(
    arguments: &Value,
    existing: Option<ServiceConfig>,
) -> Result<ServiceConfig, String> {
    let is_new = existing.is_none();
    let mut service = existing.unwrap_or_default();
    let map: &Map<String, Value> = match arguments.as_object() {
        Some(map) => map,
        None => return Err("arguments invalides".to_string()),
    };

    if let Some(value) = map.get("new_name").and_then(|value| value.as_str()) {
        service.name = value.trim().to_string();
    }
    if let Some(value) = map.get("name").and_then(|value| value.as_str()) {
        // Sans configuration existante, le nom fixe la nouvelle tuile.
        if is_new {
            service.name = value.trim().to_string();
        }
    }
    if service.name.trim().is_empty() {
        return Err("le nom de l'application est obligatoire".to_string());
    }

    if let Some(value) = map.get("url") {
        service.url = optional_string(value);
    }
    if let Some(value) = map.get("group") {
        service.group = optional_string(value).unwrap_or_else(|| "Applications".to_string());
    }
    if let Some(value) = map.get("description") {
        service.description = optional_string(value);
    }
    if let Some(value) = map.get("icon") {
        service.icon = optional_string(value);
    }
    if let Some(value) = map.get("tags") {
        service.tags = value
            .as_array()
            .map(|list| {
                list.iter()
                    .filter_map(|item| item.as_str().map(str::to_string))
                    .collect()
            })
            .unwrap_or_default();
    }
    if let Some(value) = map.get("check") {
        service.check = optional_string(value);
    }
    if let Some(value) = map.get("target") {
        service.target = optional_string(value);
    }
    if let Some(value) = map.get("interval_seconds").and_then(|value| value.as_u64()) {
        service.interval_seconds = value.max(5);
    }
    if let Some(value) = map.get("version_url") {
        service.version_url = optional_string(value);
    }
    if let Some(value) = map.get("version_path") {
        service.version_path = optional_string(value);
    }
    if let Some(value) = map.get("version_header") {
        service.version_header = optional_string(value);
    }
    if let Some(value) = map.get("notify").and_then(|value| value.as_bool()) {
        service.notify = value;
    }

    Ok(service)
}

/// Chaine presente ou absente.
fn optional_string(value: &Value) -> Option<String> {
    match value.as_str() {
        Some(text) if text.trim().is_empty() => None,
        Some(text) => Some(text.trim().to_string()),
        None => None,
    }
}

#[cfg(test)]
// Les tests construisent un objet champ par champ : c'est plus lisible
// qu'un long bloc d'initialisation.
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;

    #[test]
    fn tool_list_is_complete() {
        let tools = tool_definitions();
        assert_eq!(tools.len(), 13);
        for tool in &tools {
            assert!(tool.get("name").and_then(|value| value.as_str()).is_some());
            assert!(tool
                .get("description")
                .and_then(|value| value.as_str())
                .map(|text| !text.is_empty())
                .unwrap_or(false));
            assert!(tool.get("inputSchema").is_some());
        }
    }

    #[test]
    fn protocol_negotiation() {
        assert_eq!(negotiate_protocol(Some("2024-11-05")), "2024-11-05");
        assert_eq!(negotiate_protocol(Some("inconnu")), PROTOCOL_VERSION);
        assert_eq!(negotiate_protocol(None), PROTOCOL_VERSION);
    }

    #[test]
    fn uri_encoding_roundtrip() {
        let name = "Home Assistant";
        let encoded = encode_uri(name);
        assert!(!encoded.contains(' '));
        assert_eq!(decode_uri(&encoded), name);
    }

    #[test]
    fn new_service_uses_arguments() {
        let arguments = json!({
            "name": "Test",
            "url": "http://test.lan/",
            "group": "Outils",
            "check": "http",
            "interval_seconds": 120,
        });
        let service = service_from_arguments(&arguments, None).unwrap();
        assert_eq!(service.name, "Test");
        assert_eq!(service.url.as_deref(), Some("http://test.lan/"));
        assert_eq!(service.group, "Outils");
        assert_eq!(service.interval_seconds, 120);
    }

    #[test]
    fn update_keeps_untouched_fields() {
        let mut existing = ServiceConfig::default();
        existing.name = "Test".to_string();
        existing.url = Some("http://test.lan/".to_string());
        existing.group = "Outils".to_string();
        existing.version_header = Some("X-Api-Key: abc".to_string());

        let arguments = json!({ "name": "Test", "description": "nouveau" });
        let service = service_from_arguments(&arguments, Some(existing)).unwrap();
        assert_eq!(service.name, "Test");
        assert_eq!(service.description.as_deref(), Some("nouveau"));
        assert_eq!(service.url.as_deref(), Some("http://test.lan/"));
        assert_eq!(service.group, "Outils");
        assert_eq!(service.version_header.as_deref(), Some("X-Api-Key: abc"));
    }

    #[test]
    fn update_can_rename() {
        let mut existing = ServiceConfig::default();
        existing.name = "Test".to_string();
        let arguments = json!({ "name": "Test", "new_name": "Renomme" });
        let service = service_from_arguments(&arguments, Some(existing)).unwrap();
        assert_eq!(service.name, "Renomme");
    }

    #[test]
    fn missing_name_is_refused() {
        let arguments = json!({ "url": "http://test.lan/" });
        assert!(service_from_arguments(&arguments, None).is_err());
    }
}
