/* Tests de l'interface : les fonctions pures.
 *
 * Le runner est celui de node, sans aucune dependance a installer.
 * Les tests de comportement (tests/dom.test.js) utilisent jsdom : c est une
 * dependance de developpement, installee par npm ci.
 *   node --test tests/*.test.js
 */
'use strict';

const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');

const lib = require('../static/lib.js');

const racine = path.join(__dirname, '..');

test('une valeur injectee dans la page est echappee', () => {
  assert.strictEqual(lib.escapeHtml('<script>alert(1)</script>'), '&lt;script&gt;alert(1)&lt;/script&gt;');
  assert.strictEqual(lib.escapeHtml('a & b'), 'a &amp; b');
  assert.strictEqual(lib.escapeHtml('"'), '&quot;');
  assert.strictEqual(lib.escapeHtml("'"), '&#39;');
  assert.strictEqual(lib.escapeHtml(null), '');
  assert.strictEqual(lib.escapeHtml(undefined), '');
  assert.strictEqual(lib.escapeHtml(42), '42');
});

test('seules les adresses http et https sont acceptees', () => {
  assert.strictEqual(lib.safeUrl('javascript:alert(1)'), '');
  assert.strictEqual(lib.safeUrl('data:text/html,<script>'), '');
  assert.strictEqual(lib.safeUrl('vbscript:msgbox'), '');
  assert.strictEqual(lib.safeUrl(''), '');
  assert.strictEqual(lib.safeUrl('http://nas.lan/x'), 'http://nas.lan/x');
  assert.strictEqual(lib.safeUrl('https://nas.lan/x'), 'https://nas.lan/x');
  /* Une adresse relative est resolue sur l'origine du tableau de bord. */
  assert.strictEqual(lib.safeUrl('/api/health', 'http://tableau.lan:8080'), 'http://tableau.lan:8080/api/health');
  assert.strictEqual(lib.isHttpUrl('HTTPS://nas.lan'), true);
  assert.strictEqual(lib.isHttpUrl('nas.lan'), false);
});

test('une couleur de categorie injectee dans un style est refusee', () => {
  assert.strictEqual(lib.safeColor('#f59e0b'), '#f59e0b');
  assert.strictEqual(lib.safeColor('red; background: url(javascript:x)'), '');
  assert.strictEqual(lib.safeColor('}'), '');
});

test('un nombre absent ne casse pas la mise en forme', () => {
  assert.strictEqual(lib.toNumber('12.5', 0), 12.5);
  assert.strictEqual(lib.toNumber(null, 7), 7);
  assert.strictEqual(lib.toNumber('', 7), 7);
  assert.strictEqual(lib.toNumber('beaucoup', 7), 7);
  assert.strictEqual(lib.toNumber(0, 7), 0);
});

test('les tailles et les durees sont lisibles', () => {
  assert.strictEqual(lib.fmtBytes(0), '—');
  assert.strictEqual(lib.fmtBytes(512), '512 B');
  assert.strictEqual(lib.fmtBytes(1024 * 1024 * 3.5), '3.50 MiB');
  assert.strictEqual(lib.fmtBytes(1024 ** 4 * 2), '2.00 TiB');
  assert.strictEqual(lib.fmtDuration(0), '0m 0s');
  assert.strictEqual(lib.fmtDuration(90), '1m 30s');
  assert.strictEqual(lib.fmtDuration(3600 * 3 + 120), '3h 02m');
  assert.strictEqual(lib.fmtDuration(86400 * 2 + 3600 * 5), '2j 05h');
  assert.strictEqual(lib.fmtAgo(1000, 1030), 'a l instante');
  assert.strictEqual(lib.fmtAgo(1000, 1000 + 600), 'il y a 10 min');
  assert.strictEqual(lib.fmtAgo(1000, 1000 + 7200), 'il y a 2 h');
  assert.strictEqual(lib.fmtAgo(1000, 1000 + 86400 * 3), 'il y a 3 j');
});

test('la courbe reste plate quand la serie ne bouge pas', () => {
  const vide = lib.sparkline([]);
  assert.ok(vide.includes('<svg class="spark'));
  assert.ok(!vide.includes('polyline'));
  const plat = lib.sparkline([5, 5, 5]);
  assert.ok(plat.includes('polyline'));
  /* Une serie plate est tracee au milieu de la hauteur. */
  assert.ok(plat.includes('0.00,16.00'));
  assert.ok(plat.includes('100.00,16.00'));
  const monte = lib.sparkline([0, 10]);
  assert.ok(monte.includes('0.00,30.00'));
  assert.ok(monte.includes('100.00,2.00'));
});

test('les valeurs hors serie ne sont pas tracees', () => {
  const html = lib.sparkline([1, null, 'x', 3]);
  assert.ok(html.includes('polyline'));
  /* Deux points seulement : les valeurs invalides sont retirees. */
  const points = html.match(/points="([^"]+)"/)[1].split(' ');
  assert.strictEqual(points.length, 2);
});

test('la heatmap classe les cellules par disponibilite', () => {
  assert.strictEqual(lib.heatCellClass(1), ' ok');
  assert.strictEqual(lib.heatCellClass(0.9), ' partial');
  assert.strictEqual(lib.heatCellClass(0.5), ' ko');
  assert.strictEqual(lib.heatCellClass(0), ' ko');
  assert.strictEqual(lib.heatCellClass(null), '');
  assert.strictEqual(lib.heatCellClass(undefined), '');
  assert.strictEqual(lib.heatCellClass('beaucoup'), '');
});

test('la heatmap dessine une ligne par jour', () => {
  const html = lib.heatmapGrid([
    [1, 0.9, 0],
    [null, 1, 1],
  ]);
  assert.strictEqual((html.match(/heat-row/g) || []).length, 2);
  /* Les cellules de la grille, pas celles de la legende. */
  assert.strictEqual((html.match(/<span class="heat-cell ok">/g) || []).length, 3);
  assert.strictEqual((html.match(/<span class="heat-cell partial">/g) || []).length, 1);
  assert.strictEqual((html.match(/<span class="heat-cell ko">/g) || []).length, 1);
  assert.strictEqual((html.match(/<span class="heat-cell">/g) || []).length, 1);
  /* Une grille vide le dit. */
  assert.ok(lib.heatmapGrid([]).includes('Aucune donnee'));
  assert.ok(lib.heatmapGrid(null).includes('Aucune donnee'));
});

test('un refus du serveur est explique', () => {
  assert.ok(lib.errorMessage({}, 401).includes('Jeton API'));
  assert.ok(lib.errorMessage({}, 403).includes('Jeton API'));
  assert.strictEqual(lib.errorMessage({ error: 'boom' }, 500), 'boom');
  assert.strictEqual(lib.errorMessage({}, 500), 'HTTP 500');
});

test('le theme auto suit l heure', () => {
  assert.strictEqual(lib.effectiveThemeOf({ theme: 'dark' }, 12), 'dark');
  assert.strictEqual(lib.effectiveThemeOf({ theme: 'light' }, 22), 'light');
  assert.strictEqual(lib.effectiveThemeOf({ theme: 'auto' }, 12), 'light');
  assert.strictEqual(lib.effectiveThemeOf({ theme: 'auto' }, 23), 'dark');
  assert.strictEqual(lib.effectiveThemeOf({ theme: 'auto' }, 3), 'dark');
  assert.strictEqual(lib.effectiveThemeOf({ theme: 'auto' }, 7), 'light');
});

test('le widget de version ne fait pas doublon', () => {
  assert.strictEqual(lib.isVersionWidget({ label: 'Version' }, { version: 'v3.5.2' }), true);
  assert.strictEqual(lib.isVersionWidget({ label: ' version ' }, { version: 'v3.5.2' }), true);
  assert.strictEqual(lib.isVersionWidget({ label: 'Version' }, {}), false);
  assert.strictEqual(lib.isVersionWidget({ label: 'Messages' }, { version: 'v3.5.2' }), false);
});

test('le formulaire n envoie que les champs qu il affiche', () => {
  const payload = lib.buildServicePayload({
    name: '  Sonarr  ',
    url: ' http://sonarr.lan ',
    icon: '',
    group: '',
    description: ' series ',
    check: 'http',
    target: 'http://sonarr.lan',
    interval_seconds: '90',
    version_url: '',
    notify: 'true',
    /* Ces champs-la ne doivent jamais partir : le serveur fusionne la
       demande avec l'application existante. */
    widgets: [{ label: 'Fichiers' }],
    tags: ['media'],
    auth: 'user:secret',
    ha_token: 'jeton',
    version_header: 'X-Api-Key: cle',
  });
  assert.strictEqual(payload.name, 'Sonarr');
  assert.strictEqual(payload.url, 'http://sonarr.lan');
  assert.strictEqual(payload.icon, null);
  assert.strictEqual(payload.group, 'Applications');
  assert.strictEqual(payload.description, 'series');
  assert.strictEqual(payload.interval_seconds, 90);
  assert.strictEqual(payload.notify, true);
  assert.strictEqual(payload.version_url, null);
  assert.ok(!('widgets' in payload), 'les widgets ne doivent pas partir');
  assert.ok(!('tags' in payload), 'les tags ne doivent pas partir');
  assert.ok(!('auth' in payload), "l'authentification ne doit pas partir");
  assert.ok(!('ha_token' in payload), 'le jeton Home Assistant ne doit pas partir');
  assert.ok(!('version_header' in payload), "la cle d'API de version ne doit pas partir");
});

test('un intervalle absent reprend la valeur par defaut', () => {
  assert.strictEqual(lib.buildServicePayload({ name: 'X' }).interval_seconds, 60);
  assert.strictEqual(lib.buildServicePayload({ name: 'X', notify: 'false' }).notify, false);
});

test('l icone et le monogramme tombent sur la bonne forme', () => {
  assert.strictEqual(lib.isEmoji('🎬'), true);
  assert.strictEqual(lib.isEmoji('A'), false);
  assert.strictEqual(lib.monogram('sonarr'), 'S');
  assert.strictEqual(lib.monogram('42 Ko'), '4');
  assert.strictEqual(lib.monogram('🎬'), '◆');
});

test('les fonctions pures ne sont definies qu une fois', () => {
  const app = fs.readFileSync(path.join(racine, 'static', 'app.js'), 'utf8');
  const doublons = [
    'const escapeHtml',
    'const safeUrl',
    'const fmtBytes',
    'const sparkline',
    'const errorMessage',
    'function heatmapGrid',
  ];
  for (const nom of doublons) {
    assert.ok(!app.includes(nom), nom + ' est defini dans app.js et dans lib.js');
  }
  assert.ok(app.includes('window.ProxydashLib'), "app.js doit utiliser la bibliotheque");
});

test('la page charge la bibliotheque avant le script principal', () => {
  const html = fs.readFileSync(path.join(racine, 'static', 'index.html'), 'utf8');
  const bibliotheque = html.indexOf('/lib.js');
  const principal = html.indexOf('/app.js');
  assert.ok(bibliotheque > 0, 'lib.js doit etre charge');
  assert.ok(principal > bibliotheque, 'lib.js doit etre charge avant app.js');
});
