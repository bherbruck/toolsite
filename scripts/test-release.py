"""Check publication gates in a temporary directory, without publishing."""
import hashlib
import json
import os
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

import release


class ReleaseTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.dist = Path(tmp.name)
        self.enterContext(patch.object(release, "DIST", self.dist))
        self.enterContext(patch.dict(os.environ, GITHUB_REF_TYPE="branch"))
        for product, targets in release.TARGETS.items():
            for target in targets:
                (self.dist / release.archive_name(product, target)).write_text(target)
            (self.dist / f"toolsite-{product}.spdx.json").write_text(
                json.dumps({"spdxVersion": "SPDX-2.3", "packages": [{"name": "clap"}]}))
        for target in release.TARGETS["cli"]:
            (self.dist / release.npm_name(target)).write_text(target)
        (self.dist / "compose.yml").write_text("test")
        (self.dist / f"toolsite-{release.version()[1:]}.tgz").write_text("test")

    def test_wrong_tag(self):
        with patch.dict(os.environ, GITHUB_REF_TYPE="tag", GITHUB_REF_NAME="v0.0.0-extra"):
            with self.assertRaises(SystemExit):
                release.version()

    def test_missing_platform(self):
        (self.dist / release.archive_name("cli", "windows-amd64")).unlink()
        with self.assertRaises(SystemExit):
            release.finish("example/site")

    def test_unknown_asset(self):
        (self.dist / "unplanned.txt").write_text("test")
        with self.assertRaises(SystemExit):
            release.finish("example/site")

    def test_empty_inventory(self):
        (self.dist / "toolsite-server.spdx.json").write_text("{}")
        with self.assertRaises(SystemExit):
            release.finish("example/site")

    def test_download_integrity(self):
        release.finish("example/site")
        sums = (self.dist / "SHA256SUMS").read_text().splitlines()
        self.assertEqual(len(sums), 19)
        formula = (self.dist / "toolsite.rb").read_text()
        for line in sums:
            checksum, filename = line.split()
            self.assertEqual(checksum, hashlib.sha256((self.dist / filename).read_bytes()).hexdigest())
            if filename.startswith("toolsite-cli-") and filename.endswith(".tar.gz"):
                self.assertIn(f"/{release.version()}/{filename}", formula)
                self.assertIn(checksum, formula)


if __name__ == "__main__":
    unittest.main()
