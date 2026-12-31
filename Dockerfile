FROM rust:1-slim-bookworm AS compile
WORKDIR /app
ENV CARGO_PROFILE_RELEASE_OPT_LEVEL=1 CARGO_BUILD_JOBS=4

# Dependencies change far less often than source, so build them against a stub
# first and let that layer be reused.
# Every target Cargo.toml declares needs a file here, or Cargo refuses to read
# the manifest at all: the benchmark is one.
COPY Cargo.toml Cargo.lock ./
COPY crates/build crates/build
RUN mkdir src benches && echo "fn main() {}" > src/main.rs \
    && echo "fn main() {}" > benches/handler.rs \
    && cargo build --release --locked \
    && rm -rf src benches

# Everything else, deliberately: the build reads more than src/ at compile
# time — wit/ through the component bindgen macro, migrations/ and templates/
# through include_str! — and listing those by hand has broken this twice.
# .dockerignore decides what stays out.
COPY . .
RUN touch src/main.rs && cargo build --release --locked

# A browser for screenshots, fetched in its own stage so curl and unzip stay
# out of the runtime image. Google's chrome-headless-shell is Chrome built for
# headless use only: no GTK, a few hundred MB instead of a full desktop
# browser. Skipped entirely unless WITH_BROWSER=1.
FROM debian:bookworm-slim AS browser
ARG WITH_BROWSER=0
ARG HEADLESS_SHELL_VERSION=154.0.8037.92
RUN mkdir -p /opt/browser \
    && if [ "$WITH_BROWSER" = "1" ]; then \
         apt-get update \
         && apt-get install -y --no-install-recommends ca-certificates curl unzip \
         && curl -fsSL -o /tmp/shell.zip \
              "https://storage.googleapis.com/chrome-for-testing-public/${HEADLESS_SHELL_VERSION}/linux64/chrome-headless-shell-linux64.zip" \
         && unzip -q /tmp/shell.zip -d /opt/browser \
         && rm /tmp/shell.zip; \
       fi

FROM debian:bookworm-slim AS runtime
WORKDIR /app

# Screenshots are off unless asked for. Two ways to turn them on:
#   - build with WITH_BROWSER=1, and the image carries chrome-headless-shell;
#   - or leave this off and run a browser sidecar, named at run time by
#     TOOLSITE_BROWSER_URL (see docs/reference.md, "Looking at what you built").
# Railway passes a service variable called WITH_BROWSER into the build.
ARG WITH_BROWSER=0

# A handler that reaches an API needs somewhere to check certificates
# against. Without this the HTTP client refuses to build at all, "No CA
# certificates were loaded from the system", and every outbound call fails
# identically, before a packet moves.
#
# With the browser: the shared libraries chrome-headless-shell links against
# on bookworm (found with ldd), and fonts so text renders as text.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && if [ "$WITH_BROWSER" = "1" ]; then \
         apt-get install -y --no-install-recommends \
           libglib2.0-0 libnspr4 libnss3 libatk1.0-0 libatk-bridge2.0-0 \
           libatspi2.0-0 libdbus-1-3 libx11-6 libxcb1 libxext6 libxfixes3 \
           libxcomposite1 libxdamage1 libxrandr2 libxkbcommon0 libgbm1 \
           libexpat1 libasound2 fonts-liberation fonts-noto-color-emoji; \
       fi \
    && rm -rf /var/lib/apt/lists/*
COPY --from=browser /opt/browser /opt/browser
# Read only when the file exists, so an image without the browser is fine.
ENV TOOLSITE_BROWSER=/opt/browser/chrome-headless-shell-linux64/chrome-headless-shell
COPY --from=compile /app/target/release/toolsite /usr/local/bin/toolsite
COPY LICENSE LICENSE-MIT LICENSING.md APPLICATION-EXCEPTION.md /usr/share/doc/toolsite/
COPY assets/fonts/*OFL.txt /usr/share/doc/toolsite/assets/fonts/

ENV TOOLSITE_DATA_DIR=/data
EXPOSE 8080

CMD ["toolsite"]

# Optional build services. These stages are skipped by the default BuildKit build.
FROM node:24-bookworm-slim AS node
FROM rust:1-slim-bookworm AS toolchains
COPY --from=node /usr/local/bin/node /usr/local/bin/node
COPY --from=node /usr/local/lib/node_modules/npm /usr/local/lib/node_modules/npm
RUN ln -s ../lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm \
    && ln -s ../lib/node_modules/npm/bin/npx-cli.js /usr/local/bin/npx \
    && npm install -g pnpm@10 yarn@1 bun@1 \
    && rustup target add wasm32-wasip2 \
    && useradd --uid 10001 --user-group --no-create-home --shell /usr/sbin/nologin build \
    && install -d -o build -g build -m 0700 /cache \
    && install -d -m 0700 /data

# Seed from the example lockfiles. Every app gets a private writable copy.
COPY examples/kitchen-sink/package*.json /tmp/seed/
COPY examples/kitchen-sink/handler/Cargo.* /tmp/seed/handler/
COPY examples/kitchen-sink/handler/src /tmp/seed/handler/src
COPY wit /tmp/seed/handler/wit
RUN cd /tmp/seed \
    && npm ci --cache /opt/toolsite-seed/npm --ignore-scripts --no-audit --no-fund \
    && CARGO_HOME=/opt/toolsite-seed/cargo CARGO_BUILD_BUILD_DIR=/opt/toolsite-seed/intermediate \
       cargo build --locked --release --target wasm32-wasip2 --manifest-path handler/Cargo.toml \
    && chmod -R a+rX /opt/toolsite-seed \
    && rm -rf /tmp/seed
COPY --from=runtime /usr/local/bin/toolsite /usr/local/bin/toolsite
COPY --from=runtime /usr/share/doc/toolsite /usr/share/doc/toolsite
ENV TOOLSITE_BUILDER_CACHE=/cache
CMD ["toolsite"]

FROM toolchains AS builder
ENV TOOLSITE_ROLE=builder PORT=8082
USER build
EXPOSE 8082

FROM toolchains AS all-builder
ENV TOOLSITE_ROLE=all,builder TOOLSITE_BUILD_USER=build TOOLSITE_DATA_DIR=/data
EXPOSE 8080

# Remain a runtime-only image unless an explicit target is requested.
FROM rust:1-slim-bookworm AS scenarios
WORKDIR /app
RUN rustup target add wasm32-wasip2
COPY wit wit
COPY demo/handler demo/handler
RUN cargo build --manifest-path demo/handler/Cargo.toml --target wasm32-wasip2 --locked --release --lib --examples

FROM node AS arcade
WORKDIR /arcade
COPY demo/games/package*.json ./
RUN npm ci --ignore-scripts --no-fund --no-audit
RUN cat node_modules/@zxing/browser/LICENSE node_modules/@zxing/library/LICENSE node_modules/@zxing/text-encoding/LICENSE.md node_modules/ts-custom-error/LICENSE > zxing-licenses.txt

FROM runtime AS server
COPY --from=scenarios /app/demo/handler/target/wasm32-wasip2/release/scenario.wasm /opt/demo/handler.wasm
COPY --from=scenarios /app/demo/handler/target/wasm32-wasip2/release/examples/*.wasm /opt/demo/
COPY assets/fonts/Inter-latin.woff2 /opt/demo/Inter.woff2
COPY assets/fonts/Inter-OFL.txt /opt/demo/Inter-OFL.txt
COPY demo/business /opt/demo/business
COPY --from=arcade /arcade/node_modules/@zxing/browser/umd/zxing-browser.min.js /arcade/zxing-licenses.txt /opt/demo/business/
COPY --from=arcade /arcade/node_modules/three/build/three.module.min.js /arcade/node_modules/three/build/three.core.min.js /opt/demo/games/
COPY --from=arcade /arcade/node_modules/three/LICENSE /opt/demo/games/THREE-LICENSE.txt
COPY demo/games/*.css demo/games/*.js demo/games/*.html demo/games/*.icon /opt/demo/games/
COPY demo/*.html demo/*.tools demo/*.icon demo/common.* demo/install.sh /opt/demo/
CMD ["/bin/sh", "/opt/demo/install.sh", "toolsite"]
