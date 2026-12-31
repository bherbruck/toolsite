#!/bin/sh
# Refresh only shipped assets and metadata. Keep accounts and app databases.
set -eu
umask 077
dest=${TOOLSITE_DATA_DIR:?}
src=${DEMO_FILES:-/opt/demo}
for app in dispatch pressroom runway planner ledger stockroom rally beacons skyline; do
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
        planner|ledger|stockroom)
            assets="$src/business"
            cp "$src/$app.wasm" "$out/handler.wasm"
            cp "$src/common.css" "$src/common.js" "$assets/work.css" "$assets/work.js" "$assets/$app.js" "$out/"
            cp "$assets/$app.tools" "$dest/$app.tools"
            cp "$assets/$app.css" "$out/"
            if [ "$app" = stockroom ]; then
                cp "$assets/scanner.js" "$assets/zxing-browser.min.js" "$assets/zxing-licenses.txt" "$out/"
            fi
            meta='{"gate":"authenticated","listed":true,"sockets":["/live/ws"]}'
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
