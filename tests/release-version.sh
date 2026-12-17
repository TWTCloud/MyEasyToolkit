#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
export RELEASE_FIXTURE="$work"
export GITHUB_REPOSITORY=TWTCloud/MyEasyToolkit
cat > "$work/gh" <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
[[ "$1" == api ]]
case "$2" in
  "repos/$GITHUB_REPOSITORY/releases?per_page=100") shift 2; [[ "$1" == --jq ]]; jq -r "$2" "$RELEASE_FIXTURE/releases.json" ;;
  "repos/$GITHUB_REPOSITORY/contents/Cargo.toml?ref="*) cat "$RELEASE_FIXTURE/${2##*=}" ;;
  *) exit 2 ;;
esac
MOCK
chmod +x "$work/gh"
export PATH="$work:$PATH"
accept() { bash "$root/packaging/validate-release-version.sh" "$1" > /dev/null; }
refuse() {
  if accept "$2" 2> /dev/null; then echo "Devait être refusé : $1" >&2; exit 1; fi
}

old=1111111111111111111111111111111111111111
last=2222222222222222222222222222222222222222
draft=3333333333333333333333333333333333333333
printf '[package]\nname = "myeasytoolkit"\nversion = "0.1.7"\n' > "$work/$old"
printf '[package]\nname = "myeasytoolkit"\nversion = "0.1.9"\n\n[dependencies.autre]\nversion = "7.0.0"\n' > "$work/$last"
printf '[package]\nversion = "9.0.0"\n' > "$work/$draft"

echo '[]' > "$work/releases.json"
accept 0.1.0 # Aucune publication : la première est libre.

# L'API ne trie pas par date de publication, et d'autres releases peuvent exister.
jq -n --arg old "$old" --arg last "$last" --arg draft "$draft" '[
  {tag_name: "build-\($old)-12-1", draft: false, published_at: "2026-01-01T00:00:00Z"},
  {tag_name: "build-\($last)-13-2", draft: false, published_at: "2026-02-01T00:00:00Z"},
  {tag_name: "build-\($draft)-14-1", draft: true, published_at: null},
  {tag_name: "notes", draft: false, published_at: "2026-03-01T00:00:00Z"}
]' > "$work/releases.json"
accept 0.1.10
accept 1.0.0
refuse 'version déjà publiée' 0.1.9
refuse 'version plus ancienne' 0.1.8
refuse 'préversion' 0.2.0-rc.1

echo 'name = "myeasytoolkit"' > "$work/$last"
refuse 'version publiée illisible' 9.9.9
rm "$work/releases.json"
refuse 'GitHub injoignable' 9.9.9
