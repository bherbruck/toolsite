# toolsite

MCP server + web host in one container. An agent publishes HTML, a multi-page
app, or a compiled front-end bundle and gets a working URL back. See README.md
for the user-facing surface.

## Design principles

**Abstract, high cohesion, low coupling.** Each module owns one concern and
exposes the smallest surface that lets the others do their job. If a change
forces edits across three modules, the boundary is in the wrong place.

Two more that this codebase already leans on:

- **Nothing destroys data.** Retraction is a visibility flag, and the one
  removal tool moves files to `.trash/` rather than unlinking them — so every
  action is reversible from the server even when it is irreversible from the
  site.
- **The platform decides who arrives; the app decides what they may do.**
  Gates admit a request — per app, or per path prefix. Beyond that the handler
  is told the caller's identity and granted role and makes its own call, which
  is why a role is an opaque string here and never interpreted.
- **Capabilities are granted, never assumed.** A guest can only do what the
  linker hands it. wasi is linked (a wasm32-wasip2 guest imports it via std
  whether it uses it or not), so the sandbox is the *context*, which grants no
  directory, no environment, no sockets. Tests prove each denial rather than
  trusting the config.
- **Page content never passes through the model.** Tools hand back an upload
  URL; the agent writes a file and curls it. Inline-HTML tools exist only as a
  fallback for clients with no shell, and say so in their descriptions.

## Module layout

```
main.rs            startup: env -> Config, listener, --stdio
lib.rs             build_router: every route, assembled in one place
config.rs          Config shared by every layer
seal.rs            values sealed at rest with the site key: app settings, two-step secrets
ui.rs              the theme for pages toolsite serves itself

state/             where platform state lives, below every other layer
  mod.rs           Backend (files, or Postgres with DATABASE_URL), Stores, boot guards, wait()
  pg.rs            the pool and its TLS, redaction, the per-schema ladder runner under an advisory lock
  runners.rs       the runner registry: a row and a heartbeat per process (roles, pool, address), so a runner knows it is alone
  events.rs        AppEvents: an app hidden or removed, for whoever holds its sockets and instances

platform/          the site as its owner uses it
  admin.rs         /admin: accounts, gates and grants for whoever runs it
  permissions.rs   the permissions rules: an add row, View/Edit/Manage per person, Locked/Customizable
  mcp.rs           MCP tool definitions and the ServerHandler
  mcp_me.rs        /me/mcp: a regular account's tools over the data apps share
  app_tools.rs     tools an app declares: /p/<app>/mcp, pins, and calls run as the person
  bearer.rs        bearer/x-api-key middleware for /mcp
  shield.rs        keeps app scripts off toolsite's own pages: fetch metadata, framing, COOP
  app_hosts.rs     subdomain mode at the door: what each host serves, redirects, the Origin rule
  client_oauth.rs  the OAuth server MCP clients sign in through — who may PUBLISH
  oauth_store.rs   its clients, codes and tokens, in .site/oauth.db
  upload.rs        upload tickets and the PUT endpoints they authorise
  blob_upload.rs   PUT /blob/<ticket>: a browser's file, streamed to storage
  export.rs        GET /export/<app>.sqlite: one app's database for a per-app token
  preview.rs       GET /preview/<token>: a headless browser's one-time sign-in for a render
  screenshot.rs    the Renderer seam: a local browser or a DevTools sidecar takes the picture
  deploy.rs        PUT /deploy/<app>: what an upload ticket takes, for a per-app token
  github.rs        the GitHub App: a repository per app as a source mirror, push on publish, pull on push
  scaffold.rs      the WIT and a buildable crate, served to agents
  examples.rs      /examples: the apps in examples/, packed by build.rs, renamed on request
  secrets.rs       per-app settings, sealed at rest, entered by a person
  schedule.rs      cron jobs, run through the same handler a request uses
  connections.rs   a live connection's life: connect, events to the handler, re-checks, close
  websocket.rs     the WebSocket transport: upgrades at an app's declared socket paths
  transfer.rs      migrate-to-postgres and export-to-files: one mapping, both ways, through the stores

content/           what gets published, and how it is served
  slug.rs          naming rules (what may become a path), tokens, escaping
  store.rs         PageMeta, page/icon paths, titles, gates, the project tree
  catalog/         Catalog: each slug's meta, notes and generation, the project tree, a move's journal and hold, host labels, markers; on files or Postgres; update_meta and update_folders are the only ways to change a meta or the tree
  files/           Files: published bytes by key (pages, bundles, icons, sources, handlers), the trash and inline-upload pieces; the volume on files, the bucket under .toolsite/ on Postgres, read through a cache keyed by the app's generation
  bundle.rs        tar unpacking, entry classification, traversal defence
  serve.rs         the public site: pages, assets, handler dispatch
  origins.rs       which origin serves an app: labels, app URLs, which host a request is on
  favicon.rs       an app's favicon drawn from its icon, and the links added to its HTML
  browse.rs        the app browser at / and /browse/<path>: projects and apps, and running projects

runtime/           executing an app's own code and data
  wasm.rs          engine, guards, host imports
  db.rs            per-app SQLite, the identity functions, the authorizers (apps apart; a person inside the views)
  access.rs        row-level policies from toolsite.toml, realised as views and triggers
  blobs.rs         per-app files, on the volume or in a bucket, keyed like paths
  objects.rs       raw objects in the site's bucket, for the platform's own content
  connections.rs   every open connection by app: topics, state, limits; no HTTP, no transport
  turns.rs         how many of one app's calls run at once, lent out while a call waits on fetch
  events.rs        the in-process AppEvents: closes a hidden or removed app's sockets and resident

accounts/          people who USE published apps
  users.rs         accounts, sessions, grants, sign-in routes
  mfa.rs           two-step sign-in: TOTP, recovery codes, the pending sign-in every session waits on
  providers.rs     signing in through Google, Entra, GitHub or any OIDC issuer
  store/           AccountStore: every statement behind users and mfa, on SQLite (.site/auth.db) or Postgres

wit/               the contract guests compile against
cli/               the `toolsite` command (standalone crate)
examples/          working apps, served at /examples and driven by tests/examples.rs
```

Pages toolsite serves itself — index, sign-in, admin — go through `ui::page`
or `ui::form_page`, so a new one inherits the theme rather than growing its
own stylesheet. Published apps are not styled from here; they bring their own.

Two auth systems live here and must never be conflated: `platform/` decides
who may publish, `accounts/` decides who may visit. They were adjacent files
called `auth.rs` and `users.rs` once, which invited exactly that mistake.
They do meet in one place: an MCP client signs in *with* an account, and
`client_oauth` asks `accounts` who is at the consent screen — but the rule
that only an admin may connect a publishing client is platform's, and the
tokens it issues live in platform's own database.

Dependency direction is one-way: `platform` and `content` depend on
`runtime` and `accounts`; everything depends on `config`, `content::slug`
and `state`. Nothing in `runtime` reaches back up into HTTP types, and
nothing in `state` reaches `Config` or anything above it.

## Conventions

- Storage is plain files under `DATA_DIR` by default; with `DATABASE_URL`
  platform state is in Postgres and published files in the bucket
  (`docs/design/postgres-scaleout.md`, docs/reference.md "Running on Postgres"), and
  file mode must keep behaving exactly as before. Apps' SQLite databases
  stay on the volume either way, so a second live runner makes every
  runner refuse them (`Stores::sqlite_refusal`); a surface that opens one
  says so plainly rather than failing as a fault. Anything that walks
  `DATA_DIR` skips names it cannot publish (a Railway volume has
  `lost+found` at its root) rather than failing. A page is
  `<slug>.html`, its icon `<slug>.icon`, its state `<slug>.meta`. An app is a
  directory whose `index.html` serves at the app root; its files live under
  `<app>/.blobs/`, which no slug, bundle path or blob key can name.
- Size ceilings are `Config`'s, read from the environment, never constants
  in a module: a deployment decides how big a database or a file may be.
- Slugs are validated before they touch the filesystem (`slug.rs`). Page slugs
  allow only `[A-Za-z0-9_-]` per segment; bundle asset paths additionally
  allow `.` inside a segment but never at the start, which rules out `..` and
  dotfiles at once. Never join user input to `DATA_DIR` without one of these.
- Anything that rejects a request should log why, at `warn`, including the
  headers that arrived — but never a token, and never file contents.

## Transports

The same `PageHost` serves two ways: HTTP (`POST /mcp`, token or OAuth) and
stdio (`--stdio`, for local clients). In stdio mode stdout is the protocol
channel, so logging must go to stderr — anything printed to stdout corrupts
the stream.

Live connections are single-instance: the registry is in this process's
memory. A second instance would need a shared bus before it could take
sockets. A new transport (TCP, say) implements `platform::connections::
Transport`; the handler's events do not change.

## Testing

`cargo test`. The crate is split so this is possible: `lib.rs` owns
`build_router`, `main.rs` only reads the environment and serves. Tests drive
the real router in-process with `tower`'s `oneshot`, so every layer runs
without binding a socket.

- **Unit tests** live beside the code they cover (`#[cfg(test)] mod tests`),
  since they need `pub(crate)` items: slug rules, bundle unpacking, database
  isolation.
- **Integration tests** live in `tests/http.rs` and go through the router.

Two conventions worth keeping:

- **Forge attacks, don't trust libraries to forge them for you.** The `tar`
  crate refuses to *write* `..` paths, so the traversal fixtures build tar
  headers by hand — an attacker is not constrained by our tar library either.
- **Name the property, not the mechanism.** `attach_is_refused_so_sql_cannot_
  reach_another_app` says why it exists; `test_authorizer` doesn't.

Requests to `/mcp` in tests must carry a `Host` header — rmcp's transport
enforces one as DNS-rebinding protection, and `oneshot` doesn't add it.

Anything touching upload, serving, or SQL needs a test for the security
property it rests on, not just the happy path.

A test that reaches the network is `#[ignore]`d with a reason, so the suite
stays hermetic and `cargo test -- --ignored` still proves the real path.
Tests that need Postgres are ignored the same way and carry `postgres` in
their names; `scripts/test-postgres.sh` starts Postgres and MinIO in Docker
and runs them, each in a database of its own. A change to the migration
commands or the boot guards is tried end to end in the container as
section 9 of the design note records: a volume with `lost+found`, Postgres
16 and MinIO, two runners, and the export back to files.

**Anything touching the outside world must be tried in the container**, not
only against `cargo run`. The host has CA certificates, a full toolchain and
a resolver; `debian:bookworm-slim` has none of that, and outbound HTTP failed
there for a week while every local test passed.

Never `map_err(|e| e.to_string())` on a `reqwest::Error` — `Display` prints
the kind and drops the cause, so "builder error" arrives with the reason
removed. Walk `source()`.

**Wasm fixtures.** `tests/fixtures/handler.wasm` is a committed build of
`tests/fixtures/guest`, so the suite needs no wasm toolchain. Rebuild it with
`scripts/build-fixtures.sh` after any change to `wit/toolsite.wit` or the
guest — a stale fixture is how a breaking WIT change slips through. Low-level
limit tests use the `wat` crate inline instead, which needs no toolchain at
all.

**Example fixtures.** `tests/fixtures/examples/` holds a build of each app in
`examples/` (handler and web root) with a digest of its source. Rebuild with
`scripts/build-examples.sh` after any change under `examples/` or to the WIT;
`tests/examples.rs` fails, naming the example, when a digest no longer
matches.
