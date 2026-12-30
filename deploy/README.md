# Deploy Toolsite

Run **one server with a persistent volume**. Toolsite keeps accounts, apps and their SQLite databases in `/data` inside the container. Even sites that use Postgres for platform state still need that volume for app databases.

| Where | Start here |
| --- | --- |
| Local machine or VPS | [Docker Compose](#docker-compose) |
| Railway | [Deploy with PostgreSQL](railway/README.md) or [use one service](railway/README.md#single-service-alternative) |
| Coolify or Dokploy | [Compose behind the platform proxy](#coolify-and-dokploy) |
| Fly.io | [Fly Machine and volume](#flyio) |
| Render | [Blueprint with a disk](#render) |
| Kubernetes | [Helm chart](#kubernetes) |
| Linux, macOS or Windows | [Server and CLI downloads](#native-downloads) |

For a new installation, choose one public HTTPS origin such as `https://tools.example.com`. Use it without a trailing slash for `TOOLSITE_BASE_URL`. The Render Blueprint picks up its assigned origin automatically. Your assistant must be able to reach it. Apps inherit restricted access by default. These quick starts share one browser origin, so give publishing rights only to trusted people. See [separate app origins](../docs/reference.md#subdomain-mode) before inviting untrusted publishers.

## Docker Compose

From the root of a checkout, with Docker Compose v2 and a local HTTPS proxy, run the following commands. Replace the host and email.

```sh
export TOOLSITE_BASE_URL=https://tools.example.com
docker build -t toolsite:local .
export TOOLSITE_IMAGE=toolsite:local
docker compose -f deploy/docker/compose.yml up -d --wait
docker compose -f deploy/docker/compose.yml exec toolsite toolsite user add you@example.com --admin
```

Route your proxy to `127.0.0.1:8080`. The [Compose file](docker/compose.yml) publishes only on loopback. For a workstation-only trial you can use `http://localhost:8080` as the base URL.

**After a release is published**, you can skip the build. Download the versioned `compose.yml` from [GitHub Releases](https://github.com/bherbruck/toolsite/releases), set the base URL, and run `docker compose up -d --wait` in its directory. The download pins that release's image. The in-repo file defaults to `ghcr.io/bherbruck/toolsite:latest`. Keep the same Compose project name and volume on upgrades.

## Coolify and Dokploy

Create a Docker Compose resource and paste [the proxy-ready Compose file](paas/compose.yml). In Coolify, assign your domain to the `toolsite` service on port `8080`. In Dokploy, add a domain targeting service `toolsite`, container port `8080`. Enable HTTPS in your platform.

Set `TOOLSITE_BASE_URL` to that origin and `TOOLSITE_IMAGE` to a published image tag or digest. Keep the named volume at `/data`, deploy one instance, and use its terminal to [create the first admin](#first-sign-in).

## Fly.io

Use a unique app name. The [Fly config](fly/fly.toml) targets Chicago and the published GHCR image. Keep the region and volume together. Pin a version in `[build]` for predictable upgrades.

```sh
APP=your-unique-toolsite-name
fly apps create "$APP"
fly volumes create toolsite_data --app "$APP" --region ord --size 5
fly deploy --app "$APP" --config deploy/fly/fly.toml --ha=false \
  --env "TOOLSITE_BASE_URL=https://$APP.fly.dev"
fly ssh console --app "$APP"
```

Run the [admin command](#first-sign-in) in that shell. Keep the base URL on future deployments, either with the same flag or in the config's `[env]` section.

## Render

[![Deploy to Render](https://render.com/images/deploy-to-render-button.svg)](https://render.com/deploy?repo=https://github.com/bherbruck/toolsite)

The [Blueprint](../render.yaml) uses a paid Standard web service and a 5 GB disk at `/data`. Review the price before confirming. Render assigns an HTTPS address automatically. For a custom domain, set `TOOLSITE_BASE_URL` to its HTTPS origin and restart the service.

Once the service is healthy, open **Shell** in the Render dashboard and [create the first admin](#first-sign-in). Keep the disk attached on redeploys. Render won't pull new versions automatically.

## Kubernetes

The [Helm chart](helm/toolsite/) provides a ClusterIP Service, a single Deployment using `Recreate`, and a retained 5 GiB claim. Use a cluster with a default storage class or supply `--set storage.storageClass=NAME`. Route HTTPS through your ingress controller to `my-tools-toolsite:8080`.

```sh
helm upgrade --install my-tools deploy/helm/toolsite \
  --set-string baseUrl=https://tools.example.com
kubectl rollout status deployment/my-tools-toolsite
kubectl exec -it deployment/my-tools-toolsite -- toolsite user add you@example.com --admin
```

The chart uses the published image matching its app version. Override `image.repository` and `image.tag` to use your own build. Use `storage.existingClaim` for an existing volume writable by UID 10001. Use `existingSecret` to read `TOOLSITE_SECRET_KEY` from a Secret in the same namespace. Uninstalling retains the claim. To reattach it on reinstall set `storage.existingClaim=my-tools-toolsite`.

## Native downloads

Choose your archive from [GitHub Releases](https://github.com/bherbruck/toolsite/releases). Before the first release, use the [source build](../docs/getting-started.md#start-a-site). [Verify your download](../docs/releases.md#verify-a-download) before running it.

| Machine | Server | Publishing CLI |
| --- | --- | --- |
| Linux x64 or ARM64 | `linux-amd64` or `linux-arm64` | Same suffix |
| Mac with Apple Silicon or Intel | `macos-arm64` or `macos-amd64` | Same suffix |
| Windows x64 | Docker Desktop or Linux under WSL2 | `windows-amd64.zip` |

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

- **npm** users can install the matching `toolsite-npm-*.tgz` release asset with `npm install -g --ignore-scripts ./toolsite-npm-v0.1.0-linux-amd64.tgz`. Substitute your version and platform. It bundles the executable and has no package dependencies.
- **Homebrew** users can place the verified `toolsite.rb` release asset in a local tap. Run `brew tap-new local/toolsite`, copy the file into `$(brew --repository local/toolsite)/Formula/`, then run `brew install local/toolsite/toolsite`.

## First sign-in

If you haven't created an admin, run this once in the running container's shell.

```sh
toolsite user add you@example.com --admin
```

Open the private setup link within 48 hours. Choose a password, enroll your authenticator and save your recovery codes. From Apps, select **Connect AI** and [publish your first app](../docs/getting-started.md#connect-your-assistant). No shared admin password or static token is needed.

Check `/healthz`, then test a restart and confirm your app and account persist. [Back up the volume](../docs/backup.md) and keep a separate copy of any external `TOOLSITE_SECRET_KEY`. Never change that key on an existing installation without a migration plan.
