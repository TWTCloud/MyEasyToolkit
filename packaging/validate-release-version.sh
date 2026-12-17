#!/usr/bin/env bash
# « myeasytoolkit update » n'installe qu'une version strictement supérieure :
# republier la même n'atteindrait jamais les installations directes.
set -euo pipefail

version="${1:?Version à publier absente}"
url="${MET_MANIFEST_URL:-https://packages.myeasytoolkit.com/releases/latest/manifest.json}"
format='^[0-9]+\.[0-9]+\.[0-9]+$'

[[ "$version" =~ $format ]] || { echo "Version non publiable : $version (X.Y.Z attendu)." >&2; exit 1; }
response="$(curl -sS --retry 3 -w '\n%{http_code}' "$url")"
case "${response##*$'\n'}" in
  200) published="$(jq -er '.version' <<< "${response%$'\n'*}")" ;;
  404) echo "Aucun manifeste en ligne : $version sera la première publication signée."; exit 0 ;;
  *) echo "Version en ligne inconnue (HTTP ${response##*$'\n'})." >&2; exit 1 ;;
esac
[[ "$published" =~ $format ]] || { echo 'Version en ligne illisible.' >&2; exit 1; }
newest="$(printf '%s\n' "$published" "$version" | sort -V | tail -n 1)"
if [[ "$version" == "$published" || "$version" != "$newest" ]]; then
  echo "La version $version doit dépasser la version en ligne ($published) : montez-la dans Cargo.toml." >&2
  exit 1
fi
echo "Version $version publiable (en ligne : $published)."
