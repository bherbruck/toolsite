# Walk me through setting up Toolsite

Help the user run Toolsite on their own computer or hosting account and connect their AI assistant. Ask one question at a time. Skip questions they already answered.

## Start the conversation

Ask **“Will you be trying this on your computer, or do other people need to use it too?”** If they already have a site, skip installation and [connect their assistant](getting-started.md#connect-your-assistant).

Ask which assistant they use and where it runs. Explain your recommendation in a sentence. If they are unsure, start with a local trial when their assistant supports it. A shared site needs a host they control. Toolsite has no self-hosting license fee. Hosting providers may charge for compute, storage and traffic.

Before making changes, confirm the target machine and plan. If you have authorized terminal access there, run the agreed steps and check the result. Otherwise give the user one step at a time, tell them what success looks like and wait for their result. If something fails, ask for the error with secrets removed. Never ask them to paste a password, token, private key, one-time link or recovery code into chat.

## Choose the right machine

**Local** means the user's computer. Use this path for a trial with an assistant that runs on that computer and supports a local HTTP connector. Check where your terminal actually runs. A cloud workspace, container or remote development host can have a different localhost. If you cannot operate on the user's machine, give them the local steps to run there.

**Remote** means a server the user controls, with an HTTPS address their assistant can reach. Choose this for a team or an assistant that connects from the cloud. Ask which provider, account, project and hostname to use if they haven't specified them. Explain the cost and get approval before provisioning paid resources or changing DNS.

For either path, check for an existing installation first. Preserve its volume, configuration and encryption key. These instructions assume a fresh installation. If the user wants to upgrade an existing site, [review the upgrade notes](reference.md#deploy-it) and [back it up](backup.md) first.

## Local

Use a terminal on the user's computer with Docker running and Docker Compose v2 available. On Windows use Docker Desktop with Linux containers and run the shell commands in WSL. Check that `docker info` and `docker compose version` work. If Docker is missing, help them follow the [installation instructions for their operating system](https://docs.docker.com/get-started/get-docker/) first. Use the current checkout or clone this repository into a new directory.

```sh
git clone https://github.com/bherbruck/toolsite.git
cd toolsite
```

Check that the Compose project name and port are free. Pick different values if needed. Run the following from the repository root in the same shell. The [local Compose file](../deploy/docker/compose.yml) binds only to the computer's loopback interface. Use the prebuilt release image.

```sh
export COMPOSE_PROJECT_NAME=toolsite-local
export PORT=8080
export TOOLSITE_BASE_URL="http://localhost:$PORT"
export TOOLSITE_IMAGE=ghcr.io/bherbruck/toolsite:v0.2.0
docker compose -f deploy/docker/compose.yml up -d --wait
docker compose -f deploy/docker/compose.yml port toolsite 8080
```

Expect `127.0.0.1:8080` or the chosen port. Do not expose the service through a tunnel. Reuse the same project name so the named volume stays attached. To pause the site, use `docker compose -f deploy/docker/compose.yml stop` with the same shell settings. Run `start` in place of `stop` to resume.

Go to [check the installation](#check-the-installation).

## Remote

Use an authorized session on the chosen server or hosting platform. If they already have a server, start there. If they want a guided cloud setup, suggest a template in their own account. Explain what it provisions, where data persists and the estimated monthly cost. Wait for explicit approval before creating paid resources, making the service public or changing DNS. Have the user sign in directly with the provider.

- **A server with Docker.** Follow the [Compose instructions](../deploy/README.md#docker-compose) on the remote host. Set the base URL to the external HTTPS origin without a path. Forward HTTPS to the loopback port through a reverse proxy on that host. Preserve the original Host header and support WebSocket upgrades.
- **Railway or Render.** Open the [Railway template](https://railway.com/new/template/TrkPi9) or the [Render Blueprint](https://render.com/deploy?repo=https://github.com/bherbruck/toolsite). Confirm the project, region and cost with the user. See [Railway](../deploy/railway/README.md) or [Render](../deploy/README.md#render) for storage and sign-in.
- **Other platforms.** Follow the [Fly.io](../deploy/README.md#flyio), [Coolify](../deploy/README.md#coolify), [Dokploy](../deploy/README.md#dokploy) or [Kubernetes](../deploy/README.md#kubernetes) instructions. Use the pinned release unless the user needs [worker pools](../deploy/workers.md).
- **Vercel.** Follow the [HTTP server guide](../deploy/vercel/README.md#deploy). Use external PostgreSQL and durable object storage. Choose a different provider if apps need local SQLite or background schedules.

For a standard single-server install, run one instance and mount persistent storage at `/data`. Vercel and worker pools have their own storage requirements. Configure the platform's health check at `/healthz`. Set `TOOLSITE_BASE_URL` to the final HTTPS origin, for example `https://tools.example.com`. For Render's assigned domain, leave it unset so Toolsite uses `RENDER_EXTERNAL_URL`. Verify TLS before inviting anyone. Keep the app default restricted and administrator MFA enabled. Do not create shared logins or static publishing tokens. For publishers who do not fully trust each other, set up [separate app origins](reference.md#subdomain-mode) first.

## Check the installation

Run these checks from the machine that needs to reach the site, with `TOOLSITE_BASE_URL` set to the actual site origin. For a private network, explain which clients can reach it.

```sh
curl -fsS "$TOOLSITE_BASE_URL/healthz"
curl -fsS "$TOOLSITE_BASE_URL/.well-known/oauth-protected-resource/mcp"
```

Expect `ok` and a JSON response whose `resource` is the site origin followed by `/mcp`. If the hostname, scheme or port is wrong, correct the base URL and restart the service. Check that the sign-in page opens in a browser.

## Hand back control

1. Give the user the site address, where data persists, and the exact command to create their first admin. **Have them run it privately.** Its output includes a one-time setup link. For Compose, supply the actual project name and base URL so it works in a new terminal from the checkout. For other providers, use the service's interactive shell.
2. Ask them to open the link, choose a password, enroll an authenticator and store recovery codes privately. Do not request any of those values in chat.
3. Show the connector URL and the [instructions for their assistant](getting-started.md#connect-your-assistant). The user approves access in their own browser. Confirm the connection by listing editable projects if you have access. Otherwise ask the user to try that in their connected assistant. A healthy server alone does not confirm that the assistant can reach it.

With the local defaults, have the user run this from the repository root.

```sh
TOOLSITE_BASE_URL=http://localhost:8080 docker compose -p toolsite-local -f deploy/docker/compose.yml exec toolsite toolsite user add you@example.com --admin
```

In a running service's terminal the command is simply `toolsite user add you@example.com --admin`. Replace the sample email in either case. For daily work, recommend a separate account with **Edit** access to the intended project.

## Finish the walkthrough

Summarize the site and connector URLs, who can reach the site, where the data lives and how to [back it up](backup.md). For a paid host, include where the user can check charges and stop the service. Say which checks passed and which still need verification.

Ask what they want to build first. If they need an example, offer the [coffee calculator](getting-started.md#publish-a-coffee-calculator). Get their approval before publishing, use sample data and keep the app restricted unless they request public access.
