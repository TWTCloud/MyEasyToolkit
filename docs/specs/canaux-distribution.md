# Canaux de distribution

`packages.myeasytoolkit.com` sert deux canaux. `stable` reste le choix par défaut. Quand `PACKAGES_MYEASYTOOLKIT_COM_DEPLOY_ENABLED` vaut `true`, chaque nouveau SHA de `main` dont la CI a réussi alimente `test`. Une promotion déclenchée par William fait passer un candidat déjà servi par `test` dans `stable`.

## Construire une version test

- La CI `push` de `main` construit les six cibles actuelles et les deux paquets Debian. La publication consomme les artefacts de ce run réussi sur le SHA exact, même si `main` a avancé. Elle vérifie le dépôt, le workflow, l’événement, la branche, le SHA et le résultat. Les builds des PR n’ont accès à aucun secret de publication. Les actions du dépôt public s’exécutent sur des runners GitHub standard.
- Le numéro de `Cargo.toml` et celui de son premier parent sont des versions `X.Y.Z`. Une hausse produit un candidat au numéro exact de Cargo. Sinon le build prend le prochain correctif avec le suffixe `-test.N`, où `N` est la position du SHA sur l’historique des premiers parents de `main`. Par exemple, après `0.1.8`, on produit `0.1.9-test.N`. Après le candidat `0.1.9`, les fusions ordinaires donnent `0.1.10-test.N`, même si William n’a pas encore promu `0.1.9`. Le binaire et le manifeste prennent cette version effective à la compilation. Debian reçoit `0.1.9~test.N` pour conserver le même ordre de versions. Une fusion qui abaisse la version échoue. [Ordre des versions Debian](https://www.debian.org/doc/debian-policy/ch-controlfields.html#version)
- Le job de publication n’accepte que les artefacts CI de `main` et signe dans `prod`. Il vérifie la présence d’une clé publique de mise à jour dans la révision construite et refuse la publication si la signature est incompatible avec cette clé. Le bundle, sa signature OpenPGP, et les sources correspondantes sont attachés à la préversion technique `test-<SHA>`. Une relance réutilise le bundle signé existant. Une divergence sur le même SHA interrompt la publication.

## Enveloppe et site

L’enveloppe `distribution.tar.gz`, vérifiée par `distribution.tar.gz.sig`, contient les arbres `apt` et `releases/latest`, les lanceurs, les clés publiques de mise à jour et `provenance.json`. La provenance au schéma 1 enregistre `revision`, `ci_run_id`, `ci_run_attempt`, `sequence`, `version`, `debian_version` et `candidate`. Le manifeste de mise à jour conserve son schéma 1, avec la version, les tailles et les sommes SHA-256. Le manifeste et les six binaires distribués portent chacun leur signature minisign.

Chaque version conservée est publiée sous `releases/test/<version>/`. Cet instantané contient le manifeste, les signatures, les archives, les paquets, la provenance, les lanceurs et l’arbre APT signé. `releases/test/` et `apt/dists/test/` désignent la version de plus haute séquence livrée. Une CI qui se termine plus tard peut ajouter son instantané sans faire reculer ces deux chemins. Le site conserve les cinq dernières versions et, si nécessaire, le candidat le plus récent qui dépasse stable. Cinq versions donnent plusieurs fusions pour essayer et comparer les builds. Au volume mesuré de 18 Mio par bundle, elles représentent environ 90 Mio de téléchargement pour reconstruire le site. La rétention concerne le site. Les bundles GitHub gardent les sources accessibles et permettent les relances. [Limites des ressources statiques Workers](https://developers.cloudflare.com/workers/platform/limits/#static-assets)

APT indexe la même paire de `.deb` pour les deux suites. Leurs métadonnées `Release` identifient la suite et sont préparées avec leurs signatures dès la construction du candidat. L’index stable préassemblé est accessible dans l’instantané versionné de test. L’index de la suite `test` utilise le certificat de test. L’enveloppe, les signatures détachées des paquets et l’index de la suite `stable` utilisent le certificat stable. Les sources APT des clients épinglent chacune leur trousseau public. [Certificats et empreintes](../distribution.md#configurer-les-signatures)

Le dépôt privé réassemble l’ensemble des fichiers nécessaires au Worker dans un déploiement sérialisé. L’état servi référence le tag et l’empreinte de chaque bundle conservé. Le site vérifie ces références et leurs signatures, contrôle les collisions du pool APT et compare les fichiers stables reconstruits avec ceux du site avant une publication test. Les lanceurs historiques en racine et les fichiers stables restent identiques. Les lanceurs à jour sont aussi servis dans `releases/test/` pour permettre l’adhésion au canal avant la première promotion. Un échec avant le déploiement conserve la distribution en cours. Les relances sur les mêmes données sont idempotentes. [Manifeste complet des ressources Workers](https://developers.cloudflare.com/workers/static-assets/direct-upload/)

Pour amorcer l’état, le site utilise le bundle stable du 9 décembre 2026, `build-e8b6c3c3bcbe5b2a63b38bdedb8a581bca1b33e3-48298298062-1`, SHA-256 `647f5b65cea197f7b041d3e86415680ceb36e6b3482281da4f5e42c31f40ab38`. Il contrôle la signature et l’identité des fichiers déjà servis avant de prendre ce bundle comme stable de départ. Le manifeste stable apparaît à la première promotion. [Déploiement du 9 décembre](https://github.com/TWTCloud/MyEasyToolkit.com/actions/runs/48299864207)

Pour relire ce bundle 0.1.8 et son index stable, le site doit garder le certificat `3E484A3CC09A798022AEA0C01A91FD19F9E87AE7` de `packaging/myeasytoolkit-archive-keyring.gpg` à la révision `e8b6c3c3bcbe5b2a63b38bdedb8a581bca1b33e3`. Réservez cette confiance à la référence historique ci-dessus. Pour les nouvelles livraisons, épinglez le nouveau certificat stable pour l’enveloppe et chacun des deux certificats pour sa suite APT. Le workflow public vérifie les relances avec le trousseau du SHA signé.

## Promouvoir un candidat

William lance le workflow de promotion sur `main` dans `TWTCloud/MyEasyToolkit.com` et saisit une version `X.Y.Z`. Le workflow prend le même verrou que la livraison automatique de test. Le workflow automatique alimente uniquement test. [Sérialisation des workflows GitHub Actions](https://docs.github.com/en/actions/how-tos/write-workflows/choose-when-workflows-run/control-workflow-concurrency)

Le site exige un candidat effectivement présent dans l’état test servi, issu d’un run réussi sur le SHA exact de `main`. Il vérifie l’enveloppe, la provenance et les signatures. Il compare les fichiers publics de l’instantané `releases/test/<version>/` aux fichiers signés du bundle, y compris les index APT stable préparés lors de la construction. Tout écart, fichier manquant, changement de référence ou version inférieure à la stable courante bloque la promotion. Une réexécution de la promotion déjà appliquée est idempotente. `releases/latest/`, les lanceurs de la racine et la suite APT `stable` prennent les fichiers préassemblés. La promotion ne reconstruit rien et ne signe rien.

## Choisir un canal

- `myeasytoolkit update --channel test` enregistre `test` dans la configuration utilisateur. `myeasytoolkit update --channel stable` enregistre `stable`. Sans préférence, `update` et `update --check` lisent `stable`. Les URL et le cache d’annonce suivent le canal. Une valeur inconnue est refusée.
- Les lanceurs Bash et PowerShell acceptent respectivement `--channel stable|test` et `-Channel stable|test`. Pour APT, seule la suite dans la source sélectionne le canal. La source et le trousseau de test sont explicites, et la configuration habituelle continue de pointer sur stable.
- Revenir à stable enregistre le choix. Si stable est plus ancien que le binaire installé, les commandes de mise à jour et les nouveaux lanceurs le conservent. Une installation volontaire d’une version plus ancienne demande un accord explicite pour cette opération. APT utilise sa procédure de rétrogradation explicite. Les guides français et anglais donnent les commandes et indiquent quel lanceur employer avant la première promotion.

## Livraison et validation

1. Fusionner cette spécification.
2. Livrer le client et les installateurs avec leurs tests de sélection, de retour à stable et de refus de rétrogradation.
3. Livrer la construction, la signature et la préparation des bundles dans le dépôt public, avec une CI d’essai sur les modifications de la chaîne. Les ressources et clés d’essai sont jetables. Le mode d’essai prépare un site complet et exerce publication test, promotion, rétention, relance et refus sans écrire de tag, de release ou de déploiement.
4. Livrer la reconstruction et la promotion dans le dépôt privé, avec une CI vérifiant la préparation locale du site. Les deux dépôts peuvent intégrer leurs lots indépendamment après cette spécification. Tous les contrôles pertinents passent sur la tête exacte de chaque PR avant fusion.

La validation publique inclut `cargo fmt --all -- --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked`, les tests d’empaquetage et `actionlint`. Le site valide les bundles, le contenu des deux canaux et la préparation locale du Worker.

## Choix à confirmer

- Valider et intégrer la clé publique minisign dans le dépôt public. Le fichier `packaging/update-signing-keys.pub` contient actuellement des commentaires. William provisionne la clé privée et sa phrase secrète dans `prod`.
- Provisionner les secrets des deux nouveaux certificats APT dans `prod` et préparer la vérification du bundle stable 0.1.8 sur le site avant la première livraison test.
- Confirmer que le jeton du dépôt public peut appeler le workflow de livraison test du site et que l’environnement `prod` du site autorise le geste de William depuis `main`. Toute validation impliquant une publication attend la première livraison réelle.
- Avec William, préparer la hausse vers `0.1.9`, activer `PACKAGES_MYEASYTOOLKIT_COM_DEPLOY_ENABLED`, constater les octets en test et promouvoir `0.1.9`. Pendant la mise en œuvre, la variable, les versions Cargo, les secrets et les réglages des dépôts restent tels quels. La validation se déroule avec des données fictives.
