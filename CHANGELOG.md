# Journal des versions

Toutes les changements importants de Proxydash sont notes dans ce fichier.

## 1.1.3 - 31 decembre 2026

### Corrections

- Un point de controle (`[[checks]]`) modifie depuis l'interface ne cree
  plus de doublon : son bloc est remplace par l'application correspondante.
  Jusqu'ici la modification ajoutait un bloc `[[services]]` et la tuile
  apparaissait deux fois.
- Un point de controle supprime depuis l'interface disparait vraiment du
  fichier : la suppression ne retirait que les blocs `[[services]]` et
  repondait que rien n'avait ete supprime.
## 1.1.2 - 31 decembre 2026

### Interface

- Le panneau de configuration d'une machine explique un refus : sans jeton
  d'API, il affichait un panneau vide. Il indique desormais le motif du
  refus, par exemple « Jeton API requis : renseignez-le dans Parametres ».

## 1.1.1 - 31 decembre 2026

### Securite

- La configuration d'une machine (`GET /api/guests/{kind}/{vmid}/config`)
  exige de nouveau le jeton d'API. La version 1.1.0 l'avait rendue libre
  comme les autres lectures, alors qu'une configuration de machine peut
  contenir des secrets (mot de passe cloud-init, cles SSH). L'interface
  joint deja le jeton a chaque requete : le panneau de configuration
  fonctionne sans changement.

## 1.1.0 - 31 decembre 2026

### Corrections critiques

- **Modifier une application ne detruit plus ses reglages.** Le serveur
  fusionne la requete avec l'application existante : un champ absent est
  conserve, un champ envoye a `null` est efface. Jusqu'ici, le formulaire
  envoyait `widgets: []`, `tags: []` et `auth: null` et effacait les
  widgets, les tags, le jeton Home Assistant et l'hote Proxmox de
  l'application modifiee. Un nom envoye dans la requete renomme
  l'application au lieu d'en creer une seconde.
- **Le formulaire n'affiche plus un instantane fige.** La liste des
  applications est relue apres chaque enregistrement : modifier deux fois
  de suite la meme application n'annulait plus la premiere modification.
- **Le type de sonde `icmp` reste disponible.** L'option manquait dans le
  formulaire : enregistrer une application sondee en ICMP desactivait sa
  sonde.
- **Les icones ne bloquent plus le tableau de bord.** Une application qui
  ne repond pas gardait la requete ouverte plus de cent secondes et
  saturait les connexions du navigateur : les vues Incidents, Rapport et
  Gestion restaient vides. La recherche d'icone est desormais bornee a six
  secondes, une seule recherche est lancee par application, et un echec est
  memorise trente minutes au lieu d'etre retente a chaque affichage.

### Securite

- `/api/icon` n'interroge plus que les applications declarees : la route
  pouvait servir de relais vers n'importe quelle adresse joignable depuis le
  serveur.
- Les secrets des widgets (en-tete et authentification) sont expurges de la
  liste des applications, comme le mot de passe, le jeton Home Assistant et
  la cle d'API de version.
- Une URL `https://` placee avant une URL `http://` dans un message
  d'erreur est desormais masquee : sa chaine de requete (cle d'API, jeton)
  pouvait apparaitre dans la reponse JSON.
- Les corps de reponse des sondes et des lectures de version sont bornes a
  1 Mo et lus sous le delai configure.
- La comparaison du jeton d'API est faite en temps constant.
- `GET /api/guests/{kind}/{vmid}/config` devient une lecture libre, comme
  le journal d'un noeud.

### Corrections

- Le cluster annonce le bon nombre de noeuds : la reponse de Proxmox
  contient une entree de cluster et une entree par noeud, et l'entree de
  cluster etait comptee comme un noeud.
- Le ticket de session Proxmox est mis en cache une heure au lieu d'etre
  redemande a chaque appel, et il est renouvele une fois quand le cluster
  le refuse.
- Une sonde ignoree (delai non ecoule) n'efface plus l'etat mesure
  precedemment.
- L'historique de disponibilite survit au rechargement de la configuration.
- Les commentaires du fichier de configuration sont conserves quand un bloc
  `[[services]]` est reecrit, et le fichier reste en `0600`.
- Le journal systeme ne se remplit plus de lignes de debogage : le niveau
  par defaut est `info`.

### Interface

- Le rafraichissement automatique est programme meme quand le premier
  chargement echoue.
- Une erreur de lecture des incidents ou du journal d'un noeud est affichee
  au lieu d'un etat vide.
- La touche Echap ne ferme plus le tiroir ouvert derriere la palette.
- Un tiroir ouvert ne peut plus etre ecrase par la reponse d'un autre.
- Sur mobile, la liste dense garde la colonne de disponibilite au lieu de
  masquer toutes les colonnes numeriques.
- Le bouton de theme suit le theme reellement applique en mode auto.
- Le selecteur de rafraichissement propose la valeur du serveur.
- Les libelles du volet de gauche ne sont plus tronques.

### Tests

- 102 tests : fusion du patch, cache negatif des icones, plafond en octets
  du cache, masquage des URL https, decompte des noeuds du cluster.

## 1.0.7 - 19 decembre 2026

### Securite

- Plusieurs jetons sont acceptes pour les ecritures : `server.api_token`
  garde son role de jeton historique, et la nouvelle liste
  `server.api_tokens` ajoute des cles supplementaires. Chaque utilisateur
  dispose ainsi de sa propre cle, a garder dans son coffre-fort et a revoquer
  sans toucher aux autres.
- L'indicateur `protected` de l'API et l'avertissement de demarrage
  tiennent compte des deux sources : le tableau de bord n'est considere
  ouvert que si aucune cle n'est configuree.

## 1.0.6 - 19 decembre 2026

### Interface

- Le coin haut gauche de la tuile accueille une vraie pastille, un disque de
  couleur : vert quand l application est a jour, orange quand une version plus
  recente est publiee. La mention **Up to date** quitte le coin : elle prenait
  la place du nom de l application.
- Seule une mise a jour est signalee dans le titre de la tuile, avec `↑ MAJ`.
  Le libelle **Up to date** reste dans la vue liste et dans le panneau de
  details, qui affiche desormais une ligne **Mise a jour**.

### Corrections

- Nextcloud n affiche plus sa version deux fois : la pastille de version du
  titre et le widget **Version** disaient la meme chose. Un widget nomme
  **Version** est masque des que la tuile affiche deja la version.

## 1.0.5 - 19 decembre 2026

### Interface

- La pastille de mise a jour quitte la ligne du titre et se pose dans le coin
  haut gauche de la tuile. Hors du flux du texte, elle ne peut plus deborder,
  tronquer le nom de l application ni recouvrir l icone.
- Une bande est reservee en haut des tuiles : les icones restent alignees entre
  elles, que la tuile porte une pastille ou non.
- La pastille garde son texte et son infobulle : `Up to date` quand
  l application est a jour, `↑ MAJ` quand une version plus recente existe.

## 1.0.4 - 19 decembre 2026

### Volet de gauche

- Une categorie **Mises a jour** regroupe automatiquement les applications dont
  une version plus recente est publiee. Son nombre suit les mises a jour
  detectees, la pastille passe de l orange quand il y en a.
- Le volet est reordonne : les applications, les mises a jour, le cluster, les
  favoris, les incidents, les problemes, le rapport, la gestion, puis les
  categories. Proxmox VE n'est plus relague en bas de liste.

### Versions

- La pastille verte affiche desormais **Up to date** quand l'application est a
  jour de sa version publiee.
- La version de Vaultwarden est lue sur son point de terminaison public, qui
  annonce la version du serveur.
- La version de Proxmox VE est lue sur le noeud : l API du cluster ne la
  publie pas sur une page lisible sans authentification.

## 1.0.3 - 19 decembre 2026

### Corrections

- Les volumes du cluster sont de nouveau occupes. Les ressources du cluster
  listent les stockages mais sans leur taille : elle est lue sur chaque noeud,
  ou l API renvoie total, utilise, disponible et taux d'occupation.
- La derniere version publiee est lue dans la redirection web des releases
  GitHub, et non dans son API : l'API limite les requetes sans jeton et
  repondait 403, ce qui supprimait le badge de mise a jour de toutes les
  applications. Le flux Atom sert de secours, l API de dernier recours.
- Une pastille verte signale une application a jour, en plus de la pastille
  orange de mise a jour. L'infobulle de la version indique la version
  installee et la derniere version publiee.
- La version de Proxmox VE est lue sur le noeud quand l'API du cluster ne la
  donne pas.

### Outils

- Une seule ligne de configuration suffit pour les applications dont l'API
  est protegee : `version_header = "X-Api-Key: ..."`. La sonde propre a la
  famille est alors envoyee avec la cle.

## 1.0.2 - 19 decembre 2026

### Correction

- `/cluster/status` est lu dans les deux formes renvoyees par Proxmox : une
  entree par noeud sur les versions recentes, un objet unique sur les
  anciennes. La deserialisation directe du tableau echouait, et la vue
  Proxmox VE du tableau de bord annoncait une connexion impossible alors
  que la connexion etait etablie.
- Le nom du cluster et le nombre de noeuds alimentent l interface : le
  cluster, ses noeuds et ses machines s'affichent de nouveau.
- Deux tests couvrent les deux formes de la reponse.
- La banniere « Configurer Proxmox » restait affichee alors que la connexion
  etait etablie : la regle .card qui fixe display l'emportait sur
  l'attribut hidden du navigateur. Une regle [hidden] le rend prioritaire.

## 1.0.1 - 19 decembre 2026

### Connexion a Proxmox VE

- Le tableau de bord est desormais raccorde a un cluster Proxmox VE reel :
  cluster, noeuds, machines virtuelles et conteneurs, demarrage et arret en
  un clic.
- Un compte de service dedie (`proxydash@pve`) est cree avec les roles
  `PVEAuditor` et `PVEVMAdmin`. `PVEAuditor` est indispensable : il porte
  la permission `Sys.Audit` demandee par `/cluster/status`.
- Le role unique ne suffisait pas : `PVEVMAdmin` seul renvoyait une erreur
  403 sur la lecture du cluster.

### Corrections

- Les champs booleens de l'API Proxmox sont desormais lus qu'ils soient
  envoyes comme `true`/`false` ou comme `0`/`1`. Les conteneurs et les
  stockages etaient rejetes au moment de la lecture.
- L'etat du cluster est lu dans les deux formes renvoyees par Proxmox : une
  entree par noeud sur les versions recentes, un objet unique sur les
  anciennes. Le nom du cluster et le nombre de noeuds ne sont plus vides.
- Le nom d'un noeud est reconstruit quand l'API ne le fournit pas.
- La liste des noeuds est une liste de noms comme attendu par l'interface.

### Outils

- `ci/proxmox-setup.sh` prepare et raccorde le cluster en une commande : il
  cree le compte de service, attribue les roles, cree le jeton, puis teste et
  enregistre la connexion. Le mot de passe est demande de facon invisible.
- `ci/proxmox-connect.sh` raccorde un jeton deja cree.

## 1.0.0 - 19 decembre 2026

Premiere version stable de Proxydash. Le tableau de bord est complet, les
donnees ne sont plus perdues, et le service s'arrete quand on le lui demande.

### Tableau de bord

- Une tuile par application auto-hebergee : icone, etat, version, latence,
  disponibilite, widgets, incidents, et redemarrage depuis la tuile.
- Volet gauche sans barre de defilement visible, defilement vertical seul,
  pastilles d'etat et compteurs alignes en colonnes.
- Les favoris passent au-dessus de la gestion des applications.
- Recherche, filtres par etat, categorie et tag, palette de commandes,
  glisser-deposer pour remettre les tuiles dans l'ordre voulu.
- Vues : applications, Proxmox, incidents, rapport, gestion, page de statut
  privee et mode TV (kiosque).
- Theme clair ou sombre automatique, accents, densite, contraste eleve,
  et une interface pensee pour le mobile.

### Supervision

- Sondes HTTP, TCP, DNS et ICMP, avec historique, taux de disponibilite et
  grille de disponibilite par service.
- Version de chaque application detectee seule quand elle l'expose, avec la
  pastille de mise a jour quand une version plus recente est publiee.
- Incidents horodates et durables, heatmap sur 7 jours et sur 24 heures.
- Rapport mensuel de disponibilite, exportable en CSV.
- Alertes webhook (ntfy, Slack, Discord, Gotify), resume matinal et plage
  de silence qui laisse passer les pannes.
- Vue Proxmox VE : noeuds, machines, conteneurs, demarrage et arret en un
  clic. Le tableau de bord reste complet meme sans cluster configure.

### Pilotage par une IA

- Serveur MCP integre sur POST /mcp : 13 outils et une ressource par
  application. Une IA peut inventorier, ajouter, modifier, supprimer et
  reordonner les applications, lire les incidents et la disponibilite, et
  piloter le cluster Proxmox.

### Securite et fiabilite

- Toutes les ecritures passent par un point de controle unique : sans jeton
  valide, elles sont refusees avec un code HTTP 401.
- Les secrets ne quittent jamais le serveur : la liste des applications est
  expurgee de ses mots de passe, jetons et cles d'API.
- Les certificats TLS sont verifies par defaut,VerifyTls au cas par cas.
- Le fichier de configuration est ecrit de facon atomique et seriee, ses
  commentaires sont conserves, et il reste propre apres chaque
  modification.
- Le service s'arrete proprement, et sa fermeture est bornee a huit
  secondes : une connexion de flux ouverte ne peut plus le bloquer.
- Les applications hors ligne ne sont plus comptees comme des pannes, et le
  rapport mensuel ne melange plus les incidents des autres mois.

## 0.8.1 - 19 decembre 2026

### Corrections

- Toute requete qui modifie l'etat passe desormais par un point de controle
  unique : elle est refusee avec un code HTTP **401** quand le jeton est
  absent ou faux. La connexion au cluster Proxmox repondait 200 avec un
  message d'erreur dans le corps, ce qui la rendait indiscernable d'un
  succes pour le navigateur et pour les scripts.
- Le refus est decide avant l'analyse du corps de la requete : le code
  renvoyé ne depend plus de la forme du JSON envoye.
- Le tableau de bord s'arrete enfin quand on lui demande de s'arreter. Une
  connexion de flux SSE ouverte bloquait la fermeture propre : sous systemd
  ou Docker, l'arret se terminait par un signal de destruction.
- La fermeture est bornee a huit secondes, et le flux SSE se referme de
  lui-meme au bout de dix minutes.
- Le manifeste de l'application est desormais servi : le navigateur ne
  signale plus une ressource manquante dans sa console.
- Le fichier de configuration ne gagne plus de lignes vides a chaque
  modification : le nettoyage a removed 166 lignes vides accumulees dans le
  fichier du labo, sans toucher a une seule ligne utile.
- La version de Home Assistant est lue dans la configuration de l'instance
  quand un jeton d'acces long terme est fourni.

### Documentation

- Chiffres de taille et de memoire du README remis a jour d'apres les
  mesures reelles : 3,4 Mo de binaire, environ 10 Mio de RAM en service
  avec 28 applications supervisees.
- Reference de l'API HTTP complete, avec la regle du 401.

## 0.8.0 - 19 decembre 2026

### Ajouts

- Volet gauche refait : plus aucune barre de defilement visible, defilement
  vertical uniquement, pastilles d'etat et compteurs alignes en colonnes.
- Les favoris passent au-dessus de "Gerer les applications" dans la navigation.
- Le volet Proxmox VE reste toujours visible, meme quand aucun cluster
  n'est configure, avec un panneau de configuration et les trois commandes a
  executer sur le noeud.
- Connexion Proxmox depuis l'interface : test de connexion, enregistrement du
  jeton ou de l'identifiant, et application immediate sans redemarrage.
- Deux modes d'authentification Proxmox : jeton d'API et ticket de session
  avec identifiant et mot de passe.
- Detection automatique de la version des applications : sondes propres a
  chaque famille, analyse de la page HTML quand l'API est protegee, et
  comparaison avec la derniere version publiee pour le badge de mise a jour.
- Memoire du tableau de bord affichee dans le pied du volet gauche.
- Export CSV et grille de disponibilite calcules par le serveur.

### Serveur MCP

- Le tableau de bord expose un serveur MCP integre sur POST /mcp : une IA
  peut inventorier les applications, en ajouter, les modifier, les
  supprimer, les reordonner, consulter les incidents et la disponibilite, et
  piloter le cluster Proxmox. 13 outils et une ressource par application.

### Securite

- Toutes les ecritures (configuration, actions Proxmox, serveur MCP) exigent
  le jeton d'API lorsqu'un jeton est configure.
- La liste des applications renvoyee par l'API n'expose plus les secrets :
  mot de passe d'authentification, jeton Home Assistant et cle d'API.
- Un jeton fourni par l'environnement n'est plus perdu au rechargement de la
  configuration.
- Les certificats TLS sont verifies par defaut. Une application a certificat
  auto-signe se declare avec verify_tls = false.
- Les ecritures du fichier de configuration sont serialisees et atomiques :
  deux modifications simultanees ne s'ecrasent plus.

### Corrections

- Les versions precedant un prefixe "v", comme "v0.29.8", sont detectees.
- La declaration XML d'un document n'est plus confondue avec la version du
  produit, ce qui corrige la version affichee de Plex.
- Les applications de la famille Arr acceptent une cle d'API dans l'en-tete
  de la requete de version.
- La memoire utilisee n'est plus dupliquee a chaque appel de l'API.
- Une sonde sans cible ne reste plus en echec permanent, et les reponses 2xx
  ne sont plus comptees comme des pannes.
- Une sonde desactivee n'est plus comptee comme une panne.
- Un passage en panne d'une application non surveillee est desormais detecte.
- Les cles d'API ne sont plus recopiees dans les messages d'erreur.
- Le rapport mensuel ne compte plus les incidents des autres mois, et une
  application sans mesure n'affiche plus 100 % mais un tiret.
- La lecture d'une icone est plafonnee : une page enorme ne peut plus faire
  exploser la memoire.
- Les sondes ne suivent plus les redirections vers une adresse arbitraire.
- Le ping interprete correctement la virgule decimale, les unites et les
  reponses inferieures a la milliseconde, et ne bloque plus la boucle.
- La detection de version ne plante plus sur un texte contenant des accents.
- La fenetre de silence des notifications traverse correctement la nuit.
- Le webhook ntfy conserve son sujet quand l'URL ne se termine pas par "/".
- Le tiroir de detail et les modales gerent le focus, la touche Echap et le
  blocage du defilement de l'arriere-plan.
- Les raccourcis clavier ne se declenchent plus pendant une saisie.
- Un clic dans une tuile n'ouvre plus deux fois l'application.
- Les donnees injectees dans la page ne peuvent plus executer de script.
- Les URL "javascript:" sont refusees, et la couleur d'une categorie est
  validee avant d'etre injectee.
- Le tableau de bord n'est plus reconstruit entierement a chaque sondage.

## 0.7.0 - 18 decembre 2026

### Ajouts

- Importateur Dashy : le tableau de bord remplace Dashy avec la meme
  configuration.
- Notifications par application, resume matinal et rapport mensuel.
- Mode kiosque pour television, page de statut privee et themique jour/nuit.
- Redemarrage d'une machine depuis la tuile de son application.

## 0.6.0 - decembre 2026

### Ajouts

- Premiere version publique : tuiles, sondes, widgets, historique et
  supervision Proxmox VE.
