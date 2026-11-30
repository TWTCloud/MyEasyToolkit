#!/usr/bin/env bash
set -euo pipefail

: "${GITHUB_REPOSITORY:?}" "${RELEASE_TAG:?}" "${RELEASE_REVISION:?}"
assets=(distribution.tar.gz distribution.tar.gz.sig myeasytoolkit-source.tar.gz)
view=(gh release view "$RELEASE_TAG" --repo "$GITHUB_REPOSITORY"
      --json 'tagName,targetCommitish,isDraft,isPrerelease,assets')

if ! metadata="$("${view[@]}")"; then
  gh release create "$RELEASE_TAG" "${assets[@]}" \
    --repo "$GITHUB_REPOSITORY" --target "$RELEASE_REVISION" --prerelease --latest=false \
    --title "Distribution ${RELEASE_REVISION:0:12}" \
    --notes "Signed distribution bundle for site deployment and corresponding source archive."
  metadata="$("${view[@]}")"
fi

expected_assets="$(printf '%s\n' "${assets[@]}" | jq -Rn '[inputs] | sort')"
if ! jq -e --arg tag "$RELEASE_TAG" --arg revision "$RELEASE_REVISION" --argjson assets "$expected_assets" '
  .tagName == $tag and .targetCommitish == $revision and
  .isDraft == false and .isPrerelease == true and ([.assets[].name] | sort) == $assets
' <<< "$metadata" >/dev/null; then
  echo 'Existing release does not match the validated revision and assets.' >&2
  exit 1
fi

tag_revision="$(gh api "repos/$GITHUB_REPOSITORY/git/ref/tags/$RELEASE_TAG"   --jq '.object | select(.type == "commit") | .sha')"
[[ "$tag_revision" == "$RELEASE_REVISION" ]]
