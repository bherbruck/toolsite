# Recovering a Toolsite installation

For any site with `TOOLSITE_APPS_DATABASE_URL`, start with
[Recovering PostgreSQL apps](#recovering-postgresql-apps). The local
backup script cannot copy or verify those schemas.

## Recovering a file-mode site

Use [scripts/backup.py](../scripts/backup.py) on a stopped, initialized Linux
site whose platform state, app databases and blobs are all local files. It requires Python 3.10+
with SQLite. It never starts Toolsite, loads `.env`, or calls a service.
Try the workflow first with synthetic data in a temporary directory.

```sh
python3 scripts/test-backup.py -v
```

## Before taking a copy

1. Confirm file mode, local blobs and the correct `TOOLSITE_DATA_DIR` from
   your deployment configuration. The tool refuses a Postgres migration
   marker and exported database or bucket settings. It cannot see settings
   outside its process. A Postgres or bucket deployment requires coordinated
   backups of those services and the app SQLite volume. See
   [Running on Postgres](reference.md#running-on-postgres).
2. Stop every runner, scheduled task, migration and other writer. Keep them
   stopped until backup succeeds. `--stopped` confirms that you stopped
   the writers. It cannot stop or detect them. A live file copy can mix
   states across databases, WAL files and published content.
3. Use private, trusted local paths outside the checkout. The source must
   have `.site/auth.db`, ordinary files and directories, no symlinks, hard
   links, nested mounts or special files. Keep other processes from changing
   the source or output during each command. Use a new output name every
   time, with an existing parent outside the source. Allow space for two
   full copies if rehearsing on the same disk.

## Preserve the site key separately

**Never start a restored site without its original key.** Toolsite may
generate a new one, leaving sealed settings and two-step secrets unreadable.

- For an environment-managed key, retain the original `TOOLSITE_SECRET_KEY`
  in a separate secret manager. Have it inject that variable into each
  command below and omit `--key-file`. Do not put key values on the command
  line. If no on-disk key exists, the tool cannot prove that the injected
  key was used by the site. Confirm the secret version independently.
- For a generated file key, store a separate raw 32-byte copy in private
  encrypted storage. For example, with an existing owner-only directory on
  a separate protected device, run this once with shell tracing disabled.

```sh
(umask 077 && set -C && cat /srv/toolsite/data/.site/secret.key > /secure/keys/site-01.raw)
```

Keep that copy outside the volume and away from the backups. Preserve the
key version for as long as any associated backup exists. The backup checks
a present file key against the supplied key. If they disagree, pause and
confirm the key history. Do not replace or remove either copy. A site with
no key yet needs a separately provisioned key before using this workflow.

## Back up and rehearse

Run from the repository root, replacing the example paths. Keep the old
volume intact.

```sh
python3 scripts/backup.py backup --stopped /srv/toolsite/data /backup/site-01 \
  --key-file /secure/keys/site-01.raw
python3 scripts/backup.py restore /backup/site-01 /rehearsals/site-01 \
  --key-file /secure/keys/site-01.raw
```

Backup copies the tree, including SQLite sidecars, hidden state, local blobs
and trash, except for the root `lost+found` directory and `.site/secret.key`.
It verifies file hashes and directory names and saves a manifest with a key
fingerprint. This is a plaintext backup containing private data, sessions
and potentially `.site/form.key`. Protect it with encryption, restricted
access and an independent off-site copy. Checksums detect accidental
changes. They cannot authenticate a backup from an untrusted source.

Restore requires a matching key and inventory. It checks a fresh copy and
runs SQLite `PRAGMA integrity_check` on the account, OAuth and active app
databases present there before publishing `/rehearsals/site-01/data`. Neither
command writes the site key to the output. A failure can leave an incomplete
private output directory. Treat it as sensitive, never use it, and retry
with a new destination. Record the last successful backup, rehearsal time,
key version and recovery duration without recording secret values.

## Before serving again

Use a fresh restore for recovery. Run the restore as the service account or
assign the restored files to it before use. Keep the old volume available for
rollback. Point `TOOLSITE_DATA_DIR` at the new **data** subdirectory. Inject
the original `TOOLSITE_SECRET_KEY`, or, for a file-managed installation,
copy the verified raw key back into the new volume before starting.

```sh
(umask 077 && set -C && cat /secure/keys/site-01.raw > /recovery/site-01/data/.site/secret.key)
```

A successful offline rehearsal checks bytes and database structure. To
confirm application-level recovery, use the same Toolsite version in an
isolated environment with outbound traffic blocked and no production
routes. Check a known account, a sealed setting without printing it, an app
record and a local blob. Account for scheduled jobs and external integrations
before reconnecting. Keep only one active volume and one set of writers.

## Recovering PostgreSQL apps

Back up the dedicated apps server even when Toolsite itself runs in file
mode. Neither `scripts/backup.py`, a SQLite snapshot, nor a platform
migration contains PostgreSQL app rows. Use your PostgreSQL provider's
cluster backups or physical snapshots and rehearse a restore before relying
on them.

### What to preserve together

- The full apps cluster, including its roles, ownership, grants, login
  credentials, `toolsite` schema and all app schemas. The app registry
  checks PostgreSQL's numeric role IDs. A logical database dump omits
  cluster roles, and creating roles with matching names on a fresh cluster
  can give them different IDs. Choose a restore method that preserves IDs.
- The corresponding **Toolsite catalog**. It maps each app to its database
  identity. In file mode, keep the full data volume. With `DATABASE_URL`,
  back up the platform database and bucket too. Include any local SQLite
  databases and app files. A name or source bundle alone cannot reconnect
  an app to its data.
- The original `TOOLSITE_SECRET_KEY` in separate secure storage. It is
  required to derive the app logins. Also preserve a way to reconnect as
  the provisioning database owner.

### Rehearse recovery

1. Stop Toolsite and other writers to take coordinated copies, or use a
   rehearsed point-in-time procedure across the stores. Record the recovery
   point, Toolsite version and key version.
2. Restore the cluster, catalog, volume and any bucket to an isolated
   environment. Check that `TOOLSITE_APPS_DATABASE_URL` points to the
   **restored database** before starting Toolsite. An empty database can
   initialize successfully, but existing apps will fail to open because
   their schema registrations are missing.
3. Start one runner with the original site key and matching version.
   Block production routes and outbound integrations. Confirm a known
   record, a scoped read as its owner and a read as another account.
   Check existing migration versions before deploying anything.
4. If Toolsite reports a key or registered-login mismatch, keep the
   instance offline. Verify the source cluster, recovery point, role IDs
   and key version. Avoid recreating roles or editing the registry to
   force a match.

Removing an app leaves its PostgreSQL schema and roles in the cluster.
Retain those objects while any recoverable catalog or trash entry refers
to them. Include them in backup access controls and retention reviews.
