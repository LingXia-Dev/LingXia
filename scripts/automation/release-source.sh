#!/usr/bin/env bash
# Only a successful push/scheduled CI run at the tag's exact commit can qualify.
set -euo pipefail
sha=$(git rev-parse HEAD)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
runs=$(gh api "repos/$GITHUB_REPOSITORY/actions/workflows/ci.yml/runs?head_sha=$sha&status=completed&per_page=100" \
  --jq '.workflow_runs[] | select(.event == "push" or .event == "schedule") | [.id,.run_attempt,.conclusion] | @tsv')
read -r run attempt state <<< "$runs"
if [[ $state != success ]]; then
  echo "No successful latest full CI at $sha" >&2
  exit 1
fi
gh run download "$run" --name "showcase-quality-$attempt" --dir "$dir"
node scripts/automation/release-source.mjs "$dir/showcase-quality.json" "$sha"
echo "Source verified by $GITHUB_SERVER_URL/$GITHUB_REPOSITORY/actions/runs/$run/attempts/$attempt"
