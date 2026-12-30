# Scale Toolsite with worker pools

Start with a new site. One public service runs `control,edge` for sign-in, publishing, routing and scheduling. A private service runs one or more `worker` replicas for apps and jobs. Adding or removing replicas changes the worker registry automatically. The worker count is a hosting decision. Toolsite itself never needs your cloud API token.

| Provider | How to change capacity |
| --- | --- |
| [Railway](#railway) | Change the Workers replica count in Settings or with the CLI |
| [Render](#render) | Use CPU autoscaling on a Pro workspace or set a fixed count |
| [Fly.io](#flyio) | Scale the worker process group or configure a metrics autoscaler |
| [Kubernetes](helm/README.md#autoscaling-worker-pools) | Configure CPU targets independently for each pool |

**Before deploying**, check service costs. Use private, trusted networking or add transparent mTLS. Workers receive authenticated HTTP requests, including cookies. Keep workers off public domains. Each replica must be reachable at its own private IP from the gateway. Use one region initially. Private service names alone may load balance between replicas.

All pools share a site key, user accounts and storage. They separate capacity within one installation. For independent tenants, create separate sites. Use the same image revision, sign-in settings, public URL and limits across the site.

The examples pin the same [Linux amd64 image](https://github.com/bherbruck/toolsite/commit/762bcfd52065e354f210bb66864d5495fe905eab). The v0.1.0 release predates worker pools. When upgrading, update the gateway and every worker together.

## Storage

Railway's worker template provisions storage. For Render and Fly.io, supply the following settings on the public service and its workers. See [database requirements](../docs/reference.md#postgresql-for-individual-apps) before choosing providers.

| Setting | Value |
| --- | --- |
| `TOOLSITE_BASE_URL` | One public HTTPS origin with no trailing slash |
| `DATABASE_URL` | Platform PostgreSQL, using direct connections or session pooling |
| `TOOLSITE_APPS_DATABASE_URL` | Empty database on a dedicated PostgreSQL 15+ server with role creation privileges |
| `TOOLSITE_SECRET_KEY` | For a new site, run `openssl rand -base64 32` once and preserve the value |
| `TOOLSITE_BLOB_S3_ENDPOINT`, `TOOLSITE_BLOB_S3_BUCKET`, `TOOLSITE_BLOB_S3_REGION` | A private S3-compatible bucket, its HTTPS endpoint and signing region |
| `TOOLSITE_BLOB_S3_ACCESS_KEY_ID`, `TOOLSITE_BLOB_S3_SECRET_ACCESS_KEY` | Credentials scoped to that bucket |

Enable verified TLS for external databases. Budget connections across every worker, including deployment overlap. Each service uses disposable scratch storage. For each app that uses SQL, set `[database]` with `engine = "postgres"` before its first migration. Split roles refuse SQLite. Existing sites need a separate data migration before switching.

## Railway

Use [workers.template.json](railway/workers.template.json) as a [serialized Railway template](https://backboard.railway.com/schema/template.schema.json). The standard [one-server template](https://railway.com/new/template/TrkPi9) keeps SQLite support.

1. Create a template from the worker configuration using Railway's template editor or API. Deploy it to a new project. Check that only **Toolsite** has a public domain.
2. Wait for PlatformDB, AppsDB, Toolsite and Workers to start. The worker uses the private route to PlatformDB to learn its own address. It has no volume and no public domain.
3. Open **Workers → Settings → Deploy** and change the [replica count](https://docs.railway.com/deployments/scaling#horizontal-scaling-with-replicas). Keep at least one. Railway also exposes [CLI scaling](https://docs.railway.com/cli/scale). The template does not install a horizontal autoscaler.

## Render

1. Create a Blueprint from this repository with Blueprint Path `deploy/render/workers.yaml`. Review the [configuration](render/workers.yaml) and supply the storage settings above. Render passes them to the private service by reference.
2. Set the public service's domain to the configured origin. The private service uses the route to the public service's internal hostname to identify its replica IP.
3. The example uses [Render autoscaling](https://render.com/docs/scaling) from 1 to 4 private instances at a 70% CPU target. This requires a Pro workspace or higher. For manual scaling, replace the entire `scaling` block with `numInstances: 1` before applying.

## Fly.io

Create an app name and choose the deployment region in [workers.toml](fly/workers.toml). Put the settings above in a private env file outside the repository. Use the Fly app's public HTTPS origin for `TOOLSITE_BASE_URL`.

```sh
export APP=your-unique-name
fly apps create "$APP"
fly secrets import --stage --app "$APP" < /secure/toolsite.env
fly deploy --app "$APP" --config deploy/fly/workers.toml --ha=false
fly scale count web=1 worker=2 --app "$APP"
```

Only the web process has an HTTP service. Workers bind to their own [6PN address](https://fly.io/docs/networking/private-networking/) from `FLY_PRIVATE_IP`. Keep at least one running worker. Requests bypass Fly Proxy on the private hop, so proxy autostart cannot wake the last worker. [Metrics-based autoscaling](https://fly.io/docs/launch/autoscale-by-metric/) is a separate option.

## Check the deployment

Open `/healthz` on your public origin. In the gateway's shell, run `toolsite user add you@example.com --admin` with your own email, open the one-time setup link privately and [connect an assistant](../docs/getting-started.md). Publish a simple app and open its URL. Health checks alone do not exercise worker routing.

To give a team a separate pool, duplicate the private worker service with `TOOLSITE_POOL=reports`. Wait for it to register, then add this to an app's `toolsite.toml` and redeploy.

```toml
[runtime]
pool = "reports"
```

See [worker placement and failover](../docs/reference.md#worker-pools) for the behavior during restarts. Extra TCP and UDP ports need provider-specific public listeners. These examples publish HTTP and WebSocket traffic only.
