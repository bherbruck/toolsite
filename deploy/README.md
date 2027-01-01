# Deploy Toolsite

For a new team site, start with **one server and a persistent volume**. The v0.2.0 container uses `/data` for accounts, apps and SQLite databases. Keep that volume even if PostgreSQL stores platform data, since apps can still use SQLite. [Vercel](vercel/README.md#deploy) requires external storage and runs without local SQLite or background schedules.

To scale app workers separately, see [Railway, Render and Fly.io](workers.md) or [Kubernetes](helm/README.md#autoscaling-worker-pools). For optional [server-side builds](../docs/builders.md), use a separate Linux builder.

| Where | Start here |
| --- | --- |
| Railway | [Deploy with PostgreSQL](https://railway.com/new/template/TrkPi9) · [First sign-in](railway/README.md#first-sign-in) · [Single service](railway/README.md#single-service-alternative) |
| Render | [Blueprint with a disk](#render) |
| Vercel | [HTTP server with external PostgreSQL](vercel/README.md#deploy) |
| Fly.io | [Fly Machine and volume](#flyio) |
| Coolify | [Compose with a generated domain and key](#coolify) |
| Dokploy | [Compose behind the platform proxy](#dokploy) |
| Kubernetes | [Helm chart](#kubernetes) · [Autoscaling worker pools](helm/README.md#autoscaling-worker-pools) |
| Local machine or VPS | [Docker Compose](#docker-compose) |
| Linux, macOS or Windows | [Server and CLI downloads](#native-downloads) |

For a new installation, choose one public HTTPS origin such as `https://tools.example.com`. Use it without a trailing slash for `TOOLSITE_BASE_URL`. The Render Blueprint picks up its assigned origin automatically. Your assistant must be able to reach it. Apps inherit restricted access by default. These quick starts share one browser origin, so give publishing rights only to trusted people. See [separate app origins](../docs/reference.md#subdomain-mode) before inviting untrusted publishers.

## Docker Compose

In an empty directory on a host with Docker Compose v2, download the [release file](https://github.com/bherbruck/toolsite/releases/download/v0.2.0/compose.yml). Replace the host and email in the commands below. For a local trial, set the base URL to `http://localhost:8080`.

```sh
curl -fL https://github.com/bherbruck/toolsite/releases/download/v0.2.0/compose.yml -o compose.yml
export TOOLSITE_BASE_URL=https://tools.example.com
docker compose up -d --wait
docker compose exec toolsite toolsite user add you@example.com --admin
```

The [Compose file](docker/compose.yml) pulls `ghcr.io/bherbruck/toolsite:v0.2.0` and publishes only on loopback. For a team site, forward HTTPS to `127.0.0.1:8080` from a reverse proxy on the same host. Preserve the Host header and support WebSocket upgrades. [Finish signing in](#first-sign-in) with the link printed by the last command.

Keep the same directory, Compose project name and volume on upgrades. Export the same base URL when you return to manage the service, or save it in `.env` beside `compose.yml`.

## Coolify and Dokploy

Both configurations run one container with a persistent named volume at `/data`. The platform's proxy handles HTTPS. Leave port 8080 private.

### Coolify

1. Create a **Docker Compose** service and paste [coolify.yml](paas/coolify.yml).
2. Choose an HTTPS domain for `toolsite` on port `8080`. Coolify supplies the site URL and generates a secret key. Save a private backup of that key.
3. Deploy, open the container's terminal and [create the first admin](#first-sign-in).

### Dokploy

1. Create a **Compose** service. Choose the raw editor and paste [compose.yml](paas/compose.yml).
2. Under **Domains**, add your host for the `toolsite` service, container port `8080`, with HTTPS enabled. Under **Environment**, set `TOOLSITE_BASE_URL` to that origin, such as `https://tools.example.com`.
3. Deploy, open the container's terminal and [create the first admin](#first-sign-in). Toolsite saves its generated encryption key on the volume.

## Fly.io

Install the [Fly CLI](https://fly.io/docs/flyctl/install/), sign in and choose a unique app name. The [Fly config](fly/fly.toml) pulls the prebuilt image and targets Chicago. If you change regions, change both `primary_region` and the volume region. Run these commands in an empty directory.

```sh
fly auth login
curl -fL https://raw.githubusercontent.com/bherbruck/toolsite/main/deploy/fly/fly.toml -o fly.toml
APP=your-unique-toolsite-name
fly apps create "$APP"
fly volumes create toolsite_data --app "$APP" --region ord --size 5
fly deploy --app "$APP" --config fly.toml --ha=false \
  --env "TOOLSITE_BASE_URL=https://$APP.fly.dev"
fly ssh console --app "$APP"
```

Run the [admin command](#first-sign-in) in that shell. Keep the base URL on future deployments, either with the same flag or in the config's `[env]` section.

## Render

[![Deploy to Render](../assets/brand/deploy/render.svg)](https://render.com/deploy?repo=https://github.com/bherbruck/toolsite)

The [Blueprint](../render.yaml) uses a paid Standard web service and a 5 GB disk at `/data`. Review the price before confirming. Render assigns an HTTPS address automatically. For a custom domain, set `TOOLSITE_BASE_URL` to its HTTPS origin and restart the service.

Once the service is healthy, open **Shell** in the Render dashboard and [create the first admin](#first-sign-in). Keep the disk attached on redeploys. Render won't pull new versions automatically.

## Kubernetes

The [Helm chart](helm/toolsite/) provides a ClusterIP Service, a single Deployment using `Recreate`, and a retained 5 GiB claim. Use a cluster with a default storage class or supply `--set storage.storageClass=NAME`. Route HTTPS through your ingress controller to `my-tools-toolsite:8080`.

```sh
helm upgrade --install my-tools https://github.com/bherbruck/toolsite/releases/download/v0.2.0/toolsite-0.2.0.tgz \
  --set-string baseUrl=https://tools.example.com
kubectl rollout status deployment/my-tools-toolsite
kubectl exec -it deployment/my-tools-toolsite -- toolsite user add you@example.com --admin
```

The chart uses the published image matching its app version. Set `image.tag=main` for the newest build of the `main` branch, or `main-<full commit>` to stay on one build. Both are Linux amd64 only. Override `image.repository` and `image.tag` to use your own build. Use `storage.existingClaim` for an existing volume writable by UID 10001. Use `existingSecret` to read `TOOLSITE_SECRET_KEY` from a Secret in the same namespace. Uninstalling retains the claim. To reattach it on reinstall set `storage.existingClaim=my-tools-toolsite`.

For [autoscaling worker pools](helm/README.md#autoscaling-worker-pools), configure shared storage and a site key before enabling workers. The chart runs a single server by default.

## Native downloads

[Verify your download](../docs/releases.md#verify-a-download) against the [v0.2.0 release](https://github.com/bherbruck/toolsite/releases/tag/v0.2.0) before running it.

| Machine | Server | Publishing CLI |
| --- | --- | --- |
| Linux x64 | [Server .tar.gz](https://github.com/bherbruck/toolsite/releases/download/v0.2.0/toolsite-server-v0.2.0-linux-amd64.tar.gz) | [CLI .tar.gz](https://github.com/bherbruck/toolsite/releases/download/v0.2.0/toolsite-cli-v0.2.0-linux-amd64.tar.gz) |
| Linux ARM64 | [Server .tar.gz](https://github.com/bherbruck/toolsite/releases/download/v0.2.0/toolsite-server-v0.2.0-linux-arm64.tar.gz) | [CLI .tar.gz](https://github.com/bherbruck/toolsite/releases/download/v0.2.0/toolsite-cli-v0.2.0-linux-arm64.tar.gz) |
| Mac with Apple Silicon | [Server .tar.gz](https://github.com/bherbruck/toolsite/releases/download/v0.2.0/toolsite-server-v0.2.0-macos-arm64.tar.gz) | [CLI .tar.gz](https://github.com/bherbruck/toolsite/releases/download/v0.2.0/toolsite-cli-v0.2.0-macos-arm64.tar.gz) |
| Mac with Intel | [Server .tar.gz](https://github.com/bherbruck/toolsite/releases/download/v0.2.0/toolsite-server-v0.2.0-macos-amd64.tar.gz) | [CLI .tar.gz](https://github.com/bherbruck/toolsite/releases/download/v0.2.0/toolsite-cli-v0.2.0-macos-amd64.tar.gz) |
| Windows x64 | [Docker Desktop or WSL2](#docker-compose) | [CLI .zip](https://github.com/bherbruck/toolsite/releases/download/v0.2.0/toolsite-cli-v0.2.0-windows-amd64.zip) |

Linux builds target Ubuntu 24.04 or compatible glibc systems. The Linux CLI also needs OpenSSL 3. Use a separate extraction directory for each archive. The macOS and Windows builds have release-level signatures. They do not carry Apple notarization or Windows Authenticode signatures.

**Server** archives contain `toolsite-server`. On Linux or macOS, run the following from the unpacked directory. Use a private directory for site data.

```sh
export TOOLSITE_DATA_DIR="$HOME/toolsite-data"
export TOOLSITE_BASE_URL=https://tools.example.com
./toolsite-server user add you@example.com --admin
./toolsite-server
```

Put the HTTP service behind an HTTPS proxy and restrict direct access to port 8080. Keep the same environment for future account commands and server restarts.

**CLI** archives contain `toolsite` or `toolsite.exe`. Put the binary on your PATH and try `toolsite init coffee`. The [publishing CLI](../docs/reference.md#the-cli) is optional for MCP clients.

- **npm** users can install the matching `toolsite-npm-*.tgz` release asset with `npm install -g --ignore-scripts ./toolsite-npm-v0.2.0-linux-amd64.tgz`. Substitute your version and platform. It bundles the executable and has no package dependencies.
- **Homebrew** users can place the verified `toolsite.rb` release asset in a local tap. Run `brew tap-new local/toolsite`, copy the file into `$(brew --repository local/toolsite)/Formula/`, then run `brew install local/toolsite/toolsite`.

## First sign-in

If you haven't created an admin, run this once in the running container's shell.

```sh
toolsite user add you@example.com --admin
```

Open the private setup link within 48 hours. Choose a password, enroll your authenticator and save your recovery codes. From Apps, select **Connect AI** and [publish your first app](../docs/getting-started.md#connect-your-assistant). No shared admin password or static token is needed.

Check `/healthz`, then test a restart and confirm your app and account persist. [Back up the volume](../docs/backup.md) and keep a separate copy of any external `TOOLSITE_SECRET_KEY`. Never change that key on an existing installation without a migration plan.
