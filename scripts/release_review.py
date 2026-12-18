"""Prepare and verify a local release review directory. Never uploads files."""

import argparse
import json
from pathlib import Path
import re
import shutil

from package_release import sha256

TARGETS = {
    "x86_64-pc-windows-msvc": (".zip", "-setup.exe"),
    "x86_64-unknown-linux-gnu": (".tar.gz", ".deb"),
    "aarch64-apple-darwin": (".tar.gz", ".dmg"),
    "x86_64-apple-darwin": (".tar.gz", ".dmg"),
}
VERSION = re.compile(r"\d+\.\d+\.\d+(?:-[0-9A-Za-z.-]+)?")
HASH = re.compile(r"[0-9a-f]{64}")


def read_json(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def checked_file(directory, entry):
    name = entry["name"]
    if not isinstance(name, str) or name in ("", ".", "..") or "/" in name or "\\" in name:
        raise ValueError(f"Invalid artifact name: {name!r}")
    expected = entry["sha256"]
    if not isinstance(expected, str) or not HASH.fullmatch(expected):
        raise ValueError(f"Invalid SHA-256 for {name}")
    path = directory / name
    if not path.is_file() or path.is_symlink() or sha256(path) != expected:
        raise ValueError(f"Missing or mismatched artifact: {name}")
    return path


def prepare(source, output, version, notes, targets):
    if not VERSION.fullmatch(version):
        raise ValueError("Expected a version such as 2.0.0")
    if not targets or len(set(targets)) != len(targets) or not set(targets) <= TARGETS.keys():
        raise ValueError("Invalid or duplicate targets")
    if output.exists():
        raise ValueError("Output directory already exists; choose a new directory")
    note_text = notes.read_text(encoding="utf-8-sig").strip()
    if not note_text or "<!-- FILL IN -->" in note_text:
        raise ValueError("Release notes are empty or still contain the template marker")

    files = {}
    seen_targets = set()
    for path in sorted(source.rglob("manifest.json")):
        manifest = read_json(path)
        target = manifest["target"]
        if target not in targets:
            continue
        if manifest["version"] != version or target in seen_targets:
            raise ValueError(f"Wrong version or duplicate target in {path}")
        seen_targets.add(target)
        cli_ext, installer_ext = TARGETS[target]
        entries = manifest["artifacts"]
        if len(entries) != 2:
            raise ValueError(f"Expected CLI and installer in {path}")
        cli_name = f"devnotify-cli-{version}-{target}{cli_ext}"
        kinds = []
        for entry in entries:
            artifact = checked_file(path.parent, entry)
            kind = "cli" if artifact.name == cli_name else "desktop" if artifact.name.endswith(installer_ext) else None
            if not kind or artifact.name in files:
                raise ValueError(f"Unexpected or duplicate artifact: {artifact.name}")
            kinds.append(kind)
            files[artifact.name] = (artifact, {"name": artifact.name, "sha256": entry["sha256"], "target": target, "kind": kind})
        if sorted(kinds) != ["cli", "desktop"]:
            raise ValueError(f"Expected one CLI and one desktop artifact in {path}")
    if seen_targets != set(targets):
        raise ValueError(f"Missing targets: {sorted(set(targets) - seen_targets)}")

    output.mkdir(parents=True)
    artifacts = []
    for name, (path, entry) in sorted(files.items()):
        shutil.copy2(path, output / name)
        artifacts.append(entry)
    manifest = {"version": version, "targets": sorted(targets), "artifacts": artifacts}
    (output / "release-manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    (output / "SHA256SUMS").write_bytes(
        "".join(f"{entry['sha256']}  {entry['name']}\n" for entry in artifacts).encode("utf-8")
    )
    downloads = "\n".join(
        f"- {entry['target']} · {entry['kind']} · `{entry['name']}`" for entry in artifacts
    )
    (output / "RELEASE_NOTES.md").write_text(
        f"# DevNotify {version}\n\n{note_text}\n\n## Downloads\n\n{downloads}\n\n"
        "See `SHA256SUMS` for checksums. Extract the CLI archive and add its directory to PATH.\n",
        encoding="utf-8",
    )
    verify(output)
    return output


def verify(directory):
    manifest = read_json(directory / "release-manifest.json")
    entries = manifest["artifacts"]
    if not entries:
        raise ValueError("Release manifest has no artifacts")
    names = set()
    for entry in entries:
        path = checked_file(directory, entry)
        if path.name in names:
            raise ValueError(f"Duplicate artifact: {path.name}")
        names.add(path.name)
    expected = "".join(f"{entry['sha256']}  {entry['name']}\n" for entry in entries)
    actual = (directory / "SHA256SUMS").read_text(encoding="utf-8")
    if actual != expected:
        raise ValueError("SHA256SUMS does not match the release manifest")
    return len(names)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    prep = commands.add_parser("prepare")
    prep.add_argument("--input", type=Path, required=True)
    prep.add_argument("--output", type=Path, required=True)
    prep.add_argument("--version", required=True)
    prep.add_argument("--notes", type=Path, required=True)
    prep.add_argument("--target", action="append", choices=TARGETS)
    check = commands.add_parser("verify")
    check.add_argument("directory", type=Path)
    args = parser.parse_args()
    try:
        if args.command == "prepare":
            print(prepare(args.input, args.output, args.version, args.notes, args.target or list(TARGETS)))
        else:
            print(f"Verified {verify(args.directory)} artifacts")
    except (OSError, ValueError, KeyError, TypeError) as error:
        parser.exit(1, f"Release review failed: {error}\n")


if __name__ == "__main__":
    main()
