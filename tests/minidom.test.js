'use strict';

/* Tests du harnais DOM lui-meme.
 *
 * Le harnais (tests/helpers/minidom.js) fait tourner l'interface : il
 * doit donc etre verifie lui aussi, sinon une faute dans l'analyseur
 * rendrait les tests de l'interface faux.
 */

const test = require('node:test');
const assert = require('node:assert');
const fs = require('node:fs');
const path = require('node:path');

const minidom = require('./helpers/minidom.js');

const racine = path.join(__dirname, '..');
const pageHtml = fs.readFileSync(path.join(racine, 'static', 'index.html'), 'utf8');

function page(source) {
  return minidom.creerPage(source || pageHtml, {});
}

test('la page declare ses elements', () => {
  const { document } = page();
  assert.ok(document.documentElement, 'la page a un element html');
  assert.ok(document.body, 'la page a un corps');
  for (const id of ['nav', 'drawer', 'palette', 'settings', 'apps-groups', 'manage-list']) {
    assert.ok(document.getElementById(id), 'l element #' + id + ' doit exister');
  }
});

test('les elements vides n avalent pas leurs freres', () => {
  const { document } = page();
  /* <input> et <link> n'ont pas de contenu : le select suivant doit
     rester dans la meme barre de filtres. */
  const filtres = document.querySelector('#filters-row');
  assert.ok(filtres, 'la barre de filtres existe');
  assert.strictEqual(filtres.querySelectorAll('input').length, 0);
  assert.strictEqual(filtres.querySelectorAll('select').length, 3);
  assert.strictEqual(filtres.children.length, 4);
});

test('les attributs sont lus', () => {
  const { document } = page();
  const champ = document.querySelector('#apps-search');
  assert.strictEqual(champ.getAttribute('type'), 'search');
  assert.strictEqual(champ.getAttribute('placeholder'), 'Filtrer les applications…');
  assert.strictEqual(champ.getAttribute('autocomplete'), 'off');
  /* un attribut sans valeur reste present */
  assert.strictEqual(document.querySelector('#demo-chip').hidden, true);
  assert.strictEqual(document.querySelector('#drawer').getAttribute('aria-hidden'), 'true');
});

test('le SVG garde la casse de ses attributs', () => {
  const { document } = page();
  const svg = document.querySelector('svg.mark');
  assert.ok(svg, 'le logo est un SVG');
  assert.strictEqual(svg.getAttribute('viewBox'), '0 0 40 40');
});

test('la liste des classes se met a jour', () => {
  const { document } = page();
  const element = document.querySelector('#live');
  assert.ok(element.classList.contains('live'));
  element.classList.add('ok');
  assert.ok(element.classList.contains('ok'));
  element.classList.remove('live');
  assert.ok(!element.classList.contains('live'));
  element.classList.toggle('ko');
  assert.ok(element.classList.contains('ko'));
  element.classList.toggle('ko', false);
  assert.ok(!element.classList.contains('ko'));
  /* className remplace toute la liste */
  element.className = 'live warn';
  assert.deepStrictEqual(element.classList.values(), ['live', 'warn']);
});

test('les attributs data-* sont exposes sous leur nom', () => {
  const { document } = page();
  const carte = document.querySelector('[data-section="cluster"]');
  assert.ok(carte, 'la carte du cluster existe');
  assert.strictEqual(carte.dataset.section, 'cluster');
  const bouton = document.querySelector('[data-view="grid"]');
  assert.strictEqual(bouton.dataset.view, 'grid');
});

test('les selecteurs trouvent ce qu ils doivent trouver', () => {
  const { document } = page();
  assert.strictEqual(document.querySelectorAll('.tile').length, 0);
  assert.strictEqual(document.querySelectorAll('#view-mode button').length, 2);
  assert.strictEqual(document.querySelectorAll('button[data-view]').length, 2);
  assert.strictEqual(document.querySelectorAll('[data-nav]').length, 0);
  assert.strictEqual(document.querySelectorAll('#view-proxmox .card').length, 6);
  assert.ok(document.querySelector('#view-proxmox .grid'), 'la grille du cluster existe');
  assert.strictEqual(document.querySelectorAll('#nav [data-nav="manage"]').length, 0);
});

test('closest inclut l element lui-meme', () => {
  const { document } = page();
  const bouton = document.querySelector('#search-btn');
  assert.strictEqual(bouton.closest('.search-btn'), bouton);
  assert.strictEqual(bouton.closest('#search-btn'), bouton);
  assert.ok(bouton.closest('header'), 'le bouton est dans l entete');
  assert.strictEqual(bouton.closest('.tile'), null);
});

test('innerHTML analyse et se relit', () => {
  const { document } = page();
  const boite = document.createElement('div');
  boite.innerHTML = '<p class="hint">Bonjour</p><input type="text" id="champ">';
  assert.strictEqual(boite.children.length, 2);
  assert.strictEqual(boite.querySelector('.hint').textContent, 'Bonjour');
  assert.ok(boite.innerHTML.includes('<p class="hint">Bonjour</p>'));
  assert.ok(boite.innerHTML.includes('<input type="text" id="champ">'));
});

test('textContent lit les descendants', () => {
  const { document } = page();
  const boite = document.createElement('div');
  boite.innerHTML = '<span>un</span> <span>deux</span>';
  assert.strictEqual(boite.textContent, 'un deux');
});

test('les entites sont decodees', () => {
  const { document } = page();
  const boite = document.createElement('div');
  boite.innerHTML = '<span>a &amp; b &lt;c&gt; &quot;d&quot; &#39;e&#39;</span>';
  assert.strictEqual(boite.textContent, 'a & b <c> "d" \'e\'');
});

test('les evenements bullent jusqu au document', () => {
  const { document } = page();
  const boite = document.createElement('div');
  document.body.appendChild(boite);
  const cible = document.createElement('button');
  cible.innerHTML = '<span>x</span>';
  boite.appendChild(cible);
  const trace = [];
  cible.addEventListener('click', () => trace.push('cible'));
  boite.addEventListener('click', () => trace.push('boite'));
  document.addEventListener('click', () => trace.push('document'));
  cible.dispatchEvent(new minidom.EvenementSouris('click', { bubbles: true }));
  assert.deepStrictEqual(trace, ['cible', 'boite', 'document']);
});

test('stopPropagation arrete la propagation', () => {
  const { document } = page();
  const boite = document.createElement('div');
  document.body.appendChild(boite);
  const trace = [];
  boite.addEventListener('click', (event) => {
    trace.push('boite');
    event.stopPropagation();
  });
  document.addEventListener('click', () => trace.push('document'));
  boite.dispatchEvent(new minidom.EvenementSouris('click', { bubbles: true }));
  assert.deepStrictEqual(trace, ['boite']);
});

test('le contexte isole expose le navigateur sans le reste', () => {
  const { window } = page();
  assert.strictEqual(window.document.readyState, 'complete');
  assert.ok(window.document.body, 'le document est disponible');
  assert.ok(window.localStorage, 'le stockage local est disponible');
  assert.ok(window.sessionStorage, 'le stockage de session est disponible');
  assert.strictEqual(typeof window.setTimeout, 'function');
  /* ni Notification ni EventSource : l application ne doit pas les
     utiliser quand ils n existent pas. */
  assert.strictEqual('Notification' in window, false);
  assert.strictEqual('EventSource' in window, false);
});

test('une erreur de la page est notee', () => {
  const page = minidom.creerPage('<html><body></body></html>', {});
  assert.throws(() => page.executer('throw new Error("casse");', 'casse.js'));
  assert.strictEqual(page.erreurs.length, 1);
  assert.ok(page.erreurs[0].includes('casse'), 'l erreur est notee');
});

test('les minuteries sont enregistrees', () => {
  const { window, minuteries } = page();
  window.setTimeout(() => {}, 500);
  window.setInterval(() => {}, 10000);
  const types = minuteries.liste.map((entree) => entree.type + ':' + entree.delai);
  assert.deepStrictEqual(types, ['timeout:500', 'interval:10000']);
});
