"""Build the Toolsite local marketplace, optionally bound to one installation."""

import argparse
import json
import re
from pathlib import Path
from urllib.parse import urlsplit
from zipfile import ZIP_DEFLATED, ZipFile, ZipInfo

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
PLUGIN = Path("plugins/toolsite")
MARKETPLACE = ".agents/plugins/marketplace.json"


def origin(value):
    """Accept only a plain HTTPS site or its Connect AI publishing URL."""
    error = argparse.ArgumentTypeError(
        "Use your own HTTPS hostname, e.g. https://tools.example.com/mcp"
    )
    if not value.isascii() or any(ord(c) <= 32 or c in "?#" for c in value):
        raise error
    try:
        parsed = urlsplit(value)
        port = parsed.port
    except ValueError:
        raise error from None
    host = parsed.hostname or ""
    label = r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?"
    if (
        parsed.scheme != "https"
        or parsed.path not in ("", "/", "/mcp")
        or not re.fullmatch(r"[a-zA-Z0-9.-]+(?::[0-9]+)?", parsed.netloc)
        or port == 0
        or len(host) > 253
        or "." not in host
        or not re.match("[a-z]", host.rsplit(".", 1)[1])
        or not all(re.fullmatch(label, part) for part in host.split("."))
        or host.endswith(".localhost")
        or host in ("toolsite.ai", "www.toolsite.ai", "docs.toolsite.ai")
    ):
        raise error
    return "https://" + parsed.netloc.lower()


def mcp_config(site):
    return {
        "$schema": "https://agent-plugins.org/schemas/1.0.0/mcp.schema.json",
        "mcpServers": {
            "toolsite": {
                "type": "streamable-http",
                "url": site + "/mcp",
            }
        },
    }


def encode(data):
    return (json.dumps(data, indent=2) + "\n").encode()


def build(output, site=None, plugin_only=False):
    manifest = json.loads((HERE / PLUGIN / "plugin.json").read_bytes())
    metadata = manifest["extensions"]["com.openai"]
    skill = Path(metadata["onboardingSkill"])
    metadata["interface"].update(composerIcon="./assets/icon.png", logo="./assets/logo.png")
    files = {
        "plugin.json": encode(manifest),
        skill.as_posix(): (HERE / PLUGIN / skill).read_bytes(),
        "assets/icon.png": (ROOT / "assets/brand/icon.png").read_bytes(),
        "assets/logo.png": (ROOT / "assets/brand/avatar.png").read_bytes(),
        "LICENSE": (ROOT / "LICENSE").read_bytes(),
        "APPLICATION-EXCEPTION.md": (ROOT / "APPLICATION-EXCEPTION.md").read_bytes(),
    }
    if site:
        files["mcp.json"] = encode(mcp_config(site))
    if not plugin_only:
        files = {(PLUGIN / path).as_posix(): data for path, data in files.items()}
        files[MARKETPLACE] = (HERE / MARKETPLACE).read_bytes()
    output.parent.mkdir(parents=True, exist_ok=True)
    with ZipFile(output, "w") as archive:
        for name, data in sorted(files.items()):
            info = ZipInfo(name)
            info.external_attr = 0o100644 << 16
            archive.writestr(info, data, compress_type=ZIP_DEFLATED)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, help="destination .zip file")
    parser.add_argument("--site", type=origin, help="HTTPS Toolsite origin or Connect AI URL")
    parser.add_argument("--plugin-only", action="store_true", help="omit the local marketplace wrapper")
    args = parser.parse_args()
    if args.output.suffix != ".zip":
        parser.error("Provide a .zip destination")
    build(args.output, args.site, args.plugin_only)
