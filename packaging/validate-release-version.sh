#!/usr/bin/env bash
# « myeasytoolkit update » n'installe qu'une version strictement supérieure :
# republier la même n'atteindrait jamais les installations directes.
# La version publiée vient des releases GitHub, pas du serveur de distribution :
# un serveur compromis pourrait sinon bloquer la publication qui le répare.
set -euo pipefail

: "${GITHUB_REPOSITORY:?}"
version="${1:?Version à publier absente}"
format='^[0-9]+\.[0-9]+\.[0-9]+$'

[[ "$version" =~ $format ]] || { echo "Version non publiable : $version (X.Y.Z attendu)." >&2; exit 1; }
tag="$(gh api "repos/$GITHUB_REPOSITORY/releases?per_page=100" --jq '
  map(select(.tag_name | test("^build-[0-9a-f]{40}-[0-9]+-[0-9]+$")))
  | max_by(.published_at).tag_name // ""')"
if [[ -z "$tag" ]]; then
  echo "Aucune publication existante : $version sera la première."
  exit 0
fi
revision="$(cut -d - -f 2 <<< "$tag")"
manifest="$(gh api "repos/$GITHUB_REPOSITORY/contents/Cargo.toml?ref=$revision" -H 'Accept: application/vnd.github.raw+json')"
published="$(grep -m 1 '^version = ' <<< "$manifest" | cut -d '"' -f 2)" || true
[[ "$published" =~ $format ]] || { echo "Version publiée illisible dans $tag." >&2; exit 1; }
newest="$(printf '%s\n' "$published" "$version" | sort -V | tail -n 1)"
if [[ "$version" == "$published" || "$version" != "$newest" ]]; then
  echo "La version $version doit dépasser la dernière publiée, $published : montez-la dans Cargo.toml." >&2
  echo "Si seul le déploiement du site a échoué, relancez-le avec la release $tag." >&2
  exit 1
fi
echo "Version $version publiable (dernière publiée : $published)."
