/* Proxydash — fast, elegant dashboard for Proxmox VE. */
(() => {
  'use strict';

  const $ = (sel, root = document) => root.querySelector(sel);
  const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));

  const SETTINGS_KEY = 'proxydash.settings';
  const ORDER_KEY = 'proxydash.order';
  const TOKEN_KEY = 'proxydash.token';

  const ACCENTS = {
    indigo: ['#6366f1', '#22d3ee'],
    emerald: ['#10b981', '#22d3ee'],
    sunset: ['#f97316', '#ec4899'],
    ruby: ['#f43f5e', '#fb923c'],
    royal: ['#8b5cf6', '#38bdf8'],
  };

  const state = {
    data: null,
    settings: { theme: 'dark', accent: 'indigo', density: 'comfortable', notifications: false },
    filter: { query: '', status: 'all' },
    failures: 0,
    palette: { open: false, index: 0, items: [] },
    refreshTimer: null,
    pollTimer: null,
  };

  /* ---------------- helpers ---------------- */

  const escapeHtml = (value) =>
    String(value === null || value === undefined ? '' : value)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;');

  const fmtBytes = (bytes) => {
    const value = Number(bytes);
    if (!value || value < 0) return '—';
    const units = ['B', 'KiB', 'MiB', 'GiB', 'TiB', 'PiB'];
    let size = value;
    let unit = 0;
    while (size >= 1024 && unit < units.length - 1) {
      size /= 1024;
      unit += 1;
    }
    const digits = unit === 0 ? 0 : size >= 100 ? 0 : size >= 10 ? 1 : 2;
    return size.toFixed(digits) + ' ' + units[unit];
  };

  const fmtPct = (ratio) => {
    const value = Math.max(0, Math.min(1, Number(ratio) || 0)) * 100;
    return value.toFixed(value >= 10 ? 0 : 1) + ' %';
  };

  const fmtDuration = (seconds) => {
    const total = Math.max(0, Math.floor(Number(seconds) || 0));
    const days = Math.floor(total / 86400);
    const hours = Math.floor((total % 86400) / 3600);
    const minutes = Math.floor((total % 3600) / 60);
    if (days > 0) return days + 'j ' + String(hours).padStart(2, '0') + 'h';
    if (hours > 0) return hours + 'h ' + String(minutes).padStart(2, '0') + 'm';
    return minutes + 'm ' + (total % 60) + 's';
  };

  const fmtClock = (epoch) => {
    const date = new Date(Number(epoch) * 1000);
    return date.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', second: '2-digit' });
  };

  const fmtAgo = (epoch) => {
    const delta = Math.floor(Date.now() / 1000 - Number(epoch || 0));
    if (delta < 60) return 'a l instante';
    if (delta < 3600) return 'il y a ' + Math.floor(delta / 60) + ' min';
    if (delta < 86400) return 'il y a ' + Math.floor(delta / 3600) + ' h';
    return 'il y a ' + Math.floor(delta / 86400) + ' j';
  };

  const tone = (ratio) => {
    const value = Number(ratio) || 0;
    if (value >= 0.9) return 'danger';
    if (value >= 0.75) return 'warn';
    return 'ok';
  };

  const sparkline = (values, extra) => {
    const data = (values || []).filter((v) => typeof v === 'number');
    if (data.length < 2) {
      return '<svg class="spark ' + (extra || '') + '" viewBox="0 0 100 32" preserveAspectRatio="none"></svg>';
    }
    const min = Math.min.apply(null, data);
    const max = Math.max.apply(null, data);
    const span = (max - min) || 1;
    const points = data
      .map((value, index) => {
        const x = (index / (data.length - 1)) * 100;
        const y = 30 - ((value - min) / span) * 28;
        return x.toFixed(2) + ',' + y.toFixed(2);
      })
      .join(' ');
    return (
      '<svg class="spark ' + (extra || '') + '" viewBox="0 0 100 32" preserveAspectRatio="none">' +
      '<polyline points="' + points + '" fill="none" stroke="currentColor" stroke-width="1.8" ' +
      'vector-effect="non-scaling-stroke" stroke-linejoin="round" stroke-linecap="round"/></svg>'
    );
  };

  const gauge = (ratio, label, toneName) => {
    const radius = 26;
    const circumference = 2 * Math.PI * radius;
    const value = Math.max(0, Math.min(1, Number(ratio) || 0));
    const offset = circumference * (1 - value);
    const color =
      toneName === 'danger' ? 'var(--danger)' : toneName === 'warn' ? 'var(--warn)' : 'var(--accent)';
    return `
      <div class="gauge">
        <svg viewBox="0 0 64 64" aria-hidden="true">
          <circle class="gauge-track" cx="32" cy="32" r="${radius}"></circle>
          <circle class="gauge-value" cx="32" cy="32" r="${radius}" stroke="${color}"
            stroke-dasharray="${circumference.toFixed(2)}" stroke-dashoffset="${offset.toFixed(2)}"></circle>
        </svg>
        <div class="gauge-text"><b>${Math.round(value * 100)}%</b><span>${label}</span></div>
      </div>
    `;
  };

  const meter = (label, ratio) => {
    const value = Math.max(0, Math.min(1, Number(ratio) || 0));
    const cls = value >= 0.9 ? 'danger' : value >= 0.75 ? 'warn' : '';
    return (
      '<div class="meter"><label>' + label + '</label>' +
      '<div class="bar ' + cls + '"><i style="width:' + (value * 100).toFixed(1) + '%"></i></div>' +
      '<span class="val">' + fmtPct(value) + '</span></div>'
    );
  };

  /* ---------------- settings ---------------- */

  function loadSettings() {
    let stored = {};
    try {
      stored = JSON.parse(localStorage.getItem(SETTINGS_KEY) || '{}') || {};
    } catch (err) {
      stored = {};
    }
    state.settings = Object.assign(state.settings, stored);
    applySettings();
  }

  function applySettings() {
    const root = document.documentElement;
    root.setAttribute('data-theme', state.settings.theme);
    root.setAttribute('data-accent', state.settings.accent);
    root.setAttribute('data-density', state.settings.density);
    const accent = ACCENTS[state.settings.accent] || ACCENTS.indigo;
    root.style.setProperty('--accent', accent[0]);
    root.style.setProperty('--accent-2', accent[1]);
    try {
      localStorage.setItem(SETTINGS_KEY, JSON.stringify(state.settings));
    } catch (err) {
      /* storage unavailable */
    }
    syncSettingsUi();
  }

  function syncSettingsUi() {
    const themeSeg = $('#set-theme');
    if (themeSeg) {
      $$('button', themeSeg).forEach((button) => {
        button.classList.toggle('active', button.dataset.value === state.settings.theme);
      });
    }
    const densitySeg = $('#set-density');
    if (densitySeg) {
      $$('button', densitySeg).forEach((button) => {
        button.classList.toggle('active', button.dataset.value === state.settings.density);
      });
    }
    const notifSeg = $('#set-notifications');
    if (notifSeg) {
      $$('button', notifSeg).forEach((button) => {
        button.classList.toggle(
          'active',
          (button.dataset.value === 'on') === Boolean(state.settings.notifications),
        );
      });
    }
    const swatches = $('#set-accent');
    if (swatches) {
      $$('.swatch', swatches).forEach((button) => {
        button.classList.toggle('active', button.dataset.value === state.settings.accent);
      });
    }
  }

  function buildSwatches() {
    const holder = $('#set-accent');
    if (!holder) return;
    holder.innerHTML = Object.keys(ACCENTS)
      .map(
        (name) =>
          '<button type="button" class="swatch" data-value="' + name + '" title="' + name +
          '" style="background:linear-gradient(135deg,' + ACCENTS[name][0] + ',' + ACCENTS[name][1] + ')"></button>',
      )
      .join('');
  }

  /* ---------------- rendering ---------------- */

  function render() {
    const data = state.data;
    if (!data) return;

    $('#brand-title').textContent = data.server.title || 'Proxydash';
    $('#cluster-chip').textContent = data.cluster.name || 'standalone';
    $('#demo-chip').hidden = !data.server.demo;

    renderCluster(data);
    renderNodes(data);
    renderGuests(data);
    renderStorage(data);
    renderServices(data);
    renderTasks(data);

    $('#foot-left').textContent =
      'Proxydash ' + data.server.version + ' · ' + (data.server.endpoint || 'local');
    $('#foot-right').textContent = 'Mise a jour ' + fmtClock(Math.floor(Date.now() / 1000));
  }

  function renderCluster(data) {
    const totals = data.totals || {};
    const cluster = data.cluster || {};
    $('#cluster-sub').textContent =
      (cluster.name || 'cluster') + ' · ' + (totals.online || 0) + '/' + (totals.nodes || 0) + ' noeuds';

    $('#cluster-gauges').innerHTML =
      gauge(totals.cpu, 'CPU', tone(totals.cpu)) +
      gauge(totals.mem, 'RAM', tone(totals.mem)) +
      gauge(totals.disk, 'Disque', tone(totals.disk));

    const rows = [
      ['Machines actives', (totals.running || 0) + ' / ' + (totals.guests || 0)],
      ['VM / conteneurs', (totals.vms || 0) + ' / ' + (totals.containers || 0)],
      ['Version PVE', cluster.version ? 'PVE ' + cluster.version : '—'],
      ['Quorum', cluster.quorum === null || cluster.quorum === undefined ? '—' : String(cluster.quorum)],
      ['Uptime tableau', fmtDuration(data.server.uptime_seconds)],
      ['Flux', data.server.demo ? 'donnees simulees' : 'direct'],
    ];
    $('#cluster-kv').innerHTML = rows
      .map(
        (row) =>
          '<div><span>' + escapeHtml(row[0]) + '</span><span>' + escapeHtml(row[1]) + '</span></div>',
      )
      .join('');

    const alerts = data.alerts || [];
    $('#cluster-alerts').innerHTML = alerts
      .map(
        (alert) =>
          '<div class="alert ' + escapeHtml(alert.level) + '"><b>' + escapeHtml(alert.target) +
          '</b><span>' + escapeHtml(alert.message) + '</span></div>',
      )
      .join('');
  }

  function renderNodes(data) {
    const nodes = data.nodes || [];
    const metrics = data.metrics || {};
    $('#nodes-sub').textContent = nodes.length + ' noeud(s)';

    $('#nodes-grid').innerHTML = nodes
      .map((node) => {
        const cpu = node.cpu || 0;
        const mem = node.maxmem ? node.mem / node.maxmem : 0;
        const disk = node.maxdisk ? node.disk / node.maxdisk : 0;
        const history = metrics[node.node] || [];
        const load = (node.loadavg || [])[0] || 0;
        const stateClass = node.status === 'online' ? 'ok' : 'ko';
        return `
          <article class="node" data-node="${node.node}">
            <div class="node-head">
              <span class="dot ${stateClass}"></span>
              <h3>${escapeHtml(node.node)}</h3>
              <span class="spacer"></span>
              <span class="card-sub">${(node.cores || 0)} coeurs</span>
            </div>
            <div class="meters">
              ${meter('CPU', cpu)}${meter('RAM', mem)}${meter('Disque', disk)}
            </div>
            <div class="spark-row">
              <div class="spark-box"><small>CPU</small>${sparkline(history.map((s) => s.cpu))}</div>
              <div class="spark-box alt"><small>RAM</small>${sparkline(history.map((s) => s.mem))}</div>
            </div>
            <div class="node-foot">
              <span>uptime ${fmtDuration(node.uptime)}</span>
              <span>charge ${load}</span>
              <span>${escapeHtml(node.kversion || '')}</span>
            </div>
          </article>
        `;
      })
      .join('');
  }

  function renderGuests(data) {
    const all = data.guests || [];
    const query = state.filter.query.trim().toLowerCase();
    const wanted = state.filter.status;

    const list = all.filter((guest) => {
      if (wanted === 'running' && guest.status !== 'running') return false;
      if (wanted === 'stopped' && guest.status !== 'stopped') return false;
      if (!query) return true;
      const haystack = [guest.name, guest.vmid, guest.node, guest.kind, guest.tags]
        .join(' ')
        .toLowerCase();
      return haystack.indexOf(query) !== -1;
    });

    $('#guests-sub').textContent = list.length + ' / ' + all.length + ' machines';

    $('#guests-grid').innerHTML = list.length
      ? list
          .map((guest) => {
            const running = guest.status === 'running';
            const statusClass = guest.status === 'running' ? 'running' : guest.status === 'stopped' ? 'stopped' : 'unknown';
            const mem = guest.maxmem ? guest.mem / guest.maxmem : 0;
            const disk = guest.maxdisk ? guest.disk / guest.maxdisk : 0;
            const actions = running
              ? '<button class="act" data-act="shutdown">Eteindre</button>' +
                '<button class="act" data-act="reboot">Redemarrer</button>' +
                '<button class="act danger" data-act="stop">Arreter</button>'
              : '<button class="act primary" data-act="start">Demarrer</button>';

            return `
              <article class="guest ${(running ? '' : 'offline')}" data-vmid="${guest.vmid}" data-kind="${guest.kind}">
                <div class="guest-head">
                  <span class="type ${guest.kind}">${(guest.kind === 'lxc' ? 'CT' : 'VM')}</span>
                  <div class="guest-id">
                    <h3>${escapeHtml(guest.name || ('invite ' + guest.vmid))}</h3>
                    <small>${guest.kind.toUpperCase()} ${guest.vmid} · ${escapeHtml(guest.node)} · ${fmtDuration(guest.uptime)}${guest.tags ? " · " + escapeHtml(guest.tags) : ""}</small>
                  </div>
                  <span class="status ${statusClass}">${escapeHtml(guest.status)}</span>
                </div>
                <div class="meters">
                  ${meter('CPU', guest.cpu || 0)}${meter('RAM', mem)}${meter('Disque', disk)}
                </div>
                <div class="guest-actions">${actions}</div>
              </article>
            `;
          })
          .join('')
      : '<p class="palette-empty">Aucune machine ne correspond au filtre.</p>';
  }

  function renderStorage(data) {
    const storage = data.storage || [];
    $('#storage-sub').textContent = storage.length + ' volume(s)';

    $('#storage-list').innerHTML = storage.length
      ? storage
          .map((entry) => {
            const fraction = entry.used_fraction || (entry.total ? entry.used / entry.total : 0);
            const cls = fraction >= 0.9 ? 'danger' : fraction >= 0.75 ? 'warn' : '';
            return `
              <div class="storage">
                <div class="storage-head">
                  <strong>${escapeHtml(entry.storage)}</strong>
                  <span class="tag">${escapeHtml(entry.node)}</span>
                  ${(entry.shared ? '<span class="tag">partage</span>' : '')}
                  <span class="spacer"></span>
                  <span>${fmtPct(fraction)}</span>
                </div>
                <div class="bar ${cls}"><i style="width:${(fraction * 100).toFixed(1)}%"></i></div>
                <small><span>${fmtBytes(entry.used)} utilise</span><span>${fmtBytes(entry.total)} total</span></small>
              </div>
            `;
          })
          .join('')
      : '<p class="palette-empty">Aucun stockage signale.</p>';
  }

  function renderServices(data) {
    const checks = data.checks || [];
    const down = checks.filter((check) => check.status === 'down').length;
    $('#services-sub').textContent = checks.length
      ? checks.length + ' service(s)' + (down ? ' · ' + down + ' en panne' : '')
      : 'aucun service configure';

    $('#services-list').innerHTML = checks.length
      ? checks
          .map((check) => {
            const isDown = check.status === 'down';
            return `
              <div class="svc ${(isDown ? 'down' : '')}">
                <div class="svc-main">
                  <h4><span class="dot ${(isDown ? 'ko' : check.status === 'pending' ? 'warn' : 'ok')}"></span>${escapeHtml(check.name)}</h4>
                  <small>${escapeHtml(check.target || check.kind)}</small>
                </div>
                <div class="svc-side">
                  <span class="latency">${(check.latency_ms === null || check.latency_ms === undefined ? '—' : check.latency_ms + ' ms')}</span>
                  <span class="latency">${(check.uptime_pct === null || check.uptime_pct === undefined ? '—' : check.uptime_pct.toFixed(1) + ' %')}</span>
                  ${sparkline(check.history || [])}
                </div>
              </div>
            `;
          })
          .join('')
      : '<p class="palette-empty">Ajoutez des services dans le fichier de configuration.</p>';
  }

  function renderTasks(data) {
    const tasks = data.tasks || [];
    $('#tasks-sub').textContent = tasks.length + ' tache(s)';

    $('#tasks-list').innerHTML = tasks.length
      ? tasks
          .slice(0, 14)
          .map((task) => {
            const running = task.status === 'running';
            const duration = task.endtime ? task.endtime - task.starttime : 0;
            return `
              <div class="task">
                <span class="kind">${escapeHtml(task.kind)}</span>
                <div>
                  <div>${escapeHtml(task.id || 'system')}</div>
                  <div class="who">${escapeHtml(task.node)} · ${escapeHtml(task.user)}</div>
                </div>
                <span class="when">${(running ? 'en cours' : fmtAgo(task.starttime))} · ${(running ? '—' : fmtDuration(duration))}</span>
              </div>
            `;
          })
          .join('')
      : '<p class="palette-empty">Aucune tache recente.</p>';
  }

  /* ---------------- data ---------------- */

  function setLive(kind, label) {
    const live = $('#live');
    live.className = 'live ' + kind;
    $('#live-label').textContent = label;
  }

  async function refresh() {
    try {
      const response = await fetch('/api/overview', { headers: { Accept: 'application/json' } });
      if (!response.ok) throw new Error('HTTP ' + response.status);
      state.data = await response.json();
      state.failures = 0;
      setLive('ok', 'en direct');
      render();
      schedulePoll();
    } catch (err) {
      state.failures += 1;
      setLive('ko', 'hors ligne');
      if (state.failures === 1) toast('ko', 'Connexion au serveur perdue', err.message);
    }
  }

  function schedulePoll() {
    if (state.pollTimer) clearInterval(state.pollTimer);
    const seconds = state.data && state.data.server ? state.data.server.refresh_seconds : 10;
    state.pollTimer = setInterval(refresh, Math.max(3, seconds) * 1000);
  }

  function scheduleRefresh(delay) {
    if (state.refreshTimer) clearTimeout(state.refreshTimer);
    state.refreshTimer = setTimeout(refresh, delay || 500);
  }

  /* ---------------- actions ---------------- */

  function findGuest(kind, vmid) {
    if (!state.data) return null;
    return (
      (state.data.guests || []).find((guest) => guest.kind === kind && guest.vmid === vmid) || null
    );
  }

  function authHeaders() {
    let token = '';
    try {
      token = sessionStorage.getItem(TOKEN_KEY) || '';
    } catch (err) {
      token = '';
    }
    return token ? { 'X-Api-Token': token } : {};
  }

  const ACTION_LABEL = {
    start: 'demarrer',
    stop: 'arreter',
    shutdown: 'eteindre',
    reboot: 'redemarrer',
  };

  async function runAction(kind, vmid, action, button) {
    const guest = findGuest(kind, vmid);
    const label = ACTION_LABEL[action] || action;
    if (action === 'stop' || action === 'shutdown') {
      const ok = window.confirm(
        'Confirmer ' + label + ' de ' + (guest ? guest.name : 'la machine ' + vmid) + ' ?',
      );
      if (!ok) return;
    }
    if (button) button.disabled = true;
    try {
      const response = await fetch('/api/guests/' + kind + '/' + vmid + '/' + action, {
        method: 'POST',
        headers: authHeaders(),
      });
      const payload = await response.json().catch(() => ({}));
      if (!response.ok) throw new Error(payload.error || 'HTTP ' + response.status);
      toast('ok', 'Action envoyee', (guest ? guest.name : vmid) + ' : ' + label);
      scheduleRefresh(400);
    } catch (err) {
      toast('ko', 'Action refusee', err.message);
    } finally {
      if (button) button.disabled = false;
    }
  }

  async function openDrawer(kind, vmid) {
    const guest = findGuest(kind, vmid);
    if (!guest) return;
    $('#drawer-title').textContent = guest.name || ('Machine ' + vmid);
    $('#drawer-body').innerHTML = '<p class="hint">Chargement de la configuration…</p>';
    $('#drawer').classList.add('open');
    $('#drawer').setAttribute('aria-hidden', 'false');
    $('#scrim').hidden = false;

    const mem = guest.maxmem ? guest.mem / guest.maxmem : 0;
    const cpu = guest.cpu || 0;
    const details = [
      ['Type', guest.kind === 'lxc' ? 'Conteneur LXC' : 'Machine virtuelle QEMU'],
      ['ID', guest.vmid],
      ['Noeud', guest.node],
      ['Etat', guest.status],
      ['CPU', fmtPct(cpu)],
      ['RAM', fmtBytes(guest.mem) + ' / ' + fmtBytes(guest.maxmem)],
      ['Disque', fmtBytes(guest.disk) + ' / ' + fmtBytes(guest.maxdisk)],
      ['Uptime', fmtDuration(guest.uptime)],
      ['Reseau', fmtBytes(guest.netin) + ' in / ' + fmtBytes(guest.netout) + ' out'],
    ];

    let configHtml = '';
    try {
      const response = await fetch('/api/guests/' + kind + '/' + vmid + '/config');
      if (response.ok) {
        const payload = await response.json();
        const config = payload.config || {};
        const rows = Object.keys(config)
          .sort()
          .map(
            (key) =>
              '<tr><td>' + escapeHtml(key) + '</td><td>' +
              escapeHtml(typeof config[key] === 'object' ? JSON.stringify(config[key]) : config[key]) +
              '</td></tr>',
          );
        configHtml = '<table class="config-table">' + rows.join('') + '</table>';
      }
    } catch (err) {
      configHtml = '<p class="hint">Configuration indisponible: ' + escapeHtml(err.message) + '</p>';
    }

    $('#drawer-body').innerHTML =
      '<div class="detail-grid">' +
      details
        .map(
          (row) =>
            '<div><span>' + escapeHtml(row[0]) + '</span><span>' + escapeHtml(row[1]) + '</span></div>',
        )
        .join('') +
      '</div>' +
      '<div class="meters">' + meter('CPU', cpu) + meter('RAM', mem) + '</div>' +
      configHtml;
  }

  async function openNodeDrawer(name) {
    const node = ((state.data && state.data.nodes) || []).find((entry) => entry.node === name);
    if (!node) return;
    $('#drawer-title').textContent = 'Noeud ' + name;
    $('#drawer-body').innerHTML = '<p class="hint">Chargement...</p>';
    $('#drawer').classList.add('open');
    $('#drawer').setAttribute('aria-hidden', 'false');
    $('#scrim').hidden = false;

    const details = [
      ['Etat', node.status],
      ['Charge', (node.loadavg || [])[0] || 0],
      ['Uptime', fmtDuration(node.uptime)],
      ['Noyau', node.kversion || '-'],
      ['Proxmox', node.pveversion || '-'],
      ['Processeur', node.cpu_model || '-'],
      ['Coeurs', node.cores || 0],
    ];

    let logs = [];
    try {
      const response = await fetch('/api/nodes/' + encodeURIComponent(name) + '/journal?limit=30');
      if (response.ok) {
        const payload = await response.json();
        logs = payload.entries || [];
      }
    } catch (err) {
      logs = [];
    }

    const logHtml = logs.length
      ? '<div class="journal">' +
        logs
          .map(
            (entry) =>
              '<div class="journal-row"><span class="tag">' + escapeHtml(entry.tag) +
              '</span><span>' + escapeHtml(entry.msg) + '</span></div>',
          )
          .join('') +
        '</div>'
      : '<p class="hint">Aucun journal disponible pour ce noeud.</p>';

    $('#drawer-body').innerHTML =
      '<div class="detail-grid">' +
      details
        .map(
          (row) =>
            '<div><span>' + escapeHtml(row[0]) + '</span><span>' + escapeHtml(row[1]) + '</span></div>',
        )
        .join('') +
      '</div>' +
      '<h4 class="drawer-sub">Journal systeme</h4>' +
      logHtml;
  }

  function closeDrawer() {
    $('#drawer').classList.remove('open');
    $('#drawer').setAttribute('aria-hidden', 'true');
    $('#scrim').hidden = true;
  }

  /* ---------------- palette ---------------- */

  function paletteItems(query) {
    const items = [];
    const data = state.data;
    if (!data) return items;
    (data.guests || []).forEach((guest) => {
      items.push({
        label: guest.name || 'Machine ' + guest.vmid,
        hint: guest.kind + ' · ' + guest.node + ' · ' + guest.vmid + ' · ' + guest.status,
        icon: guest.kind === 'lxc' ? 'CT' : 'VM',
        type: 'guest',
        vmid: guest.vmid,
        gkind: guest.kind,
      });
    });
    (data.nodes || []).forEach((node) => {
      items.push({
        label: node.node,
        hint: 'noeud · ' + node.status,
        icon: 'ND',
        type: 'node',
      });
    });
    (data.storage || []).forEach((entry) => {
      items.push({
        label: entry.storage,
        hint: 'stockage · ' + entry.node,
        icon: 'ST',
        type: 'storage',
      });
    });
    const needle = query.trim().toLowerCase();
    const filtered = needle
      ? items.filter((item) => (item.label + ' ' + item.hint).toLowerCase().indexOf(needle) !== -1)
      : items;
    return filtered.slice(0, 40);
  }

  function renderPalette(query) {
    state.palette.items = paletteItems(query);
    state.palette.index = 0;
    const holder = $('#palette-results');
    if (!state.palette.items.length) {
      holder.innerHTML = '<p class="palette-empty">Aucun resultat.</p>';
      return;
    }
    holder.innerHTML = state.palette.items
      .map(
        (item, index) =>
          '<div class="palette-row' + (index === 0 ? ' sel' : '') + '" data-index="' + index + '">' +
          '<span class="type">' + escapeHtml(item.icon) + '</span>' +
          '<span>' + escapeHtml(item.label) + '<br><small>' + escapeHtml(item.hint) + '</small></span>' +
          '<small>' + escapeHtml(item.type) + '</small></div>',
      )
      .join('');
  }

  function openPalette() {
    $('#palette').hidden = false;
    $('#palette-input').value = '';
    renderPalette('');
    $('#palette-input').focus();
  }

  function closePalette() {
    $('#palette').hidden = true;
  }

  function runPaletteItem(item) {
    closePalette();
    if (!item) return;
    if (item.type === 'guest') {
      openDrawer(item.gkind, item.vmid);
      return;
    }
    if (item.type === 'node') {
      const node = (state.data.nodes || []).find((entry) => entry.node === item.label);
      if (node) toast('ok', 'Noeud ' + node.node, 'charge ' + ((node.loadavg || [])[0] || 0));
      return;
    }
    toast('ok', 'Stockage ' + item.label, item.hint);
  }

  /* ---------------- toasts + notifications ---------------- */

  function toast(kind, title, message) {
    const element = document.createElement('div');
    element.className = 'toast ' + kind;
    element.innerHTML =
      '<b>' + escapeHtml(title) + '</b><span>' + escapeHtml(message || '') + '</span>';
    $('#toasts').appendChild(element);
    setTimeout(() => {
      element.style.opacity = '0';
      element.style.transform = 'translateY(8px)';
      setTimeout(() => element.remove(), 260);
    }, 4500);
  }

  function notify(payload) {
    if (!state.settings.notifications) return;
    if (!('Notification' in window)) return;
    if (Notification.permission !== 'granted') return;
    let title = 'Proxydash';
    let body = '';
    if (payload.kind === 'task') {
      title = 'Tache terminee';
      body = payload.task_type + ' sur ' + payload.node;
    } else if (payload.kind === 'guest') {
      title = 'Machine ' + payload.status;
      body = payload.name + ' sur ' + payload.node;
    } else if (payload.kind === 'check') {
      title = 'Service ' + payload.status;
      body = payload.name;
    }
    try {
      new Notification(title, { body: body, icon: '/favicon.svg' });
    } catch (err) {
      /* notifications unavailable */
    }
  }

  /* ---------------- live events ---------------- */

  function connectEvents() {
    if (!('EventSource' in window)) return;
    const source = new EventSource('/api/events');
    source.addEventListener('message', (event) => {
      let payload = null;
      try {
        payload = JSON.parse(event.data);
      } catch (err) {
        return;
      }
      if (!payload || !payload.kind) return;
      if (payload.kind === 'task') {
        toast('ok', 'Tache terminee', payload.task_type + ' · ' + payload.node);
        scheduleRefresh(600);
      } else if (payload.kind === 'guest') {
        toast('warn', 'Etat modifie', payload.name + ' → ' + payload.status);
        scheduleRefresh(600);
      } else if (payload.kind === 'check') {
        toast(payload.status === 'up' ? 'ok' : 'ko', 'Service ' + payload.status, payload.name);
      }
      notify(payload);
    });
    source.onopen = () => setLive('ok', 'en direct');
    source.onerror = () => setLive('ko', 'reconnexion…');
  }

  /* ---------------- layout order ---------------- */

  function saveOrder() {
    const order = $$('.card', $('#grid')).map((card) => card.dataset.section);
    try {
      localStorage.setItem(ORDER_KEY, JSON.stringify(order));
    } catch (err) {
      /* storage unavailable */
    }
  }

  function applyOrder() {
    let order = [];
    try {
      order = JSON.parse(localStorage.getItem(ORDER_KEY) || '[]') || [];
    } catch (err) {
      order = [];
    }
    const grid = $('#grid');
    order.forEach((section) => {
      const card = grid.querySelector('[data-section="' + section + '"]');
      if (card) grid.appendChild(card);
    });
  }

  function setupDragAndDrop() {
    const grid = $('#grid');
    let dragged = null;

    grid.addEventListener('dragstart', (event) => {
      const card = event.target.closest('.card');
      if (!card) return;
      dragged = card;
      card.classList.add('dragging');
      if (event.dataTransfer) {
        event.dataTransfer.effectAllowed = 'move';
        event.dataTransfer.setData('text/plain', card.dataset.section);
      }
    });

    grid.addEventListener('dragend', () => {
      if (dragged) dragged.classList.remove('dragging');
      dragged = null;
      saveOrder();
    });

    grid.addEventListener('dragover', (event) => {
      event.preventDefault();
      const target = event.target.closest('.card');
      $$('.card', grid).forEach((card) => card.classList.toggle('drop-target', card === target));
    });

    grid.addEventListener('dragleave', (event) => {
      const target = event.target.closest('.card');
      if (target) target.classList.remove('drop-target');
    });

    grid.addEventListener('drop', (event) => {
      event.preventDefault();
      const target = event.target.closest('.card');
      $$('.card', grid).forEach((card) => card.classList.remove('drop-target'));
      if (!target || !dragged || target === dragged) return;
      const cards = Array.from(grid.children);
      if (cards.indexOf(dragged) < cards.indexOf(target)) {
        target.after(dragged);
      } else {
        target.before(dragged);
      }
      saveOrder();
    });
  }

  /* ---------------- bindings ---------------- */

  function bindEvents() {
    document.addEventListener('click', (event) => {
      const actionButton = event.target.closest('button[data-act]');
      if (actionButton) {
        event.stopPropagation();
        const card = actionButton.closest('[data-vmid]');
        if (card) {
          runAction(card.dataset.kind, Number(card.dataset.vmid), actionButton.dataset.act, actionButton);
        }
        return;
      }

      const nodeCard = event.target.closest('.node');
      if (nodeCard) {
        openNodeDrawer(nodeCard.dataset.node);
        return;
      }

      const guestCard = event.target.closest('.guest');
      if (guestCard) {
        openDrawer(guestCard.dataset.kind, Number(guestCard.dataset.vmid));
        return;
      }

      const paletteRow = event.target.closest('.palette-row');
      if (paletteRow) {
        runPaletteItem(state.palette.items[Number(paletteRow.dataset.index)]);
        return;
      }

      if (event.target.closest('#drawer-close') || event.target.id === 'scrim') {
        closeDrawer();
      }
    });

    $('#search-btn').addEventListener('click', openPalette);
    $('#theme-btn').addEventListener('click', () => {
      state.settings.theme = state.settings.theme === 'dark' ? 'light' : 'dark';
      applySettings();
    });
    $('#settings-btn').addEventListener('click', () => {
      $('#settings').hidden = false;
      const token = $('#set-token');
      if (token) token.value = sessionStorage.getItem(TOKEN_KEY) || '';
    });

    $('#palette-input').addEventListener('input', (event) => renderPalette(event.target.value));
    $('#palette-input').addEventListener('keydown', (event) => {
      if (event.key === 'ArrowDown') {
        event.preventDefault();
        state.palette.index = Math.min(state.palette.index + 1, state.palette.items.length - 1);
        highlightPalette();
      } else if (event.key === 'ArrowUp') {
        event.preventDefault();
        state.palette.index = Math.max(state.palette.index - 1, 0);
        highlightPalette();
      } else if (event.key === 'Enter') {
        event.preventDefault();
        runPaletteItem(state.palette.items[state.palette.index]);
      } else if (event.key === 'Escape') {
        closePalette();
      }
    });

    $('#guest-search').addEventListener('input', (event) => {
      state.filter.query = event.target.value;
      if (state.data) renderGuests(state.data);
    });

    $('#guest-seg').addEventListener('click', (event) => {
      const button = event.target.closest('button[data-status]');
      if (!button) return;
      state.filter.status = button.dataset.status;
      $$('#guest-seg button').forEach((item) => item.classList.toggle('active', item === button));
      if (state.data) renderGuests(state.data);
    });

    $('#set-theme').addEventListener('click', (event) => {
      const button = event.target.closest('button[data-value]');
      if (!button) return;
      state.settings.theme = button.dataset.value;
      applySettings();
    });

    $('#set-density').addEventListener('click', (event) => {
      const button = event.target.closest('button[data-value]');
      if (!button) return;
      state.settings.density = button.dataset.value;
      applySettings();
    });

    $('#set-notifications').addEventListener('click', (event) => {
      const button = event.target.closest('button[data-value]');
      if (!button) return;
      const wanted = button.dataset.value === 'on';
      state.settings.notifications = wanted;
      applySettings();
      if (wanted && 'Notification' in window && Notification.permission === 'default') {
        Notification.requestPermission();
      }
    });

    $('#set-accent').addEventListener('click', (event) => {
      const button = event.target.closest('.swatch');
      if (!button) return;
      state.settings.accent = button.dataset.value;
      applySettings();
    });

    $('#set-token').addEventListener('change', (event) => {
      try {
        sessionStorage.setItem(TOKEN_KEY, event.target.value || '');
      } catch (err) {
        /* storage unavailable */
      }
    });

    document.addEventListener('keydown', (event) => {
      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault();
        openPalette();
        return;
      }
      if (event.key === 'Escape') {
        if (!$('#palette').hidden) closePalette();
        else if (!$('#settings').hidden) $('#settings').hidden = true;
        else closeDrawer();
        return;
      }
      if (event.key === '/' && document.activeElement.tagName !== 'INPUT') {
        event.preventDefault();
        $('#guest-search').focus();
      }
    });

    setupDragAndDrop();
  }

  function highlightPalette() {
    const rows = $$('.palette-row');
    rows.forEach((row, index) => row.classList.toggle('sel', index === state.palette.index));
    const active = rows[state.palette.index];
    if (active && active.scrollIntoView) active.scrollIntoView({ block: 'nearest' });
  }

  /* ---------------- boot ---------------- */

  function boot() {
    loadSettings();
    buildSwatches();
    syncSettingsUi();
    applyOrder();
    bindEvents();
    refresh();
    connectEvents();
  }

  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', boot);
  } else {
    boot();
  }
})();
