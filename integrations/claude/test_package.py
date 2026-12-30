"""Run with python3 -B test_package.py."""

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from zipfile import ZipFile

HERE = Path(__file__).resolve().parent


class ClaudePackageTest(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.output = Path(directory.name) / "plugin.zip"

    def package(self, *args):
        return subprocess.run(
            [sys.executable, str(HERE / "package.py"), *args],
            cwd=self.output.parent,
            capture_output=True,
            text=True,
        )

    def test_build_is_reproducible_and_has_no_connector(self):
        result = self.package("--output", str(self.output))
        self.assertEqual(result.returncode, 0, result.stderr)
        first = self.output.read_bytes()
        result = self.package("--output", str(self.output))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(self.output.read_bytes(), first)
        with ZipFile(self.output) as archive:
            self.assertNotIn(".mcp.json", archive.namelist())
            manifest = json.loads(archive.read(".claude-plugin/plugin.json"))
            self.assertEqual(manifest["name"], "toolsite")
            self.assertNotIn("mcpServers", manifest)
            for name in ("setup", "publish"):
                skill = archive.read(f"skills/{name}/SKILL.md").decode()
                self.assertTrue(skill.startswith(f"---\nname: {name}\n"))

    def test_team_connector(self):
        result = self.package("--output", str(self.output), "--url", "https://Tools.example.com:443/mcp")
        self.assertEqual(result.returncode, 0, result.stderr)
        with ZipFile(self.output) as archive:
            self.assertEqual(
                json.loads(archive.read(".mcp.json")),
                {"mcpServers": {"toolsite": {"type": "http", "url": "https://tools.example.com/mcp"}}},
            )

    def test_team_build_requires_own_output_and_valid_url(self):
        result = self.package("--url", "https://tools.example.com/mcp")
        self.assertEqual(result.returncode, 2)
        for url in (
            "https://toolsite.ai/mcp",
            "https://docs.toolsite.ai/mcp",
            "https://localhost/mcp",
            "https://127.0.0.1/mcp",
            "http://host.example.com/mcp",
            "https://host.example.com:8080/mcp",
            "https://user@host.example.com/mcp",
            "https://host.example.com/mcp?token=example",
            "https://host.example.com/app/mcp",
        ):
            with self.subTest(url=url):
                result = self.package("--url", url, "--output", str(self.output))
                self.assertEqual(result.returncode, 2)
                self.assertFalse(self.output.exists())


if __name__ == "__main__":
    unittest.main()
