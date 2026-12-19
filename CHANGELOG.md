# Journal des versions

Toutes les changements importants de Proxydash sont notes dans ce fichier.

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

### Corrections

- Les versions precedant un prefixe "v", comme "v0.29.8", sont detectees.
- La declaration XML d'un document n'est plus confondue avec la version du
  produit, ce qui corrige la version affichee de Plex.
- Les applications de la famille Arr acceptent une cle d'API dans l'en-tete
  de la requete de version.
- La memoire utilisee n'est plus dupliquee a chaque appel de l'API.

## 0.7.0 - 18 decembre 2026

### Ajouts

- Importateur Dashy : le tableau de bord remplace Dashy avec la meme
  configuration.
- Notifications par application, resume matinal et rapport mensuel.
- Mode kiosque pour television, page de statut privee etthemique jour/nuit.
- Redemarrage d'une machine depuis la tuile de son application.

## 0.6.0 - decembre 2026

### Ajouts

- Premiere version publique : tuiles, sondes, widgets, historique et
  supervision Proxmox VE.
