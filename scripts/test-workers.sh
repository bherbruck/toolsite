#!/usr/bin/env bash
# Opt-in end-to-end test. Requires Docker, Python 3, Node 22+, curl, openssl and:
#   cargo build --bin toolsite
#   cargo build --manifest-path cli/Cargo.toml
#   scripts/test-workers.sh
set -euo pipefail
cd "$(dirname "$0")/.."
server=$PWD/target/debug/toolsite
cli=$PWD/cli/target/debug/toolsite
handler=$PWD/tests/fixtures/handler.wasm
if [[ ! -x $cli || ! -x $server ]]; then
  echo "Build the server and CLI first (see the top of this script)." >&2
  exit 1
fi
docker info >/dev/null 2>&1 || { echo "Start Docker before running the smoke test." >&2; exit 1; }
tmp=$(mktemp -d)
cd "$tmp"
containers=()
cleanup() {
  local rc=$?
  if ((rc)); then
    for log in *.log; do
      if [[ -f $log ]]; then echo "--- $log" >&2; tail -n 12 "$log" >&2; fi
    done
  fi
  for pid in $(jobs -pr); do kill "$pid" 2>/dev/null || true; done
  wait || true
  if ((${#containers[@]})); then docker rm -fv "${containers[@]}" >/dev/null; fi
  rm -rf "$tmp"
}
trap cleanup EXIT
trap 'exit 1' INT TERM

# Use independent clusters for the platform and apps. Never inherit site
# variables, CLI profiles or storage credentials from the calling shell.
password=$(openssl rand -hex 24)
start_pg() {
  local id
  id=$(docker run -d -p 127.0.0.1::5432 -e POSTGRES_PASSWORD="$password" "${POSTGRES_IMAGE:-postgres:16}")
  containers+=("$id")
  pg_port=$(docker port "$id" 5432/tcp | cut -d: -f2)
  for _ in {1..60}; do
    if docker exec "$id" pg_isready -h 127.0.0.1 -U postgres >/dev/null 2>&1; then break; fi
    sleep 1
  done
  docker exec "$id" psql -h 127.0.0.1 -U postgres -v ON_ERROR_STOP=1 \
    -c 'CREATE DATABASE cluster_site' -c 'CREATE DATABASE http_site' >/dev/null
}
start_pg
platform_port=$pg_port
start_pg
apps_port=$pg_port
minio=$(docker run -d -p 127.0.0.1::9000 -e MINIO_ROOT_USER=toolsite -e MINIO_ROOT_PASSWORD="$password" \
  "${MINIO_IMAGE:-cgr.dev/chainguard/minio:latest}" server /data)
containers+=("$minio")
endpoint=http://127.0.0.1:$(docker port "$minio" 9000/tcp | cut -d: -f2)
for _ in {1..60}; do
  if curl -q --noproxy '*' -fs --max-time 2 "$endpoint/minio/health/ready" >/dev/null; then break; fi
  sleep 1
done
curl -q --noproxy '*' -fsS --max-time 2 "$endpoint/minio/health/ready" >/dev/null
docker run --rm --network "container:$minio" -e MC_HOST_local="http://toolsite:$password@127.0.0.1:9000" \
  "${MINIO_CLIENT_IMAGE:-cgr.dev/chainguard/minio-client:latest}" mb local/cluster local/http

read -r control worker reports replacement http edge second < <(python3 - <<'PY'
import socket
sockets = [socket.socket() for _ in range(7)]
for sock in sockets:
    sock.bind(("127.0.0.1", 0))
print(*(sock.getsockname()[1] for sock in sockets))
PY
)

site() {
  url=http://127.0.0.1:$2
  common=(env -i PATH="$PATH" HOME="$tmp" TOOLSITE_BASE_URL="$url" TOOLSITE_URL="$url"
    TOOLSITE_MCP_TOKEN="$(openssl rand -hex 32)" TOOLSITE_SECRET_KEY="$(openssl rand -base64 32)"
    DATABASE_URL="postgres://postgres:$password@127.0.0.1:$platform_port/${1}_site?sslmode=disable"
    TOOLSITE_APPS_DATABASE_URL="postgres://postgres:$password@127.0.0.1:$apps_port/${1}_site?sslmode=disable"
    TOOLSITE_BLOB_S3_ENDPOINT="$endpoint" TOOLSITE_BLOB_S3_BUCKET="$1" TOOLSITE_BLOB_S3_PATH_STYLE=1
    TOOLSITE_BLOB_S3_ACCESS_KEY_ID=toolsite TOOLSITE_BLOB_S3_SECRET_ACCESS_KEY="$password")
}
start() {
  local role=$1 port=$2 pool=${3:-default}
  "${common[@]}" PORT="$port" TOOLSITE_ROLE="$role" TOOLSITE_POOL="$pool" TOOLSITE_INTERNAL_PORT="$port" \
    TOOLSITE_BIND_ADDRESS=127.0.0.1 TOOLSITE_RUNNER_ADDRESS=auto TOOLSITE_DISCOVERY_HOST=127.0.0.1 TOOLSITE_DATA_DIR="$(mktemp -d "$tmp/site.XXXXXX")" \
    "$server" >"$role-$port.log" 2>&1 &
  pid=$!
  for _ in {1..120}; do
    kill -0 "$pid" || break
    if curl -q --noproxy '*' -fs --max-time 2 "http://127.0.0.1:$port/healthz" >/dev/null; then return; fi
    sleep 0.25
  done
  echo "$role did not start on $port" >&2
  exit 1
}
stop() { kill -TERM "$1"; wait "$1" || [[ $? == 143 ]]; }
publish() { "${common[@]}" "$cli" "$@"; }
check_page() {
  local origin=$1 slug=$2 want=$3 status
  status=$(curl -q --noproxy '*' -sS --max-time 10 -o response -w '%{http_code}' "$origin/p/$slug/")
  if [[ $status != "$want" ]]; then
    echo "$origin/p/$slug/ expected $want, got $status" >&2
    exit 1
  fi
  if [[ $status == 200 ]]; then grep -F "fixture-$slug" response >/dev/null; fi
}
# The fixture's /api/count inserts a row, then reads the total from app SQL.
check_count() {
  local actual
  actual=$(curl -q --noproxy '*' -fsS --max-time 45 "$url/p/notes/api/count")
  if [[ $actual != "$1" ]]; then echo "Expected $1 rows, got $actual" >&2; exit 1; fi
}

for app in notes summary timer counter; do
  mkdir -p "$app/dist"
  echo "<title>fixture-$app</title>" >"$app/dist/index.html"
  printf 'slug = "%s"\ngate = "public"\n' "$app" >"$app/toolsite.toml"
done
cp "$handler" counter/handler.wasm
cat >>counter/toolsite.toml <<'TOML'
[runtime]
pool = "reports"
[resident]
enabled = true
[[socket]]
path = "/ws"
TOML
# Independent clients on two edges must reach the same in-memory instance.
socket_count() {
  node - "$1" "$2" <<'JS'
const [port, expected] = process.argv.slice(2);
const socket = new WebSocket("ws://127.0.0.1:" + port + "/p/counter/ws");
const timer = setTimeout(() => { throw new Error("Timed out waiting for resident count"); }, 45000);
socket.onerror = event => { throw event.error || new Error(event.message); };
socket.onmessage = ({data}) => {
  if (data.startsWith("id:")) return socket.send("count");
  if (data !== expected) throw new Error("Unexpected resident count " + data);
  clearTimeout(timer);
  socket.close(1000);
};
socket.onclose = ({code, wasClean}) => {
  if (code !== 1000 || !wasClean) throw new Error("Unclean close " + code);
};
JS
}
cp "$handler" summary/handler.wasm
cp "$handler" notes/handler.wasm
mkdir notes/migrations
echo 'CREATE TABLE notes (id bigint GENERATED BY DEFAULT AS IDENTITY PRIMARY KEY, body text NOT NULL);' >notes/migrations/001.sql
printf '[database]\nengine = "postgres"\n' >>notes/toolsite.toml
printf '[runtime]\npool = "reports"\n' >>summary/toolsite.toml
tee -a timer/toolsite.toml summary/toolsite.toml >/dev/null <<'TOML'
[[job]]
name = "heartbeat"
schedule = "0 0 0 1 1 *"
path = "/api/echo"
TOML
check_job() {
  publish job summary heartbeat --now >heartbeat.log
  grep -F "heartbeat ran: $1" heartbeat.log >/dev/null
}

site cluster "$edge"
start control "$control"
control_pid=$pid
check_page "http://127.0.0.1:$control" notes 404
start edge "$edge"
edge_pid=$pid
# The CLI finishes each deployment by requesting the live page.
start worker "$worker"
worker_pid=$pid
publish deploy notes
check_page "http://127.0.0.1:$worker" notes 404
check_page "$url" notes 200
check_count 1
start worker "$reports" reports
reports_pid=$pid
publish deploy summary
check_page "$url" summary 200
check_job 200
publish deploy counter
socket_count "$edge" 1
start edge "$second"
other_edge=$pid
socket_count "$second" 2
stop "$reports_pid"
check_page "$url" summary 503
check_job "failed: worker unavailable"
check_page "$url" notes 200
start worker "$replacement" reports
replacement_pid=$pid
# The new worker starts a fresh resident, then owns it for both edges.
socket_count "$second" 1
socket_count "$edge" 2
stop "$other_edge"
check_page "$url" summary 200
stop "$worker_pid"
check_page "$url" notes 503
check_page "$url" summary 200
# Reuse the departed reports worker's port for a fresh default worker.
start worker "$reports"
check_count 2
stop "$pid"
stop "$replacement_pid"
stop "$edge_pid"
stop "$control_pid"
start control,edge "$edge"
combined=$pid
start worker "$worker"
check_count 3
stop "$pid"
stop "$combined"
echo 'Worker routing, job dispatch and PostgreSQL state across worker replacement passed.'

site http "$http"
start http "$http"
publish deploy notes
check_count 1
publish sql notes 'INSERT INTO notes (body) VALUES (?) RETURNING id' --param durable
if publish deploy timer >timer.log 2>&1; then echo 'HTTP accepted a scheduled job' >&2; exit 1; fi
grep -F 'require a persistent Toolsite server' timer.log >/dev/null
stop "$pid"
start http "$http"
check_page "$url" notes 200
check_count 2
publish sql notes 'SELECT body FROM notes' >query.log
grep -F durable query.log >/dev/null
stop "$pid"
echo 'HTTP bundle and PostgreSQL persistence across fresh directories, and job rejection passed.'
