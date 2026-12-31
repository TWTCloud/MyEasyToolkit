# Utiliser MyEasyToolkit

[English version](usage.en.md)

MyEasyToolkit parcourt des dossiers de scripts dans le terminal, montre leur code et les lance après confirmation. Tout est accessible au clavier, et à la souris lorsque le terminal la prend en charge.

```bash
myeasytoolkit
myeasytoolkit https://github.com/community-scripts/ProxmoxVE
```

`myeasytoolkit update` met l’outil à jour hors APT ; voir le [guide de mise à jour](mise-a-jour.md). Pour ouvrir un hôte HTTP nommé `update`, indiquez son adresse complète : `https://update/`.

Sans adresse, l’outil rouvre la source ouverte le plus récemment. Il ouvre le dossier courant si l’historique est vide. `myeasytoolkit --help` résume les options et les raccourcis. Appuyez sur `?` pour consulter la même aide dans l’outil.

## Choisir une source

Les trois sources sont en haut de l’écran. Cliquez dessus ou utilisez `1`, `2` et `3` :

- **Local** : le dossier dans lequel vous avez lancé l’outil. Vous pouvez remonter jusqu’à la racine du disque.
- **HTTP** : un index de fichiers HTTP(S) de type Apache. L’adresse préremplie peut être modifiée pour utiliser `http://` si nécessaire.
- **GitHub** ouvre un dépôt sur sa branche par défaut, ou une branche et un dossier précis avec un lien se terminant par `/tree/branche/dossier`. Par exemple, `https://github.com/community-scripts/ProxmoxVE/tree/main/ct` ouvre `ct` sur `main`. Collez les liens dont la branche comporte des barres obliques tels que GitHub les fournit. GitHub limite les requêtes sans authentification à 60 par heure. Quand la liste atteint 1 000 éléments, l’outil utilise l’API Git Trees pour obtenir le dossier complet.

Pour un dépôt privé, définissez la variable d’environnement facultative `MET_GITHUB_TOKEN` avant de lancer l’outil. Un jeton GitHub à permissions fines requiert l’accès en lecture au **contenu** de ce dépôt. L’outil l’utilise uniquement pour les requêtes HTTPS à l’API GitHub. Il garde le jeton en mémoire et l’exclut de l’environnement des scripts.

`o` modifie l’adresse d’un dépôt distant. Une erreur laisse l’adresse modifiable et indique sa cause.

Une animation et la durée écoulée signalent les chargements distants. `Échap` rend la main immédiatement. Une requête déjà envoyée se termine en arrière-plan et l’outil ignore sa réponse. Un dossier distant déjà ouvert revient sans nouvelle demande. `r` l’actualise.

### Sources mémorisées

Appuyez sur `f` ou cliquez sur **Favoris** (affiché `*` dans un terminal étroit) pour voir les favoris et les 12 dernières sources. Sélectionnez une ligne avec les flèches et appuyez sur `Entrée`, ou ouvrez-la en cliquant sur la ligne sélectionnée. Appuyez sur `a` ou cliquez sur **Ajouter ce dossier** pour mettre en favori le dossier derrière la fenêtre. Sélectionnez un favori marqué d’un `*` et appuyez sur `d` ou cliquez sur **Retirer le favori** pour le retirer des favoris.

L’historique est mis à jour lorsqu’une source s’ouvre avec succès. Le bouton **Local** ou `1` ouvre le dossier de travail. Pour passer outre l’historique depuis la ligne de commande, indiquez une adresse au démarrage.

| Système | Fichier de configuration |
| --- | --- |
| Linux | `$XDG_CONFIG_HOME/myeasytoolkit/sources.json`, avec `~/.config/myeasytoolkit/sources.json` par défaut |
| macOS | `~/Library/Application Support/myeasytoolkit/sources.json` |
| Windows | `%APPDATA%\MyEasyToolkit\sources.json` |

Le fichier contient les adresses des dossiers. Connectez-vous de nouveau lorsqu’une source protégée demande des identifiants.

## Trouver un script

| Touche | Action |
| --- | --- |
| `↑` `↓` | Parcourir la liste ; elle s’arrête à ses extrémités |
| `Pg↑` `Pg↓` | Avancer d’une page |
| `Début` `Fin` | Aller au début ou à la fin |
| `Entrée` ou `→` | Ouvrir le dossier, ou lire le script |
| `←` ou `Retour arrière` | Remonter au dossier parent |
| `/` | Chercher dans le dossier, puis plus loin |
| `t` | Tout voir, ou seulement les scripts compatibles |
| `r` | Actualiser |
| `Tab` et `Maj+Tab` | Passer d’une zone à l’autre ; les flèches choisissent ensuite un élément de la zone |
| `Échap` | Annuler, effacer la recherche ou revenir en arrière |
| `q` | Quitter ; une confirmation est demandée si des scripts sont cochés |
| `Ctrl+C` | Quitter sans confirmation ; pendant une exécution, interrompre le script |

La recherche filtre la liste pendant la saisie, sur le nom des éléments du dossier ouvert. Plusieurs mots affinent le résultat, dans n’importe quel ordre. `Entrée` ouvre l’élément surligné, `Tab` rejoint la liste en gardant le filtre, `Échap` efface la recherche sans perdre l’élément trouvé.

La dernière ligne de la liste propose de chercher plus loin ; quand le dossier ne donne aucun résultat, `Entrée` suffit :

- **Local** : le dossier ouvert et ses sous-dossiers. Les dossiers cachés (`.git`, par exemple) et les liens ne sont pas parcourus.
- **GitHub** : toute la branche choisie, en une seule demande, quel que soit le dossier ouvert.
- **HTTP** : non proposé, car il faudrait demander chaque dossier au serveur.

Chaque résultat affiche alors son chemin, qui compte dans la recherche : `vpn wire` ou `vpn/wire` trouve `reseau/vpn/wireguard.sh`. « Recherche incomplète », en bas à droite, signale un dossier illisible ou une limite atteinte : 50 000 éléments en local, celle de GitHub pour un très grand dépôt.

À la souris, un clic surligne une ligne et un second clic l’ouvre. La case, la ligne « .. », chaque partie du chemin, la barre de défilement et toutes les commandes affichées sont cliquables.

Par défaut, seuls les dossiers et les scripts dont l’interpréteur est présent sont affichés : Bash pour `.sh`, PowerShell pour `.ps1`. Les éléments masqués sont comptés en bas à droite, avec la raison. Ce filtre vérifie la présence de l’interpréteur, pas la compatibilité des commandes du script avec votre système. `.htaccess` et `.htpasswd` restent toujours masqués.

## Lire, puis exécuter

`Entrée` ouvre un script sur son code : numéros de ligne, taille, interpréteur et adresse d’origine. Les lignes longues continuent à la ligne suivante pour que rien ne sorte de l’écran, et les caractères invisibles qui pourraient tromper la lecture sont signalés. À partir de 100 colonnes, l’aperçu s’affiche aussi à côté de la liste ; le code d’un script distant n’est téléchargé que lorsque vous l’ouvrez.

`x` exécute le script affiché. `Entrée` revient en arrière : appuyer plusieurs fois dessus ne lance jamais rien. Le script s’exécute avec les droits de votre compte ; relisez-le et vérifiez sa provenance. Si un script local change après sa lecture, l’outil vous le fait relire.

Les scripts locaux s’exécutent depuis leur emplacement d’origine. Les scripts distants sont téléchargés un par un dans un dossier temporaire privé : un script qui dépend d’autres fichiers du dépôt doit les récupérer lui-même. Les autres types de fichiers peuvent être lus, pas exécutés.

### Saisir les arguments et variables d’environnement

Dans la confirmation du script, appuyez sur `a` ou cliquez sur **Options**. Ajoutez un argument à la fois avec `a` et une variable avec `v`. Les arguments conservent les espaces et les guillemets saisis. Saisissez le nom d’une variable puis sa valeur masquée, qui peut être vide. Sélectionnez une ligne et appuyez sur Suppr pour la retirer. Choisissez **Appliquer** (`s`) pour revenir au code, puis confirmez avec `x` lorsque vous êtes prêt.

Pour une série, ouvrez un script avec Entrée dans la liste de confirmation, réglez ses options puis revenez à la liste. Chaque script reçoit ses propres options. Ces données restent en mémoire le temps de la confirmation en cours.

### Demander les droits administrateur sous Unix

Lorsque `sudo` et un interpréteur système fiables sont disponibles, appuyez sur `u` ou cliquez sur le bouton **sudo** dans la confirmation d’un script seul. L’écran indique les droits root demandés. Relisez le code et confirmez avec `x`. `sudo` demande l’authentification dans la console si nécessaire. Après authentification, le processus privilégié vérifie les octets confirmés dans une copie privée, y compris pour un script local. Les arguments sont disponibles avec `sudo`. Les variables saisies dans **Options** sont disponibles pour les lancements avec les droits de votre compte. Chaque nouvelle confirmation débute avec les droits de votre compte.

### Ouvrir directement un script en ligne de commande

```sh
myeasytoolkit run https://scripts.exemple.fr/outils/sauvegarde.sh
```

Utilisez une URL HTTP(S) de fichier `.sh` ou `.ps1`, une URL absolue `file://` ou un lien GitHub `blob/<branche>/<fichier>`. L’API GitHub utilise `MET_GITHUB_TOKEN` si cette variable est renseignée. `run` exige un terminal interactif et ouvre le même code et la même confirmation que l’explorateur. L’annulation par `Entrée` ou `Échap` retourne le code 130. Fermer une erreur de lecture retourne 1. Après exécution, fermez la console pour récupérer le code de sortie du script.

### Décrire un script

Placez un fichier texte UTF-8 `sauvegarde.txt` à côté de `sauvegarde.sh` ou de `sauvegarde.ps1`. Sa première ligne non vide sert de résumé dans la liste ; le texte complet s’affiche au-dessus du code. Sa taille est limitée à 32 Kio. Il est affiché, jamais exécuté, et peut être trompeur : seul le code fait foi.

## Lancer plusieurs scripts

| Touche | Action |
| --- | --- |
| `Espace` | Cocher ou décocher ; le numéro donne l’ordre d’exécution |
| `x` | Vérifier la série, puis la lancer |
| `c` | Tout décocher ; la même touche rétablit la sélection |
| `u` / `d` | Dans la vérification, monter ou descendre le script surligné |
| `Suppr` | Dans la vérification, retirer le script surligné |
| `e` | Dans la vérification : arrêter ou non à la première erreur |

La sélection est conservée d’un dossier et d’une source à l’autre. Dans la vérification, surlignez un script avec les flèches ou en cliquant sur sa ligne. Appuyez sur `Entrée` pour lire son code. Les boutons Monter, Descendre et Retirer sont cliquables. Les modifications s’appliquent immédiatement et la vérification se ferme si vous retirez le dernier script. Confirmez avec `x` une fois le nouvel ordre affiché.

L’arrêt à la première erreur est actif par défaut : un code de sortie non nul, un échec de démarrage ou de téléchargement interrompt la série. L’annulation d’une demande d’authentification l’interrompt toujours. Le bilan indique pour chaque script son résultat et sa durée ; `Entrée` affiche la sortie, `s` l’enregistre.

## Pendant l’exécution

La console intégrée affiche la sortie, accepte les saisies et transmet les touches au script, y compris `Ctrl+C`. Elle indique le script, sa position dans la série et la durée écoulée. La molette ou `Maj` + `Pg↑` / `Pg↓` parcourt l’historique sans l’envoyer au script.

Un script lancé seul laisse sa sortie à l’écran :

- `Entrée` revient à la liste ;
- `r` relit le script, pour le relancer ;
- `s` enregistre la sortie dans un nouveau fichier `.log` du dossier de lancement. Sous Unix, le fichier est créé avec le mode `0600`. Sous Windows, il hérite des autorisations du dossier. Si la sortie contient des données sensibles, lancez l’outil depuis un dossier privé.
- `↑` `↓` `Pg↑` `Pg↓` `Début` `Fin` parcourent l’historique.

L’historique est limité à 10 000 lignes et reste en mémoire, sauf si vous l’enregistrez.

Sur Windows, les scripts `.ps1` confirmés sont lancés avec une politique d’exécution `Bypass` limitée au processus PowerShell du script. L’outil ne modifie pas la politique enregistrée pour l’utilisateur ou la machine ; une stratégie de groupe peut toutefois imposer une politique prioritaire.

## Journal des exécutions

Dans le navigateur, ouvrez le journal avec `J`. Utilisez les flèches, les touches de page ou la molette pour parcourir les tentatives en commençant par les plus récentes.

Chaque tentative de lancement confirmée consigne le script, sa source et l’heure de consignation en UTC. Le journal indique la durée et le code de sortie quand ils sont disponibles. Il signale aussi les échecs au lancement. Pour une source HTTP, il conserve le schéma, l’hôte, le port et le chemin. Pour enregistrer la sortie séparément, appuyez sur `s` lorsqu’elle est affichée après l’exécution ou après l’avoir ouverte depuis le bilan de série.

Chaque entrée est enregistrée dans un fichier JSON distinct dans votre profil.

| Système | Dossier du journal |
| --- | --- |
| Linux | `$XDG_STATE_HOME/myeasytoolkit/journal`, ou `~/.local/state/myeasytoolkit/journal` par défaut |
| macOS | `~/Library/Application Support/myeasytoolkit/journal` |
| Windows | `%LOCALAPPDATA%\MyEasyToolkit\journal` |

## Dépôts HTTP protégés

Les identifiants Basic sont demandés lors d’une réponse 401. Ils restent en mémoire pendant la session et ne sont envoyés qu’en HTTPS, sauf sur localhost pour les tests. Un serveur qui les demande sans HTTPS est refusé avant toute saisie.

## Affichage

L’interface utilise les 16 couleurs ANSI sur le fond du terminal. Par défaut, les accents sont cyan, la sélection magenta et les correspondances de recherche jaunes. La palette `blue` utilise le bleu clair pour les accents et le cyan clair pour la sélection. La palette `amber` utilise le jaune pour les accents, le magenta clair pour la sélection et le cyan clair pour les correspondances.

Appuyez sur `m` ou cliquez sur **Compact** quand le bouton tient dans la barre d’actions. La liste occupe alors toute la largeur et récupère la ligne du séparateur horizontal. Les commandes essentielles tiennent en 80 × 24 et dans des terminaux plus petits. Appuyez sur `Entrée` sur un script pour lire son code dans la confirmation en plein écran.

Pour les symboles Nerd Font, sélectionnez une Nerd Font Mono dans votre terminal, puis définissez `MYEASYTOOLKIT_GLYPHS=nerd`. Les icônes de dossiers, de fichiers et d’interpréteurs occupent une cellule. `i` fait défiler les jeux de symboles. [Télécharger une Nerd Font](https://www.nerdfonts.com/font-downloads)

L’outil parle français ou anglais. Il suit la langue du terminal, sinon celle du système ; toute autre langue donne l’anglais. Pour en changer une seule fois : `LC_ALL=en_US.UTF-8 myeasytoolkit`.

| Réglage | Effet |
| --- | --- |
| `LC_ALL`, `LC_MESSAGES` ou `LANG` | Langue, dans cet ordre de priorité : `fr_FR.UTF-8` donne le français |
| `NO_COLOR=1` | Aucune couleur ; le gras, le souligné et l’inversion suffisent à se repérer |
| `MYEASYTOOLKIT_ASCII=1` ou `TERM=dumb` | Forcer les symboles et cadres ASCII sans couleur |
| `MYEASYTOOLKIT_THEME` | Palette ANSI. Choisissez `default`, `blue` ou `amber` |
| `MYEASYTOOLKIT_GLYPHS=nerd` | Activer les symboles Nerd Font et les sélectionner au démarrage. L’ASCII forcé a priorité |
| `MYEASYTOOLKIT_COMPACT=1` | Démarrer en affichage compact |
| `MYEASYTOOLKIT_NO_UPDATE_CHECK=1` | Ne pas chercher de [nouvelle version](mise-a-jour.md#être-prévenu-dune-nouvelle-version) |
| `i` | Faire défiler les symboles simples, emoji et ASCII, ainsi que Nerd Font si activé |
