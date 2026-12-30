#!/usr/bin/env bash
# Run against an isolated, throwaway Compose project. Never use a site's volume.
set -euo pipefail
cd "$(dirname "$0")/.."
export TOOLSITE_IMAGE="${1:?Pass a locally built image}"
export TOOLSITE_BASE_URL=https://smoke.example.com PORT=0 TOOLSITE_SECRET_KEY=
project="toolsite-smoke-$$-$RANDOM"
compose=(docker compose --env-file /dev/null -p "$project" -f deploy/docker/compose.yml)
trap '"${compose[@]}" down --volumes --timeout 5' EXIT
start() {
    "${compose[@]}" up --wait --wait-timeout 90 --pull never --force-recreate
    curl -fsS "http://$("${compose[@]}" port toolsite 8080)/healthz"
}
start
"${compose[@]}" exec -T toolsite toolsite user add test@example.com --admin >/dev/null
start
"${compose[@]}" exec -T toolsite toolsite user list | grep -F test@example.com
