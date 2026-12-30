#!/usr/bin/env bash
# Rebuilds the example fixtures in tests/fixtures/examples/ from examples/.
#
# For each example: its handler as <name>.wasm, its published web root as
# <name>-dist.tar.gz, and <name>.hash, a digest of its source. tests/examples.rs
# recomputes the digest and fails when the source changed after this ran, so
# a stale fixture cannot pass for the current code.
#
# Run it after any change under examples/ or to wit/toolsite.wit. Needs cargo
# with the wasm32-wasip2 target, and npm. Name examples to rebuild only
# those: scripts/build-examples.sh live-board orders
set -euo pipefail

cd "$(dirname "$0")/.."
out=tests/fixtures/examples
mkdir -p "$out"
rustup target add wasm32-wasip2 >/dev/null 2>&1 || true

# Match build.rs. With -H, only the explicitly named WIT link is followed.
source_files() {
    local roots=(.)
    if [[ ! -L handler && -L handler/wit && $(readlink handler/wit) == ../../../wit ]]; then
        roots+=(./handler/wit)
    fi
    find -H "${roots[@]}" \( -name node_modules -o -name target -o -name dist \
        -o -name .git -o -name .local -o -name .env \
        -o \( -name '.env.*' ! -name .env.example \) \) -prune -o -type f -print
}

# The digest tests/examples.rs computes: one "<sha256>  <path>" line per file,
# sorted by path, then the sha256 of those lines.
source_hash() {
    (
        cd "$1"
        source_files \
            | sed 's|^\./||' | LC_ALL=C sort \
            | while IFS= read -r f; do
                printf '%s  %s\n' "$(sha256sum < "$f" | cut -d' ' -f1)" "$f"
            done \
            | sha256sum | cut -d' ' -f1
    )
}

if (( $# )); then
    dirs=("${@/#/examples/}")
else
    dirs=(examples/*)
fi

for dir in "${dirs[@]}"; do
    name=$(basename "$dir")
    [[ ! -L $dir && ! -L $dir/toolsite.toml && -f $dir/toolsite.toml ]] || continue
    echo "== $name"

    if [ -f "$dir/handler/Cargo.toml" ]; then
        cargo build --locked --quiet --release --target wasm32-wasip2 --manifest-path "$dir/handler/Cargo.toml"
        cp "$dir/handler/target/wasm32-wasip2/release/$(echo "$name" | tr - _)_handler.wasm" "$out/$name.wasm"
    fi

    if [ -f "$dir/package.json" ]; then
        (cd "$dir" && npm ci --no-audit --no-fund --silent && npm run --silent build)
        root="$dir/dist"
    else
        root="$dir/public"
    fi
    # Fixed order, owner and times, so an unchanged build gives the same bytes.
    (
        cd "$root"
        find . \( -name .git -o -name .local -o -name .env -o -name '.env.*' \) -prune \
            -o \( -type f -o -type d \) -print0 | LC_ALL=C sort -z \
            | tar --owner=0 --group=0 --numeric-owner --mtime='@0' --no-recursion --null -cf - -T -
    ) | gzip -n -9 > "$out/$name-dist.tar.gz"

    source_hash "$dir" > "$out/$name.hash"
done

echo "fixtures in $out"
