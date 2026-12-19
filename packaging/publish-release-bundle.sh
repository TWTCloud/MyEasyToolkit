#!/usr/bin/env bash
set -euo pipefail

: "${GITHUB_REPOSITORY:?}" "${RELEASE_TAG:?}" "${RELEASE_REVISION:?}"
[[ "$RELEASE_REVISION" =~ ^[0-9a-f]{40}$ && "$RELEASE_TAG" == "test-$RELEASE_REVISION" ]]
case "${1:-}" in check|publish) ;; *) echo 'Usage: publish-release-bundle.sh check|publish' >&2; exit 2 ;; esac

assets=(distribution.tar.gz distribution.tar.gz.sig myeasytoolkit-source.tar.gz)
expected_assets="$(printf '%s\n' "${assets[@]}" | jq -Rn '[inputs] | sort')"
view=(gh release view "$RELEASE_TAG" --repo "$GITHUB_REPOSITORY"
      --json 'tagName,targetCommitish,isDraft,isPrerelease,assets')
errors="$(mktemp)"
trap 'rm -f "$errors"' EXIT

verify_metadata() {
  jq -e --arg tag "$RELEASE_TAG" --arg revision "$RELEASE_REVISION" --argjson assets "$expected_assets" '
    .tagName == $tag and .targetCommitish == $revision and .isPrerelease == true and
    all(.assets[]; .name as $name | $assets | index($name) != null)
  ' <<< "$1" >/dev/null
}

verify_published() {
  verify_metadata "$1" && jq -e --argjson assets "$expected_assets" '
    .isDraft == false and ([.assets[].name] | sort) == $assets and
    all(.assets[]; .state == "uploaded" and .size > 0 and (.digest | test("^sha256:[0-9a-f]{64}$")))
  ' <<< "$1" >/dev/null &&
  [[ "$(gh api "repos/$GITHUB_REPOSITORY/git/ref/tags/$RELEASE_TAG" --jq '.object | select(.type == "commit") | .sha')" == "$RELEASE_REVISION" ]]
}

if metadata="$("${view[@]}" 2>"$errors")"; then
  verify_metadata "$metadata" || { echo 'La release existante diverge de la provenance attendue.' >&2; exit 1; }
  if jq -e '.isDraft == false' <<< "$metadata" >/dev/null; then
    verify_published "$metadata" || { echo 'La release publiée est incomplète ou divergente.' >&2; exit 1; }
    printf 'published\n'
    exit 0
  fi
elif [[ "$(<"$errors")" == 'release not found' ]]; then
  metadata=''
else
  cat "$errors" >&2
  exit 1
fi

if [[ "$1" == check ]]; then
  printf 'pending\n'
  exit 0
fi
for asset in "${assets[@]}"; do test -s "$asset"; done
if [[ -z "$metadata" ]]; then
  gh release create "$RELEASE_TAG" --repo "$GITHUB_REPOSITORY" --target "$RELEASE_REVISION" \
    --draft --prerelease --latest=false --title "Distribution test ${RELEASE_REVISION:0:12}" \
    --notes 'Signed test bundle and corresponding source archive.'
  metadata="$("${view[@]}")"
fi
verify_metadata "$metadata"
jq -e '.isDraft == true' <<< "$metadata" >/dev/null
# An interrupted upload can leave a draft. Replace its assets only while private.
gh release upload "$RELEASE_TAG" "${assets[@]}" --repo "$GITHUB_REPOSITORY" --clobber
metadata="$("${view[@]}")"
verify_metadata "$metadata"
jq -e '.isDraft == true' <<< "$metadata" >/dev/null
for asset in "${assets[@]}"; do
  sha256="sha256:$(sha256sum "$asset" | cut -d ' ' -f1)"
  jq -e --arg name "$asset" --arg digest "$sha256" '
    [.assets[] | select(.name == $name and .state == "uploaded" and .digest == $digest)] | length == 1
  ' <<< "$metadata" >/dev/null
done
gh release edit "$RELEASE_TAG" --repo "$GITHUB_REPOSITORY" --draft=false --prerelease --latest=false
verify_published "$("${view[@]}")"
