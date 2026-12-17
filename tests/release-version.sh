#!/usr/bin/env bash
set -euo pipefail

work="$(mktemp -d)"
python3 -m http.server 8766 --bind 127.0.0.1 --directory "$work" > /dev/null 2>&1 &
server=$!
trap 'kill "$server" 2> /dev/null || true; rm -rf "$work"' EXIT
curl -fsS --retry 10 --retry-connrefused --retry-delay 1 -o /dev/null http://127.0.0.1:8766/
export MET_MANIFEST_URL=http://127.0.0.1:8766/manifest.json
accept() { bash packaging/validate-release-version.sh "$1" > /dev/null; }
refuse() {
  if accept "$2" 2> /dev/null; then echo "Devait être refusé : $1" >&2; exit 1; fi
}

accept 0.1.8 # Aucun manifeste en ligne : première publication signée.
refuse 'préversion' 0.2.0-rc.1

printf '{"version":"0.1.9"}' > "$work/manifest.json"
accept 0.1.10
accept 1.0.0
refuse 'version déjà publiée' 0.1.9
refuse 'version plus ancienne' 0.1.8

printf '<html>' > "$work/manifest.json"
refuse 'manifeste illisible' 9.9.9
mv "$work/manifest.json" "$work/autre"
mkdir "$work/manifest.json"
refuse 'réponse ni 200 ni 404' 9.9.9
kill "$server"
refuse 'serveur injoignable' 9.9.9
