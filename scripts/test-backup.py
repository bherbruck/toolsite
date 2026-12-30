"""Run the recovery commands on synthetic volumes, with a clean environment."""

import base64
from contextlib import closing
import os
from pathlib import Path
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import unittest

SCRIPT = Path(__file__).with_name("backup.py")
KEY = b"synthetic-key-00" * 2
ENCODED = base64.b64encode(KEY).decode()


class Recovery(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        root = Path(work.name)
        self.volume, self.backup, self.restore = root / "volume", root / "backup", root / "restore"
        self.escrow = root / "escrow"
        self.escrow.write_bytes(KEY)
        self.site = self.volume / ".site"
        self.site.mkdir(parents=True)
        (self.site / "secret.key").write_bytes(KEY)
        self.app = self.volume / "demo" / "nested"
        (self.app / ".blobs/data").mkdir(parents=True)
        (self.app / ".blobs/data/data.db").write_bytes(b"ordinary blob")
        (self.volume / ".trash").mkdir()
        (self.volume / "private-name.notes").write_text("private-text")
        for path in [self.site / "auth.db", self.site / "oauth.db", self.app / "data.db"]:
            with closing(sqlite3.connect(path)) as conn:
                conn.execute("CREATE TABLE t AS SELECT 42 AS n")
                conn.commit()

    def command(self, action="backup", *, success=True, env=None, key=True, stopped=True, dest=None):
        source, target = (self.volume, self.backup) if action == "backup" else (self.backup, self.restore)
        args = [sys.executable, SCRIPT, action, source, dest or target]
        if stopped and action == "backup":
            args.append("--stopped")
        if key:
            args.extend(["--key-file", self.escrow])
        result = subprocess.run(args, env=env or {}, capture_output=True, text=True)
        output = result.stdout + result.stderr
        for private in (KEY.decode(), ENCODED, "private-name", "private-text"):
            self.assertNotIn(private, output)
        self.assertNotIn("Traceback", output)
        self.assertEqual(result.returncode == 0, success, output)
        return output

    def test_round_trip_preserves_files_and_empty_directories_without_the_key(self):
        self.command()
        self.assertIn("3 SQLite", self.command("restore"))
        self.assertEqual((self.site / "secret.key").read_bytes(), KEY)
        for target in [self.backup, self.restore]:
            root = target / "data"
            self.assertFalse((root / ".site/secret.key").exists())
            self.assertTrue((root / ".trash").is_dir())
            self.assertEqual((root / "demo/nested/.blobs/data/data.db").read_bytes(), b"ordinary blob")
            self.assertEqual((root / "private-name.notes").read_text(), "private-text")
            for path in [target, *target.rglob("*")]:
                self.assertFalse(path.stat().st_mode & 0o077)
            with closing(sqlite3.connect(root / "demo/nested/data.db")) as db:
                self.assertEqual(db.execute("SELECT n FROM t").fetchone(), (42,))
        self.command(success=False)
        self.command("restore", success=False)
        self.assertEqual((self.restore / "data/private-name.notes").read_text(), "private-text")

    def test_environment_key(self):
        (self.site / "secret.key").unlink()
        self.command(success=False)
        env = {"TOOLSITE_SECRET_KEY": ENCODED}
        self.command(key=False, env=env)
        self.command("restore", key=False, env=env)

    def test_uncheckpointed_wal_is_preserved(self):
        # Freeze the files of a synthetic database before its last
        # connection closes. No connection ever opens the frozen volume.
        fixture = self.volume.parent / "fixture"
        fixture.mkdir()
        with closing(sqlite3.connect(fixture / "data.db")) as db:
            db.execute("PRAGMA journal_mode=WAL")
            db.execute("CREATE TABLE t AS SELECT 123 AS n")
            db.commit()
            for file in fixture.iterdir():
                shutil.copyfile(file, self.app / file.name)
        self.assertTrue((self.app / "data.db-wal").exists())
        self.command()
        self.command("restore")
        with closing(sqlite3.connect(self.restore / "data/demo/nested/data.db")) as db:
            self.assertEqual(db.execute("SELECT n FROM t").fetchone(), (123,))

    def test_refuse_missing_or_different_key(self):
        self.command(key=False, success=False)
        self.escrow.write_bytes(b"x" * 32)
        self.command(success=False)
        self.escrow.write_bytes(KEY)
        self.command()
        self.escrow.write_bytes(b"x" * 32)
        self.command("restore", success=False)
        self.assertFalse(self.restore.exists())

    def test_refuse_unsupported_storage_and_unsafe_paths(self):
        self.command(stopped=False, success=False)
        for setting in ("DATABASE_URL", "TOOLSITE_DATABASE_URL", "TOOLSITE_APPS_DATABASE_URL"):
            self.command(env={setting: "private-text"}, success=False)
        self.command(env={"BUCKET": "private-text"}, success=False)
        self.command(dest=self.volume / "child", success=False)
        link = self.volume / "private-name"
        link.symlink_to(self.escrow)
        self.command(success=False)
        link.unlink()
        os.link(self.site / "secret.key", link)
        self.command(success=False)
        link.unlink()
        (self.site / "migrated-to-postgres").touch()
        self.command(success=False)
        self.assertFalse(self.backup.exists())

    def test_reject_changed_backup(self):
        self.command()
        (self.backup / "data/private-name.notes").write_text("changed")
        self.command("restore", success=False)
        self.assertFalse(self.restore.exists())

    def test_do_not_publish_failed_sqlite_restore(self):
        (self.app / "data.db").write_bytes(b"private-text")
        self.command()
        self.assertIn("SQLite", self.command("restore", success=False))
        self.assertFalse((self.restore / "data").exists())


if __name__ == "__main__":
    unittest.main()
