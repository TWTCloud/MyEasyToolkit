# Mettre à jour MyEasyToolkit

[English version](mise-a-jour.en.md)

| Installation | Commande |
| --- | --- |
| Debian et Ubuntu, par APT | `sudo apt update && sudo apt install --only-upgrade myeasytoolkit` |
| macOS, Windows, Linux hors APT | `myeasytoolkit update` |

Les versions jusqu’à la 0.1.8 n’ont pas cette commande : relancez une fois la commande d’installation de votre plateforme.

`myeasytoolkit update --check` indique si une version plus récente existe, sans rien installer. `myeasytoolkit update` l’installe à l’emplacement du programme lancé, y compris après une installation avec `MET_INSTALL_DIR`. Si le dossier est protégé, la commande le dit et propose la marche à suivre. Une installation gérée par APT n’est jamais modifiée : l’outil affiche la commande APT.

## Être prévenu d’une nouvelle version

L’interface le signale en bas de l’écran, sans rien installer. Au plus une fois par jour, elle télécharge en arrière-plan la description signée de la dernière publication ; la demande ne transmet que la version de l’outil. Sans réseau, seule une version déjà connue est signalée.

Pour ne jamais faire cette demande, définissez `MYEASYTOOLKIT_NO_UPDATE_CHECK=1`. Lancé avec `sudo` en gardant le dossier personnel d’un autre compte, l’outil ne demande et n’écrit rien. La date et la version connue sont dans le fichier `published-version` :

| Système | Dossier |
| --- | --- |
| macOS | `~/Library/Caches/myeasytoolkit` |
| Linux | `~/.cache/myeasytoolkit`, ou celui de `XDG_CACHE_HOME` |
| Windows | `%LOCALAPPDATA%\MyEasyToolkit` |

## Codes de sortie

| Code | Signification |
| --- | --- |
| 0 | À jour, ou mise à jour installée |
| 1 | Échec ; la version en place est conservée |
| 2 | Option inconnue |
| 3 | Installation gérée par APT : rien n’a été modifié |
| 100 | `--check` : une version plus récente est disponible |

## Revenir à la version précédente

La version remplacée reste à côté de la nouvelle, sous le nom `myeasytoolkit.previous` (`myeasytoolkit.previous.exe` sous Windows). Seule la dernière est conservée. Pour la rétablir :

```bash
mv ~/.local/bin/myeasytoolkit.previous ~/.local/bin/myeasytoolkit
```

```powershell
Move-Item -Force "$env:LOCALAPPDATA\MyEasyToolkit\bin\myeasytoolkit.previous.exe" "$env:LOCALAPPDATA\MyEasyToolkit\bin\myeasytoolkit.exe"
```

## Ce qui est vérifié

1. L’outil télécharge `manifest.json` et sa signature `manifest.json.minisig`. Le manifeste donne la version publiée, la taille et l’empreinte SHA-256 de chaque archive.
2. La signature est contrôlée avec les clés publiques intégrées au programme. Le serveur de téléchargement ne fournit jamais de clé : le compromettre ne suffit pas à faire installer un faux programme.
3. L’archive de la plateforme doit correspondre exactement au manifeste.
4. Une version plus ancienne que celle en place n’est pas installée.
5. Le nouveau programme doit démarrer et annoncer la version attendue. Il remplace alors l’ancien par renommage.

Au moindre écart, la version en place est conservée. Si l’outil signale une signature invalide, ne contournez pas le contrôle : [signalez-le en privé](../SECURITY.md).

## Vérifier une archive à la main

Avant une première installation, téléchargez dans le même dossier l’archive, `manifest.json` et `manifest.json.minisig` depuis `https://packages.myeasytoolkit.com/releases/latest/`. Vérifiez le manifeste avec [minisign](https://jedisct1.github.io/minisign/) et une clé de [`packaging/update-signing-keys.pub`](../packaging/update-signing-keys.pub) :

```bash
minisign -Vm manifest.json -P CLE_PUBLIQUE
```

Ouvrez ensuite `manifest.json` et contrôlez deux valeurs :

1. `version` est bien la version attendue. Comparez-la à celle de [`Cargo.toml`](../Cargo.toml) sur `main`, qui peut la devancer juste avant une publication.
2. `sha256` est l’empreinte de votre archive :

   ```bash
   shasum -a 256 myeasytoolkit-darwin-arm64.tar.gz
   ```

La signature `.minisig` propre à chaque archive prouve son origine, pas sa version : une ancienne archive signée la passe aussi. Elle ne suffit donc pas seule.

## Limites

- Un serveur compromis peut cacher une nouvelle version en continuant à servir une ancienne publication signée. Il ne peut ni la modifier ni faire revenir l’outil en arrière.
- La première installation par `install.sh` ou `install.ps1` repose sur HTTPS et sur une somme de contrôle du même serveur. La signature protège les mises à jour suivantes.
- Les clés et leur rotation sont décrites dans [Clé de signature des mises à jour](cle-signature-mises-a-jour.md).
