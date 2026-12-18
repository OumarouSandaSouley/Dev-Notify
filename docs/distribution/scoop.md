# Scoop package

The `devnotify.json` manifest packages the portable Windows x64 CLI from the
official GitHub release. It is prepared for submission to
[ScoopInstaller/Main](https://github.com/ScoopInstaller/Main), the default
Scoop bucket. A project-owned bucket is unnecessary for this single manifest.

## Install and update

After the manifest is accepted into the main bucket:

```powershell
scoop install devnotify
devnotify --version
scoop update devnotify
```

## Validate and submit

The manifest points to the `v2.0.0` release ZIP and records its SHA-256 hash.
The versioned download URL is configured for future releases. Before each
update, publish the new release, refresh the hash from the actual archive and
check the `checkver` and `autoupdate` entries.

Scoop is not installed on this development machine, so `scoop install` has not
been run locally. After installing Scoop on Windows 11, test the manifest
directly before submitting:

```powershell
scoop install .\packaging\scoop\devnotify.json
devnotify --version
scoop uninstall devnotify
```

Then fork `ScoopInstaller/Main`, copy the manifest to `bucket/devnotify.json`,
and submit a pull request containing only that manifest. Track the maintainer
review and use the official [manifest guidance](https://github.com/ScoopInstaller/Scoop/wiki/App-Manifests)
if validation requests changes.
