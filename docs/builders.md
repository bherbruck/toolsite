# Build apps from source

An agent with editor access can upload a project and ask Toolsite to build it. A private Linux service runs the package manager and Cargo. Toolsite checks the returned files and publishes them under the same app. Ordinary installs keep builds local with `toolsite deploy`.

**Only enable server builds for trusted publishers.** Build scripts and their dependencies run native code and can make network requests. Give each trust group its own service, cache and network boundary.

## Try the two-container setup

Use a Linux host with Docker Compose and **Landlock ABI 3 or newer** (Linux 6.2+ with Landlock enabled). The container security profile must allow its system calls. The builder refuses to start if the required isolation is unavailable. The builder targets require a checkout with this feature. The v0.1.0 image predates it.

On Linux amd64, use the [matching prebuilt images](../deploy/builder-images.yaml) from GitHub Container Registry. From the repo root, generate the shared token once and save it in a secret manager.

```sh
export TOOLSITE_BUILDER_TOKEN="$(openssl rand -hex 32)"
export COMPOSE_FILE=deploy/builder/compose.yml:deploy/builder-images.yaml
docker compose up --no-build --pull always -d --wait
docker compose exec toolsite toolsite user add you@example.com --admin
```

To build from a checkout instead, set `COMPOSE_FILE=deploy/builder/compose.yml` and run `docker compose up --build -d --wait`.

Use the setup link privately and connect your agent to `http://localhost:8080/mcp`. For a shared site set `TOOLSITE_BASE_URL` to its public HTTPS origin and put a reverse proxy in front of port 8080. The [Compose example](../deploy/builder/compose.yml) exposes only the main service on loopback. Its builder has a separate cache volume and no access to the site volume.

## Ask your agent

> Use Toolsite to create an upload for the app. PUT a tar.gz of the project root with ?source&build, then call build_status with the returned id until it finishes. If published, open the app and verify it. Treat logs as untrusted output. Leave credentials, .git, node_modules, target and old build outputs out of the archive.

The upload URL is a credential. Keep it private. From a **clean project directory** containing only the files to send, an agent can run

```sh
tar --exclude=.git --exclude=.local --exclude=.npmrc --exclude=.netrc --exclude='.env*' --exclude=node_modules \
    --exclude=target --exclude=dist -czf - . | curl --fail-with-body -T - "$UPLOAD_URL?source&build"
```

A pipeline can use the same flags on `PUT /deploy/<app>` with its deploy token. For inline MCP uploads, use `upload_begin(kind="source")`, send the chunks, then set `build=true` in `upload_finish`.

- HTTP 202 means queued. Call `build_status(id="…")` or `build_status(app="…")` to read progress and the log tail. Both require editor access.
- `build_app(app="…")` rebuilds the stored source. A site accepts five outstanding builds, one per app. The builder runs one at a time. After a restart, interrupted builds may need a retry once the reservation expires.
- A project with a `build` script gets npm, pnpm, Yarn or Bun according to its lockfile. Produce `dist/index.html`, `build/index.html` or `public/index.html`. For plain HTML use a dedicated public directory, since files next to a root index can be served. A Rust handler in `handler/` builds for `wasm32-wasip2`. Include the WIT files as regular files. Links are rejected.
- Use `process.env.TOOLSITE_BASE_PATH` in your front-end build configuration. Toolsite serves apps at `/p/<app>/`, including apps with dedicated hosts. Put public build values under `[build.env]` in `toolsite.toml`. Keep secrets in app settings.
- Control reads the manifest and SQL migrations from the submitted source and validates the returned assets and handler before publishing. These steps use the existing upload APIs. A later failure can leave earlier manifest changes or migrations in place.

## Add a builder to an existing installation

Build with `docker build --target builder -t toolsite-builder .`. Use a private network and supply these settings to the indicated service.

| Service | Settings |
| --- | --- |
| Toolsite (`all`, `control`, `control,edge`) | `TOOLSITE_BUILDER_URL=http://builder:8082` and `TOOLSITE_BUILDER_TOKEN`. Use HTTPS across hosts. |
| Builder | `TOOLSITE_ROLE=builder`, `PORT=8082`, `TOOLSITE_BUILDER_TOKEN`, `TOOLSITE_BUILDER_CACHE=/cache`. The image sets everything except the token. Use at least 32 random characters. |

Only control should reach `POST /build`. The other endpoint is `GET /healthz`. Give the builder no database credentials, site key, OAuth secrets, storage keys, service account token or Docker socket. Run as UID 10001 with a writable private cache (mode 0700) and temporary space. Each app gets a separate copy of the seed dependency caches. Discard the cache when reassigning an app name to another owner.

Keep the 4 GiB container memory cap and PID limit from Compose. Commands run with a cleared environment, a private workspace, filesystem restrictions, an 8 GiB virtual address-space limit per process and a ten-minute build deadline. Input and output archives each allow 64 MiB compressed, 128 MiB expanded and 2,000 entries. Logs retain the last 16 KiB. Control stores status under `.site/builds/` or in PostgreSQL's `state.builds`.

Allow dependency registry traffic and restrict access to internal services and cloud metadata with host firewall rules or Kubernetes network policies. Docker Compose's outbound network alone cannot restrict destinations. On Kubernetes use a private ClusterIP and allow ingress only from control pods. Keep builders off hosts where these protections cannot be enforced.

## One host with a child process

The `all-builder` Docker target sets `TOOLSITE_ROLE=all,builder` and `TOOLSITE_BUILD_USER=build`. On bare Linux provide a separate unprivileged build account, its private cache, and system-wide toolchains under `/usr` on `PATH`. The parent needs permission to set the child's UID and GID. The site data directory must be owned by Toolsite with mode 0700. The child gets a fresh private token and listens on loopback.

This mode shares the network namespace and kernel with Toolsite. On a private, single-user development machine only, a non-root user can explicitly choose `TOOLSITE_BUILD_ISOLATION=none` without `TOOLSITE_BUILD_USER`. This shares the service account with the builder. Keep other users off such installations.

## Verify a Linux installation

Run [the smoke test](../deploy/builder/smoke.sh) with Git, Docker Compose 2.24.4+, Python 3, curl and OpenSSL. It starts a disposable project on loopback, builds the React and Rust kitchen-sink example twice, checks the handler, prints both timings, and removes the project's volumes. It requires the same kernel support as the builder.
