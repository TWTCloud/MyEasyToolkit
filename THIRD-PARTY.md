# Third-party components

MyEasyToolkit code contributed by William Boglietti is licensed under **GNU GPL version 3 only**. The project includes [the GPL text](LICENSE). Third-party code and data retain their upstream licenses.

The corresponding source archive for each new binary distribution includes the two Cargo lockfiles, build scripts, and the vendored crates with their original notices. The application and the experimental OpenPGP verifier use separate manifests. The experimental verifier is included as source.

The application uses MPL-2.0 crates including `cssparser`, `cssparser-macros`, `dtoa-short`, and `selectors`. Their source and notices travel with the archive under their upstream terms. The certificate data in `webpki-roots` is covered by CDLA-Permissive-2.0. The vendored crate manifests and included license files identify applicable terms for the pinned versions.

See [distribution documentation](docs/distribution.md) for the source archive location and offline build instructions.
