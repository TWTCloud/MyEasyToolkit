# Updating MyEasyToolkit

[Version française](mise-a-jour.md)

| Installation | Command |
| --- | --- |
| Debian and Ubuntu, through APT | `sudo apt update && sudo apt install --only-upgrade myeasytoolkit` |
| macOS, Windows, Linux without APT | `myeasytoolkit update` |

Versions up to 0.1.8 do not have this command: run the installation command of your platform again once.

`myeasytoolkit update --check` tells whether a newer version exists, without installing anything. `myeasytoolkit update` installs it where the running program is, including after an installation with `MET_INSTALL_DIR`. If the folder is protected, the command says so and tells you what to do. An installation managed by APT is never changed: the tool shows the APT command.

## Be told about a new version

The interface says so at the bottom of the screen, without installing anything. At most once a day, it downloads the signed description of the latest release in the background; the request only sends the version of the tool. Without a network, only a version already known is shown.

To never make this request, set `MYEASYTOOLKIT_NO_UPDATE_CHECK=1`. Started with `sudo` while keeping the home folder of another account, the tool asks and writes nothing. The date and the known version are in the file `published-version`:

| System | Folder |
| --- | --- |
| macOS | `~/Library/Caches/myeasytoolkit` |
| Linux | `~/.cache/myeasytoolkit`, or the one in `XDG_CACHE_HOME` |
| Windows | `%LOCALAPPDATA%\MyEasyToolkit` |

## Exit codes

| Code | Meaning |
| --- | --- |
| 0 | Up to date, or update installed |
| 1 | Failure; the installed version is kept |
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
2. The signature is checked with the public keys built into the program. The download server never provides a key: compromising it is not enough to get a fake program installed.
3. The archive of the platform must match the manifest exactly.
4. A version older than the installed one is not installed.
5. The new program must start and report the expected version. It then replaces the old one by renaming.

At the slightest mismatch, the installed version is kept. If the tool reports an invalid signature, do not work around the check: [report it privately](../SECURITY.md).

## Verify an archive by hand

Before a first installation, download the archive, `manifest.json` and `manifest.json.minisig` into the same folder from `https://packages.myeasytoolkit.com/releases/latest/`. Verify the manifest with [minisign](https://jedisct1.github.io/minisign/) and a key from [`packaging/update-signing-keys.pub`](../packaging/update-signing-keys.pub):

```bash
minisign -Vm manifest.json -P PUBLIC_KEY
```

Then open `manifest.json` and check two values:

1. `version` is the version you expect. Compare it with the one in [`Cargo.toml`](../Cargo.toml) on `main`, which may be ahead just before a release.
2. `sha256` is the hash of your archive:

   ```bash
   shasum -a 256 myeasytoolkit-darwin-arm64.tar.gz
   ```

The `.minisig` signature of each archive proves its origin, not its version: an old signed archive passes it too. It is therefore not enough on its own.

## Limits

- A compromised server can hide a new version by continuing to serve an old signed release. It can neither modify it nor make the tool go back.
- The first installation with `install.sh` or `install.ps1` relies on HTTPS and on a checksum from the same server. The signature protects the updates that follow.
- The keys and their rotation are described, in French, in [Clé de signature des mises à jour](cle-signature-mises-a-jour.md).
