#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
export RELEASE_FIXTURE="$work"
export GITHUB_REPOSITORY=TWTCloud/MyEasyToolkit
export RELEASE_REVISION=1111111111111111111111111111111111111111
export RELEASE_TAG=build-$RELEASE_REVISION-12-1
cat > "$work/gh" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
case "$1/$2" in
  release/view)
    if [[ -f "$RELEASE_FIXTURE/release.json" ]]; then
      cat "$RELEASE_FIXTURE/release.json"
    else
      exit 1
    fi
    ;;
  release/create)
    [[ "$3" == "$RELEASE_TAG" ]]
    printf 'create\n' >> "$RELEASE_FIXTURE/calls"
    jq -n --arg revision "$RELEASE_REVISION" --arg tag "$RELEASE_TAG" '{
      tagName: $tag, targetCommitish: $revision, isDraft: false, isPrerelease: true,
      assets: ["distribution.tar.gz", "distribution.tar.gz.sig", "myeasytoolkit-source.tar.gz"] | map({name:.})
    }' > "$RELEASE_FIXTURE/release.json"
    ;;
  api/repos/*)
    printf '%s\n' "$RELEASE_REVISION"
    ;;
  *)
    exit 2
    ;;
esac
MOCK
chmod +x "$work/gh"
export PATH="$work:$PATH"

bash "$root/packaging/publish-release-bundle.sh"
bash "$root/packaging/publish-release-bundle.sh"
[[ "$(cat "$work/calls")" == create ]]
jq '.assets |= .[:-1]' "$work/release.json" > "$work/broken.json"
mv "$work/broken.json" "$work/release.json"
if bash "$root/packaging/publish-release-bundle.sh"; then
  echo 'An incomplete existing release must fail.' >&2
  exit 1
fi
[[ "$(cat "$work/calls")" == create ]]
