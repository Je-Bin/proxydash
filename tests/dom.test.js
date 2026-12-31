'use strict';

/* Tests DOM de l'interface : tiroir, palette, sondage, gestion.
 *
 *   node --test tests/*.test.js
 *
 * Chaque test construit sa propre page (le harnais de
 * tests/helpers/minidom.js) : un tiroir ouvert ou une palette affichee
 * n'emporte pas sur le test suivant.
 */

const test = require('node:test');
const assert = require('node:assert');

const { creerDom, cliquer, taper, frappe } = require('./helpers/dom.js');

function page(t, options) {
  const harnais = creerDom(options);
  t.after(() => harnais.fermer());
  return harnais;
}

/* Le tableau de bord est pret quand les tuiles sont rendues. */
async function pret(harnais) {
  await harnais.attendre(
    () => harnais.document.querySelectorAll('.tile').length > 0,
    'les tuiles ne sont jamais apparues',
  );
  return harnais;
}

/* ---------------- socle ---------------- */


test('le tableau de bord rend les tuiles et le menu', async (t) => {
  const harnais = await pret(page(t));
  const { document } = harnais;
  assert.strictEqual(document.querySelectorAll('.tile').length, 2);
  assert.ok(document.querySelector('#nav [data-nav="all"]'), 'le menu doit etre rendu');
  assert.strictEqual(document.querySelector('#live-label').textContent, 'en direct');
  assert.deepStrictEqual(harnais.etat.erreurs, []);
});

/* ---------------- tiroir ---------------- */

test('le bouton d information ouvre le tiroir du service', async (t) => {
  const harnais = await pret(page(t));
  const { document, window } = harnais;

  cliquer(window, document.querySelector('[data-info="Nextcloud"]'));
  await harnais.attendre(
    () => document.querySelector('#drawer').classList.contains('open'),
    'le tiroir ne s est pas ouvert',
  );

  assert.strictEqual(document.querySelector('#drawer').getAttribute('aria-hidden'), 'false');
  assert.strictEqual(document.querySelector('#drawer-title').textContent, 'Nextcloud');
  assert.ok(document.body.classList.contains('modal-open'), 'le fond doit etre bloque');
  assert.strictEqual(document.querySelector('#scrim').hidden, false);
  /* le focus part sur le bouton de fermeture.
     Les elements ne sont pas compares avec strictEqual : node comparerait
     leur structure et le diff serait interminable. */
  assert.ok(
    document.activeElement === document.querySelector('#drawer-close'),
    'le focus doit etre sur le bouton de fermeture',
  );
  /* le contenu du service est affiche */
  const corps = document.querySelector('#drawer-body').textContent;
  assert.ok(corps.includes('Fichiers et agenda'));
  assert.ok(corps.includes('99.9 %'));
});

test('le tiroir se referme avec Echap et rend le focus', async (t) => {
  const harnais = await pret(page(t));
  const { document, window } = harnais;
  const bouton = document.querySelector('[data-info="Nextcloud"]');

  cliquer(window, bouton);
  await harnais.attendre(
    () => document.querySelector('#drawer').classList.contains('open'),
    'le tiroir ne s est pas ouvert',
  );

  frappe(window, document.body, 'Escape');

  assert.ok(!document.querySelector('#drawer').classList.contains('open'));
  assert.strictEqual(document.querySelector('#drawer').getAttribute('aria-hidden'), 'true');
  assert.strictEqual(document.querySelector('#scrim').hidden, true);
  assert.ok(!document.body.classList.contains('modal-open'), 'le fond doit etre libere');
  /* le focus revient sur ce qui a ouvert le tiroir */
  assert.ok(document.activeElement === bouton, 'le focus doit revenir sur le bouton');
});

test('le bouton de fermeture referme le tiroir', async (t) => {
  const harnais = await pret(page(t));
  const { document, window } = harnais;

  cliquer(window, document.querySelector('[data-info="Radarr"]'));
  await harnais.attendre(
    () => document.querySelector('#drawer').classList.contains('open'),
    'le tiroir ne s est pas ouvert',
  );
  cliquer(window, document.querySelector('#drawer-close'));

  assert.ok(!document.querySelector('#drawer').classList.contains('open'));
  assert.strictEqual(document.querySelector('#drawer').getAttribute('aria-hidden'), 'true');
});

test('la disponibilite sur trente jours se charge a la demande', async (t) => {
  const harnais = await pret(page(t));
  const { document, window } = harnais;

  cliquer(window, document.querySelector('[data-info="Nextcloud"]'));
  await harnais.attendre(
    () => document.querySelector('#drawer').classList.contains('open'),
    'le tiroir ne s est pas ouvert',
  );
  /* la semaine et la journee sont chargees d office ; le bouton du mois
     n est branche qu une fois ces deux heatmaps posees */
  await harnais.attendre(
    () => document.querySelector('#drawer-heat-24h').innerHTML.includes('heat-row'),
    'les heatmaps courte periode ne sont pas posees',
  );

  cliquer(window, document.querySelector('#heat-30d-load'));
  await harnais.attendre(
    () => harnais.etat.requetes.some((requete) => requete.url.indexOf('hours=720') !== -1),
    'la heatmap sur 30 jours n a pas ete demandee',
  );
  await harnais.attendre(
    () => document.querySelector('#drawer-heat-30d').innerHTML.includes('heat-row'),
    'la heatmap sur 30 jours est vide',
  );
});

test('une reponse tardive n ecrase pas le tiroir plus recent', async (t) => {
  const harnais = page(t, {
    reponses: {
      /* la reponse du premier service arrive tard : elle ne doit pas
         ecraser le tiroir ouvert apres lui. */
      '/api/services/Nextcloud/heatmap': { differe: true, corps: { grid: [[1, 1]] } },
      '/api/services/Radarr/heatmap': { corps: { grid: [[1, 0.5]] } },
    },
  });
  await pret(harnais);
  const { document, window } = harnais;

  cliquer(window, document.querySelector('[data-info="Nextcloud"]'));
  await harnais.attendre(
    () => document.querySelector('#drawer').classList.contains('open'),
    'le tiroir ne s est pas ouvert',
  );
  await harnais.attendre(
    () => harnais.etat.enAttente.length >= 2,
    'les heatmaps du premier service ne sont pas en attente',
  );

  cliquer(window, document.querySelector('[data-info="Radarr"]'));
  await harnais.attendre(
    () => document.querySelector('#drawer-title').textContent === 'Radarr',
    'le second tiroir ne s est pas ouvert',
  );
  await harnais.attendre(
    () => document.querySelector('#drawer-heat-24h').innerHTML.includes('heat-row'),
    'la grille du second tiroir est absente',
  );

  /* la premiere reponse arrive enfin, trop tard */
  for (const entree of harnais.etat.enAttente) entree.resoudre();
  await harnais.tick();
  await harnais.tick();

  assert.strictEqual(document.querySelector('#drawer-title').textContent, 'Radarr');
  const grille = document.querySelector('#drawer-heat-24h').innerHTML;
  assert.strictEqual(
    (grille.match(/<span class="heat-cell ko">/g) || []).length,
    1,
    'la grille du second tiroir doit rester en place',
  );
  assert.strictEqual((grille.match(/<span class="heat-cell ok">/g) || []).length, 1);
});

test('la vue Proxmox montre le type des taches', async (t) => {
  const harnais = await pret(page(t));
  const { document, window } = harnais;

  cliquer(window, document.querySelector('#nav [data-nav="proxmox"]'));
  await harnais.attendre(
    () => document.querySelectorAll('#tasks-list .task').length > 0,
    'la liste des taches est vide',
  );

  const tache = document.querySelector('#tasks-list .task');
  assert.strictEqual(tache.querySelector('.kind').textContent, 'vzdump');
  assert.ok(tache.textContent.includes('noeud-a'), 'le noeud est affiche');
  assert.ok(tache.textContent.includes('root@pam'), 'l utilisateur est affiche');
});

/* ---------------- palette ---------------- */

test('la palette s ouvre et liste services, machines et noeuds', async (t) => {
  const harnais = await pret(page(t));
  const { document, window } = harnais;

  cliquer(window, document.querySelector('#search-btn'));
  await harnais.attendre(() => document.querySelector('#palette').hidden === false, 'la palette ne s est pas ouverte');

  assert.ok(
    document.activeElement === document.querySelector('#palette-input'),
    'le focus doit etre dans le champ de la palette',
  );
  const lignes = document.querySelectorAll('.palette-row');
  assert.strictEqual(lignes.length, 4, 'deux services, une machine et un noeud');
  const texte = document.querySelector('#palette-results').textContent;
  assert.ok(texte.includes('Nextcloud'));
  assert.ok(texte.includes('LXC-Archivage'));
  assert.ok(texte.includes('noeud-a'));
  /* le fond est bloque comme pour le tiroir */
  assert.ok(document.body.classList.contains('modal-open'));
});

test('la palette filtre les resultats', async (t) => {
  const harnais = await pret(page(t));
  const { document, window } = harnais;

  cliquer(window, document.querySelector('#search-btn'));
  await harnais.attendre(() => document.querySelector('#palette').hidden === false, 'la palette ne s est pas ouverte');

  taper(window, document.querySelector('#palette-input'), 'radarr');
  const lignes = document.querySelectorAll('.palette-row');
  assert.strictEqual(lignes.length, 1);
  assert.ok(lignes[0].textContent.includes('Radarr'));

  taper(window, document.querySelector('#palette-input'), 'rien-du-tout');
  assert.ok(document.querySelector('#palette-results').textContent.includes('Aucun resultat'));
});

test('la fleche bas deplace la selection dans la palette', async (t) => {
  const harnais = await pret(page(t));
  const { document, window } = harnais;

  cliquer(window, document.querySelector('#search-btn'));
  await harnais.attendre(() => document.querySelector('#palette').hidden === false, 'la palette ne s est pas ouverte');

  const input = document.querySelector('#palette-input');
  assert.ok(document.querySelectorAll('.palette-row')[0].classList.contains('sel'));

  frappe(window, input, 'ArrowDown');
  const lignes = document.querySelectorAll('.palette-row');
  assert.ok(!lignes[0].classList.contains('sel'));
  assert.ok(lignes[1].classList.contains('sel'));

  frappe(window, input, 'ArrowUp');
  assert.ok(document.querySelectorAll('.palette-row')[0].classList.contains('sel'));
});

test('entree ouvre l application du service selectionne', async (t) => {
  const harnais = await pret(page(t));
  const { document, window } = harnais;

  cliquer(window, document.querySelector('#search-btn'));
  await harnais.attendre(() => document.querySelector('#palette').hidden === false, 'la palette ne s est pas ouverte');

  taper(window, document.querySelector('#palette-input'), 'nextcloud');
  frappe(window, document.querySelector('#palette-input'), 'Enter');

  assert.strictEqual(harnais.etat.ouvertures.length, 1);
  /* l adresse est normalisee par le navigateur avant l ouverture */
  assert.strictEqual(harnais.etat.ouvertures[0].url, 'https://nextcloud.lan/');
  assert.strictEqual(harnais.etat.ouvertures[0].cible, '_blank');
  /* la palette se referme apres le lancement */
  assert.strictEqual(document.querySelector('#palette').hidden, true);
});

test('entree sur un service sans adresse ouvre le tiroir', async (t) => {
  const harnais = await pret(page(t));
  const { document, window } = harnais;

  cliquer(window, document.querySelector('#search-btn'));
  await harnais.attendre(() => document.querySelector('#palette').hidden === false, 'la palette ne s est pas ouverte');

  taper(window, document.querySelector('#palette-input'), 'radarr');
  frappe(window, document.querySelector('#palette-input'), 'Enter');

  await harnais.attendre(
    () => document.querySelector('#drawer').classList.contains('open'),
    'le tiroir ne s est pas ouvert',
  );
  assert.strictEqual(document.querySelector('#drawer-title').textContent, 'Radarr');
  assert.strictEqual(harnais.etat.ouvertures.length, 0, 'aucun onglet ne doit etre ouvert');
});

test('Echap dans la palette ne referme pas le tiroir derriere', async (t) => {
  const harnais = await pret(page(t));
  const { document, window } = harnais;

  cliquer(window, document.querySelector('[data-info="Nextcloud"]'));
  await harnais.attendre(
    () => document.querySelector('#drawer').classList.contains('open'),
    'le tiroir ne s est pas ouvert',
  );

  cliquer(window, document.querySelector('#search-btn'));
  await harnais.attendre(() => document.querySelector('#palette').hidden === false, 'la palette ne s est pas ouverte');

  frappe(window, document.querySelector('#palette-input'), 'Escape');

  assert.strictEqual(document.querySelector('#palette').hidden, true, 'la palette doit etre fermee');
  assert.ok(
    document.querySelector('#drawer').classList.contains('open'),
    'le tiroir ouvert derriere la palette doit rester ouvert',
  );
});

test('Echap referme la palette ouverte seule', async (t) => {
  const harnais = await pret(page(t));
  const { document, window } = harnais;

  cliquer(window, document.querySelector('#search-btn'));
  await harnais.attendre(() => document.querySelector('#palette').hidden === false, 'la palette ne s est pas ouverte');

  frappe(window, document.body, 'Escape');

  assert.strictEqual(document.querySelector('#palette').hidden, true);
  assert.ok(!document.body.classList.contains('modal-open'), 'le fond doit etre libere');
});

/* ---------------- sondage ---------------- */

test('le sondage se reprogramme avec la cadence du serveur', async (t) => {
  const harnais = await pret(page(t));
  const sondages = harnais.sondages();
  assert.strictEqual(sondages.length, 1, 'un seul sondage doit etre arme');
  assert.strictEqual(sondages[0].delai, 10000, 'la cadence du serveur est de 10 secondes');
});

test('le reglage de rafraichissement prime sur la cadence du serveur', async (t) => {
  const harnais = await pret(page(t, { settings: { refresh: 30 } }));
  const sondages = harnais.sondages();
  assert.strictEqual(sondages.length, 1);
  assert.strictEqual(sondages[0].delai, 30000);
});

test('declencher le sondage recharge les donnees sans empiler les intervalles', async (t) => {
  const harnais = await pret(page(t));
  const requetesAvant = harnais.requetes('/api/overview').length;
  const intervallesAvant = harnais.etat.minuteries.filter(
    (entree) => entree.type === 'interval',
  ).length;

  harnais.sondages()[0].fn();
  await harnais.attendre(
    () => harnais.requetes('/api/overview').length > requetesAvant,
    'le sondage n a pas ete rejoue',
  );
  /* le rearmement doit avoir eu lieu : on attend le nouvel intervalle
     avant de verifier qu il n en reste qu un d actif. */
  await harnais.attendre(
    () =>
      harnais.etat.minuteries.filter((entree) => entree.type === 'interval').length >
      intervallesAvant,
    'le sondage n a pas ete reprogramme',
  );

  assert.strictEqual(harnais.sondages().length, 1, 'un seul sondage doit rester arme');
  assert.strictEqual(harnais.sondages()[0].delai, 10000);
});

test('un serveur hors ligne ne laisse qu un message et le sondage continue', async (t) => {
  const harnais = page(t, {
    reponses: { '/api/overview': { statut: 500, corps: { error: 'boom' } } },
  });
  await harnais.attendre(
    () => harnais.document.querySelector('#live-label').textContent === 'hors ligne',
    'le tableau de bord ne signale pas la coupure',
  );
  assert.strictEqual(harnais.document.querySelectorAll('#toasts .toast').length, 1);

  /* un second echec ne doit pas empiler les messages */
  const intervallesAvant = harnais.etat.minuteries.filter(
    (entree) => entree.type === 'interval',
  ).length;
  harnais.sondages()[0].fn();
  await harnais.attendre(
    () => harnais.requetes('/api/overview').length >= 2,
    'le sondage n a pas ete rejoue',
  );
  await harnais.attendre(
    () =>
      harnais.etat.minuteries.filter((entree) => entree.type === 'interval').length >
      intervallesAvant,
    'le sondage ne doit pas etre abandonne apres une erreur',
  );

  assert.strictEqual(harnais.document.querySelectorAll('#toasts .toast').length, 1);
  assert.strictEqual(harnais.sondages().length, 1);
});

/* ---------------- gestion ---------------- */

test('l entree de gestion n apparait que si la configuration est modifiable', async (t) => {
  const lectureSeule = await pret(
    page(t, { reponses: { '/api/config': { corps: { writable: false, path: '/etc/proxydash/proxydash.toml' } } } }),
  );
  assert.ok(
    lectureSeule.document.querySelector('#nav [data-nav="manage"]') === null,
    'la gestion ne doit pas etre proposee quand la configuration est figee',
  );

  const modifiable = await pret(page(t));
  assert.ok(modifiable.document.querySelector('#nav [data-nav="manage"]'), 'la gestion doit etre proposee');
});

test('la vue de gestion liste les applications configurees', async (t) => {
  const harnais = await pret(page(t));
  const { document, window } = harnais;

  cliquer(window, document.querySelector('#nav [data-nav="manage"]'));
  await harnais.attendre(
    () => document.querySelector('#manage-list').querySelectorAll('.manage-row').length > 0,
    'la liste de gestion est vide',
  );

  assert.strictEqual(document.querySelector('#view-manage').hidden, false);
  const lignes = document.querySelectorAll('#manage-list .manage-row');
  assert.strictEqual(lignes.length, 1);
  assert.ok(lignes[0].textContent.includes('Nextcloud'));
  assert.ok(lignes[0].querySelector('[data-edit="Nextcloud"]'));
  assert.ok(lignes[0].querySelector('[data-del="Nextcloud"]'));
});

test('modifier une application ouvre le formulaire rempli', async (t) => {
  const harnais = await pret(page(t));
  const { document, window } = harnais;

  cliquer(window, document.querySelector('#nav [data-nav="manage"]'));
  await harnais.attendre(
    () => document.querySelector('#manage-list').querySelectorAll('.manage-row').length > 0,
    'la liste de gestion est vide',
  );

  cliquer(window, document.querySelector('#manage-list [data-edit="Nextcloud"]'));
  await harnais.attendre(
    () => document.querySelector('#service-form').hidden === false,
    'le formulaire ne s est pas ouvert',
  );

  assert.strictEqual(document.querySelector('#form-title').textContent, 'Modifier Nextcloud');
  assert.strictEqual(document.querySelector('#f-name').value, 'Nextcloud');
  assert.strictEqual(document.querySelector('#f-url').value, 'https://nextcloud.lan');
  assert.strictEqual(document.querySelector('#f-group').value, 'Stockage');
  assert.strictEqual(document.querySelector('#f-target').value, 'https://nextcloud.lan');
  assert.strictEqual(document.querySelector('#f-interval').value, '60');
  assert.ok(document.body.classList.contains('modal-open'));
});

test('enregistrer une application modifiee envoie la mise a jour', async (t) => {
  const harnais = await pret(page(t));
  const { document, window } = harnais;

  cliquer(window, document.querySelector('#nav [data-nav="manage"]'));
  await harnais.attendre(
    () => document.querySelector('#manage-list').querySelectorAll('.manage-row').length > 0,
    'la liste de gestion est vide',
  );
  cliquer(window, document.querySelector('#manage-list [data-edit="Nextcloud"]'));
  await harnais.attendre(
    () => document.querySelector('#service-form').hidden === false,
    'le formulaire ne s est pas ouvert',
  );

  cliquer(window, document.querySelector('#form-save'));
  await harnais.attendre(
    () => harnais.requetes('/api/config/services/Nextcloud').some((requete) => requete.methode === 'PUT'),
    'la modification n a pas ete envoyee',
  );

  const requete = harnais.requetes('/api/config/services/Nextcloud').find((item) => item.methode === 'PUT');
  const corps = JSON.parse(requete.corps);
  assert.strictEqual(corps.name, 'Nextcloud');
  assert.strictEqual(corps.url, 'https://nextcloud.lan');
  /* seuls les champs du formulaire partent */
  assert.ok(!('widgets' in corps), 'les widgets ne doivent pas partir');
  await harnais.attendre(
    () => document.querySelector('#service-form').hidden === true,
    'le formulaire ne s est pas referme',
  );
});

test('supprimer une application demande confirmation avant de suppression', async (t) => {
  const harnais = await pret(page(t));
  const { document, window } = harnais;

  cliquer(window, document.querySelector('#nav [data-nav="manage"]'));
  await harnais.attendre(
    () => document.querySelector('#manage-list').querySelectorAll('.manage-row').length > 0,
    'la liste de gestion est vide',
  );

  cliquer(window, document.querySelector('#manage-list [data-del="Nextcloud"]'));
  await harnais.attendre(
    () => harnais.requetes('/api/config/services/Nextcloud').some((requete) => requete.methode === 'DELETE'),
    'la suppression n a pas ete envoyee',
  );

  assert.strictEqual(harnais.etat.confirmations.length, 1);
  assert.ok(harnais.etat.confirmations[0].includes('Nextcloud'));
});

test('une suppression refusee n efface rien', async (t) => {
  const harnais = await pret(page(t, { confirm: false }));
  const { document, window } = harnais;

  cliquer(window, document.querySelector('#nav [data-nav="manage"]'));
  await harnais.attendre(
    () => document.querySelector('#manage-list').querySelectorAll('.manage-row').length > 0,
    'la liste de gestion est vide',
  );

  cliquer(window, document.querySelector('#manage-list [data-del="Nextcloud"]'));
  await harnais.attendre(
    () => harnais.etat.confirmations.length === 1,
    'la confirmation n a pas ete demandee',
  );

  assert.strictEqual(
    harnais.requetes('/api/config/services/Nextcloud').filter((requete) => requete.methode === 'DELETE').length,
    0,
    'rien ne doit etre supprime sans confirmation',
  );
});

test('exporter la configuration demande le fichier TOML', async (t) => {
  const harnais = await pret(page(t));
  const { document, window } = harnais;

  cliquer(window, document.querySelector('#nav [data-nav="manage"]'));
  await harnais.attendre(
    () => document.querySelector('#manage-list').querySelectorAll('.manage-row').length > 0,
    'la liste de gestion est vide',
  );

  cliquer(window, document.querySelector('#manage-export'));
  await harnais.attendre(
    () => harnais.requetes('/api/config/export').length > 0,
    'la configuration n a pas ete exportee',
  );

  await harnais.attendre(
    () => document.querySelector('#toasts').textContent.includes('Configuration exportee'),
    'la confirmation d export est absente',
  );
  assert.deepStrictEqual(harnais.etat.erreurs, []);
});
