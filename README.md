# Proxydash

[![release](https://github.com/Je-Bin/proxydash/actions/workflows/release.yml/badge.svg)](https://github.com/Je-Bin/proxydash/actions/workflows/release.yml)
[![Latest Release](https://img.shields.io/github/v/release/Je-Bin/proxydash)](https://github.com/Je-Bin/proxydash/releases/latest)
[![License](https://img.shields.io/github/license/Je-Bin/proxydash)](LICENSE)
[![Rust](https://img.shields.io/badge/rust-1.75%2B-blue)](https://www.rust-lang.org)
[![Binary](https://img.shields.io/badge/binary-3.4%20MiB-brightgreen)](https://github.com/Je-Bin/proxydash/releases/latest)
[![RAM](https://img.shields.io/badge/RAM-~10%20MiB-blue)](https://github.com/Je-Bin/proxydash/releases/latest)

**Dashy's replacement for your self-hosted services — in Rust, in a single 3.4 MiB binary.**

Version **1.2.0**, stable.

> The documentation is in English; the dashboard interface is still in French.

Proxydash is a collector's dashboard like Dashy: one tile per application, categories, search, favourites. But written in Rust, the interface is embedded in the executable: no Node.js, no database, no CDN at runtime. On an LXC of your Proxmox, it starts, and that is all. It also supervises the cluster that hosts it: nodes, virtual machines and containers, started and stopped from the same screen, next to your applications.

| | Dashy | Proxydash |
|---|---|---|
| Runtime | Node.js + Vue | Static Rust binary |
| Weight | ~120 MiB image, ~80 MiB RAM | 3.4 MiB binary, ~10 MiB RAM |
| Network dependencies | possible CDNs | 100 % offline |
| "Live" widgets | CORS to configure | Requests made by the server, no CORS |
| Monitoring | plugins | native HTTP / TCP / DNS, alerts, SSE |
| Authentication | reverse proxy | built-in basic authentication |
| Installation | Node + build | one binary, one TOML file |

## What Proxydash does better than Dashy

- **The real icons, without configuring them.** Dashy wants an image URL or an
  icon font per tile. Proxydash reads the home page of each application,
  picks up its `apple-touch-icon` (so the real icon, in high resolution),
  serves it itself (12 h cache) and only falls back to the emoji or the
  monogram as a last resort.
- **Versions detected on their own.** The version of each application is
  looked up without any configuration: family-specific probes, then HTML page
  analysis when the API is protected by a key. The tile shows the badge
  `v3.5.2`, the orange `↑ UPDATE` badge signals that a more recent version
  is published, the green `Up to date` badge that the application is
  current. The application details state where the version comes from.
- **Updates grouped together.** The sidebar opens on the applications, then on
  the updates, which only show the ones to upgrade, then on the cluster, the
  favourites, the incidents, the report and the management. The lab
  categories stay at the bottom, in the order you chose.
- **Widgets that work.** Dashy stops on CORS when an application exposes an
  API. Proxydash calls the APIs from the server: Nextcloud, Sonarr, Pi-hole,
  Uptime Kuma, Home Assistant... show their numbers without any CORS setup.
- **A curve per widget.** Every widget keeps its last 60 values and draws them
  as a sparkline, on the tile and in the details panel. A value that climbs --
  a disk filling up -- is visible at a glance. The series is written to the
  history file and survives a restart.
- **Built-in probes.** HTTP, TCP and DNS per service, with latency, uptime
  ratio and history. No plugin to install.
- **Alerts.** Service down, node offline, storage full: the list is computed
  server side, pushed live to the browser (SSE) and native notification
  possible.
- **Proxmox view as a bonus.** The cluster that hosts the dashboard is
  supervised on the same screen, with start and stop of VMs and containers in
  one click.
- **Troubleshooting view.** One click in the sidebar to show only the failing
  services, with a health dot on every category.
- **Reorderable tiles.** Drag and drop to put your applications in the order
  you want: the order is remembered in the browser.
- **Refresh on your terms.** 5, 10, 30 or 60 seconds, set in the settings.
- **Management from the interface.** Add, rename, move and delete a tile
  without touching the file: the TOML is rewritten block by block, **your
  comments are kept**.
- **Incident history.** Every outage is timestamped and timed, with a view per
  service and a global view.
- **Availability heatmap.** 7 days in 7 rows of 24 hours, plus a 24 h view and
  a 30 day view, per service.
- **Webhook notifications.** A single URL for ntfy, Slack, Discord or Gotify,
  sent on every state change.
- **TV mode (kiosk).** `/kiosk` shows a large full screen grid, ideal for a
  living room screen.
- **Made for mobile.** Scrolling top bar, compact bar, 42 px touch targets,
  dense list and full width drawers.
- **Multi-criteria filters.** State, category and tag combine with the
  search.
- **Availability report.** Availability, number of incidents and downtime per
  service over the month, exportable to CSV.
- **Restart a container from the tile.** An application declares its host
  (`proxmox_guest = "maison-lxc"`) and the tile then offers to restart it
  through the Proxmox API.
- **Private status page.** `/status` shows the health of every service on a
  dedicated page, protected like the rest.
- **Automatic theme and high contrast.** The theme follows the time of day, a
  high contrast mode is available for living room screens.
- **Morning summary.** Every morning, the webhook receives the recap of the
  night's outages.
- **Coloured categories.** Every category can have its own icon and colour,
  in the sidebar and above the groups.
- **ICMP latency.** A `check = "icmp"` probe measures the network response
  time, which tells a network outage from an application outage.
- **Built-in basic authentication.** No more reverse proxy in front of the
  dashboard.
- **Small footprint.** 3.4 MiB binary and ~10 MiB resident RAM with 28
  monitored applications, against ~120 MiB image and ~80 MiB RAM for Dashy.
- **100 % local interface.** No call to the internet, no remote font, no
  third party script. Works offline, on an old NAS, in an unprivileged LXC.

## Requirements

You will need:

- A machine to run the dashboard on:
  - Linux x86_64 or ARM64 (static binaries, nothing to install),
  - macOS Intel, or Docker.
- A configuration file, `proxydash.toml`: one section per application. The
  example file is in the repository (`config.example.toml`).
- Optional, but it is the point: a Proxmox VE cluster, to supervise the
  machines that host your applications.

Nothing else. No Node.js, no database, no external service, no internet
access at runtime.

## Quick Start

1. Download the binary matching your machine:

   ~~~bash
   curl -L -o proxydash https://github.com/Je-Bin/proxydash/releases/latest/download/proxydash-x86_64-unknown-linux-musl
   chmod +x proxydash
   ~~~

   On Raspberry Pi or another arm64 machine, take
   `proxydash-aarch64-unknown-linux-musl`. The checksums of the binaries are
   published in `SHA256SUMS`, next to the binaries.

2. Copy the example configuration and edit it:

   ~~~bash
   cp config.example.toml proxydash.toml
   $EDITOR proxydash.toml
   ~~~

3. Start the dashboard:

   ~~~bash
   ./proxydash --config proxydash.toml
   ~~~

4. Open **http://localhost:8080**.

### Docker

~~~bash
docker compose up -d
~~~

### LXC on Proxmox (the use case of this project)

1. Create a privileged LXC container with nesting and the Docker hook if you
   need it.
2. Mount `proxydash.toml` into `/etc/proxydash/proxydash.toml`.
3. Start `/usr/local/bin/proxydash --config /etc/proxydash/proxydash.toml`.
4. Add a line in the host filesystem for direct access:
   `/home/user/proxydash.toml:etc/proxydash/proxydash.toml`.

### systemd

The configuration file and the availability history live in
`/etc/proxydash`: the directory must belong to the service user, otherwise
the dashboard cannot save an application nor the history.

~~~bash
sudo install -d -o proxydash -g proxydash -m 750 /etc/proxydash
sudo cp systemd/proxydash.service /etc/systemd/system/
sudo systemctl enable --now proxydash
~~~

## Configuration

A single TOML file, `proxydash.toml`. One section per service:

~~~toml
[[services]]
name = "Nextcloud"
url = "https://nextcloud.lan"
icon = "☁️"
group = "Storage"
description = "Files, calendar and contacts"
check = "http"
target = "https://nextcloud.lan"
interval_seconds = 60

  [[services.widgets]]
  label = "Files"
  url = "https://nextcloud.lan/ocs/v2.php/apps/files_sharing/api/v1/shares"
  json_path = "ocs.data.total_count"
  header = "OCS-APIRequest: true"
  interval_seconds = 300
~~~

- `check`: `http`, `tcp`, `dns`, `icmp` or `none` to not probe.
  A `401` or `403` response counts as **online** (the service is alive, it
  simply asks for credentials): that is the case of Plex, Transmission, Home
  Assistant or authentik in most labs.
- `target`: the full URL in HTTP, `host:port` in TCP, the host in DNS.
- `json_path`: path in the JSON response, for example `data.0.Count` or
  `ocs.data.total_count`. The special segment `length` gives the number of
  items of a list or an object: `length` or `ocs.data.items.length`.
- Responses that are not JSON are accepted as they are: a plain text endpoint
  displays its content on the tile.
- `header`: additional HTTP header, for example `X-Api-Key: ...`.
- `auth`: credentials in basic auth, `"user:password"`, for protected APIs
  (Transmission, authentik, a reverse proxy...). It also applies to the
  service itself: `auth` on the tile lets the probe pass the authentication.
- `version_url`: URL that exposes the version of the application, for
  example `http://sonarr.lan/api/v3/system/status`. The version field is
  detected automatically (`version`, `Version`, `versionstring`...).
  `version_path` forces an exact path, `version_header` adds an API key
  (`"X-Api-Key: ...`).
- `update_path`: path of the update boolean, `updateAvailable` by default.
- `ha_url` and `ha_token`: base URL and token of a Home Assistant; the tile
  then shows the number of failed entities (`XX errors`), that is the
  `unavailable`, `unknown` or `problem` domain entities.
- `proxmox_guest`: name of the VM or container that hosts the application;
  the tile then shows a button to restart it through the Proxmox API.
- `notify`: `false` to not send a webhook when this service changes state.
- `failure_threshold`: number of consecutive failures before the service is
  declared down. `3` means a single failed probe opens no incident and does
  not change the availability. One by default, the previous behaviour. A
  single success brings the service back at once: the threshold is not waited
  for on the way back.
- `mute_until`: moment until which the alerts of this service are muted, for
  example `"2026-12-31T18:00:00"`. The state still changes, the incidents are
  still recorded, the webhook stays quiet. Useful during a maintenance.

### Versions: what is shown, and what is missing

The version of each application is looked up on its own, without
configuration, when the application exposes it: Nextcloud, Plex, Gitea,
authentik, Seerr, Tautulli, Headscale, Jellyfin, AdGuard Home. The orange
`↑ UPDATE` badge signals a more recent version published upstream, the green
`Up to date` badge that you are on the latest version. Hover the version to
see what is installed and what is published.

Some applications only release their version behind their secret. You then
need one more line in the service block:

| Application | What is needed | To add |
|---|---|---|
| Sonarr, Radarr, Lidarr, Prowlarr, Tautulli | the API key of the application | `version_header = "X-Api-Key: ..."` |
| Home Assistant | a long-lived access token | `ha_url = "http://...:8123"` and `ha_token = "..."` |

The family-specific probe is then sent with that key: the version and the
update badge appear without changing anything else. For an application outside
those families, `version_url` and `version_path` designate the response to
read.

The version is then read in the configuration of the instance for Home
Assistant, and in the status page for the others. An offline application
obviously has no version: it reappears as soon as the service answers.

Categories are free: what appears in `group` appears in the sidebar.

### The Proxmox section is optional

Without a `[proxmox]` section, Proxydash only serves your applications: no
API token, no access to the cluster, nothing to configure on Proxmox. Fill it
in if you also want to supervise the cluster that hosts the dashboard and to
start or stop your VMs from the interface.

The connection is made from the interface, in **Settings > Proxmox**
(*Parametres > Proxmox*): the "Test connection" button (*Tester la connexion*)
checks the credentials, then "Save" (*Enregistrer*) writes them into the TOML
file and applies them immediately, without a restart. Two modes are
accepted:

- the **API token**, created on the node with the three commands below;
- the **username and password** of a Proxmox account, which opens a session
  ticket instead of a token.

~~~bash
pveum user add proxydash@pve
pveum aclmod / -user proxydash@pve -role PVEAuditor,PVEVMAdmin
pveum user token add proxydash@pve dashboard --privsep 0
~~~

The `PVEAuditor` role gives the read access to the cluster. To start or stop
a VM, a wider role is needed, for example `PVEVMAdmin`. Both roles are
mandatory: with `PVEVMAdmin` alone, `/cluster/status` answers 403.

The scripts in `ci/` do that work in one command, without the password
going through a history:

~~~bash
ci/proxmox-setup.sh      # creates the account, grants the roles, creates the token, tests and saves
ci/proxmox-connect.sh    # for an already created token
~~~

`ci/proxmox-setup.sh` asks the password invisibly, then tests the
connection before saving it in `proxydash.toml`.

### Migration from Dashy

If you already run Dashy, convert its configuration with one command:

~~~bash
proxydash --import-dashy /path/to/dashy/config.yaml -o proxydash.toml
~~~

The import keeps the names, the links, the emojis, the descriptions, the tags
and the categories, and turns the `ping` widgets into HTTP probes. The icons
stored as image URLs become a monogram, the emojis are kept.

Example Dashy entry:

~~~yaml
apps:
  - name: Sonarr
    icon: 📺
    href: http://sonarr.lan:8989
    status: true
    tags: media
~~~

becomes:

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

Dashy reads a YAML, Proxydash a TOML. Dashy entry:

~~~yaml
- name: Nextcloud
  icon: cloud
  href: https://nextcloud.lan
  widget:
    type: ping
~~~

becomes:

~~~toml
[[services]]
name = "Nextcloud"
icon = "☁️"
url = "https://nextcloud.lan"
check = "http"
target = "https://nextcloud.lan"
~~~

### Authentication

~~~toml
[server.basic_auth]
username = "admin"
password = "a-strong-password"
~~~

Or through a reverse proxy (nginx, Caddy, Traefik) if you prefer to handle
the authentication elsewhere.

## Webhook notifications

A single URL is enough to be told on ntfy, Slack, Discord or Gotify:

~~~toml
[notify]
enabled = true
url = "http://ntfy.lan/proxydash"
template = "ntfy"      # ntfy | slack | discord | gotify | default
header = "Authorization: Bearer xxx"   # optional
quiet_hours = "22:00-07:00"           # optional, outages are still notified
summary_hour = 8                       # hour of the morning summary
~~~

The body of the request is built according to the chosen format, and the
send happens on every state change of a service (offline / back online). Each
application can be exempted individually (`notify = false` in its section, or
the option in the management form).

## Exporting and importing the configuration

The management panel carries two buttons: **Exporter** downloads the
configuration file, **Importer** replaces it with a file of your choice. The
content is validated before being written, the previous version is kept as
`proxydash.toml.bak`, and the configuration is reloaded immediately.

The API token is required, like for every other write: the file holds
passwords, API keys and tokens. An imported file that changes the token locks
the interface out until the new token is entered.

## Managing applications

The **Manage applications** menu lets you add, edit and delete a tile
without opening the file. Every write rewrites only the concerned block of
the TOML: the comments, the other sections and the formatting stay intact.
The configuration is reloaded immediately, without a restart.

## Backups

A **Backups** view shows what the cluster and the backup server know:

- the backup datastores and the space they still have, with a bar;
- the recent backup runs, with their status and their duration;
- with a **PBS** section in the configuration, the last backup of every
  machine, its age and its number of snapshots -- the coverage check, done
  by the dashboard instead of by hand.

The backup server is the only source that knows when each machine was last
backed up: the cluster API exposes neither the snapshots nor, since
Proxmox VE 9.3, the backup jobs. A read only API token is enough:

~~~toml
[pbs]
endpoint = "https://192.168.1.17:8007"
token_id = "proxydash@pbs!dashboard"
secret = "the-token-secret"
datastore = "pbs"
verify_tls = false
~~~

## Incidents and availability

Each service going from *online* to *offline* opens an incident, timestamped
and timed. The **Incidents** view lists them, most recent first, with the
duration of each outage. The heatmap of each service (7 days and 24 hours)
shows the unstable periods at a glance.

## TV mode (kiosk)

~~~text
http://<dashboard>:8080/kiosk
~~~

The page does without the top bar and the sidebar, the tiles grow and refresh
on their own: a view designed for a television or a living room screen.

## Keyboard shortcuts

| Shortcut | Action |
|---|---|
| `g` then `a` | All applications (*Toutes les applications*) |
| `g` then `p` | Proxmox VE |
| `g` then `i` | Incidents |
| `g` then `m` | Manage applications (*Gestion des applications*) |
| `/` | Search |
| `Cmd/Ctrl + K` | Command palette |
| `t` | Toggle the theme |
| `r` | Refresh |

## Status page and TV mode

Two light views for a living room screen or to share a state:

~~~text
http://<dashboard>:8080/status   # health of every service, private
http://<dashboard>:8080/kiosk    # large full screen grid
~~~

## Categories

~~~toml
[[categories]]
name = "Media"
icon = "🎬"
color = "#f59e0b"
~~~

## Hot reload

The configuration file is read continuously: edit `proxydash.toml`, keep the
dashboard open, and the new tiles appear within seconds, without restarting
the service. The availability history is kept for the services that stay in
the configuration.

## Availability history

The incidents, the availability buckets and the probe counters are written to
disk, so they survive a restart, a crash or a reboot of the host.

- The file is `proxydash-history.json`, written **next to the configuration
  file** (`/etc/proxydash/proxydash-history.json` with the unit shipped in
  this repository). `PROXYDASH_HISTORY` overrides the location.
- It is written every 30 minutes, and immediately whenever an incident opens
  or closes.
- It holds **32 days** of five minute buckets per application: a month of
  31 days fits entirely in the monthly report, whatever the day of the month.
- The uptime of a tile becomes cumulative: it no longer restarts at 100 % when
  the service restarts.
- A missing, unreadable or outdated file is ignored: the dashboard always
  starts, with an empty history.
- The file holds no secret: the names of the applications and the time of the
  outages only.

## Command line

~~~text
proxydash [options] [config.toml]

  -c, --config <path>   TOML configuration file
      --host <addr>     Listening interface (default 0.0.0.0)
      --port <port>     Listening port (default 8080)
      --demo            Force demo mode
      --no-demo         Force the connection to a real cluster
  -h, --help            Show the help
~~~

Environment variables: `PROXYDASH_CONFIG`, `PROXYDASH_HOST`,
`PROXYDASH_PORT`, `PROXYDASH_API_TOKEN`, `PROXYDASH_ENDPOINT`,
`PROXYDASH_TOKEN_ID`, `PROXYDASH_SECRET`, `PROXYDASH_DEMO`,
`PROXYDASH_VERIFY_TLS`, `PROXYDASH_HISTORY` (file of the availability
history, next to the configuration file by default).

### Demo mode

Without a configuration file, Proxydash starts in demo mode with a stack of
simulated services: useful to see the interface before connecting your lab.

~~~bash
./proxydash --demo
~~~

## Security

Proxydash runs on your local network and can hold secrets: application
passwords, API keys, Home Assistant tokens.

- `server.api_token`: a token protects **every write** (add, edit and delete
  of applications, actions on the machines, MCP server, connection to the
  cluster). Send it in the `X-Api-Token` header. The token can come from
  the `PROXYDASH_API_TOKEN` environment variable, which survives the
  configuration reloads.
- `server.api_tokens`: a **list** of tokens accepted for the same writes, in
  addition to the historical token. Every user then has their own key, to
  keep in a password manager and to revoke without touching the others:
  `api_token = "agent-key"` and `api_tokens = ["ben-key"]`. Reads stay
  free.
- `server.basic_auth`: an HTTP basic authentication for the whole
  interface. This is the recommended protection on a shared network.
- The application list returned by the API **strips the secrets**: the
  authentication password, the Home Assistant token, the version API key and
  the widget secrets (header and authentication) never leave the server.
- The `/api/icon` route only queries the applications declared in the
  configuration: it cannot act as a relay to another address of the local
  network.
- TLS certificates are **verified by default**. An application served with a
  self-signed certificate declares it explicitly: `verify_tls = false` in its
  block.
- The dashboard never writes to the configuration file without the lock: two
  simultaneous edits do not overwrite each other.
- The stop of the service is clean and bounded: an open SSE connection cannot
  prevent the process from stopping, and the shutdown never exceeds eight
  seconds.

Without `api_token` nor `basic_auth`, anyone on the local network can read
the dashboard and modify the configuration. Enable at least one of the two.

## MCP server: steering the dashboard with an AI

Proxydash exposes a **built-in MCP server**. An AI (Claude, Codex, an agent
like you) can connect and administer the dashboard: inventory of the
applications, adding or editing a tile, incidents, availability, and even
the machines of the Proxmox cluster.

The server speaks JSON-RPC 2.0 on a single route, `POST /mcp`.

~~~json
{
  "mcpServers": {
    "proxydash": {
      "type": "http",
      "url": "http://dashboard.lan:8080/mcp",
      "headers": { "X-Api-Token": "your-token" }
    }
  }
}
~~~

### The available tools

| Tool | Effect |
|---|---|
| `list_services` | inventory of the applications, with state, version and availability |
| `get_service` | details of an application: outage, latency, widgets, incidents |
| `add_service` | adds an application (written to the configuration file) |
| `update_service` | edits an application, field by field |
| `remove_service` | deletes an application |
| `reorder_services` | sets the display order |
| `list_incidents` | availability incidents, most recent first |
| `availability_report` | availability report of one month |
| `dashboard_summary` | global summary: number of applications, outages, RAM, Proxmox |
| `list_categories` | categories, icons and colours |
| `proxmox_status` | state of the cluster connection |
| `proxmox_guests` | virtual machines and containers |
| `proxmox_action` | starts, stops or restarts a machine |

The applications are also exposed as MCP resources, one per application, with
the URI `proxydash://service/Name`.

### Security

If a token is configured (`server.api_token` or `server.api_tokens`), the
MCP server requires a key in the `X-Api-Token` header, like the other writes
of the API. Several keys can be accepted: each one gives its bearer an own
access, revocable independently. Without any key, the dashboard is open to
the whole local network: use it only on a trusted network.

`proxmox_action` is a destructive action: it stops or restarts a machine.
Use it only on explicit request.

## HTTP API

| Route | Description |
|---|---|
| `GET /api/overview` | the whole dashboard in one request |
| `GET /api/services` | services, state, latency and widgets |
| `GET /api/incidents` | availability incidents, most recent first |
| `GET /api/report` | monthly availability report |
| `GET /api/report.csv` | the same report, in CSV |
| `GET /api/services/{name}/heatmap` | availability grid, in hours |
| `GET /api/config` | path of the configuration file and write permission |
| `GET /api/config/services` | declared applications, without their secrets |
| `GET /api/config/export` | the configuration file (token required) |
| `POST /api/config/import` | replaces the configuration file (token required) |
| `POST /api/config/services` | adds an application |
| `PUT /api/config/services/{name}` | edits an application, field by field: an absent field is kept, a field set to `null` is cleared |
| `DELETE /api/config/services/{name}` | deletes an application |
| `POST /api/config/services/order` | sets the display order |
| `GET /api/icon?url=...` | favicon of a declared application, fetched and cached |
| `GET /api/nodes` | Proxmox nodes |
| `GET /api/nodes/{node}/journal` | system journal of a node |
| `GET /api/guests` | VMs and containers |
| `GET /api/guests/{kind}/{vmid}/config` | configuration of a machine (token required) |
| `GET /api/proxmox/status` | state of the cluster connection |
| `GET /api/backups` | datastores, backup runs and, with a PBS token, the last backup of each machine |
| `GET /api/health` | server liveness probe |
| `GET /api/events` | SSE stream (services, tasks, states) |
| `POST /api/guests/{kind}/{vmid}/{action}` | start / stop / restart |
| `POST /api/proxmox/test` | checks credentials without saving anything |
| `POST /api/proxmox/connect` | saves the cluster connection |
| `POST /mcp` | MCP server: steering by an AI |

Reads are free, with one exception: the configuration of a machine can hold
secrets (cloud-init password, SSH keys), so it requires the token. Every
request that modifies the state goes through a single checkpoint: it is
refused with a **401** status code and the body
`{"error": "unauthorized"}` when the token is missing or wrong. The
expected token goes in the `X-Api-Token` header (an `Authorization: Bearer
...` works too).

## Tests of the interface

Two suites run the interface.

The **pure functions** live in `static/lib.js`: they are read by the browser
and by `tests/ui.test.js`, without any dependency to install. They cover the
escaping of the values injected in the page, the addresses and the colours
that are refused, the formats, the availability grid, the effective theme,
and the payload of the application form -- it must carry the fields the form
displays and nothing else, or the server would erase the widgets, the tags
and the authentication of the application being edited.

Two tests watch the structure itself: the pure functions must not be defined
twice, and the library must be loaded before the main script.

The **behaviours** live in `tests/dom.test.js`: the page of
`static/index.html` is built by `tests/helpers/minidom.js`, a small DOM
written for this repository -- an HTML parser, a tree, a selector engine and
events that bubble to the document. `lib.js` and `app.js` run in it as
they do in the browser, the server is replaced by prepared answers and the
timers are recorded, so a test triggers the polling when it wants to,
without waiting. They cover the drawer, the palette, the polling and the
management of the applications.

`tests/minidom.test.js` checks the harness itself: the parser, the
selectors, the events.

**No dependency to install.** The runner is the one of node, and the DOM is
part of the repository.

~~~bash
node --test tests/*.test.js
~~~

The harness is not a browser: no layout, no CSS cascade, no loading of
resources. The interface is checked on its behaviour, not on its rendering.

## Verification of the code

The GitHub workflow `.github/workflows/ci.yml` runs on every push to
`main`: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and
`cargo test`. A regression cannot land unnoticed anymore.

## Automatic release publishing

The file `ci/release.yml` holds a GitHub Actions workflow that compiles the
Linux binaries (`aarch64`, `x86_64`, musl and gnu), computes their
checksums, and publishes a release on every `v*` tag or `v*` branch. The
release notes are ready in `ci/notes/<version>.md`.

The workflow must be in `.github/workflows/` for GitHub to run it. If your
account or your GitHub app has no write permission on that folder, the
script `ci/publier.sh` does everything instead: it installs the workflow,
pushes the code, triggers the binary build, and updates the repository page
(description, topics, homepage).

~~~bash
ci/publier.sh v1.0.0
~~~

Without a token nor a clone, the script prepares everything needed to publish
from the GitHub web interface: it compiles the binaries, creates the source
archive and the checksums.

~~~bash
ci/publier.sh --prepare v1.0.1
~~~

The release is then created at this address, with the tag `v1.0.1` on the
`main` branch, the title `Proxydash 1.0.1`, the notes of
`ci/notes/v1.0.1.md` and the files produced by the script:

https://github.com/Je-Bin/proxydash/releases/new?tag=v1.0.1

With a personal GitHub token, no clone is needed:

~~~bash
GITHUB_TOKEN=ghp_xxx ci/publier.sh v1.0.1
~~~

It is equivalent to:

~~~bash
mkdir -p .github/workflows && cp ci/release.yml .github/workflows/release.yml
git add .github/workflows/release.yml && git commit -m "ci: release workflow"
git push origin main
git push origin HEAD:v1.0.1
~~~

The workflow triggers on a `v*` tag as well as on a `v*` branch: in the
second case, it is the one that creates the tag and the release. The changelog
is in `CHANGELOG.md`.

## Watching the dashboard

The dashboard watches itself through `ci/surveillance.sh` and two systemd
units. The script asks `/api/health` and checks that the history file is
still being written -- a file that is not rewritten means the supervision
has stopped -- then posts to ntfy. The timer runs it every five minutes.

The alert channel is read from `NTFY_URL`, `NTFY_TOPIC` and `NTFY_AUTH`
(the file holding the ntfy password, `/root/.netadmin-ntfy-pass` by
default). Without that file, the script logs the problem and sends nothing.

~~~bash
sudo install -m 0755 ci/surveillance.sh /usr/local/bin/proxydash-surveillance
sudo cp systemd/proxydash-surveillance.service systemd/proxydash-surveillance.timer /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now proxydash-surveillance.timer
~~~

## Development

~~~bash
cargo run -- --demo
cargo run -- --config config.example.toml
~~~

- `src/proxmox/`: Proxmox API client and demo backend
- `src/services.rs`: HTTP / TCP / DNS probes and widget reading
- `src/api.rs`: REST routes, authentication and SSE stream
- `static/`: interface embedded in the binary, without a build step

## License

MIT.
