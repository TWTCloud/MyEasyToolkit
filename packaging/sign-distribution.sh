#!/usr/bin/env bash
set -euo pipefail

if [[ $# -ne 4 ]]; then
  echo 'Usage: sign-distribution.sh ARTIFACTS_DIR OUTPUT_DIR STABLE_FINGERPRINT TEST_FINGERPRINT' >&2
  exit 2
fi
artifacts="$1"
output="$2"
stable_fingerprint="$3"
test_fingerprint="$4"
: "${RELEASE_REVISION:?}" "${CI_RUN_ID:?}" "${CI_RUN_ATTEMPT:?}" "${MET_SOURCE_URL:?}"
: "${APT_SIGNING_KEY:?}" "${APT_SIGNING_PASSPHRASE:?}" "${APT_TEST_SIGNING_KEY:?}" "${APT_TEST_SIGNING_PASSPHRASE:?}"
update_keys="${MET_UPDATE_KEYS_FILE:-packaging/update-signing-keys.pub}"
[[ "$CI_RUN_ID" =~ ^[1-9][0-9]*$ && "$CI_RUN_ATTEMPT" =~ ^[1-9][0-9]*$ ]]
[[ "$stable_fingerprint" =~ ^[A-F0-9]{40}$ && "$test_fingerprint" =~ ^[A-F0-9]{40}$ && "$stable_fingerprint" != "$test_fingerprint" ]] || {
  echo 'Deux empreintes APT distinctes et validées sont requises.' >&2
  exit 1
}
if [[ -e "$output" || -e "$output.tar.gz" || -e "$output.tar.gz.sig" ]]; then
  echo 'La sortie de signature existe déjà.' >&2
  exit 1
fi
version_info="$(python3 packaging/distribution-version.py "$RELEASE_REVISION")"
version="$(jq -er '.version' <<< "$version_info")"
debian_version="$(jq -er '.debian_version' <<< "$version_info")"
scratch="$(mktemp -d)"
trap 'GNUPGHOME="$scratch/stable" gpgconf --kill gpg-agent || true; GNUPGHOME="$scratch/test" gpgconf --kill gpg-agent || true; rm -rf "$scratch"' EXIT

load_key() {
  local fingerprint="$1" exported_secret="$2" passphrase="$3"
  mkdir -m 700 "$GNUPGHOME"
  printf '%s' "$exported_secret" | gpg --batch --import
  (umask 077; printf '%s' "$passphrase" > "$GNUPGHOME/passphrase")
  local keys
  keys="$(gpg --batch --with-colons --with-fingerprint --with-subkey-fingerprint --list-secret-keys)"
  if ! awk -F: -v expected="$fingerprint" '
    $1 == "sec" { count++; primary=1; if ($15 != "#") invalid=1 }
    $1 == "fpr" && primary { primary=0; if ($10 != expected) invalid=1 }
    END { exit(count != 1 || invalid) }
  ' <<< "$keys"; then
    echo 'La clé APT doit être un export de sous-clé de la clé publique attendue.' >&2
    return 1
  fi
  awk -F: '
    $1 == "ssb" { signing=index($12, "s") && $15 != "#" }
    $1 == "fpr" && signing { print $10; signing=0 }
  ' <<< "$keys"
}

# Verify the Debian packages contain the same Linux executable as the CI archives.
for arch in amd64 arm64; do
  package="$artifacts/myeasytoolkit_${debian_version}_$arch.deb"
  [[ "$(dpkg-deb -f "$package" Version)" == "$debian_version" ]]
  [[ "$(dpkg-deb -f "$package" Architecture)" == "$arch" ]]
  dpkg-deb --fsys-tarfile "$package" | tar -xO ./usr/bin/myeasytoolkit > "$scratch/debian-binary"
  tar -xOzf "$artifacts/myeasytoolkit-linux-$arch.tar.gz" myeasytoolkit > "$scratch/archive-binary"
  cmp "$scratch/debian-binary" "$scratch/archive-binary"
done

# A build can finish after a later commit. Use the date of the validated
# revision for both suites so an index follows main's commit order.
MET_APT_RELEASE_DATE="$(LC_ALL=C date -u -R -d "@$(git show -s --format=%ct "$RELEASE_REVISION")")"
export MET_APT_RELEASE_DATE
export GNUPGHOME="$scratch/test" MET_GPG_PASSPHRASE_FILE="$scratch/test/passphrase"
test_subkey="$(load_key "$test_fingerprint" "$APT_TEST_SIGNING_KEY" "$APT_TEST_SIGNING_PASSPHRASE")"
[[ "$test_subkey" =~ ^[A-F0-9]{40}$ ]] || { echo 'Une seule sous-clé de signature APT test est requise.' >&2; exit 1; }
MET_APT_SUITE=test MET_APT_SIGNING_SUBKEY="$test_subkey" \
  bash packaging/build-apt-repository.sh "$artifacts" "$scratch/test-apt" "$test_fingerprint"
if [[ -n "${MET_EXPECTED_APT_TEST_KEYRING:-}" ]]; then
  cmp "$MET_EXPECTED_APT_TEST_KEYRING" "$scratch/test-apt/myeasytoolkit-archive-keyring.gpg"
fi
MET_APT_TEST_KEY_SHA256="$(sha256sum "$scratch/test-apt/myeasytoolkit-archive-keyring.gpg" | cut -d ' ' -f1)"
export MET_APT_TEST_KEY_SHA256

export GNUPGHOME="$scratch/stable" MET_GPG_PASSPHRASE_FILE="$scratch/stable/passphrase"
stable_subkey="$(load_key "$stable_fingerprint" "$APT_SIGNING_KEY" "$APT_SIGNING_PASSPHRASE")"
[[ "$stable_subkey" =~ ^[A-F0-9]{40}$ ]] || { echo 'Une seule sous-clé de signature APT stable est requise.' >&2; exit 1; }
MET_APT_SIGNING_SUBKEY="$stable_subkey" bash packaging/stage-release.sh "$artifacts" "$output" "$stable_fingerprint"
if [[ -n "${MET_EXPECTED_APT_KEYRING:-}" ]]; then
  cmp "$MET_EXPECTED_APT_KEYRING" "$output/apt/myeasytoolkit-archive-keyring.gpg"
fi
cp -R "$scratch/test-apt/dists/test" "$output/apt/dists/test"
cp "$scratch/test-apt/myeasytoolkit-archive-keyring.gpg" "$output/apt/myeasytoolkit-test-keyring.gpg"
if [[ "$(jq -r '.candidate' <<< "$version_info")" != true ]]; then
  rm -r "$output/apt/dists/stable" "$output/apt/changelogs" "$output/apt/pool/main/m/myeasytoolkit-archive-keyring"
fi

MET_UPDATE_KEYS_FILE="$update_keys" bash packaging/sign-updates.sh "$output/releases/latest" "$version"
cp "$update_keys" "$output/update-signing-keys.pub"
jq --argjson id "$CI_RUN_ID" --argjson attempt "$CI_RUN_ATTEMPT" \
  '. + {schema: 1, ci_run_id: $id, ci_run_attempt: $attempt}' <<< "$version_info" > "$output/provenance.json"
tar -C "$output" -czf "$output.tar.gz" apt releases install.sh install.ps1 _headers provenance.json update-signing-keys.pub
gpg --batch --yes --pinentry-mode loopback --passphrase-file "$MET_GPG_PASSPHRASE_FILE" \
  --local-user "$stable_subkey!" --detach-sign --output "$output.tar.gz.sig" "$output.tar.gz"
gpgv --keyring "$(cd "$output" && pwd)/apt/myeasytoolkit-archive-keyring.gpg" "$output.tar.gz.sig" "$output.tar.gz"
