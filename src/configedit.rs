//! Edit the service list of the configuration file in place.
//!
//! The file is rewritten block by block so the comments, the other sections
//! and the formatting of the user are preserved.

use std::path::Path;
use std::sync::{Mutex, MutexGuard, OnceLock};

use crate::config::{ProxmoxConfig, ServiceConfig, WidgetConfig};

/// Verrou d'ecriture du fichier de configuration.
///
/// Deux requetes simultanees (par exemple une edition depuis l'interface et
/// une commande MCP) lisaient puis reecrivaient le fichier : la seconde
/// ecriture ecrasait la premiere. Le verrou serialise les operations.
fn write_lock() -> MutexGuard<'static, ()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|failure| failure.into_inner())
}

/// Ecrit un fichier de maniere atomique.
///
/// Le contenu est ecrit dans un fichier temporaire du meme dossier, puis
/// renomme : une coupure de courant ne laisse jamais un fichier a moitie
/// ecrit, et un lecteur concurrent voit soit l'ancien, soit le nouveau
/// contenu.
fn write_atomic(path: &Path, content: &str) -> Result<(), String> {
    let temporary = path.with_extension("toml.tmp");
    std::fs::write(&temporary, content).map_err(|e| e.to_string())?;
    match std::fs::rename(&temporary, path) {
        Ok(()) => Ok(()),
        Err(failure) => {
            let _ = std::fs::remove_file(&temporary);
            Err(failure.to_string())
        }
    }
}

/// Nettoie le fichier avant ecriture.
///
/// Les blocs sont recomposes a chaque modification : sans ce nettoyage, le
/// fichier gagnait des lignes vides a chaque passage, jusqu'a devenir
/// illisible. Au plus une ligne vide d'affilee, et un seul saut de ligne a
/// la fin du fichier.
fn tidy(text: &str) -> String {
    let mut out = String::new();
    let mut blank = false;
    for line in text.lines() {
        if line.trim().is_empty() {
            if !blank {
                out.push('\n');
            }
            blank = true;
            continue;
        }
        blank = false;
        out.push_str(line);
        out.push('\n');
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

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
    if widget.timeout_ms != 5000 {
        out.push_str(&format!("  timeout_ms = {}\n", widget.timeout_ms));
    }
    out
}

/// Render a service as a TOML block.
///
/// Every field of the configuration is written back, so that editing an
/// application never silently drops a setting such as the Proxmox guest or
/// the Home Assistant token.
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
    if !service.notify {
        out.push_str("notify = false\n");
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
    if let Some(path) = &service.update_path {
        out.push_str(&format!("update_path = \"{}\"\n", escape(path)));
    }
    if let Some(guest) = &service.proxmox_guest {
        out.push_str(&format!("proxmox_guest = \"{}\"\n", escape(guest)));
    }
    if let Some(url) = &service.ha_url {
        out.push_str(&format!("ha_url = \"{}\"\n", escape(url)));
    }
    if let Some(token) = &service.ha_token {
        out.push_str(&format!("ha_token = \"{}\"\n", escape(token)));
    }
    if let Some(target) = &service.target {
        out.push_str(&format!("target = \"{}\"\n", escape(target)));
    }
    if service.verify_tls == Some(false) {
        out.push_str("verify_tls = false\n");
    }
    out.push_str(&format!("interval_seconds = {}\n", service.interval_seconds.max(5)));
    if let Some(status) = service.expect_status {
        out.push_str(&format!("expect_status = {}\n", status));
    }
    if service.timeout_ms != 5000 {
        out.push_str(&format!("timeout_ms = {}\n", service.timeout_ms));
    }
    for widget in &service.widgets {
        out.push_str(&render_widget(widget));
    }
    out
}

/// Render the [proxmox] section.
fn render_proxmox(proxmox: &ProxmoxConfig) -> String {
    let mut out = String::from("[proxmox]\n");
    out.push_str(&format!("endpoint = \"{}\"\n", escape(&proxmox.endpoint)));
    if !proxmox.token_id.is_empty() {
        out.push_str(&format!("token_id = \"{}\"\n", escape(&proxmox.token_id)));
    }
    if !proxmox.secret.is_empty() {
        out.push_str(&format!("secret = \"{}\"\n", escape(&proxmox.secret)));
    }
    if !proxmox.username.is_empty() {
        out.push_str(&format!("username = \"{}\"\n", escape(&proxmox.username)));
    }
    if !proxmox.password.is_empty() {
        out.push_str(&format!("password = \"{}\"\n", escape(&proxmox.password)));
    }
    out.push_str(&format!("verify_tls = {}\n", proxmox.verify_tls));
    out.push_str(&format!("demo = {}\n", proxmox.demo));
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

/// Indique si une ligne ouvre une table de premier niveau.
fn is_table_header(trimmed: &str) -> bool {
    trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() > 1
}

/// Split the file into the preamble and the service blocks.
///
/// Everything that is not an application goes to the preamble, in the order
/// it was read. A table of first level closes the application block in
/// progress: nothing is ever duplicated or lost.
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

        // Les widgets appartiennent au bloc de leur application.
        let is_widget = trimmed.starts_with("[[services.widgets]]");
        if is_table_header(trimmed) && !is_widget {
            if let Some(block) = current.take() {
                blocks.push(block);
            }
            preamble.push_str(line);
            preamble.push('\n');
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
    let _guard = write_lock();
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
    write_atomic(path, &tidy(&out))
}

/// Ecrit ou met a jour la section [proxmox] du fichier de configuration.
///
/// Les autres sections et les commentaires de l'utilisateur sont conserves.
pub fn set_proxmox(path: &Path, proxmox: &ProxmoxConfig) -> Result<(), String> {
    let _guard = write_lock();
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let block = render_proxmox(proxmox);

    // L'ancienne section est retiree, qu'elle soit active ou commentee.
    // Elle se termine a la prochaine table, quel que soit son type.
    let mut kept: Vec<&str> = Vec::new();
    let mut skipping = false;
    let mut skipping_comment = false;
    for line in text.lines() {
        let trimmed = line.trim();

        if trimmed == "[proxmox]" || trimmed == "# [proxmox]" {
            skipping = true;
            skipping_comment = trimmed.starts_with('#');
            continue;
        }

        if skipping {
            if skipping_comment {
                // Un bloc commente : il se termine a la premiere ligne
                // qui n'est pas un commentaire.
                if !trimmed.starts_with('#') {
                    skipping = false;
                    skipping_comment = false;
                    kept.push(line);
                }
                continue;
            }
            // Une section active : elle se termine a la prochaine table.
            if is_table_header(trimmed) {
                skipping = false;
                kept.push(line);
                continue;
            }
            continue;
        }

        kept.push(line);
    }

    let mut result = kept.join("\n");
    while result.ends_with('\n') {
        result.pop();
    }
    result.push('\n');
    result.push('\n');
    result.push_str(&block);

    write_atomic(path, &result)
}

/// Remove a service from the file.
pub fn remove(path: &Path, name: &str) -> Result<bool, String> {
    let _guard = write_lock();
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
    write_atomic(path, &tidy(&out))?;
    Ok(true)
}

/// Rewrite the service blocks in the given order.
pub fn reorder(path: &Path, names: &[String]) -> Result<(), String> {
    let _guard = write_lock();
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
    write_atomic(path, &tidy(&out))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> &'static str {
        "# entete du fichier\n[server]\nport = 8080\n\n[[categories]]\nname = \"Media\"\n\n[[services]]\nname = \"Sonarr\"\nurl = \"http://sonarr.lan/\"\n\n[[services]]\nname = \"Radarr\"\nurl = \"http://radarr.lan/\"\n"
    }

    #[test]
    fn split_keeps_every_block_once() {
        let (preamble, blocks) = split(sample());
        assert_eq!(blocks.len(), 2);
        assert!(preamble.contains("[[categories]]"));
        assert!(preamble.contains("[server]"));
        assert_eq!(preamble.matches("[[services]]").count(), 0);
    }

    #[test]
    fn table_after_service_does_not_duplicate_it() {
        let text = "[[services]]\nname = \"Sonarr\"\n\n[[categories]]\nname = \"Media\"\n";
        let (preamble, blocks) = split(text);
        assert_eq!(blocks.len(), 1);
        assert!(preamble.contains("[[categories]]"));
        assert_eq!(preamble.matches("Sonarr").count(), 0);
    }

    #[test]
    fn render_service_writes_every_field() {
        let mut service = ServiceConfig::default();
        service.name = "Test".to_string();
        service.proxmox_guest = Some("maison-lxc".to_string());
        service.ha_url = Some("http://ha.lan:8123".to_string());
        service.ha_token = Some("jeton".to_string());
        service.expect_status = Some(204);
        service.update_path = Some("data.update".to_string());
        let rendered = render_service(&service);
        assert!(rendered.contains("proxmox_guest = \"maison-lxc\""));
        assert!(rendered.contains("ha_url = \"http://ha.lan:8123\""));
        assert!(rendered.contains("ha_token = \"jeton\""));
        assert!(rendered.contains("expect_status = 204"));
        assert!(rendered.contains("update_path = \"data.update\""));
    }

    #[test]
    fn set_proxmox_keeps_services() {
        let dir = std::env::temp_dir().join(format!("proxydash-cfg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("proxydash.toml");
        std::fs::write(&path, sample()).unwrap();

        let mut proxmox = ProxmoxConfig::default();
        proxmox.endpoint = "https://192.0.2.10:8006".to_string();
        proxmox.token_id = "proxydash@pve!dash".to_string();
        proxmox.secret = "secret".to_string();
        set_proxmox(&path, &proxmox).unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("Sonarr"));
        assert!(text.contains("Radarr"));
        assert!(text.contains("[[categories]]"));
        assert!(text.contains("endpoint = \"https://192.0.2.10:8006\""));
        assert_eq!(text.matches("[proxmox]").count(), 1);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn set_proxmox_replaces_existing_section() {
        let dir = std::env::temp_dir().join(format!("proxydash-cfg2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("proxydash.toml");
        let text = format!("{}{}", sample(), "[proxmox]\nendpoint = \"https://vieux\"\nsecret = \"x\"\n");
        std::fs::write(&path, text).unwrap();

        let mut proxmox = ProxmoxConfig::default();
        proxmox.endpoint = "https://neuf".to_string();
        set_proxmox(&path, &proxmox).unwrap();

        let out = std::fs::read_to_string(&path).unwrap();
        assert!(out.contains("https://neuf"));
        assert!(!out.contains("https://vieux"));
        assert_eq!(out.matches("[proxmox]").count(), 1);
        assert!(out.contains("Sonarr"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn ajout_puis_suppression_redonne_le_fichier_initial() {
        let dir = std::env::temp_dir().join(format!("proxydash-cfg3-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("proxydash.toml");
        std::fs::write(&path, sample()).unwrap();
        let avant = std::fs::read_to_string(&path).unwrap();

        let mut service = ServiceConfig::default();
        service.name = "Test".to_string();
        service.url = Some("http://192.0.2.10:9999/".to_string());
        service.group = "Test".to_string();
        service.target = Some("http://192.0.2.10:9999/".to_string());

        upsert(&path, &service).unwrap();
        let pendant = std::fs::read_to_string(&path).unwrap();
        assert!(pendant.contains("Test"));
        assert!(!pendant.contains("\n\n\n"), "pas de lignes vides en trop");

        assert!(remove(&path, "Test").unwrap());
        let apres = std::fs::read_to_string(&path).unwrap();
        assert_eq!(avant, apres, "le fichier doit rester identique");
        std::fs::remove_dir_all(&dir).ok();
    }
}
