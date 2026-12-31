#!/usr/bin/env bash
# Read summaries, never run code from downloaded artifacts. A PR's workflow
# uses the branch head for lookup and the tested merge SHA for comparison.
set -euo pipefail
out=$1
repo="repos/$GITHUB_REPOSITORY/actions"
if (( GITHUB_RUN_ATTEMPT > 1 )); then
  mkdir -p "$out/$GITHUB_RUN_ID"
  gh api --paginate --slurp "$repo/runs/$GITHUB_RUN_ID/jobs?filter=all&per_page=100" |
    jq '[.[].jobs[] | {name,run_id,run_attempt,conclusion}]' > "$out/$GITHUB_RUN_ID/jobs.json"
fi
runs=$(gh api --paginate "$repo/workflows/ci.yml/runs?head_sha=$HEAD_SHA&per_page=100" \
  --jq '.workflow_runs[] | .id')
for id in $(printf '%s\n' "$runs" "$GITHUB_RUN_ID" | sort -nu); do
  [[ $id =~ ^[0-9]+$ ]] || continue
  artifacts=$(gh api --paginate "$repo/runs/$id/artifacts?per_page=100" \
    --jq '.artifacts[] | select(.expired == false) | .name')
  while read -r name; do
    [[ $name =~ ^showcase-quality-[0-9]+$ ]] || continue
    if ! gh run download "$id" --name "$name" --dir "$out/$id/$name" ||
       ! test -s "$out/$id/$name/showcase-quality.json"; then
      # Retention can expire between listing and downloading. Missing jobs
      # still have to supply evidence for this attempt.
      echo "::warning::Could not read $name from run $id" >&2
    fi
  done <<< "$artifacts"
done
