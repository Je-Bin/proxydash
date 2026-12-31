/* Proxydash — your self hosted services, in one place. */
(() => {
  'use strict';

  const $ = (sel, root = document) => root.querySelector(sel);
  const $$ = (sel, root = document) => Array.from(root.querySelectorAll(sel));

  const SETTINGS_KEY = 'proxydash.settings';
  const ORDER_KEY = 'proxydash.order';
  const TOKEN_KEY = 'proxydash.token';
  const FAV_KEY = 'proxydash.favorites';
  const TILE_ORDER_KEY = 'proxydash.tileorder';

  const ACCENTS = {
    indigo: ['#6366f1', '#22d3ee'],
    emerald: ['#10b981', '#22d3ee'],
    sunset: ['#f97316', '#ec4899'],
    ruby: ['#f43f5e', '#fb923c'],
    royal: ['#8b5cf6', '#38bdf8'],
  };

  const state = {
    data: null,
    settings: { theme: 'dark', accent: 'indigo', density: 'comfortable', notifications: false, refresh: 0, contrast: 'normal' },
    viewMode: 'grid',
    incidents: [],
    incidentsError: '',
    editing: null,
    configWritable: false,
    configPath: '',
    configServices: [],
    filters: { status: 'all', group: 'all', tag: 'all' },
    report: null,
    view: 'apps',
    group: 'all',
    query: '',
    favorites: [],
    tileOrder: [],
    filter: { query: '', status: 'all' },
    palette: { items: [], index: 0 },
    refreshTimer: null,
    pollTimer: null,
    drawerToken: 0,
    lastFocus: null,
    offline: false,
  };

  /* Derniers HTML rendus : on n'ecrit dans le DOM que si le contenu change,
     sinon chaque rafraichissement periodique reconstruit tout le page. */
  let lastNavHtml = '';
  let lastGridHtml = '';
  let lastListHtml = '';

  /* ---------------- helpers ---------------- */

  const escapeHtml = (value) =>
    String(value === null || value === undefined ? '' : value)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;')
      .replace(/'/g, '&#39;');

  /* Une URL venue du serveur n'est acceptee que si son schema est http(s) :
     bloque javascript:, data:, vbscript: qui s'executeraient dans la page. */
  const safeUrl = (value) => {
    const raw = String(value === null || value === undefined ? '' : value).trim();
    if (!raw) return '';
    try {
      const url = new URL(raw, window.location.origin);
      if (url.protocol !== 'http:' && url.protocol !== 'https:') return '';
      return url.href;
    } catch (err) {
      return '';
    }
  };

  const isHttpUrl = (value) => /^https?:\/\//i.test(String(value || '').trim());

  /* Une couleur de categorie est injectee dans un style : on n'accepte
     qu'un jeu de caracteres CSS inoffensif. */
  const safeColor = (value) => {
    const raw = String(value === null || value === undefined ? '' : value).trim();
    return /^[#a-z0-9(),.%\s-]+$/i.test(raw) ? raw : '';
  };

  /* Nombre fourni par le serveur : evite les .toFixed() qui cassent
     quand la valeur est absente, nulle ou textuelle. */
  const toNumber = (value, fallback) => {
    if (value === null || value === undefined || value === '') return fallback;
    const num = Number(value);
    return Number.isFinite(num) ? num : fallback;
  };

  /* Une saisie en cours ne doit jamais declencher un raccourci global. */
  const isTypingTarget = (node) => {
    if (!node) return false;
    const tag = node.tagName;
    return tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || node.isContentEditable === true;
  };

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

  const sparkline = (values, extra) => {
    const data = (values || []).filter((v) => typeof v === 'number');
    if (data.length < 2) {
      return '<svg class="spark ' + (extra || '') + '" viewBox="0 0 100 32" preserveAspectRatio="none"></svg>';
    }
    const min = Math.min.apply(null, data);
    const max = Math.max.apply(null, data);
    const span = max - min;
    const points = data
      .map((value, index) => {
        const x = (index / (data.length - 1)) * 100;
        const y = span === 0 ? 16 : 30 - ((value - min) / span) * 28;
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

  /* ---------------- settings and favorites ---------------- */

  function loadSettings() {
    let stored = {};
    try {
      stored = JSON.parse(localStorage.getItem(SETTINGS_KEY) || '{}') || {};
    } catch (err) {
      stored = {};
    }
    if (!stored || typeof stored !== 'object') stored = {};
    /* Seules des valeurs connues sont conservees : une preference corrompue
       ne doit pas casser le tableau de bord (refresh non numerique, etc.). */
    const themes = ['dark', 'light', 'auto'];
    const densities = ['compact', 'comfortable'];
    const contrasts = ['normal', 'high'];
    state.settings.theme = themes.indexOf(stored.theme) === -1 ? 'dark' : stored.theme;
    state.settings.accent = ACCENTS[stored.accent] ? stored.accent : 'indigo';
    state.settings.density = densities.indexOf(stored.density) === -1 ? 'comfortable' : stored.density;
    state.settings.contrast = contrasts.indexOf(stored.contrast) === -1 ? 'normal' : stored.contrast;
    state.settings.notifications = stored.notifications === true;
    const refresh = toNumber(stored.refresh, 0);
    state.settings.refresh = [5, 10, 30, 60].indexOf(refresh) === -1 ? 0 : refresh;
    try {
      const favorites = JSON.parse(localStorage.getItem(FAV_KEY) || '[]');
      state.favorites = Array.isArray(favorites) ? favorites : [];
    } catch (err) {
      state.favorites = [];
    }
    try {
      const order = JSON.parse(localStorage.getItem(TILE_ORDER_KEY) || '[]');
      state.tileOrder = Array.isArray(order) ? order : [];
    } catch (err) {
      state.tileOrder = [];
    }
    try {
      const mode = localStorage.getItem('proxydash.viewmode');
      state.viewMode = mode === 'list' ? 'list' : 'grid';
    } catch (err) {
      state.viewMode = 'grid';
    }
    applySettings();
  }

  function effectiveTheme() {
    if (state.settings.theme !== 'auto') return state.settings.theme;
    const hour = new Date().getHours();
    return hour >= 20 || hour < 7 ? 'dark' : 'light';
  }

  function applyTheme() {
    document.documentElement.setAttribute('data-theme', effectiveTheme());
    document.body.classList.toggle('contrast', state.settings.contrast === 'high');
    updateThemeButton();
  }

  function applySettings() {
    const root = document.documentElement;
    root.setAttribute('data-theme', effectiveTheme());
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
    applyTheme();
  }

  const SUN_ICON =
    '<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="4.2"></circle><path d="M12 2.4v2.4M12 19.2v2.4M2.4 12h2.4M19.2 12h2.4M5.2 5.2l1.7 1.7M17.1 17.1l1.7 1.7M18.8 5.2l-1.7 1.7M6.9 17.1l-1.7 1.7"></path></svg>';
  const MOON_ICON =
    '<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8Z"></path></svg>';

  function updateThemeButton() {
    const button = $('#theme-btn');
    if (!button) return;
    /* En mode auto, l'icone suit le theme reellement applique : sinon le
       bouton affichait toujours le soleil, meme sur un tableau de bord clair. */
    const dark = effectiveTheme() === 'dark';
    button.innerHTML = dark ? SUN_ICON : MOON_ICON;
    const suffixe = state.settings.theme === 'auto' ? ' (theme auto)' : '';
    button.title = (dark ? 'Passer en theme clair' : 'Passer en theme sombre') + suffixe;
  }

  function syncSettingsUi() {
    const setActive = (selector, value) => {
      const holder = $(selector);
      if (!holder) return;
      $$('button', holder).forEach((button) => {
        button.classList.toggle('active', button.dataset.value === value);
      });
    };
    setActive('#set-theme', state.settings.theme);
    setActive('#set-density', state.settings.density);
    setActive('#set-contrast', state.settings.contrast || 'normal');
    setActive('#set-refresh', String(state.settings.refresh || 0));
    setActive('#set-notifications', state.settings.notifications ? 'on' : 'off');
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

  function toggleFavorite(name) {
    const index = state.favorites.indexOf(name);
    if (index === -1) {
      state.favorites.push(name);
    } else {
      state.favorites.splice(index, 1);
    }
    try {
      localStorage.setItem(FAV_KEY, JSON.stringify(state.favorites));
    } catch (err) {
      /* storage unavailable */
    }
    render();
  }

  /* ---------------- navigation ---------------- */

  function categoryFor(name) {
    const categories = (state.data && state.data.categories) || [];
    return categories.find((category) => category.name === name) || null;
  }

  function navItem(id, icon, label, count, health, color) {
    const active =
      (state.view === 'proxmox' && id === 'proxmox') ||
      (state.view === 'apps' && id === state.group);
    /* data-nav et count proviennent du serveur : ils doivent etre echappes. */
    const badge = count === undefined || count === null ? '' : escapeHtml(String(count));
    const dot = health ? '<span class="dot ' + escapeHtml(health) + '"></span>' : '';
    return (
      '<button class="nav-item' + (active ? ' active' : '') + '" data-nav="' + escapeHtml(String(id)) + '"' +
      ' title="' + escapeHtml(label) + '"' +
      (color ? ' style="--cat:' + safeColor(color) + '"' : '') + '>' +
      '<span class="ico">' + escapeHtml(icon) + '</span>' +
      '<span>' + escapeHtml(label) + '</span>' +
      '<span class="dot-col">' + dot + '</span>' +
      '<span class="count">' + badge + '</span></button>'
    );
  }

  function renderNav() {
    const data = state.data;
    if (!data) return;
    const services = data.services || [];
    const groups = data.groups || [];
    const totals = data.totals || {};

    const items = [];
    const down = services.filter((service) => service.status === 'down').length;
    const updates = services.filter((service) => service.update_available === true).length;
    const openIncidents = (state.incidents || []).filter((incident) => !incident.end).length;

    // Vues principales : les applications, les mises a jour, le cluster, puis
    // le suivi. Le cluster reste visible sans faire defiler le volet.
    items.push(navItem('all', '🗂', 'Toutes les applications', services.length, down ? 'ko' : 'ok'));
    items.push(navItem('updates', '⬆', 'Mises a jour', updates, updates ? 'warn' : 'idle'));
    items.push(
      navItem('proxmox', '🖥', 'Proxmox VE', (totals.online || 0) + '/' + (totals.nodes || 0)),
    );
    items.push(navItem('fav', '★', 'Favoris', state.favorites.length));
    items.push(
      navItem('incidents', '⚑', 'Incidents', (state.incidents || []).length, openIncidents ? 'ko' : 'ok'),
    );
    if (down) items.push(navItem('problems', '⚠', 'Problemes', down, 'ko'));
    items.push(navItem('report', '📈', 'Rapport de disponibilite', services.length));
    items.push(navItem('backups', '💾', 'Sauvegardes', totals.guests || 0));
    if (state.configWritable) {
      items.push(navItem('manage', '⚙', 'Gestion des applications', services.length));
    }
    items.push('<div class="nav-sep">Categories</div>');
    groups.forEach((group) => {
      const groupDown = services.filter(
        (service) => service.group === group.name && service.status === 'down',
      ).length;
      const category = categoryFor(group.name);
      items.push(
        navItem(
          'group:' + group.name,
          category && category.icon ? category.icon : '◆',
          group.name,
          toNumber(group.count, 0),
          groupDown ? 'ko' : 'ok',
          category ? category.color : null,
        ),
      );
    });
    const navHtml = items.join('');
    if (navHtml !== lastNavHtml) {
      lastNavHtml = navHtml;
      $('#nav').innerHTML = navHtml;
    }

    $('#side-services').textContent = totals.services || 0;
    $('#side-up').textContent = totals.services_up || 0;
    $('#side-pve').textContent = (totals.online || 0) + ' / ' + (totals.nodes || 0);
    $('#side-ram').textContent = fmtBytes((data.server || {}).rss_bytes);
    $('#side-version').textContent = 'Proxydash ' + (data.server.version || '');
  }

  /* ---------------- application tiles ---------------- */

  const isEmoji = (value) =>
    typeof value === 'string' && value.length > 0 && value.length <= 4 && /[^\u0000-\u007F]/.test(value);

  const monogram = (name) => {
    const letter = String(name || '').match(/[a-z0-9]/i);
    return letter ? letter[0].toUpperCase() : '◆';
  };

  // Infobulle de la version : version installee et derniere version publiee.
  const versionHint = (service) => {
    if (!service.version) return '';
    const latest = service.version_latest;
    if (!latest || latest === service.version) {
      return ' title="Version ' + escapeHtml(String(service.version)) + '"';
    }
    return (
      ' title="Version ' + escapeHtml(String(service.version)) +
      ' — derniere version ' + escapeHtml(String(latest)) + '"'
    );
  };

  function rebootButton(service) {
    const guest = service.guest;
    if (!guest) return '';
    const label = guest.name || guest.node || 'la machine';
    return (
      '<button type="button" class="act reboot" data-reboot="' + escapeHtml(String(guest.vmid)) +
      '" data-kind="' + escapeHtml(guest.kind || 'qemu') +
      '" data-guest="' + escapeHtml(label) +
      '" title="Redemarrer ' + escapeHtml(label) +
      '" aria-label="Redemarrer ' + escapeHtml(label) + '">⟳</button>'
    );
  }
  /* Un widget "Version" fait doublon avec la version affichee dans le
     titre de la tuile ou dans le panneau de details. */
  function isVersionWidget(widget, service) {
    if (!service || !service.version) return false;
    return String(widget.label || '').trim().toLowerCase() === 'version';
  }

  function renderTile(service) {
    const status = service.status || 'pending';
    const dotClass =
      status === 'up' ? 'ok' : status === 'down' ? 'ko' : status === 'none' ? 'idle' : 'warn';
    /* La version est deja lue dans le titre de la tuile : la repeter parmi
       les widgets afficherait deux fois le meme numero. */
    const widgets = (service.widgets || [])
      .filter((widget) => !isVersionWidget(widget, service))
      .map((widget) => {
        if (widget.error) {
          return '<span class="widget err">' + escapeHtml(widget.label) + ': ' + escapeHtml(widget.error) + '</span>';
        }
        const value =
          widget.value === null || widget.value === undefined ? '—' : escapeHtml(widget.value);
        const unit = widget.unit ? ' ' + escapeHtml(widget.unit) : '';
        /* La courbe du widget montre si la valeur monte dans le temps. */
        const serie = Array.isArray(widget.series) ? widget.series : [];
        const courbe = serie.length >= 2 ? sparkline(serie, 'widget-spark') : '';
        return (
          '<span class="widget"><b>' + value + unit + '</b>' + courbe +
          '<span>' + escapeHtml(widget.label) + '</span></span>'
        );
      })
      .join('');
    const favorite = state.favorites.indexOf(service.name) !== -1;
    const latencyValue = toNumber(service.latency_ms, null);
    const latency = latencyValue === null ? '—' : latencyValue + ' ms';
    const uptimeValue = toNumber(service.uptime_pct, null);
    const uptime = uptimeValue === null ? '—' : uptimeValue.toFixed(1) + ' %';

    const glyph = service.icon || '';
    const explicit = isHttpUrl(glyph);
    const fallback = isEmoji(glyph) ? glyph : monogram(service.name);
    const source = explicit
      ? glyph
      : service.url
        ? '/api/icon?url=' + encodeURIComponent(service.url)
        : '';
    const image = source
      ? '<img class="tile-img" src="' + escapeHtml(source) + '" alt="">'
      : '';
    const version = service.version
      ? '<span class="version"' + versionHint(service) + '>v' + escapeHtml(service.version) + '</span>'
      : '';
    /* La pastille de mise a jour est un disque de couleur pose dans le coin
       haut gauche de la tuile. Elle reste hors du flux du titre : elle ne peut
       ni deborder, ni tronquer le nom de l application. */
    const update = service.update_available === true
      ? '<span class="tile-flag update" title="Mise a jour disponible" aria-label="Mise a jour disponible"></span>'
      : service.update_available === false
        ? '<span class="tile-flag ok" title="Up to date" aria-label="Up to date"></span>'
        : '';
    /* La mention "Up to date" ne vient pas dans le coin : elle prendrait la
       place du nom de l application. Seule une mise a jour est signalee
       dans le titre ; le detail et la liste gardent le libelle complet. */
    const updateMention = service.update_available === true
      ? '<span class="version update">↑ MAJ</span>'
      : '';
    const homeAssistant =
      service.ha_problems === null || service.ha_problems === undefined
        ? ''
        : service.ha_problems > 0
          ? '<span class="version danger">' + service.ha_problems + ' erreurs</span>'
          : '<span class="version ok">' + (service.ha_entities || 0) + ' objets OK</span>';

    return `
      <article class="tile" draggable="true" tabindex="0" role="link" data-name="${escapeHtml(service.name)}" data-url="${escapeHtml(safeUrl(service.url))}" aria-label="${escapeHtml(service.name)}">
        ${update}
        <div class="tile-icon">${image}<span class="tile-glyph">${escapeHtml(fallback)}</span></div>
        <div class="tile-body">
          <div class="tile-title">
            <h3>${escapeHtml(service.name)}</h3>${version}${updateMention}${homeAssistant}
          </div>
          <p>${escapeHtml(service.description || service.group || '')}</p>
        </div>
        <div class="tile-status">
          <span class="dot ${dotClass}"></span>
          <button type="button" class="tile-info" data-info="${escapeHtml(service.name)}" title="Details" aria-label="Details de ${escapeHtml(service.name)}">i</button>
        </div>
        <div class="tile-widgets">${widgets}</div>
        <div class="tile-foot">
          <span>${latency}</span>
          <span>${uptime}</span>
          ${sparkline(service.history || [], 'tile-spark')}
          <button type="button" class="fav-btn ${(favorite ? 'on' : '')}" data-fav="${escapeHtml(service.name)}" title="${favorite ? 'Retirer des favoris' : 'Ajouter aux favoris'}" aria-label="${favorite ? 'Retirer des favoris' : 'Ajouter aux favoris'}">${(favorite ? '★' : '☆')}</button>
          ${rebootButton(service)}
          <span class="tile-open">Ouvrir ↗</span>
        </div>
      </article>
    `;
  }

  function syncFilterOptions(data) {
    const groups = (data.groups || []).map((group) => group.name).filter(Boolean);
    const groupSelect = $('#filter-group');
    if (groupSelect) {
      /* on compare les valeurs : un simple comptage laissait des options
         perimees quand le nombre de categories ne changeait pas. */
      const wanted = ['all'].concat(groups);
      const present = Array.prototype.map.call(groupSelect.options, (option) => option.value);
      const outdated =
        present.length !== wanted.length || present.some((value, index) => value !== wanted[index]);
      if (outdated) {
        const current = state.filters.group;
        groupSelect.innerHTML =
          '<option value="all">Toutes les categories</option>' +
          groups.map((name) => '<option value="' + escapeHtml(name) + '">' + escapeHtml(name) + '</option>').join('');
        state.filters.group = wanted.indexOf(current) === -1 ? 'all' : current;
        groupSelect.value = state.filters.group;
      }
    }
    const tags = Array.from(
      new Set((data.services || []).flatMap((service) => service.tags || [])),
    ).filter(Boolean);
    const tagSelect = $('#filter-tag');
    if (tagSelect) {
      const wanted = ['all'].concat(tags);
      const present = Array.prototype.map.call(tagSelect.options, (option) => option.value);
      const outdated =
        present.length !== wanted.length || present.some((value, index) => value !== wanted[index]);
      if (outdated) {
        const current = state.filters.tag;
        tagSelect.innerHTML =
          '<option value="all">Tous les tags</option>' +
          tags.map((tag) => '<option value="' + escapeHtml(tag) + '">' + escapeHtml(tag) + '</option>').join('');
        state.filters.tag = wanted.indexOf(current) === -1 ? 'all' : current;
        tagSelect.value = state.filters.tag;
      }
    }
  }

  function renderApps() {
    const data = state.data;
    if (!data) return;
    const services = data.services || [];
    const query = state.query.trim().toLowerCase();

    const list = services.filter((service) => {
      if (state.group === 'fav' && state.favorites.indexOf(service.name) === -1) return false;
      if (state.group === 'problems' && service.status !== 'down') return false;
      if (state.group === 'updates' && service.update_available !== true) return false;
      if (state.filters.status === 'up' && service.status !== 'up') return false;
      if (state.filters.status === 'down' && service.status !== 'down') return false;
      if (state.filters.status === 'unstable') {
        const uptime = service.uptime_pct;
        if (uptime === null || uptime === undefined || uptime >= 99.5) return false;
      }
      if (state.filters.group !== 'all' && service.group !== state.filters.group) return false;
      if (state.filters.tag !== 'all') {
        const tags = service.tags || [];
        if (tags.indexOf(state.filters.tag) === -1) return false;
      }
      if (state.group.indexOf('group:') === 0 && service.group !== state.group.slice(6)) return false;
      if (!query) return true;
      const haystack = [service.name, service.description, service.group, (service.tags || []).join(' ')]
        .join(' ')
        .toLowerCase();
      return haystack.indexOf(query) !== -1;
    });

    const order = state.tileOrder;
    list.sort((a, b) => {
      const ia = order.indexOf(a.name);
      const ib = order.indexOf(b.name);
      if (ia === -1 && ib === -1) return 0;
      if (ia === -1) return 1;
      if (ib === -1) return -1;
      return ia - ib;
    });

    const gridMode = state.viewMode !== 'list';
    $('#apps-groups').hidden = !gridMode;
    $('#apps-list').hidden = gridMode;
    $$('#view-mode button').forEach((button) => {
      button.classList.toggle('active', button.dataset.view === state.viewMode);
    });

    if (document.body.classList.contains('status')) {
      const up = list.filter((service) => service.status === 'up').length;
      const down = list.filter((service) => service.status === 'down').length;
      let head = document.querySelector('.status-head');
      if (!head) {
        head = document.createElement('div');
        head.className = 'status-head';
        const view = $('#view-apps');
        if (view) view.insertBefore(head, view.firstChild);
      }
      head.innerHTML =
        '<h2>Statut des services</h2>' +
        '<span class="' + (down ? 'ko' : 'ok') + '">' +
        (down ? down + ' en panne' : up + ' sur ' + list.length + ' disponibles') +
        '</span>' +
        '<span>mis a jour ' + fmtClock(Math.floor(Date.now() / 1000)) + '</span>';
    }

    const holder = $('#apps-groups');
    let gridHtml = '';
    if (!list.length) {
      gridHtml = '<p class="empty">Aucune application ne correspond a ce filtre.</p>';
    } else if (state.group === 'all' || state.group === 'fav' || state.group === 'updates') {
      const byGroup = {};
      list.forEach((service) => {
        const key = service.group || 'Sans categorie';
        if (!byGroup[key]) byGroup[key] = [];
        byGroup[key].push(service);
      });
      gridHtml = Object.keys(byGroup)
        .map(
          (group) => {
            const category = categoryFor(group);
            const icon = category && category.icon ? category.icon : '';
            const color = category && category.color ? safeColor(category.color) : '';
            return (
            '<section class="group"><div class="group-head"' +
            (color ? ' style="--cat:' + color + '"' : '') +
            '><h3>' + (icon ? '<span class="cat-icon">' + escapeHtml(icon) + '</span>' : '') +
            escapeHtml(group) +
            '</h3><div class="rule"></div><span class="view-sub">' + byGroup[group].length +
            '</span></div><div class="tile-grid">' +
            byGroup[group].map(renderTile).join('') + '</div></section>'
            );
          },
        )
        .join('');
    } else {
      gridHtml = '<div class="tile-grid">' + list.map(renderTile).join('') + '</div>';
    }

    /* Le DOM n'est reconstruit que si le contenu a reellement change :
       sinon le focus, le scroll et un glissement en cours sont preserves. */
    if (gridHtml !== lastGridHtml) {
      lastGridHtml = gridHtml;
      holder.innerHTML = gridHtml;
      $$('.tile-img', holder).forEach((image) => {
        image.addEventListener('load', () => {
          image.style.display = 'block';
          const glyph = image.parentElement.querySelector('.tile-glyph');
          if (glyph) glyph.style.display = 'none';
        });
        image.addEventListener('error', () => {
          image.style.display = 'none';
        });
      });
    }

    if (!gridMode) {
      const listHtml = list.length
        ? list
            .map((service) => {
              const dot =
                service.status === 'up' ? 'ok' : service.status === 'down' ? 'ko' : 'warn';
              const version = service.version
                ? '<span class="version"' + versionHint(service) + '>v' + escapeHtml(service.version) + '</span>'
                : '—';
              const update = service.update_available === true
                ? ' <span class="version update">↑ MAJ</span>'
                : service.update_available === false
                  ? ' <span class="version ok">Up to date</span>'
                  : '';
              const latencyValue = toNumber(service.latency_ms, null);
              const uptimeValue = toNumber(service.uptime_pct, null);
              return (
                '<div class="compact-row" data-name="' + escapeHtml(service.name) + '">' +
                '<span class="dot ' + dot + '"></span>' +
                '<span class="name">' + escapeHtml(service.name) +
                '<small>' + escapeHtml(service.group || '') + '</small></span>' +
                '<span class="num">' + escapeHtml(service.description || '') + '</span>' +
                '<span class="num">' + (latencyValue === null ? '—' : latencyValue + ' ms') + '</span>' +
                '<span class="num avail">' + (uptimeValue === null ? '—' : uptimeValue.toFixed(1) + ' %') + '</span>' +
                '<span class="num">' + version + update + '</span>' +
                '<span class="num">' + (service.url ? escapeHtml(service.url.replace(/^https?:\/\//, '')) : '—') + '</span>' +
                '</div>'
              );
            })
            .join('')
        : '<p class="empty">Aucune application ne correspond a ce filtre.</p>';
      if (listHtml !== lastListHtml) {
        lastListHtml = listHtml;
        $('#apps-list').innerHTML = listHtml;
      }
    }

    $('#apps-title').textContent =
      state.group === 'fav'
        ? 'Favoris'
        : state.group === 'updates'
          ? 'Mises a jour'
        : state.group === 'problems'
          ? 'Problemes'
        : state.group.indexOf('group:') === 0
          ? state.group.slice(6)
          : 'Applications';
    $('#apps-sub').textContent =
      list.length + ' / ' + services.length + ' applications · ' +
      (data.totals ? data.totals.services_down || 0 : 0) + ' en panne';
  }

  /* ---------------- proxmox view ---------------- */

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
      ['Uptime tableau', fmtDuration((data.server || {}).uptime_seconds)],
      ['Flux', (data.server || {}).demo ? 'donnees simulees' : 'direct'],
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

  const tone = (ratio) => {
    const value = Number(ratio) || 0;
    if (value >= 0.9) return 'danger';
    if (value >= 0.75) return 'warn';
    return 'ok';
  };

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
          <article class="node" data-node="${escapeHtml(node.node)}">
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
            const statusClass =
              guest.status === 'running' ? 'running' : guest.status === 'stopped' ? 'stopped' : 'unknown';
            const mem = guest.maxmem ? guest.mem / guest.maxmem : 0;
            const disk = guest.maxdisk ? guest.disk / guest.maxdisk : 0;
            const kind = guest.kind === 'lxc' ? 'lxc' : 'qemu';
            const actions = running
              ? '<button type="button" class="act" data-act="shutdown">Eteindre</button>' +
                '<button type="button" class="act" data-act="reboot">Redemarrer</button>' +
                '<button type="button" class="act danger" data-act="stop">Arreter</button>'
              : '<button type="button" class="act primary" data-act="start">Demarrer</button>';
            return `
              <article class="guest ${(running ? '' : 'offline')}" data-vmid="${escapeHtml(String(guest.vmid))}" data-kind="${kind}">
                <div class="guest-head">
                  <span class="type ${kind}">${(kind === 'lxc' ? 'CT' : 'VM')}</span>
                  <div class="guest-id">
                    <h3>${escapeHtml(guest.name || ('invite ' + guest.vmid))}</h3>
                    <small>${kind.toUpperCase()} ${escapeHtml(String(guest.vmid))} · ${escapeHtml(guest.node)} · ${fmtDuration(guest.uptime)}</small>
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
      : '<p class="empty">Aucune machine ne correspond au filtre.</p>';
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
      : '<p class="empty">Aucun stockage signale.</p>';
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
      : '<p class="empty">Aucune tache recente.</p>';
  }

  const PVE_COMMANDS = [
    'pveum user add proxydash@pve',
    'pveum aclmod / -user proxydash@pve -role PVEAuditor,PVEVMAdmin',
    'pveum user token add proxydash@pve proxydash --privsep 0',
  ];

  function renderPveSetup(data) {
    const server = (data && data.server) || {};
    const configured = server.proxmox !== false;
    const connected = configured && server.proxmox_connected !== false;
    const commands = $('#pve-setup-cmds');
    if (commands) {
      commands.innerHTML = configured
        ? ''
        : PVE_COMMANDS.map((cmd) => '<code class="cmd">' + escapeHtml(cmd) + '</code>').join('');
    }
    const intro = $('#pve-setup-intro');
    if (intro) {
      intro.textContent = !configured
        ? "Aucun cluster Proxmox n'est configure. Executez les trois commandes ci-dessous sur le noeud Proxmox, puis collez l'identifiant du jeton et son secret dans la modale Parametres."
        : 'Connexion au cluster impossible: ' + (server.proxmox_error || 'erreur inconnue') +
          ". Verifiez l'endpoint et le jeton dans la modale Parametres.";
    }
    const sub = $('#pve-setup-sub');
    if (sub) sub.textContent = configured ? 'Connexion a verifier' : 'Cluster non configure';
    const setup = $('#pve-setup');
    if (setup) setup.hidden = connected;
    const grid = $('#view-proxmox .grid');
    if (grid) grid.hidden = !connected;
  }

  function renderProxmox(data) {
    renderPveSetup(data);
    const server = data.server || {};
    const connected = server.proxmox !== false && server.proxmox_connected !== false;
    if (!connected) {
      $('#pve-sub').textContent = server.proxmox === false ? 'non configure' : 'connexion impossible';
      return;
    }
    renderCluster(data);
    renderNodes(data);
    renderGuests(data);
    renderStorage(data);
    renderTasks(data);
    const totals = data.totals || {};
    $('#pve-sub').textContent =
      (totals.online || 0) + '/' + (totals.nodes || 0) + ' noeuds · ' +
      (totals.running || 0) + '/' + (totals.guests || 0) + ' machines actives';
  }

  /* ---------------- render ---------------- */

  function render() {
    const data = state.data;
    if (!data) return;
    /* server/cluster peuvent manquer dans une reponse partielle. */
    const server = data.server || {};
    const cluster = data.cluster || {};

    $('#brand-title').textContent = server.title || 'Proxydash';
    $('#cluster-chip').textContent =
      server.proxmox === false
        ? (data.totals ? data.totals.services || 0 : 0) + ' applications'
        : cluster.name || 'cluster';
    $('#demo-chip').hidden = !server.demo;

    renderNav();
    /* les filtres sont synchronises avant le rendu pour rester coherents. */
    syncFilterOptions(data);
    renderApps();
    if (state.view === 'proxmox') {
      renderProxmox(data);
    }
  }

  function switchView(view, group) {
    state.view = view;
    if (group !== undefined) state.group = group;
    $('#view-apps').hidden = view !== 'apps';
    $('#view-proxmox').hidden = view !== 'proxmox';
    $('#view-incidents').hidden = view !== 'incidents';
    $('#view-manage').hidden = view !== 'manage';
    $('#view-report').hidden = view !== 'report';
    $('#view-backups').hidden = view !== 'backups';
    if (view === 'incidents') loadIncidents();
    if (view === 'manage') loadManage();
    if (view === 'report') loadReport();
    if (view === 'backups') loadBackups();
    render();
  }

  /* ---------------- data ---------------- */

  function setLive(kind, label) {
    const live = $('#live');
    if (!live) return;
    live.className = 'live ' + kind;
    const text = $('#live-label');
    if (text) text.textContent = label;
  }

  async function refresh() {
    try {
      const response = await apiFetch('/api/overview', { headers: { Accept: 'application/json' } });
      if (!response.ok) throw new Error(errorMessage({}, response.status));
      const payload = await response.json().catch(() => null);
      if (!payload || typeof payload !== 'object') throw new Error('Reponse invalide du serveur');
      state.data = payload;
      state.offline = false;
      setLive('ok', 'en direct');
      render();
      apiFetch('/api/incidents')
        .then(async (answer) => {
          const incidents = await answer.json().catch(() => []);
          if (!answer.ok) throw new Error(errorMessage(incidents, answer.status));
          state.incidents = Array.isArray(incidents) ? incidents : [];
          state.incidentsError = '';
          renderNav();
          if (state.view === 'incidents') renderIncidents();
        })
        .catch((err) => {
          /* Une erreur de lecture ne doit pas ressembler a une absence
             d'incident : l'etat vide serait lu comme « aucune panne ». */
          state.incidentsError = err.message;
          if (state.view === 'incidents') renderIncidents();
        });
    } catch (err) {
      setLive('ko', 'hors ligne');
      /* un seul toast par coupure, pas un a chaque sondage. */
      if (!state.offline) {
        state.offline = true;
        toast('ko', 'Connexion au serveur perdue', err.message);
      }
    } finally {
      /* Le sondage est reprogramme meme apres un echec : sinon un premier
         chargement rate laissait le tableau de bord vide jusqu'a un
         rechargement manuel de la page. */
      schedulePoll();
    }
  }

  function schedulePoll() {
    if (state.pollTimer) clearInterval(state.pollTimer);
    const seconds =
      state.settings.refresh ||
      (state.data && state.data.server ? state.data.server.refresh_seconds : 10);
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

  /* Toutes les requetes API passent par ici : le jeton de session est
     joint systematiquement (ecritures de configuration, actions Proxmox,
     lecture de la configuration complete d'une machine). */
  const apiFetch = (path, options) => {
    const opts = Object.assign({}, options || {});
    opts.headers = Object.assign({}, authHeaders(), opts.headers || {});
    return fetch(path, opts);
  };

  /* Message lisible : un 401 signifie qu'un jeton est configure sur le serveur. */
  const errorMessage = (payload, status) => {
    if (status === 401 || status === 403) {
      return 'Jeton API requis : renseignez-le dans Parametres';
    }
    const detail = payload && payload.error ? String(payload.error) : '';
    return detail || 'HTTP ' + status;
  };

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
      const response = await apiFetch(
        '/api/guests/' +
          encodeURIComponent(kind) +
          '/' +
          encodeURIComponent(String(vmid)) +
          '/' +
          encodeURIComponent(action),
        { method: 'POST' },
      );
      const payload = await response.json().catch(() => ({}));
      if (!response.ok) throw new Error(errorMessage(payload, response.status));
      toast('ok', 'Action envoyee', (guest ? guest.name : vmid) + ' : ' + label);
      scheduleRefresh(400);
    } catch (err) {
      toast('ko', 'Action refusee', err.message);
    } finally {
      if (button) button.disabled = false;
    }
  }

  /* Un calque ouvert (tiroir, palette, modales) bloque le defilement du fond ;
     a la fermeture le focus revient sur l'element qui l avait ouvert. */
  function syncBodyLock() {
    const open =
      $('#drawer').classList.contains('open') ||
      !$('#palette').hidden ||
      !$('#settings').hidden ||
      !$('#service-form').hidden;
    document.body.classList.toggle('modal-open', open);
  }

  function rememberFocus() {
    const active = document.activeElement;
    if (active && active !== document.body) state.lastFocus = active;
  }

  function restoreFocus() {
    const node = state.lastFocus;
    state.lastFocus = null;
    if (node && node.isConnected && typeof node.focus === 'function') node.focus();
  }

  async function openServiceDrawer(name) {
    const service = ((state.data && state.data.services) || []).find((item) => item.name === name);
    if (!service) return;
    $('#drawer-title').textContent = service.name;
    const statusLabel =
      service.status === 'up' ? 'en ligne' : service.status === 'down' ? 'hors ligne' : service.status;
    const latencyValue = toNumber(service.latency_ms, null);
    const uptimeValue = toNumber(service.uptime_pct, null);
    const rows = [
      ['Groupe', service.group || '—'],
      ['Etat', statusLabel],
      ['Latence', latencyValue === null ? '—' : latencyValue + ' ms'],
      ['Disponibilite', uptimeValue === null ? '—' : uptimeValue.toFixed(1) + ' %'],
      ['Dernier controle', service.last_check ? fmtAgo(service.last_check) : '—'],
      ['Adresse', service.url || '—'],
      ['Sonde', service.status === 'none' ? 'aucune' : service.status],
      ['Tags', (service.tags || []).join(', ') || '—'],
      ['Version', service.version || '—'],
      ['Derniere version', service.version_latest || '—'],
      [
        'Mise a jour',
        service.update_available === true
          ? 'Mise a jour disponible'
          : service.update_available === false
            ? 'Up to date'
            : '—',
      ],
      ['Source', service.version_source || '—'],
    ];
    const widgets = (service.widgets || [])
      .filter((widget) => !isVersionWidget(widget, service))
      .map(
        (widget) =>
          '<div><span>' + escapeHtml(widget.label) + '</span><span>' +
          escapeHtml(widget.value === null || widget.value === undefined ? '—' : widget.value) +
          (Array.isArray(widget.series) && widget.series.length >= 2
            ? sparkline(widget.series, 'widget-spark')
            : '') +
          '</span></div>',
      )
      .join('');
    const message = service.message
      ? '<p class="alert critical">' + escapeHtml(service.message) + '</p>'
      : '';

    $('#drawer-body').innerHTML =
      (service.description ? '<p class="hint">' + escapeHtml(service.description) + '</p>' : '') +
      '<div class="detail-grid">' +
      rows
        .map(
          (row) =>
            '<div><span>' + escapeHtml(row[0]) + '</span><span>' + escapeHtml(row[1]) + '</span></div>',
        )
        .join('') +
      '</div>' +
      (widgets ? '<h4 class="drawer-sub">Donnees en direct</h4><div class="detail-grid">' + widgets + '</div>' : '') +
      '<h4 class="drawer-sub">Disponibilite sur 7 jours</h4><div id="drawer-heat-7d"><p class="hint">Chargement de la disponibilite...</p></div>' +
      '<h4 class="drawer-sub">Disponibilite sur 24 heures</h4><div id="drawer-heat-24h"><p class="hint">Chargement de la disponibilite...</p></div>' +
      '<h4 class="drawer-sub">Disponibilite sur 30 jours</h4><div id="drawer-heat-30d"><button class="btn" id="heat-30d-load" type="button">Charger 30 jours</button></div>' +
      message +
      '<div class="spark-box"><small>Disponibilite</small>' + sparkline(service.history || []) + '</div>';

    rememberFocus();
    $('#drawer').classList.add('open');
    $('#drawer').setAttribute('aria-hidden', 'false');
    $('#scrim').hidden = false;
    syncBodyLock();
    const closeButton = $('#drawer-close');
    if (closeButton) closeButton.focus();

    const token = ++state.drawerToken;
    /* les deux fenetres de disponibilite sont chargees en parallele. */
    const [week, day] = await Promise.all([
      fetchHeatmap(service.name, 168),
      fetchHeatmap(service.name, 24),
    ]);
    if (token !== state.drawerToken) return;
    const weekHolder = $('#drawer-heat-7d');
    if (weekHolder) {
      weekHolder.innerHTML = week === null
        ? '<p class="hint">Disponibilite indisponible.</p>'
        : heatmapGrid(week);
    }
    const dayHolder = $('#drawer-heat-24h');
    if (dayHolder) {
      dayHolder.innerHTML = day === null
        ? '<p class="hint">Disponibilite indisponible.</p>'
        : heatmapGrid(day);
    }
    /* Trente jours : la grille est chargee a la demande, elle est bien
       plus grande que celle de la semaine. */
    const monthHolder = $('#drawer-heat-30d');
    const monthButton = $('#heat-30d-load');
    if (monthHolder && monthButton) {
      monthButton.addEventListener('click', async () => {
        monthButton.disabled = true;
        monthButton.textContent = 'Chargement...';
        const month = await fetchHeatmap(service.name, 24 * 30);
        if (token !== state.drawerToken) return;
        monthHolder.innerHTML =
          month === null
            ? '<p class="hint">Disponibilite indisponible.</p>'
            : heatmapGrid(month);
      });
    }
  }

  async function openGuestDrawer(kind, vmid) {
    const guest = findGuest(kind, vmid);
    if (!guest) return;
    /* Jeton d'annulation : une reponse tardive ne doit pas ecraser le
       contenu d'un autre tiroir ouvert entre-temps. */
    const token = ++state.drawerToken;
    $('#drawer-title').textContent = guest.name || ('Machine ' + vmid);
    $('#drawer-body').innerHTML = '<p class="hint">Chargement de la configuration...</p>';
    rememberFocus();
    $('#drawer').classList.add('open');
    $('#drawer').setAttribute('aria-hidden', 'false');
    $('#scrim').hidden = false;
    syncBodyLock();
    const closeButton = $('#drawer-close');
    if (closeButton) closeButton.focus();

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
      const response = await apiFetch(
        '/api/guests/' + encodeURIComponent(kind) + '/' + encodeURIComponent(String(vmid)) + '/config',
      );
      /* La configuration d'une machine exige le jeton : un refus doit etre
         explique, sinon le panneau reste vide sans rien dire. */
      const payload = await response.json().catch(() => ({}));
      if (!response.ok) throw new Error(errorMessage(payload, response.status));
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
    } catch (err) {
      configHtml = '<p class="hint">Configuration indisponible : ' + escapeHtml(err.message) + '</p>';
    }

    if (token !== state.drawerToken) return;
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
    const token = ++state.drawerToken;
    $('#drawer-title').textContent = 'Noeud ' + name;
    $('#drawer-body').innerHTML = '<p class="hint">Chargement...</p>';
    rememberFocus();
    $('#drawer').classList.add('open');
    $('#drawer').setAttribute('aria-hidden', 'false');
    $('#scrim').hidden = false;
    syncBodyLock();
    const closeButton = $('#drawer-close');
    if (closeButton) closeButton.focus();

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
    let journalError = '';
    try {
      const response = await apiFetch(
        '/api/nodes/' + encodeURIComponent(name) + '/journal?limit=30',
      );
      const payload = await response.json().catch(() => ({}));
      if (!response.ok) throw new Error(errorMessage(payload, response.status));
      logs = payload.entries || [];
    } catch (err) {
      logs = [];
      journalError = err.message;
    }

    /* Une erreur de lecture ne doit pas etre presentee comme un journal vide. */
    const logHtml = journalError
      ? '<p class="hint">Journal indisponible : ' + escapeHtml(journalError) + '</p>'
      : logs.length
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

    if (token !== state.drawerToken) return;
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
    state.drawerToken += 1;
    $('#drawer').classList.remove('open');
    $('#drawer').setAttribute('aria-hidden', 'true');
    $('#scrim').hidden = true;
    syncBodyLock();
    restoreFocus();
  }

  /* ---------------- palette ---------------- */

  function paletteItems(query) {
    const items = [];
    const data = state.data;
    if (!data) return items;
    (data.services || []).forEach((service) => {
      items.push({
        label: service.name,
        hint: [service.group, service.description].filter(Boolean).join(' · '),
        icon: service.icon || '◆',
        type: 'service',
        url: service.url,
      });
    });
    (data.guests || []).forEach((guest) => {
      items.push({
        label: guest.name || 'Machine ' + guest.vmid,
        hint: [guest.kind || 'machine', guest.node, guest.vmid, guest.status]
          .filter((part) => part !== null && part !== undefined && part !== '')
          .join(' · '),
        icon: guest.kind === 'lxc' ? 'CT' : 'VM',
        type: 'guest',
        vmid: guest.vmid,
        gkind: guest.kind,
      });
    });
    (data.nodes || []).forEach((node) => {
      items.push({
        label: node.node,
        hint: 'noeud' + (node.status ? ' · ' + node.status : ''),
        icon: 'ND',
        type: 'node',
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
    rememberFocus();
    $('#palette').hidden = false;
    $('#palette-input').value = '';
    renderPalette('');
    $('#palette-input').focus();
    syncBodyLock();
  }

  function closePalette() {
    $('#palette').hidden = true;
    syncBodyLock();
    restoreFocus();
  }

  function runPaletteItem(item) {
    closePalette();
    if (!item) return;
    if (item.type === 'service') {
      const url = safeUrl(item.url);
      if (url) {
        window.open(url, '_blank', 'noopener');
      } else {
        openServiceDrawer(item.label);
      }
      return;
    }
    if (item.type === 'guest') {
      openGuestDrawer(item.gkind, item.vmid);
      return;
    }
    if (item.type === 'node') {
      openNodeDrawer(item.label);
    }
  }

  /* ---------------- toasts and notifications ---------------- */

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
    if (payload.kind === 'service') {
      title = 'Service ' + payload.status;
      body = payload.name;
    } else if (payload.kind === 'task') {
      title = 'Tache terminee';
      body = payload.task_type + ' sur ' + payload.node;
    } else if (payload.kind === 'guest') {
      title = 'Machine ' + payload.status;
      body = payload.name + ' sur ' + payload.node;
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
      if (payload.kind === 'service') {
        toast(
          payload.status === 'up' ? 'ok' : 'ko',
          'Service ' + payload.status,
          payload.name + (payload.latency_ms ? ' · ' + payload.latency_ms + ' ms' : ''),
        );
        scheduleRefresh(600);
      } else if (payload.kind === 'config') {
        toast('ok', 'Configuration rechargee', payload.services + ' services');
        scheduleRefresh(300);
      } else if (payload.kind === 'task') {
        toast('ok', 'Tache terminee', payload.task_type + ' · ' + payload.node);
        scheduleRefresh(600);
      } else if (payload.kind === 'guest') {
        toast('warn', 'Etat modifie', payload.name + ' → ' + payload.status);
        scheduleRefresh(600);
      }
      notify(payload);
    });
    source.onopen = () => setLive('ok', 'en direct');
    source.onerror = () => setLive('ko', 'reconnexion…');
  }

  /* ---------------- layout order ---------------- */

  function saveOrder() {
    const order = $$('.card', $('#view-proxmox .grid')).map((card) => card.dataset.section);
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
    if (!Array.isArray(order)) order = [];
    const grid = $('#view-proxmox .grid');
    if (!grid) return;
    /* le contenu du localStorage n'est pas fiable : on compare les
       data-section sans construire de selecteur CSS. */
    order.forEach((section) => {
      if (typeof section !== 'string') return;
      const card = Array.prototype.find.call(
        grid.children,
        (child) => child.dataset && child.dataset.section === section,
      );
      if (card) grid.appendChild(card);
    });
  }

  function setupTileDragAndDrop() {
    const grid = $('#apps-groups');
    let dragged = null;

    grid.addEventListener('dragstart', (event) => {
      const tile = event.target.closest('.tile');
      if (!tile) return;
      dragged = tile;
      tile.classList.add('dragging');
      if (event.dataTransfer) {
        event.dataTransfer.effectAllowed = 'move';
        event.dataTransfer.setData('text/plain', tile.dataset.name);
      }
    });

    grid.addEventListener('dragover', (event) => {
      if (!dragged) return;
      event.preventDefault();
      const target = event.target.closest('.tile');
      if (!target || target === dragged) return;
      if (target.parentElement !== dragged.parentElement) return;
      const box = target.getBoundingClientRect();
      /* position d'insertion : colonne si la meme rangee, sinon ligne. */
      const sameRow = event.clientY >= box.top && event.clientY <= box.bottom;
      const before = sameRow
        ? event.clientX < box.left + box.width / 2
        : event.clientY < box.top;
      target.parentElement.insertBefore(dragged, before ? target : target.nextSibling);
    });

    grid.addEventListener('drop', (event) => {
      event.preventDefault();
    });

    grid.addEventListener('dragend', () => {
      if (dragged) dragged.classList.remove('dragging');
      dragged = null;
      state.tileOrder = $$('.tile').map((tile) => tile.dataset.name);
      try {
        localStorage.setItem(TILE_ORDER_KEY, JSON.stringify(state.tileOrder));
      } catch (err) {
        /* storage unavailable */
      }
    });
  }

  function setupDragAndDrop() {
    const grid = $('#view-proxmox .grid');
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
      if (!dragged) return;
      event.preventDefault();
      const target = event.target.closest('.card');
      $$('.card', grid).forEach((card) => card.classList.toggle('drop-target', card === target));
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
    document.addEventListener('click', async (event) => {
      const favButton = event.target.closest('[data-fav]');
      if (favButton) {
        event.stopPropagation();
        toggleFavorite(favButton.dataset.fav);
        return;
      }

      const rebootButton = event.target.closest('[data-reboot]');
      if (rebootButton) {
        event.stopPropagation();
        const guest = rebootButton.dataset.guest || 'ce conteneur';
        if (!window.confirm('Redemarrer ' + guest + ' ?')) return;
        rebootButton.disabled = true;
        try {
          const response = await apiFetch(
            '/api/guests/' +
              encodeURIComponent(rebootButton.dataset.kind) +
              '/' +
              encodeURIComponent(rebootButton.dataset.reboot) +
              '/reboot',
            { method: 'POST' },
          );
          const payload = await response.json().catch(() => ({}));
          if (!response.ok) throw new Error(errorMessage(payload, response.status));
          toast('ok', 'Redemarrage demande', guest);
        } catch (err) {
          toast('ko', 'Redemarrage impossible', err.message);
        } finally {
          rebootButton.disabled = false;
        }
        return;
      }

      const infoButton = event.target.closest('[data-info]');
      if (infoButton) {
        event.stopPropagation();
        openServiceDrawer(infoButton.dataset.info);
        return;
      }

      const navButton = event.target.closest('[data-nav]');
      if (navButton) {
        const id = navButton.dataset.nav;
        if (id === 'proxmox') {
          switchView('proxmox');
        } else if (id === 'incidents') {
          switchView('incidents');
        } else if (id === 'manage') {
          switchView('manage');
        } else if (id === 'report') {
          switchView('report');
        } else if (id === 'backups') {
          switchView('backups');
        } else {
          switchView('apps', id);
        }
        return;
      }

      const tile = event.target.closest('.tile');
      if (tile) {
        const url = safeUrl(tile.dataset.url);
        if (url) {
          window.open(url, '_blank', 'noopener');
        } else {
          openServiceDrawer(tile.dataset.name);
        }
        return;
      }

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
        openGuestDrawer(guestCard.dataset.kind, Number(guestCard.dataset.vmid));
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
      /* Le basculement part du theme affiche : en mode auto, il choisit
         explicitement l'autre theme au lieu d'abandonner le mode auto. */
      state.settings.theme = effectiveTheme() === 'dark' ? 'light' : 'dark';
      applySettings();
    });
    $('#settings-btn').addEventListener('click', () => openSettings(false));
    $('#pve-test').addEventListener('click', testProxmox);
    $('#pve-save').addEventListener('click', saveProxmox);
    $('#pve-configure').addEventListener('click', () => openSettings(true));
    $('#settings-close').addEventListener('click', closeSettings);
    $('#palette-close').addEventListener('click', closePalette);
    $('#palette').addEventListener('click', (event) => {
      if (event.target.id === 'palette') closePalette();
    });
    $('#settings').addEventListener('click', (event) => {
      if (event.target.id === 'settings') closeSettings();
    });

    $('#apps-search').addEventListener('input', (event) => {
      state.query = event.target.value;
      renderApps();
    });

    ['#filter-status', '#filter-group', '#filter-tag'].forEach((selector) => {
      $(selector).addEventListener('change', (event) => {
        const key = selector.replace('#filter-', '');
        state.filters[key] = event.target.value;
        renderApps();
      });
    });
    $('#filter-reset').addEventListener('click', () => {
      state.filters = { status: 'all', group: 'all', tag: 'all' };
      $('#filter-status').value = 'all';
      $('#filter-group').value = 'all';
      $('#filter-tag').value = 'all';
      renderApps();
    });

    $('#view-mode').addEventListener('click', (event) => {
      const button = event.target.closest('button[data-view]');
      if (!button) return;
      state.viewMode = button.dataset.view;
      try {
        localStorage.setItem('proxydash.viewmode', state.viewMode);
      } catch (err) {
        /* storage unavailable */
      }
      renderApps();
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
        /* Sans cela, le gestionnaire du document voyait la palette fermee
           et fermait aussi le tiroir ouvert derriere. */
        event.stopPropagation();
        closePalette();
      }
    });

    $('#set-theme').addEventListener('click', (event) => {
      const button = event.target.closest('button[data-value]');
      if (!button) return;
      state.settings.theme = button.dataset.value;
      applySettings();
    });

    $('#set-refresh').addEventListener('click', (event) => {
      const button = event.target.closest('button[data-value]');
      if (!button) return;
      state.settings.refresh = Number(button.dataset.value);
      applySettings();
      schedulePoll();
    });

    $('#set-contrast').addEventListener('click', (event) => {
      const button = event.target.closest('button[data-value]');
      if (!button) return;
      state.settings.contrast = button.dataset.value;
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

    /* Le jeton est memorise des la frappe : il doit survivre a la fermeture
       de la modale (Echap) puis a un rechargement de la page. */
    const saveToken = () => {
      const field = $('#set-token');
      if (!field) return;
      try {
        sessionStorage.setItem(TOKEN_KEY, field.value || '');
      } catch (err) {
        /* storage unavailable */
      }
    };
    $('#set-token').addEventListener('input', saveToken);
    $('#set-token').addEventListener('change', saveToken);

    document.addEventListener('keydown', (event) => {
      const typing = isTypingTarget(event.target);
      const tile = !typing && event.target.closest && event.target.closest('.tile');
      if (tile && (event.key === 'Enter' || event.key === ' ')) {
        /* un bouton interne (favori, info) garde son propre comportement :
           on n'ouvre pas l'application en double. */
        if (event.target.closest('button')) return;
        event.preventDefault();
        const url = tile.dataset.url;
        if (url) {
          window.open(url, '_blank', 'noopener');
        } else {
          openServiceDrawer(tile.dataset.name);
        }
        return;
      }

      if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === 'k') {
        event.preventDefault();
        openPalette();
        return;
      }
      if (event.key === 'Escape') {
        if (!$('#palette').hidden) closePalette();
        else if (!$('#settings').hidden) closeSettings();
        else if (!$('#service-form').hidden) closeServiceForm();
        else closeDrawer();
        return;
      }
      if (event.key === '/' && !typing) {
        event.preventDefault();
        if (state.view === 'apps') {
          $('#apps-search').focus();
        } else {
          $('#guest-search').focus();
        }
      }
    });

    setupDragAndDrop();
    setupTileDragAndDrop();
    window.setInterval(() => {
      if (state.settings.theme === 'auto') applyTheme();
    }, 60000);
    /* gestion des applications */
    $('#report-month').addEventListener('change', loadReport);
    $('#report-csv').addEventListener('click', exportReportCsv);

    $('#manage-add').addEventListener('click', () => openServiceForm(null));
    $('#manage-export').addEventListener('click', exportConfig);
    $('#manage-import').addEventListener('click', () => $('#manage-import-file').click());
    $('#manage-import-file').addEventListener('change', importConfig);
    $('#manage-list').addEventListener('click', (event) => {
      const edit = event.target.closest('[data-edit]');
      if (edit) {
        const name = edit.dataset.edit;
        const service = (state.configServices || []).find((item) => item.name === name);
        openServiceForm(service || { name: name });
        return;
      }
      const remove = event.target.closest('[data-del]');
      if (remove) deleteService(remove.dataset.del);
    });
    $('#form-close').addEventListener('click', closeServiceForm);
    $('#form-cancel').addEventListener('click', closeServiceForm);
    $('#service-form').addEventListener('click', (event) => {
      if (event.target.id === 'service-form') closeServiceForm();
    });
    $('#form-save').addEventListener('click', saveServiceForm);

    /* raccourcis clavier */
    let pendingKey = null;
    document.addEventListener('keydown', (event) => {
      /* pas de raccourci global pendant une saisie ou sous un calque ouvert. */
      if (isTypingTarget(event.target)) return;
      if (event.metaKey || event.ctrlKey || event.altKey) return;
      if (
        !$('#palette').hidden ||
        !$('#settings').hidden ||
        !$('#service-form').hidden ||
        $('#drawer').classList.contains('open')
      ) {
        return;
      }
      const key = event.key.toLowerCase();

      if (pendingKey === 'g') {
        pendingKey = null;
        if (key === 'a') switchView('apps', 'all');
        else if (key === 'p') switchView('proxmox');
        else if (key === 'i') switchView('incidents');
        else if (key === 'm') switchView('manage');
        return;
      }
      if (key === 'g') {
        pendingKey = 'g';
        window.setTimeout(() => {
          pendingKey = null;
        }, 1200);
        return;
      }
      if (key === 't') {
        /* Le basculement part du theme affiche : en mode auto, il choisit
         explicitement l'autre theme au lieu d'abandonner le mode auto. */
      state.settings.theme = effectiveTheme() === 'dark' ? 'light' : 'dark';
        applySettings();
        return;
      }
      if (key === 'r') {
        refresh();
        return;
      }
      if (key === '?' || (key === '/' && event.shiftKey)) {
        openSettings(false);
        return;
      }
    });
  }

  function highlightPalette() {
    const rows = $$('.palette-row');
    rows.forEach((row, index) => row.classList.toggle('sel', index === state.palette.index));
    const active = rows[state.palette.index];
    if (active && active.scrollIntoView) active.scrollIntoView({ block: 'nearest' });
  }


  /* ---------------- incidents ---------------- */

  async function loadIncidents() {
    try {
      const response = await apiFetch('/api/incidents');
      const incidents = await response.json().catch(() => []);
      if (!response.ok) throw new Error(errorMessage(incidents, response.status));
      state.incidents = Array.isArray(incidents) ? incidents : [];
      state.incidentsError = '';
    } catch (err) {
      state.incidents = [];
      state.incidentsError = err.message;
    }
    renderIncidents();
  }

  function renderIncidents() {
    if (state.incidentsError) {
      $('#incidents-sub').textContent = 'lecture impossible';
      $('#incidents-list').innerHTML =
        '<p class="empty">Impossible de lire les incidents : ' + escapeHtml(state.incidentsError) + '</p>';
      return;
    }
    const list = state.incidents.slice().sort((a, b) => b.start - a.start);
    const open = list.filter((incident) => !incident.end).length;
    const totalDown = list.reduce((sum, incident) => sum + (incident.duration || 0), 0);
    $('#incidents-sub').textContent =
      list.length + ' incident(s)' + (open ? ' · ' + open + ' en cours' : '') + ' · ' + fmtDuration(totalDown) + ' cumule';

    $('#incidents-list').innerHTML = list.length
      ? list
          .map((incident) => {
            const openIncident = !incident.end;
            const duration = incident.duration !== null && incident.duration !== undefined ? incident.duration : Math.floor(Date.now() / 1000) - incident.start;
            return (
              '<div class="incident' + (openIncident ? ' open' : '') + '">' +
              '<span class="bar"></span>' +
              '<div><h4>' + escapeHtml(incident.service) + '</h4>' +
              '<p>' + (openIncident ? 'Hors ligne depuis ' + fmtAgo(incident.start) : 'De ' + fmtAgo(incident.start) + ' a ' + fmtAgo(incident.end) + ' · ' + fmtDuration(duration)) + '</p></div>' +
              '<span class="when"><b>' + fmtDuration(duration) + '</b>' + (openIncident ? 'en cours' : 'resolu') + '</span>' +
              '</div>'
            );
          })
          .join('')
      : '<p class="empty">Aucun incident enregistre. C\'est une bonne nouvelle.</p>';
  }

  /* ---------------- gestion des applications ---------------- */

  async function loadManage() {
    const holder = $('#manage-list');
    try {
      const response = await apiFetch('/api/config/services');
      const services = await response.json().catch(() => []);
      if (!response.ok) throw new Error(errorMessage(services, response.status));
      const rows = Array.isArray(services) ? services : [];
      /* Le formulaire d'edition lit cette liste : elle doit suivre les
         enregistrements, sinon il rouvrait les valeurs d'avant. */
      state.configServices = rows;
      $('#manage-sub').textContent = state.configWritable
        ? state.configPath
        : 'configuration non modifiable (' + (state.configPath || 'sans fichier') + ')';
      holder.innerHTML = rows.length
        ? rows
            .map((service) => {
              const icon = service.icon && isHttpUrl(service.icon) ? '🔗' : service.icon || '◆';
              return (
                '<div class="manage-row" data-name="' + escapeHtml(service.name) + '">' +
                '<span class="icon">' + escapeHtml(icon) + '</span>' +
                '<div><h4>' + escapeHtml(service.name) + '</h4>' +
                '<p>' + escapeHtml(service.group || '') + ' · ' + escapeHtml(service.url || '') + '</p></div>' +
                '<div class="actions">' +
                '<button class="act" data-edit="' + escapeHtml(service.name) + '">Modifier</button>' +
                '<button class="act danger" data-del="' + escapeHtml(service.name) + '">Supprimer</button>' +
                '</div></div>'
              );
            })
            .join('')
        : '<p class="empty">Aucune application configuree.</p>';
    } catch (err) {
      holder.innerHTML = '<p class="empty">Impossible de lire la configuration.</p>';
    }
  }

  function closeServiceForm() {
    $('#service-form').hidden = true;
    /* l'etat du formulaire est reinitialise : pas de modification fantome. */
    state.editing = null;
    syncBodyLock();
    restoreFocus();
  }

  function openServiceForm(service) {
    const editing = service || null;
    $('#form-title').textContent = editing ? 'Modifier ' + editing.name : 'Nouvelle application';
    $('#f-name').value = editing ? editing.name : '';
    $('#f-url').value = editing && editing.url ? editing.url : '';
    $('#f-icon').value = editing && editing.icon ? editing.icon : '';
    $('#f-group').value = editing && editing.group ? editing.group : 'Applications';
    $('#f-description').value = editing && editing.description ? editing.description : '';
    $('#f-check').value = editing && editing.check ? editing.check : 'http';
    $('#f-target').value = editing && editing.target ? editing.target : '';
    $('#f-interval').value = editing && editing.interval_seconds ? editing.interval_seconds : 60;
    $('#f-version-url').value = editing && editing.version_url ? editing.version_url : '';
    $('#f-notify').value = editing && editing.notify === false ? 'false' : 'true';
    state.editing = editing ? editing.name : null;
    rememberFocus();
    $('#service-form').hidden = false;
    syncBodyLock();
    $('#f-name').focus();
  }

  async function saveServiceForm() {
    /* Seuls les champs du formulaire sont envoyes : le serveur fusionne la
       requete avec l'application existante. Envoyer `widgets: []`, `tags: []`
       ou `auth: null` effaçait les widgets, les tags et l'authentification
       de l'application modifiee. Un champ vide est envoye a `null` pour
       rester effacable. */
    const payload = {
      name: $('#f-name').value.trim(),
      url: $('#f-url').value.trim() || null,
      icon: $('#f-icon').value.trim() || null,
      group: $('#f-group').value.trim() || 'Applications',
      description: $('#f-description').value.trim() || null,
      check: $('#f-check').value,
      target: $('#f-target').value.trim() || null,
      interval_seconds: Number($('#f-interval').value) || 60,
      version_url: $('#f-version-url').value.trim() || null,
      notify: $('#f-notify').value !== 'false',
    };
    if (!payload.name) {
      toast('ko', 'Nom manquant', 'Une application a besoin d\'un nom.');
      return;
    }
    const editing = state.editing;
    const url = editing
      ? '/api/config/services/' + encodeURIComponent(editing)
      : '/api/config/services';
    try {
      const response = await apiFetch(url, {
        method: editing ? 'PUT' : 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(payload),
      });
      const result = await response.json().catch(() => ({}));
      if (!response.ok) throw new Error(errorMessage(result, response.status));
      closeServiceForm();
      toast('ok', editing ? 'Application modifiee' : 'Application ajoutee', payload.name);
      await refresh();
      await loadManage();
    } catch (err) {
      toast('ko', 'Echec de l\'enregistrement', err.message);
    }
  }

  async function deleteService(name) {
    if (!window.confirm('Supprimer ' + name + ' de la configuration ?')) return;
    try {
      const response = await apiFetch('/api/config/services/' + encodeURIComponent(name), {
        method: 'DELETE',
      });
      const result = await response.json().catch(() => ({}));
      if (!response.ok) throw new Error(errorMessage(result, response.status));
      toast('ok', 'Application supprimee', name);
      await refresh();
      await loadManage();
    } catch (err) {
      toast('ko', 'Suppression impossible', err.message);
    }
  }

  /* ---------------- export / import de la configuration ---------------- */

  async function exportConfig() {
    try {
      const response = await apiFetch('/api/config/export');
      if (!response.ok) {
        throw new Error(errorMessage(await response.json().catch(() => ({})), response.status));
      }
      const text = await response.text();
      const url = URL.createObjectURL(new Blob([text], { type: 'text/plain' }));
      const link = document.createElement('a');
      link.href = url;
      link.download = 'proxydash.toml';
      document.body.appendChild(link);
      link.click();
      link.remove();
      URL.revokeObjectURL(url);
      toast('ok', 'Configuration exportee', 'proxydash.toml');
    } catch (err) {
      toast('ko', 'Export impossible', err.message);
    }
  }

  async function importConfig(event) {
    const input = event.target;
    const file = input.files && input.files[0];
    if (!file) return;
    const text = await file.text();
    input.value = '';
    const confirme = window.confirm(
      'Remplacer la configuration par ' + file.name + ' ?\n\n' +
        'La version actuelle est conservee dans proxydash.toml.bak.\n' +
        "Si le fichier importe change le jeton d'API, l'interface sera verrouillee jusqu'a ce que le nouveau jeton soit saisi.",
    );
    if (!confirme) return;
    try {
      const response = await apiFetch('/api/config/import', {
        method: 'POST',
        headers: { 'Content-Type': 'text/plain' },
        body: text,
      });
      if (!response.ok) {
        throw new Error(errorMessage(await response.json().catch(() => ({})), response.status));
      }
      toast('ok', 'Configuration importee', file.name);
      await refresh();
      await loadManage();
    } catch (err) {
      toast('ko', 'Import impossible', err.message);
    }
  }

  /* ---------------- sauvegardes ---------------- */

  async function loadBackups() {
    const holder = $('#backups-body');
    if (!holder) return;
    try {
      const response = await apiFetch('/api/backups');
      if (!response.ok) throw new Error('HTTP ' + response.status);
      const payload = await response.json();
      renderBackups(payload);
    } catch (err) {
      $('#backups-sub').textContent = 'lecture impossible';
      holder.innerHTML =
        '<p class="hint">Sauvegardes indisponibles : ' + escapeHtml(err.message) + '</p>';
    }
  }

  function renderBackups(payload) {
    const holder = $('#backups-body');
    const datastores = payload.datastores || [];
    const machines = payload.machines || [];
    const runs = payload.runs || [];
    const pbs = payload.pbs || {};

    /* Les datastores et l'espace qui leur reste. */
    const stockages = datastores
      .map(
        (store) =>
          '<div class="backup-store">' +
          '<div class="backup-store-head"><h4>' + escapeHtml(store.storage) + '</h4>' +
          '<span>' + escapeHtml(store.type || '') + '</span></div>' +
          '<div class="bar"><i style="width:' +
          Math.min(100, Math.round(((store.used || 0) / Math.max(1, store.total || 1)) * 100)) +
          '%"></i></div>' +
          '<p>' + fmtBytes(store.used || 0) + ' utilises sur ' + fmtBytes(store.total || 0) +
          ' · ' + fmtBytes(store.avail || 0) + ' libres</p></div>',
      )
      .join('');

    /* La couverture : une ligne par machine, les plus anciennes d'abord. */
    const couvertures = machines
      .slice()
      .sort((a, b) => (a.last || 0) - (b.last || 0))
      .map((machine) => {
        const age = machine.last ? fmtAgo(machine.last) : 'jamais';
        const cls = !machine.last
          ? ' vide'
          : Date.now() / 1000 - machine.last > 8 * 86400
            ? ' vieux'
            : '';
        return (
          '<div class="backup-row' + cls + '">' +
          '<div><h4>' + escapeHtml(machine.name || 'LXC ' + machine.vmid) + '</h4>' +
          '<p>machine ' + machine.vmid + ' · ' + escapeHtml(machine.kind || '') + '</p></div>' +
          '<div><b>' + age + '</b><p>' + machine.snapshots + ' sauvegarde(s) · ' +
          fmtBytes(machine.size || 0) + '</p></div>' +
          '</div>'
        );
      })
      .join('');

    /* Les dernieres executions. */
    const executions = runs
      .map(
        (run) =>
          '<div class="backup-row' + (run.status === 'OK' ? '' : ' vide') + '">' +
          '<div><h4>' + escapeHtml(run.node || '') + '</h4>' +
          '<p>' + fmtAgo(run.starttime) + ' · ' + (run.duration || 0) + ' s</p></div>' +
          '<div><b>' + escapeHtml(run.status || '') + '</b></div>' +
          '</div>',
      )
      .join('');

    let avertissement = '';
    if (pbs.error) {
      avertissement =
        '<p class="alert critical">Serveur de sauvegardes illisible : ' +
        escapeHtml(pbs.error) +
        '</p>';
    } else if (!pbs.configured) {
      avertissement =
        '<p class="hint">Pour la couverture machine par machine, ajoutez une section ' +
        '<b>[pbs]</b> au fichier de configuration (endpoint, token_id, secret).</p>';
    }

    $('#backups-sub').textContent =
      datastores.length + ' datastore(s) · ' + machines.length + ' machine(s)';

    holder.innerHTML =
      avertissement +
      (stockages ? '<h3 class="drawer-sub">Datastores</h3>' + stockages : '') +
      (couvertures
        ? '<h3 class="drawer-sub">Couverture par machine</h3>' + couvertures
        : '') +
      (executions
        ? '<h3 class="drawer-sub">Dernieres executions</h3>' + executions
        : '');
  }

  /* ---------------- heatmap ---------------- */

  function heatmapGrid(grid) {
    const rows = Array.isArray(grid) ? grid : [];
    if (!rows.length) {
      return '<p class="hint">Aucune donnee de disponibilite pour cette periode.</p>';
    }
    const html = rows
      .map((row) => {
        const cells = (Array.isArray(row) ? row : [])
          .map((ratio) => {
            const value = ratio === null || ratio === undefined ? null : Number(ratio);
            const cls =
              value === null || isNaN(value)
                ? ''
                : value >= 1
                  ? ' ok'
                  : value > 0.5
                    ? ' partial'
                    : ' ko';
            return '<span class="heat-cell' + cls + '"></span>';
          })
          .join('');
        return '<div class="heat-row">' + cells + '</div>';
      })
      .join('');
    return (
      '<div class="heatmap">' + html + '</div>' +
      '<div class="heat-scale">' +
      '<i class="heat-cell ok"></i> disponible' +
      '<i class="heat-cell partial"></i> instable' +
      '<i class="heat-cell ko"></i> indisponible' +
      '<i class="heat-cell"></i> inconnu' +
      '</div>'
    );
  }

  async function fetchHeatmap(name, hours) {
    try {
      const response = await apiFetch(
        '/api/services/' + encodeURIComponent(name) + '/heatmap?hours=' + hours,
      );
      if (!response.ok) throw new Error('HTTP ' + response.status);
      const payload = await response.json();
      return payload && Array.isArray(payload.grid) ? payload.grid : [];
    } catch (err) {
      return null;
    }
  }


  /* ---------------- parametres proxmox ---------------- */

  const pveValue = (selector) => {
    const field = $(selector);
    return field ? String(field.value || '').trim() : '';
  };

  function setPveStatus(kind, message) {
    const status = $('#pve-status');
    if (!status) return;
    status.className = 'hint' + (kind ? ' ' + kind : '');
    status.textContent = message || '';
  }

  function proxmoxPayload() {
    const payload = {
      endpoint: pveValue('#pve-endpoint'),
      verify_tls: Boolean($('#pve-verify-tls') && $('#pve-verify-tls').checked),
    };
    const tokenId = pveValue('#pve-token-id');
    const secret = pveValue('#pve-secret');
    const username = pveValue('#pve-username');
    const password = pveValue('#pve-password');
    if (tokenId) payload.token_id = tokenId;
    if (secret) payload.secret = secret;
    if (username) payload.username = username;
    if (password) payload.password = password;
    return payload;
  }

  async function loadProxmoxStatus() {
    try {
      const response = await apiFetch('/api/proxmox/status');
      const payload = await response.json().catch(() => ({}));
      if (!response.ok) throw new Error(errorMessage(payload, response.status));
      const endpoint = payload.endpoint ? String(payload.endpoint) : '';
      const field = $('#pve-endpoint');
      if (field && endpoint && !field.value) field.value = endpoint;
      if (payload.connected) {
        const cluster = payload.cluster || {};
        const nodes = (cluster.nodes || []).length;
        setPveStatus(
          'ok',
          'Connexion active au cluster ' + (cluster.name || 'Proxmox') + ' (' + nodes + ' noeud(s)).',
        );
      } else if (payload.configured) {
        setPveStatus('ko', payload.error || 'Cluster configure mais injoignable.');
      } else {
        setPveStatus('', 'Aucun cluster Proxmox configure.');
      }
    } catch (err) {
      setPveStatus('ko', 'Statut Proxmox indisponible: ' + err.message);
    }
  }

  async function testProxmox() {
    const button = $('#pve-test');
    if (button) button.disabled = true;
    setPveStatus('', 'Test de connexion en cours...');
    try {
      const response = await apiFetch('/api/proxmox/test', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(proxmoxPayload()),
      });
      const payload = await response.json().catch(() => ({}));
      if (!response.ok) throw new Error(errorMessage(payload, response.status));
      if (payload.ok) {
        const cluster = payload.cluster || {};
        setPveStatus(
          'ok',
          'Connexion reussie: cluster ' + (cluster.name || 'Proxmox') + ', ' +
            (cluster.nodes || []).length + ' noeud(s).',
        );
        toast('ok', 'Connexion Proxmox reussie', cluster.name || 'cluster');
      } else {
        setPveStatus('ko', payload.error || 'Connexion refusee.');
      }
    } catch (err) {
      setPveStatus('ko', err.message);
    } finally {
      if (button) button.disabled = false;
    }
  }

  async function saveProxmox() {
    const button = $('#pve-save');
    if (button) button.disabled = true;
    try {
      const response = await apiFetch('/api/proxmox/connect', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(proxmoxPayload()),
      });
      const payload = await response.json().catch(() => ({}));
      if (!response.ok) throw new Error(errorMessage(payload, response.status));
      if (payload.ok) {
        setPveStatus('ok', 'Configuration Proxmox enregistree.');
        toast('ok', 'Proxmox configure', 'Connexion enregistree dans la configuration.');
        await refresh();
      } else {
        setPveStatus('ko', payload.error || 'Enregistrement impossible.');
        toast('ko', 'Enregistrement impossible', payload.error || 'configuration non modifiable');
      }
    } catch (err) {
      setPveStatus('ko', err.message);
    } finally {
      if (button) button.disabled = false;
    }
  }

  function closeSettings() {
    $('#settings').hidden = true;
    syncBodyLock();
    restoreFocus();
  }

  function openSettings(proxmox) {
    rememberFocus();
    $('#settings').hidden = false;
    syncBodyLock();
    const token = $('#set-token');
    if (token) {
      try {
        token.value = sessionStorage.getItem(TOKEN_KEY) || '';
      } catch (err) {
        token.value = '';
      }
    }
    loadProxmoxStatus();
    if (proxmox) {
      const section = $('#pve-settings');
      if (section && section.scrollIntoView) section.scrollIntoView({ block: 'nearest' });
    }
  }

  /* ---------------- rapport ---------------- */

  function currentMonth() {
    const now = new Date();
    return now.getFullYear() + '-' + String(now.getMonth() + 1).padStart(2, '0');
  }

  async function loadReport() {
    const month = $('#report-month').value || currentMonth();
    try {
      const response = await apiFetch('/api/report?month=' + encodeURIComponent(month));
      const report = await response.json().catch(() => null);
      if (!response.ok || !report) throw new Error(errorMessage(report, response.status));
      state.report = report;
      renderReport();
    } catch (err) {
      state.report = null;
      $('#report-list').innerHTML = '<p class="empty">Rapport indisponible.</p>';
    }
  }

  function renderReport() {
    const report = state.report;
    if (!report) return;
    const rows = report.rows || [];
    const totalDown = rows.reduce((sum, row) => sum + (row.downtime || 0), 0);
    const totalIncidents = rows.reduce((sum, row) => sum + (row.incidents || 0), 0);
    $('#report-sub').textContent =
      report.month + ' · ' + rows.length + ' services · ' + totalIncidents + ' incident(s) · ' + fmtDuration(totalDown) + ' indisponible';

    const sorted = rows.slice().sort((a, b) => toNumber(a.availability, 0) - toNumber(b.availability, 0));
    $('#report-list').innerHTML =
      '<div class="report-row header"><span>Service</span><span class="num">Disponibilite</span><span class="num">Incidents</span><span class="num">Indisponible</span><span class="num">Etat</span></div>' +
      (sorted.length
        ? sorted
            .map((row) => {
              // Une disponibilite inconnue ne doit pas s'afficher 0 % :
              // cela ferait croire a une panne complete.
              const known = row.availability !== null && row.availability !== undefined && row.availability !== '';
              const pct = toNumber(row.availability, 0);
              const cls = pct >= 99.9 ? '' : pct >= 99 ? 'warn' : 'danger';
              const cell = known
                ? '<span class="num bar-cell"><span class="bar ' + cls + '"><i style="width:' + Math.max(2, Math.min(100, pct)) + '%"></i></span><b>' + pct.toFixed(2) + ' %</b></span>'
                : '<span class="num">—</span>';
              return (
                '<div class="report-row">' +
                '<span>' + escapeHtml(row.service) + ' <small>' + escapeHtml(row.group || '') + '</small></span>' +
                cell +
                '<span class="num">' + (row.incidents || 0) + '</span>' +
                '<span class="num">' + fmtDuration(row.downtime || 0) + '</span>' +
                '<span class="num">' + escapeHtml(row.current || '') + '</span>' +
                '</div>'
              );
            })
            .join('')
        : '<p class="empty">Aucune donnee pour ce mois.</p>');
  }

  function exportReportCsv() {
    const field = $('#report-month');
    const month = field && field.value ? field.value : currentMonth();
    window.location.href = '/api/report.csv?month=' + encodeURIComponent(month);
  }

  /* ---------------- boot ---------------- */

  function boot() {
    loadSettings();
    if (window.location.pathname === '/kiosk') {
      document.body.classList.add('kiosk');
      state.group = 'all';
    }
    if (window.location.pathname === '/status') {
      document.body.classList.add('status');
      state.group = 'all';
    }
    const monthInput = $('#report-month');
    if (monthInput && !monthInput.value) monthInput.value = currentMonth();
    apiFetch('/api/config')
      .then((answer) => answer.json())
      .then((config) => {
        state.configWritable = Boolean(config && config.writable);
        state.configPath = (config && config.path) || '';
        renderNav();
      })
      .catch(() => {});
    apiFetch('/api/config/services')
      .then((answer) => answer.json())
      .then((services) => {
        state.configServices = Array.isArray(services) ? services : [];
      })
      .catch(() => {});
    buildSwatches();
    syncSettingsUi();
    updateThemeButton();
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
