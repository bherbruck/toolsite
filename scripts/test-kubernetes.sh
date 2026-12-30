#!/usr/bin/env bash
# Disposable kind cluster. Never inherit a kubeconfig or use site data.
set -euo pipefail
cd "$(dirname "$0")/.."
repo=$PWD
cli=$repo/cli/target/debug/toolsite
[[ -x $cli ]] || { echo 'Build cli/Cargo.toml first' >&2; exit 1; }
tag=${IMAGE_TAG:-$(awk '/^  tag:/ {print $2; exit}' deploy/helm/workers.yaml)}
[[ $tag =~ ^(railway-[a-f0-9]{40}|v[0-9]+\.[0-9]+\.[0-9]+)$ ]] || exit 1
tmp=$(mktemp -d)
export KUBECONFIG="$tmp/kubeconfig"
cluster=toolsite-$(openssl rand -hex 6)
containers=()
cleanup() {
  local rc=$?
  if [[ $rc != 0 && -s $KUBECONFIG ]]; then
    kubectl get pods,hpa,pvc -o wide || true
    kubectl get events --field-selector type=Warning | tail -15 || true
  fi
  if [[ -n ${proxy:-} ]]; then kill "$proxy" 2>/dev/null || true; fi
  if ((${#containers[@]})); then docker rm -fv "${containers[@]}" >/dev/null || true; fi
  kind delete cluster --name "$cluster" || true
  rm -rf "$tmp"
}
trap cleanup EXIT
kind create cluster --name "$cluster" --wait 120s
[[ $(kubectl config current-context) == "kind-$cluster" ]]
image=ghcr.io/bherbruck/toolsite:$tag
docker pull "$image"
kind load docker-image "$image" --name "$cluster"

# Keep the disposable databases and object storage off the host's published ports.
cd "$tmp"
password=$(openssl rand -hex 24)
token=$(openssl rand -hex 32)
service() {
  id=$(docker run -d --network kind "$@")
  containers+=("$id")
  addr=$(docker inspect --format '{{.NetworkSettings.Networks.kind.IPAddress}}' "$id")
}
database() {
  service -e POSTGRES_PASSWORD="$password" -e POSTGRES_DB=tools postgres:16
  for _ in {1..60}; do
    if docker exec "$id" pg_isready -h 127.0.0.1 -U postgres >/dev/null; then return; fi
    sleep 1
  done
  return 1
}
database
platform=$addr
database
apps=$addr
service -e MINIO_ROOT_USER=toolsite -e MINIO_ROOT_PASSWORD="$password" cgr.dev/chainguard/minio:latest server /data
docker run --rm --network kind -e MC_HOST_local="http://toolsite:$password@$addr:9000" \
  cgr.dev/chainguard/minio-client:latest mb local/tools
umask 077
cat >storage.env <<EOF
TOOLSITE_SECRET_KEY=$(openssl rand -base64 32)
DATABASE_URL=postgres://postgres:$password@$platform/tools?sslmode=disable
TOOLSITE_APPS_DATABASE_URL=postgres://postgres:$password@$apps/tools?sslmode=disable
TOOLSITE_BLOB_S3_ENDPOINT=http://$addr:9000
TOOLSITE_BLOB_S3_BUCKET=tools
TOOLSITE_BLOB_S3_ACCESS_KEY_ID=toolsite
TOOLSITE_BLOB_S3_SECRET_ACCESS_KEY=$password
TOOLSITE_BLOB_S3_PATH_STYLE=1
EOF
kubectl create secret generic toolsite-storage --from-env-file=storage.env
url=http://127.0.0.1:18181
# Leave room on a single CI node for the extra pod during a rolling update.
helm install smoke "$repo/deploy/helm/toolsite" -f "$repo/deploy/helm/workers.yaml" \
  --set-string workers.pools.reports.resources.requests.cpu=250m \
  --set-string baseUrl="$url" --set-string image.tag="$tag" --wait --timeout 4m
kubectl get hpa smoke-worker-default smoke-worker-reports
# A throwaway token for this test only. The chart itself uses account sign-in.
printf 'TOOLSITE_MCP_TOKEN=%s\n' "$token" >test.env
kubectl create secret generic smoketest --from-env-file=test.env
kubectl set env deployment/smoke-toolsite --from=secret/smoketest
kubectl rollout status deployment/smoke-toolsite --timeout=120s
kubectl port-forward --address=127.0.0.1 service/smoke-toolsite 18181:8080 >forward.log 2>&1 &
proxy=$!
for _ in {1..30}; do
  kill -0 "$proxy"
  if grep -q 'Forwarding from' forward.log && curl -fs "$url/healthz" >/dev/null; then break; fi
  sleep 1
done
grep -q 'Forwarding from' forward.log
publish() { env -i PATH="$PATH" HOME="$tmp" TOOLSITE_URL="$url" TOOLSITE_MCP_TOKEN="$token" "$cli" "$@"; }
for app in orders summary; do
  mkdir -p "$app/dist"
  echo "fixture-$app" >"$app/dist/index.html"
  printf 'slug = "%s"\ngate = "public"\n' "$app" >"$app/toolsite.toml"
done
printf '[runtime]\npool = "reports"\n' >>summary/toolsite.toml
cp "$repo/tests/fixtures/handler.wasm" summary/handler.wasm
cat >>summary/toolsite.toml <<'TOML'
[[job]]
name = "heartbeat"
schedule = "0 0 0 1 1 *"
path = "/api/echo"
TOML
publish deploy orders
publish deploy summary
check() {
  curl -fsS --max-time 10 "$url/p/$1/" | grep -F "fixture-$1"
}
check_job() {
  publish job summary heartbeat --now | grep -F 'heartbeat ran: 200'
}
check orders
check summary
check_job
# Verify independent scaling without depending on a metrics adapter in kind.
kubectl patch hpa smoke-worker-reports --type merge -p '{"spec":{"minReplicas":2}}'
kubectl wait deployment/smoke-worker-reports --for=jsonpath='{.status.readyReplicas}'=2 --timeout=120s
[[ $(kubectl get deployment smoke-worker-default -o jsonpath='{.status.readyReplicas}') == 1 ]]
kubectl rollout restart deployment/smoke-worker-reports
kubectl rollout status deployment/smoke-worker-reports --timeout=120s
check orders
check summary
check_job
echo "Both pools served their apps after the reports worker rolled over."
