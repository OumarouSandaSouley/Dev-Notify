"""Build a local npm tarball from verified native CLI release artifacts."""

import argparse
import json
from pathlib import Path
import shutil
import tarfile
import zipfile

from release_review import TARGETS, VERSION, checked_file, read_json

ROOT = Path(__file__).resolve().parents[1]
TEMPLATE = ROOT / "packaging" / "npm"


def copy_binary(archive, destination, windows):
    name = "devnotify.exe" if windows else "devnotify"
    if windows:
        with zipfile.ZipFile(archive) as source:
            matches = [entry for entry in source.infolist() if entry.filename == name and not entry.is_dir()]
            if len(matches) != 1:
                raise ValueError(f"Expected exactly one {name} in {archive}")
            with source.open(matches[0]) as binary, destination.open("wb") as output:
                shutil.copyfileobj(binary, output)
    else:
        with tarfile.open(archive, "r:gz") as source:
            matches = [entry for entry in source.getmembers() if entry.name == name and entry.isfile()]
            if len(matches) != 1:
                raise ValueError(f"Expected exactly one {name} in {archive}")
            with source.extractfile(matches[0]) as binary, destination.open("wb") as output:
                shutil.copyfileobj(binary, output)
    destination.chmod(0o755)


def build(source, output, version, targets):
    if not VERSION.fullmatch(version):
        raise ValueError("Expected a version such as 2.0.0")
    if not targets or len(set(targets)) != len(targets) or not set(targets) <= TARGETS.keys():
        raise ValueError("Invalid or duplicate targets")
    if output.exists():
        raise ValueError("Output directory already exists")
    archives = {}
    for manifest_path in sorted(source.rglob("manifest.json")):
        manifest = read_json(manifest_path)
        target = manifest["target"]
        if target not in targets:
            continue
        if manifest["version"] != version or target in archives:
            raise ValueError(f"Wrong version or duplicate target in {manifest_path}")
        expected = f"devnotify-cli-{version}-{target}{TARGETS[target][0]}"
        entries = [entry for entry in manifest["artifacts"] if entry["name"] == expected]
        if len(entries) != 1:
            raise ValueError(f"Expected one CLI archive in {manifest_path}")
        archives[target] = checked_file(manifest_path.parent, entries[0])
    if set(archives) != set(targets):
        raise ValueError(f"Missing targets: {sorted(set(targets) - set(archives))}")

    output.mkdir(parents=True)
    package = output / "package"
    package.mkdir()
    for name in ("README.md", "targets.cjs"):
        shutil.copy2(TEMPLATE / name, package / name)
    (package / "bin").mkdir()
    # A Unix shebang must use LF even if the checkout uses CRLF on Windows.
    launcher = (TEMPLATE / "bin" / "devnotify.cjs").read_text(encoding="utf-8")
    (package / "bin" / "devnotify.cjs").write_bytes(launcher.encode("utf-8"))
    shutil.copy2(ROOT / "LICENSE", package / "LICENSE")
    metadata = read_json(TEMPLATE / "package.json")
    metadata["version"] = version
    if set(targets) != TARGETS.keys():
        metadata["private"] = True
    (package / "package.json").write_text(json.dumps(metadata, indent=2) + "\n", encoding="utf-8")
    for target, archive in sorted(archives.items()):
        directory = package / "vendor" / target
        directory.mkdir(parents=True)
        windows = "windows" in target
        copy_binary(archive, directory / ("devnotify.exe" if windows else "devnotify"), windows)

    archive_name = metadata["name"].lstrip("@").replace("/", "-")
    tarball = output / f"{archive_name}-{version}.tgz"
    with tarfile.open(tarball, "w:gz") as tar:
        for path in sorted(package.rglob("*")):
            if not path.is_file():
                continue
            relative = path.relative_to(package)
            info = tar.gettarinfo(str(path), arcname=f"package/{relative.as_posix()}")
            # Preserve executable permissions even when building on Windows.
            info.mode = 0o755 if relative.parts[0] in ("bin", "vendor") else 0o644
            with path.open("rb") as source_file:
                tar.addfile(info, source_file)
    return tarball


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--input", type=Path, required=True, help="Release artifact directory")
    parser.add_argument("--output", type=Path, required=True, help="New output directory")
    parser.add_argument("--version", required=True)
    parser.add_argument("--target", action="append", choices=TARGETS, help="Limit to targets for a private local test")
    args = parser.parse_args()
    print(build(args.input, args.output, args.version, args.target or list(TARGETS)))


if __name__ == "__main__":
    main()
