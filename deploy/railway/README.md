# Toolsite on Railway

Run one Toolsite container with a persistent volume. Connect your AI assistant over MCP and ask it to build and publish an app. Apps start restricted. Only give publishing access to people you trust, since apps share the site's browser origin on a generated Railway domain.

## After deployment

1. Wait for the service to become healthy. Open an interactive shell **inside the running service** with Railway SSH.
2. Run `toolsite user add you@example.com --admin` with your email address. Open the one-time setup link privately within 48 hours. Set a password, enroll your authenticator and save the recovery codes.
3. Open your Railway URL, choose **Connect AI**, and copy the MCP URL into your assistant. Follow the [first app guide](https://github.com/bherbruck/toolsite/blob/main/docs/getting-started.md) for client-specific steps and an example prompt.

Keep the volume and the generated `TOOLSITE_SECRET_KEY` across redeployments. Back up both separately. The volume holds accounts, published files and each app's SQLite database. The key protects stored settings and authenticator secrets. Replacing it will make existing encrypted values unreadable.

## Create the template

In [Railway Templates](https://railway.com/workspace/templates), choose **New Template** and add one GitHub service named **Toolsite**.

| Setting | Value |
| --- | --- |
| Source | `https://github.com/bherbruck/toolsite` on `main` |
| Root directory | Repository root |
| Config file path | `/deploy/railway/railway.json` |
| Networking | Generate a public domain targeting port `8080` |
| Storage | Attach a persistent volume at `/data` |
| Variables | Paste [template.env](template.env) in the template editor's raw variable view |
| Build and start commands | Use the Dockerfile defaults |

The [service configuration](railway.json) selects the Dockerfile, one replica, and the `/healthz` check. Railway's template editor sets up the volume, public domain and variables. The variable expressions are for a new template only. Railway generates a different key per deployment. The last character before the Base64 padding uses a smaller alphabet so every generated value decodes to exactly 32 bytes.

Keep first-admin creation interactive so setup links stay out of deployment logs. This configuration needs no shared admin credentials, static API token, Postgres service or bucket. For separate browser origins use a custom wildcard domain and the [app isolation guide](../../docs/reference.md#subdomain-mode).

Before sharing, deploy from the draft into a fresh project. Confirm that `/healthz` succeeds, the setup link uses the generated HTTPS domain, and an assistant can publish and open the first app. Redeploy the service and confirm that the same login, authenticator and app still work.
