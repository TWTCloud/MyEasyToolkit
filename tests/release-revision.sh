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
export RESPONSE="$work/run.json" ARTIFACTS="$work/artifacts.json"
jq -n --arg repo "$GITHUB_REPOSITORY" --arg sha "$RELEASE_REVISION" '{
  id: 123, run_attempt: 2, path: ".github/workflows/ci.yml", status: "completed", conclusion: "success", event: "push",
  repository: {full_name: $repo}, head_repository: {full_name: $repo}, head_branch: "main", head_sha: $sha
}' > "$RESPONSE"
cat > gh <<'MOCK'
#!/usr/bin/env bash
set -euo pipefail
case "$*" in
  'api repos/TWTCloud/MyEasyToolkit/actions/runs/123/attempts/2') cat "$RESPONSE" ;;
  'api --paginate --slurp repos/TWTCloud/MyEasyToolkit/actions/runs/123/artifacts?per_page=100') cat "$ARTIFACTS" ;;
  *) exit 2 ;;
esac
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

jq -n --arg sha "$RELEASE_REVISION" '
 ["darwin-amd64","darwin-arm64","linux-amd64","linux-arm64","windows-amd64","windows-arm64"] as $names |
 [{artifacts: [range(0; 6) as $index | range(1; 4) as $attempt |
   {id: (10 * $attempt + $index), name: "distribution-\($attempt)-\($names[$index])", expired: false,
    workflow_run: {id: 123, head_sha: $sha, head_branch: "main"}}]}]
' > "$ARTIFACTS"
select_artifacts() { bash "$root/packaging/select-distribution-artifacts.sh"; }
[[ "$(select_artifacts)" == 20,21,22,23,24,25 ]]
mv "$ARTIFACTS" all.json
for change in 'del(.[0].artifacts[1])' '.[0].artifacts[1].expired = true' '.[0].artifacts[1].workflow_run.head_sha = "wrong"'; do
  jq "$change" all.json > "$ARTIFACTS"
  if select_artifacts >/dev/null 2>&1; then
    echo 'Artifact of a different SHA or attempt must not be used.' >&2
    exit 1
  fi
done
