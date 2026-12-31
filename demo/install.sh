#!/bin/sh
# Refresh only shipped assets and metadata. Keep accounts and app databases.
# Planner, Ledger and Stockroom are published over MCP, so they are not here.
set -eu
umask 077
dest=${TOOLSITE_DATA_DIR:?}
src=${DEMO_FILES:-/opt/demo}
for app in dispatch pressroom runway rally beacons skyline; do
    out="$dest/$app"
    mkdir -p "$out"
    meta='{"gate":"authenticated","listed":true}'
    cp "$src/Inter.woff2" "$src/Inter-OFL.txt" "$out/"
    case "$app" in
        dispatch|pressroom|runway)
            assets="$src"
            cp "$src/handler.wasm" "$out/handler.wasm"
            cp "$src/common.css" "$src/common.js" "$out/"
            cp "$assets/$app.tools" "$dest/$app.tools"
            ;;
        rally|beacons|skyline)
            assets="$src/games"
            meta='{"gate":"authenticated","listed":true,"sockets":["/live/ws"],"resident":{"tick_ms":100,"memory_mb":24}}'
            cp "$src/$app.wasm" "$out/handler.wasm"
            cp "$assets"/three*.js "$assets/THREE-LICENSE.txt" "$assets/rooms.js" "$assets/sound.js" "$assets/particles.js" "$assets/play.css" "$out/"
            if [ "$app" = skyline ]; then
                cp "$assets"/skyline*.js "$assets/flight.js" "$assets/skyline.css" "$out/"
            else
                cp "$assets/play.js" "$assets/driving.js" "$assets/scenery.js" "$assets/vehicles.js" "$out/"
            fi
            ;;
    esac
    printf '%s\n' "$meta" >"$dest/$app.meta"
    cp "$assets/$app.icon" "$dest/$app.icon"
    cp "$assets/$app.html" "$out/index.html"
done
exec "$@"
