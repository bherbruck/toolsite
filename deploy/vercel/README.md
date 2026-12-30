# Toolsite on Vercel

## Deploy

Use this for **HTTP apps and MCP** on [Vercel’s Container Runtime](https://vercel.com/docs/functions/runtimes/container) (beta). Bring two PostgreSQL servers and a private S3-compatible bucket. For SQLite, scheduled jobs, resident apps or extra TCP/UDP ports, [choose a persistent server](https://github.com/bherbruck/toolsite/blob/main/deploy/README.md).

[![Deploy to Vercel](https://raw.githubusercontent.com/bherbruck/toolsite/main/assets/brand/deploy/vercel.svg)](https://vercel.com/new/clone?repository-url=https%3A%2F%2Fgithub.com%2Fbherbruck%2Ftoolsite%2Ftree%2Fmain%2Fdeploy%2Fvercel&env=PORT,TOOLSITE_BASE_URL,TOOLSITE_SECRET_KEY,DATABASE_URL,TOOLSITE_APPS_DATABASE_URL,TOOLSITE_BLOB_S3_ENDPOINT,TOOLSITE_BLOB_S3_BUCKET,TOOLSITE_BLOB_S3_REGION,TOOLSITE_BLOB_S3_ACCESS_KEY_ID,TOOLSITE_BLOB_S3_SECRET_ACCESS_KEY&envDefaults=%7B%22PORT%22%3A%228080%22,%22TOOLSITE_BLOB_S3_REGION%22%3A%22auto%22%7D&envDescription=Use%20a%20stable%20HTTPS%20origin,%20two%20PostgreSQL%20servers%20and%20a%20private%20S3-compatible%20bucket.&envLink=https%3A%2F%2Fgithub.com%2Fbherbruck%2Ftoolsite%2Ftree%2Fmain%2Fdeploy%2Fvercel%23settings)

The button copies this directory and prompts for the settings below. For a manual import of the full repo, set **Root Directory** to `deploy/vercel` and **Framework Preset** to **Container**.

### Settings

| Project variable | Value |
| --- | --- |
| `PORT` | Keep `8080` so Vercel routes requests to Toolsite. |
| `TOOLSITE_BASE_URL` | One stable HTTPS origin such as `https://tools.example.com`, without a path or trailing slash. |
| `TOOLSITE_SECRET_KEY` | For a new site, run `openssl rand -base64 32` once. Save the result in a secret manager and reuse it on every deploy. |
| `DATABASE_URL` | PostgreSQL for accounts, permissions and app metadata. Use a direct connection or session pooling. |
| `TOOLSITE_APPS_DATABASE_URL` | Direct connection to an empty database on a separate PostgreSQL 15+ server. The database owner needs `CREATEROLE`. [Check provider requirements](https://github.com/bherbruck/toolsite/blob/main/docs/reference.md#postgresql-for-individual-apps). |
| `TOOLSITE_BLOB_S3_ENDPOINT`, `TOOLSITE_BLOB_S3_BUCKET`, `TOOLSITE_BLOB_S3_REGION` | HTTPS endpoint, private bucket name and signing region. Keep `auto` for providers that use it. |
| `TOOLSITE_BLOB_S3_ACCESS_KEY_ID`, `TOOLSITE_BLOB_S3_SECRET_ACCESS_KEY` | Credentials scoped to that bucket. |

Use verified TLS for both databases. If your bucket needs path-style URLs, add `TOOLSITE_BLOB_S3_PATH_STYLE=1`. Keep production credentials out of preview deployments. Budget database connections across instances with `TOOLSITE_DATABASE_POOL` (default 16 per instance).

### Sign in

1. Attach your domain in Vercel. If the production URL differs from `TOOLSITE_BASE_URL`, update that variable and redeploy. Open `/healthz` on your production URL.
2. On a trusted machine with access to the platform database, save the same settings in a private Docker env file outside the repo. Run the admin command once with the same image as your deployment.

   ```sh
   docker run --rm --env-file /secure/toolsite.env \
     -e TOOLSITE_DATA_DIR=/tmp/toolsite \
     ghcr.io/bherbruck/toolsite:railway-762bcfd52065e354f210bb66864d5495fe905eab toolsite user add you@example.com --admin
   ```

3. Open the private setup link it prints. Connect your AI client to `https://tools.example.com/mcp` using your own domain. Apps share the site's browser origin, so give publishing access only to trusted authors.

### What runs here

The Dockerfile and admin command use the same [prebuilt Linux image](https://github.com/bherbruck/toolsite/commit/762bcfd52065e354f210bb66864d5495fe905eab). Update both references together. The v0.1.0 release predates HTTP mode.

- Vercel can stop idle instances. Treat `/tmp/toolsite` as scratch space. The HTTP role runs no scheduled jobs, resident apps or extra port listeners.
- For each app that uses SQL, add the following to `toolsite.toml` before its first migration.

  ```toml
  [database]
  engine = "postgres"
  ```

- [WebSockets](https://vercel.com/docs/functions/websockets) require Fluid compute and close at the function duration limit. Clients must reconnect and resubscribe. Each socket stays on one instance. [Live messages](https://github.com/bherbruck/toolsite/blob/main/docs/reference.md#runner-events) can reach other active instances through PostgreSQL. Budget one extra database connection per instance for the listener.
- [Function limits](https://vercel.com/docs/functions/limitations) apply to uploads, including app publishes. Keep each request body under 4.5 MB.
