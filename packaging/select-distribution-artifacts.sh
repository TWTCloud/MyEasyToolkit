#!/usr/bin/env bash
set -euo pipefail

: "${GITHUB_REPOSITORY:?}" "${RELEASE_REVISION:?}" "${CI_RUN_ID:?}" "${CI_RUN_ATTEMPT:?}"
gh api --paginate --slurp "repos/$GITHUB_REPOSITORY/actions/runs/$CI_RUN_ID/artifacts?per_page=100" |
  jq -er --arg prefix "distribution-$CI_RUN_ATTEMPT-" --arg sha "$RELEASE_REVISION" --argjson run "$CI_RUN_ID" '
    [.[].artifacts[] | select(.name | startswith($prefix))] as $artifacts |
    ($artifacts | map(.name | ltrimstr($prefix)) | sort) as $names |
    if $names == ["darwin-amd64","darwin-arm64","linux-amd64","linux-arm64","windows-amd64","windows-arm64"] and
      ($artifacts | all(.expired == false and .workflow_run.id == $run and
                       .workflow_run.head_sha == $sha and .workflow_run.head_branch == "main"))
    then $artifacts | map(.id) | join(",")
    else error("Incomplete build attempt. Re-run all Build and test jobs for this SHA.") end
  '
