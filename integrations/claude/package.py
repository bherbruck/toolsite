"""Build a reproducible Claude plugin, optionally pinned to one Toolsite server."""

import argparse
import json
import re
from pathlib import Path
from zipfile import ZipFile, ZipInfo

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
DEFAULT = HERE / "toolsite.zip"
FILES = {
    ".claude-plugin/icon.png": ROOT / "assets/brand/icon.png",
    "README.md": HERE / "README.md",
    "LICENSE": ROOT / "LICENSE",
    "APPLICATION-EXCEPTION.md": ROOT / "APPLICATION-EXCEPTION.md",
}
for name in (".claude-plugin/plugin.json", "skills/setup/SKILL.md", "skills/publish/SKILL.md"):
    FILES[name] = HERE / "plugin" / name


def endpoint(url):
    # Accept only a DNS hostname and the site-wide MCP path. No credentials or parameters.
    match = re.fullmatch(r"https://([A-Za-z0-9.-]{1,253})(?::443)?/mcp", url)
    host = match[1].lower() if match else ""
    labels = host.split(".")
    if (
        len(labels) < 2
        or not labels[-1].isalpha()
        or labels[-1] in ("local", "localhost")
        or host in ("toolsite.ai", "www.toolsite.ai", "docs.toolsite.ai")
        or not all(re.fullmatch(r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?", x) for x in labels)
    ):
        raise argparse.ArgumentTypeError("Expected your own https://tools.example.com/mcp URL")
    return f"https://{host}/mcp"


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--url", type=endpoint, help="Your Toolsite HTTPS connector URL")
    parser.add_argument("--output", type=Path, default=DEFAULT)
    args = parser.parse_args(argv)
    if args.url and args.output.resolve() == DEFAULT:
        parser.error("Supply a separate --output path for your private plugin")
    if args.output.suffix != ".zip":
        parser.error("--output must end in .zip")

    files = {name: path.read_bytes() for name, path in FILES.items()}
    if args.url:
        config = {"mcpServers": {"toolsite": {"type": "http", "url": args.url}}}
        files[".mcp.json"] = (json.dumps(config, indent=2) + "\n").encode()

    with ZipFile(args.output, "w") as archive:
        for name, data in sorted(files.items()):
            info = ZipInfo(name)
            info.create_system = 3
            info.external_attr = 0o100644 << 16
            archive.writestr(info, data)


if __name__ == "__main__":
    main()
