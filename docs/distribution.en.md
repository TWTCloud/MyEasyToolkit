# Promote a release

With `PACKAGES_MYEASYTOOLKIT_COM_DEPLOY_ENABLED` enabled, a successful CI build on `main` goes to test. Merging a Cargo version increase puts the exact `X.Y.Z` candidate on test. Other merges publish prereleases such as `0.1.9-test.N`.

For 0.1.9, update the site's verification to use the new stable certificate for new bundles and the previous certificate only for the existing 0.1.8 bundle. Add the minisign public keys, provision the `prod` secrets and run **Verify distribution signing key** before enabling delivery. The first test delivery publishes its own APT keyring. Promotion switches the stable APT index, keyring and launchers together. [Certificate fingerprints and secret names](distribution.md#configurer-les-signatures)

1. Merge the Cargo version increase and wait for `https://packages.myeasytoolkit.com/releases/test/X.Y.Z/manifest.json`. Try the archive for your platform from that snapshot, even if the test channel has moved on. [Verify an archive](mise-a-jour.en.md#verify-an-archive-by-hand)
2. William runs **Promote distribution** on `main` in `TWTCloud/MyEasyToolkit.com` and enters `X.Y.Z`. The site verifies the files served by test and promotes that signed bundle.
3. Check `releases/latest/manifest.json` and the stable APT index for `X.Y.Z`.

See the update guide for [joining test and returning to stable](mise-a-jour.en.md#switch-to-the-test-channel) and the French distribution guide for [signing and publishing prerequisites](distribution.md).

## License and corresponding source

Starting with version 0.1.9, MyEasyToolkit is distributed under [AGPL-3.0-only](../LICENSE). Previously published versions through 0.1.8 remain under GPL-3.0-only. [Third-party components](../THIRD-PARTY.md) retain their licenses.

See the French distribution guide for [finding the matching source archive and building offline](distribution.md#licence-et-sources-correspondantes).
