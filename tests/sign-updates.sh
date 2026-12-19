#!/usr/bin/env bash
# Signe une publication factice avec une clé jetable, puis la fait lire par
# l'outil : le format produit en CI doit rester celui que le binaire accepte.
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
work="$(mktemp -d)"
server=''
trap '[[ -z "$server" ]] || kill "$server"; rm -rf "$work"' EXIT
site="$work/site"
release="$site/releases/latest"
mkdir -p "$release" "$work/home"
for name in darwin-amd64.tar.gz darwin-arm64.tar.gz linux-amd64.tar.gz linux-arm64.tar.gz windows-amd64.exe windows-arm64.exe; do
  printf 'fixture %s' "$name" > "$release/myeasytoolkit-$name"
done
printf 'paquet' > "$release/myeasytoolkit_9.9.9_amd64.deb"

new_key() { printf 'phrase\nphrase\n' | minisign -G -p "$work/$1.pub" -s "$work/$1.key" > /dev/null; }
new_key signer
new_key other
UPDATE_SIGNING_KEY="$(cat "$work/signer.key")"
export UPDATE_SIGNING_KEY UPDATE_SIGNING_PASSWORD=phrase
export MET_UPDATE_KEYS_FILE="$work/keys.pub"
sign() { bash "$root/packaging/sign-updates.sh" "$release" 9.9.9; }
refuse() {
  if "${@:2}" > /dev/null 2>&1; then echo "Devait échouer : $1" >&2; exit 1; fi
}

# La clé qui signe peut être n'importe laquelle des clés intégrées.
{ echo '# commentaire'; tail -n 1 "$work/other.pub"; tail -n 1 "$work/signer.pub"; } > "$MET_UPDATE_KEYS_FILE"
sign
cd "$release"
jq -e '.version == "9.9.9" and (.artifacts | length) == 6' manifest.json > /dev/null
jq -r '.artifacts | to_entries[] | "\(.value.sha256)  \(.key)"' manifest.json | sha256sum --check --strict --quiet
public="$(tail -n 1 "$work/signer.pub")"
minisign -Vqm myeasytoolkit-darwin-arm64.tar.gz -P "$public"
printf 'x' >> myeasytoolkit-darwin-arm64.tar.gz
refuse 'archive altérée' minisign -Vqm myeasytoolkit-darwin-arm64.tar.gz -P "$public"

python3 -m http.server 8765 --bind 127.0.0.1 --directory "$site" > /dev/null 2>&1 &
server=$!
cd "$root"
cargo build --locked
curl -fsS --retry 10 --retry-connrefused --retry-delay 1 -o /dev/null http://127.0.0.1:8765/releases/latest/manifest.json
export MET_UPDATE_BASE_URL=http://127.0.0.1:8765/ MET_UPDATE_KEYS="$public"
binary="${CARGO_TARGET_DIR:-target}/debug/myeasytoolkit"
code=0
HOME="$work/home" APPDATA="$work/home" XDG_CONFIG_HOME="$work/home" "$binary" update --check || code=$?
[[ "$code" == 100 ]] || { echo "Publication signée non reconnue par l'outil (code $code)." >&2; exit 1; }

UPDATE_SIGNING_PASSWORD=faux refuse 'mauvais mot de passe' sign
UPDATE_SIGNING_KEY='' refuse 'secret absent' sign
tail -n 1 "$work/other.pub" > "$MET_UPDATE_KEYS_FILE"
refuse 'clé non intégrée au binaire' sign
echo '# aucune clé' > "$MET_UPDATE_KEYS_FILE"
refuse 'aucune clé intégrée' sign
printf 'Signature des mises à jour vérifiée.\n'
