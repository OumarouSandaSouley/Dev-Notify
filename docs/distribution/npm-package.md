# npm package and manual publication

The `devnotify` npm package contains the native CLI for Windows x64, Linux x64
GNU, macOS arm64 and macOS x64. Node.js 18 or newer runs the launcher. No
post-install download is needed. The desktop app remains a separate installer.

## Build and test

Run the manual [release builds](multiplatform-builds.md), then download all four
artifacts into a directory. Keep their `manifest.json` files beside the archives.
Use the version recorded in those manifests. For example, in PowerShell

```powershell
python scripts/package_npm.py --input .\release-artifacts --output .\target\npm-release --version 2.0.0
npm install -g .\target\npm-release\devnotify-2.0.0.tgz
devnotify --version
devnotify --help
```

The builder verifies each CLI archive's SHA-256 and creates a package tarball
with executable permissions for Unix. Test the installed command on each
supported platform before publishing. On Windows, a local rehearsal can use
`--target x86_64-pc-windows-msvc` and the matching artifact version. A partial
package is marked private and cannot be published.

## Manual publication

1. Align the workspace version with the intended release, then rebuild all four
   artifacts. The migration plan proposes `2.0.0` for the Rust transition.
2. Recheck that the npm name is available with `npm view devnotify`. Confirm the
   npm account with `npm whoami` and inspect the tarball with
   `npm publish .\target\npm-release\devnotify-2.0.0.tgz --dry-run`.
3. After testing the complete package, publish manually with
   `npm publish .\target\npm-release\devnotify-2.0.0.tgz --access public`.
4. Verify a fresh global install from npm. Follow the [migration plan](npm-migration.md)
   for existing users and only then consider deprecating the old package.

The build script never publishes or changes an existing npm package.
