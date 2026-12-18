# Windows release builds

Build on Windows 11 with the Rust MSVC toolchain and Visual Studio C++ build
tools installed. The host target is detected from `rustc -vV`. For the desktop
installer, install Node.js and npm, and make them available on PATH. The
desktop build uses Tauri's NSIS bundler and may download its build tools.
WebView2 is required to run the desktop application.

From the repository root, build the portable CLI archive

```powershell
.\scripts\build-windows.ps1
```

For the desktop installer as well, install the locked UI dependencies and run

```powershell
npm ci --prefix crates/ui
.\scripts\build-windows.ps1 -IncludeDesktop
```

The script supports `x86_64-pc-windows-msvc` and
`aarch64-pc-windows-msvc` through the optional `-Target` parameter. Install
the matching Rust target and linker before cross-building. Test cross-built
executables on a matching Windows host. Build the desktop installer on a
matching host.

Artifacts are written to `target/distribution/windows/<version>/<target>/`.
The CLI ZIP contains `devnotify.exe`, the license and installation notes.
The optional desktop artifact is the NSIS setup executable. A
`manifest.json` records artifact names and SHA-256 hashes.

Extract the CLI ZIP, add its folder to PATH, then run `devnotify --version`.
For the desktop, run the setup executable and open DevNotify. Build artifacts
are local and are not published by the script.
