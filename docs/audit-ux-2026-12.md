# Audit UX et esthétique — MyEasyToolkit (outil et site)

16 décembre 2026 · version auditée : outil 0.1.8 (`main` @ 2b6b6fc), site en production www.myeasytoolkit.com (branche `www` @ 47562be).

Ce document liste des **problèmes et des objectifs**, pas des maquettes. Les pistes indiquées servent à cadrer la refonte ; le choix des solutions revient à l'équipe qui la mènera.

## Méthode

- **Outil** : compilation de la 0.1.8, puis pilotage réel dans un pseudo-terminal (120×34, 100×30, 80×24) sur un dossier d'exemple et sur le dépôt public `community-scripts/ProxmoxVE`. Chaque constat ci-dessous a été observé à l'écran ou lu dans le code (`src/main.rs`, `src/console.rs`).
- **Site** : revue de design isolée (heuristiques, personas, parcours) et revue instrumentée isolée (détecteur impeccable, navigateur, contrastes, cibles tactiles), puis synthèse.

---

## 1. L'outil dans le terminal

### Verdict

L'outil est **sûr et soigné sur le fond** (confirmation avant exécution, identifiants jamais en clair, descriptions filtrées des séquences de contrôle, console PTY intégrée, raccourcis et souris testés), mais **l'usage principal est pénible** : trouver un script dans un vrai dépôt. Le dossier `ct/` de ProxmoxVE contient 748 éléments, l'écran en montre 13, et il n'existe ni recherche, ni saut de page, ni Début/Fin. L'interface consacre ensuite plus de la moitié de l'écran à de la structure (cadres, panneaux vides, rappels), pour un rendu monochrome où tout a le même poids.

**Score heuristique (Nielsen) : 16/40 — « Poor »**

| # | Heuristique | Note | Raison principale |
|---|---|---|---|
| 1 | Visibilité de l'état | 1 | Aucun indicateur pendant un chargement réseau : l'écran se fige jusqu'à 20 s. Pas de position dans une longue liste. |
| 2 | Langage de l'utilisateur | 2 | Libellés clairs, mais « Compatibles », « Emplacement », « [Maj] » (= Actualiser, confondu avec la touche Maj) et erreurs brutes en anglais. |
| 3 | Contrôle et liberté | 2 | Annulations présentes, mais Échap quitte l'application sans confirmation et « Vider » efface la sélection sans retour possible. |
| 4 | Cohérence | 2 | Trois notations de raccourci (`[t Filtre]`, `[Lancer x]`, `(e)`), cadres arrondis et carrés mélangés, ← signifie « dossier parent » ou « source précédente » selon la zone. |
| 5 | Prévention des erreurs | 2 | Confirmation systématique, mais impossible de voir le code avant d'exécuter, bouton par défaut sur « Exécuter », ↓ en fin de liste saute sur « Lancer ». |
| 6 | Reconnaître plutôt que mémoriser | 2 | Barre d'aide contextuelle utile ; `o`, `r`, `c`, `e`, `t`, `i`, `1/2/3`, Maj+PgUp ne sont visibles nulle part dans l'outil. |
| 7 | Efficacité et raccourcis | 1 | Ni recherche, ni PgUp/PgDn/Début/Fin dans la liste, ni favoris, ni historique des sources. |
| 8 | Esthétique et sobriété | 1 | En 80×24, la liste occupe 7 lignes sur 24 ; panneaux vides ou redondants ; aucune hiérarchie de couleur. |
| 9 | Récupération après erreur | 2 | L'adresse reste modifiable après une erreur, mais les messages sont bruts (`error sending request`, `code de sortie : 3`). |
| 10 | Aide et documentation | 1 | Pas d'écran d'aide, `--help` sur deux lignes, guide complet en français seulement. |

### Forces à préserver

1. **La sécurité d'exécution** : confirmation avant chaque script, politique PowerShell limitée au processus, identifiants HTTP uniquement en HTTPS, descriptions limitées et nettoyées. C'est un vrai différenciant ; la refonte ne doit rien en retirer.
2. **La parité clavier/souris** déjà travaillée et couverte par des tests (focus explicite, boutons cliquables, raccourcis numériques des sources).
3. **La console intégrée** (PTY, saisie, historique de 10 000 lignes) et **la sélection ordonnée persistante** entre dossiers et sources, qui permet de composer une série de scripts.

### Problèmes prioritaires

Sévérité : **P0** bloque l'usage, **P1** gêne fortement, **P2** agace, **P3** finition.

| ID | P | Constat (preuve) | Impact | Piste |
|---|---|---|---|---|
| T1 | P0 | **Aucune recherche ni saut rapide.** `ProxmoxVE/ct/` : 748 éléments, 13 visibles. PgUp/PgDn font défiler la *description*, pas la liste ; Début/Fin ne font rien ; la molette avance d'une ligne. | Atteindre `wireguard.sh` demande des centaines d'appuis. Le cas d'usage mis en avant dans le README est quasi inutilisable. | Filtre incrémental (`/` ou frappe directe), éventuellement approximatif, sur le dossier courant puis sur tout le dépôt ; PgUp/PgDn/Début/Fin dans la liste. |
| T2 | P0 | **Interface figée pendant le réseau.** `repo.fetch()` est appelé de façon synchrone dans la boucle d'événements (`main.rs:379-390`), avec un délai maximal de 20 s. Au lancement avec une URL, rien n'est affiché avant la fin du chargement. | L'utilisateur ne sait pas si l'outil a planté ; impossible d'annuler. | Chargement en arrière-plan avec indicateur, annulation par Échap, cache des listes déjà vues. |
| T3 | P1 | **Impossible de lire le script avant de l'exécuter.** Le README demande d'« ouvrir et relire le code à sa source », donc de quitter l'outil. La confirmation n'affiche que le chemin (coupé en plein mot). | La seule étape de sécurité réelle (relire le code) est renvoyée hors de l'outil ; la confirmation devient un réflexe « Entrée, Entrée ». | Aperçu du code dans l'outil (panneau ou plein écran, coloration simple), visible avant et dans la confirmation : taille, interpréteur, source, premières lignes. |
| T4 | P1 | **Échap quitte immédiatement l'application** (`main.rs:893`), même avec une sélection en cours, qui est perdue. Même chose dans la saisie d'adresse quand aucun dossier n'est encore ouvert. | Échap est le réflexe « annuler / revenir » dans un terminal : perte de travail fréquente. | Échap = revenir ou annuler ; quitter seulement avec `q`, avec confirmation si une sélection existe. |
| T5 | P1 | **Densité et hiérarchie.** En 80×24 : en-tête, sources, emplacement (3 lignes), filtre, description (5), barre de série (2) et pied (2) prennent 17 lignes ; la liste en garde 7. En 120×34, le panneau « Sélection » et le panneau « Description » sont vides la plupart du temps ; « Élément actif » répète la ligne surlignée. | On voit peu de contenu et beaucoup de cadres ; rien n'indique où regarder. | Revoir la grille : liste comme zone principale, aperçu/description à droite quand la largeur le permet, en-tête et chemin sur une ligne, barre d'état unique en bas. |
| T6 | P1 | **Aucune couleur.** L'interface n'utilise que gras, souligné et vidéo inverse (choix documenté pour la compatibilité). | Dossiers, scripts, sélection, focus, erreurs et succès ont tous le même poids ; l'écran paraît terne et daté. | Utiliser les 16 couleurs ANSI nommées (elles suivent le thème clair ou sombre du terminal), avec repli monochrome via `NO_COLOR` et le mode ASCII existant. |
| T7 | P1 | **Aide introuvable dans l'outil.** Pas de touche `?`, `--help` minimal, une dizaine de raccourcis non affichés. Tout le guide d'usage est en français. | Les fonctions existantes restent invisibles ; un anglophone est perdu. | Écran d'aide `?` généré depuis la table des raccourcis ; `--help` complet ; interface et aide traduites (au moins FR/EN). |
| T8 | P2 | **Erreurs brutes.** `Connexion impossible : error sending request` pour un domaine inexistant ; `code de sortie : 3` sans nom de script ; échec affiché deux fois (console « Échec (code 3) » puis fenêtre « Information » à fermer). | Pas de cause ni de solution ; un appui de trop après chaque échec. | Messages avec cause probable et action ; une seule fin d'exécution, avec choix « Revenir / Relancer / Voir la sortie ». |
| T9 | P2 | **Navigation clavier surprenante.** ↓ sur le dernier élément part sur « [Lancer] » (un Entrée ouvre alors la confirmation de série) ; ↑ sur le premier part sur les sources ; au démarrage le focus est sur les sources, pas sur la liste. | En tenant ↓ on sort de la liste sans le voir ; il faut un appui de plus pour commencer. | Liste qui bute (ou boucle) aux extrémités, Tab pour changer de zone, focus initial sur la liste. |
| T10 | P2 | **Pas d'entrée « .. »** dans un sous-dossier ; le retour passe par ←, Retour arrière ou le bouton « [Retour] » en bas de l'écran. Pas de fil d'Ariane cliquable. | Le retour n'est pas découvrable à la souris là où on regarde. | Ligne « .. » en tête de liste et chemin cliquable par segment. |
| T11 | P2 | **Résumé de description coupé au milieu** : « Sauvegarde le do… personnel vers un disque externe. » (`compact_location`, conçu pour les chemins, est réutilisé pour du texte). | Phrase illisible. | Couper en fin de texte. |
| T12 | P2 | **Fichiers masqués sans le dire.** `inventaire-windows.ps1` disparaît si PowerShell est absent ; le titre annonce « 5 élément(s) » sans signaler les éléments filtrés. | L'utilisateur croit que le script n'existe pas. | Compteur « 1 script masqué (PowerShell absent) » et libellé de filtre compréhensible. |
| T13 | P2 | **Console d'exécution** : en-tête avec le chemin complet tronqué à droite (`…/demo-scripts/sauv`), pas de durée, pas de journal enregistrable ; en série, la sortie d'un script remplace celle du précédent et le bilan ne détaille que la dernière erreur. | Difficile de savoir ce qui a tourné et ce qui a échoué. | Nom du script en tête, durée, bilan par script, enregistrement optionnel de la sortie. |
| T14 | P3 | **Notations et styles incohérents** : `[t Filtre]`, `[Lancer x]`, `Arrêter si erreur (e)`, `[Maj]` en largeur réduite ; cadres arrondis pour les panneaux, carrés pour les fenêtres ; légende des icônes dans le titre de la liste. | Aspect bricolé. | Une seule grammaire de raccourcis et de boutons, documentée. |
| T15 | P3 | **Emoji 📁 📜 📄** dont la largeur varie selon le terminal (décalages observés dans les captures). | Colonnes qui se décalent. | Glyphes d'une colonne par défaut, emoji ou Nerd Font en option. |

### Souris

La souris fonctionne, mais chaque zone cliquable est codée en coordonnées fixes (`mouse()`, `main.rs:1933-2179`), recalculées à la main pour chaque largeur. Conséquences : clic simple qui ouvre un dossier mais « focalise puis ouvre » un script, case à cocher limitée aux colonnes 2 à 6, pas de survol, pas de double-clic, pas de défilement de la liste par la barre. Toute modification de libellé risque de casser un clic. La refonte doit dériver les zones cliquables du rendu lui-même.

### Fonctionnalités à ajouter

**Indispensables** (elles conditionnent l'usage réel)
- **Mise à jour intégrée `myeasytoolkit update`**, demandée en priorité (détail ci-dessous).
- Recherche / filtre incrémental (T1).
- Aperçu du code du script (T3).
- Chargements asynchrones avec indicateur et annulation (T2).
- Écran d'aide et interface bilingue (T7).

**Très utiles**
- **Sources mémorisées** : favoris et dernières sources, rouverts au démarrage ; fichier de configuration (`~/.config/myeasytoolkit/`).
- **Exécution avec élévation** : beaucoup de scripts d'administration (dont ProxmoxVE) exigent root ; aujourd'hui il faut relancer tout l'outil avec `sudo`.
- **Arguments et variables d'environnement** à passer au script au moment de la confirmation.
- **Gestion de la file** : réordonner, retirer un élément, voir la file en largeur réduite (aujourd'hui l'ordre se change en décochant puis recochant).
- **Journal d'exécution** : historique des scripts lancés, code de sortie, durée, sortie enregistrable.
- **GitHub** : branche, sous-dossier et URL `tree/…` acceptés ; jeton facultatif pour les dépôts privés et la limite de 60 requêtes/heure.

**Plus tard**
- Thèmes, Nerd Font, mode compact.
- Mode non interactif (`myeasytoolkit run <url>`), utile en automatisation.

### Mise à jour intégrée (priorité demandée)

**Constat**
- Debian et Ubuntu : `apt upgrade` met l'outil à jour. macOS, Windows et Linux hors APT : aucune commande de mise à jour, aucun signal qu'une version existe. La seule méthode est de relancer la commande d'installation, et ni l'outil, ni le README, ni le site ne le disent. Exemple réel : le Mac de développement exécute encore la 0.1.5 depuis `~/.local/bin` alors que la 0.1.8 est publiée.
- Les installateurs (`installers/install.sh`, `install.ps1`) vérifient une somme SHA-256 téléchargée sur le même serveur que le binaire : c'est un contrôle d'intégrité, pas une preuve d'authenticité.
- Au moment de l'audit, un prototype non intégré (manifeste signé OpenPGP, refus des retours arrière) laissait ouverts la rotation des clés, l'écriture atomique, la licence LGPL de Sequoia et le format de manifeste. `myeasytoolkit update` a suivi une autre voie ; le prototype a été retiré du dépôt et reste lisible dans l'historique (`d891868`).

**Besoin** : une commande `myeasytoolkit update`, comme `rustup update`, `uv self update` ou `deno upgrade`, qui met l'outil à jour sur toutes les plateformes.

**Critères d'acceptation pour la refonte**
1. **Respect du gestionnaire de paquets** : un binaire installé par APT (`/usr/bin`, géré par dpkg) n'est jamais remplacé par l'outil. La commande affiche ou propose la commande APT. Seules les installations directes (`~/.local/bin`, `%LOCALAPPDATA%\MyEasyToolkit\bin` ou `MET_INSTALL_DIR`) sont mises à jour en place.
2. **Consultation sans installation** : `myeasytoolkit update --check` compare la version installée à la version publiée et renvoie un code de sortie exploitable dans un script.
3. **Remplacement sûr** : téléchargement à côté, vérification, puis renommage atomique. Sous Windows, l'exécutable en cours est renommé avant d'être remplacé. L'ancienne version est conservée pour revenir en arrière.
4. **Vérification** au moins équivalente à l'installateur et, idéalement, une signature vérifiée avec une clé publique intégrée au binaire (voir la décision ci-dessous).
5. **Signal dans l'interface** : la TUI indique discrètement qu'une version est disponible (vérification en arrière-plan, au plus une fois par jour, désactivable), sans jamais installer automatiquement.
6. **Erreurs utiles** : dossier non inscriptible, réseau absent ou version déjà à jour donnent un message clair et la commande à lancer.
7. **Documentation** : une section « Mettre à jour » par plateforme sur le site et dans le README.

**Décisions à prendre**
- **Niveau de confiance de la v1.** (a) Même niveau que l'installateur (HTTPS et SHA-256) : livrable rapidement, sans régression par rapport à aujourd'hui. (b) Signature vérifiée dès la v1 : la CI signe déjà les paquets Debian ; il faudrait signer aussi les archives macOS et Windows, puis choisir le vérificateur intégré (OpenPGP avec la clé existante, ou une signature plus légère dédiée aux binaires). Recommandation : (b) limité à la signature des archives, en reportant le catalogue anti-retour arrière.
- **Syntaxe** : `myeasytoolkit update` comme forme principale. L'argument positionnel actuel attend une URL de dépôt : il faut réserver le mot `update` et décider si `--update` est aussi accepté.
- **Gestionnaires natifs** : publier aussi un tap Homebrew et un manifeste winget permettrait `brew upgrade` et `winget upgrade` sans code supplémentaire dans l'outil, sans remplacer `update` pour les installations directes.

### Dette qui freine la refonte

- `src/main.rs` fait 3 523 lignes : état, saisie, rendu, souris et tests y sont mélangés. Il faut séparer état, vue, saisie et zones cliquables avant de changer la mise en page.
- Les coordonnées de clic sont dupliquées entre `draw()` et `mouse()` (le document `docs/interface-terminal.md` le relève déjà).
- Les tests existants (focus, souris, largeurs) sont précieux : ils doivent être adaptés, pas supprimés.

---

## 2. Le site www.myeasytoolkit.com

> **Attention, la branche en ligne n'est pas `main`.** La production est construite depuis `origin/www`, qui diverge de `main` (9 fichiers, dont la section « Guide APT » absente de `main`). Le dépôt compte aussi plus de 40 branches distantes `codex/…` et `claude/…`. Il faut réconcilier `www` et `main` avant la refonte.

### Verdict

Le site est **propre, rapide et discipliné** : 99 Ko sans image, aucune erreur console, contrastes conformes en clair et en sombre, focus visible partout, bouton Copier exemplaire (retour visuel, annonce accessible, repli si le presse-papiers est refusé). Son objet signature, la fenêtre de terminal dessinée avec les vrais libellés de l'outil, est réussi.

En revanche, il **montre l'outil sans le faire fonctionner**, demande d'exécuter `curl … | bash` (avec `sudo` sous Debian) avant de dire qui publie, sous quelle licence et en quelle version, et coupe son propre parcours avec un manuel de maintenance APT. La structure (titre centré, carte d'installation, grille de garanties, trois étapes, bande finale) est le gabarit standard des outils de développement.

**Score heuristique : 24/40 — « Acceptable »** (outil : 16/40).

| # | Heuristique | Note | Raison principale |
|---|---|---|---|
| 1 | Visibilité de l'état | 3 | Rien n'indique quoi faire après la copie. |
| 2 | Langage de l'utilisateur | 2 | Titre générique, jargon (Apache, Basic, Bypass, trousseau), machine cible jamais nommée. |
| 3 | Contrôle et liberté | 2 | Aucune installation sans pipe, aucune désinstallation hors APT. |
| 4 | Cohérence | 3 | Trois styles de lien, deux traitements de commande, page EN pour un outil en français. |
| 5 | Prévention des erreurs | 2 | Commande non expliquée, consignes contradictoires sur les droits administrateur. |
| 6 | Reconnaissance | 3 | L'exemple ProxmoxVE est enterré en gris. |
| 7 | Efficacité | 2 | Ni Homebrew, ni winget, ni téléchargement direct, ni lien d'évitement. |
| 8 | Esthétique | 3 | Système visuel tenu ; le Guide APT et les séries « 1-2-3 » cassent le rythme. |
| 9 | Récupération | 2 | Aucun dépannage (PATH, nouveau terminal, architecture). 404 vide. |
| 10 | Aide | 2 | Liens « Documentation » vers le README anglais, même depuis `/fr`. |

### Forces à préserver

1. **L'illustration du terminal**, fidèle aux libellés réels et recomposée en disposition étroite sur mobile au lieu d'être réduite.
2. **La carte d'installation** : détection de plateforme, copie avec retour et gestion d'échec, lisible sans JavaScript.
3. **La discipline du système** (`DESIGN.md`) : une seule couleur d'action, ombres réservées à deux objets, chasse fixe réservée au code, mode sombre propre.

### Problèmes prioritaires

| ID | P | Constat | Piste |
|---|---|---|---|
| S1 | P1 | **Démonstration statique.** Le parcours réel (naviguer, cocher, confirmer, voir la console) n'est jamais montré ; le moment de valeur, la sortie du script, est absent. | Animer l'illustration existante (boucle courte, pause, état final si mouvement réduit), voire la rendre jouable au clavier. |
| S2 | P1 | **Commande non expliquée.** Rien ne dit ce que fait l'installateur (dépôt APT avec `sudo` sous Debian/Ubuntu, `~/.local/bin` ailleurs, PATH utilisateur modifié sous Windows). Aucun lien vers `install.ps1`. `install.sh` servi fait 700 lignes, dont environ 650 de Python. | « Ce que fait cette commande » par plateforme, lien « Lire le script ». |
| S3 | P1 | **Consignes contradictoires** : « collez la commande » contre « ouvrez un terminal avec les droits administrateur et installez Python 3, curl et gpgv » ; « droits de votre session » alors que l'installateur appelle `sudo`. | Une seule consigne par plateforme, exacte. |
| S4 | P1 | **Aucune alternative au pipe** : ni APT manuel avec empreinte de clé, ni binaire et somme de contrôle à télécharger, ni Homebrew, winget ou Scoop. | Onglet ou lien « Autres méthodes ». |
| S5 | P1 | **Identité et maturité absentes** : ni éditeur (TWT Cloud), ni licence GPL-3.0, ni version, ni statut de préversion, ni changelog, ni lien Sécurité. L'illustration affiche `v0.1.5` en dur. | Ligne de confiance sous l'installation et dans le pied de page ; version injectée au build. |
| S6 | P1 | **Page anglaise pour un outil en français** : interface, messages de l'installateur et guide d'usage sont en français ; seule une mention en petit le signale. | Localiser l'outil, ou l'annoncer clairement avant la copie. |
| S7 | P1 | **Le Guide APT coupe la vente** : réparer et purger s'intercalent entre les garanties et « Démarrer », avec une numérotation 1-2-3 trompeuse. | Page ou bloc replié « Maintenance Debian/Ubuntu ». |
| S8 | P1 | **Machine cible jamais nommée** : un débutant Proxmox peut installer l'outil sur son PC alors que les scripts doivent tourner sur l'hôte. | Une phrase : « Installez-le sur la machine où les scripts doivent s'exécuter. » |
| S9 | P1 | **Aucune mise en garde sur les scripts tiers** alors que la page met en avant `community-scripts/ProxmoxVE` ; « Vous gardez la main » peut se lire comme « c'est sûr ». | Garantie honnête : l'outil confirme, il ne vérifie pas le contenu. |
| S10 | P2 | **Rien après la copie** : pas de « lancez `myeasytoolkit` », pas de dépannage (PATH macOS, nouveau terminal Windows, architecture). | Ligne « Ensuite » et « Un problème ? ». |
| S11 | P2 | **Mise à jour et désinstallation absentes** hors APT. | Sections « Mettre à jour » et « Désinstaller » par plateforme (lien avec `myeasytoolkit update`). |
| S12 | P2 | **Liens « Documentation » vers le README anglais** depuis `/fr` ; le guide détaillé (`docs/usage.fr.md`) n'est pas lié. | Liens selon la langue, libellés exacts. |
| S13 | P2 | **Titre générique** : « Vos scripts, en un seul endroit » décrit un rangement ; le produit est un lanceur. Le slogan du pied de page (« Le navigateur de scripts pour le terminal ») est plus juste. | Titre qui nomme l'action. |
| S14 | P2 | **Priorités mobiles inversées** : le premier écran propose une commande inutilisable sur téléphone, coupée avant `bash` ; la démo arrive en police de 10,9 px ; aucun menu ; page de 8 700 px. | Sur mobile : démo d'abord, partage du lien, puis la commande. |
| S15 | P2 | **Aucun aperçu au partage** (`og:image`, carte Twitter). | Image 1200×630 par langue. |
| S16 | P2 | **Cohérence** : trois styles de lien, commandes APT sans bouton Copier, appel final sans commande, boutons Copier inertes sans JavaScript. | Un seul composant « commande à copier » et un seul style de lien d'action. |
| S17 | P2 | **Infrastructure** : pas de HSTS ni de CSP ; ressources `/_astro/*` versionnées servies en `max-age=0` ; 404 au corps vide ; racine `www.` toujours en français, sans détection de langue ; `myeasytoolkit.com/` fait deux redirections. | HSTS, cache long des ressources versionnées, page 404, négociation de langue. |
| S18 | P3 | **Accessibilité et finition** : pas de lien d'évitement ; onglets de plateforme sans navigation aux flèches ; focus à 2,9:1 dans la bande finale ; `lang="fr"` sur des libellés anglais ; vitrine sans titre ; cibles FR/EN de 31×28 px ; espaces insécables manquants ; ancres françaises sur `/en` ; architectures prises en charge non affichées. | Passe de finition. |

Le rapport détaillé du site compte 34 constats. L'instantané est conservé dans `MyEasyToolkit.com/.impeccable/critique/`.

---

## 3. Entre l'outil et le site

1. **Le site promet plus de finition que l'outil n'en livre.** La page est moderne, cobalt et typographiée ; l'outil est monochrome et chargé. La refonte de la TUI doit réduire cet écart, et l'identité doit se reconnaître d'un support à l'autre.
2. **L'illustration va dériver.** Elle affiche déjà `v0.1.5` et coupe les URL autrement que l'outil. Si la TUI change, chaque écran du site devient faux. Piste : générer les écrans du site depuis le rendu réel de l'outil (le `TestBackend` de Ratatui sait déjà produire une grille de cellules) pour garantir la fidélité.
3. **Une seule langue de part et d'autre.** Site FR/EN, outil et guide en français seulement, README anglais qui renvoie au guide français.
4. **La mise à jour n'existe nulle part** : ni commande, ni signal dans l'outil, ni section sur le site.
5. **Le cas d'usage phare, ProxmoxVE, est le plus mal servi** : 748 scripts sans recherche dans l'outil, exemple enterré sur le site, aucune mention de la machine cible ni des droits root.

---

## 4. Décisions

Prises par William le 16 décembre 2026 :

1. **Ordre** : l'outil d'abord. Le site suit et reprend le nouvel écran de l'outil dans son illustration.
2. **Identité visuelle de la TUI** : les 16 couleurs ANSI nommées, qui suivent le thème clair ou sombre du terminal, avec un repli monochrome (`NO_COLOR`, `TERM=dumb`, mode ASCII).
3. **Langue** : outil bilingue français et anglais (interface, aide, messages des installateurs, guide), langue choisie selon le système.
4. **`myeasytoolkit update`** : signature vérifiée dès la v1. Les archives macOS et Windows sont signées en CI ; l'outil vérifie la signature avec une clé publique intégrée. Le catalogue anti-retour arrière peut venir ensuite.

Encore ouvertes :

5. **Branche de base du site** : réconcilier `www` et `main` avant la refonte du site.
6. **Contraintes à conserver** : terminaux sans couleur, mode ASCII, raccourcis existants (ou leur migration annoncée), tests actuels adaptés plutôt que supprimés.
