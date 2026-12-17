#!/usr/bin/env bash
# Décrit les archives d'une publication dans manifest.json, puis signe le
# manifeste et chaque archive. « myeasytoolkit update » n'accepte que cela.
set -euo pipefail

if [[ $# -ne 2 ]]; then
  echo "Usage: $0 ARTIFACTS_DIR VERSION" >&2
  exit 2
fi
repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
trusted_keys="${MET_UPDATE_KEYS_FILE:-$repo_root/packaging/update-signing-keys.pub}"
version="$2"
[[ -n "${UPDATE_SIGNING_KEY:-}" && -n "${UPDATE_SIGNING_PASSWORD:-}" ]] || { echo 'Secrets de signature des mises à jour absents.' >&2; exit 1; }
trusted_keys="$(grep -v -e '^#' -e '^$' "$trusted_keys")" || { echo "Aucune clé publique de mise à jour n'est intégrée au dépôt." >&2; exit 1; }

cd "$1"
shopt -s nullglob
archives=(myeasytoolkit-*.tar.gz myeasytoolkit-*.exe)
[[ ${#archives[@]} -gt 0 ]] || { echo 'Aucune archive à signer.' >&2; exit 1; }
for archive in "${archives[@]}"; do
  jq -n --arg file "$archive" --argjson size "$(wc -c < "$archive")" \
    --arg sha256 "$(sha256sum "$archive" | cut -d ' ' -f1)" '{($file): {$size, $sha256}}'
done | jq -s --arg version "$version" \
  '{schema: 1, product: "myeasytoolkit", version: $version, artifacts: add}' > manifest.json

key_file="$(mktemp)"
trap 'rm -f "$key_file"' EXIT
printf '%s\n' "$UPDATE_SIGNING_KEY" > "$key_file"
printf '%s\n' "$UPDATE_SIGNING_PASSWORD" | minisign -S -s "$key_file" -m manifest.json "${archives[@]}" > /dev/null

# Une signature que les binaires déjà installés refuseraient ne doit pas sortir.
while read -r key; do
  if minisign -V -H -q -P "$key" -m manifest.json 2> /dev/null; then signer="$key"; fi
done <<< "$trusted_keys"
[[ -n "${signer:-}" ]] || { echo 'La clé de signature ne correspond à aucune clé intégrée au binaire.' >&2; exit 1; }
for archive in "${archives[@]}"; do minisign -V -H -q -P "$signer" -m "$archive"; done
printf 'Version %s signée : %s archives.\n' "$version" "${#archives[@]}"
