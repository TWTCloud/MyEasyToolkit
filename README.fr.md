# MyEasyToolkit

[English version](README.md)

MyEasyToolkit permet de trouver et de lancer des scripts Bash et PowerShell dans le terminal. Indiquez un dossier local, un index HTTP(S), un dépôt ou un dossier GitHub.

Le site public fournit les instructions d’installation. Les préversions GitHub contiennent les archives de distribution signées destinées à la chaîne de publication.

## Démarrage

1. Suivez le [guide d’installation](https://www.myeasytoolkit.com/fr) de votre plateforme.
2. Lancez `myeasytoolkit`, puis choisissez **Local**, **HTTP** ou **GitHub**.
3. Ouvrez un script avec Entrée, relisez son code, puis appuyez sur `x` pour l’exécuter.

Utilisez **Options** dans la confirmation pour transmettre des arguments et des variables d’environnement à ce script.

```sh
myeasytoolkit
myeasytoolkit https://github.com/community-scripts/ProxmoxVE
myeasytoolkit run https://scripts.exemple.fr/outils/sauvegarde.sh
```

`run` ouvre un script à relire et confirmer dans un terminal interactif. Sous Unix, la confirmation d’un script seul peut aussi demander `sudo`.

Naviguez avec les flèches, cherchez avec `/`, cochez plusieurs scripts avec Espace et quittez avec `q` ; `?` affiche l’aide. La prise en charge de la souris dépend du terminal. La console intégrée affiche la sortie des scripts et accepte les saisies.

Appuyez sur `f` pour ouvrir les favoris et les sources récentes. Au démarrage sans adresse, l’outil rouvre la dernière source mémorisée si elle existe. [Sources mémorisées dans le guide d’utilisation](docs/usage.fr.md#sources-mémorisées)

![MyEasyToolkit affiche la liste des scripts d’un dossier, deux scripts cochés et le code du script surligné](docs/images/myeasytoolkit-terminal.png)

Dans le navigateur, `J` ouvre le journal des exécutions avec la source du script, sa durée et son code de sortie.

Appuyez sur `m` pour donner plus de place à la liste. [Thèmes et réglages d’affichage](docs/usage.fr.md#affichage)

## Mettre à jour

| Installation | Commande |
| --- | --- |
| Debian et Ubuntu, par APT | `sudo apt update && sudo apt install --only-upgrade myeasytoolkit` |
| macOS, Windows et Linux hors APT | `myeasytoolkit update` |

Avant de remplacer le programme, `myeasytoolkit update` vérifie la signature de l’éditeur avec une clé intégrée, puis conserve la version précédente. `myeasytoolkit update --check` indique seulement si une version plus récente existe (code de sortie 100). Si vous utilisez la 0.1.8 ou une version antérieure, relancez une fois la commande d’installation après la promotion de la 0.1.9, y compris pour installer le nouveau trousseau APT. Le [guide de mise à jour](docs/mise-a-jour.md) détaille les codes de sortie et le retour à la version précédente.

## Plateformes et limites

| Plateforme | Installation |
| --- | --- |
| Debian et Ubuntu, amd64 / arm64 | [Installation APT signée, réparation et désinstallation](docs/installation-apt.md) |
| macOS et Windows, amd64 / arm64 | [Instructions par plateforme](https://www.myeasytoolkit.com/fr) |

L’URL d’un dépôt GitHub ouvre sa branche par défaut. Un lien comme `https://github.com/community-scripts/ProxmoxVE/tree/main/ct` ouvre un dossier sur une branche précise. Définissez `MET_GITHUB_TOKEN` dans l’environnement pour accéder à un dépôt privé ou bénéficier du quota authentifié de l’API GitHub. L’outil garde le jeton en mémoire et l’envoie uniquement à l’API GitHub.

Bash est nécessaire pour les scripts `.sh` et PowerShell pour les scripts `.ps1`. Les scripts distants s’exécutent avec les droits de votre compte après confirmation. Relisez les scripts et vérifiez leur provenance avant de les exécuter. Utilisez HTTPS pour les index HTTP protégés.

Ouvrez la série avec `x` pour déplacer ou retirer les scripts cochés avant de confirmer l’exécution. Le [guide d’utilisation détaillé](docs/usage.fr.md) couvre la recherche, les raccourcis et l’exécution en série.

## Aide et développement

- Demandez de l’aide ou signalez un bug dans les [issues GitHub](https://github.com/TWTCloud/MyEasyToolkit/issues).
- Suivez la [politique de sécurité](SECURITY.md) pour signaler une vulnérabilité en privé.
- Consultez le [guide de contribution](CONTRIBUTING.md) pour le développement et les tests.

## Licence

À partir de la version 0.1.9, le code du projet est distribué sous [AGPL-3.0-only](LICENSE). Les versions déjà publiées jusqu’à la 0.1.8 restent sous GPL-3.0-only. Consultez les [notices des composants tiers](THIRD-PARTY.md) et le [guide de distribution](docs/distribution.md#licence-et-sources-correspondantes) pour retrouver les sources qui correspondent à chaque binaire.
