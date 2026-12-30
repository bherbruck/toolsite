#!/usr/bin/env python3
"""Offline recovery for a stopped, local-only file-mode site. See docs/backup.md."""

import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import sqlite3
import stat
import sys
import tempfile
from contextlib import closing

KEY = Path(".site/secret.key")
EXTERNAL = ("TOOLSITE_APPS_DATABASE_URL", "TOOLSITE_DATABASE_URL", "DATABASE_URL", "TOOLSITE_BLOB_S3_ENDPOINT", "TOOLSITE_BLOB_S3_BUCKET", "ENDPOINT", "BUCKET")


class Refusal(Exception):
    pass


def plain_file(path):
    info = path.lstat()
    if not stat.S_ISREG(info.st_mode) or info.st_nlink != 1:
        raise Refusal("only plain files without links are supported")


def raw_key(path):
    plain_file(path)
    with path.open("rb") as stream:
        return stream.read(33)


def key_fingerprint(source, key_file, backup):
    configured = os.environ.get("TOOLSITE_SECRET_KEY") or None
    if key_file is not None:
        if configured is not None or key_file.resolve().is_relative_to(source):
            raise Refusal("use a separate key file outside the source without TOOLSITE_SECRET_KEY")
        key = raw_key(key_file)
    elif configured is not None:
        try:
            key = base64.b64decode(configured.strip(), validate=True)
        except ValueError:
            raise Refusal("invalid TOOLSITE_SECRET_KEY") from None
    else:
        raise Refusal("supply the escrowed --key-file or TOOLSITE_SECRET_KEY")
    if len(key) != 32:
        raise Refusal("expected a 32-byte site key")
    if backup:
        if os.path.lexists(source / KEY):
            if raw_key(source / KEY) != key:
                raise Refusal("site key and escrow disagree, reconcile the keys before backup")
        elif configured is None:
            raise Refusal("no file key to compare, provide the configured TOOLSITE_SECRET_KEY")
    return hashlib.sha256(key).hexdigest()


def digest(path):
    with path.open("rb") as stream:
        result = hashlib.sha256()
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            result.update(chunk)
        return result.hexdigest()


def inventory(root, backup=False):
    """Record directories too. Never use names from a saved manifest as paths."""
    if not stat.S_ISDIR(root.lstat().st_mode):
        raise Refusal("expected a data directory")
    entries = {}

    def visit(directory):
        for path in directory.iterdir():
            rel = path.relative_to(root)
            if rel == Path(".site/migrated-to-postgres"):
                raise Refusal("this volume was migrated to Postgres")
            if rel == KEY:
                if backup:
                    continue
                raise Refusal("the backup must not contain the site key")
            if stat.S_ISDIR(path.lstat().st_mode):
                if backup and rel == Path("lost+found"):
                    continue
                entries[str(rel)] = None
                visit(path)
            else:
                plain_file(path)
                entries[str(rel)] = digest(path)

    visit(root)
    if not entries.get(".site/auth.db"):
        raise Refusal("expected a file-mode site with .site/auth.db")
    return entries


def check_databases(root, entries):
    count = 0
    for name in entries:
        if name not in (".site/auth.db", ".site/oauth.db") and not re.fullmatch(r"(?:[A-Za-z0-9_-]+/)+data\.db", name):
            continue
        path = root / name
        if not path.stat().st_size:
            raise Refusal("empty SQLite database")
        # SQLite can touch WAL shared memory even in read-only mode. Only
        # open the disposable restore copy, never the volume or backup.
        with closing(sqlite3.connect(path.as_uri() + "?mode=ro", uri=True)) as db:
            if db.execute("PRAGMA integrity_check").fetchone() != ("ok",):
                raise Refusal("SQLite integrity check failed")
        count += 1
    return count


def run(args):
    backup = args.command == "backup"
    if backup and not args.stopped:
        raise Refusal("stop all writers first, then pass --stopped")
    if any(os.environ.get(name) for name in EXTERNAL):
        raise Refusal("only local file mode without Postgres or bucket settings is supported")
    source = args.source.resolve(strict=True)
    target = args.destination
    if os.path.lexists(target) or target.resolve().is_relative_to(source):
        raise Refusal("use a new destination outside the source")
    root = source if backup else source / "data"
    entries = inventory(root, backup)
    fingerprint = key_fingerprint(source, args.key_file, backup)
    manifest = {"version": 1, "key_sha256": fingerprint, "entries": entries}
    if not backup:
        saved = source / "manifest.json"
        plain_file(saved)
        if json.loads(saved.read_text(encoding="utf-8")) != manifest:
            raise Refusal("inventory or site key does not match the backup")

    target.mkdir(mode=0o700)
    with tempfile.TemporaryDirectory(dir=target) as staging:
        stage = Path(staging).resolve()
        for name, checksum in entries.items():
            if checksum is None:
                (stage / name).mkdir()
            else:
                shutil.copyfile(root / name, stage / name)
        if inventory(stage) != entries:
            raise Refusal("copy verification failed")
        if backup:
            with (target / "manifest.json").open("x", encoding="utf-8") as out:
                json.dump(manifest, out, sort_keys=True)
        else:
            count = check_databases(stage, entries)
        stage.rename(target / "data")

    if backup:
        print("Backup verified. Retain the separate key and rehearse a restore.")
    else:
        print(f"Restore verified, {count} SQLite databases checked. Provision the original site key before startup.")


def main():
    os.umask(0o077)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("command", choices=("backup", "restore"))
    parser.add_argument("source", type=Path)
    parser.add_argument("destination", type=Path)
    parser.add_argument("--stopped", action="store_true", help="confirm all writers stopped for backup")
    parser.add_argument("--key-file", type=Path, help="separately stored raw 32-byte key, otherwise use TOOLSITE_SECRET_KEY")
    try:
        run(parser.parse_args())
    except Refusal as error:
        sys.exit(f"Refused: {error}")
    except sqlite3.Error:
        sys.exit("SQLite could not verify a restored database")
    except (OSError, ValueError, RecursionError):
        sys.exit("Failed to read or write the recovery files. Check paths, permissions, space and manifest.")


if __name__ == "__main__":
    main()
