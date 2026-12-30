"""Offline packaging checks for the desktop integration."""

import argparse
import json
import tempfile
import unittest
from pathlib import Path
from zipfile import ZipFile

import package


class ChatGPTPlugin(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.path = Path(folder.name) / "toolsite.zip"

    def test_setup_only(self):
        package.build(self.path)
        first = self.path.read_bytes()
        self.assertEqual(first, (package.HERE / "toolsite.zip").read_bytes())
        package.build(self.path)
        self.assertEqual(first, self.path.read_bytes())
        with ZipFile(self.path) as archive:
            marketplace = json.loads(archive.read(package.MARKETPLACE))
            entry, = marketplace["plugins"]
            root = Path(entry["source"]["path"])
            manifest = json.loads(archive.read((root / "plugin.json").as_posix()))
            self.assertEqual(entry["name"], manifest["name"])
            meta = manifest["extensions"]["com.openai"]
            for asset in ("composerIcon", "logo"):
                data = archive.read((root / meta["interface"][asset]).as_posix())
                self.assertTrue(data.startswith(b"\x89PNG"))
            skill = archive.read((root / meta["onboardingSkill"]).as_posix())
            self.assertIn(b"https://toolsite.ai/start.md", skill)
            self.assertFalse(any(name.endswith("mcp.json") for name in archive.namelist()))

    def test_team_connector(self):
        url = "https://tools.example.com:8443/mcp"
        for standalone in (False, True):
            package.build(self.path, package.origin(url), standalone)
            with ZipFile(self.path) as archive:
                self.assertEqual(package.MARKETPLACE in archive.namelist(), not standalone)
                prefix = "" if standalone else "plugins/toolsite/"
                config = json.loads(archive.read(prefix + "mcp.json"))
                self.assertEqual(config["mcpServers"], {
                    "toolsite": {"type": "streamable-http", "url": url}
                })

    def test_invalid_addresses(self):
        for value in (
            "https://toolsite.ai", "https://docs.toolsite.ai/mcp", "http://tools.example.com",
            "https://localhost", "https://127.0.0.1/mcp", "https://name:password@tools.example.com",
            "https://tools.example.com/path", "https://tools.example.com/mcp?token=secret",
            "https://tools.example.com/#secret", "https://tools.example.com:99999",
            "https://tools.example.com\n", "https://tools.example.com\\other",
        ):
            with self.subTest(value=value), self.assertRaises(argparse.ArgumentTypeError):
                package.origin(value)
