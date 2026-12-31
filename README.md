# Proxydash

**Le remplacement de Dashy pour vos services auto-heberges — en Rust, dans un seul binaire de 3,4 Mo.**

Version **1.1.3**, stable.

Proxydash est un tableau de bord de collectionneur comme Dashy : une tuile par application, des
categories, une recherche, des favoris. Mais ecrit en Rust, l'interface est integree a
l'executable, il n'y a ni Node.js, ni base de donnees, ni CDN a l'execution. Sur un LXC de votre
Proxmox, il se lance, ca suffit.

| | Dashy | Proxydash |
|---|---|---|
| Runtime | Node.js + Vue | Binaire statique Rust |
| Poids | ~120 Mo d'image, ~80 Mo de RAM | 3,4 Mo de binaire, ~10 Mio de RAM |
| Dependances reseau | CDN possibles | 100 % hors ligne |
| Widgets "live" | CORS a regler | Requetes faites par le serveur, aucun CORS |
| Surveillance | plugins | HTTP / TCP / DNS natifs, alertes, SSE |
| Authentification | reverse proxy | basique HTTP integree |
| Installation | Node + build | un binaire, un fichier TOML |

## Ce que Proxydash fait mieux que Dashy

- **Les vraies icones, sans les configurer.** Dashy exige une URL d'image ou une police
  d'icones par tuile. Proxydash lit la page de chaque application, recupere son
  `apple-touch-icon` (donc la vraie icône, en haute résolution), la sert lui-meme
  (cache de 12 h) et ne tombe sur l'emoji ou le monogramme qu'en dernier recours.
- **Versions detectees toutes seules.** La version de chaque application est cherchee
  sans configuration : sondes propres a chaque famille d'applications, puis analyse
  de la page HTML quand l'API est protegee par une cle. La tuile affiche le badge
  `v3.5.2`, la pastille orange `↑ MAJ` signale qu'une version plus recente est
  publiee, la pastille verte `Up to date` que l'application est a jour. Le detail
  de l'application indique la source de la version.
- **Les mises a jour regroupees.** Le volet de gauche ouvre sur les applications,
  puis sur les mises a jour, qui ne montrent que celles a mettre a jour, puis sur
  le cluster, les favoris, les incidents, le rapport et la gestion. Les
  categories du labo restent en bas, dans l'ordre que vous avez choisi.
- **Des widgets qui marchent.** Dashy bloque sur CORS quand une application expose une API.
  Proxydash appelle les API depuis le serveur : Nextcloud, Sonarr, Pi-hole, Uptime Kuma,
  Home Assistant... affichent leurs chiffres sans configuration CORS.
- **Sondeurs integres.** HTTP, TCP et DNS par service, avec latence, taux de disponibilite et
  historique. Pas de plugin a installer.
- **Alertes.** Service en panne, noeud hors ligne, stockage plein : liste calculee cote serveur,
  poussee en direct vers le navigateur (SSE) et notification native possible.
- **Vue Proxmox en bonus.** Le cluster que heberge le dashboard est supervise dans le meme
  ecran, avec demarrage et arret des VM et conteneurs en un clic.
- **Vue Problemes.** Un seul clic dans la barre laterale pour n'afficher que les services
  en panne, avec un point de sante sur chaque categorie.
- **Tuiles réordonnables.** Glisse-depose pour remettre tes applications dans l'ordre
  que tu veux : l'ordre est memorise dans le navigateur.
- **Rafraichissement au choix.** 5, 10, 30 ou 60 secondes, reglage dans les parametres.
- **Gestion depuis l'interface.** Ajouter, renommer, deplacer et supprimer une tuile sans
  toucher au fichier : le TOML est reecrit bloc par bloc, **vos commentaires sont conserves**.
- **Historique des incidents.** Chaque passage en panne est horodate et duree, avec une
  vue par service et une vue globale.
- **Heatmap de disponibilite.** 7 jours en 7 lignes de 24 heures, plus une vue 24 h, par service.
- **Notifications webhook.** Un seule URL pour ntfy, Slack, Discord ou Gotify, envoyee a
  chaque changement d'etat.
- **Mode TV (kiosque).** `/kiosk` affiche une grande grille plein ecran, ideale pour un
  ecran de salon.
- **Fait pour le mobile.** Navigation en bandeau defilant, barre compacte, cibles
  tactiles de 42 px, liste dense et tiroirs en pleine largeur.
- **Filtres multi-criteres.** Etat, categorie et tag se combinent avec la recherche.
- **Rapport de disponibilite.** Disponibilite, nombre d'incidents et temps d'indisponibilite
  par service sur le mois, exportable en CSV.
- **Relancer un conteneur depuis la tuile.** Une application declare son hote
  (`proxmox_guest = "maison-lxc"`) et la tuile propose alors de le redemarrer via l'API
  Proxmox.
- **Page de statut privee.** `/status` affiche la sante de tous les services dans une page
  dediee, protegee comme le reste.
- **Theme automatique et contraste eleve.** Le theme suit l'heure du jour, un mode contraste
  eleve est disponible pour les ecrans de salon.
- **Resume matinal.** Chaque matin, le webhook recoit le recapitulatif des pannes de la nuit.
- **Categories colorees.** Chaque categorie peut avoir sa propre icone et sa couleur, dans
  la barre laterale et au-dessus des groupes.
- **Latence ICMP.** Une sonde `check = "icmp"` mesure le temps de reponse reseau, ce qui
  distingue une panne reseau d'une panne applicative.
- **Authentification basique integree.** Plus besoin d'un reverse proxy devant le dashboard.
- **Compte minuscule.** 3,4 Mo de binaire et ~10 Mio de RAM resident avec 28 applications
  supervisées, contre ~120 Mo d'image et ~80 Mo de RAM pour Dashy.
- **Interface 100 % locale.** Aucun appel vers internet, aucune police distante, aucun script
  tiers. Fonctionne hors ligne, sur un vieux NAS, dans un LXC sans privileges.

## Installation

### Binaire

~~~bash
curl -L -o proxydash https://github.com/Je-Bin/proxydash/releases/latest/download/proxydash-x86_64-unknown-linux-musl
chmod +x proxydash
cp config.example.toml proxydash.toml
$EDITOR proxydash.toml
./proxydash --config proxydash.toml
~~~

Sur Raspberry Pi ou sur une autre architecture arm64, prenez
`proxydash-aarch64-unknown-linux-musl`. Les sommes de controle des binaires
sont publiees dans `SHA256SUMS`, a cote des binaires.

Le tableau de bord est disponible sur `http://localhost:8080`.

### Docker

~~~bash
docker compose up -d
~~~

### LXC sur Proxmox (le cas d'usage de ce projet)

1. Creez un conteneur LXC privilegie avec Nesting et le hook Docker si besoin.
2. Montrez `proxydash.toml` dans `/etc/proxydash/proxydash.toml`.
3. Lancez `/usr/local/bin/proxydash --config /etc/proxydash/proxydash.toml`.
4. Ajoutez une ligne dans le systeme de fichiers de l'hote pour l'acces direct :
   `/home/user/proxydash.toml:etc/proxydash/proxydash.toml`.

### systemd

~~~bash
sudo cp systemd/proxydash.service /etc/systemd/system/
sudo systemctl enable --now proxydash
~~~

## Configuration

Un seul fichier TOML, `proxydash.toml`. Une section par service :

~~~toml
[[services]]
name = "Nextcloud"
url = "https://nextcloud.lan"
icon = "☁️"
group = "Stockage"
description = "Fichiers, agenda et contacts"
check = "http"
target = "https://nextcloud.lan"
interval_seconds = 60

  [[services.widgets]]
  label = "Fichiers"
  url = "https://nextcloud.lan/ocs/v2.php/apps/files_sharing/api/v1/shares"
  json_path = "ocs.data.total_count"
  header = "OCS-APIRequest: true"
  interval_seconds = 300
~~~

- `check` : `http`, `tcp`, `dns`, `icmp` ou `none` pour ne pas sonder.
  Une reponse `401` ou `403` compte comme **en ligne** (le service est vivant, il demande
  simplement des identifiants) : c'est le cas de Plex, Transmission, Home Assistant ou
  authentik dans la plupart des labs.
- `target` : l'url complete en HTTP, `hote:port` en TCP, l'hote en DNS.
- `json_path` : chemin dans la reponse JSON, par exemple `data.0.Count` ou
  `ocs.data.total_count`. Le segment special `length` donne le nombre d'elements d'une
  liste ou d'un objet : `length` ou `ocs.data.items.length`.
- Les reponses qui ne sont pas du JSON sont acceptees telles quelles : un endpoint en texte
  brut affiche son contenu sur la tuile.
- `header` : entete HTTP additionnel, par exemple `X-Api-Key: ...`.
- `auth` : identifiants en basic auth, `"utilisateur:motdepasse"`, pour les APIs
  protegees (Transmission, authentik, un reverse proxy...). S'applique aussi au service
  lui-meme : `auth` sur la tuile autorise la sonde a passer l'authentification.
- `version_url` : URL qui expose la version de l'application, par exemple
  `http://sonarr.lan/api/v3/system/status`. Le champ de version est detecte
  automatiquement (`version`, `Version`, `versionstring`...). `version_path` force un
  chemin precis, `version_header` ajoute une cle d'API (`"X-Api-Key: ..."`).
- `update_path` : chemin du booleen de mise a jour, `updateAvailable` par defaut.
- `ha_url` et `ha_token` : URL de base et jeton d'un Home Assistant ; la tuile affiche alors
  le nombre d'objets en panne (`XX erreurs`), c'est-a-dire les entites `unavailable`,
  `unknown` ou du domaine `problem`.
- `proxmox_guest` : nom de la VM ou du conteneur qui heberge l'application ; la tuile
  affiche alors un bouton pour le redemarrer via l'API Proxmox.
- `notify` : `false` pour ne pas envoyer de webhook quand ce service change d'etat.

### Versions : ce qui s affiche, et ce qui manque

La version de chaque application est cherchee seule, sans configuration, quand
l'application l'expose : Nextcloud, Plex, Gitea, authentik, Seerr, Tautulli,
Headscale, Jellyfin, AdGuard Home. La pastille orange `↑ MAJ` signale une
version plus recente publiee en amont, la pastille verte `a jour` que l'on est
sur la derniere version. Survolez la version pour voir ce qui est installe et
ce qui est publie.

Certaines applications ne livrent leur version que derriere leur secret. Il
faut alors une ligne de plus dans le bloc du service :

| Application | Ce qu'il faut | A ajouter |
|---|---|---|
| Sonarr, Radarr, Lidarr, Prowlarr, Tautulli | la cle d'API de l'application | `version_header = "X-Api-Key: ..."` |
| Home Assistant | un jeton d'acces long terme | `ha_url = "http://...:8123"` et `ha_token = "..."` |

La sonde propre a la famille est alors envoyee avec cette cle : la version et
la pastille de mise a jour apparaissent sans rien changer d'autre. Pour une
application hors de ces familles, `version_url` et `version_path` permettent
de designer la reponse a lire.

La version est alors lue dans la configuration de l'instance pour Home
Assistant, et dans la page d'etat pour les autres. Une application hors ligne
n'a evidemment pas de version : elle reapparait des que le service repond.

Les categories sont libres : ce qui apparait dans `group` apparait dans la barre laterale.

### La section Proxmox est optionnelle

Sans section `[proxmox]`, Proxydash ne sert que vos applications : aucune API token, aucun acces au
cluster, rien a configurer sur Proxmox. Renseignez-la si vous voulez en plus superviser le cluster
qui heberge le dashboard et demarrer ou arreter vos VM depuis l'interface.

La connexion se fait depuis l'interface, dans **Parametres > Proxmox** : le bouton
"Tester la connexion" verifie les identifiants, puis "Enregistrer" les ecrit dans le fichier
TOML et s'applique immediatement, sans redemarrage. Deux modes sont acceptes :

- le **jeton d'API**, cree sur le noeud avec les trois commandes ci-dessous ;
- l'**identifiant et le mot de passe** d'un compte Proxmox, qui ouvre un ticket de
  session a la place du jeton.

~~~bash
pveum user add proxydash@pve
pveum aclmod / -user proxydash@pve -role PVEAuditor,PVEVMAdmin
pveum user token add proxydash@pve dashboard --privsep 0
~~~

Le role `PVEAuditor` donne la lecture du cluster. Pour demarrer ou arreter une VM,
il faut un role plus large, par exemple `PVEVMAdmin`. Les deux roles sont
indispensables : avec `PVEVMAdmin` seul, `/cluster/status` repond 403.

Les scripts `ci/` font ce travail en une commande, sans que le mot de passe
transite dans un historique :

~~~bash
ci/proxmox-setup.sh      # cree le compte, attribue les roles, cree le jeton, teste et enregistre
ci/proxmox-connect.sh    # pour un jeton deja cree
~~~

`ci/proxmox-setup.sh` demande le mot de passe de facon invisible, puis teste la
connexion avant de l'enregistrer dans `proxydash.toml`.

### Migration depuis Dashy

Si vous avez deja Dashy, convertissez sa configuration en une commande :

~~~bash
proxydash --import-dashy /chemin/vers/dashy/config.yaml -o proxydash.toml
~~~

L'import reprend les noms, les liens, les emojis, les descriptions, les tags et les categories,
et transforme les widgets `ping` en sondes HTTP. Les icones stockees comme des images URL deviennent
un monogramme, les emojis sont conserves.

Exemple d'entree Dashy :

~~~yaml
apps:
  - name: Sonarr
    icon: 📺
    href: http://sonarr.lan:8989
    status: true
    tags: media
~~~

devient :

~~~toml
[[services]]
name = "Sonarr"
url = "http://sonarr.lan:8989"
icon = "📺"
group = "Applications"
tags = ["media"]
check = "http"
target = "http://sonarr.lan:8989"
interval_seconds = 60
~~~

Dashy lit un YAML, Proxydash un TOML. L'entree Dashy :

~~~yaml
- name: Nextcloud
  icon: cloud
  href: https://nextcloud.lan
  widget:
    type: ping
~~~

devient :

~~~toml
[[services]]
name = "Nextcloud"
icon = "☁️"
url = "https://nextcloud.lan"
check = "http"
target = "https://nextcloud.lan"
~~~

### Authentification

~~~toml
[server.basic_auth]
username = "admin"
password = "un-mot-de-passe-solide"
~~~

Ou via un reverse proxy (nginx, Caddy, Traefik) si vous preferez gerer l'authentification
ailleurs.

## Notifications webhook

Une seule URL suffit pour etre prevenu sur ntfy, Slack, Discord ou Gotify :

~~~toml
[notify]
enabled = true
url = "http://ntfy.lan/proxydash"
template = "ntfy"      # ntfy | slack | discord | gotify | default
header = "Authorization: Bearer xxx"   # optionnel
quiet_hours = "22:00-07:00"           # optionnel, les pannes restent notifiees
summary_hour = 8                       # heure du resume matinal
~~~

Le corps de la requete est construit selon le format choisi, et l'envoi part a chaque
bascule d'etat d'un service (hors ligne / de retour en ligne). Chaque application peut
ete exemptee individuellement (`notify = false` dans sa section, ou l'option dans le
formulaire de gestion).

## Gérer les applications

Le menu **Gerer les applications** permet d'ajouter, modifier et supprimer une tuile
sans ouvrir le fichier. Chaque ecriture reecrit uniquement le bloc concerne du TOML :
les commentaires, les autres sections et la mise en forme restent intacts. La
configuration est rechargee immediatement, sans redemarrage.

## Incidents et disponibilité

Chaque service passe de l'etat *en ligne* a *hors ligne* ouvre un incident, horodate et
dure. La vue **Incidents** les liste, du plus recent au plus ancien, avec la duree de
chaque panne. Le heatmap de chaque service (7 jours et 24 heures) montre en un coup
d'oeil les periodes instables.

## Mode TV (kiosque)

~~~text
http://<dashboard>:8080/kiosk
~~~

La page se dispense de la barre superieure et de la barre laterale, les tuiles
grandissent et se rafraichissent seules : une vue pensee pour un television ou un
ecran de salon.

## Raccourcis clavier

| Raccourci | Action |
|---|---|
| `g` puis `a` | Applications |
| `g` puis `p` | Proxmox |
| `g` puis `i` | Incidents |
| `g` puis `m` | Gestion |
| `/` | Rechercher |
| `Cmd/Ctrl + K` | Palette de commandes |
| `t` | Basculer le theme |
| `r` | Rafraichir |

## Page de statut et mode TV

Deux vues lighten pour un ecran de salon ou pour partager un etat :

~~~text
http://<dashboard>:8080/status   # sante de tous les services, privee
http://<dashboard>:8080/kiosk   # grande grille plein ecran
~~~

## Categories

~~~toml
[[categories]]
name = "Media"
icon = "🎬"
color = "#f59e0b"
~~~

## Rechargement a chaud

Le fichier de configuration est relu en continu : modifiez `proxydash.toml`, gardez le
dashboard ouvert, et les nouvelles tuiles apparaissent en quelques secondes, sans
redemarrer le service. L'historique de disponibilite est conserve pour les services qui
restent dans la configuration.

## Ligne de commande

~~~text
proxydash [options] [config.toml]

  -c, --config <path>   Fichier de configuration TOML
      --host <addr>     Interface d'ecoute (defaut 0.0.0.0)
      --port <port>     Port d'ecoute (defaut 8080)
      --demo            Force le mode demonstration
      --no-demo         Force la connexion a un cluster reel
  -h, --help            Affiche l'aide
~~~

Variables d'environnement : `PROXYDASH_CONFIG`, `PROXYDASH_HOST`, `PROXYDASH_PORT`,
`PROXYDASH_API_TOKEN`, `PROXYDASH_ENDPOINT`, `PROXYDASH_TOKEN_ID`, `PROXYDASH_SECRET`,
`PROXYDASH_DEMO`, `PROXYDASH_VERIFY_TLS`.

### Mode demonstration

Sans fichier de configuration, Proxydash demarre en mode demo avec une pile de services
simulee : utile pour voir l'interface avant de Brancher votre labo.

~~~bash
./proxydash --demo
~~~

## Securite

Proxydash tourne sur votre reseau local et peut porter des secrets : mots de
passe d'application, cles d'API, jetons Home Assistant.

- `server.api_token` : un jeton protege **toutes les ecritures** (ajout,
  modification et suppression d'applications, actions sur les machines,
  serveur MCP, connexion au cluster). Envoyez-le dans l'en-tete
  `X-Api-Token`. Le jeton peut venir d'une variable d'environnement
  `PROXYDASH_API_TOKEN`, qui survit aux rechargements de la configuration.
- `server.api_tokens` : une **liste** de jetons acceptes pour les memes
  ecritures, en plus du jeton historique. Chaque utilisateur a ainsi sa
  propre cle, a garder dans son coffre-fort et a revoquer sans toucher aux
  autres : `api_token = "cle-de-l-agent"` et
  `api_tokens = ["cle-de-ben"]`. Les lectures restent libres.
- `server.basic_auth` : une authentification HTTP basic pour toute
  l'interface. C'est la protection recommandee sur un reseau partage.
- La liste des applications renvoyee par l'API **expurge** les secrets : le
  mot de passe d'authentification, le jeton Home Assistant, la cle d'API
  de version et les secrets des widgets (en-tete et authentification) ne
  quittent jamais le serveur.
- La route `/api/icon` n'interroge que les applications declarees dans la
  configuration : elle ne peut pas servir de relais vers une autre adresse
  du reseau interne.
- Les certificats TLS sont **verifies** par defaut. Une application servie
  avec un certificat auto-signe se declare explicitement :
  `verify_tls = false` dans son bloc.
- Le tableau de bord n'ecrit jamais dans le fichier de configuration sans
  le verrou : deux modifications simultanees ne s'ecrasent pas.
- L'arret du service est propre et borne : une connexion de flux SSE ouverte
  ne peut pas empecher le processus de s'arreter, et la fermeture ne depasse
  jamais huit secondes.

Sans `api_token` ni `basic_auth`, toute personne du reseau local peut
lire le tableau de bord et modifier la configuration. Activez au moins
l'un des deux.

## Serveur MCP : piloter le tableau de bord avec une IA

Proxydash expose un **serveur MCP** integre. Une IA (Claude, Codex, un agent
qui vous ressemble) peut se connecter et administrer le tableau de bord :
inventaire des applications, ajout ou modification d'une tuile, incidents,
disponibilite, et meme les machines du cluster Proxmox.

Le serveur parle JSON-RPC 2.0 sur une seule route, `POST /mcp`.

~~~json
{
  "mcpServers": {
    "proxydash": {
      "type": "http",
      "url": "http://dashboard.lan:8080/mcp",
      "headers": { "X-Api-Token": "votre-jeton" }
    }
  }
}
~~~

### Les outils disponibles

| Outil | Effet |
|---|---|
| `list_services` | inventaire des applications, avec etat, version et disponibilite |
| `get_service` | detail d'une application : panne, latence, widgets, incidents |
| `add_service` | ajoute une application (ecrit dans le fichier de configuration) |
| `update_service` | modifie une application, champ par champ |
| `remove_service` | supprime une application |
| `reorder_services` | fixe l'ordre d'affichage |
| `list_incidents` | incidents de disponibilite, du plus recent au plus ancien |
| `availability_report` | rapport de disponibilite d'un mois |
| `dashboard_summary` | resume global : nombre d'applications, pannes, RAM, Proxmox |
| `list_categories` | categories, icones et couleurs |
| `proxmox_status` | etat de la connexion au cluster |
| `proxmox_guests` | machines virtuelles et conteneurs |
| `proxmox_action` | demarre, arrete ou redemarre une machine |

Les applications sont aussi exposees comme ressources MCP, une par
application, d'URI `proxydash://service/Nom`.

### Securite

Si un jeton est configure (`server.api_token` ou `server.api_tokens`), le
serveur MCP exige une cle dans l'en-tete `X-Api-Token`, comme les autres
ecritures de l'API. Plusieurs cles peuvent etre acceptees : chacune donne a
son porteur un acces propre aux actions, revocable independamment. Sans
aucune cle, le tableau de bord est ouvert a tout le reseau local : a
n'utiliser que sur un reseau de confiance.

`proxmox_action` est une action destructive : elle arrete ou redemarre une
machine. Ne l'utilisez que sur demande explicite.

## API HTTP

| Route | Description |
|---|---|
| `GET /api/overview` | tout le tableau de bord en une requete |
| `GET /api/services` | services, etat, latence et widgets |
| `GET /api/incidents` | incidents de disponibilite, du plus recent au plus ancien |
| `GET /api/report` | rapport de disponibilite du mois |
| `GET /api/report.csv` | le meme rapport, en CSV |
| `GET /api/services/{nom}/heatmap` | grille de disponibilite, en heures |
| `GET /api/config` | chemin du fichier de configuration et droit d'ecriture |
| `GET /api/config/services` | applications declarees, sans leurs secrets |
| `POST /api/config/services` | ajoute une application |
| `PUT /api/config/services/{nom}` | modifie une application, champ par champ : un champ absent est conserve, un champ a `null` est efface |
| `DELETE /api/config/services/{nom}` | supprime une application |
| `POST /api/config/services/order` | fixe l'ordre d'affichage |
| `GET /api/icon?url=...` | favicon d'une application declaree, recupere et mis en cache |
| `GET /api/nodes` | noeuds Proxmox |
| `GET /api/nodes/{node}/journal` | journal systeme d'un noeud |
| `GET /api/guests` | VM et conteneurs |
| `GET /api/guests/{kind}/{vmid}/config` | configuration d'une machine (jeton requis) |
| `GET /api/proxmox/status` | etat de la connexion au cluster |
| `GET /api/health` | sonde de vie du serveur |
| `GET /api/events` | flux SSE (services, taches, etats) |
| `POST /api/guests/{kind}/{vmid}/{action}` | demarrer / stopper / redemarrer |
| `POST /api/proxmox/test` | verifie des identifiants sans rien enregistrer |
| `POST /api/proxmox/connect` | enregistre la connexion au cluster |
| `POST /mcp` | serveur MCP : pilotage par une IA |

Les lectures sont libres, a une exception pres : la configuration d'une
machine peut contenir des secrets (mot de passe cloud-init, cles SSH), elle
exige donc le jeton. Toute requete qui modifie l'etat passe par un point
de controle unique : elle est refusee avec un code **401** et le corps
`{"error": "unauthorized"}` quand le jeton est absent ou faux. Le jeton
attendu se place dans l'en-tete `X-Api-Token` (un `Authorization: Bearer ...`
fonctionne aussi).

## Publication automatique des binaires

Le fichier `ci/release.yml` contient un workflow GitHub Actions qui compile les
binaires Linux (`aarch64`, `x86_64`, musl et gnu), calcule leurs sommes de
controle, et publie une release a chaque tag `v*` ou branche `v*`. Les notes de
version sont pretes dans `ci/notes/<version>.md`.

Le workflow doit se trouver dans `.github/workflows/` pour que GitHub l'execute. Si votre
compte ou votre application GitHub ne dispose pas de la permission d'ecrire dans ce
dossier, le script `ci/publier.sh` fait tout a la place : il installe le workflow,
pousse le code, declenche la construction des binaires, et met a jour la fiche du
depot (description, topics, page d'accueil).

~~~bash
ci/publier.sh v1.0.0
~~~

Sans jeton ni clone, le script prepare tout ce qu'il faut pour publier depuis
l'interface web de GitHub : il compile les binaires, cree l'archive des sources
et les sommes de controle.

~~~bash
ci/publier.sh --preparer v1.0.1
~~~

La release se cree alors a cette adresse, avec le tag `v1.0.1` sur la branche
`main`, le titre `Proxydash 1.0.1`, les notes de `ci/notes/v1.0.1.md` et les
fichiers produits par le script :

https://github.com/Je-Bin/proxydash/releases/new?tag=v1.0.1

Avec un jeton GitHub personnel, aucune clone n'est necessaire :

~~~bash
GITHUB_TOKEN=ghp_xxx ci/publier.sh v1.0.1
~~~

Il equivaut a :

~~~bash
mkdir -p .github/workflows && cp ci/release.yml .github/workflows/release.yml
git add .github/workflows/release.yml && git commit -m "ci: release workflow"
git push origin main
git push origin HEAD:v1.0.1
~~~

Le workflow se declenche sur un tag `v*` comme sur une branche `v*` : dans le second
cas, c'est lui qui cree le tag et la release. Le journal des versions est dans
`CHANGELOG.md`.

## Developpement

~~~bash
cargo run -- --demo
cargo run -- --config config.example.toml
~~~

- `src/proxmox/` : client API Proxmox et backend de demonstration
- `src/services.rs` : sondes HTTP / TCP / DNS et lecture des widgets
- `src/api.rs` : routes REST, authentification et flux SSE
- `static/` : interface integree au binaire, sans build step

## Licence

MIT.
