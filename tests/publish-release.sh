#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$work"
export GITHUB_REPOSITORY=TWTCloud/MyEasyToolkit RELEASE_REVISION=1111111111111111111111111111111111111111
export RELEASE_TAG="test-$RELEASE_REVISION"
for asset in distribution.tar.gz distribution.tar.gz.sig myeasytoolkit-source.tar.gz; do printf '%s' "$asset" > "$asset"; done
cat > gh <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
contents='release.json'
case "$1/$2" in
  release/view)
    if [[ -f "$contents" ]]; then cat "$contents"; else echo 'release not found' >&2; exit 1; fi
    ;;
  release/create)
    [[ "$3" == "$RELEASE_TAG" && " $* " == *' --draft '* ]]
    printf 'create\n' >> calls
    jq -n --arg revision "$RELEASE_REVISION" --arg tag "$RELEASE_TAG" \
      '{tagName: $tag, targetCommitish: $revision, isDraft: true, isPrerelease: true, assets: []}' > "$contents"
    ;;
  release/upload)
    jq -e '.isDraft' "$contents" >/dev/null
    printf 'upload\n' >> calls
    for asset in "$4" "$5" "$6"; do
      jq -n --arg name "$asset" --arg checksum "$(sha256sum "$asset" | cut -d ' ' -f1)" \
        '{name:$name, state:"uploaded", size:1, digest:("sha256:" + $checksum)}'
    done | jq -s . > assets.json
    jq --slurpfile assets assets.json '.assets = $assets[0]' "$contents" > tmp.json
    mv tmp.json "$contents"
    ;;
  release/edit)
    [[ " $* " == *' --draft=false '* ]]
    printf 'edit\n' >> calls
    jq '.isDraft=false' "$contents" > tmp.json
    mv tmp.json "$contents"
    ;;
  api/repos/*)
    printf '%s\n' "$RELEASE_REVISION"
    ;;
  *) exit 2 ;;
esac
MOCK
chmod +x gh
export PATH="$work:$PATH"
publish() { bash "$root/packaging/publish-release-bundle.sh" "$1"; }

[[ "$(publish check)" == pending ]]
# Simulate a draft left by an interrupted upload, before any public release.
gh release create "$RELEASE_TAG" --draft
[[ "$(publish check)" == pending ]]
publish publish
[[ "$(publish check)" == published ]]
[[ "$(publish publish)" == published ]]
[[ "$(cat calls)" == $'create\nupload\nedit' ]]

jq '.assets |= .[:-1]' release.json > tmp.json
mv tmp.json release.json
if publish publish; then
  echo 'An incomplete published release must fail.' >&2
  exit 1
fi
[[ "$(cat calls)" == $'create\nupload\nedit' ]]
