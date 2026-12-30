#!/usr/bin/env python3
"""Build and validate the Toolsite release downloads. Requires Python 3.11+."""
import argparse
import hashlib
import json
import os
import platform
import re
import shutil
import subprocess
import tarfile
import tempfile
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DIST = ROOT / "dist"
NOTICES = ("LICENSE", "APPLICATION-EXCEPTION.md", "LICENSING.md", "LICENSE-MIT")
UNIX = ("linux-amd64", "linux-arm64", "macos-amd64", "macos-arm64")
TARGETS = {"server": UNIX, "cli": (*UNIX, "windows-amd64")}


def version():
    versions = {tomllib.loads((ROOT / path).read_text())["package"]["version"]
                for path in ("Cargo.toml", "cli/Cargo.toml")}
    if len(versions) != 1:
        raise SystemExit("Server and CLI versions must match")
    tag = "v" + versions.pop()
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", tag):
        raise SystemExit("Expected a stable version")
    if os.getenv("GITHUB_REF_TYPE") == "tag" and os.getenv("GITHUB_REF_NAME") != tag:
        raise SystemExit(f"Release tag must match {tag}")
    return tag


def archive_name(product, target):
    extension = "zip" if target.startswith("windows-") else "tar.gz"
    return f"toolsite-{product}-{version()}-{target}.{extension}"


def npm_name(target):
    return f"toolsite-npm-{version()}-{target}.tgz"


def package_npm(stage, target, name):
    system, arch = target.split("-")
    manifest = {
        "name": "toolsite-cli",
        "version": version()[1:],
        "private": True,
        "license": "AGPL-3.0-only",
        "os": [{"macos": "darwin", "windows": "win32"}.get(system, system)],
        "cpu": ["x64" if arch == "amd64" else arch],
        "bin": {"toolsite": "./toolsite.cjs"},
    }
    (stage / "package.json").write_text(json.dumps(manifest))
    shutil.copyfile(ROOT / "deploy/npm/toolsite.cjs", stage / "toolsite.cjs")
    with tarfile.open(DIST / npm_name(target), "w:gz") as archive:
        for file in (*NOTICES, "package.json", "toolsite.cjs", name):
            with (stage / file).open("rb") as stream:
                info = archive.gettarinfo(fileobj=stream, arcname=f"package/{file}")
                info.mode = 0o755 if file in (name, "toolsite.cjs") else 0o644
                archive.addfile(info, stream)


def package(product, target):
    system = {"darwin": "macos"}.get(platform.system().lower(), platform.system().lower())
    machine = platform.machine().lower()
    cpu = {"x86_64": "amd64", "aarch64": "arm64"}.get(machine, machine)
    if target != f"{system}-{cpu}" or target not in TARGETS[product]:
        raise SystemExit(f"Cannot package {product} for {target} on {system}-{cpu}")
    server = product == "server"
    suffix = ".exe" if system == "windows" else ""
    binary = (ROOT if server else ROOT / "cli") / "target/release" / ("toolsite" + suffix)
    name = ("toolsite-server" if server else "toolsite") + suffix
    DIST.mkdir(exist_ok=True)
    output = DIST / archive_name(product, target)
    with tempfile.TemporaryDirectory() as folder:
        stage = Path(folder)
        shutil.copy2(binary, stage / name)
        for notice in NOTICES:
            shutil.copyfile(ROOT / notice, stage / notice)
        if server:
            for notice in ("assets/fonts/OFL.txt", "assets/fonts/Inter-OFL.txt",
                           "examples/mqtt-broker/rumqttd/LICENSE", "examples/mqtt-broker/rumqttd/NOTICE"):
                (stage / notice).parent.mkdir(exist_ok=True, parents=True)
                shutil.copyfile(ROOT / notice, stage / notice)
        files = sorted(p for p in stage.rglob("*") if p.is_file())
        if suffix:
            with zipfile.ZipFile(output, "w", zipfile.ZIP_DEFLATED) as archive:
                for file in files:
                    archive.write(file, file.relative_to(stage))
        else:
            with tarfile.open(output, "w:gz") as archive:
                for file in files:
                    archive.add(file, arcname=file.relative_to(stage))
        # Test exactly the bytes and executable permissions users will receive.
        extracted = stage / "unpacked"
        shutil.unpack_archive(output, extracted)
        exe = extracted / name
        actual = subprocess.check_output([exe, "--version"], text=True, cwd=extracted).strip()
        if actual != f"toolsite {version()[1:]}":
            raise SystemExit(f"Unexpected executable version: {actual}")
        if server:
            subprocess.run([exe, "user", "list"], cwd=extracted, check=True,
                           env={**os.environ, "TOOLSITE_DATA_DIR": str(stage / "data"),
                                "DATABASE_URL": ""})
        else:
            package_npm(stage, target, name)
            subprocess.run([exe, "init", "demo", "--handler"], cwd=extracted, check=True)
            if (extracted / "demo/TOOLSITE-MIT.txt").read_bytes() != (ROOT / "LICENSE-MIT").read_bytes():
                raise SystemExit("Starter license missing")
    print(output.name)


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def formula(repo):
    tag = version()
    lines = [
        "class Toolsite < Formula", '  desc "Publish apps from the command line"',
        f'  homepage "https://github.com/{repo}"', f'  version "{tag[1:]}"',
        '  license "AGPL-3.0-only"', "",
    ]
    for system in ("macos", "linux"):
        lines.append(f"  on_{system} do")
        if system == "linux":
            lines.append('    depends_on "openssl@3"')
        for cpu, arch in (("arm", "arm64"), ("intel", "amd64")):
            name = archive_name("cli", f"{system}-{arch}")
            lines.extend([f"    on_{cpu} do",
                          f'      url "https://github.com/{repo}/releases/download/{tag}/{name}"',
                          f'      sha256 "{sha256(DIST / name)}"', "    end"])
        lines.extend(["  end", ""])
    lines.extend(["  def install", '    bin.install "toolsite"', "  end", "",
                  "  test do", '    system bin/"toolsite", "--version"', "  end", "end", ""])
    return "\n".join(lines)


def finish(repo):
    if not re.fullmatch(r"[\w.-]+/[\w.-]+", repo):
        raise SystemExit("Expected GitHub owner/repository")
    expected = {archive_name(product, target) for product, targets in TARGETS.items() for target in targets}
    expected.update(npm_name(target) for target in TARGETS["cli"])
    expected.update(("toolsite-server.spdx.json", "toolsite-cli.spdx.json", "compose.yml",
                     f"toolsite-{version()[1:]}.tgz"))
    found = {p.name for p in DIST.iterdir() if p.is_file() and p.stat().st_size}
    if found != expected:
        raise SystemExit(f"Missing or unexpected release assets: {sorted(found ^ expected)}")
    for product in TARGETS:
        sbom = json.loads((DIST / f"toolsite-{product}.spdx.json").read_text())
        if not sbom.get("spdxVersion") or not any(p["name"] == "clap" for p in sbom["packages"]):
            raise SystemExit(f"Missing {product} Cargo dependency inventory")
    (DIST / "toolsite.rb").write_text(formula(repo))
    expected.add("toolsite.rb")
    (DIST / "SHA256SUMS").write_text("".join(f"{sha256(DIST / name)}  {name}\n" for name in sorted(expected)))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("version")
    build = commands.add_parser("package")
    build.add_argument("product", choices=TARGETS)
    build.add_argument("target")
    commands.add_parser("finish").add_argument("repository")
    args = parser.parse_args()
    if args.command == "version":
        print(version())
    elif args.command == "package":
        package(args.product, args.target)
    else:
        finish(args.repository)
