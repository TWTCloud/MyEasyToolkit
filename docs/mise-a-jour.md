# Mettre à jour MyEasyToolkit

[English version](mise-a-jour.en.md)

| Installation | Commande |
| --- | --- |
| Debian et Ubuntu, par APT | `sudo apt update && sudo apt install --only-upgrade myeasytoolkit` |
| macOS, Windows, Linux hors APT | `myeasytoolkit update` |

Les versions jusqu’à la 0.1.8 nécessitent de relancer une fois la commande d’installation de votre plateforme. Pour une installation APT, suivez la [procédure après la promotion de la 0.1.9](installation-apt.md#installer-ou-rétablir-le-dépôt-stable).

`myeasytoolkit update --check` indique si une version plus récente existe, sans rien installer. `myeasytoolkit update` l’installe à l’emplacement du programme lancé, y compris après une installation avec `MET_INSTALL_DIR`. Si le dossier est protégé, la commande propose la marche à suivre. Pour les installations gérées par APT, la commande indique comment utiliser APT.

## Passer sur le canal test

Stable est le canal par défaut. Pour suivre test dès qu’il est disponible, lancez `myeasytoolkit update --channel test`, puis `myeasytoolkit update`. La première commande enregistre le canal pour votre compte. La seconde installe une version signée plus récente.

Si votre version ne propose pas encore le choix du canal, utilisez le lanceur test de votre plateforme.

```bash
curl -fsSL https://packages.myeasytoolkit.com/releases/test/install.sh | bash -s -- --channel test
```

```powershell
& ([ScriptBlock]::Create((Invoke-RestMethod https://packages.myeasytoolkit.com/releases/test/install.ps1))) -Channel test
```

Les installations Debian et Ubuntu suivent la [suite APT choisie](apt-canaux.md).

## Revenir au canal stable

Lancez `myeasytoolkit update --channel stable`, puis `myeasytoolkit update`. Si stable est plus ancien, le binaire en place est conservé jusqu’à ce que le canal le rattrape. Pour installer volontairement une version stable plus ancienne, utilisez `myeasytoolkit update --allow-downgrade X.Y.Z` en saisissant la version stable signée proposée. Cet accord vaut uniquement pour cette commande et cette version.

## Être prévenu d’une nouvelle version

L’interface le signale en bas de l’écran, sans rien installer. Au plus une fois par jour, elle télécharge en arrière-plan la description signée de la dernière publication du canal sélectionné. Sans réseau, seule une version déjà connue de ce canal est signalée. APT informe les installations dont il assure les mises à jour.

Pour désactiver cette demande, définissez `MYEASYTOOLKIT_NO_UPDATE_CHECK=1`. Lancé avec `sudo` en gardant le dossier personnel d’un autre compte, l’outil ne demande et n’écrit rien. La date et la version connue sont dans `published-version` pour stable et `published-test-version` pour test.

| Système | Dossier |
| --- | --- |
| macOS | `~/Library/Caches/myeasytoolkit` |
| Linux | `~/.cache/myeasytoolkit`, ou celui de `XDG_CACHE_HOME` |
| Windows | `%LOCALAPPDATA%\MyEasyToolkit` |

## Codes de sortie

| Code | Signification |
| --- | --- |
| 0 | Succès, y compris si aucune version plus récente n’existe |
| 1 | Échec, version en place conservée |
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
2. La signature est contrôlée avec les clés publiques intégrées au programme.
3. L’archive de la plateforme doit correspondre exactement au manifeste.
4. Stable exige une version finale. Une rétrogradation stable exige l’autorisation explicite de la version exacte.
5. Le nouveau programme doit démarrer et annoncer la version attendue. Il remplace alors l’ancien par renommage.

Au moindre écart, la version en place est conservée. Si l’outil signale une signature invalide, ne contournez pas le contrôle : [signalez-le en privé](../SECURITY.md).

## Vérifier une archive à la main

Avant une première installation, téléchargez dans le même dossier l’archive, `manifest.json` et `manifest.json.minisig`. Le canal stable les sert sous `https://packages.myeasytoolkit.com/releases/latest/` et le canal test sous `https://packages.myeasytoolkit.com/releases/test/`. Vérifiez le manifeste avec [minisign](https://jedisct1.github.io/minisign/) et une clé de [`packaging/update-signing-keys.pub`](../packaging/update-signing-keys.pub).

```bash
minisign -Vm manifest.json -P CLE_PUBLIQUE
```

Ouvrez ensuite `manifest.json` et contrôlez deux valeurs :

1. `version` est la version attendue. Les préversions de test portent un suffixe `-test.N`.
2. `sha256` est l’empreinte de votre archive :

   ```bash
   shasum -a 256 myeasytoolkit-darwin-arm64.tar.gz
   ```

La signature `.minisig` propre à chaque archive prouve son origine, pas sa version : une ancienne archive signée la passe aussi. Elle ne suffit donc pas seule.

## Limites

- Un serveur compromis peut cacher une nouvelle version en continuant à servir une ancienne publication signée. La signature protège les octets et la comparaison de versions empêche une rétrogradation sans autorisation explicite.
- La première installation par `install.sh` ou `install.ps1` repose sur HTTPS et sur une somme de contrôle du même serveur. La signature protège les mises à jour suivantes.
- Les clés et leur rotation sont décrites dans [Clé de signature des mises à jour](cle-signature-mises-a-jour.md).
