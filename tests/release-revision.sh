#!/usr/bin/env bash
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
cd "$work"
git init -q
git -c user.email=fixture@example.invalid -c user.name=Fixture commit -qm base --allow-empty
export RELEASE_REVISION
RELEASE_REVISION="$(git rev-parse HEAD)"
git -c user.email=fixture@example.invalid -c user.name=Fixture commit -qm newer --allow-empty
git update-ref refs/remotes/origin/main HEAD
export CI_RUN_ID=123 CI_RUN_ATTEMPT=2 GITHUB_REPOSITORY=TWTCloud/MyEasyToolkit
export RESPONSE="$work/run.json"
jq -n --arg repo "$GITHUB_REPOSITORY" --arg sha "$RELEASE_REVISION" '{
  id: 123, run_attempt: 2, path: ".github/workflows/ci.yml", status: "completed", conclusion: "success", event: "push",
  repository: {full_name: $repo}, head_repository: {full_name: $repo}, head_branch: "main", head_sha: $sha
}' > "$RESPONSE"
cat > gh <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
[[ "$*" == "api repos/TWTCloud/MyEasyToolkit/actions/runs/123/attempts/2" ]]
cat "$RESPONSE"
MOCK
chmod +x gh
export PATH="$work:$PATH"
validate() { bash "$root/packaging/validate-release-revision.sh"; }
refuse() {
  if validate > /dev/null 2>&1; then echo 'Une provenance invalide doit être refusée.' >&2; exit 1; fi
}
validate
mv "$RESPONSE" original.json
for change in '.head_repository.full_name = "fork/MyEasyToolkit"' '.head_sha = "wrong"' '.event = "pull_request"' \
  '.head_branch = "feature"' '.path = ".github/workflows/other.yml"' '.conclusion = "failure"' '.run_attempt = 1'; do
  jq "$change" original.json > "$RESPONSE"
  refuse
done
cp original.json "$RESPONSE"
git update-ref -d refs/remotes/origin/main
refuse
