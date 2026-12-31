//! Import a Dashy configuration into Proxydash services.
//!
//! Dashy stores its tiles in a YAML file. This module reads the most common
//! shapes and produces the matching Proxydash service definitions.

use serde_norway::Value;

use crate::config::ServiceConfig;

const ITEM_KEYS: [&str; 6] = ["apps", "items", "services", "links", "bookmarks", "tiles"];

fn as_string(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.trim().to_string()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn first_string(item: &Value, keys: &[&str]) -> Option<String> {
    for key in keys {
        if let Some(found) = item.get(key).and_then(as_string) {
            if !found.is_empty() {
                return Some(found);
            }
        }
    }
    None
}

/// Turn a Dashy icon field into something Proxydash can display.
fn pick_icon(icon: Option<&str>, name: &str) -> String {
    if let Some(icon) = icon {
        let trimmed = icon.trim();
        let looks_like_emoji = trimmed.chars().count() <= 3
            && !trimmed.starts_with("http")
            && !trimmed.starts_with("fas ")
            && !trimmed.starts_with("fab ")
            && !trimmed.starts_with("mdi ")
            && trimmed
                .chars()
                .next()
                .map(|c| !c.is_ascii_alphanumeric())
                .unwrap_or(false);
        if looks_like_emoji {
            return trimmed.to_string();
        }
    }
    monogram(name)
}

fn monogram(name: &str) -> String {
    name.chars()
        .find(|c| c.is_alphanumeric())
        .map(|c| c.to_uppercase().to_string())
        .unwrap_or_else(|| "◆".to_string())
}

/// Read a Dashy YAML document and return the matching services.
pub fn convert(document: &str) -> Result<Vec<ServiceConfig>, String> {
    let root: Value =
        serde_norway::from_str(document).map_err(|e| format!("YAML invalide: {e}"))?;

    let items = find_items(&root).ok_or_else(|| {
        "aucune liste d'applications trouvee (attendu: une sequence, ou une cle apps/items/services)"
            .to_string()
    })?;

    let mut services: Vec<ServiceConfig> = Vec::new();

    for item in items {
        if !matches!(item, Value::Mapping(_)) {
            continue;
        }

        let name = match first_string(item, &["name", "title"]) {
            Some(name) => name,
            None => continue,
        };

        let url = first_string(item, &["href", "url", "link", "uri", "appUrl"]);
        let icon = first_string(item, &["icon"]);
        let icon_value = pick_icon(icon.as_deref(), &name);
        let description = first_string(item, &["description", "subtitle"]);
        let group = first_string(item, &["group", "category", "section"])
            .unwrap_or_else(|| "Applications".to_string());

        let tags = match item.get("tags") {
            Some(Value::String(tags)) => tags
                .split(',')
                .map(|tag| tag.trim().to_string())
                .filter(|tag| !tag.is_empty())
                .collect(),
            Some(Value::Sequence(list)) => list
                .iter()
                .filter_map(as_string)
                .map(|tag| tag.trim().to_string())
                .filter(|tag| !tag.is_empty())
                .collect(),
            _ => Vec::new(),
        };

        let widget_type = item
            .get("widget")
            .and_then(|widget| widget.get("type"))
            .and_then(as_string)
            .unwrap_or_default();

        let wants_status = match item.get("status") {
            Some(Value::Bool(flag)) => *flag,
            Some(other) => as_string(other)
                .map(|value| value != "false")
                .unwrap_or(false),
            None => false,
        };

        // Dashy can ping another URL than the one opened in the browser.
        let ping_url = item
            .get("widget")
            .and_then(|widget| widget.get("ping"))
            .and_then(|ping| ping.get("url"))
            .and_then(as_string);
        let target = ping_url.clone().or_else(|| url.clone());

        let check = if target.is_some() && (wants_status || widget_type == "ping") {
            Some("http".to_string())
        } else {
            Some("none".to_string())
        };

        services.push(ServiceConfig {
            name,
            url: url.clone(),
            icon: Some(icon_value),
            group,
            description,
            tags,
            check,
            notify: true,
            auth: None,
            version_url: None,
            version_path: None,
            version_header: None,
            update_path: None,
            proxmox_guest: None,
            ha_url: None,
            ha_token: None,
            target,
            verify_tls: None,
            interval_seconds: 60,
            expect_status: None,
            timeout_ms: 5000,
            failure_threshold: None,
            mute_until: None,
            widgets: Vec::new(),
        });
    }

    if services.is_empty() {
        return Err("aucune application exploitable trouvee dans le fichier Dashy".to_string());
    }
    Ok(services)
}

fn find_items(root: &Value) -> Option<&Vec<Value>> {
    if let Value::Sequence(list) = root {
        return Some(list);
    }
    if let Value::Mapping(map) = root {
        for key in ITEM_KEYS {
            if let Some(Value::Sequence(list)) = map.get(Value::String(key.to_string())) {
                return Some(list);
            }
        }
        // Fallback: the first sequence of mappings found in the document.
        for (_, value) in map {
            if let Value::Sequence(list) = value {
                if list.iter().any(|item| matches!(item, Value::Mapping(_))) {
                    return Some(list);
                }
            }
        }
    }
    None
}

fn escape_toml(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

/// Render the services as a Proxydash configuration file.
pub fn to_config(services: &[ServiceConfig]) -> String {
    let mut out = String::new();
    out.push_str("# Fichier genere depuis une configuration Dashy par Proxydash.\n");
    out.push_str("# Adaptez les categories, les sondes et les widgets selon vos besoins.\n\n");
    out.push_str("[dashboard]\n");
    out.push_str("title = \"Proxydash\"\n");
    out.push_str("refresh_seconds = 10\n\n");

    for service in services {
        out.push_str("[[services]]\n");
        out.push_str(&format!("name = \"{}\"\n", escape_toml(&service.name)));
        if let Some(url) = &service.url {
            out.push_str(&format!("url = \"{}\"\n", escape_toml(url)));
        }
        if let Some(icon) = &service.icon {
            out.push_str(&format!("icon = \"{}\"\n", escape_toml(icon)));
        }
        out.push_str(&format!("group = \"{}\"\n", escape_toml(&service.group)));
        if let Some(description) = &service.description {
            out.push_str(&format!("description = \"{}\"\n", escape_toml(description)));
        }
        if !service.tags.is_empty() {
            let tags = service
                .tags
                .iter()
                .map(|tag| format!("\"{}\"", escape_toml(tag)))
                .collect::<Vec<_>>()
                .join(", ");
            out.push_str(&format!("tags = [{}]\n", tags));
        }
        out.push_str(&format!(
            "check = \"{}\"\n",
            service.check.clone().unwrap_or_else(|| "none".to_string())
        ));
        if let Some(target) = &service.target {
            out.push_str(&format!("target = \"{}\"\n", escape_toml(target)));
        }
        out.push_str("interval_seconds = 60\n\n");
    }
    out
}
