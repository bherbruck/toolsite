#!/bin/sh
# The showcase owns exactly these three bundles. Leave site state untouched.
set -eu
umask 077
dest=${TOOLSITE_DATA_DIR:?}
src=${DEMO_FILES:-/opt/demo}
for app in dispatch pressroom runway; do
    mkdir -p "$dest/$app"
    printf '%s\n' '{"gate":"authenticated","listed":true}' > "$dest/$app.meta"
    cp "$src/$app.tools" "$dest/$app.tools"
    cp "$src/$app.icon" "$dest/$app.icon"
    cp "$src/$app.html" "$dest/$app/index.html"
    cp "$src/common.css" "$src/common.js" "$src/handler.wasm" "$dest/$app/"
done
exec "$@"
