use serde::{Deserialize, Serialize};

/// Accepte un booleen (true/false) comme un entier (0/1).
///
/// Proxmox renvoie selon les version 0 ou 1 la ou un booleen est attendu :
/// "template": 0 pour un conteneur, "active": 1 pour un stockage. Une
/// deserialisation stricte echouerait sur la reponse entiere.
fn booleen_ou_entier<'de, D>(deserializer: D) -> Result<Option<bool>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Valeur {
        Booleen(bool),
        Entier(i64),
        Flottant(f64),
    }

    match Option::<Valeur>::deserialize(deserializer)? {
        Some(Valeur::Booleen(v)) => Ok(Some(v)),
        Some(Valeur::Entier(v)) => Ok(Some(v != 0)),
        Some(Valeur::Flottant(v)) => Ok(Some(v != 0.0)),
        None => Ok(None),
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct ClusterStatus {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub version: Option<u64>,
    #[serde(default)]
    pub quorum: Option<u64>,
    #[serde(default)]
    pub nodes: Option<u64>,
    #[serde(default)]
    pub clusterid: Option<u64>,
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
}

impl ClusterStatus {
    /// Lit les deux formes de /cluster/status.
    ///
    /// Les versions recentes de Proxmox renvoient une entree par noeud dans
    /// un tableau, les anciennes un objet unique. Deserialiser le tableau
    /// directement echouerait : serde y chercherait les champs de la
    /// structure et trouverait une liste de noeuds.
    pub fn from_value(raw: &serde_json::Value) -> Self {
        if let Some(liste) = raw.as_array() {
            let entree_cluster = liste
                .iter()
                .find(|entree| entree.get("type").and_then(|v| v.as_str()) == Some("cluster"));
            let nom = entree_cluster
                .and_then(|entree| entree.get("name").and_then(|v| v.as_str()))
                .or_else(|| {
                    liste
                        .iter()
                        .find_map(|entree| entree.get("name").and_then(|v| v.as_str()))
                })
                .map(str::to_string);

            // Le nombre de noeuds est celui qu'annonce le cluster ; a defaut,
            // seules les entrees de type "node" sont comptees. Compter toutes
            // les entrees ajoutait la ligne du cluster elle-meme : un cluster
            // de deux noeuds s'affichait avec trois noeuds.
            let entrees_noeuds = liste
                .iter()
                .filter(|entree| entree.get("type").and_then(|v| v.as_str()) == Some("node"))
                .count();
            let noeuds = entree_cluster
                .and_then(|entree| entree.get("nodes").and_then(|v| v.as_u64()))
                .or_else(|| {
                    if entrees_noeuds > 0 {
                        Some(entrees_noeuds as u64)
                    } else {
                        Some(liste.len() as u64)
                    }
                });

            // Les versions recentes nomment ce champ "quorate", les anciennes
            // "quorum".
            let quorum = entree_cluster
                .and_then(|entree| entree.get("quorate").or_else(|| entree.get("quorum")))
                .and_then(|valeur| valeur.as_u64());

            return ClusterStatus {
                name: nom,
                // La version de cette entree est celle du fichier de
                // configuration du cluster, pas celle de Proxmox VE : elle
                // reste lue sur un noeud.
                version: None,
                quorum,
                nodes: noeuds,
                clusterid: None,
                kind: Some("cluster".to_string()),
            };
        }
        serde_json::from_value(raw.clone()).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct ClusterResource {
    #[serde(default)]
    pub id: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub node: Option<String>,
    #[serde(default)]
    pub vmid: Option<u64>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub cpu: Option<f64>,
    #[serde(default)]
    pub maxcpu: Option<u64>,
    #[serde(default)]
    pub mem: Option<u64>,
    #[serde(default)]
    pub maxmem: Option<u64>,
    #[serde(default)]
    pub disk: Option<u64>,
    #[serde(default)]
    pub maxdisk: Option<u64>,
    #[serde(default)]
    pub uptime: Option<u64>,
    #[serde(default)]
    pub netin: Option<u64>,
    #[serde(default)]
    pub netout: Option<u64>,
    #[serde(default, deserialize_with = "booleen_ou_entier")]
    pub template: Option<bool>,
    #[serde(default)]
    pub tags: Option<String>,
    #[serde(default)]
    pub pool: Option<String>,
    #[serde(default)]
    pub shared: Option<serde_json::Value>,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub plugintype: Option<String>,
    #[serde(default, deserialize_with = "booleen_ou_entier")]
    pub active: Option<bool>,
    #[serde(default, deserialize_with = "booleen_ou_entier")]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub total: Option<u64>,
    #[serde(default)]
    pub used: Option<u64>,
    #[serde(default)]
    pub avail: Option<u64>,
    #[serde(default)]
    pub used_fraction: Option<f64>,
    #[serde(default)]
    pub storage: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct MemoryStatus {
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub used: u64,
    #[serde(default)]
    pub free: u64,
    #[serde(default)]
    pub available: Option<u64>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct RootFs {
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub used: u64,
    #[serde(default)]
    pub free: u64,
    #[serde(default)]
    pub avail: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct CpuInfo {
    #[serde(default)]
    pub model: String,
    #[serde(default)]
    pub cores: u64,
    #[serde(default)]
    pub mhz: String,
    #[serde(default)]
    pub sockets: u64,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct NodeStatus {
    #[serde(default)]
    pub uptime: u64,
    #[serde(default)]
    pub cpu: f64,
    #[serde(default)]
    pub wait: f64,
    #[serde(default)]
    pub loadavg: Vec<String>,
    #[serde(default)]
    pub memory: MemoryStatus,
    #[serde(default)]
    pub swap: MemoryStatus,
    #[serde(default)]
    pub rootfs: RootFs,
    #[serde(default)]
    pub kversion: String,
    #[serde(default)]
    pub pveversion: String,
    #[serde(default)]
    pub cpuinfo: CpuInfo,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct Task {
    #[serde(default)]
    pub upid: String,
    #[serde(default)]
    pub node: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub status: Option<String>,
    #[serde(default)]
    pub starttime: u64,
    #[serde(default)]
    pub endtime: Option<u64>,
    #[serde(default)]
    pub pid: Option<u64>,
    #[serde(default)]
    pub vmid: Option<u64>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct JournalEntry {
    #[serde(default)]
    pub n: u64,
    #[serde(default)]
    pub t: String,
    #[serde(default)]
    pub node: String,
    #[serde(default)]
    pub pri: u8,
    #[serde(default)]
    pub uid: u32,
    #[serde(default)]
    pub tag: String,
    #[serde(default)]
    pub msg: String,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct Guest {
    pub vmid: u64,
    pub name: String,
    pub kind: String,
    pub node: String,
    pub status: String,
    pub cpu: f64,
    pub mem: u64,
    pub maxmem: u64,
    pub disk: u64,
    pub maxdisk: u64,
    pub uptime: u64,
    pub netin: u64,
    pub netout: u64,
    pub template: bool,
    pub tags: String,
    pub pool: Option<String>,
}

impl Guest {
    pub fn from_resource(r: ClusterResource) -> Guest {
        Guest {
            vmid: r.vmid.unwrap_or(0),
            name: r.name.clone().unwrap_or_default(),
            kind: r.kind.clone(),
            node: r.node.clone().unwrap_or_default(),
            status: r.status.clone().unwrap_or_else(|| "unknown".to_string()),
            cpu: r.cpu.unwrap_or(0.0),
            mem: r.mem.unwrap_or(0),
            maxmem: r.maxmem.unwrap_or(0),
            disk: r.disk.unwrap_or(0),
            maxdisk: r.maxdisk.unwrap_or(0),
            uptime: r.uptime.unwrap_or(0),
            netin: r.netin.unwrap_or(0),
            netout: r.netout.unwrap_or(0),
            template: r.template.unwrap_or(false),
            tags: r.tags.clone().unwrap_or_default(),
            pool: r.pool.clone(),
        }
    }
}

/// Volume declare sur un noeud, avec son occupation.
///
/// Les ressources du cluster listent les volumes mais sans leur
/// occupation : les volumes et leur taille sont lus sur chaque noeud.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct NodeStorage {
    #[serde(default)]
    pub storage: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub used: u64,
    #[serde(default)]
    pub avail: u64,
    #[serde(default)]
    pub used_fraction: Option<f64>,
    #[serde(default)]
    pub shared: Option<serde_json::Value>,
    #[serde(default, deserialize_with = "booleen_ou_entier")]
    pub active: Option<bool>,
    #[serde(default, deserialize_with = "booleen_ou_entier")]
    pub enabled: Option<bool>,
}

impl StorageEntry {
    /// Volume a partir de la liste des stockages d un noeud.
    pub fn from_volume(node: &str, volume: NodeStorage) -> StorageEntry {
        StorageEntry {
            node: node.to_string(),
            storage: volume.storage.clone(),
            kind: volume.kind.clone(),
            plugintype: None,
            content: volume.content.clone(),
            total: volume.total,
            used: volume.used,
            avail: volume.avail,
            used_fraction: volume.used_fraction,
            shared: volume.shared.clone(),
            active: volume.active,
            enabled: volume.enabled,
            status: None,
        }
    }

    /// Complete l occupation d un volume avec les donnees du noeud.
    pub fn merge_volume(&mut self, node: &str, volume: &NodeStorage) {
        if self.storage != volume.storage {
            return;
        }
        if self.node.is_empty() {
            self.node = node.to_string();
        }
        if volume.total > 0 {
            self.total = volume.total;
        }
        if volume.used > 0 {
            self.used = volume.used;
        }
        if volume.avail > 0 {
            self.avail = volume.avail;
        }
        if let Some(fraction) = volume.used_fraction {
            self.used_fraction = Some(fraction);
        }
        if volume.active.is_some() {
            self.active = volume.active;
        }
        if volume.enabled.is_some() {
            self.enabled = volume.enabled;
        }
        if self.content.is_none() {
            self.content = volume.content.clone();
        }
        // Le cluster ne donne qu un type generique : le noeud precise le
        // type du volume (dir, lvmthin, pbs...).
        if self.kind.is_empty() || self.kind == "storage" {
            self.kind = volume.kind.clone();
        }
        if self.plugintype.is_none() {
            self.plugintype = Some(volume.kind.clone());
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
pub struct StorageEntry {
    #[serde(default)]
    pub node: String,
    #[serde(default)]
    pub storage: String,
    #[serde(rename = "type", default)]
    pub kind: String,
    #[serde(default)]
    pub plugintype: Option<String>,
    #[serde(default)]
    pub content: Option<String>,
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub used: u64,
    #[serde(default)]
    pub avail: u64,
    #[serde(default)]
    pub used_fraction: Option<f64>,
    #[serde(default)]
    pub shared: Option<serde_json::Value>,
    #[serde(default)]
    pub active: Option<bool>,
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub status: Option<String>,
}

impl StorageEntry {
    pub fn from_resource(r: ClusterResource) -> StorageEntry {
        StorageEntry {
            node: r.node.clone().unwrap_or_default(),
            storage: r.storage.clone().unwrap_or_default(),
            kind: r.kind.clone(),
            plugintype: r.plugintype.clone(),
            content: r.content.clone(),
            total: r.total.unwrap_or(0),
            used: r.used.unwrap_or(0),
            avail: r.avail.unwrap_or(0),
            used_fraction: r.used_fraction,
            shared: r.shared.clone(),
            active: r.active,
            enabled: r.enabled,
            status: r.status.clone(),
        }
    }

    pub fn is_shared(&self) -> bool {
        match &self.shared {
            Some(serde_json::Value::Bool(b)) => *b,
            Some(serde_json::Value::Number(n)) => n.as_u64() == Some(1),
            Some(serde_json::Value::String(s)) => s == "1" || s.eq_ignore_ascii_case("true"),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_booleen_lit_comme_un_entier() {
        let json = r#"{
            "id": "qemu/100", "type": "qemu", "vmid": 100, "name": "Test",
            "template": 0, "active": 1, "enabled": 0
        }"#;
        let ressource: ClusterResource = serde_json::from_str(json).unwrap();
        assert_eq!(ressource.template, Some(false));
        assert_eq!(ressource.active, Some(true));
        assert_eq!(ressource.enabled, Some(false));
    }

    #[test]
    fn un_booleen_lit_comme_un_booleen() {
        let json = r#"{"id": "lxc/101", "type": "lxc", "template": true}"#;
        let ressource: ClusterResource = serde_json::from_str(json).unwrap();
        assert_eq!(ressource.template, Some(true));
    }

    #[test]
    fn un_cluster_sous_forme_de_liste_est_lu() {
        let brut = serde_json::json!([
            {"local": 1, "level": "", "nodeid": 0, "id": "node/ProxMox",
             "cluster-id": "oxa4vnyshrnb3kjdqvqz", "online": 1, "name": "ProxMox",
             "type": "node", "ip": "192.168.1.2"}
        ]);
        let statut = ClusterStatus::from_value(&brut);
        assert_eq!(statut.name.as_deref(), Some("ProxMox"));
        assert_eq!(statut.nodes, Some(1));
    }

    #[test]
    fn un_cluster_compte_ses_noeuds_et_son_quorum() {
        // Forme renvoyee par Proxmox 9 : une entree de cluster, puis une
        // entree par noeud.
        let brut = serde_json::json!([
            {"quorate": 1, "name": "infra", "version": 4, "type": "cluster",
             "id": "cluster", "nodes": 2, "cluster-id": "xvoa5b4kht4dkgwsrhgc"},
            {"id": "node/HP-ProDesk", "online": 1, "type": "node",
             "name": "HP-ProDesk", "ip": "192.168.1.3", "nodeid": 2},
            {"id": "node/HP-EliteDesk", "online": 1, "type": "node",
             "name": "HP-EliteDesk", "ip": "192.168.1.2", "nodeid": 1}
        ]);
        let statut = ClusterStatus::from_value(&brut);
        assert_eq!(statut.name.as_deref(), Some("infra"));
        assert_eq!(statut.nodes, Some(2), "la ligne du cluster ne compte pas");
        assert_eq!(statut.quorum, Some(1));
        assert_eq!(statut.version, None, "la version PVE se lit sur un noeud");
    }

    #[test]
    fn un_cluster_sans_entree_de_cluster_compte_les_noeuds() {
        let brut = serde_json::json!([
            {"id": "node/A", "type": "node", "name": "A"},
            {"id": "node/B", "type": "node", "name": "B"},
            {"id": "node/C", "type": "node", "name": "C"}
        ]);
        let statut = ClusterStatus::from_value(&brut);
        assert_eq!(statut.nodes, Some(3));
    }

    #[test]
    fn un_cluster_sous_forme_d_objet_est_lu() {
        let brut = serde_json::json!({
            "type": "cluster", "id": "cluster", "name": "ProxMox",
            "nodes": 2, "quorum": 1, "version": 3, "clusterid": 7
        });
        let statut = ClusterStatus::from_value(&brut);
        assert_eq!(statut.name.as_deref(), Some("ProxMox"));
        assert_eq!(statut.nodes, Some(2));
        assert_eq!(statut.quorum, Some(1));
        assert_eq!(statut.version, Some(3));
    }

    #[test]
    fn un_volume_de_noeud_complete_l_occupation() {
        let json = r#"{
            "storage": "local", "type": "dir", "content": "vztmpl,iso",
            "total": 100861726720, "used": 27750088704, "avail": 67940900864,
            "used_fraction": 0.275, "active": 1, "enabled": 1, "shared": 0
        }"#;
        let volume: NodeStorage = serde_json::from_str(json).unwrap();
        assert_eq!(volume.active, Some(true));
        assert_eq!(volume.total, 100861726720);

        let mut entree = StorageEntry {
            storage: "local".to_string(),
            kind: "dir".to_string(),
            ..Default::default()
        };
        entree.merge_volume("ProxMox", &volume);
        assert_eq!(entree.node, "ProxMox");
        assert_eq!(entree.total, 100861726720);
        assert_eq!(entree.used, 27750088704);
        assert_eq!(entree.avail, 67940900864);
        assert_eq!(entree.used_fraction, Some(0.275));
        assert_eq!(entree.enabled, Some(true));
    }

    #[test]
    fn un_stockage_lit_correctement() {
        let json = r#"{
            "id": "storage/ProxMox/local", "type": "storage", "storage": "local",
            "node": "ProxMox", "status": "available", "active": 1, "enabled": 1,
            "total": 100, "used": 42, "avail": 58, "shared": 0
        }"#;
        let ressource: ClusterResource = serde_json::from_str(json).unwrap();
        assert_eq!(ressource.kind, "storage");
        assert_eq!(ressource.active, Some(true));
        assert_eq!(ressource.total, Some(100));
    }
}
