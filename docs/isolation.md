# Run internal tools and demos separately

[compose.isolated.yml](../compose.isolated.yml) runs two file-backed sites on
one Docker host. Each gets its own network, data volume, accounts and encryption
key. Both default to **Restricted**. Opening the demo site to the internet
doesn't make its apps public.

## Route each site

Use two distinct DNS domains. Supply bare hostnames in the environment, with
no scheme, port or path. For example, these settings give a reverse proxy on
the Docker host the following routes.

| Variable | Example value | Also route | HTTP upstream |
| --- | --- | --- | --- |
| `INTERNAL_DOMAIN` | `staff.example.org` | `*.apps.staff.example.org` | `127.0.0.1:8180` |
| `DEMO_DOMAIN` | `demo.example.net` | `*.apps.demo.example.net` | `127.0.0.1:8280` |

Terminate HTTPS at the proxy with certificates covering each main host and
its wildcard. Preserve the original `Host` header and support WebSocket
upgrades. Serve both staff routes only over your private network or VPN.
On the public listener allow only the demo host and its wildcard. Reject
unmatched hosts. The Compose file supplies neither DNS nor TLS.

The sites share the host, Docker daemon and outbound connectivity. Separate
bridge networks don't enforce outbound network policy. For untrusted demos,
use a separate host and block access from the demo environment to internal
services. Use synthetic demo data and separate credentials throughout.

## Supply keys and start the sites

Generate two different keys, each with `openssl rand -base64 32`. Store them
in your secret manager and inject them as `INTERNAL_TOOLSITE_SECRET_KEY` and
`DEMO_TOOLSITE_SECRET_KEY` alongside the two domain variables. Each container
receives only its own key as `TOOLSITE_SECRET_KEY`. Keep the keys stable
across restarts and back them up separately from the volumes. Restoring a
volume needs its original key to read sealed settings and MFA secrets.

From the repository root, use the standalone file. The commands below skip
the development `.env` and validate without printing the resolved secrets.
Docker administrators can read container environment variables.

```sh
(
  set -eu
  test "$INTERNAL_DOMAIN" != "$DEMO_DOMAIN"
  test "$INTERNAL_TOOLSITE_SECRET_KEY" != "$DEMO_TOOLSITE_SECRET_KEY"
  docker compose --env-file /dev/null -f compose.isolated.yml config --quiet
  docker compose --env-file /dev/null -f compose.isolated.yml up -d --build
)
```

Create each site's first admin separately. Set the two email variables to
the appropriate addresses and deliver each one-time setup link privately.

```sh
docker compose --env-file /dev/null -f compose.isolated.yml exec internal toolsite user add "${INTERNAL_ADMIN_EMAIL:?}" --admin
docker compose --env-file /dev/null -f compose.isolated.yml exec demo toolsite user add "${DEMO_ADMIN_EMAIL:?}" --admin
```

Password sign-in requires MFA for admins. No identity providers are enabled
here. If you add one, configure MFA at that provider. Set
`TOOLSITE_MFA_FOR_PROVIDERS=1` on the relevant service to require Toolsite's
own second step after provider sign-in too. Connect MCP clients through that
site's OAuth sign-in and consent flow. Neither service takes a static MCP token.

## Publish a single demo

On the **demo** site, open the intended app's **Access** tab and set
**General access** to **Public**. Check the app in a signed-out browser.
Leave the site and project defaults restricted. An app, project or route
can override the site default, so review those settings when importing apps.
For staff projects that must stay restricted, set the project's general
access to **Restricted** and lock its permissions. See [Gates](reference.md#gates).
