# Préparer une publication

Pour toute nouvelle version des paquets Debian, ajouter les notes au format
Debian dans `packaging/changelogs/`, sous le nom `PAQUET_VERSION_changelog`.
Pour le paquet de trousseau, utiliser sa propre version. L’index stable signé
annonce l’URL utilisée par `apt changelog`.

Quand `PACKAGES_MYEASYTOOLKIT_COM_DEPLOY_ENABLED` vaut `true`, « Build and test » construit les artefacts de chaque fusion sur `main`. « Publish validated release to test » prend ceux du run réussi sur le SHA exact, signe le bundle et demande au site de le servir dans `test`. Une hausse de la version Cargo produit un candidat `X.Y.Z`. Les autres fusions produisent `X.Y.Z-test.N`. [Spécification des canaux](specs/canaux-distribution.md)

## Promouvoir en stable

Pour la 0.1.9, préparez d’abord la vérification des nouveaux bundles et de l’existant dans le dépôt du site. Renseignez ensuite les clés publiques minisign et les secrets de `prod`, puis lancez « Verify distribution signing key » sur `main` avant d’activer la livraison automatique. La première livraison publie le trousseau APT de test et conserve les fichiers de stable. La promotion remplace ensemble les lanceurs stables, l’index APT et le trousseau stable. Prévenez les utilisateurs de la 0.1.8 de la [commande à relancer](installation-apt.md#installer-ou-rétablir-le-dépôt-stable).

1. Fusionner la hausse de version Cargo et attendre `https://packages.myeasytoolkit.com/releases/test/X.Y.Z/manifest.json`. Essayer l’archive de sa plateforme depuis ce même instantané, même si le pointeur test a avancé. [Vérifier une archive](mise-a-jour.md#vérifier-une-archive-à-la-main)
2. William lance **Promote distribution** sur `main` dans `TWTCloud/MyEasyToolkit.com` et saisit `X.Y.Z`. Le site vérifie les fichiers servis par test puis promeut le bundle déjà signé.
3. Vérifier la version dans `releases/latest/manifest.json` et dans l’index APT `stable`.

Le candidat doit avoir un index APT encore valide pour le lanceur, qui le vérifie pendant 90 jours à compter du commit. Passé ce délai, préparer un nouveau candidat. Si une publication échoue, relancer le run en échec. Elle reprend le bundle `test-<SHA>` s’il a déjà été publié. Si les artefacts d’un build CI sont incomplets ou expirés, relancer tous les jobs de « Build and test » pour ce SHA afin de les produire dans la même tentative. Pour les commandes de sélection et de retour, voir les guides [français](mise-a-jour.md) et [anglais](mise-a-jour.en.md).

## Configurer les signatures

| Canal APT | Certificat OpenPGP | Empreinte principale | Empreinte de la sous-clé de signature | Secrets dans `prod` |
| --- | --- | --- | --- | --- |
| `stable` | MyEasyToolkit Release Signing `<security@myeasytoolkit.com>` | `C7EB73E6C1B0AADA0580A7E6CE93FA43E165284D` | `4841890B6F632A22BADF0A37E7833912013C0244` | `APT_SIGNING_KEY`, `APT_SIGNING_PASSPHRASE` |
| `test` | MyEasyToolkit Test Signing `<security@myeasytoolkit.com>` | `CB7487B512B6D0CFB72617141A7066D6324B1E15` | `9B11F60122821D6A1F1CFC03F40A0923B6420C91` | `APT_TEST_SIGNING_KEY`, `APT_TEST_SIGNING_PASSPHRASE` |

Les clés principales servent uniquement à la certification. Les deux sous-clés expirent le 27 décembre 2028 en UTC. Les trousseaux conservent les certifications émises par la racine, qui reste hors de ces fichiers. Pour créer les clés, suivez une procédure tenue hors de ce dépôt. Placez les exports privés ASCII protégés des sous-clés et leurs phrases secrètes dans les secrets indiqués. Gardez les clés principales privées hors de la CI et ne committez aucun secret.

Dans `prod`, ajoutez aussi `PACKAGES_MYEASYTOOLKIT_COM`, un jeton GitHub limité au dépôt du site avec la permission Actions en écriture. Le site dispose de son propre secret Cloudflare du même nom, d’une CI verte sur `main` et d’un runner de déploiement disponible.

La publication attend encore les clés publiques minisign dans `packaging/update-signing-keys.pub`. La signature utilise `UPDATE_SIGNING_KEY` et `UPDATE_SIGNING_PASSWORD` dans le même environnement pour les deux canaux. [Clé de signature des mises à jour](cle-signature-mises-a-jour.md)

L’environnement GitHub `prod` n’accepte que `main`. Le workflow manuel « Verify distribution signing key » vérifie chaque paire de secrets APT avec son trousseau public, la signature minisign et l’accès au workflow du site, sans publier. Vérifiez aussi l’autorisation de déclencher le workflow du site lors de la recette de publication.

`bash packaging/build-apt-repository.sh REPERTOIRE_PAQUETS SORTIE EMPREINTE [PAQUET_CLES.deb]` construit un dépôt APT dans un répertoire encore inexistant. La variable `MET_GPG_PASSPHRASE_FILE` peut désigner un fichier de phrase secrète pour les clés protégées. `bash tests/apt-repository.sh` utilise uniquement des clés éphémères et des fichiers de test sur Linux.

## Signer les archives hors APT

Le job `publish` signe les archives macOS, Windows et Linux ainsi que `manifest.json` avec `packaging/sign-updates.sh`. Le site sert ces fichiers dans `releases/test/`, et dans `releases/latest/` après promotion. `bash tests/sign-updates.sh` contrôle le manifeste avec un vrai client et une clé jetable. `bash tests/distribution-preview.sh` construit un exécutable Linux, signe des versions fictives et assemble les chemins des deux canaux hors production. La recette requiert `apt-utils`, `gnupg`, `minisign`, `jq` et Rust.

## Préparer le paquet de clés publiques

Sous Linux, `bash packaging/build-archive-keyring-deb.sh CLE_PUBLIQUE.gpg EMPREINTES VERSION` prépare `dist/keyring/myeasytoolkit-archive-keyring_VERSION_all.deb`. Le fichier est un trousseau OpenPGP binaire. Indiquer toutes les empreintes principales complètes en majuscules, séparées par des virgules. La construction refuse les clés privées et les clés publiques absentes de cette liste, ou les empreintes qui ne correspondent à aucune clé.

Ce paquet contient uniquement le trousseau public et ne configure aucun hook APT. Il peut contenir momentanément l’ancienne et la nouvelle clé pendant une rotation prévue. Chaque source APT accepte les clés du trousseau qu’elle référence. Réservez le trousseau de test à la suite `test`.

`bash packaging/stage-release.sh ARTIFACTS SORTIE EMPREINTE` prépare aussi ce paquet et l’ajoute au dépôt. Pour une rotation prévue, vous pouvez ajouter les arguments `TROUSSEAU_PUBLIC EMPREINTES VERSION_DU_PAQUET_DE_CLES` et indiquer les sous-clés autorisées dans `MET_APT_ALLOWED_SUBKEYS`. Incluez la clé qui signe le dépôt et augmentez la version du paquet de clés.

La publication automatisée prépare un trousseau stable à une seule clé. Une transition par paquet aurait exigé un index signé par l’ancienne clé avant la bascule. L’index 0.1.8 déjà publié ne référence donc aucun paquet qui puisse apporter la nouvelle clé et la 0.1.9 utilise directement le nouveau certificat.

L’installateur compare la somme SHA-256 du trousseau initial à celle incorporée dans le lanceur. APT vérifie ensuite les signatures avec le trousseau désigné par `Signed-By`. Le trousseau fourni par le paquet est construit à partir des sous-clés de production autorisées et peut préparer une rotation.

Le dépôt APT test et ses choix de confiance sont décrits dans le [guide des canaux APT](apt-canaux.md).

Consultez les procédures de [gestion de l’installation APT](installation-apt.md) et de [réponse à une compromission](incident-cle-apt.md).

## Télécharger et vérifier un paquet Debian

Le dépôt APT reste la méthode recommandée : sa signature protège ses métadonnées
et les empreintes des paquets. Pour une installation manuelle, chaque publication
prépare aussi ces fichiers :

- `https://packages.myeasytoolkit.com/releases/latest/myeasytoolkit-linux-amd64.deb` et sa signature `.deb.asc` ;
- `https://packages.myeasytoolkit.com/releases/latest/myeasytoolkit-linux-arm64.deb` et sa signature `.deb.asc`.

La signature détachée porte sur le contenu exact du `.deb`. Elle est vérifiée
lors de la préparation de la distribution, avec la clé publique utilisée par le
dépôt. Ces chemins sont disponibles uniquement après la publication effective
d'une version qui inclut cette fonctionnalité.

Sur une machine où la clé du dépôt est déjà installée et approuvée, après avoir
téléchargé le paquet et son fichier `.asc` dans le répertoire courant :

```bash
gpgv --keyring /usr/share/keyrings/myeasytoolkit-archive-keyring.gpg \
  myeasytoolkit-linux-amd64.deb.asc myeasytoolkit-linux-amd64.deb
sudo apt install ./myeasytoolkit-linux-amd64.deb
```

Adapter `amd64` à `arm64` selon l'architecture. Ne lancer l'installation que si
`gpgv` confirme la signature. Sur une machine qui ne possède pas encore la clé,
obtenir la clé publique et confirmer son empreinte par un canal de confiance
avant de l'utiliser. Télécharger la clé et le paquet depuis la même source sans
vérifier l'empreinte ne permet pas, à lui seul, d'authentifier l'éditeur.
Ni `apt install ./paquet.deb` ni `dpkg -i` ne vérifie automatiquement ce fichier
de signature détachée.

Le routage des installateurs et du site est documenté dans le dépôt MyEasyToolkit.com.

Les deux trousseaux publics et leurs empreintes sont versionnés dans `packaging/`. La publication exige une sous-clé dont l’export public correspond exactement au trousseau de son canal. Prévoyez la prochaine rotation avant cette expiration.

## Licence et sources correspondantes

À partir de la version 0.1.9, le code de MyEasyToolkit est distribué sous
[AGPL-3.0-only](../LICENSE). Les versions déjà publiées jusqu’à la 0.1.8
restent sous GPL-3.0-only. Les [composants tiers](../THIRD-PARTY.md)
conservent leurs licences.

Le fichier `releases/latest/SOURCE.txt` sur le site de téléchargement donne
l’URL de l’archive `myeasytoolkit-source.tar.gz` qui correspond exactement
aux binaires de la version publiée. Le paquet Debian et les archives Unix
conservent aussi cette URL.
Sous Windows, lancez `myeasytoolkit --help` pour retrouver l’URL de votre
version installée.
Les archives GitHub et les paquets déjà publiés restent liés à leur propre
révision et à leurs conditions de distribution.

Pour reconstruire le programme depuis l’archive correspondante, décompressez
le fichier puis lancez `cargo build --release --frozen` dans le dossier
`myeasytoolkit-source` avec Rust et les outils système de la plateforme.
Les scripts de packaging et la configuration Cargo se trouvent dans l’archive.
