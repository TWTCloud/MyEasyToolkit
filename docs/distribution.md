# Préparer une publication

Pour toute nouvelle version des paquets Debian, ajouter les notes au format
Debian dans `packaging/changelogs/`, sous le nom `PAQUET_VERSION_changelog`.
Pour le paquet de trousseau, utiliser sa propre version. L’index stable signé
annonce l’URL utilisée par `apt changelog`.

Quand `PACKAGES_MYEASYTOOLKIT_COM_DEPLOY_ENABLED` vaut `true`, « Build and test » construit les artefacts de chaque fusion sur `main`. « Publish validated release to test » prend ceux du run réussi sur le SHA exact, signe le bundle et demande au site de le servir dans `test`. Une hausse de la version Cargo produit un candidat `X.Y.Z`. Les autres fusions produisent `X.Y.Z-test.N`. [Spécification des canaux](specs/canaux-distribution.md)

## Promouvoir en stable

1. Fusionner la hausse de version Cargo et attendre `https://packages.myeasytoolkit.com/releases/test/X.Y.Z/manifest.json`. Essayer l’archive de sa plateforme depuis ce même instantané, même si le pointeur test a avancé. [Vérifier une archive](mise-a-jour.md#vérifier-une-archive-à-la-main)
2. William lance **Promote distribution** sur `main` dans `TWTCloud/MyEasyToolkit.com` et saisit `X.Y.Z`. Le site vérifie les fichiers servis par test puis promeut le bundle déjà signé.
3. Vérifier la version dans `releases/latest/manifest.json` et dans l’index APT `stable`.

Le candidat doit avoir un index APT encore valide pour le lanceur, qui le vérifie pendant 90 jours à compter du commit. Passé ce délai, préparer un nouveau candidat. Si une publication échoue, relancer le run en échec. Elle reprend le bundle `test-<SHA>` s’il a déjà été publié. Si les artefacts d’un build CI sont incomplets ou expirés, relancer tous les jobs de « Build and test » pour ce SHA afin de les produire dans la même tentative. Pour les commandes de sélection et de retour, voir les guides [français](mise-a-jour.md) et [anglais](mise-a-jour.en.md).

La publication exige :

- une sous-clé OpenPGP de signature dédiée : son export privé ASCII protégé est placé dans le secret `APT_SIGNING_KEY` de l'environnement `prod` et sa phrase secrète dans `APT_SIGNING_PASSPHRASE`, au même endroit. La clé principale privée reste hors de la CI. La nouvelle clé et la transition de confiance APT sont traitées séparément ;
- une autre clé principale APT pour test, dont l’empreinte publique validée est dans `packaging/test-archive-fingerprint.txt`. Les secrets `APT_TEST_SIGNING_KEY` et `APT_TEST_SIGNING_PASSPHRASE` de `prod` contiennent la sous-clé de signature exportée et sa phrase secrète ;
- le secret `PACKAGES_MYEASYTOOLKIT_COM` de l'environnement `prod` : un jeton GitHub (le jeton Cloudflare du même nom est dans MyEasyToolkit.com), nommé d'après l'hôte `packages.myeasytoolkit.com` que la publication met à jour, limité au dépôt MyEasyToolkit.com avec la permission Actions en écriture ;
- la clé de signature des mises à jour : `UPDATE_SIGNING_KEY` et `UPDATE_SIGNING_PASSWORD`, dans le même environnement, avec sa partie publique dans `packaging/update-signing-keys.pub`. Voir [Clé de signature des mises à jour](cle-signature-mises-a-jour.md) ;
- le site doit disposer de ses propres accès Cloudflare, d’une CI verte sur sa branche principale et d'un runner de déploiement disponible ;
- les deux dépôts doivent contenir le même trousseau public de production. Activer ensuite `PACKAGES_MYEASYTOOLKIT_COM_DEPLOY_ENABLED` seulement après validation du parcours complet.

L’environnement GitHub `prod` n’accepte que la branche `main`. Le job `publish` et les jobs du workflow « Verify distribution signing key » le déclarent pour lire les secrets. Les commandes suivantes servent au provisionnement validé avec William.

```bash
gh secret set APT_SIGNING_KEY --env prod --repo TWTCloud/MyEasyToolkit
gh secret set APT_SIGNING_PASSPHRASE --env prod --repo TWTCloud/MyEasyToolkit
gh secret set APT_TEST_SIGNING_KEY --env prod --repo TWTCloud/MyEasyToolkit
gh secret set APT_TEST_SIGNING_PASSPHRASE --env prod --repo TWTCloud/MyEasyToolkit
gh secret set PACKAGES_MYEASYTOOLKIT_COM --env prod --repo TWTCloud/MyEasyToolkit
gh secret set UPDATE_SIGNING_KEY --env prod --repo TWTCloud/MyEasyToolkit < active.key
gh secret set UPDATE_SIGNING_PASSWORD --env prod --repo TWTCloud/MyEasyToolkit
```

### Créer la clé du canal test

À faire une fois, à la main, sur une machine de confiance. La clé principale certifie et reste hors ligne. La CI reçoit seulement la sous-clé qui signe. Les commandes demandent la phrase secrète quand il le faut : la même pour la clé et la sous-clé.

Préparez un dossier à part, sans toucher à votre trousseau habituel :

```bash
mkdir -m 700 -p "$HOME/Cles-MyEasyToolkit/gpg"
cd "$HOME/Cles-MyEasyToolkit"
export GNUPGHOME="$PWD/gpg" GPG_TTY="$(tty)"
```

Créez la clé principale, puis la sous-clé de signature. Elle expire en même temps que celle du canal stable :

```bash
gpg --quick-generate-key 'MyEasyToolkit Test Signing <security@myeasytoolkit.com>' rsa4096 cert never
empreinte="$(gpg --with-colons --list-keys | awk -F: '$1 == "fpr" { print $10; exit }')"
gpg --quick-add-key "$empreinte" rsa4096 sign 2028-11-20
```

Exportez la sauvegarde complète, puis la sous-clé seule :

```bash
gpg --armor --export-secret-keys "$empreinte" > apt-test-principale.asc
gpg --armor --export-secret-subkeys "$empreinte" > apt-test-signature.asc
```

Enregistrez la sous-clé dans `prod` :

```bash
gh secret set APT_TEST_SIGNING_KEY --env prod --repo TWTCloud/MyEasyToolkit < apt-test-signature.asc
gh secret set APT_TEST_SIGNING_PASSPHRASE --env prod --repo TWTCloud/MyEasyToolkit
```

Ajoutez l’empreinte affichée par `echo "$empreinte"` à `packaging/test-archive-fingerprint.txt` : elle est publique. Copiez ensuite le dossier hors ligne, puis effacez-le de la machine.

Ne jamais committer de clé privée ou de phrase secrète. L’installateur shell publié incorpore la somme SHA-256 du trousseau public d’amorçage. Un changement de clé de signature des installations existantes suit la procédure de rotation. Les URL de publication sont servies par le Worker du dépôt `TWTCloud/MyEasyToolkit.com` (dépôt de distribution à accès restreint).

Le workflow manuel « Verify distribution signing key » vérifie sur `main` les deux secrets de signature, l'absence de clé principale privée, leur correspondance avec le trousseau public et l'accès du jeton au workflow du site, sans créer de version ni déployer de site. La lecture du workflow ne prouve pas que le jeton pourra le déclencher ; ce droit doit aussi être vérifié lors de la réception du parcours de publication.

`bash packaging/build-apt-repository.sh REPERTOIRE_PAQUETS SORTIE EMPREINTE [PAQUET_CLES.deb]` construit un dépôt APT dans un répertoire encore inexistant. La variable `MET_GPG_PASSPHRASE_FILE` peut désigner un fichier de phrase secrète pour les clés protégées. `bash tests/apt-repository.sh` utilise uniquement des clés éphémères et des fichiers de test sur Linux.

## Signer les archives hors APT

Le job `publish` signe les archives macOS, Windows et Linux ainsi que `manifest.json` avec `packaging/sign-updates.sh`. Le site sert ces fichiers dans `releases/test/`, et dans `releases/latest/` après promotion. `bash tests/sign-updates.sh` contrôle le manifeste avec un vrai client et une clé jetable. `bash tests/distribution-preview.sh` construit un exécutable Linux, signe des versions fictives et assemble les chemins des deux canaux hors production. La recette requiert `apt-utils`, `gnupg`, `minisign`, `jq` et Rust.

## Préparer le paquet de clés publiques

Sous Linux, `bash packaging/build-archive-keyring-deb.sh CLE_PUBLIQUE.gpg EMPREINTES VERSION` prépare `dist/keyring/myeasytoolkit-archive-keyring_VERSION_all.deb`. Le fichier est un trousseau OpenPGP binaire. Indiquer toutes les empreintes principales complètes en majuscules, séparées par des virgules. La construction refuse les clés privées et les clés publiques absentes de cette liste, ou les empreintes qui ne correspondent à aucune clé.

Ce paquet contient uniquement le trousseau public et ne configure aucun hook APT. Il peut contenir momentanément l'ancienne et la nouvelle clé pendant une rotation prévue. Les sources APT qui référencent ce fichier acceptent les clés qu'il contient : partager le fichier entre plusieurs dépôts partage donc leur confiance. Ne pas utiliser une clé de test comme clé de production.

`bash packaging/stage-release.sh ARTIFACTS SORTIE EMPREINTE` prépare aussi ce paquet et l'ajoute au dépôt. Pour préparer une rotation, l'appel accepte en outre `TROUSSEAU_PUBLIC EMPREINTES VERSION_DU_PAQUET_DE_CLES` : le trousseau peut contenir les deux clés et la liste doit inclure la clé qui signe actuellement le dépôt. Augmenter la version du paquet de clés pour que les clients puissent le mettre à jour. L'export public utilisé au premier amorçage reste celui de la clé de signature courante.

La publication automatisée utilise actuellement l'appel à trois paramètres et prépare un trousseau à une seule clé. Pour publier une transition à deux clés, il faudra adapter et tester la chaîne de publication avec les paramètres supplémentaires avant de changer la clé de signature ; cette préparation ne rend pas la rotation automatique.

L’installateur compare la somme SHA-256 du trousseau initial à celle incorporée dans le lanceur. APT vérifie ensuite les signatures avec le trousseau désigné par `Signed-By`. Le trousseau fourni par le paquet est construit à partir des sous-clés de production autorisées et peut préparer une rotation.

Le dépôt APT test et ses choix de confiance sont décrits dans le [guide des canaux APT](apt-canaux.md).

Les étapes d'[gestion de l’installation APT](installation-apt.md) et de [réponse à une compromission](incident-cle-apt.md) s'appliquent après validation et publication effectives de cette version. Aucune clé de production ni migration n'est réalisée par leur préparation.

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

La clé publique et son empreinte sont versionnées dans `packaging/`. La publication refuse une clé privée qui ne correspond pas à cette empreinte. Prévoir la rotation avant l'expiration des clés et la distribution de la nouvelle confiance aux installations existantes.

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
