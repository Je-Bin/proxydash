/* Proxydash — fonctions pures de l'interface.
 *
 * Tout ce qui n'a pas besoin du DOM est ici : le fichier peut etre lu par
 * le navigateur et par les tests (node --test) sans dependance.
 */
(function (root, factory) {
  const api = factory();
  if (typeof module !== 'undefined' && module.exports) {
    module.exports = api;
  }
  if (root) {
    root.ProxydashLib = api;
  }
})(typeof globalThis !== 'undefined' ? globalThis : this, function () {
  'use strict';

  const escapeHtml = (value) =>
    String(value === null || value === undefined ? '' : value)
      .replace(/&/g, '&amp;')
      .replace(/</g, '&lt;')
      .replace(/>/g, '&gt;')
      .replace(/"/g, '&quot;')
      .replace(/'/g, '&#39;');

  /* Une URL venue du serveur n'est acceptee que si son schema est http(s) :
     bloque javascript:, data:, vbscript: qui s'executeraient dans la page. */
  const safeUrl = (value, base) => {
    const raw = String(value === null || value === undefined ? '' : value).trim();
    if (!raw) return '';
    const origine =
      base ||
      (typeof window !== 'undefined' && window.location ? window.location.origin : 'http://localhost');
    try {
      const url = new URL(raw, origine);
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
    return date.toLocaleTimeString([], {
      hour: '2-digit',
      minute: '2-digit',
      second: '2-digit',
    });
  };

  const fmtAgo = (epoch, now) => {
    const instant = now === undefined ? Date.now() / 1000 : now;
    const delta = Math.floor(instant - Number(epoch || 0));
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

  const isEmoji = (value) =>
    typeof value === 'string' &&
    value.length > 0 &&
    value.length <= 4 &&
    /[^\u0000-\u007F]/.test(value);

  const monogram = (name) => {
    const letter = String(name || '').match(/[a-z0-9]/i);
    return letter ? letter[0].toUpperCase() : '◆';
  };

  /* Un widget "Version" fait doublon avec la version affichee dans le
     titre de la tuile ou dans le panneau de details. */
  const isVersionWidget = (widget, service) => {
    if (!service || !service.version) return false;
    return String(widget.label || '').trim().toLowerCase() === 'version';
  };

  /* Message d'erreur lisible : un 401 signifie qu'un jeton est configure
     sur le serveur. */
  const errorMessage = (payload, status) => {
    if (status === 401 || status === 403) {
      return 'Jeton API requis : renseignez-le dans Parametres';
    }
    const detail = payload && payload.error ? String(payload.error) : '';
    return detail || 'HTTP ' + status;
  };

  /* Theme reellement applique : en mode auto, la nuit ou le jour. */
  const effectiveThemeOf = (settings, hour) => {
    const theme = settings && settings.theme ? settings.theme : 'dark';
    if (theme !== 'auto') return theme;
    const at = hour === undefined ? new Date().getHours() : hour;
    return at >= 20 || at < 7 ? 'dark' : 'light';
  };

  /* Grille de disponibilite : une ligne par jour, une cellule par heure. */
  const heatCellClass = (ratio) => {
    const value = ratio === null || ratio === undefined ? null : Number(ratio);
    if (value === null || isNaN(value)) return '';
    if (value >= 1) return ' ok';
    if (value > 0.5) return ' partial';
    return ' ko';
  };

  const heatmapGrid = (grid) => {
    const rows = Array.isArray(grid) ? grid : [];
    if (!rows.length) {
      return '<p class="hint">Aucune donnee de disponibilite pour cette periode.</p>';
    }
    const html = rows
      .map((row) => {
        const cells = (Array.isArray(row) ? row : [])
          .map((ratio) => '<span class="heat-cell' + heatCellClass(ratio) + '"></span>')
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
  };

  /* Charge utile envoyee par le formulaire de modification.
   *
   * Seuls les champs que le formulaire affiche sont envoyes : le serveur
   * fusionne la demande avec l'application existante. Envoyer
   * widgets: [], tags: [] ou auth: null effacerait les widgets, les tags et
   * l'authentification de l'application modifiee. */
  const buildServicePayload = (values) => {
    const source = values || {};
    const text = (key) => String(source[key] === null || source[key] === undefined ? '' : source[key]).trim();
    return {
      name: text('name'),
      url: text('url') || null,
      icon: text('icon') || null,
      group: text('group') || 'Applications',
      description: text('description') || null,
      check: source.check === undefined || source.check === null ? '' : String(source.check),
      target: text('target') || null,
      interval_seconds: Number(source.interval_seconds) || 60,
      version_url: text('version_url') || null,
      notify: source.notify !== false && source.notify !== 'false',
    };
  };

  return {
    escapeHtml,
    safeUrl,
    isHttpUrl,
    safeColor,
    toNumber,
    fmtBytes,
    fmtPct,
    fmtDuration,
    fmtClock,
    fmtAgo,
    sparkline,
    gauge,
    meter,
    isEmoji,
    monogram,
    isVersionWidget,
    errorMessage,
    effectiveThemeOf,
    heatCellClass,
    heatmapGrid,
    buildServicePayload,
  };
});
