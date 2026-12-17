# MyEasyToolkit

[English version](README.md)

MyEasyToolkit permet de trouver et de lancer des scripts Bash et PowerShell dans le terminal. Indiquez un dossier local, un index HTTP(S) ou un dépôt GitHub public.

Le site public fournit les instructions d’installation. Les préversions GitHub contiennent les archives de distribution signées destinées à la chaîne de publication.

## Démarrage

1. Suivez le [guide d’installation](https://www.myeasytoolkit.com/fr) de votre plateforme.
2. Lancez `myeasytoolkit`, puis choisissez **Local**, **HTTP** ou **GitHub**.
3. Ouvrez et relisez le code du script à sa source. Sélectionnez ensuite le script dans MyEasyToolkit et confirmez son exécution.

```sh
myeasytoolkit
myeasytoolkit https://github.com/community-scripts/ProxmoxVE
```

Naviguez avec les flèches et Entrée, sélectionnez plusieurs scripts avec Espace et quittez avec `q`. La prise en charge de la souris dépend du terminal. La console intégrée affiche la sortie des scripts et accepte les saisies.

![MyEasyToolkit 0.1.7 parcourt un dossier d’exemple dans le terminal](docs/images/myeasytoolkit-terminal.png)

## Mettre à jour

| Installation | Commande |
| --- | --- |
| Debian et Ubuntu, par APT | `sudo apt update && sudo apt install --only-upgrade myeasytoolkit` |
| macOS, Windows et Linux hors APT | `myeasytoolkit update` |

Avant de remplacer le programme, `myeasytoolkit update` vérifie la signature de l’éditeur avec une clé intégrée, puis conserve la version précédente. `myeasytoolkit update --check` indique seulement si une version plus récente existe (code de sortie 100). Les versions jusqu’à la 0.1.8 n’ont pas cette commande : relancez une fois la commande d’installation. Le [guide de mise à jour](docs/mise-a-jour.md) détaille les codes de sortie et le retour à la version précédente.

## Plateformes et limites

| Plateforme | Installation |
| --- | --- |
| Debian et Ubuntu, amd64 / arm64 | [Installation APT signée, réparation et désinstallation](docs/installation-apt.md) |
| macOS et Windows, amd64 / arm64 | [Instructions par plateforme](https://www.myeasytoolkit.com/fr) |

Bash est nécessaire pour les scripts `.sh` et PowerShell pour les scripts `.ps1`. La navigation sur GitHub utilise la branche par défaut d’un dépôt public et reste soumise aux limites de l’API. Les scripts distants s’exécutent avec les droits de votre compte après confirmation. Relisez les scripts et vérifiez leur provenance avant de les exécuter. Utilisez HTTPS pour les index HTTP protégés.

Le [guide d’utilisation détaillé](docs/usage.fr.md) couvre les filtres, les raccourcis et l’exécution en série.

## Aide et développement

- Demandez de l’aide ou signalez un bug dans les [issues GitHub](https://github.com/TWTCloud/MyEasyToolkit/issues).
- Suivez la [politique de sécurité](SECURITY.md) pour signaler une vulnérabilité en privé.
- Consultez le [guide de contribution](CONTRIBUTING.md) pour le développement et les tests.

## Licence

Le code du projet est distribué sous [GPL-3.0-only](LICENSE). Consultez les [notices des composants tiers](THIRD-PARTY.md) et le [guide de distribution](docs/distribution.md#licence-et-sources-correspondantes) pour retrouver les sources qui correspondent aux binaires sous licence GPL.
