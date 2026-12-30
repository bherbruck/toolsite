# Toolsite on Railway

Toolsite runs as one service with a persistent volume. The template gives it a Railway HTTPS domain and a new encryption key. No separate database or bucket is required.

## First sign-in

1. Once the service is healthy, open a shell **inside the running service** using [Railway SSH](https://docs.railway.com/cli/ssh).
2. Run `toolsite user add you@example.com --admin` with your own email address. Open the private setup link within 48 hours. Choose a password, enroll your authenticator and save the recovery codes.
3. Sign in at the service's public URL. Select **Connect AI**, copy the connector URL and [publish your first app](../../docs/getting-started.md).

Apps start restricted. On the generated domain, all apps share a browser origin. Give publishing rights only to trusted people until you [configure separate app subdomains](../../docs/reference.md#subdomain-mode).

Keep the volume and the generated `TOOLSITE_SECRET_KEY` across redeployments. [Back up](../../docs/backup.md) the data and key separately. Replacing the key makes encrypted values unreadable.

## Template configuration

[template.json](template.json) describes the service in Railway's [serialized template format](https://backboard.railway.com/schema/template.schema.json). It includes the network, volume and variables. Railway assigns a shareable link when you save a template in a workspace.

To recreate it in the [Railway template editor](https://railway.com/workspace/templates), choose **New Template** and add a GitHub service named **Toolsite**.

| Setting | Value |
| --- | --- |
| Source | `https://github.com/bherbruck/toolsite` on `main` |
| Build | Repository root, default Dockerfile and start command |
| Public networking | Generated HTTP domain targeting port `8080` |
| Storage | One replica with a persistent volume mounted at `/data` |
| Health check | `/healthz` with a 120 second timeout |
| Restart | On failure, up to 5 retries |
| Variables | Paste [template.env](template.env) into the template editor's raw variable view |

Leave the config file path empty. The [legacy service config](railway.json) is for older installations. New templates define the settings directly in the editor. Use the variables in a fresh template only. Railway evaluates the key generator separately for each installation.

Choose **Create Template** and copy the share URL. A [deploy button](https://docs.railway.com/templates/publish-and-share#deploy-on-railway-button) can use that URL before a marketplace listing. Test a fresh deployment and confirm that the account, authenticator and first app survive a redeploy before submitting a listing.
