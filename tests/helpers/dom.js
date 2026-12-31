'use strict';

/* Harnais des tests DOM.
 *
 * jsdom construit une vraie page : le HTML de static/index.html, puis
 * lib.js et app.js executes comme dans le navigateur. Le serveur est simule
 * (fetch remplace par des reponses preparees) et les minuteries sont
 * enregistrees : un test declenche le sondage quand il le veut, sans
 * attendre les dix secondes du serveur.
 *
 * jsdom est une dependance de developpement : elle n'entre ni dans le
 * binaire Rust, ni dans les fichiers servis au navigateur.
 */

const fs = require('node:fs');
const path = require('node:path');
const { JSDOM, VirtualConsole } = require('jsdom');

const racine = path.join(__dirname, '..', '..');

/* ---------------- donnees fictives ---------------- */

function service(overrides) {
  return Object.assign(
    {
      name: 'Nextcloud',
      group: 'Stockage',
      description: 'Fichiers et agenda',
      icon: '☁️',
      url: 'https://nextcloud.lan',
      status: 'up',
      latency_ms: 42,
      uptime_pct: 99.9,
      last_check: '2026-12-31T17:00:00+00:00',
      tags: ['fichiers'],
      version: '35.0.4',
      version_latest: null,
      version_source: null,
      update_available: null,
      widgets: [{ label: 'Fichiers', value: '12' }],
      history: [1, 1, 0.9, 1],
      message: null,
      guest: null,
      ha_entities: null,
      ha_problems: null,
      consecutive_failures: 0,
      ok_count: 100,
      total_count: 100,
    },
    overrides || {},
  );
}

function vueParDefaut() {
  return {
    alerts: [],
    categories: [{ name: 'Stockage', icon: '☁️', color: '#22d3ee' }],
    cluster: { name: 'infra', nodes: 1, quorum: 1, version: '9.3.1' },
    groups: [{ name: 'Stockage', count: 1 }, { name: 'Media', count: 1 }],
    guests: [
      {
        vmid: 101,
        name: 'LXC-Archivage',
        kind: 'lxc',
        node: 'noeud-a',
        status: 'running',
        cpu: 0.1,
        mem: 100,
        maxmem: 200,
        disk: 1,
        maxdisk: 2,
        netin: 1,
        netout: 1,
        uptime: 100,
        tags: '',
        template: false,
        pool: null,
      },
    ],
    metrics: [],
    nodes: [
      {
        node: 'noeud-a',
        status: 'online',
        cores: 4,
        cpu: 0.1,
        maxcpu: 4,
        mem: 1,
        maxmem: 2,
        disk: 1,
        maxdisk: 2,
        loadavg: [0.1, 0.1, 0.1],
        uptime: 1000,
        cpu_model: 'test',
        kversion: 'test',
        pveversion: 'test',
      },
    ],
    server: {
      demo: false,
      endpoint: 'https://pve.lan:8006',
      protected: true,
      proxmox: true,
      proxmox_connected: true,
      proxmox_error: null,
      refresh_seconds: 10,
      rss_bytes: 20234240,
      started_at: '2026-12-31T15:41:30+00:00',
      title: 'Proxydash',
      uptime_seconds: 3889,
      version: '1.4.2',
    },
    services: [
      service(),
      /* Radarr n'a pas d'adresse : c'est le cas qui ouvre le tiroir
         au lieu d'ouvrir un onglet. */
      service({
        name: 'Radarr',
        group: 'Media',
        description: 'Films et series',
        icon: '🎬',
        url: '',
        status: 'down',
        latency_ms: null,
        uptime_pct: 71.2,
        message: 'Sonde echouee',
        tags: [],
        widgets: [],
        history: [1, 0, 0],
      }),
    ],
    storage: [],
    tasks: [],
    totals: {
      containers: 1,
      cpu: 0.1,
      disk: 0.1,
      guests: 1,
      mem: 0.2,
      nodes: 1,
      online: 1,
      running: 1,
      services: 2,
      services_down: 1,
      services_up: 1,
      stopped: 0,
      vms: 0,
    },
  };
}

function configParDefaut() {
  return { writable: true, path: '/etc/proxydash/proxydash.toml' };
}

function servicesParDefaut() {
  return [
    {
      name: 'Nextcloud',
      url: 'https://nextcloud.lan',
      group: 'Stockage',
      icon: '☁️',
      description: 'Fichiers et agenda',
      check: 'http',
      target: 'https://nextcloud.lan',
      interval_seconds: 60,
      version_url: '',
      notify: true,
      tags: ['fichiers'],
    },
  ];
}

/* ---------------- serveur simule ---------------- */

function normaliser(reponse) {
  if (!reponse) return { statut: 200, corps: {}, differe: false };
  return {
    statut: reponse.statut === undefined ? 200 : reponse.statut,
    corps: reponse.corps === undefined ? {} : reponse.corps,
    /* differe : la reponse attend que le test la declenche (une reponse
       tardive, par exemple). */
    differe: reponse.differe === true,
  };
}

/* Une reponse qui ressemble a celle du serveur. */
function fauxReponse(statut, corps) {
  return {
    ok: statut >= 200 && statut < 300,
    status: statut,
    json: () => Promise.resolve(structuredClone(corps)),
    text: () =>
      Promise.resolve(typeof corps === 'string' ? corps : JSON.stringify(corps)),
  };
}

function reponsePour(requete, surcharges) {
  const sur = surcharges && surcharges[requete.chemin];
  if (typeof sur === 'function') return normaliser(sur(requete));
  if (sur) return normaliser(sur);
  if (requete.methode === 'GET') {
    if (requete.chemin === '/api/overview') return { statut: 200, corps: vueParDefaut() };
    if (requete.chemin === '/api/incidents') return { statut: 200, corps: [] };
    if (requete.chemin === '/api/config') return { statut: 200, corps: configParDefaut() };
    if (requete.chemin === '/api/config/services') return { statut: 200, corps: servicesParDefaut() };
    if (requete.chemin === '/api/config/export') {
      return { statut: 200, corps: '[service]\nname = "Nextcloud"\n' };
    }
    if (requete.chemin.indexOf('/heatmap') !== -1) {
      return { statut: 200, corps: { grid: [[1, 0.9, 1], [1, 1, 0]] } };
    }
  }
  return { statut: 200, corps: { ok: true } };
}

/* ---------------- construction de la page ---------------- */

/* L'intervalle de 60 secondes est celui du theme automatique (pose par
   bindEvents) : le sondage du tableau de bord a un autre delai. */
const DELAI_THEME = 60000;

function creerDom(options) {
  const opts = options || {};
  const etat = {
    requetes: [],
    minuteries: [],
    ouvertures: [],
    confirmations: [],
    erreurs: [],
    /* reponses en attente de declenchement par le test */
    enAttente: [],
  };

  const html = fs.readFileSync(path.join(racine, 'static', 'index.html'), 'utf8');
  const virtualConsole = new VirtualConsole();
  virtualConsole.on('jsdomError', (err) => {
    const message = err && err.message ? err.message : String(err);
    /* La navigation d'un lien telecharge n'existe pas dans jsdom : ce n'est
       pas une erreur de l'application. */
    if (message.indexOf('Not implemented: navigation') !== -1) return;
    etat.erreurs.push(message);
  });

  const dom = new JSDOM(html, {
    url: 'http://127.0.0.1:8080/',
    runScripts: 'dangerously',
    pretendToBeVisual: true,
    virtualConsole,
    beforeParse(window) {
      let compteur = 0;
      const inscrire = (fn, delai, type) => {
        const entree = { id: ++compteur, fn, delai, type: type, annule: false };
        etat.minuteries.push(entree);
        return entree;
      };
      window.setTimeout = (fn, delai) => inscrire(fn, delai, 'timeout').id;
      window.setInterval = (fn, delai) => inscrire(fn, delai, 'interval').id;
      const annuler = (id) => {
        const entree = etat.minuteries.find((item) => item.id === id);
        if (entree) entree.annule = true;
      };
      window.clearTimeout = annuler;
      window.clearInterval = annuler;

      window.confirm = (message) => {
        etat.confirmations.push(message);
        return opts.confirm !== false;
      };
      window.open = (url, cible, features) => {
        etat.ouvertures.push({ url: url, cible: cible, features: features });
        return null;
      };
      window.URL.createObjectURL = () => 'blob:proxydash';
      window.URL.revokeObjectURL = () => {};
      window.Element.prototype.scrollIntoView = function () {};

      window.fetch = (url, optionsRequete) => {
        const requete = optionsRequete || {};
        const chemin = String(url).split('?')[0];
        const entree = {
          url: String(url),
          chemin: chemin,
          methode: (requete.method || 'GET').toUpperCase(),
          corps: requete.body === undefined ? null : requete.body,
          entetes: requete.headers || {},
        };
        etat.requetes.push(entree);
        const reponse = reponsePour(entree, opts.reponses);
        if (reponse.differe) {
          return new Promise((resolve) => {
            etat.enAttente.push({
              url: entree.url,
              chemin: entree.chemin,
              corps: reponse.corps,
              resoudre: () => resolve(fauxReponse(reponse.statut, reponse.corps)),
            });
          });
        }
        return Promise.resolve(fauxReponse(reponse.statut, reponse.corps));
      };
    },
  });

  const window = dom.window;
  const document = window.document;

  if (opts.settings) {
    window.localStorage.setItem('proxydash.settings', JSON.stringify(opts.settings));
  }

  /* Les scripts de la page ne sont pas telecharges : on injecte le code
     reel du depot, dans l'ordre du HTML (lib.js puis app.js). */
  for (const fichier of ['lib.js', 'app.js']) {
    const script = document.createElement('script');
    script.textContent = fs.readFileSync(path.join(racine, 'static', fichier), 'utf8');
    document.body.appendChild(script);
  }

  const attendre = async (condition, message, tours) => {
    const limite = tours || 300;
    for (let i = 0; i < limite; i += 1) {
      if (condition()) return;
      await new Promise((resolve) => setImmediate(resolve));
    }
    throw new Error(message || 'condition non satisfaite');
  };

  return {
    dom: dom,
    window: window,
    document: document,
    etat: etat,
    requetes: (chemin) => etat.requetes.filter((requete) => requete.chemin === chemin),
    /* Les intervalles actifs du tableau de bord : ni les minuteries
       one-shot (disparition des messages), ni l intervalle du theme. */
    sondages: () =>
      etat.minuteries.filter(
        (entree) =>
          entree.type === 'interval' && !entree.annule && entree.delai !== DELAI_THEME,
      ),
    attendre: attendre,
    /* laisse passer les promesse en cours */
    tick: () => new Promise((resolve) => setImmediate(resolve)),
    fermer: () => window.close(),
  };
}

/* Un clic reussi donne le focus au bouton, comme dans un navigateur. */
function cliquer(window, element) {
  if (element && typeof element.focus === 'function') element.focus();
  element.dispatchEvent(
    new window.MouseEvent('click', { bubbles: true, cancelable: true, view: window }),
  );
}

function taper(window, element, texte) {
  element.value = texte;
  element.dispatchEvent(new window.Event('input', { bubbles: true }));
}

function frappe(window, element, cle, options) {
  element.dispatchEvent(
    new window.KeyboardEvent(
      'keydown',
      Object.assign({ key: cle, bubbles: true, cancelable: true }, options || {}),
    ),
  );
}

module.exports = {
  creerDom: creerDom,
  cliquer: cliquer,
  taper: taper,
  frappe: frappe,
  vueParDefaut: vueParDefaut,
  servicesParDefaut: servicesParDefaut,
};
