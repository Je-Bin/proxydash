use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use super::types::{
    ClusterResource, ClusterStatus, Guest, JournalEntry, NodeStatus, StorageEntry, Task,
};

const NODE_NAMES: [&str; 3] = ["pve-01", "pve-02", "pve-03"];

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// Smooth pseudo random wave in the 0..1 range.
fn wave(t: u64, period: u64, phase: f64) -> f64 {
    let x = (t as f64 / period as f64) * std::f64::consts::TAU + phase;
    ((x.sin() + 1.0) / 2.0).clamp(0.0, 1.0)
}

/// Ligne de demonstration : identifiant, nom, type, noeud, etat, memoire,
/// cpu, disque.
type DemoGuest = (
    u64,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    u64,
    u64,
    u64,
);

#[derive(Clone)]
pub struct DemoCluster;

impl DemoCluster {
    pub fn new() -> Self {
        Self
    }

    pub fn cluster_status(&self) -> ClusterStatus {
        ClusterStatus {
            name: Some("homelab".to_string()),
            version: Some(8),
            quorum: Some(1),
            nodes: Some(NODE_NAMES.len() as u64),
            clusterid: Some(4821),
            kind: Some("cluster".to_string()),
        }
    }

    pub fn nodes(&self) -> Vec<ClusterResource> {
        let t = now();
        NODE_NAMES
            .iter()
            .enumerate()
            .map(|(i, name)| ClusterResource {
                id: format!("node/{name}"),
                kind: "node".to_string(),
                node: Some(name.to_string()),
                status: Some("online".to_string()),
                cpu: Some(0.05 + 0.28 * wave(t, 90 + i as u64 * 17, i as f64)),
                maxcpu: Some(16),
                mem: Some(
                    ((6.0 + 3.0 * wave(t, 130 + i as u64 * 9, 1.7 + i as f64))
                        * 1024.0
                        * 1024.0
                        * 1024.0) as u64,
                ),
                maxmem: Some(64 * 1024 * 1024 * 1024),
                disk: Some(
                    ((120.0 + 40.0 * wave(t, 300, 0.4 + i as f64)) * 1024.0 * 1024.0 * 1024.0)
                        as u64,
                ),
                maxdisk: Some(1000 * 1024 * 1024 * 1024),
                uptime: Some(86400 * (12 + i as u64) + 3600 * 7),
                ..Default::default()
            })
            .collect()
    }

    pub fn node_status(&self, node: &str) -> NodeStatus {
        let t = now();
        let i = NODE_NAMES.iter().position(|n| *n == node).unwrap_or(0);
        let cpu = 0.05 + 0.28 * wave(t, 90 + i as u64 * 17, i as f64);
        let mem_total = 64 * 1024 * 1024 * 1024u64;
        let mem_used = (mem_total as f64 * (0.28 + 0.22 * wave(t, 130, 1.7))) as u64;
        let disk_total = 1000 * 1024 * 1024 * 1024u64;
        let disk_used = (disk_total as f64 * (0.31 + 0.08 * wave(t, 420, 0.9))) as u64;

        NodeStatus {
            uptime: 86400 * (12 + i as u64) + 3600 * 7,
            cpu,
            wait: 0.001,
            loadavg: vec![
                format!("{:.2}", 0.4 + cpu * 6.0),
                format!("{:.2}", 0.5 + cpu * 5.0),
                format!("{:.2}", 0.6 + cpu * 4.0),
            ],
            memory: super::types::MemoryStatus {
                total: mem_total,
                used: mem_used,
                free: mem_total - mem_used,
                available: Some(mem_total - mem_used),
            },
            swap: super::types::MemoryStatus::default(),
            rootfs: super::types::RootFs {
                total: disk_total,
                used: disk_used,
                free: disk_total - disk_used,
                avail: disk_total - disk_used,
            },
            kversion: "Linux 6.8.12-4-pve".to_string(),
            pveversion: "pve-manager/8.2.4".to_string(),
            cpuinfo: super::types::CpuInfo {
                model: "AMD Ryzen 9 5950X 16-Cores".to_string(),
                cores: 16,
                mhz: "3400.000".to_string(),
                sockets: 1,
            },
        }
    }

    pub fn guests(&self) -> Vec<Guest> {
        let t = now();
        let raw: [DemoGuest; 12] = [
            (100, "media-server", "qemu", "pve-01", "running", 8, 4, 120),
            (101, "homelab-dns", "lxc", "pve-01", "running", 2, 1, 32),
            (102, "nas-backup", "lxc", "pve-02", "running", 4, 2, 64),
            (103, "grafana", "qemu", "pve-02", "stopped", 4, 4, 80),
            (104, "wireguard", "lxc", "pve-01", "running", 1, 1, 16),
            (105, "ubuntu-dev", "qemu", "pve-03", "running", 8, 16, 200),
            (106, "pihole", "lxc", "pve-03", "running", 2, 1, 24),
            (107, "k8s-node-1", "qemu", "pve-03", "stopped", 8, 8, 120),
            (108, "postgres", "lxc", "pve-02", "running", 4, 8, 100),
            (109, "nextcloud", "qemu", "pve-01", "running", 4, 8, 100),
            (110, "adguard", "lxc", "pve-02", "running", 1, 1, 12),
            (111, "plex", "qemu", "pve-03", "stopped", 6, 8, 160),
        ];

        raw.iter()
            .enumerate()
            .map(
                |(idx, (vmid, name, kind, node, status, _cpu_cores, mem_gb, disk_gb))| {
                    let running = *status == "running";
                    let cpu = if running {
                        0.01 + 0.22 * wave(t, 70 + idx as u64 * 11, idx as f64)
                    } else {
                        0.0
                    };
                    Guest {
                        vmid: *vmid,
                        name: name.to_string(),
                        kind: kind.to_string(),
                        node: node.to_string(),
                        status: status.to_string(),
                        cpu,
                        mem: ((*mem_gb as f64)
                            * 1024.0
                            * 1024.0
                            * 1024.0
                            * (0.35 + 0.4 * wave(t, 150 + idx as u64, idx as f64)))
                            as u64,
                        maxmem: ((*mem_gb as f64) * 1024.0 * 1024.0 * 1024.0) as u64,
                        disk: ((*disk_gb as f64) * 1024.0 * 1024.0 * 1024.0 * 0.42) as u64,
                        maxdisk: ((*disk_gb as f64) * 1024.0 * 1024.0 * 1024.0) as u64,
                        uptime: if running {
                            3600 * (5 + idx as u64 * 13) + 600
                        } else {
                            0
                        },
                        netin: (120_000.0 + 90_000.0 * wave(t, 45 + idx as u64, idx as f64)) as u64,
                        netout: (90_000.0 + 70_000.0 * wave(t, 51 + idx as u64, idx as f64)) as u64,
                        template: false,
                        tags: if idx % 4 == 0 {
                            "prod".to_string()
                        } else {
                            String::new()
                        },
                        pool: None,
                    }
                },
            )
            .collect()
    }

    pub fn storage(&self) -> Vec<StorageEntry> {
        let t = now();
        let raw: [(&str, &str, &str, u64, u64, bool); 6] = [
            ("pve-01", "local", "dir", 100, 42, false),
            ("pve-01", "local-lvm", "lvmthin", 900, 312, false),
            ("pve-02", "local", "dir", 100, 55, false),
            ("pve-02", "local-lvm", "lvmthin", 900, 480, false),
            ("pve-03", "local", "dir", 100, 38, false),
            ("pve-03", "ceph-pool", "rbd", 4096, 1900, true),
        ];

        raw.iter()
            .enumerate()
            .map(|(idx, (node, storage, kind, total_gb, used_gb, shared))| {
                let total = *total_gb * 1024 * 1024 * 1024;
                let used = (total as f64
                    * ((*used_gb as f64 / *total_gb as f64) + 0.02 * wave(t, 600, idx as f64)))
                    as u64;
                StorageEntry {
                    node: node.to_string(),
                    storage: storage.to_string(),
                    kind: kind.to_string(),
                    plugintype: Some(kind.to_string()),
                    content: Some("images,rootdir".to_string()),
                    total,
                    used,
                    avail: total.saturating_sub(used),
                    used_fraction: Some(used as f64 / total as f64),
                    shared: Some(json!(shared)),
                    active: Some(true),
                    enabled: Some(true),
                    status: Some("available".to_string()),
                }
            })
            .collect()
    }

    pub fn tasks(&self, node: &str, limit: u32) -> Vec<Task> {
        let t = now();
        let kinds = [
            "vzdump",
            "qmstart",
            "qmstop",
            "vzdump",
            "imgcopy",
            "qmstart",
            "aptupdate",
            "vzdump",
        ];
        let statuses = ["OK", "OK", "OK", "OK", "OK", "OK", "OK", "OK"];
        (0..limit.min(24))
            .map(|i| {
                let start = t - i as u64 * 300 - 12;
                let kind = kinds[(i as usize) % kinds.len()];
                let status = statuses[(i as usize) % statuses.len()];
                Task {
                    upid: format!("UPID:{node}:0000{i:04X}:00{i:04X}:66{i:04X}:vzdump:::root@pam:"),
                    node: node.to_string(),
                    kind: kind.to_string(),
                    id: Some(match kind {
                        "vzdump" => format!("backup-2026_12_18-02_00_0{i}"),
                        "qmstart" => "100".to_string(),
                        "qmstop" => "103".to_string(),
                        "imgcopy" => "local:iso/debian.iso".to_string(),
                        _ => "system".to_string(),
                    }),
                    user: "root@pam".to_string(),
                    status: Some(status.to_string()),
                    starttime: start,
                    endtime: Some(start + 20 + (i as u64 % 90)),
                    pid: Some(1000 + i as u64),
                    vmid: None,
                }
            })
            .collect()
    }

    pub fn journal(&self, node: &str, limit: u32) -> Vec<JournalEntry> {
        let msgs = [
            "systemd-logind: New session opened",
            "pvedaemon: pveproxy start",
            "qm: started QEMU process",
            "vzdump: backup started",
            "kernel: [12345.678] systemd: Started Proxmox VE cluster",
        ];
        (0..limit.min(24))
            .map(|i| JournalEntry {
                n: 1000 - i as u64,
                t: format!("2026-12-18 02:{:02}:{:02}", i % 60, (i * 7) % 60),
                node: node.to_string(),
                pri: 6,
                uid: 0,
                tag: "pvedaemon".to_string(),
                msg: msgs[(i as usize) % msgs.len()].to_string(),
            })
            .collect()
    }

    pub fn guest_config(
        &self,
        _node: &str,
        _kind: &str,
        vmid: u64,
    ) -> serde_json::Map<String, Value> {
        let mut map = serde_json::Map::new();
        map.insert("name".to_string(), json!(format!("guest-{vmid}")));
        map.insert("cores".to_string(), json!(4));
        map.insert("memory".to_string(), json!(4096));
        map.insert(
            "net0".to_string(),
            json!("virtio=AA:BB:CC:DD:EE:FF,bridge=vmbr0"),
        );
        map.insert("ostype".to_string(), json!("l26"));
        map.insert("scsihw".to_string(), json!("virtio-scsi-pci"));
        map.insert("onboot".to_string(), json!(true));
        map
    }

    pub fn action(&self, _node: &str, _kind: &str, _vmid: u64, _action: &str) {}
}

/// A realistic self hosted stack, used when the dashboard runs in demo mode.
pub fn demo_services() -> Vec<crate::config::ServiceConfig> {
    use crate::config::{ServiceConfig, WidgetConfig};

    fn service(
        name: &str,
        icon: &str,
        group: &str,
        host: &str,
        description: &str,
        widgets: Vec<(&str, &str, &str)>,
    ) -> ServiceConfig {
        ServiceConfig {
            name: name.to_string(),
            url: Some(format!("https://{host}")),
            icon: Some(icon.to_string()),
            group: group.to_string(),
            description: Some(description.to_string()),
            tags: Vec::new(),
            check: Some("http".to_string()),
            notify: true,
            auth: None,
            version_url: None,
            version_path: None,
            version_header: None,
            update_path: None,
            proxmox_guest: None,
            ha_url: None,
            ha_token: None,
            target: Some(format!("https://{host}")),
            verify_tls: None,
            interval_seconds: 60,
            expect_status: None,
            timeout_ms: 5000,
            failure_threshold: None,
            mute_until: None,
            widgets: widgets
                .into_iter()
                .map(|(label, path, unit)| WidgetConfig {
                    label: label.to_string(),
                    url: format!("https://{host}/api"),
                    json_path: Some(path.to_string()),
                    unit: Some(unit.to_string()),
                    header: None,
                    auth: None,
                    interval_seconds: 120,
                    timeout_ms: 5000,
                })
                .collect(),
        }
    }

    vec![
        service(
            "Nextcloud",
            "☁️",
            "Stockage",
            "nextcloud.lan",
            "Fichiers, agenda et contacts",
            vec![("Fichiers", "ocs.data.meta.files_count", "")],
        ),
        service(
            "Immich",
            "📷",
            "Stockage",
            "immich.lan",
            "Photos et videos",
            vec![("Photos", "photos.length", "")],
        ),
        service(
            "Syncthing",
            "🔄",
            "Stockage",
            "sync.lan",
            "Synchronisation de fichiers",
            vec![("Dossiers", "folders.length", "")],
        ),
        service(
            "Jellyfin",
            "🎬",
            "Multimedia",
            "jellyfin.lan",
            "Films et series",
            vec![("Sessions", "data.count", "")],
        ),
        service(
            "Plex",
            "🎞️",
            "Multimedia",
            "plex.lan",
            "Mediatheque",
            vec![("Bibliotheque", "size", "")],
        ),
        service(
            "Audiobookshelf",
            "🎧",
            "Multimedia",
            "abs.lan",
            "Livres audio",
            vec![],
        ),
        service(
            "Sonarr",
            "📺",
            "Gestion",
            "sonarr.lan",
            "Series TV",
            vec![("Fileurs", "totalRecords", "")],
        ),
        service(
            "Radarr",
            "🎬",
            "Gestion",
            "radarr.lan",
            "Films",
            vec![("Fileurs", "totalRecords", "")],
        ),
        service(
            "Mealie",
            "🍳",
            "Gestion",
            "mealie.lan",
            "Recettes et listes de courses",
            vec![("Recettes", "length", "")],
        ),
        service(
            "Paperless",
            "📄",
            "Gestion",
            "paperless.lan",
            "Documentations",
            vec![("Documents", "count", "")],
        ),
        service(
            "Pi-hole",
            "🕳️",
            "Reseau",
            "pi.hole.lan",
            "DNS et bloqueur de pub",
            vec![("Requetes", "queries.total", "")],
        ),
        service(
            "AdGuard Home",
            "🛡️",
            "Reseau",
            "adguard.lan",
            "DNS et bloqueur",
            vec![("Requetes", "queries", "")],
        ),
        service(
            "Nginx Proxy Manager",
            "🌐",
            "Reseau",
            "npm.lan",
            "Reverse proxy et certificats",
            vec![],
        ),
        service(
            "Traefik",
            "🚦",
            "Reseau",
            "traefik.lan",
            "Routage dynamique",
            vec![],
        ),
        service(
            "WireGuard",
            "🔐",
            "Reseau",
            "vpn.lan",
            "Acces distant",
            vec![],
        ),
        service(
            "Home Assistant",
            "🏠",
            "Domotique",
            "home.lan",
            "Maison connectee",
            vec![("Entites", "length", "")],
        ),
        service(
            "Vaultwarden",
            "🔑",
            "Outils",
            "vault.lan",
            "Mots de passe",
            vec![],
        ),
        service(
            "Portainer",
            "🐳",
            "Outils",
            "portainer.lan",
            "Conteneurs Docker",
            vec![("Conteneurs", "containers.length", "")],
        ),
        service("n8n", "⚡", "Outils", "n8n.lan", "Automatisations", vec![]),
        service(
            "Grafana",
            "📊",
            "Supervision",
            "grafana.lan",
            "Tableaux de bord",
            vec![],
        ),
        service(
            "Uptime Kuma",
            "💚",
            "Supervision",
            "kuma.lan",
            "Sondes de disponibilite",
            vec![],
        ),
    ]
}

impl Default for DemoCluster {
    fn default() -> Self {
        Self::new()
    }
}
