pub mod client;
pub mod demo;
pub mod types;

use crate::config::ProxmoxConfig;
use crate::error::AppError;
use client::ProxmoxClient;
use demo::DemoCluster;
use types::{
    ClusterResource, ClusterStatus, Guest, JournalEntry, NodeStatus, NodeStorage, StorageEntry,
    Task,
};

#[derive(Clone)]
pub enum Backend {
    Live(ProxmoxClient),
    Demo(DemoCluster),
    /// No Proxmox cluster configured: the dashboard serves applications only.
    Unavailable,
}

impl Backend {
    pub fn live(cfg: &ProxmoxConfig) -> Result<Self, AppError> {
        Ok(Self::Live(ProxmoxClient::new(cfg)?))
    }

    pub fn demo() -> Self {
        Self::Demo(DemoCluster::new())
    }

    pub fn unavailable() -> Self {
        Self::Unavailable
    }

    pub fn is_demo(&self) -> bool {
        matches!(self, Self::Demo(_))
    }

    /// True when a real cluster is reachable.
    pub fn is_available(&self) -> bool {
        !matches!(self, Self::Unavailable)
    }

    pub async fn cluster_status(&self) -> Result<ClusterStatus, AppError> {
        match self {
            Self::Live(c) => {
                // L'API renvoie soit un objet, soit une entree par noeud.
                let brut: serde_json::Value = c.get_data("/cluster/status").await?;
                Ok(ClusterStatus::from_value(&brut))
            }
            Self::Demo(d) => Ok(d.cluster_status()),
            Self::Unavailable => Ok(ClusterStatus::default()),
        }
    }

    pub async fn nodes(&self) -> Result<Vec<ClusterResource>, AppError> {
        match self {
            Self::Live(c) => {
                let mut resources: Vec<ClusterResource> =
                    c.get_data("/cluster/resources?type=node").await?;
                // L'API ne renvoie pas de "name" pour un noeud : on le
                // reconstruit a partir du champ "node" ou de l'identifiant.
                for resource in resources.iter_mut() {
                    if resource.name.is_none() {
                        resource.name = resource
                            .node
                            .clone()
                            .or_else(|| resource.id.rsplit('/').next().map(str::to_string));
                    }
                }
                Ok(resources)
            }
            Self::Demo(d) => Ok(d.nodes()),
            Self::Unavailable => Ok(Vec::new()),
        }
    }

    pub async fn node_status(&self, node: &str) -> Result<NodeStatus, AppError> {
        match self {
            Self::Live(c) => c.get_data(&format!("/nodes/{node}/status")).await,
            Self::Demo(d) => Ok(d.node_status(node)),
            Self::Unavailable => Ok(NodeStatus::default()),
        }
    }

    pub async fn guests(&self) -> Result<Vec<Guest>, AppError> {
        match self {
            Self::Live(c) => {
                let resources: Vec<ClusterResource> =
                    c.get_data("/cluster/resources?type=vm").await?;
                Ok(resources
                    .into_iter()
                    .filter(|r| r.vmid.is_some())
                    .map(Guest::from_resource)
                    .collect())
            }
            Self::Demo(d) => Ok(d.guests()),
            Self::Unavailable => Ok(Vec::new()),
        }
    }

    pub async fn storage(&self) -> Result<Vec<StorageEntry>, AppError> {
        match self {
            Self::Live(c) => {
                // Les ressources du cluster listent les volumes et leur etat,
                // mais pas leur occupation : celle-ci est lue sur chaque
                // noeud, ou l API renvoie total, utilise et disponible.
                let resources: Vec<ClusterResource> = c
                    .get_data("/cluster/resources?type=storage")
                    .await
                    .unwrap_or_default();
                let mut entries: Vec<StorageEntry> = resources
                    .into_iter()
                    .map(StorageEntry::from_resource)
                    .collect();

                for node in node_names(c).await {
                    let volumes: Vec<NodeStorage> =
                        match c.get_data(&format!("/nodes/{node}/storage")).await {
                            Ok(volumes) => volumes,
                            Err(_) => continue,
                        };
                    for volume in volumes {
                        match entries
                            .iter_mut()
                            .find(|entry| entry.storage == volume.storage)
                        {
                            Some(entry) => entry.merge_volume(&node, &volume),
                            None => entries.push(StorageEntry::from_volume(&node, volume)),
                        }
                    }
                }
                Ok(entries)
            }
            Self::Demo(d) => Ok(d.storage()),
            Self::Unavailable => Ok(Vec::new()),
        }
    }

    pub async fn tasks(&self, node: &str, limit: u32) -> Result<Vec<Task>, AppError> {
        match self {
            Self::Live(c) => {
                c.get_data(&format!("/nodes/{node}/tasks?limit={limit}"))
                    .await
            }
            Self::Demo(d) => Ok(d.tasks(node, limit)),
            Self::Unavailable => Ok(Vec::new()),
        }
    }

    pub async fn journal(&self, node: &str, limit: u32) -> Result<Vec<JournalEntry>, AppError> {
        match self {
            Self::Live(c) => {
                c.get_data(&format!("/nodes/{node}/journal?limit={limit}"))
                    .await
            }
            Self::Demo(d) => Ok(d.journal(node, limit)),
            Self::Unavailable => Ok(Vec::new()),
        }
    }

    pub async fn guest_config(
        &self,
        node: &str,
        kind: &str,
        vmid: u64,
    ) -> Result<serde_json::Map<String, serde_json::Value>, AppError> {
        match self {
            Self::Live(c) => {
                c.get_data(&format!("/nodes/{node}/{kind}/{vmid}/config"))
                    .await
            }
            Self::Demo(d) => Ok(d.guest_config(node, kind, vmid)),
            Self::Unavailable => Ok(serde_json::Map::new()),
        }
    }

    pub async fn action(
        &self,
        node: &str,
        kind: &str,
        vmid: u64,
        action: &str,
    ) -> Result<(), AppError> {
        match self {
            Self::Live(c) => {
                c.post(&format!("/nodes/{node}/{kind}/{vmid}/status/{action}"))
                    .await
            }
            Self::Demo(d) => {
                d.action(node, kind, vmid, action);
                Ok(())
            }
            Self::Unavailable => Err(AppError::NotFound(
                "no Proxmox cluster configured".to_string(),
            )),
        }
    }
}
/// Noms des noeuds du cluster.
///
/// L API des ressources ne donne pas toujours le nom d un noeud : il est
/// alors reconstruit a partir de l identifiant.
async fn node_names(client: &ProxmoxClient) -> Vec<String> {
    let resources: Vec<ClusterResource> =
        match client.get_data("/cluster/resources?type=node").await {
            Ok(resources) => resources,
            Err(_) => return Vec::new(),
        };
    resources
        .into_iter()
        .filter_map(|resource| {
            resource
                .name
                .clone()
                .or_else(|| resource.node.clone())
                .or_else(|| resource.id.rsplit('/').next().map(str::to_string))
        })
        .collect()
}
