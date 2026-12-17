# Contributing to MyEasyToolkit

Open a [GitHub issue](https://github.com/TWTCloud/MyEasyToolkit/issues) to discuss a feature or report a bug. Reports and pull requests can be written in English or French.

Build and test with stable Rust from the repository root:

```sh
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
cargo run
```

For terminal changes, include the operating system, terminal, and an example of the script source using test data. Update both README versions when changing shared installation or support instructions. Update guides in both languages (`docs/usage.*.md`, `docs/mise-a-jour*.md`). Keep distribution and signing changes apart from routine documentation edits.

## Contribuer en français

Ouvrez une issue ou une pull request en français ou en anglais. Lancez les commandes ci-dessus depuis la racine du dépôt avec Rust stable. Pour un changement d’interface, indiquez le système, le terminal et une source de scripts de test. Répercutez les changements d’installation et de support dans les deux README, et ceux des guides dans leurs deux langues (`docs/usage.*.md`, `docs/mise-a-jour*.md`).
