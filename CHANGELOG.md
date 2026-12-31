# Changelog

All notable changes to Proxydash are documented in this file.

## 1.4.4 - 31 December 2026

The interface has been checked in a real browser. One defect was found: the
type of the recent Proxmox tasks stayed empty.

### Fixes

- **The type of a task is displayed again.** The API names it `type`; the
  interface read `kind`, which does not exist: the badge on the left of each
  task of the "Recent tasks" card was blank.
- A test watches it: the Proxmox view must show the type, the node and the
  user of a task.

### Verification

The whole interface was walked through in a browser: the applications view
(grid and list), the service drawer with its availability grids, the
command palette, the settings, the Proxmox view, the backups, the
availability report, the incidents, the management of the applications, and
the kiosk and status pages. No error in the console, no failed request.

## 1.4.3 - 31 December 2026

The DOM tests no longer need a dependency. The harness that runs the
interface is now written for this repository, and the project is back to a
single tool: node, with nothing to install.

### Maintenance

- **`tests/helpers/minidom.js`** is a small DOM: an HTML parser, a tree,
  a selector engine, events that bubble to the document, the timers and the
  storage. The page of `static/index.html` is built from it, then
  `lib.js` and `app.js` run in it as they do in the browser.
- **`tests/minidom.test.js`** checks the harness itself: the parser, the
  selectors, the events, the storage.
- **The dependency is gone**: no `package.json`, no `package-lock.json`, no
  `npm ci` in the CI. `node --test tests/*.test.js` is enough.
- The 24 behaviour tests do not change: they were written against the
  interface, not against a particular DOM.

The harness is not a browser: no layout, no CSS cascade, no loading of
resources. The interface is checked on its behaviour, not on its rendering.

## 1.4.2 - 31 December 2026

The interface now has DOM tests. The drawer, the palette, the polling and the
management of the applications are checked in a real page, not only read as
code.

### Maintenance

- **24 DOM tests** in `tests/dom.test.js`: the page of `static/index.html`
  is built, `lib.js` and `app.js` run in it as they do in the browser, the
  server is replaced by prepared answers and the timers are recorded.
- **The behaviours now covered**: the drawer opens, closes with Escape and
  gives the focus back, and a late answer never overwrites a more recent
  drawer; the palette filters, navigates and opens the application; Escape in
  the palette does not close the drawer behind it; the polling follows the
  cadence of the server or the setting, restarts after a failure and does not
  pile up; the management view lists the applications, the form opens filled,
  the save sends only the displayed fields, and a deletion asks for
  confirmation.
- **jsdom** is a development dependency, pinned, installed by `npm ci`. It
  never enters the Rust binary, nor the files served to the browser.
- The CI installs the dependency and runs the DOM tests next to the pure
  function tests.

The interface itself does not change.

## 1.4.1 - 31 December 2026

The interface has tests. The pure functions moved to a library that the browser
and the tests both read, and the CI runs them on every push.

### Maintenance

- **`static/lib.js`** holds the pure functions of the interface: the escaping
  of the injected values, the safe addresses and colours, the formats, the
  sparkline, the availability grid, the effective theme and the payload of the
  application form.
- **17 tests** with the runner of node, without any dependency to install:
  `node --test tests/*.test.js`. The CI runs them on every push.
- The tests cover the pure functions. The behaviours that need a DOM are not
  covered yet.
- Two tests watch the structure: the pure functions must not be defined twice,
  and the library must be loaded before the main script.

The interface itself does not change.

## 1.4.0 - 31 December 2026

The dashboard now shows the backups: the datastores and the space they still
have, the recent runs, and -- with a read only token on the backup server --
the last backup of every machine.

### New

- **A backups view** in the sidebar: the backup datastores with the space
  they still have, then the recent backup runs with their status and their
  duration.
- **The coverage of every machine**, when the backup server is configured:
  the last backup, its age, the number of snapshots and the size. A machine
  never backed up, or backed up more than eight days ago, stands out.
- **A `[pbs]` section** in the configuration: the endpoint, the API token,
  the datastore and the TLS check. A read only token is enough.
- The route `GET /api/backups` answers the same thing.

The cluster API is not enough on its own: since Proxmox VE 9.3 it exposes
neither the snapshots nor the backup jobs, and the backup tasks it does
expose only cover a few days.

### Tests

124 tests, 119 in 1.3.0.

## 1.3.0 - 31 December 2026

Fewer false outages, alerts that can be silenced and grouped, a configuration
that can be exported and imported from the interface, 30 days of availability,
a curve per widget, a CI, and something that watches the dashboard itself.

### Fixes

- **One more attempt when a probe times out.** A service that was asleep
  sometimes needs more than the probe timeout to answer: the probe gave up and
  opened an incident for a service that was alive. The HTTP probe now tries
  once more, and the second attempt lands on a server that has woken up.
  Only a timeout is retried.
- **A failure threshold per application.** `failure_threshold = 3` means
  three consecutive failures before the application is declared down: a single
  failed probe opens no incident and does not change the availability. One
  success brings the application back at once.
- **A temporary mute.** `mute_until = "2026-12-31T18:00:00"` silences the
  alerts of an application until that moment: the state still changes, the
  incidents are still recorded.
- **A flapping service is reported once.** Three state changes in a quarter
  of an hour mean one "unstable" alert instead of one alert per change.
- **A copy of the configuration before every write.**
  `proxydash.toml.bak` holds the previous version: an edit from the
  interface can always be undone.
- The export and import of the configuration are available from the
  management panel; the token is required, like for every other write.
- The drawer shows the availability over 30 days, and every widget keeps its
  last 60 values as a sparkline, on the tile and in the details panel. The
  series is written to the history file and survives a restart.

### Tools

- `ci/surveillance.sh` and two systemd units: the script asks
  `/api/health` and checks that the history file is still being written,
  then posts to ntfy. Without it, a failure of the dashboard is silent.
- `.github/workflows/ci.yml` runs `cargo fmt --check`, `cargo clippy
  --all-targets -- -D warnings` and `cargo test` on every push.
- The code was reformatted by rustfmt, which was not installed before; the
  nineteen clippy warnings it carried are gone.

### Tests

119 tests, 113 in 1.2.0.

## 1.2.0 - 31 December 2026

The availability history survives a restart: the incidents, the availability
buckets and the probe counters are written to disk and read back at startup.

### New

- **The history is written to disk.** The file `proxydash-history.json` is
  written next to the configuration file, or where `PROXYDASH_HISTORY` points
  to. Before, everything was kept in memory: a restart, a crash or a reboot
  of the host erased the incidents, the heatmap and the uptime of every
  application.
- **It is restored before the first supervision round**, so the counters, the
  five minute buckets and the incidents resume where they stopped. The last
  probe is not replayed: the supervision resumes immediately instead of
  waiting for a full interval.
- **Incidents are written immediately**, when they open and when they close.
  The rest is written every 30 minutes.
- **32 days of availability buckets** are kept, instead of seven: a month of
  31 days fits entirely in the monthly report, whatever the day of the month.
  The uptime of a tile becomes cumulative across restarts.
- A missing, unreadable or outdated file is ignored: the dashboard always
  starts, with an empty history. The file is written atomically and keeps
  the permissions 0600.
- The incidents of an application that left the configuration are dropped, so
  the file does not grow without bound.

### Code

- new module `src/history.rs`: the file format, the atomic write, the load
  and the periodic saver;
- `src/services.rs`: `MAX_BUCKETS` goes from 2016 to 9216 buckets;
- `src/state.rs`: `history_snapshot`, `restore_history` and
  `persist_history`;
- `src/main.rs`: the restore before the first round, the periodic saver and
  the final write on shutdown.

### Tests

113 tests, 104 in 1.1.3: round trip of the file, unreadable file, unknown
format, missing file, permissions, path resolution, retention, restoration of
the counters and of the incidents, and the ignoring of an application that
left the configuration.

### Documentation

The documentation is now in English: the twelve release notes, the changelog
and the README, which follows the layout of the reference page.

## 1.1.3 - 31 December 2026

### Fixes

- A check (`[[checks]]`) edited from the interface no longer creates a
  duplicate: its block is replaced by the matching application. Before, the
  edit added a `[[services]]` block and the tile appeared twice.
- A check deleted from the interface really disappears from the file: the
  delete only removed the `[[services]]` blocks and answered that nothing
  had been deleted.
- `take_check_block` removes the `[[checks]]` block carrying a given name
  from the preamble; the other `[[checks]]` blocks, their `[[checks.*]`
  sub-tables and their comments are left untouched.

## 1.1.2 - 31 December 2026

### Interface

- The machine configuration panel explains a refusal: without an API token it
  displayed an empty panel. It now states the reason, for example that the API
  token is missing.
- A response that is not JSON no longer breaks the panel, and the
  "Configuration unavailable" message now has a space before its colon.

## 1.1.1 - 31 December 2026

### Security

- The configuration of a machine (`GET /api/guests/{kind}/{vmid}/config`)
  requires the API token again. Version 1.1.0 had made it free like the other
  reads, while a machine configuration can contain secrets (cloud-init
  password, SSH keys). The interface already sends the token with every
  request: the configuration panel works without any change.

## 1.1.0 - 31 December 2026

A fixes release: 19 files changed, 1119 lines added, 140 removed. It touches
security, application editing, the configuration file, the Proxmox cluster and
the interface.

### Security

- **`/api/icon?url=...` only queries declared applications.** Before, the
  route downloaded the favicon of any address reachable from the server, while
  reads are unauthenticated: the dashboard acted as a relay into the local
  network. Only the origins declared in `proxydash.toml` (`url`, `target`
  or `icon` of an application) are accepted; otherwise
  the route answers with a **400** error.
- **Widget secrets no longer leave the server.** The route
  `GET /api/config/services` strips `header` and `auth` from every widget,
  as it already stripped the password, the Home Assistant token and the
  version API key.
- **An `https://` URL placed before an `http://` URL is now masked.** The
  search only kept the position of `http://` and looked for `https://` when
  `http://` was absent: the query string of an https URL (API key, token)
  could show up in the JSON response.
- **Response bodies are capped at 1 MiB and read under the configured
  timeout** (10 s for the version feeds). New function `read_body_limited`,
  used by the widgets, the HTML version detection and the Atom and text
  feeds. Before, the body was loaded into memory without any limit and could
  hold a supervision round past its timeout.
- **API token comparison is done in constant time**, for `server.api_token`
  as well as for `server.api_tokens`.
- **`GET /api/guests/{kind}/{vmid}/config` becomes an unauthenticated
  read.** Regression fixed in 1.1.1: a guest configuration can hold secrets.

### The restart button could target the wrong machine

`proxmox_guest` no longer accepts a node name: only the guest name (case
insensitive) or its numeric identifier (VMID) designates a guest. Before, a
node name matched the first guest of that node, and the restart button could
target a different machine.

### Icons: the dashboard no longer hangs

- Overall lookup timeout for one application: **6 s**. Home page: 4 s (was
  10 s). Download of one candidate: 3 s. Before, an application that never
  answered kept the request open for the sum of every attempt (over 100 s);
  the browser's six connections per host were then all busy and the
  Incidents, Report and Manage views stayed empty.
- One lookup per application: concurrent requests for the same application
  wait for the one already running.
- A failure is remembered for **30 minutes**, and the 404 is cached by the
  browser for the same period, instead of being retried on every page load. A
  success clears the remembered failure.
- The icon cache is capped at **16 MiB**, on top of the 512 entry limit: the
  oldest icons are dropped until the cache is back under the limit (512 icons
  of 256 KiB would have meant 128 MiB).

### Editing an application no longer wipes its settings

- `PUT /api/config/services/{name}` merges the request with the existing
  application: **an absent field is kept, a field sent as `null` is
  cleared**. Before, the form sent `widgets: []`, `tags: []`,
  `auth: null`, `version_path: null`, `version_header: null` and
  `update_path: null`: the widgets, the tags, the Home Assistant token, the
  Proxmox host and the probe settings of the edited application were erased
  from the file.
- The form now sends only the fields it displays, and the application list is
  reloaded after every save: editing the same application twice in a row no
  longer cancels the first edit.
- A `name` sent in the request **renames** the application, replacing the
  block of the old name, instead of creating a second one. An empty name does
  not rename anything.
- An invalid field is refused with a **400** error instead of writing a
  broken file.

### Configuration file

- Values are now escaped (newline, tabulation, control characters). Before, a
  newline inside a value broke the file and the application then started in
  demo mode, with no tile at all.
- The file is validated before being written: an unreadable TOML no longer
  reaches the disk.
- The permissions of the original file are kept (0600 in production): the
  temporary file, created with the default umask (0644 often), used to
  replace the original inode.
- The comments of the replaced block are kept, including commented-out
  settings.
- A name containing an escaped quote is read back correctly: before, the
  edit added a second block instead of replacing the first one.
- Writing the `[proxmox]` section no longer deletes the commented section
  that follows it, nor its documentation.
- The MCP server (`POST /mcp`) uses the same rename: changing the name of
  an application no longer creates a second tile.

### Proxmox cluster

- **Node count**: read from the `type = "cluster"` entry (the `nodes`
  field), otherwise only the `type = "node"` entries are counted. Before,
  every entry was counted: a two-node cluster was displayed as three nodes.
- **Quorum**: read (`quorate`, or `quorum` on older versions) instead of
  staying empty.
- **Session ticket cached for 1 h** instead of being requested on every call
  (the account password was sent to the cluster on every request). It is
  renewed once when the cluster refuses it (401/403); without that renewal, a
  revoked ticket showed an authentication error everywhere until it expired.
- **Guest list cached**: 30 s for the monitor, 5 s for the guest watcher.
  Before, the cluster was queried every three seconds for the same
  information.

### Probes, state and notifications

- An ignored probe (timeout not elapsed) no longer erases the measured
  state: an application that is down with its probe disabled used to fall
  back to "no monitoring" while its incident stayed open.
- A slow supervision round no longer triggers a burst of rounds: missed ticks
  are skipped.
- On configuration reload:
  - the availability history (heatmap and monthly report) is kept;
  - widget values are restored by label instead of by position: a removed or
    moved widget used to display another widget's value;
  - the cached version is forgotten when its source changes
    (`version_url`, `version_path`, `version_header`, `url`, `target`),
    otherwise the old version stayed displayed for up to an hour;
  - the backend is no longer built twice.
- The 2000 character cap now applies to every notification template (ntfy,
  gotify, generic), not only to the summary.
- Default log level: `info` (was `info,proxydash=debug`). The systemd
  journal no longer fills with one line per icon attempt; `RUST_LOG=debug`
  is still available.

### Interface

- The `icmp` probe type is offered again in the form: it was missing, and
  saving an application probed with ICMP disabled its probe.
- The refresh selector offers "Server", the value defined in
  `proxydash.toml`.
- The polling is rescheduled even when the first load fails: before, the
  dashboard stayed empty until a manual page reload.
- A read error on the incidents or on a node's journal is displayed instead
  of an empty state, which could be read as "no outage".
- An open drawer can no longer be overwritten by the response of another
  drawer opened in between.
- The Escape key no longer closes the drawer hidden behind the command
  palette.
- The theme button follows the theme actually applied in auto mode, and
  toggling starts from the displayed theme.
- Sidebar widened to 272 px, counter column to 34 px: long labels
  ("Manage applications") only had 104 px and were truncated.
- On mobile, the dense list keeps the availability column instead of hiding
  the five numeric columns.

### Tests

93 tests in 1.0.7, 102 in 1.1.0: patch merge, negative icon cache, cache
byte cap, https URL masking, cluster node count and quorum.

### Known limitation

A `[[checks]]` block edited from the interface becomes a `[[services]]`
block: the original check stays in the file and the tile exists twice.
Fixed in 1.1.3.

### Files changed

| File | Added | Removed |
| --- | --- | --- |
| `src/api.rs` | 233 | 35 |
| `src/icon.rs` | 156 | 3 |
| `src/configedit.rs` | 146 | 8 |
| `src/services.rs` | 89 | 8 |
| `src/proxmox/client.rs` | 76 | 27 |
| `static/app.js` | 66 | 24 |
| `src/proxmox/types.rs` | 65 | 6 |
| `src/state.rs` | 63 | 4 |
| `src/version.rs` | 33 | 3 |
| `static/app.css` | 8 | 3 |
| `src/notify.rs` | 7 | 7 |
| `src/mcp.rs` | 5 | 1 |
| `src/main.rs` | 4 | 2 |
| `static/index.html` | 3 | 1 |
| `README.md` | 14 | 6 |
| `CHANGELOG.md` | 76 | 0 |
| `ci/notes/v1.1.0.md` | 73 | 0 |
| `Cargo.toml`, `Cargo.lock` | 2 | 2 |

## 1.0.7 - 19 December 2026

### Security

- Several keys are accepted for the writes: `server.api_token` keeps its
  role as the historical token, and the new `server.api_tokens` list adds
  extra keys. Every user has their own key, to keep in a password manager
  and to revoke without touching the others.
- The `protected` indicator of the API and the start-up warning account for
  both sources: the dashboard is considered open only when no key is
  configured.

## 1.0.6 - 19 December 2026

### Interface

- The top-left corner of the tile gets a real badge, a coloured disc: green
  when the application is up to date, orange when a more recent version is
  published. The **Up to date** label leaves that corner: it took the place
  of the application name.
- Only an update is signalled in the tile title, with `↑ UPDATE`. The
  **Up to date** label stays in the list view and in the details panel, which
  now displays an **Update** line.

### Fixes

- Nextcloud no longer displays its version twice: the version badge of the
  title and the **Version** widget said the same thing. A widget named
  **Version** is now hidden as soon as the tile already displays the
  version.

## 1.0.5 - 19 December 2026

### Interface

- The update badge leaves the title row and sits in the top-left corner of
  the tile. Outside the text flow, it can no longer overflow, truncate the
  application name or cover the icon.
- A strip is reserved at the top of the tiles: the icons stay aligned with
  each other, whether the tile carries a badge or not.
- The badge keeps its text and its tooltip: `Up to date` when the
  application is up to date, `↑ UPDATE` when a more recent version exists.

## 1.0.4 - 19 December 2026

### Sidebar

- An **Updates** category automatically groups the applications for which a
  more recent version is published. Its count follows the detected updates,
  the badge turns orange as soon as there is one.
- The sidebar is reordered: the applications, the updates, the cluster, the
  favourites, the incidents, the problems, the report, the management, then
  the categories. Proxmox VE is no longer pushed to the bottom of the list.

### Versions

- The green badge now displays **Up to date** when the application is up to
  date with its published version.
- The Vaultwarden version is read from its public endpoint, which announces
  the server version.
- The Proxmox VE version is read on the node: the cluster API does not
  publish it on a page readable without authentication.

## 1.0.3 - 19 December 2026

### Fixes

- The cluster volumes are sized again. The cluster resources list the
  storages but without their size: it is read on each node, where the API
  returns the total, the used space, the free space and the usage ratio.
- The latest published version is read from the web redirect of the GitHub
  releases, and not from its API: the API rate limits unauthenticated
  requests and answered 403, which removed the update badge of every
  application. The Atom feed is the fallback, the API the last resort.
- A green badge now signals an up-to-date application, in addition to the
  orange update badge. The version tooltip states the installed version and
  the latest published version.
- The Proxmox VE version is read on the node when the cluster API does not
  give it.

### Tools

- A single configuration line is enough for the applications whose API is
  protected: `version_header = "X-Api-Key: ..."`. The family-specific
  probe is then sent with the key.

## 1.0.2 - 19 December 2026

### Fix

- `/cluster/status` is read in both shapes returned by Proxmox: one entry
  per node on recent versions, a single object on older ones. The direct
  deserialization of the array failed, and the Proxmox VE view of the
  dashboard reported an impossible connection while the connection was
  established.
- The cluster name and the node count feed the interface again: the cluster,
  its nodes and its machines are displayed once more.
- Two tests cover the two shapes of the response.
- The "Configure Proxmox" banner stayed visible while the connection was
  established: the `.card` rule that sets `display` won over the browser's
  `hidden` attribute. A `[hidden]` rule now takes priority.

## 1.0.1 - 19 December 2026

### Connecting to Proxmox VE

- The dashboard is now connected to a real Proxmox VE cluster: cluster,
  nodes, virtual machines and containers, start and stop in one click.
- A dedicated service account (`proxydash@pve`) is created with the
  `PVEAuditor` and `PVEVMAdmin` roles. `PVEAuditor` is mandatory: it
  carries the `Sys.Audit` permission required by `/cluster/status`.
- A single role was not enough: `PVEVMAdmin` alone returned a 403 error on
  the cluster read.

### Fixes

- The boolean fields of the Proxmox API are now read whether they are sent
  as `true`/`false` or as `0`/`1`. Containers and storages were
  rejected when read.
- The cluster state is read in both shapes returned by Proxmox: one entry
  per node on recent versions, a single object on older ones. The cluster
  name and the node count are no longer empty.
- A node name is rebuilt when the API does not provide it.
- The node list is a list of names, as the interface expects.

### Tools

- `ci/proxmox-setup.sh` prepares and connects the cluster in one command:
  it creates the service account, grants the roles, creates the token, then
  tests and saves the connection. The password is asked invisibly.
- `ci/proxmox-connect.sh` connects a token that already exists.

## 1.0.0 - 19 December 2026

First stable release of Proxydash. The dashboard is complete, the data is no
longer lost, and the service stops when it is asked to.

### Dashboard

- One tile per self-hosted application: icon, state, version, latency,
  availability, widgets, incidents, and restart from the tile.
- Left sidebar without a visible scrollbar, vertical scrolling only, state
  dots and counters aligned in columns.
- Favourites come above the application management.
- Search, filters by state, category and tag, command palette,
  drag and drop to reorder the tiles as you want.
- Views: applications, Proxmox, incidents, report, management, private status
  page and TV mode (kiosk).
- Automatic light or dark theme, accents, density, high contrast, and an
  interface designed for mobile.

### Monitoring

- HTTP, TCP, DNS and ICMP probes, with history, availability ratio and
  availability grid per service.
- Version of each application detected on its own when it exposes it, with
  the update badge when a more recent version is published.
- Timestamped and durable incidents, heatmap over 7 days and over 24 hours.
- Monthly availability report, exportable to CSV.
- Webhook alerts (ntfy, Slack, Discord, Gotify), morning summary and a quiet
  window that still lets outages through.
- Proxmox VE view: nodes, machines, containers, start and stop in one click.
  The dashboard stays complete even without a configured cluster.

### Steering by an AI

- Built-in MCP server on POST /mcp: 13 tools and one resource per
  application. An AI can inventory, add, edit, remove and reorder the
  applications, read the incidents and the availability, and drive the
  Proxmox cluster.

### Security and reliability

- Every write goes through a single checkpoint: without a valid token, they
  are refused with an HTTP 401 status code.
- Secrets never leave the server: the application list is stripped of its
  passwords, tokens and API keys.
- TLS certificates are verified by default, case by case with
  `verify_tls = false`.
- The configuration file is written atomically and serially, its comments are
  kept, and it stays clean after every edit.
- The service stops cleanly, and its shutdown is bounded to eight seconds: an
  open stream connection can no longer block it.
- Offline applications are no longer counted as outages, and the monthly
  report no longer mixes in the incidents of other months.

## 0.8.1 - 19 December 2026

### Fixes

- Every request that modifies the state now goes through a single checkpoint:
  it is refused with an HTTP **401** status code when the token is missing or
  wrong. The connection to the Proxmox cluster answered 200 with an error
  message in the body, which made it indistinguishable from a success for
  the browser and for scripts.
- The refusal is decided before the body of the request is parsed: the
  returned status no longer depends on the shape of the JSON sent.
- The dashboard now stops when it is asked to stop. An open SSE stream
  connection blocked the clean shutdown: under systemd or Docker, the stop
  ended with a kill signal.
- The shutdown is bounded to eight seconds, and the SSE stream closes on its
  own after ten minutes.
- The application manifest is now served: the browser no longer reports a
  missing resource in its console.
- The configuration file no longer gains blank lines on every edit: the
  cleanup removed 166 blank lines accumulated in the lab's file, without
  touching a single useful line.
- The Home Assistant version is read from the instance configuration when a
  long-lived access token is provided.

### Documentation

- The size and memory figures of the README updated from real measurements:
  3.4 MiB binary, about 10 MiB of RAM in service with 28 monitored
  applications.
- Complete HTTP API reference, with the 401 rule.

## 0.8.0 - 19 December 2026

### Additions

- Left sidebar redone: no visible scrollbar any more, vertical scrolling
  only, state dots and counters aligned in columns.
- Favourites come above "Manage applications" in the navigation.
- The Proxmox VE view stays always visible, even when no cluster is
  configured, with a configuration panel and the three commands to run on the
  node.
- Proxmox connection from the interface: test the connection, save the token
  or the credentials, and apply immediately without a restart.
- Two Proxmox authentication modes: API token and session ticket with
  username and password.
- Automatic version detection for the applications: family-specific probes,
  HTML page analysis when the API is protected, and comparison with the
  latest published version for the update badge.
- Dashboard memory shown at the bottom of the sidebar.
- CSV export and availability grid computed by the server.

### MCP server

- The dashboard exposes a built-in MCP server on POST /mcp: an AI can
  inventory the applications, add them, edit them, remove them, reorder them,
  consult the incidents and the availability, and drive the Proxmox cluster.
  13 tools and one resource per application.

### Security

- Every write (configuration, Proxmox actions, MCP server) requires the API
  token when a token is configured.
- The application list returned by the API no longer exposes the secrets:
  authentication password, Home Assistant token and API key.
- A token provided by the environment is no longer lost on a configuration
  reload.
- TLS certificates are verified by default. An application with a
  self-signed certificate declares itself with `verify_tls = false`.
- The configuration file writes are serialized and atomic: two simultaneous
  edits no longer overwrite each other.

### Fixes

- Versions preceding a "v" prefix, like "v0.29.8", are detected.
- The XML declaration of a document is no longer mistaken for the product
  version, which fixes the version displayed for Plex.
- The applications of the Arr family accept an API key in the header of the
  version request.
- The used memory is no longer duplicated on every API call.
- A probe without a target no longer stays in permanent failure, and 2xx
  responses are no longer counted as outages.
- A disabled probe is no longer counted as an outage.
- An outage of an unmonitored application is now detected.
- API keys are no longer copied into error messages.
- The monthly report no longer counts the incidents of other months, and an
  application without a measurement no longer displays 100 % but a dash.
- An icon read is capped: a huge page can no longer blow up the memory.
- Probes no longer follow redirects to an arbitrary address.
- The ping correctly interprets the decimal comma, the units and the
  responses below a millisecond, and no longer blocks the loop.
- The version detection no longer crashes on a text containing accents.
- The notification quiet window crosses the night correctly.
- The ntfy webhook keeps its topic when the URL does not end with "/".
- The detail drawer and the modals handle the focus, the Escape key and the
  background scroll lock.
- The keyboard shortcuts no longer trigger during a text input.
- A click on a tile no longer opens the application twice.
- The data injected into the page can no longer execute a script.
- "javascript:" URLs are refused, and the colour of a category is validated
  before being injected.
- The dashboard is no longer rebuilt entirely on every poll.

## 0.7.0 - 18 December 2026

### Additions

- Dashy importer: the dashboard replaces Dashy with the same configuration.
- Per-application notifications, morning summary and monthly report.
- Kiosk mode for television, private status page and day/night theme.
- Restart of a machine from the tile of its application.

## 0.6.0 - December 2026

### Additions

- First public release: tiles, probes, widgets, history and Proxmox VE
  monitoring.
