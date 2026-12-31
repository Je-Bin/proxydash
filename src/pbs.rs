//! Client de l'API Proxmox Backup Server.
//!
//! Le serveur de sauvegardes est la seule source qui dise, pour chaque
//! machine, quand sa derniere sauvegarde a ete faite : l'API du cluster ne
//! l'expose pas, et les taches de sauvegarde ne couvrent que quelques jours.
//!
//! L'authentification se fait par jeton d'API, au format PBS :
//! `PBSAPIToken=utilisateur@realm!jeton=secret`.

use serde::Deserialize;

use crate::config::PbsConfig;

/// Un datastore du serveur de sauvegardes.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Datastore {
    /// Identifiant technique, utilise dans les URL.
    #[serde(default)]
    pub storeid: String,
    /// Nom affichable.
    #[serde(default)]
    pub name: String,
    /// Espace total, en octets.
    #[serde(default)]
    pub total: u64,
    /// Espace occupe, en octets.
    #[serde(default)]
    pub used: u64,
    /// Espace libre, en octets.
    #[serde(default)]
    pub available: u64,
}

/// Un fichier d'une sauvegarde.
///
/// Le serveur liste une sauvegarde fichier par fichier : c'est dans chaque
/// fichier que se trouve l'identifiant de la machine.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct SnapshotFile {
    #[serde(default)]
    pub vmid: u32,
    #[serde(default)]
    pub file_type: Option<String>,
    #[serde(default)]
    pub size: u64,
}

/// Une sauvegarde.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct Snapshot {
    /// Instant de la sauvegarde.
    #[serde(default)]
    pub ctime: i64,
    /// Nom de la sauvegarde.
    #[serde(default)]
    pub name: String,
    /// Taille totale, en octets.
    #[serde(default)]
    pub size: u64,
    /// Identifiant de la machine, quand le serveur le donne directement.
    #[serde(default)]
    pub vmid: u32,
    /// Fichiers de la sauvegarde.
    #[serde(default)]
    pub files: std::collections::BTreeMap<String, SnapshotFile>,
}

impl Snapshot {
    /// Identifiant de la machine sauvegardee.
    ///
    /// Le serveur le donne soit dans la sauvegarde, soit dans un de ses
    /// fichiers : les deux formes existent selon la version.
    pub fn machine(&self) -> Option<u32> {
        if self.vmid != 0 {
            return Some(self.vmid);
        }
        self.files
            .values()
            .find(|file| file.vmid != 0)
            .map(|file| file.vmid)
    }

    /// Type de la machine sauvegardee, "ct" ou "qemu".
    pub fn kind(&self) -> String {
        self.files
            .values()
            .find(|file| file.vmid != 0)
            .and_then(|file| file.file_type.clone())
            .unwrap_or_default()
    }

    /// Taille de la sauvegarde pour une machine donnee.
    pub fn size_for(&self, vmid: u32) -> u64 {
        if self.vmid == vmid {
            return self.size;
        }
        self.files
            .values()
            .filter(|file| file.vmid == vmid)
            .map(|file| file.size)
            .sum()
    }
}

/// Etat des sauvegardes d'une machine.
#[derive(Debug, Clone, Default)]
pub struct MachineBackup {
    pub vmid: u32,
    /// Nombre de sauvegardes conservees.
    pub snapshots: usize,
    /// Instant de la derniere sauvegarde.
    pub last: i64,
    /// Taille de la derniere sauvegarde, en octets.
    pub size: u64,
    /// Nom de la derniere sauvegarde.
    pub name: String,
    /// Type de la machine sauvegardee, "ct" ou "qemu".
    pub kind: String,
}

/// Resume des sauvegardes du datastore.
#[derive(Debug, Clone, Default)]
pub struct PbsSummary {
    pub datastores: Vec<Datastore>,
    pub machines: Vec<MachineBackup>,
}

impl PbsSummary {
    /// Derniere sauvegarde d'une machine, trouvee par identifiant.
    pub fn machine(&self, vmid: u32) -> Option<&MachineBackup> {
        self.machines.iter().find(|machine| machine.vmid == vmid)
    }
}

/// Client du serveur de sauvegardes.
pub struct PbsClient {
    client: reqwest::Client,
    endpoint: String,
    token: String,
}

impl PbsClient {
    /// Client a partir de la configuration.
    pub fn new(cfg: &PbsConfig) -> Result<Self, String> {
        if cfg.endpoint.trim().is_empty() {
            return Err("endpoint du serveur de sauvegardes manquant".to_string());
        }
        if cfg.token_id.trim().is_empty() || cfg.secret.trim().is_empty() {
            return Err("jeton du serveur de sauvegardes manquant".to_string());
        }
        let builder = reqwest::Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .user_agent(concat!("proxydash/", env!("CARGO_PKG_VERSION")));
        let client = if cfg.verify_tls.unwrap_or(true) {
            builder.build().map_err(|failure| failure.to_string())?
        } else {
            builder
                .danger_accept_invalid_certs(true)
                .build()
                .map_err(|failure| failure.to_string())?
        };
        Ok(Self {
            client,
            endpoint: cfg.endpoint.trim_end_matches('/').to_string(),
            token: format!("{}={}", cfg.token_id.trim(), cfg.secret.trim()),
        })
    }

    /// Vrai quand la configuration permet de lire le serveur.
    pub fn is_configured(cfg: &PbsConfig) -> bool {
        !cfg.endpoint.trim().is_empty()
            && !cfg.token_id.trim().is_empty()
            && !cfg.secret.trim().is_empty()
    }

    async fn get_json<T: serde::de::DeserializeOwned>(&self, path: &str) -> Result<T, String> {
        let url = format!("{}/api2/json{}", self.endpoint, path);
        let response = self
            .client
            .get(&url)
            .header(
                reqwest::header::AUTHORIZATION,
                format!("PBSAPIToken={}", self.token),
            )
            .send()
            .await
            .map_err(|failure| failure.to_string())?;
        if !response.status().is_success() {
            return Err(format!("HTTP {}", response.status().as_u16()));
        }
        response
            .json::<T>()
            .await
            .map_err(|failure| failure.to_string())
    }

    /// Datastores du serveur.
    pub async fn datastores(&self) -> Result<Vec<Datastore>, String> {
        #[derive(Deserialize)]
        struct Enveloppe {
            #[serde(default)]
            data: Vec<Datastore>,
        }
        let enveloppe: Enveloppe = self.get_json("/storage").await?;
        Ok(enveloppe.data)
    }

    /// Sauvegardes d'un datastore.
    pub async fn snapshots(&self, datastore: &str) -> Result<Vec<Snapshot>, String> {
        #[derive(Deserialize)]
        struct Enveloppe {
            #[serde(default)]
            data: Vec<Snapshot>,
        }
        let chemin = format!("/storage/{}/snapshot", urlencode(datastore));
        let enveloppe: Enveloppe = self.get_json(&chemin).await?;
        Ok(enveloppe.data)
    }

    /// Resume complet : les datastores et la derniere sauvegarde de chaque
    /// machine.
    pub async fn summary(&self, datastore: &str) -> Result<PbsSummary, String> {
        let datastores = self.datastores().await?;
        let snapshots = self.snapshots(datastore).await?;
        Ok(resume(datastores, snapshots))
    }
}

/// Calcule le resume a partir des reponses brutes.
fn resume(datastores: Vec<Datastore>, snapshots: Vec<Snapshot>) -> PbsSummary {
    let mut machines: Vec<MachineBackup> = Vec::new();
    for snapshot in &snapshots {
        let Some(vmid) = snapshot.machine() else {
            continue;
        };
        let size = snapshot.size_for(vmid);
        match machines.iter_mut().find(|machine| machine.vmid == vmid) {
            Some(machine) => {
                machine.snapshots += 1;
                if snapshot.ctime >= machine.last {
                    machine.last = snapshot.ctime;
                    machine.size = size;
                    machine.name = snapshot.name.clone();
                    machine.kind = snapshot.kind();
                }
            }
            None => machines.push(MachineBackup {
                vmid,
                snapshots: 1,
                last: snapshot.ctime,
                size,
                name: snapshot.name.clone(),
                kind: snapshot.kind(),
            }),
        }
    }
    machines.sort_by_key(|machine| machine.vmid);
    PbsSummary {
        datastores,
        machines,
    }
}

/// Encode une partie d'URL.
fn urlencode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{:02X}", byte)),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn instant(snapshot: &str) -> serde_json::Value {
        serde_json::from_str(snapshot).expect("json")
    }

    #[test]
    fn une_savegarde_file_par_file_donne_la_machine() {
        let json = r#"{
            "ctime": 1795921209,
            "name": "backup/ct/102/2026-11-29T03:00:09Z",
            "size": 5752255437,
            "files": {
                "vzdump.lxc.tar.zst": {"vmid": 102, "type": "ct", "size": 5752255437}
            }
        }"#;
        let snapshot: Snapshot = serde_json::from_str(json).unwrap();
        assert_eq!(snapshot.machine(), Some(102));
        assert_eq!(snapshot.size_for(102), 5752255437);
    }

    #[test]
    fn une_savegarde_avec_vmid_direct_est_lue() {
        let json = r#"{"ctime": 1795921209, "name": "snap", "size": 10, "vmid": 112}"#;
        let snapshot: Snapshot = serde_json::from_str(json).unwrap();
        assert_eq!(snapshot.machine(), Some(112));
    }

    #[test]
    fn le_resume_garde_la_derniere_sauvegarde_de_chaque_machine() {
        let datastores = vec![Datastore {
            storeid: "pbs".to_string(),
            name: "pbs".to_string(),
            total: 5_952_660_582_400,
            used: 3_329_119_567_872,
            available: 2_623_541_014_528,
        }];
        let snapshots: Vec<Snapshot> = vec![
            serde_json::from_str(r#"{"ctime": 100, "name": "a", "size": 5, "vmid": 102}"#).unwrap(),
            serde_json::from_str(r#"{"ctime": 300, "name": "b", "size": 7, "vmid": 102}"#).unwrap(),
            serde_json::from_str(r#"{"ctime": 200, "name": "c", "size": 9, "vmid": 112}"#).unwrap(),
        ];
        let resume = resume(datastores, snapshots);
        assert_eq!(resume.machines.len(), 2);
        let cent = resume.machine(102).expect("machine 102");
        assert_eq!(cent.snapshots, 2);
        assert_eq!(cent.last, 300);
        assert_eq!(cent.size, 7);
        let centdouze = resume.machine(112).expect("machine 112");
        assert_eq!(centdouze.last, 200);
        assert_eq!(resume.datastores[0].available, 2_623_541_014_528);
    }

    #[test]
    fn une_configuration_vide_est_refusee() {
        let config = PbsConfig::default();
        assert!(!PbsClient::is_configured(&config));
        assert!(PbsClient::new(&config).is_err());
    }

    #[test]
    fn une_savegarde_sans_machine_est_ignoree() {
        let json = r#"{"ctime": 100, "name": "x", "size": 1, "files": {}}"#;
        let snapshot: Snapshot = serde_json::from_str(json).unwrap();
        assert_eq!(snapshot.machine(), None);
        let _ = instant("{}");
    }
}
