# Manual multi-platform release builds

The **Release builds** GitHub Actions workflow builds and tests artifacts for
manual review. It runs only on `workflow_dispatch`; pushes and tags do not
publish or build releases automatically.

## Run the workflow

After the workflow is present on the default branch, open Actions → Release
builds → Run workflow and select the desired branch. Each platform runs
independently. Download its `devnotify-<platform>` artifact from the run.
Artifacts are retained for 14 days and are not published to package registries.

| Runner | CLI archive | Desktop bundle |
|---|---|---|
| Windows x64 | ZIP | NSIS setup |
| Ubuntu 24.04 x64 | tar.gz | Debian package |
| macOS ARM64 | tar.gz | DMG |
| macOS Intel | tar.gz | DMG |

Availability of hosted runners depends on the repository and GitHub plan.
Each job runs CLI/core tests, builds the CLI and desktop bundle, smoke-tests
the CLI and includes a SHA-256 manifest. The desktop bundles require the
platform's runtime dependencies. macOS signing and notarization are not
configured for this build.

## Local packaging

Build the CLI in release mode and the matching Tauri bundle on a native host,
then run the corresponding command from the repository root

```sh
python scripts/package_release.py --bundle deb
```

Use `nsis` on Windows or `dmg` on macOS. Output is written under
`target/distribution/multi/<version>/<host-target>/`. Run the packaging tests
with `python -m unittest discover -s scripts/tests -v`.

Linux desktop builds require WebKitGTK 4.1, GTK-related development libraries
and ALSA. macOS requires Xcode Command Line Tools. Windows requires the MSVC
build tools. All desktop builds need Node.js, npm and Rust. See the
[Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) and
[Windows build guide](windows-builds.md) for details.
