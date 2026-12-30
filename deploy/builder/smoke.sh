#!/usr/bin/env bash
# A separate project, empty volumes, disposable credentials and a loopback port.
set -euo pipefail
cd "$(dirname "$0")/../.."
tmp="$(mktemp -d)"
project="builder-smoke-$$-$RANDOM"
compose=(docker compose --env-file /dev/null -p "$project" -f deploy/builder/compose.yml -f "$tmp/smoke.yml")
cleanup() {
    "${compose[@]}" down --volumes --timeout 5
    rm -rf "$tmp"
}
trap cleanup EXIT
export TOOLSITE_BUILDER_TOKEN="$(openssl rand -hex 32)"
export TOOLSITE_MCP_TOKEN="$(openssl rand -hex 32)"
export TOOLSITE_BASE_URL=http://127.0.0.1:8080
cat >"$tmp/smoke.yml" <<'YAML'
services:
  toolsite:
    environment:
      TOOLSITE_MCP_TOKEN: ${TOOLSITE_MCP_TOKEN:?}
    ports: !override
      - "127.0.0.1::8080"
YAML
if [[ ${TEST_PREBUILT_IMAGES:-0} == 1 ]]; then
    cat >>"$tmp/smoke.yml" <<'YAML'
    image: toolsite:server
  builder:
    image: toolsite:builder
YAML
    "${compose[@]}" up --no-build --pull never --wait --wait-timeout 90
else
    "${compose[@]}" up --build --wait --wait-timeout 90
fi
export TEST_ORIGIN="http://$("${compose[@]}" port toolsite 8080)"
mkdir "$tmp/project"
git archive HEAD:examples/kitchen-sink | tar -x -C "$tmp/project"
unlink "$tmp/project/handler/wit"
mkdir "$tmp/project/handler/wit"
git archive HEAD:wit | tar -x -C "$tmp/project/handler/wit"
tar -C "$tmp/project" -czf "$tmp/src.tgz" .
curl --noproxy '*' --retry 12 --retry-delay 1 --retry-connrefused -fsS "$TEST_ORIGIN/healthz"
python3 - "$tmp/src.tgz" <<'PY'
import json, os, pathlib, re, sys, time, urllib.request
origin = os.environ["TEST_ORIGIN"]
http = urllib.request.build_opener(urllib.request.ProxyHandler({}))
headers = {"Authorization": "Bearer " + os.environ["TOOLSITE_MCP_TOKEN"],
           "Accept": "application/json, text/event-stream", "Content-Type":"application/json"}
def rpc(method, params, seq):
    message = {"jsonrpc":"2.0", "method":method, "params":params}
    if seq is not None:
        message["id"] = seq
    request = urllib.request.Request(origin + "/mcp", json.dumps(message).encode(), headers)
    with http.open(request,timeout=30) as reply:
        if method == "initialize" and reply.headers.get("Mcp-Session-Id"):
            headers["Mcp-Session-Id"] = reply.headers["Mcp-Session-Id"]
        if seq is None:
            return
        for line in reply:
            text = line.decode().removeprefix("data: ").strip()
            if text.startswith("{"):
                obj = json.loads(text)
                if obj.get("id") == seq:
                    return obj["result"]
        raise RuntimeError("No MCP reply")
rpc("initialize", {"protocolVersion":"2025-03-26","capabilities":{},
                   "clientInfo":{"name":"builder-smoke","version":"1"}},1)
rpc("notifications/initialized",{},None)
def tool(name,args,seq):
    result=rpc("tools/call",{"name":name,"arguments":args},seq)
    text=result["content"][0]["text"]
    if result.get("isError"):
        raise RuntimeError(text)
    return text
app={"slug":"kitchen-sink"}
ticket = re.search(r"/upload/[a-zA-Z0-9_-]+",tool("create_upload",app,2)).group()
source=pathlib.Path(sys.argv[1]).read_bytes()
for seq in range(3,2000):
    if seq == 3:
        start=time.monotonic()
        with http.open(urllib.request.Request(origin+ticket+"?source&build",source,method="PUT"),timeout=30) as r:
            assert r.status == 202
            id_ = r.read().decode().split()[1]
        turn="cold"
    status=json.loads(tool("build_status", {"id":id_},seq))
    if status["status"] in ("queued","building"):
        time.sleep(1)
        continue
    assert status["status"]=="published",status
    with http.open(origin+"/p/kitchen-sink/status",timeout=30) as r:
        assert r.status==200
    print(turn, "build and handler check", round(time.monotonic()-start,2), "seconds")
    if turn == "warm":
        break
    turn="warm"
    start=time.monotonic()
    id_=tool("build_app",{"app":app["slug"]},3000).split()[1]
else:
    raise RuntimeError("Build did not finish")
PY
