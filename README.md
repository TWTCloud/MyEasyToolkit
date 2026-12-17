# MyEasyToolkit

[Version française](README.fr.md)

MyEasyToolkit is an interactive terminal browser for finding and running Bash and PowerShell scripts. Point it at a local directory, an HTTP(S) index, or a public GitHub repository.

The public installation site is the supported way to install MyEasyToolkit. GitHub Releases contains signed distribution bundles marked as pre-releases for the publishing pipeline.

## Quick start

1. Follow the [installation guide](https://www.myeasytoolkit.com/en) for your platform.
2. Run `myeasytoolkit` and choose **Local**, **HTTP**, or **GitHub**.
3. Open a script with Enter, review its code, then press `x` to run it.

```sh
myeasytoolkit
myeasytoolkit https://github.com/community-scripts/ProxmoxVE
```

Use the arrow keys to navigate, `/` to search, Space to select several scripts, and `q` to quit; `?` shows the help. Mouse support depends on the terminal. The built-in console shows script output and accepts input.

![MyEasyToolkit showing the scripts of a folder, two of them checked, and the code of the highlighted one](docs/images/myeasytoolkit-terminal.png)

## Platforms and limits

| Platform | Installation |
| --- | --- |
| Debian and Ubuntu, amd64 / arm64 | [Signed APT installation, repair, and removal](docs/installation-apt.md) |
| macOS and Windows, amd64 / arm64 | [Platform instructions](https://www.myeasytoolkit.com/en) |

Bash is required for `.sh` scripts and PowerShell for `.ps1` scripts. GitHub browsing uses the default branch of a public repository. GitHub rate limits apply. Remote scripts run with your account's permissions after confirmation. Only run code you have reviewed and trust. Use HTTPS for protected HTTP indexes.

See the [detailed usage guide in French](docs/usage.fr.md) for search, keyboard shortcuts, and batch execution.

## Support and development

- Ask for help or report a bug in [GitHub Issues](https://github.com/TWTCloud/MyEasyToolkit/issues).
- Follow the [security policy](SECURITY.md) for private vulnerability reports.
- See [Contributing](CONTRIBUTING.md) for local development and tests.

## License

The project code is licensed under [GPL-3.0-only](LICENSE). See the [third-party notices](THIRD-PARTY.md) and the [distribution guide](docs/distribution.md#licence-et-sources-correspondantes) for the corresponding source of licensed builds.
