"""Package an already-built native CLI and Tauri bundle for manual review."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tarfile
import tempfile
import zipfile

ROOT = Path(__file__).resolve().parents[1]
BUNDLES = {"nsis": ("nsis", "*-setup.exe"), "deb": ("deb", "*.deb"), "dmg": ("dmg", "*.dmg")}


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def package(release_dir, output_dir, version, target, bundle):
    windows = "windows" in target
    executable = release_dir / ("devnotify.exe" if windows else "devnotify")
    if not executable.is_file():
        raise FileNotFoundError(f"CLI binary missing: {executable}")
    folder, pattern = BUNDLES[bundle]
    installers = [
        path for path in (release_dir / "bundle" / folder).glob(pattern)
        if version in path.name and path.is_file()
    ]
    if len(installers) != 1:
        raise ValueError(f"Expected one {bundle} installer for {version}, found {len(installers)}")

    output_dir.mkdir(parents=True, exist_ok=True)
    archive = output_dir / f"devnotify-cli-{version}-{target}.{'zip' if windows else 'tar.gz'}"
    notes = (
        f"DevNotify {version} ({target})\n\n"
        "Extract the archive, add the executable directory to PATH, "
        "and run devnotify --version.\n"
    )
    with tempfile.TemporaryDirectory() as temporary:
        install = Path(temporary) / "INSTALL.txt"
        install.write_text(notes, encoding="utf-8")
        files = [(executable, executable.name), (ROOT / "LICENSE", "LICENSE"), (install, "INSTALL.txt")]
        if windows:
            with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as zip_file:
                for source, name in files:
                    zip_file.write(source, name)
        else:
            with tarfile.open(archive, "w:gz") as tar:
                for source, name in files:
                    tar.add(source, arcname=name)

    import shutil
    installer = output_dir / installers[0].name
    shutil.copy2(installers[0], installer)
    manifest = {
        "version": version,
        "target": target,
        "artifacts": [{"name": path.name, "sha256": sha256(path)} for path in (archive, installer)],
    }
    (output_dir / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    return manifest


def smoke(executable):
    with tempfile.TemporaryDirectory() as temporary:
        env = os.environ.copy()
        env["DEVNOTIFY_HISTORY_DB"] = str(Path(temporary) / "history.db")
        env["DEVNOTIFY_CONFIG"] = str(Path(temporary) / "config.toml")
        for flag in ("--version", "--help"):
            subprocess.run([str(executable), flag], check=True, env=env, stdout=subprocess.DEVNULL)
        child = ["cmd", "/c", "exit", "7"] if os.name == "nt" else ["sh", "-c", "exit 7"]
        result = subprocess.run(
            [str(executable), "--no-desktop", "--no-sound", "--", *child], env=env
        )
        if result.returncode != 7:
            raise RuntimeError(f"Expected exit code 7, got {result.returncode}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bundle", choices=BUNDLES, required=True)
    args = parser.parse_args()
    metadata = json.loads(subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"], cwd=ROOT
    ))
    version = next(p["version"] for p in metadata["packages"] if p["name"] == "devnotify-cli")
    rust = subprocess.check_output(["rustc", "-vV"], text=True)
    target = next(line.split(": ", 1)[1] for line in rust.splitlines() if line.startswith("host: "))
    target_dir = Path(metadata["target_directory"])
    release = target_dir / "release"
    smoke(release / ("devnotify.exe" if "windows" in target else "devnotify"))
    output = target_dir / "distribution" / "multi" / version / target
    print(json.dumps(package(release, output, version, target, args.bundle), indent=2))
    print(f"Artifacts: {output}")


if __name__ == "__main__":
    main()
