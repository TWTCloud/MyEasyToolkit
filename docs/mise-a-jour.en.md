# Updating MyEasyToolkit

[Version française](mise-a-jour.md)

| Installation | Command |
| --- | --- |
| Debian and Ubuntu, through APT | `sudo apt update && sudo apt install --only-upgrade myeasytoolkit` |
| macOS, Windows, Linux without APT | `myeasytoolkit update` |

If you are using version 0.1.8 or earlier, run the installation command for your platform again once. Once 0.1.9 is promoted, APT will reject the new stable index with the 0.1.8 keyring and cannot fetch the new keyring package through a regular update. Run `curl -fsSL https://myeasytoolkit.com/install.sh | bash` after promotion to install the new keyring and upgrade.

`myeasytoolkit update --check` tells whether a newer version exists, without installing anything. `myeasytoolkit update` installs it where the running program is, including after an installation with `MET_INSTALL_DIR`. If the folder is protected, the command tells you what to do. For APT-managed installations, the command shows how to use APT.

## Switch to the test channel

Stable is the default channel. When test is available, run `myeasytoolkit update --channel test`, then `myeasytoolkit update`. The first command saves the channel for your account. The second installs a newer signed release.

If your version does not yet support channel selection, use the test installer for your platform.

```bash
curl -fsSL https://packages.myeasytoolkit.com/releases/test/install.sh | bash -s -- --channel test
```

```powershell
& ([ScriptBlock]::Create((Invoke-RestMethod https://packages.myeasytoolkit.com/releases/test/install.ps1))) -Channel test
```

Debian and Ubuntu installations follow their [selected APT suite](apt-canaux.md).

## Switch back to stable

Run `myeasytoolkit update --channel stable`, then `myeasytoolkit update`. If stable is older, the installed binary stays in place until the stable channel catches up. To deliberately install an older stable release, run `myeasytoolkit update --allow-downgrade X.Y.Z` with the exact signed stable version being offered. The permission applies to that command and version only.

## Be told about a new version

The interface reports new releases at the bottom of the screen. At most once a day, it downloads the signed description of the latest release on your selected channel. Offline, it can show a version already known for that channel. APT reports updates for the installations it manages.

To disable this request, set `MYEASYTOOLKIT_NO_UPDATE_CHECK=1`. Started with `sudo` while keeping the home folder of another account, the tool asks and writes nothing. The date and known version are in `published-version` for stable and `published-test-version` for test.

| System | Folder |
| --- | --- |
| macOS | `~/Library/Caches/myeasytoolkit` |
| Linux | `~/.cache/myeasytoolkit`, or the one in `XDG_CACHE_HOME` |
| Windows | `%LOCALAPPDATA%\MyEasyToolkit` |

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Success, including when there is no newer version |
| 1 | Failure, installed version kept |
| 2 | Unknown option |
| 3 | Installation managed by APT: nothing was changed |
| 100 | `--check`: a newer version is available |

## Return to the previous version

The replaced version stays beside the new one, as `myeasytoolkit.previous` (`myeasytoolkit.previous.exe` on Windows). Only the last one is kept. To restore it:

```bash
mv ~/.local/bin/myeasytoolkit.previous ~/.local/bin/myeasytoolkit
```

```powershell
Move-Item -Force "$env:LOCALAPPDATA\MyEasyToolkit\bin\myeasytoolkit.previous.exe" "$env:LOCALAPPDATA\MyEasyToolkit\bin\myeasytoolkit.exe"
```

## What is verified

1. The tool downloads `manifest.json` and its signature `manifest.json.minisig`. The manifest gives the published version, and the size and SHA-256 hash of each archive.
2. The signature is checked with the public keys built into the program.
3. The archive of the platform must match the manifest exactly.
4. Stable requires a final release. A stable downgrade requires explicit permission for the exact version.
5. The new program must start and report the expected version. It then replaces the old one by renaming.

At the slightest mismatch, the installed version is kept. If the tool reports an invalid signature, do not work around the check: [report it privately](../SECURITY.md).

## Verify an archive by hand

Before a first installation, download the archive, `manifest.json` and `manifest.json.minisig` into the same folder. Stable serves them under `https://packages.myeasytoolkit.com/releases/latest/` and test under `https://packages.myeasytoolkit.com/releases/test/`. Verify the manifest with [minisign](https://jedisct1.github.io/minisign/) and a key from [`packaging/update-signing-keys.pub`](../packaging/update-signing-keys.pub).

```bash
minisign -Vm manifest.json -P PUBLIC_KEY
```

Then open `manifest.json` and check two values:

1. `version` is the release you expect. Test prereleases carry a `-test.N` suffix.
2. `sha256` is the hash of your archive:

   ```bash
   shasum -a 256 myeasytoolkit-darwin-arm64.tar.gz
   ```

The `.minisig` signature of each archive proves its origin, not its version: an old signed archive passes it too. It is therefore not enough on its own.

## Limits

- A compromised server can hide a new version by continuing to serve an old signed release. The signature protects the bytes and the version check prevents a downgrade without explicit permission.
- The first installation with `install.sh` or `install.ps1` relies on HTTPS and on a checksum from the same server. The signature protects the updates that follow.
- The keys and their rotation are described, in French, in [Clé de signature des mises à jour](cle-signature-mises-a-jour.md).
