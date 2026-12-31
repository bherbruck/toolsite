# Toolsite on Railway

For a gateway with separately scalable app workers, use the [worker template](../workers.md#railway). The deploy button starts a single Toolsite server.

The [Railway template](https://railway.com/new/template/TrkPi9) creates a fresh
installation with a public HTTPS address. Review the estimated charges before
deploying. Wait for **Toolsite**, **PlatformDB** and **AppsDB** to be healthy.
The [template in this repository](postgres.template.json) pins the prebuilt
image `ghcr.io/bherbruck/toolsite:v0.2.1`. Check the Toolsite service image
in Railway before deploying. A previously published template can still
point to an earlier version. Changing the repository does not update an
existing installation.

## First sign-in

1. Once the service is healthy, open a shell **inside the running service** using [Railway SSH](https://docs.railway.com/cli/ssh).
2. Run `toolsite user add you@example.com --admin` with your own email address. Open the private setup link within 48 hours. Choose a password, enroll your authenticator and save the recovery codes.
3. Sign in at the service's public URL. Select **Connect AI**, copy the connector URL and [publish your first app](../../docs/getting-started.md).

Apps start restricted. On the generated domain, all apps share a browser origin. Give publishing rights only to trusted people until you [configure separate app subdomains](../../docs/reference.md#subdomain-mode).

Keep the volume and the generated `TOOLSITE_SECRET_KEY` across redeployments. [Back up](../../docs/backup.md) the data and key separately. Replacing the key makes encrypted values unreadable.

## PostgreSQL template

[postgres.template.json](postgres.template.json) is the configuration for a
new site using both PostgreSQL backends. It defines three services, three
persistent volumes and one bucket. Each of these can incur Railway charges.
The smaller [single-service configuration](template.json) remains available.

| Resource | Purpose |
| --- | --- |
| Toolsite | One web service on Railway’s assigned port with a volume for SQLite apps |
| PlatformDB | Accounts, permissions and site metadata |
| AppsDB | A separate PostgreSQL 16 server for apps that opt in |
| Bucket | Published bundles, handlers and app files |

Only Toolsite gets a public domain. Both databases use Railway private
networking. The template generates separate passwords and a site key for
each installation. Save these and configure backups before storing real data.

An app still starts on SQLite unless its author selects PostgreSQL in
`toolsite.toml` before deploying migrations. See the
[app setup guide](../../docs/reference.md#postgresql-for-individual-apps)
and [recovery requirements](../../docs/backup.md#recovering-postgresql-apps).
Use a new project for a new installation. Existing sites need the
[platform migration procedure](../../docs/reference.md#postgres-on-railway).

## Single-service alternative

[template.json](template.json) describes a smaller installation with local file storage and SQLite in Railway's [serialized template format](https://backboard.railway.com/schema/template.schema.json). It includes the network, volume and variables. Railway assigns a shareable link when you save a template in a workspace.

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
