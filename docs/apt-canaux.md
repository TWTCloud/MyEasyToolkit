# Canaux APT

APT sélectionne le canal par la suite de la source. Une installation standard utilise `stable`. Pour essayer `test` et revenir à `stable`, suivez le [guide d’installation APT](installation-apt.md#choisir-la-suite-test-ou-revenir-à-stable). La commande de retour conserve un paquet plus récent, et une rétrogradation volontaire utilise l’option APT explicite avec la version souhaitée.

Les suites `stable` et `test` ont chacune leur certificat et un trousseau dédié avec `signed-by`. La 0.1.9 utilise MyEasyToolkit Release Signing pour stable et MyEasyToolkit Test Signing pour test. [Empreintes et secrets de publication](distribution.md#configurer-les-signatures)

La suite `test` ne distribue pas le paquet de confiance de stable. Son trousseau sera servi à l’adresse `https://packages.myeasytoolkit.com/apt/myeasytoolkit-test-keyring.gpg` dès la première livraison test. Le lanceur de test vérifie l’empreinte SHA-256 de ce fichier avant de configurer la source. Pour une configuration manuelle, obtenez le trousseau et confirmez son empreinte par un canal de confiance avant de l’utiliser.

Sous Linux, `MET_APT_SUITE=test MET_APT_SIGNING_SUBKEY=SOUS_CLE bash packaging/build-apt-repository.sh PAQUETS SORTIE EMPREINTE_PRINCIPALE` produit un dépôt signé de test. L’empreinte de sous-clé doit être complète et correspondre à la clé principale de test. Le mode historique `testing` reste disponible pour les préparations locales existantes. La construction stable conserve le paquet de clés et les notes Debian.

Le candidat final contient déjà les index signés des deux suites. Leurs champs `Suite` et `Codename` identifient chaque suite, et leurs listes référencent les mêmes `.deb`. La promotion installe l’index stable préassemblé et les paquets déjà testés. [Spécification des canaux](specs/canaux-distribution.md)

Les rotations stable suivent la [procédure de distribution](distribution.md#préparer-le-paquet-de-clés-publiques). La matrice `tests/compat-apt-prepare.sh` et `tests/compat-apt-client.sh` exerce les trousseaux séparés avec des sous-clés jetables, y compris sur Debian 10 et 11. La recette `tests/distribution-preview.sh` vérifie les index `stable` et `test` des distributions fictives.
