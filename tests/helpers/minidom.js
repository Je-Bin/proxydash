'use strict';

/* Mini DOM : un DOM minimal, ecrit pour ce depot, sans dependance.
 *
 * Il fait ce dont les tests de l'interface ont besoin :
 *   - un analyseur HTML (balises, attributs, elements vides, SVG) ;
 *   - un arbre avec classList, dataset, hidden, value, textContent,
 *     innerHTML ;
 *   - un moteur de selecteurs (type, id, classe, attribut, combinaison
 *     par descendance) ;
 *   - des evenements qui bullent jusqu au document, avec stopPropagation ;
 *   - les minuteries, le stockage local, une fenetre.
 *
 * Ce n'est pas un navigateur : ni mise en page, ni cascade CSS, ni
 * chargement de ressources. L'interface est verifiee par son
 * comportement, pas par son rendu.
 *
 * Attention : deux elements du DOM ne doivent jamais etre compares avec
 * assert.strictEqual. Node compare alors leur structure pour construire
 * son message, et le diff de deux arbres ne se termine jamais : utilisez
 * assert.ok(a === b, "message").
 */

const vm = require('node:vm');

/* ---------------- analyseur HTML ---------------- */

/* Elements sans contenu : ils ne doivent pas engloutir leurs freres. */
const ELEMENTS_VIDES = new Set([
  'area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input',
  'link', 'meta', 'param', 'source', 'track', 'wbr',
]);

/* Elements dont le contenu n est pas du HTML. */
const ELEMENTS_BRUTS = new Set(['script', 'style']);

const ENTITES = {
  amp: '&',
  lt: '<',
  gt: '>',
  quot: '"',
  apos: "'",
  nbsp: '\u00a0',
};

function decoderEntites(texte) {
  return String(texte).replace(/&(#x?[0-9a-fA-F]+|[a-zA-Z]+);/g, (corps, nom) => {
    if (nom.charAt(0) === '#') {
      const hexadecimal = nom.charAt(1) === 'x' || nom.charAt(1) === 'X';
      const code = parseInt(hexadecimal ? nom.slice(2) : nom.slice(1), hexadecimal ? 16 : 10);
      return Number.isFinite(code) ? String.fromCodePoint(code) : corps;
    }
    return Object.prototype.hasOwnProperty.call(ENTITES, nom) ? ENTITES[nom] : corps;
  });
}

/* Lit <tag attr="v" attr2='v' attr3=v attr4> a partir de debut. */
function lireBalise(source, debut) {
  let i = debut + 1;
  let nom = '';
  while (i < source.length && /[a-zA-Z0-9:_.-]/.test(source.charAt(i))) {
    nom += source.charAt(i);
    i += 1;
  }
  const attributs = [];
  let autoFermante = false;
  while (i < source.length) {
    while (i < source.length && /\s/.test(source.charAt(i))) i += 1;
    if (source.charAt(i) === '>') {
      i += 1;
      break;
    }
    if (source.charAt(i) === '/' && source.charAt(i + 1) === '>') {
      autoFermante = true;
      i += 2;
      break;
    }
    if (source.charAt(i) === '/') {
      i += 1;
      continue;
    }
    let nomAttribut = '';
    while (i < source.length && !/[\s=/>]/.test(source.charAt(i))) {
      nomAttribut += source.charAt(i);
      i += 1;
    }
    while (i < source.length && /\s/.test(source.charAt(i))) i += 1;
    let valeur = '';
    if (source.charAt(i) === '=') {
      i += 1;
      while (i < source.length && /\s/.test(source.charAt(i))) i += 1;
      const guillemet = source.charAt(i);
      if (guillemet === '"' || guillemet === "'") {
        i += 1;
        const fin = source.indexOf(guillemet, i);
        valeur = source.slice(i, fin === -1 ? source.length : fin);
        i = fin === -1 ? source.length : fin + 1;
      } else {
        while (i < source.length && !/[\s>]/.test(source.charAt(i))) {
          valeur += source.charAt(i);
          i += 1;
        }
      }
    }
    if (nomAttribut) attributs.push([nomAttribut, valeur]);
  }
  return { tag: nom.toLowerCase(), attributs: attributs, autoFermante: autoFermante, fin: i };
}

/* Analyse une source HTML et renvoie une racine factice. */
function analyser(source) {
  const racine = { type: 'racine', childNodes: [] };
  const pile = [racine];
  const texte = String(source);
  let i = 0;
  while (i < texte.length) {
    const debut = texte.indexOf('<', i);
    if (debut === -1) {
      pile[pile.length - 1].childNodes.push({ type: 'texte', data: decoderEntites(texte.slice(i)) });
      break;
    }
    if (debut > i) {
      pile[pile.length - 1].childNodes.push({
        type: 'texte',
        data: decoderEntites(texte.slice(i, debut)),
      });
    }
    if (texte.startsWith('<!--', debut)) {
      const fin = texte.indexOf('-->', debut + 4);
      i = fin === -1 ? texte.length : fin + 3;
      continue;
    }
    if (texte.startsWith('<!', debut)) {
      const fin = texte.indexOf('>', debut);
      i = fin === -1 ? texte.length : fin + 1;
      continue;
    }
    if (texte.startsWith('</', debut)) {
      const fin = texte.indexOf('>', debut);
      const nom = texte.slice(debut + 2, fin === -1 ? texte.length : fin).trim().toLowerCase();
      for (let niveau = pile.length - 1; niveau > 0; niveau -= 1) {
        if (pile[niveau].tagName === nom.toUpperCase()) {
          pile.length = niveau;
          break;
        }
      }
      i = fin === -1 ? texte.length : fin + 1;
      continue;
    }
    const balise = lireBalise(texte, debut);
    i = balise.fin;
    const element = new Element(balise.tag, null);
    for (const paire of balise.attributs) element.setAttribute(paire[0], paire[1]);
    const parent = pile[pile.length - 1];
    element.parentNode = parent;
    parent.childNodes.push(element);
    if (ELEMENTS_BRUTS.has(balise.tag)) {
      const fin = texte.indexOf('</' + balise.tag, i);
      const contenu = texte.slice(i, fin === -1 ? texte.length : fin);
      if (contenu) element.childNodes.push({ type: 'texte', data: contenu });
      if (fin !== -1) {
        const fermeture = texte.indexOf('>', fin);
        i = fermeture === -1 ? texte.length : fermeture + 1;
      }
      continue;
    }
    if (!balise.autoFermante && !ELEMENTS_VIDES.has(balise.tag)) pile.push(element);
  }
  return racine;
}

/* ---------------- noeuds ---------------- */

function creerStyle() {
  const proprietes = {};
  return {
    setProperty: (nom, valeur) => {
      proprietes[nom] = String(valeur);
    },
    getPropertyValue: (nom) => proprietes[nom] === undefined ? '' : proprietes[nom],
    removeProperty: (nom) => {
      delete proprietes[nom];
    },
  };
}

function kebab(cle) {
  return cle.replace(/[A-Z]/g, (lettre) => '-' + lettre.toLowerCase());
}

function serialiser(noeud) {
  if (noeud.type === 'texte') return noeud.data;
  if (noeud.type !== 'element') return '';
  const attributs = [];
  noeud.attributes.forEach((entree) => {
    attributs.push(' ' + entree.nom + '="' + entree.valeur.replace(/"/g, '&quot;') + '"');
  });
  const nom = noeud.localName;
  if (ELEMENTS_VIDES.has(nom)) return '<' + nom + attributs.join('') + '>';
  return (
    '<' + nom + attributs.join('') + '>' +
    noeud.childNodes.map(serialiser).join('') +
    '</' + nom + '>'
  );
}

class Element {
  constructor(tagName, document) {
    this.type = 'element';
    this.localName = String(tagName).toLowerCase();
    this.tagName = this.localName.toUpperCase();
    this.ownerDocument = document || null;
    this.attributes = new Map();
    this.childNodes = [];
    this.parentNode = null;
    this.listeners = new Map();
    this.style = creerStyle();
    this._valeur = null;
    this._dataset = null;
  }

  /* --- attributs --- */

  getAttribute(nom) {
    const entree = this.attributes.get(String(nom).toLowerCase());
    return entree === undefined ? null : entree.valeur;
  }

  setAttribute(nom, valeur) {
    /* La cle de recherche est en minuscules (comme en HTML), mais le nom
       ecrit est conserve : viewBox reste viewBox dans le SVG. */
    const cle = String(nom).toLowerCase();
    this.attributes.set(cle, {
      nom: String(nom),
      valeur: valeur === null || valeur === undefined ? '' : String(valeur),
    });
  }

  hasAttribute(nom) {
    return this.attributes.has(String(nom).toLowerCase());
  }

  removeAttribute(nom) {
    this.attributes.delete(String(nom).toLowerCase());
  }

  get id() {
    return this.getAttribute('id') || '';
  }

  set id(valeur) {
    this.setAttribute('id', valeur);
  }

  get className() {
    return this.getAttribute('class') || '';
  }

  set className(valeur) {
    this.setAttribute('class', valeur);
  }

  get classList() {
    const element = this;
    const lire = () => (element.getAttribute('class') || '').split(/\s+/).filter(Boolean);
    const ecrire = (liste) => element.setAttribute('class', liste.join(' '));
    return {
      get length() {
        return lire().length;
      },
      contains: (nom) => lire().indexOf(nom) !== -1,
      add: (nom) => {
        const liste = lire();
        if (liste.indexOf(nom) === -1) liste.push(nom);
        ecrire(liste);
      },
      remove: (nom) => {
        ecrire(lire().filter((item) => item !== nom));
      },
      toggle: (nom, force) => {
        const liste = lire();
        const present = liste.indexOf(nom) !== -1;
        const garder = force === undefined ? !present : Boolean(force);
        if (garder) {
          if (!present) liste.push(nom);
        } else {
          const index = liste.indexOf(nom);
          if (index !== -1) liste.splice(index, 1);
        }
        ecrire(liste);
        return garder;
      },
      values: () => lire().slice(),
    };
  }

  /* Les attributs data-* exposes sous leur nom camelCase.
     Un instantane : les valeurs restent live, et le dossier reste
     comparable, sans proxy ni reference circulaire. */
  get dataset() {
    const element = this;
    const donnees = {};
    this.attributes.forEach((entree, cle) => {
      if (cle.indexOf('data-') !== 0) return;
      const nom = cle.slice(5).replace(/-([a-z])/g, (lettre, suite) => suite.toUpperCase());
      Object.defineProperty(donnees, nom, {
        get: () => element.getAttribute(cle),
        enumerable: true,
        configurable: true,
      });
    });
    return donnees;
  }

  get hidden() {
    return this.hasAttribute('hidden');
  }

  set hidden(valeur) {
    if (valeur) this.setAttribute('hidden', '');
    else this.removeAttribute('hidden');
  }

  get disabled() {
    return this.hasAttribute('disabled');
  }

  set disabled(valeur) {
    if (valeur) this.setAttribute('disabled', '');
    else this.removeAttribute('disabled');
  }

  get value() {
    if (this._valeur !== null) return this._valeur;
    if (this.localName === 'option') {
      const attribut = this.getAttribute('value');
      return attribut === null ? this.textContent : attribut;
    }
    if (this.localName === 'select') {
      const options = this.options;
      return options.length ? options[0].value : '';
    }
    return '';
  }

  set value(valeur) {
    this._valeur = valeur === null || valeur === undefined ? '' : String(valeur);
  }

  get options() {
    return this.childNodes.filter(
      (noeud) => noeud.type === 'element' && noeud.localName === 'option',
    );
  }

  get children() {
    return this.childNodes.filter((noeud) => noeud.type === 'element');
  }

  get firstChild() {
    return this.childNodes.length ? this.childNodes[0] : null;
  }

  get parentElement() {
    return this.parentNode && this.parentNode.type === 'element' ? this.parentNode : null;
  }

  get nextSibling() {
    if (!this.parentNode) return null;
    const freres = this.parentNode.childNodes;
    const index = freres.indexOf(this);
    return index === -1 || index + 1 >= freres.length ? null : freres[index + 1];
  }

  get isConnected() {
    let noeud = this;
    while (noeud) {
      if (noeud.type === 'document') return true;
      noeud = noeud.parentNode;
    }
    return false;
  }

  /* --- contenu --- */

  get textContent() {
    if (this.type === 'texte') return this.data;
    return this.childNodes.map((noeud) => (noeud.type === 'texte' ? noeud.data : noeud.textContent)).join('');
  }

  set textContent(valeur) {
    this.childNodes = [];
    if (valeur !== '' && valeur !== null && valeur !== undefined) {
      this.childNodes.push({ type: 'texte', data: String(valeur) });
    }
  }

  get innerHTML() {
    return this.childNodes.map(serialiser).join('');
  }

  set innerHTML(html) {
    const racine = analyser(String(html === null || html === undefined ? '' : html));
    this.childNodes = [];
    for (const enfant of racine.childNodes) {
      if (enfant.type === 'element') preparer(enfant, this.ownerDocument);
      enfant.parentNode = this;
      this.childNodes.push(enfant);
    }
  }

  /* --- arbre --- */

  appendChild(enfant) {
    if (enfant.parentNode) enfant.parentNode.removeChild(enfant);
    enfant.parentNode = this;
    if (enfant.type === 'element') enfant.ownerDocument = this.ownerDocument;
    this.childNodes.push(enfant);
    return enfant;
  }

  insertBefore(enfant, reference) {
    if (!reference) return this.appendChild(enfant);
    if (enfant.parentNode) enfant.parentNode.removeChild(enfant);
    enfant.parentNode = this;
    if (enfant.type === 'element') enfant.ownerDocument = this.ownerDocument;
    const index = this.childNodes.indexOf(reference);
    if (index === -1) this.childNodes.push(enfant);
    else this.childNodes.splice(index, 0, enfant);
    return enfant;
  }

  removeChild(enfant) {
    const index = this.childNodes.indexOf(enfant);
    if (index !== -1) {
      this.childNodes.splice(index, 1);
      enfant.parentNode = null;
    }
    return enfant;
  }

  remove() {
    if (this.parentNode) this.parentNode.removeChild(this);
  }

  /* --- selecteurs --- */

  querySelector(selecteur) {
    const resultat = this.querySelectorAll(selecteur);
    return resultat.length ? resultat[0] : null;
  }

  querySelectorAll(selecteur) {
    return descendants(this).filter((element) => correspond(selecteur, element));
  }

  matches(selecteur) {
    return correspond(selecteur, this);
  }

  closest(selecteur) {
    let noeud = this;
    while (noeud && noeud.type === 'element') {
      if (correspond(selecteur, noeud)) return noeud;
      noeud = noeud.parentNode;
    }
    return null;
  }

  /* --- evenements --- */

  addEventListener(type, fonction) {
    if (typeof fonction !== 'function') return;
    if (!this.listeners.has(type)) this.listeners.set(type, []);
    this.listeners.get(type).push(fonction);
  }

  removeEventListener(type, fonction) {
    const liste = this.listeners.get(type);
    if (!liste) return;
    const index = liste.indexOf(fonction);
    if (index !== -1) liste.splice(index, 1);
  }

  dispatchEvent(evenement) {
    evenement.target = evenement.target || this;
    const chemin = [];
    let noeud = this;
    while (noeud) {
      chemin.push(noeud);
      noeud = noeud.parentNode;
    }
    for (const courant of chemin) {
      evenement.currentTarget = courant;
      const liste = courant.listeners ? courant.listeners.get(evenement.type) : null;
      if (liste) {
        for (const fonction of liste.slice()) {
          fonction.call(courant, evenement);
          if (evenement.arretImmediat) break;
        }
      }
      if (evenement.arretPropagation || !evenement.bubbles) break;
    }
    evenement.currentTarget = null;
    return !evenement.defaultPrevented;
  }

  focus() {
    if (this.ownerDocument) this.ownerDocument.activeElement = this;
  }

  blur() {
    if (this.ownerDocument && this.ownerDocument.activeElement === this) {
      this.ownerDocument.activeElement = this.ownerDocument.body;
    }
  }

  click() {
    this.dispatchEvent(new Evenement('click', { bubbles: true, cancelable: true }));
  }

  scrollIntoView() {
    /* pas de mise en page : rien a faire */
  }
}

/* ---------------- selecteurs ---------------- */

const SELECTEURS = new Map();

function analyserCompose(texte) {
  const compose = { tag: null, id: null, classes: [], attributs: [] };
  let i = 0;
  while (i < texte.length) {
    const caractere = texte.charAt(i);
    if (caractere === '*') {
      i += 1;
      continue;
    }
    if (caractere === '#' || caractere === '.') {
      let j = i + 1;
      while (j < texte.length && !/[\s.#\[\]]/.test(texte.charAt(j))) j += 1;
      const valeur = texte.slice(i + 1, j);
      if (caractere === '#') compose.id = valeur;
      else compose.classes.push(valeur);
      i = j;
      continue;
    }
    if (caractere === '[') {
      const fin = texte.indexOf(']', i);
      const corps = texte.slice(i + 1, fin === -1 ? texte.length : fin).trim();
      i = fin === -1 ? texte.length : fin + 1;
      const trouve = /^([^\s\]=]+)(?:([~^$*]?=)("[^"]*"|'[^']*'|[^\]]*))?$/.exec(corps);
      if (trouve) {
        let valeur = trouve[3];
        if (valeur !== undefined) {
          valeur = valeur.replace(/^["']/, '').replace(/["']$/, '');
        }
        compose.attributs.push({
          nom: trouve[1].toLowerCase(),
          operateur: trouve[2] || null,
          valeur: trouve[2] ? valeur : null,
        });
      }
      continue;
    }
    let j = i;
    while (j < texte.length && !/[\s.#\[\]]/.test(texte.charAt(j))) j += 1;
    compose.tag = texte.slice(i, j).toLowerCase();
    i = j;
  }
  return compose;
}

function analyserSelecteur(selecteur) {
  const cle = String(selecteur);
  if (SELECTEURS.has(cle)) return SELECTEURS.get(cle);
  const groupes = cle
    .split(',')
    .map((partie) => partie.trim())
    .filter(Boolean)
    .map((partie) => partie.split(/\s+/).filter(Boolean).map(analyserCompose));
  SELECTEURS.set(cle, groupes);
  return groupes;
}

function correspondCompose(element, compose) {
  if (compose.tag && compose.tag !== '*' && element.localName !== compose.tag) return false;
  if (compose.id !== null && element.getAttribute('id') !== compose.id) return false;
  for (const classe of compose.classes) {
    if (!element.classList.contains(classe)) return false;
  }
  for (const attribut of compose.attributs) {
    if (!element.hasAttribute(attribut.nom)) return false;
    if (attribut.operateur === null) continue;
    const valeur = element.getAttribute(attribut.nom);
    if (attribut.operateur === '=' && valeur !== attribut.valeur) return false;
    if (attribut.operateur === '^=' && valeur.indexOf(attribut.valeur) !== 0) return false;
    if (attribut.operateur === '$=' && valeur.slice(-attribut.valeur.length) !== attribut.valeur) return false;
    if (attribut.operateur === '*=' && valeur.indexOf(attribut.valeur) === -1) return false;
    if (attribut.operateur === '~=' && valeur.split(/\s+/).indexOf(attribut.valeur) === -1) return false;
  }
  return true;
}

function correspondChaine(element, chaine) {
  let index = chaine.length - 1;
  if (index < 0) return false;
  if (!correspondCompose(element, chaine[index])) return false;
  index -= 1;
  let noeud = element.parentNode;
  while (index >= 0 && noeud) {
    if (noeud.type === 'element' && correspondCompose(noeud, chaine[index])) index -= 1;
    noeud = noeud.parentNode;
  }
  return index < 0;
}

function correspond(selecteur, element) {
  const groupes = analyserSelecteur(selecteur);
  for (const chaine of groupes) {
    if (correspondChaine(element, chaine)) return true;
  }
  return false;
}

function descendants(racine) {
  const resultat = [];
  const pile = racine.childNodes ? racine.childNodes.slice() : [];
  while (pile.length) {
    const noeud = pile.shift();
    if (noeud.type !== 'element') continue;
    resultat.push(noeud);
    if (noeud.childNodes.length) pile.unshift(...noeud.childNodes);
  }
  return resultat;
}

/* ---------------- evenements ---------------- */

class Evenement {
  constructor(type, options) {
    const init = options || {};
    this.type = type;
    this.bubbles = init.bubbles === true;
    this.cancelable = init.cancelable !== false;
    this.target = null;
    this.currentTarget = null;
    this.defaultPrevented = false;
    this.arretPropagation = false;
    this.arretImmediat = false;
    for (const cle of ['key', 'code', 'keyCode', 'button', 'detail', 'dataTransfer']) {
      if (init[cle] !== undefined) this[cle] = init[cle];
    }
    for (const cle of ['metaKey', 'ctrlKey', 'altKey', 'shiftKey']) {
      this[cle] = init[cle] === true;
    }
  }

  preventDefault() {
    this.defaultPrevented = true;
  }

  stopPropagation() {
    this.arretPropagation = true;
  }

  stopImmediatePropagation() {
    this.arretPropagation = true;
    this.arretImmediat = true;
  }
}

class EvenementSouris extends Evenement {
  constructor(type, options) {
    super(type, options);
    this.clientX = (options && options.clientX) || 0;
    this.clientY = (options && options.clientY) || 0;
  }
}

class EvenementClavier extends Evenement {
  constructor(type, options) {
    super(type, options);
    this.key = (options && options.key) || '';
  }
}

/* ---------------- document ---------------- */

class Document {
  constructor() {
    this.type = 'document';
    this.listeners = new Map();
    this.childNodes = [];
    this.parentNode = null;
    this.documentElement = null;
    this.head = null;
    this.body = null;
    this.activeElement = null;
    this.defaultView = null;
    this.readyState = 'complete';
  }

  createElement(nom) {
    return new Element(nom, this);
  }

  createTextNode(texte) {
    return { type: 'texte', data: String(texte), parentNode: null };
  }

  getElementById(id) {
    return this.querySelector('#' + id);
  }

  querySelector(selecteur) {
    const resultat = this.querySelectorAll(selecteur);
    return resultat.length ? resultat[0] : null;
  }

  querySelectorAll(selecteur) {
    return descendants(this).filter((element) => correspond(selecteur, element));
  }

  addEventListener(type, fonction) {
    if (typeof fonction !== 'function') return;
    if (!this.listeners.has(type)) this.listeners.set(type, []);
    this.listeners.get(type).push(fonction);
  }

  removeEventListener(type, fonction) {
    const liste = this.listeners.get(type);
    if (!liste) return;
    const index = liste.indexOf(fonction);
    if (index !== -1) liste.splice(index, 1);
  }

  dispatchEvent(evenement) {
    evenement.target = evenement.target || this;
    evenement.currentTarget = this;
    const liste = this.listeners.get(evenement.type);
    if (liste) {
      for (const fonction of liste.slice()) {
        fonction.call(this, evenement);
        if (evenement.arretImmediat) break;
      }
    }
    evenement.currentTarget = null;
    return !evenement.defaultPrevented;
  }

  charger(source) {
    const racine = analyser(source);
    this.childNodes = racine.childNodes;
    for (const enfant of this.childNodes) {
      enfant.parentNode = this;
      if (enfant.type === 'element') {
        enfant.ownerDocument = this;
        preparer(enfant, this);
      }
    }
    this.documentElement =
      this.childNodes.find((noeud) => noeud.type === 'element' && noeud.localName === 'html') || null;
    this.head = this.documentElement
      ? this.documentElement.childNodes.find(
          (noeud) => noeud.type === 'element' && noeud.localName === 'head',
        ) || null
      : null;
    this.body = this.documentElement
      ? this.documentElement.childNodes.find(
          (noeud) => noeud.type === 'element' && noeud.localName === 'body',
        ) || null
      : null;
    this.activeElement = this.body;
    return this;
  }
}

/* Le document et ses elements partagent le meme proprietaire. */
function preparer(element, document) {
  element.ownerDocument = document;
  for (const enfant of element.childNodes) {
    if (enfant.type === 'element') preparer(enfant, document);
  }
}

/* ---------------- stockage ---------------- */

function creerStockage() {
  const donnees = new Map();
  return {
    getItem: (cle) => (donnees.has(String(cle)) ? donnees.get(String(cle)) : null),
    setItem: (cle, valeur) => {
      donnees.set(String(cle), String(valeur));
    },
    removeItem: (cle) => {
      donnees.delete(String(cle));
    },
    clear: () => donnees.clear(),
    key: (index) => Array.from(donnees.keys())[index] || null,
    get length() {
      return donnees.size;
    },
  };
}

/* ---------------- minuteries ---------------- */

function creerMinuteries(erreurs) {
  const liste = [];
  let compteur = 0;
  /* Une minuterie qui leve une exception doit la laisser voir : elle est
     notee puis relancee, pour que le test echoue sur la vraie cause. */
  const envelopper = (fonction) => (...args) => {
    try {
      return fonction(...args);
    } catch (err) {
      erreurs.push(err && err.message ? err.message : String(err));
      throw err;
    }
  };
  const inscrire = (fonction, delai, type) => {
    const entree = {
      id: (compteur += 1),
      fn: envelopper(fonction),
      delai: delai,
      type: type,
      annule: false,
    };
    liste.push(entree);
    return entree.id;
  };
  const annuler = (id) => {
    const entree = liste.find((item) => item.id === id);
    if (entree) entree.annule = true;
  };
  return {
    liste: liste,
    setTimeout: (fonction, delai) => inscrire(fonction, delai, 'timeout'),
    setInterval: (fonction, delai) => inscrire(fonction, delai, 'interval'),
    clearTimeout: annuler,
    clearInterval: annuler,
  };
}

/* ---------------- page ---------------- */

/* Construit la page et un contexte d execution isole : le code de
   l interface s y execute comme dans le navigateur, avec window, document,
   localStorage et les minuteries. */
function creerPage(html, options) {
  const opts = options || {};
  const document_ = new Document();
  document_.charger(html);

  const erreurs = [];
  const minuteries = creerMinuteries(erreurs);
  const sandbox = {};
  vm.createContext(sandbox);

  sandbox.window = sandbox;
  sandbox.globalThis = sandbox;
  sandbox.document = document_;
  sandbox.localStorage = creerStockage();
  sandbox.sessionStorage = creerStockage();
  sandbox.location = { pathname: opts.chemin || '/', href: 'http://127.0.0.1:8080/' };
  sandbox.console = console;
  sandbox.setTimeout = minuteries.setTimeout;
  sandbox.setInterval = minuteries.setInterval;
  sandbox.clearTimeout = minuteries.clearTimeout;
  sandbox.clearInterval = minuteries.clearInterval;
  sandbox.setImmediate = setImmediate;
  sandbox.clearImmediate = clearImmediate;
  /* Les globales du navigateur que le contexte isole ne fournit pas :
     sans URL, une adresse serait refusee a tort. */
  sandbox.URLSearchParams = URLSearchParams;
  sandbox.TextEncoder = TextEncoder;
  sandbox.TextDecoder = TextDecoder;
  sandbox.queueMicrotask = queueMicrotask;
  sandbox.structuredClone = structuredClone;
  sandbox.AbortController = AbortController;
  sandbox.AbortSignal = AbortSignal;
  sandbox.performance = performance;
  /* URL du navigateur : la classe de node, avec les deux methodes que
     l export de la configuration utilise. */
  class URLNavigateur extends URL {}
  URLNavigateur.createObjectURL = () => 'blob:proxydash';
  URLNavigateur.revokeObjectURL = () => {};
  sandbox.URL = URLNavigateur;
  sandbox.Blob = class Blob {
    constructor(parties, optionsBlob) {
      this.parties = parties;
      this.type = (optionsBlob && optionsBlob.type) || '';
    }
  };
  if (opts.fetch) sandbox.fetch = opts.fetch;
  if (opts.open) sandbox.open = opts.open;
  if (opts.confirm) sandbox.confirm = opts.confirm;
  document_.defaultView = sandbox;

  /* Une erreur de l interface doit etre notee et relancee : le test
     echoue sur la vraie cause, et la page garde la trace. */
  const executer = (source, nom) => {
    try {
      return vm.runInContext(source, sandbox, { filename: nom || 'script.js' });
    } catch (err) {
      erreurs.push(err && err.message ? err.message : String(err));
      throw err;
    }
  };

  return {
    window: sandbox,
    document: document_,
    minuteries: minuteries,
    erreurs: erreurs,
    executer: executer,
  };
}

module.exports = {
  creerPage: creerPage,
  Element: Element,
  Document: Document,
  Evenement: Evenement,
  EvenementSouris: EvenementSouris,
  EvenementClavier: EvenementClavier,
  serialiser: serialiser,
};
