#!/usr/bin/env bash
# Non-main branches have no push CI. Allow a manual run on the release branch,
# subject to the same independent full-coverage check as main.
set -euo pipefail
sha=$(git rev-parse HEAD)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
runs=$(gh api "repos/$GITHUB_REPOSITORY/actions/workflows/ci.yml/runs?head_sha=$sha&per_page=100" --paginate |
  jq -sr --arg branch "${GITHUB_REF_NAME:-main}" '
    [.[].workflow_runs[]
    | select(.event == "push" or .event == "schedule"
        or (.event == "workflow_dispatch" and $branch != "main" and .head_branch == $branch))
    | select(.conclusion != "cancelled")]
    | max_by([.updated_at, .id]) // empty
    | [.id,.run_attempt,.conclusion] | @tsv')
# Never fall back to older green evidence after a completed failure.
read -r run attempt state <<< "$runs"
if [[ $state != success ]]; then
  echo "Latest non-cancelled CI is missing, pending or unsuccessful at $sha" >&2
  exit 1
fi
gh run download "$run" --name "showcase-quality-$attempt" --dir "$dir"
node scripts/automation/release-source.mjs "$dir/showcase-quality.json" "$sha"
echo "Source verified by $GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$run/attempts/$attempt"
