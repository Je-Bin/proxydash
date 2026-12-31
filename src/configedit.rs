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
    // Une copie de securite : le fichier porte des secrets et l'ecriture
    // se fait depuis l'interface. La version precedente permet de
    // revenir en arriere.
    let backup = path.with_extension("toml.bak");
    if path.exists() {
        if let Err(failure) = std::fs::copy(path, &backup) {
            tracing::warn!("copie de securite impossible: {failure}");
        }
    }

    let temporary = path.with_extension("toml.tmp");
    std::fs::write(&temporary, content).map_err(|e| e.to_string())?;

    // Le fichier de configuration porte des secrets : il garde les
    // permissions de l'original (0600 en production). Le fichier temporaire
    // est cree avec le umask par defaut, souvent 0644, et le renommage
    // remplacait l'inode d'origine.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(path)
            .map(|meta| meta.permissions().mode() & 0o777)
            .unwrap_or(0o600);
        let _ = std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(mode));
    }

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

/// Echappe une valeur pour une chaine TOML.
///
/// Les caracteres de controle sont echappes aussi : un saut de ligne ecrit
/// tel quel cassait le fichier de configuration, et l'application demarrait
/// ensuite en mode demonstration, sans aucune tuile.
fn escape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c == '\u{7f}' => {
                out.push_str(&format!("\\u{:04X}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

/// Relit une valeur TOML echappee par `escape`.
fn unescape(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut characters = value.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        match characters.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('"') => out.push('"'),
            Some('\\') => out.push('\\'),
            Some('u') => {
                let hex: String = characters.by_ref().take(4).collect();
                match u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32) {
                    Some(decoded) => out.push(decoded),
                    None => {
                        out.push_str("\\u");
                        out.push_str(&hex);
                    }
                }
            }
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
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
    out.push_str(&format!(
        "  interval_seconds = {}\n",
        widget.interval_seconds.max(10)
    ));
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
    if let Some(threshold) = service.failure_threshold {
        if threshold > 1 {
            out.push_str(&format!("failure_threshold = {}\n", threshold));
        }
    }
    if let Some(mute) = &service.mute_until {
        if !mute.trim().is_empty() {
            out.push_str(&format!("mute_until = \"{}\"\n", escape(mute)));
        }
    }
    out.push_str(&format!(
        "interval_seconds = {}\n",
        service.interval_seconds.max(5)
    ));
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
            let value = rest.trim();
            let value = value
                .strip_prefix('"')
                .and_then(|inner| inner.strip_suffix('"'))
                .unwrap_or(value);
            // Un nom contenant un guillemet echappe doit etre retrouve :
            // sinon la modification ajoutait un second bloc au lieu de
            // remplacer le premier.
            return Some(unescape(value));
        }
    }
    None
}

/// Indique si une ligne ouvre une table de premier niveau.
fn is_table_header(trimmed: &str) -> bool {
    trimmed.starts_with('[') && trimmed.ends_with(']') && trimmed.len() > 1
}

/// Retire du preambule le bloc `[[checks]]` portant ce nom.
///
/// Un point de controle est expose comme une application : modifie ou
/// supprime depuis l'interface, son bloc doit disparaitre du fichier, sinon
/// la modification ajoutait un second bloc et la tuile existait deux fois,
/// ou la suppression ne faisait rien.
fn take_check_block(preamble: &str, name: &str) -> (String, Option<String>) {
    let mut out = String::new();
    let mut current: Option<String> = None;
    let mut found: Option<String> = None;

    for line in preamble.lines() {
        let trimmed = line.trim();

        if trimmed == "[[checks]]" {
            if let Some(block) = current.take() {
                if found.is_none() && service_name(&block).as_deref() == Some(name) {
                    found = Some(block);
                } else {
                    out.push_str(&block);
                }
            }
            current = Some(String::from("\n[[checks]]\n"));
            continue;
        }

        let is_sub = trimmed.starts_with("[[checks.");
        if is_table_header(trimmed) && !is_sub {
            if let Some(block) = current.take() {
                if found.is_none() && service_name(&block).as_deref() == Some(name) {
                    found = Some(block);
                } else {
                    out.push_str(&block);
                }
            }
            out.push_str(line);
            out.push('\n');
            continue;
        }

        match current.as_mut() {
            Some(block) => {
                block.push_str(line);
                block.push('\n');
            }
            None => {
                out.push_str(line);
                out.push('\n');
            }
        }
    }

    if let Some(block) = current.take() {
        if found.is_none() && service_name(&block).as_deref() == Some(name) {
            found = Some(block);
        } else {
            out.push_str(&block);
        }
    }

    (out, found)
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

/// Verifie que le fichier reste un TOML valide avant de l'ecrire.
///
/// Une valeur mal echappee ne doit jamais atteindre le disque : le fichier
/// illisible ferait demarrer l'application en mode demonstration, sans
/// aucune tuile.
fn validate(text: &str) -> Result<(), String> {
    toml::from_str::<toml::Value>(text)
        .map(|_| ())
        .map_err(|e| format!("configuration resultante invalide: {e}"))
}

/// Conserve les commentaires du bloc remplace.
///
/// Le bloc est reecrit a partir de la configuration : les annotations de
/// l'utilisateur, y compris des reglages commentes, doivent rester avec
/// leur application.
fn attach_comments(rendered: &str, ancien: &str) -> String {
    let commentaires: Vec<&str> = ancien
        .lines()
        .map(str::trim)
        .filter(|ligne| ligne.starts_with('#'))
        .collect();
    if commentaires.is_empty() {
        return rendered.to_string();
    }
    let mut out = String::new();
    let mut insere = false;
    for ligne in rendered.lines() {
        out.push_str(ligne);
        out.push('\n');
        if !insere && ligne.trim() == "[[services]]" {
            for commentaire in &commentaires {
                out.push_str(commentaire);
                out.push('\n');
            }
            insere = true;
        }
    }
    out
}

/// Write the whole configuration file.
///
/// The content is validated first and the previous version is kept as a
/// backup: an import from the interface must not be able to break the
/// dashboard.
pub fn write_config(path: &Path, content: &str) -> Result<(), String> {
    validate(content)?;
    write_atomic(path, content)
}

/// Add or replace a service, keeping the rest of the file untouched.
pub fn upsert(path: &Path, service: &ServiceConfig) -> Result<(), String> {
    upsert_renamed(path, service, None)
}

/// Ajoute ou remplace une application.
///
/// `previous_name` designe le bloc a remplacer quand l'application change
/// de nom : sans lui, un renommage ajoutait un second bloc au lieu de
/// renommer le premier.
pub fn upsert_renamed(
    path: &Path,
    service: &ServiceConfig,
    previous_name: Option<&str>,
) -> Result<(), String> {
    let _guard = write_lock();
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let (mut preamble, mut blocks) = split(&text);
    let rendered = render_service(service);

    let cible = previous_name.unwrap_or(service.name.as_str());
    let mut replaced = false;
    for block in blocks.iter_mut() {
        if service_name(block).as_deref() == Some(cible) {
            *block = attach_comments(&rendered, block);
            replaced = true;
            break;
        }
    }
    if !replaced {
        // Un point de controle modifie devient une application : son bloc
        // [[checks]] est remplace, sinon la tuile existait deux fois.
        let (reste, check) = take_check_block(&preamble, cible);
        if let Some(block) = check {
            preamble = reste;
            blocks.push(attach_comments(&rendered, &block));
            replaced = true;
        }
    }
    if !replaced {
        blocks.push(rendered);
    }

    let mut out = preamble;
    for block in blocks {
        out.push_str(&block);
    }
    let out = tidy(&out);
    validate(&out)?;
    write_atomic(path, &out)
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
                // Un bloc commente se termine a la premiere ligne qui n'est
                // pas un commentaire, ou au prochain en-tete de table
                // commente : sinon la section commentee qui suivait, et sa
                // documentation, disparaissaient du fichier.
                let en_tete_commente = trimmed.starts_with('#')
                    && is_table_header(trimmed.trim_start_matches('#').trim());
                if !trimmed.starts_with('#') || en_tete_commente {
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

    validate(&result)?;
    write_atomic(path, &result)
}

/// Remove a service from the file.
pub fn remove(path: &Path, name: &str) -> Result<bool, String> {
    let _guard = write_lock();
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let (mut preamble, blocks) = split(&text);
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
        // Un point de controle supprime depuis l'interface doit disparaitre
        // du fichier, lui aussi.
        let (reste, check) = take_check_block(&preamble, name);
        if check.is_some() {
            preamble = reste;
            removed = true;
        }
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
        if let Some(block) = blocks
            .iter()
            .find(|block| service_name(block).as_deref() == Some(name.as_str()))
        {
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
// Les tests construisent un objet champ par champ : c'est plus lisible
// qu'un long bloc d'initialisation.
#[allow(clippy::field_reassign_with_default)]
mod tests {
    use super::*;

    fn sample() -> &'static str {
        "# entete du fichier\n[server]\nport = 8080\n\n[[categories]]\nname = \"Media\"\n\n[[services]]\nname = \"Sonarr\"\nurl = \"http://sonarr.lan/\"\n\n[[services]]\nname = \"Radarr\"\nurl = \"http://radarr.lan/\"\n"
    }

    #[test]
    fn les_options_du_seuil_et_de_l_exclusion_sont_ecrites() {
        let dir = std::env::temp_dir().join(format!("proxydash-cfg-opt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("proxydash.toml");
        std::fs::write(&path, sample()).unwrap();

        let mut service = ServiceConfig::default();
        service.name = "Test".to_string();
        service.failure_threshold = Some(3);
        service.mute_until = Some("2026-12-31T18:00:00".to_string());
        upsert(&path, &service).unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("failure_threshold = 3"),
            "le seuil n'est pas ecrit"
        );
        assert!(
            text.contains("mute_until = \"2026-12-31T18:00:00\""),
            "l'exclusion n'est pas ecrite"
        );
        // La relecture retrouve les valeurs.
        let relu = crate::config::Config::from_file(&path).unwrap();
        let trouve = relu
            .services
            .iter()
            .find(|service| service.name == "Test")
            .expect("service absent");
        assert_eq!(trouve.failure_threshold, Some(3));
        assert_eq!(trouve.mute_until.as_deref(), Some("2026-12-31T18:00:00"));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn une_copie_de_securite_est_ecrite_avant_la_modification() {
        let dir = std::env::temp_dir().join(format!("proxydash-cfg-bak-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("proxydash.toml");
        std::fs::write(&path, sample()).unwrap();

        let mut service = ServiceConfig::default();
        service.name = "Test".to_string();
        upsert(&path, &service).unwrap();

        // La version precedente est conservee a cote du fichier.
        let backup = dir.join("proxydash.toml.bak");
        assert!(backup.exists(), "pas de copie de securite");
        let avant = std::fs::read_to_string(&backup).unwrap();
        assert!(
            avant.contains("Sonarr"),
            "la copie ne contient pas l'ancienne version"
        );
        let apres = std::fs::read_to_string(&path).unwrap();
        assert!(apres.contains("Test"), "le fichier n'a pas ete modifie");
        std::fs::remove_dir_all(&dir).ok();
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
        let text = format!(
            "{}{}",
            sample(),
            "[proxmox]\nendpoint = \"https://vieux\"\nsecret = \"x\"\n"
        );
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

    fn avec_checks() -> &'static str {
        "# entete du fichier\n[server]\nport = 8080\n\n[[services]]\nname = \"Sonarr\"\nurl = \"http://sonarr.lan/\"\n\n# Un point de controle, sans tuile.\n[[checks]]\nname = \"Passerelle\"\nkind = \"tcp\"\nhost = \"192.0.2.1\"\nport = 443\ninterval_seconds = 30\n\n[[checks]]\nname = \"NAS\"\nkind = \"dns\"\nhost = \"nas.lan\"\ninterval_seconds = 120\n"
    }

    #[test]
    fn un_point_de_controle_modifie_n_est_pas_duplique() {
        let dir = std::env::temp_dir().join(format!("proxydash-cfg-checks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("proxydash.toml");
        std::fs::write(&path, avec_checks()).unwrap();

        let mut service = ServiceConfig::default();
        service.name = "Passerelle".to_string();
        service.url = Some("http://192.0.2.1".to_string());
        upsert_renamed(&path, &service, Some("Passerelle")).unwrap();

        let text = std::fs::read_to_string(&path).unwrap();
        // Une seule entree portant ce nom, et plus de bloc [[checks]] pour lui.
        assert_eq!(text.matches("name = \"Passerelle\"").count(), 1);
        assert!(text.contains("[[services]]\nname = \"Passerelle\""));
        // L'autre point de controle et le commentaire sont intacts.
        assert!(text.contains("name = \"NAS\""));
        assert_eq!(text.matches("[[checks]]").count(), 1);
        assert!(text.contains("# Un point de controle, sans tuile."));
        assert!(text.contains("name = \"Sonarr\""));
        validate(&text).unwrap();
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn un_point_de_controle_supprime_disparait() {
        let dir =
            std::env::temp_dir().join(format!("proxydash-cfg-checks2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("proxydash.toml");
        std::fs::write(&path, avec_checks()).unwrap();

        assert!(remove(&path, "Passerelle").unwrap());
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains("Passerelle"));
        assert!(text.contains("name = \"NAS\""));
        assert!(text.contains("name = \"Sonarr\""));
        // Un nom absent ne retire rien.
        assert!(!remove(&path, "Inconnu").unwrap());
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
