#!/bin/sh
# Collect one work app's files for publishing: bundle.sh <app> <empty folder>
# Needs `npm ci` in demo/games first, for Stockroom's barcode reader.
set -eu
demo=$(cd "$(dirname "$0")/.." && pwd)
app=$1
mkdir -p "$2"
out=$(cd "$2" && pwd)
cd "$demo/business"
cp "$app.html" "$out/index.html"
cp "$app.css" "$app.js" work.css work.js ../common.css ../common.js "$out/"
cp "$demo/../assets/fonts/Inter-latin.woff2" "$out/Inter.woff2"
cp "$demo/../assets/fonts/Inter-OFL.txt" "$out/"
if [ "$app" = stockroom ]; then
    modules=$demo/games/node_modules
    cp scanner.js "$modules/@zxing/browser/umd/zxing-browser.min.js" "$out/"
    cat "$modules/@zxing/browser/LICENSE" "$modules/@zxing/library/LICENSE" "$modules/@zxing/text-encoding/LICENSE.md" \
        "$modules/ts-custom-error/LICENSE" >"$out/zxing-licenses.txt"
fi
