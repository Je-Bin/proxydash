# Proxydash

**Un dashboard Proxmox VE plus beau, plus utile et bien plus léger que Dashy — écrit en Rust.**

Proxydash remplace Dashy sur un cluster Proxmox : un seul binaire Rust, aucune base de données,
aucune chaîne de construction Node, aucune dépendance externe au navigateur. L'interface est
intégrée dans l'exécutable, donc rien à installer à côté.

| | Dashy | Proxydash |
|---|---|---|
| Runtime | Node.js + Vue | Binaire statique Rust |
| Poids | ~120 Mo d'image, ~80 Mo de RAM | 2,8 Mo de binaire, ~3 Mo de RAM |
| Dépendances réseau | CDN possibles | 100 % hors ligne |
| Actions sur les VMs | aucune | démarrer / arrêter / redémarrer |
| Métriques temps réel | API tierces | natives Proxmox + SSE |

## Ce que Proxydash fait mieux que Dashy

- **Pilotage direct des machines.** Boutons démarrer / arrêter / éteindre / redémarrer sur chaque
  VM et conteneur, avec confirmation pour les actions destructives.
- **Vraie supervision Proxmox.** CPU, RAM, disque et charge de chaque nœud avec historique
  Sparkline, jauges de cluster, détail par nœud (kernel, PVE, modèle CPU, swap).
- **Flux temps réel.** Les tâches et les changements d'état sont poussés par SSE vers le
  navigateur, sans rafraîchissement manuel.
- **Surveillance de services intégrée.** Sondes HTTP / TCP / DNS avec latence, taux de
  disponibilité et historique — le rôle que Dashy joue avec ses apps.
- **Alertes intégrées.** Nœud hors ligne, stockage au-dessus de 90 %, service en panne : la
  liste est calculée côté serveur et affichée en tête de page.
- **Interface soignée.** Thème sombre ou clair, accent au choix, densité compacte, palette de
  commandes (Cmd/Ctrl + K), notifications navigateur, cartes réordonnables par glisser-déposer.
- **Zéro friction.** Un binaire, un fichier TOML, une API token. Pas de base à migrer.

## Installation

### Binaire statique

~~~bash
curl -L -o proxydash https://github.com/Je-Bin/proxydash/releases/latest/download/proxydash-linux-amd64
chmod +x proxydash
cp config.example.toml proxydash.toml
$EDITOR proxydash.toml
./proxydash --config proxydash.toml
~~~

Le tableau de bord est disponible sur ${http://localhost:8080${.

### Docker

~~~bash
docker compose up -d
~~~

### LXC sur Proxmox

Créez un conteneur LXC privilégié avec Nesting, montez le fichier de configuration, puis lancez
${/usr/local/bin/proxydash --config /etc/proxydash/proxydash.toml${.

### systemd

Une unité fournie dans ${systemd/proxydash.service${ :

~~~bash
sudo cp systemd/proxydash.service /etc/systemd/system/
sudo systemctl enable --now proxydash
~~~

## Configuration

Tout se règle dans un unique fichier TOML. Copiez ${config.example.toml${ :

~~~toml
[server]
host = "0.0.0.0"
port = 8080
# api_token = "un-secret-long"   # protège les actions

[proxmox]
endpoint = "https://pve.lan:8006"
token_id = "proxydash@pve!dashboard"
secret = "00000000-0000-0000-0000-000000000000"
verify_tls = false

[dashboard]
title = "Proxydash"
refresh_seconds = 10

[[checks]]
name = "Nextcloud"
kind = "http"
url = "https://nextcloud.lan"
~~~

Les variables d'environnement take precedence sur le fichier :
${PROXYDASH_ENDPOINT${, ${PROXYDASH_TOKEN_ID${, ${PROXYDASH_SECRET${, ${PROXYDASH_PORT${,
${PROXYDASH_API_TOKEN${, ${PROXYDASH_DEMO${.

### Créer le jeton API

Sur le nœud Proxmox :

~~~bash
pveum user add proxydash@pve
pveum aclmod / -user proxydash@pve -role PVEAuditor
pveum user token add proxydash@pve dashboard --privsep 0
~~~

Le rôle ${PVEAuditor${ donne un accès en lecture. Pour autoriser le pilotage des machines,
utilisez ${PVEVMAdmin${ ou ajoutez une règle ACL ciblée sur les VM concernées.

## Sécurité

- Le tableau de bord n'expose que des données de lecture par défaut.
- Les actions (démarrer / arrêter) exigent un jeton si ${api_token${ est configuré ; le jeton
  reste dans la session du navigateur et n'est jamais stocké côté serveur.
- Le serveur n'écoute que sur l'interface configurée. Placez-le derrière un reverse proxy
  authentifié (nginx, Caddy, Traefik) si le cluster est exposé sur Internet.
- Le certificat auto-signé de Proxmox est accepté par défaut (${verify_tls = false${) :
  activez ${verify_tls = true${ dès que vous déposez la chaîne de certification Proxmox sur
  l'hôte.

## Ligne de commande

~~~
proxydash [options] [config.toml]

  -c, --config <path>   Fichier de configuration TOML
      --host <addr>     Interface d'ecoute (defaut 0.0.0.0)
      --port <port>     Port d'ecoute (defaut 8080)
      --demo            Force le mode demonstration
      --no-demo         Force la connexion a un cluster reel
  -h, --help            Affiche l'aide
~~~

## API HTTP

| Route | Description |
|---|---|
| ${GET /api/overview${ | tout le tableau de bord en une requête |
| ${GET /api/nodes${ | nœuds du cluster |
| ${GET /api/guests${ | VM et conteneurs |
| ${GET /api/checks${ | état des services surveillés |
| ${GET /api/events${ | flux SSE (tâches, états, sondes) |
| ${GET /api/guests/{kind}/{vmid}/config${ | configuration d'une machine |
| ${POST /api/guests/{kind}/{vmid}/{action}${ | démarrer / stopper / redémarrer |

## Publication automatique des binaires

Le fichier `ci/release.yml` contient un workflow GitHub Actions qui compile les binaires
Linux (amd64, arm64, musl) et publie une release a chaque tag `v*`.

Copiez-le vers `.github/workflows/release.yml` et poussez-le :

~~~bash
mkdir -p .github/workflows && cp ci/release.yml .github/workflows/release.yml
git add .github/workflows/release.yml && git commit -m "ci: release workflow"
~~~

## Développement

~~~bash
cargo run -- --config config.example.toml
cargo run --   # sans configuration, lance en mode démo
~~~

Le mode démo simule un cluster complet : idéal pour développer l'interface sans cluster.
Il est aussi activable par `--demo` ou `PROXYDASH_DEMO=1`.

- ${src/proxmox/${ : client API Proxmox et backend de démonstration
- ${src/checks.rs${ : sondes HTTP / TCP / DNS
- ${src/api.rs${ : routes REST et flux SSE
- ${static/${ : interface intégrée au binaire, sans build step

## Licence

MIT.
