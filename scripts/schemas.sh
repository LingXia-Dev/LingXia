#!/usr/bin/env bash
# Regenerates the lxapp.json schema @lingxia/logic ships, from the runtime's manifest types.
# (lingxia.yaml's is written into each host by the CLI that reads it.)
# `--check` leaves the files alone and fails when they are out of date.
set -euo pipefail
cd "$(dirname "$0")/.."
if [ "${1:-}" != "--check" ]; then
  export LINGXIA_WRITE_SCHEMAS=1
fi
cargo test -p lingxia-lxapp --lib --features schema -- --exact lxapp::config::schema::lxapp_json_schema_is_current
