"""Install a private npm rehearsal package and test the native CLI on this host."""

import argparse
import os
from pathlib import Path
import shutil
import subprocess
import tempfile

from package_npm import build
from release_review import read_json


def smoke(source):
    manifests = list(source.rglob("manifest.json"))
    if len(manifests) != 1:
        raise ValueError("Expected exactly one platform manifest")
    manifest = read_json(manifests[0])
    npm = shutil.which("npm")
    if not npm:
        raise RuntimeError("npm is required")
    with tempfile.TemporaryDirectory() as temporary:
        root = Path(temporary)
        tarball = build(source, root / "package", manifest["version"], [manifest["target"]])
        prefix = root / "install"
        subprocess.run([npm, "install", "--global", "--prefix", str(prefix), "--offline",
                        "--no-audit", "--no-fund", str(tarball)], check=True)
        command = prefix / ("devnotify.cmd" if os.name == "nt" else "bin/devnotify")
        env = os.environ.copy()
        env["DEVNOTIFY_HISTORY_DB"] = str(root / "history.db")
        env["DEVNOTIFY_CONFIG"] = str(root / "config.toml")
        version = subprocess.check_output([str(command), "--version"], text=True, env=env)
        if f"devnotify {manifest['version']}" not in version:
            raise RuntimeError(f"Unexpected version: {version}")
        subprocess.run([str(command), "--help"], check=True, env=env, stdout=subprocess.DEVNULL)
        child = ["cmd", "/c", "exit", "7"] if os.name == "nt" else ["sh", "-c", "exit 7"]
        result = subprocess.run([str(command), "--no-desktop", "--no-sound", "--", *child], env=env)
        if result.returncode != 7:
            raise RuntimeError(f"Expected exit code 7, got {result.returncode}")
        print(version.strip())


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", type=Path, required=True)
    smoke(parser.parse_args().input)
