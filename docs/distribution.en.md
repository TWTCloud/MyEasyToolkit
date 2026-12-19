# Promote a release

With `PACKAGES_MYEASYTOOLKIT_COM_DEPLOY_ENABLED` enabled, a successful CI build on `main` goes to test. Merging a Cargo version increase puts the exact `X.Y.Z` candidate on test. Other merges publish prereleases such as `0.1.9-test.N`.

1. Merge the Cargo version increase, then check the candidate at `https://packages.myeasytoolkit.com/releases/test/X.Y.Z/` and try that version.
2. William runs **Promote distribution** on `main` in `TWTCloud/MyEasyToolkit.com` and enters `X.Y.Z`. The site verifies the files served by test and promotes that signed bundle.
3. Check `releases/latest/manifest.json` and the stable APT index for `X.Y.Z`.

See the update guide for [joining test and returning to stable](mise-a-jour.en.md#switch-to-the-test-channel) and the French distribution guide for [signing and publishing prerequisites](distribution.md).
