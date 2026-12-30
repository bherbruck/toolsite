"""Rebuild the Antigravity download or check it against its sources."""

import argparse
from io import BytesIO
from pathlib import Path
from zipfile import ZipFile, ZipInfo

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
DOWNLOAD = HERE / "toolsite.zip"
FILES = {
    "LICENSE": ROOT / "LICENSE",
    "APPLICATION-EXCEPTION.md": ROOT / "APPLICATION-EXCEPTION.md",
    "README.md": HERE / "README.md",
}
for name in ("plugin.json", "mcp_config.json", "assets/icon.svg", "skills/toolsite/SKILL.md"):
    FILES[name] = HERE / "antigravity" / name


def build():
    output = BytesIO()
    with ZipFile(output, "w") as archive:
        for name, path in sorted(FILES.items()):
            info = ZipInfo(f"toolsite/{name}")
            info.create_system = 3
            info.external_attr = 0o100644 << 16
            archive.writestr(info, path.read_bytes())
    return output.getvalue()


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Fail on a stale download")
    args = parser.parse_args()
    data = build()
    if args.check:
        if not DOWNLOAD.is_file() or data != DOWNLOAD.read_bytes():
            parser.error("Rebuild the download with python3 integrations/google/package.py")
    else:
        DOWNLOAD.write_bytes(data)
