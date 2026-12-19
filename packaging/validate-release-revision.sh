#!/usr/bin/env bash
set -euo pipefail

: "${GITHUB_REPOSITORY:?}" "${RELEASE_REVISION:?}" "${CI_RUN_ID:?}" "${CI_RUN_ATTEMPT:?}"
if [[ ! "$RELEASE_REVISION" =~ ^[0-9a-f]{40}$ || ! "$CI_RUN_ID" =~ ^[1-9][0-9]*$ || ! "$CI_RUN_ATTEMPT" =~ ^[1-9][0-9]*$ ]]; then
  echo 'Provenance de publication invalide.' >&2
  exit 1
fi
run="$(gh api "repos/$GITHUB_REPOSITORY/actions/runs/$CI_RUN_ID/attempts/$CI_RUN_ATTEMPT")"
if ! jq -e --arg repo "$GITHUB_REPOSITORY" --arg sha "$RELEASE_REVISION" \
  --argjson id "$CI_RUN_ID" --argjson attempt "$CI_RUN_ATTEMPT" '
    .id == $id and .run_attempt == $attempt and .path == ".github/workflows/ci.yml" and
    .event == "push" and .status == "completed" and .conclusion == "success" and
    .repository.full_name == $repo and .head_repository.full_name == $repo and
    .head_branch == "main" and .head_sha == $sha
  ' <<< "$run" >/dev/null; then
  echo 'Aucun run push réussi de Build and test pour ce SHA exact de main.' >&2
  exit 1
fi
if ! git rev-list --first-parent refs/remotes/origin/main | grep -Fx "$RELEASE_REVISION" >/dev/null; then
  echo "Cette révision ne figure pas dans l'historique principal de main." >&2
  exit 1
fi
