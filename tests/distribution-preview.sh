#!/usr/bin/env bash
# Assemble signed fixture distributions and stage a static site offline.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
work="$(mktemp -d)"
trap 'GNUPGHOME="$work/stable-gnupg" gpgconf --kill gpg-agent || true; GNUPGHOME="$work/test-gnupg" gpgconf --kill gpg-agent || true; rm -rf "$work"' EXIT
mkdir "$work/build" "$work/history"
cp -R "$root"/{src,.cargo,Cargo.toml,Cargo.lock,packaging,installers,LICENSE,README.md,THIRD-PARTY.md} "$work/build/"
(cd "$work/build" && cargo metadata --offline --locked --format-version 1 --no-deps) |
  jq -e 'any(.packages[]; .name == "myeasytoolkit" and .license == "AGPL-3.0-only")' >/dev/null

new_apt_key() {
  local name="$1" home="$work/$1-gnupg" fingerprint
  mkdir -m 700 "$home"
  local gpg=(gpg --homedir "$home" --batch --pinentry-mode loopback --passphrase preview)
  "${gpg[@]}" --quick-generate-key "MET Preview $name <preview-$name@example.invalid>" rsa2048 cert 0
  fingerprint="$("${gpg[@]}" --with-colons --list-secret-keys | awk -F: '$1 == "fpr" { print $10; exit }')"
  "${gpg[@]}" --quick-add-key "$fingerprint" rsa2048 sign 0
  # La certification tierce doit survivre à l’export sans la clé publique qui l’a émise.
  "${gpg[@]}" --quick-generate-key 'MET Preview Certification <cert@example.invalid>' rsa2048 cert 0 || return
  "${gpg[@]}" --local-user cert@example.invalid --quick-sign-key "$fingerprint" >/dev/null || return
  "${gpg[@]}" --export "$fingerprint" > "$work/$name.gpg"
  "${gpg[@]}" --armor --export-secret-subkeys "$fingerprint" > "$work/$name.secret"
  printf '%s\n' "$fingerprint"
}
stable_fingerprint="$(new_apt_key stable)"
test_fingerprint="$(new_apt_key test)"
export APT_SIGNING_KEY APT_TEST_SIGNING_KEY APT_SIGNING_PASSPHRASE=preview APT_TEST_SIGNING_PASSPHRASE=preview
APT_SIGNING_KEY="$(cat "$work/stable.secret")"
APT_TEST_SIGNING_KEY="$(cat "$work/test.secret")"
export MET_EXPECTED_APT_KEYRING="$work/stable.gpg" MET_EXPECTED_APT_TEST_KEYRING="$work/test.gpg"
printf '%s\n' "$stable_fingerprint" > "$work/stable.fingerprint"
printf '%s\n' "$test_fingerprint" > "$work/test.fingerprint"
SIGNING_KEY="$APT_SIGNING_KEY" SIGNING_PASSPHRASE=preview \
  bash "$root/tests/verify-signing-secret.sh" "$work/stable.fingerprint" "$work/stable.gpg"
SIGNING_KEY="$APT_TEST_SIGNING_KEY" SIGNING_PASSPHRASE=preview \
  bash "$root/tests/verify-signing-secret.sh" "$work/test.fingerprint" "$work/test.gpg"
if SIGNING_KEY="$APT_SIGNING_KEY" SIGNING_PASSPHRASE=preview \
  bash "$root/tests/verify-signing-secret.sh" "$work/test.fingerprint" "$work/test.gpg"; then
  echo 'Le secret stable doit être refusé pour le canal test.' >&2
  exit 1
fi
printf 'preview\npreview\n' | minisign -G -p "$work/update.pub" -s "$work/update.key" >/dev/null
tail -n 1 "$work/update.pub" > "$work/build/packaging/update-signing-keys.pub"
export MET_UPDATE_KEYS_FILE="$work/build/packaging/update-signing-keys.pub"
export UPDATE_SIGNING_KEY UPDATE_SIGNING_PASSWORD=preview
UPDATE_SIGNING_KEY="$(cat "$work/update.key")"

cd "$work/history"
git init -q
git config user.name Fixture
git config user.email fixture@example.invalid
for path in packaging installers LICENSE THIRD-PARTY.md; do ln -s "$work/build/$path" "$path"; done
commit() {
  printf '[package]\nversion = "%s"\n' "$1" > Cargo.toml
  git add Cargo.toml
  git commit -qm "$2" --allow-empty
  git rev-parse HEAD
}
commit 9.8.6 base >/dev/null
candidate="$(commit 9.8.7 candidate)"
daily="$(commit 9.8.7 daily)"
lower="$(commit 9.8.5 lower)"
if python3 packaging/distribution-version.py "$lower"; then
  echo 'A decreasing Cargo version must fail.' >&2
  exit 1
fi

case "$(uname -m)" in x86_64) native=amd64; other=arm64 ;; aarch64|arm64) native=arm64; other=amd64 ;; *) exit 1 ;; esac
export CI_RUN_ID=123 CI_RUN_ATTEMPT=1
build_bundle() {
  local label="$1" revision="$2" expected="$3" info debian_version artifacts="$work/build/dist"
  info="$(python3 packaging/distribution-version.py "$revision")"
  [[ "$(jq -er '.version' <<< "$info")" == "$expected" ]]
  debian_version="$(jq -er '.debian_version' <<< "$info")"
  (
    cd "$work/build"
    export MET_DISTRIBUTION_VERSION="$expected" PLATFORM=linux ARCHITECTURE="$native"
    export MET_SOURCE_URL="https://example.invalid/test-$revision/myeasytoolkit-source.tar.gz"
    export CARGO_TARGET_DIR="$work/build/target"
    bash packaging/build-deb.sh "$debian_version"
    [[ "$(target/release/myeasytoolkit --version)" == "myeasytoolkit $MET_DISTRIBUTION_VERSION" ]]
    bash packaging/package-unix.sh target/release
  )
  # Shape fixtures for platforms outside this job. The native Linux archive and
  # package use the executable built above with the embedded temporary key.
  for arch in amd64 arm64; do
    printf '%s\n' "$label-win-$arch" > "$artifacts/myeasytoolkit-windows-$arch.exe"
    cp "$artifacts/myeasytoolkit-linux-$native.tar.gz" "$artifacts/myeasytoolkit-darwin-$arch.tar.gz"
  done
  cp "$artifacts/myeasytoolkit-linux-$native.tar.gz" "$artifacts/myeasytoolkit-linux-$other.tar.gz"
  local other_package
  other_package="$(mktemp -d "$work/other.XXXXXX")"
  dpkg-deb -R "$artifacts/myeasytoolkit_${debian_version}_$native.deb" "$other_package"
  grep -Fxq 'License: AGPL-3.0-only' "$other_package/usr/share/doc/myeasytoolkit/copyright"
  tail -n +5 "$other_package/usr/share/doc/myeasytoolkit/copyright" | cmp "$root/LICENSE" -
  sed -i "s/^Architecture: .*/Architecture: $other/" "$other_package/DEBIAN/control"
  dpkg-deb -Zxz --build --root-owner-group "$other_package" "$artifacts/myeasytoolkit_${debian_version}_$other.deb"
  RELEASE_REVISION="$revision" MET_SOURCE_URL="https://example.invalid/test-$revision/myeasytoolkit-source.tar.gz" \
    bash packaging/sign-distribution.sh "$artifacts" "$work/$label" "$stable_fingerprint" "$test_fingerprint"
  mv "$artifacts" "$work/artifacts-$label"
}
build_bundle daily "$daily" '9.8.8-test.3'
build_bundle candidate "$candidate" '9.8.7'
dpkg --compare-versions '9.8.7~test.2' lt '9.8.7'
dpkg --compare-versions '9.8.7' lt '9.8.8~test.3'

python3 "$root/tests/distribution-preview.py" "$work"
if [[ $# -eq 1 ]]; then
  mkdir "$1"
  cp "$work"/{candidate,daily}.tar.gz{,.sig} "$work/candidate/apt/myeasytoolkit-archive-keyring.gpg" "$1/"
fi
