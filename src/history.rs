//! Persistance de l'historique de disponibilite.
//!
//! Les incidents et les seaux de disponibilite ne vivaient qu'en memoire : un
//! redemarrage du service effacait l'historique, et le rapport mensuel comme
//! la heatmap repartaient de zero. Le fichier ecrit ici survit au
//! redemarrage, comme la configuration survit deja.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::services::CheckBucket;
use crate::state::Incident;

/// Version du format : un fichier venu d'une autre epoque est refuse.
pub const FORMAT_VERSION: u32 = 1;

/// Nombre de jours conserves.
///
/// Trente-deux jours, pour qu'un mois de trente et un jours tienne entierement
/// dans le rapport mensuel, quel que soit le jour du mois.
pub const HISTORY_DAYS: i64 = 32;

/// Nombre de seaux de cinq minutes conserves par application.
pub const MAX_BUCKETS: usize = (HISTORY_DAYS * 288) as usize;

/// Duree entre deux sauvegardes periodiques.
pub const SAVE_INTERVAL: Duration = Duration::from_secs(30 * 60);

/// Nom du fichier d'historique, ecrit a cote du fichier de configuration.
pub const FILE_NAME: &str = "proxydash-history.json";

/// Historique d'une application.
///
/// Les seaux sont ecrits en series paralleles (une minute, un succes, un
/// total) plutot qu'en objets : le fichier reste compact et lisible.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceHistory {
    pub name: String,
    #[serde(default)]
    pub ok_count: u64,
    #[serde(default)]
    pub total_count: u64,
    #[serde(default)]
    pub ts: Vec<i64>,
    #[serde(default)]
    pub ok: Vec<u32>,
    #[serde(default)]
    pub total: Vec<u32>,
    /// Serie recente des controles : 1.0 quand le service repondait, 0.0
    /// sinon.
    #[serde(default)]
    pub series: Vec<f64>,
    /// Series of the widgets, by label.
    #[serde(default)]
    pub widgets: Vec<WidgetHistory>,
}

/// Series of one widget.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WidgetHistory {
    pub label: String,
    #[serde(default)]
    pub series: Vec<f64>,
}

impl ServiceHistory {
    /// Historique d'une application, a partir de son etat en memoire.
    pub fn new(
        name: &str,
        ok_count: u64,
        total_count: u64,
        buckets: &VecDeque<CheckBucket>,
        series: &VecDeque<f64>,
        widgets: &[crate::services::WidgetState],
    ) -> Self {
        let mut ts = Vec::with_capacity(buckets.len());
        let mut ok = Vec::with_capacity(buckets.len());
        let mut total = Vec::with_capacity(buckets.len());
        for bucket in buckets {
            ts.push(bucket.ts);
            ok.push(bucket.ok);
            total.push(bucket.total);
        }
        Self {
            name: name.to_string(),
            ok_count,
            total_count,
            ts,
            ok,
            total,
            series: series.iter().copied().collect(),
            widgets: widgets
                .iter()
                .map(|widget| WidgetHistory {
                    label: widget.label.clone(),
                    series: widget.series.iter().copied().collect(),
                })
                .collect(),
        }
    }

    /// Seaux de disponibilite, du plus ancien au plus recent.
    pub fn buckets(&self) -> Vec<CheckBucket> {
        self.ts
            .iter()
            .zip(self.ok.iter())
            .zip(self.total.iter())
            .map(|((ts, ok), total)| CheckBucket {
                ts: *ts,
                ok: *ok,
                total: *total,
            })
            .collect()
    }
}

/// Contenu du fichier d'historique.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct History {
    pub version: u32,
    pub saved_at: i64,
    #[serde(default)]
    pub services: Vec<ServiceHistory>,
    #[serde(default)]
    pub incidents: Vec<Incident>,
}

/// Fichier ou sera ecrit l'historique.
///
/// L'environnement d'abord (`PROXYDASH_HISTORY`), puis le repertoire du
/// fichier de configuration. Sans fichier de configuration -- mode
/// demonstration -- l'historique n'est pas conserve.
pub fn path_for(config_path: Option<&Path>) -> Option<PathBuf> {
    if let Ok(from_env) = std::env::var("PROXYDASH_HISTORY") {
        let from_env = from_env.trim();
        if !from_env.is_empty() {
            return Some(PathBuf::from(from_env));
        }
    }
    let config = config_path?;
    let directory = config
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    Some(directory.join(FILE_NAME))
}

/// Lit l'historique. Un fichier illisible ou d'une autre version est ignore :
/// l'historique ne doit jamais empecher le service de demarrer.
pub fn load(path: &Path) -> Option<History> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(failure) if failure.kind() == std::io::ErrorKind::NotFound => return None,
        Err(failure) => {
            tracing::warn!("historique illisible, ignore: {failure}");
            return None;
        }
    };
    match serde_json::from_str::<History>(&text) {
        Ok(history) if history.version == FORMAT_VERSION => Some(history),
        Ok(history) => {
            tracing::warn!("historique de format inconnu ({}), ignore", history.version);
            None
        }
        Err(failure) => {
            tracing::warn!("historique illisible, ignore: {failure}");
            None
        }
    }
}

/// Ecrit l'historique. L'ecriture est atomique : un fichier temporaire est
/// renomme sur le fichier, jamais ecrit en place.
pub fn save(path: &Path, history: &History) -> Result<(), String> {
    let text = serde_json::to_string(history).map_err(|failure| failure.to_string())?;
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, text)
        .map_err(|failure| format!("{}: {failure}", temporary.display()))?;
    #[cfg(unix)]
    {
        // Le fichier contient la vie des applications : les permissions
        // d'origine sont conservees, comme pour la configuration.
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&temporary, path)
        .map_err(|failure| format!("{}: {failure}", path.display()))?;
    Ok(())
}

/// Tache de sauvegarde periodique.
///
/// L'ecriture sort de la boucle d'evenements : la supervision n'attend
/// pas l'ecriture du fichier.
pub fn spawn_saver(state: crate::state::AppState) {
    tokio::spawn(async move {
        let start = tokio::time::Instant::now() + SAVE_INTERVAL;
        let mut ticker = tokio::time::interval_at(start, SAVE_INTERVAL);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            ticker.tick().await;
            if let Err(failure) = state.persist_history().await {
                tracing::warn!("historique non enregistre: {failure}");
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ecrit(path: &Path, name: &str) {
        let mut buckets = VecDeque::new();
        buckets.push_back(CheckBucket {
            ts: 1_700_000_000,
            ok: 1,
            total: 1,
        });
        buckets.push_back(CheckBucket {
            ts: 1_700_000_300,
            ok: 0,
            total: 1,
        });
        let mut series = VecDeque::new();
        series.push_back(1.0);
        series.push_back(0.0);
        let history = History {
            version: FORMAT_VERSION,
            saved_at: 1_700_000_300,
            services: vec![ServiceHistory::new(name, 7, 9, &buckets, &series, &[])],
            incidents: vec![Incident {
                service: name.to_string(),
                start: 1_700_000_100,
                end: Some(1_700_000_200),
                duration: Some(100),
            }],
        };
        save(path, &history).unwrap();
    }

    #[test]
    fn un_historique_revient_identique() {
        let dir = std::env::temp_dir().join(format!("proxydash-hist-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.json");
        ecrit(&path, "Sonarr");

        let history = load(&path).expect("historique lu");
        assert_eq!(history.version, FORMAT_VERSION);
        assert_eq!(history.services.len(), 1);
        assert_eq!(history.services[0].name, "Sonarr");
        assert_eq!(history.services[0].ok_count, 7);
        assert_eq!(history.services[0].total_count, 9);
        assert_eq!(history.services[0].series.len(), 2);
        let buckets = history.services[0].buckets();
        assert_eq!(buckets.len(), 2);
        assert_eq!(buckets[0].ts, 1_700_000_000);
        assert_eq!(buckets[1].ok, 0);
        assert_eq!(history.incidents.len(), 1);
        assert_eq!(history.incidents[0].service, "Sonarr");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn un_fichier_illisible_est_ignore() {
        let dir = std::env::temp_dir().join(format!("proxydash-hist2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.json");
        std::fs::write(&path, "{ ceci n'est pas du json").unwrap();
        // Un historique corrompu ne doit jamais empecher le demarrage.
        assert!(load(&path).is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn un_format_inconnu_est_ignore() {
        let dir = std::env::temp_dir().join(format!("proxydash-hist3-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.json");
        std::fs::write(
            &path,
            r#"{"version":99,"saved_at":0,"services":[],"incidents":[]}"#,
        )
        .unwrap();
        assert!(load(&path).is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn le_fichier_absent_n_est_pas_une_erreur() {
        let dir = std::env::temp_dir().join(format!("proxydash-hist4-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(load(&dir.join("absent.json")).is_none());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn le_fichier_est_ecrit_en_0600() {
        let dir = std::env::temp_dir().join(format!("proxydash-hist5-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.json");
        ecrit(&path, "Sonarr");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "mode {mode:o}");
        }
        // Le fichier temporaire ne doit pas rester sur le disque.
        assert!(!dir.join("history.json.tmp").exists());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn le_fichier_suit_la_configuration() {
        let config = Path::new("/etc/proxydash/proxydash.toml");
        assert_eq!(
            path_for(Some(config)),
            Some(PathBuf::from("/etc/proxydash/proxydash-history.json"))
        );
        // Sans fichier de configuration, l'historique n'est pas conserve.
        assert!(path_for(None).is_none());
    }

    #[test]
    fn la_retention_tient_un_mois_entier() {
        // Trente-deux jours de seaux de cinq minutes : un mois de trente et
        // un jours tient entierement dans le rapport mensuel.
        assert_eq!(MAX_BUCKETS, 32 * 288);
    }
}
