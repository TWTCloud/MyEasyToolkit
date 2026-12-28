# MyEasyToolkit

[Version française](README.fr.md)

MyEasyToolkit is an interactive terminal browser for finding and running Bash and PowerShell scripts. Point it at a local directory, an HTTP(S) index, or a GitHub repository or folder.

The public installation site is the supported way to install MyEasyToolkit. GitHub Releases contains signed distribution bundles marked as pre-releases for the publishing pipeline.

## Quick start

1. Follow the [installation guide](https://www.myeasytoolkit.com/en) for your platform.
2. Run `myeasytoolkit` and choose **Local**, **HTTP**, or **GitHub**.
3. Open a script with Enter, review its code, then press `x` to run it.

Use **Options** on the confirmation screen to pass arguments and environment variables to that script.

```sh
myeasytoolkit
myeasytoolkit https://github.com/community-scripts/ProxmoxVE
myeasytoolkit run https://scripts.example.com/tools/backup.sh
```

`run` opens a script for review and confirmation in an interactive terminal. On Unix, the single-script confirmation can also request `sudo`.

Use the arrow keys to navigate, `/` to search, Space to select several scripts, and `q` to quit; `?` shows the help. Mouse support depends on the terminal. The built-in console shows script output and accepts input.

Press `f` for favorites and recent sources. Starting without an address reopens your latest source when available. [Saved sources in the usage guide](docs/usage.en.md#saved-sources)

![MyEasyToolkit showing the scripts of a folder, two of them checked, and the code of the highlighted one](docs/images/myeasytoolkit-terminal.png)

Press `J` in the browser to view the saved execution history, with the script's source, duration and exit code.

Press `m` to make more room for the list. [Display settings and themes](docs/usage.en.md#display)

## Update

| Installation | Command |
| --- | --- |
| Debian and Ubuntu, through APT | `sudo apt update && sudo apt install --only-upgrade myeasytoolkit` |
| macOS, Windows, and Linux without APT | `myeasytoolkit update` |

`myeasytoolkit update` verifies the publisher's signature with a key built into the program before replacing it, and keeps the previous version. `myeasytoolkit update --check` only reports whether a newer version exists (exit code 100). If you are on 0.1.8 or earlier, run the installation command again after 0.1.9 is promoted, including on APT to install the new keyring. See the [update guide](docs/mise-a-jour.en.md) for exit codes and rollback.

## Platforms and limits

| Platform | Installation |
| --- | --- |
| Debian and Ubuntu, amd64 / arm64 | [Signed APT installation, repair, and removal](docs/installation-apt.md) |
| macOS and Windows, amd64 / arm64 | [Platform instructions](https://www.myeasytoolkit.com/en) |

A GitHub repository URL opens its default branch. A link such as `https://github.com/community-scripts/ProxmoxVE/tree/main/ct` opens a specific branch and folder. Set `MET_GITHUB_TOKEN` in the environment to access a private repository or use GitHub’s authenticated API limits. The tool keeps the token in memory and sends it only to the GitHub API.

Bash is required for `.sh` scripts and PowerShell for `.ps1` scripts. Remote scripts run with your account's permissions after confirmation. Only run code you have reviewed and trust. Use HTTPS for protected HTTP indexes.

Use `x` to review selected scripts and move or remove them before confirming the batch. See the [detailed usage guide](docs/usage.en.md) for search, keyboard shortcuts, and batch execution.

## Support and development

- Ask for help or report a bug in [GitHub Issues](https://github.com/TWTCloud/MyEasyToolkit/issues).
- Follow the [security policy](SECURITY.md) for private vulnerability reports.
- See [Contributing](CONTRIBUTING.md) for local development and tests.

## License

Starting with version 0.1.9, the project code is licensed under [AGPL-3.0-only](LICENSE). Previously published versions through 0.1.8 remain under GPL-3.0-only. See the [third-party notices](THIRD-PARTY.md) and the [distribution guide](docs/distribution.en.md#license-and-corresponding-source) for the corresponding source of each build.
