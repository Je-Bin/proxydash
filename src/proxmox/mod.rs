pub mod client;
pub mod demo;
pub mod types;

use crate::config::ProxmoxConfig;
use crate::error::AppError;
use client::ProxmoxClient;
use demo::DemoCluster;
use types::{ClusterResource, ClusterStatus, Guest, JournalEntry, NodeStatus, StorageEntry, Task};

#[derive(Clone)]
pub enum Backend {
    Live(ProxmoxClient),
    Demo(DemoCluster),
}

impl Backend {
    pub fn live(cfg: &ProxmoxConfig) -> Result<Self, AppError> {
        Ok(Self::Live(ProxmoxClient::new(cfg)?))
    }

    pub fn demo() -> Self {
        Self::Demo(DemoCluster::new())
    }

    pub fn is_demo(&self) -> bool {
        matches!(self, Self::Demo(_))
    }

    pub async fn cluster_status(&self) -> Result<ClusterStatus, AppError> {
        match self {
            Self::Live(c) => c.get_data("/cluster/status").await,
            Self::Demo(d) => Ok(d.cluster_status()),
        }
    }

    pub async fn nodes(&self) -> Result<Vec<ClusterResource>, AppError> {
        match self {
            Self::Live(c) => c.get_data("/cluster/resources?type=node").await,
            Self::Demo(d) => Ok(d.nodes()),
        }
    }

    pub async fn node_status(&self, node: &str) -> Result<NodeStatus, AppError> {
        match self {
            Self::Live(c) => c.get_data(&format!("/nodes/{node}/status")).await,
            Self::Demo(d) => Ok(d.node_status(node)),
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
        }
    }

    pub async fn storage(&self) -> Result<Vec<StorageEntry>, AppError> {
        match self {
            Self::Live(c) => {
                let resources: Vec<ClusterResource> =
                    c.get_data("/cluster/resources?type=storage").await?;
                Ok(resources
                    .into_iter()
                    .map(StorageEntry::from_resource)
                    .collect())
            }
            Self::Demo(d) => Ok(d.storage()),
        }
    }

    pub async fn tasks(&self, node: &str, limit: u32) -> Result<Vec<Task>, AppError> {
        match self {
            Self::Live(c) => c.get_data(&format!("/nodes/{node}/tasks?limit={limit}")).await,
            Self::Demo(d) => Ok(d.tasks(node, limit)),
        }
    }

    pub async fn journal(&self, node: &str, limit: u32) -> Result<Vec<JournalEntry>, AppError> {
        match self {
            Self::Live(c) => c.get_data(&format!("/nodes/{node}/journal?limit={limit}")).await,
            Self::Demo(d) => Ok(d.journal(node, limit)),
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
                c.get_data(&format!("/nodes/{node}/{kind}/{vmid}/config")).await
            }
            Self::Demo(d) => Ok(d.guest_config(node, kind, vmid)),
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
        }
    }
}
