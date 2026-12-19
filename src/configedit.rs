//! Edit the service list of the configuration file in place.
//!
//! The file is rewritten block by block so the comments, the other sections
//! and the formatting of the user are preserved.

use std::path::Path;

use crate::config::{ProxmoxConfig, ServiceConfig, WidgetConfig};

fn escape(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn render_widget(widget: &WidgetConfig) -> String {
    let mut out = String::new();
    out.push_str("\n  [[services.widgets]]\n");
    out.push_str(&format!("  label = \"{}\"\n", escape(&widget.label)));
    out.push_str(&format!("  url = \"{}\"\n", escape(&widget.url)));
    if let Some(path) = &widget.json_path {
        out.push_str(&format!("  json_path = \"{}\"\n", escape(path)));
    }
    if let Some(unit) = &widget.unit {
        out.push_str(&format!("  unit = \"{}\"\n", escape(unit)));
    }
    if let Some(header) = &widget.header {
        out.push_str(&format!("  header = \"{}\"\n", escape(header)));
    }
    if let Some(auth) = &widget.auth {
        out.push_str(&format!("  auth = \"{}\"\n", escape(auth)));
    }
    out.push_str(&format!("  interval_seconds = {}\n", widget.interval_seconds.max(10)));
    out
}

/// Render a service as a TOML block.
pub fn render_service(service: &ServiceConfig) -> String {
    let mut out = String::new();
    out.push_str("[[services]]\n");
    out.push_str(&format!("name = \"{}\"\n", escape(&service.name)));
    if let Some(url) = &service.url {
        out.push_str(&format!("url = \"{}\"\n", escape(url)));
    }
    if let Some(icon) = &service.icon {
        out.push_str(&format!("icon = \"{}\"\n", escape(icon)));
    }
    out.push_str(&format!("group = \"{}\"\n", escape(&service.group)));
    if let Some(description) = &service.description {
        out.push_str(&format!("description = \"{}\"\n", escape(description)));
    }
    if !service.tags.is_empty() {
        let tags = service
            .tags
            .iter()
            .map(|tag| format!("\"{}\"", escape(tag)))
            .collect::<Vec<_>>()
            .join(", ");
        out.push_str(&format!("tags = [{}]\n", tags));
    }
    if let Some(check) = &service.check {
        out.push_str(&format!("check = \"{}\"\n", escape(check)));
    }
    if let Some(auth) = &service.auth {
        out.push_str(&format!("auth = \"{}\"\n", escape(auth)));
    }
    if let Some(url) = &service.version_url {
        out.push_str(&format!("version_url = \"{}\"\n", escape(url)));
    }
    if let Some(path) = &service.version_path {
        out.push_str(&format!("version_path = \"{}\"\n", escape(path)));
    }
    if let Some(header) = &service.version_header {
        out.push_str(&format!("version_header = \"{}\"\n", escape(header)));
    }
    if let Some(target) = &service.target {
        out.push_str(&format!("target = \"{}\"\n", escape(target)));
    }
    out.push_str(&format!("interval_seconds = {}\n", service.interval_seconds.max(5)));
    for widget in &service.widgets {
        out.push_str(&render_widget(widget));
    }
    out
}

fn service_name(block: &str) -> Option<String> {
    for line in block.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix("name = ") {
            return Some(rest.trim().trim_matches('"').to_string());
        }
    }
    None
}

/// Split the file into the preamble and the service blocks.
fn split(text: &str) -> (String, Vec<String>) {
    let mut preamble = String::new();
    let mut blocks: Vec<String> = Vec::new();
    let mut current: Option<String> = None;

    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed == "[[services]]" {
            if let Some(block) = current.take() {
                blocks.push(block);
            }
            current = Some(String::from("\n[[services]]\n"));
            continue;
        }
        let starts_table = trimmed.starts_with('[')
            && !trimmed.starts_with("[[services.widgets]]")
            && !trimmed.starts_with("[[checks]]")
            && trimmed.len() > 1
            && trimmed.ends_with(']');
        if starts_table {
            if let Some(block) = current.take() {
                preamble.push_str(&block);
                preamble.push('\n');
                blocks.push(block);
            } else {
                preamble.push_str(line);
                preamble.push('\n');
            }
            continue;
        }
        match current.as_mut() {
            Some(block) => {
                block.push_str(line);
                block.push('\n');
            }
            None => {
                preamble.push_str(line);
                preamble.push('\n');
            }
        }
    }
    if let Some(block) = current.take() {
        blocks.push(block);
    }
    (preamble, blocks)
}

/// Add or replace a service, keeping the rest of the file untouched.
pub fn upsert(path: &Path, service: &ServiceConfig) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let (preamble, mut blocks) = split(&text);
    let rendered = render_service(service);

    let mut replaced = false;
    for block in blocks.iter_mut() {
        if service_name(block).as_deref() == Some(service.name.as_str()) {
            *block = rendered.clone();
            replaced = true;
            break;
        }
    }
    if !replaced {
        blocks.push(rendered);
    }

    let mut out = preamble;
    for block in blocks {
        out.push_str(&block);
    }
    std::fs::write(path, out).map_err(|e| e.to_string())
}


/// Ecrit ou met a jour la section [proxmox] du fichier de configuration.
///
/// Les autres sections et les commentaires de l'utilisateur sont conserves.
pub fn set_proxmox(path: &Path, proxmox: &ProxmoxConfig) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;

    let mut block = String::from("[proxmox]\n");
    block.push_str(&format!("endpoint = \"{}\"\n", escape(&proxmox.endpoint)));
    if !proxmox.token_id.is_empty() {
        block.push_str(&format!("token_id = \"{}\"\n", escape(&proxmox.token_id)));
    }
    if !proxmox.secret.is_empty() {
        block.push_str(&format!("secret = \"{}\"\n", escape(&proxmox.secret)));
    }
    if !proxmox.username.is_empty() {
        block.push_str(&format!("username = \"{}\"\n", escape(&proxmox.username)));
    }
    if !proxmox.password.is_empty() {
        block.push_str(&format!("password = \"{}\"\n", escape(&proxmox.password)));
    }
    block.push_str(&format!("verify_tls = {}\n", proxmox.verify_tls));
    block.push_str(&format!("demo = {}\n", proxmox.demo));

    // Retire l'ancienne section [proxmox] si elle existe.
    let mut out: Vec<String> = Vec::new();
    let mut skipping = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed == "[proxmox]" {
            skipping = true;
            continue;
        }
        if skipping {
            // La section se termine a la prochaine table de premier niveau.
            if trimmed.starts_with('[') && !trimmed.starts_with("[[services") {
                skipping = false;
                out.push(String::new());
            } else {
                continue;
            }
        }
        out.push(line.to_string());
    }

    let mut result = out.join("\n");
    while result.ends_with('\n') {
        result.pop();
    }
    result.push('\n');
    result.push('\n');
    result.push_str(&block);

    std::fs::write(path, result).map_err(|e| e.to_string())
}

/// Remove a service from the file.
pub fn remove(path: &Path, name: &str) -> Result<bool, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let (preamble, blocks) = split(&text);
    let mut kept: Vec<String> = Vec::new();
    let mut removed = false;
    for block in blocks {
        if service_name(&block).as_deref() == Some(name) {
            removed = true;
            continue;
        }
        kept.push(block);
    }
    if !removed {
        return Ok(false);
    }
    let mut out = preamble;
    for block in kept {
        out.push_str(&block);
    }
    std::fs::write(path, out).map_err(|e| e.to_string())?;
    Ok(true)
}

/// Rewrite the service blocks in the given order.
pub fn reorder(path: &Path, names: &[String]) -> Result<(), String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let (preamble, blocks) = split(&text);

    let mut ordered: Vec<String> = Vec::new();
    for name in names {
        if let Some(block) = blocks.iter().find(|block| service_name(block).as_deref() == Some(name.as_str())) {
            ordered.push(block.clone());
        }
    }
    for block in &blocks {
        let name = service_name(block).unwrap_or_default();
        if !names.contains(&name) {
            ordered.push(block.clone());
        }
    }

    let mut out = preamble;
    for block in ordered {
        out.push_str(&block);
    }
    std::fs::write(path, out).map_err(|e| e.to_string())
}
