# Installation, réparation et désinstallation APT

Ces commandes concernent Debian et Ubuntu sur `amd64` et `arm64`. Elles utilisent Bash, Python 3, curl et les certificats CA du système. Le lanceur demande les droits via `sudo` si nécessaire. Les trois commandes deviennent disponibles avec la publication de l’archive signée et du site de distribution.

## Installer ou rétablir le dépôt stable

```bash
curl -fsSL https://myeasytoolkit.com/install.sh | bash
```

Une relance peut rétablir la source dédiée et remplacer un trousseau absent, illisible ou obsolète. APT vérifie l’index avec le trousseau indiqué par `Signed-By`. Le lanceur demande des listes neuves et limite la validité de l’index à 90 jours. APT applique aussi le champ `Valid-Until` lorsque le dépôt le publie. Les fichiers APT précédents sont rétablis si une erreur survient pendant leur remplacement. En cas d’installation de paquet interrompue, utilisez la commande de réparation.

APT utilise la source `/etc/apt/sources.list.d/myeasytoolkit.list` et le fichier `/usr/share/keyrings/myeasytoolkit-archive-keyring.gpg`, géré par le paquet `myeasytoolkit-archive-keyring`.

À la promotion de la 0.1.9, APT refusera le nouvel index stable avec le trousseau de la 0.1.8 et ne pourra donc pas télécharger le nouveau paquet de clés par une mise à jour ordinaire. Relancez la commande d’installation ci-dessus après la promotion pour installer le nouveau trousseau et la mise à jour.

## Choisir la suite test ou revenir à stable

Lorsque le canal test est publié, lancez la commande suivante pour remplacer la suite de la source dédiée. Le lanceur vérifie le trousseau APT de test et l’installe dans `/usr/share/keyrings/myeasytoolkit-test-keyring.gpg`.

```bash
curl -fsSL https://packages.myeasytoolkit.com/releases/test/install.sh | bash -s -- --channel test
```

Après la promotion de la 0.1.9, reprenez le même lanceur avec `--channel stable` pour retrouver la suite stable. Il conserve le paquet déjà installé si sa version est supérieure et rétablit la source stable. APT proposera ensuite ses nouvelles versions. Pour installer volontairement une version stable plus ancienne, trouvez sa version exacte avec `apt-cache policy myeasytoolkit`, puis confirmez l’opération avec `sudo apt-get --allow-downgrades install myeasytoolkit=VERSION`.

**English.** Use the command above to switch this APT source to test with its own keyring. After 0.1.9 is promoted, run it with `--channel stable` to return to the stable source while keeping any newer installed package. To explicitly downgrade, find the exact stable version using `apt-cache policy myeasytoolkit` and confirm `sudo apt-get --allow-downgrades install myeasytoolkit=VERSION`.

## Réparer une installation

```bash
curl -fsSL https://packages.myeasytoolkit.com/repair.sh | bash
```

Le lanceur vérifie le dépôt signé, l’état et l’intégrité des paquets, puis teste `myeasytoolkit --version` et `myeasytoolkit --help`. Il termine une configuration de paquet interrompue et restaure les fichiers de l’application à partir de la même version si elle est disponible dans le dépôt signé. Il peut actualiser le paquet de clés stable à la suite d’une rotation. Sur la suite test, utilisez `https://packages.myeasytoolkit.com/releases/test/repair.sh` pour obtenir le lanceur à jour. Les données de l’application sont conservées.

## Désinstaller et purger

```bash
curl -fsSL https://packages.myeasytoolkit.com/uninstall.sh | bash
```

Dans un terminal interactif, vérifiez l’aperçu puis tapez `OUI` et `PURGER` (`YES` et `PURGE` si le terminal n’est pas en français). Le lanceur retire les deux paquets, la source et le trousseau dédiés et les résidus qu’il reconnaît, y compris lorsque les paquets ont déjà été retirés. Il conserve les données utilisateur et les fichiers dont il ne peut pas établir l’appartenance. En cas de montage, de lien ou d’usage partagé, il interrompt la purge pour laisser l’administrateur examiner le chemin indiqué.

Sur la suite test, utilisez `https://packages.myeasytoolkit.com/releases/test/uninstall.sh`. Le lanceur à jour sait retirer les deux trousseaux dédiés.

Après une interruption, relancez la même commande. Elle présente les actions restantes et demande à nouveau les deux confirmations. Le journal de reprise se trouve dans `/var/lib/myeasytoolkit-apt-removal.json`.
