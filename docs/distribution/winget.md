# WinGet publication

The prepared manifests under `packaging/winget/manifests` describe two
independent Windows x64 packages. `DevNotify.CLI` installs the portable
`devnotify` command. `DevNotify.DevNotify` installs the desktop app using NSIS.
Installing both is supported. Each package needs its own community PR.

## Before submitting

1. Publish the [GitHub release](github-releases.md) with tag `v2.0.0` and the
   Windows CLI ZIP and NSIS installer from the same release build. Their names
   must match the URLs in the installer manifests.
2. Download both release assets and compare their SHA-256 values with the
   manifests. The current hashes come from the GitHub Actions artifacts.
3. Check for existing package IDs or open PRs in `microsoft/winget-pkgs`.
   Validate each directory locally with

   ```powershell
   winget validate --manifest .\packaging\winget\manifests\d\DevNotify\CLI\2.0.0
   winget validate --manifest .\packaging\winget\manifests\d\DevNotify\DevNotify\2.0.0
   ```

4. Copy each version directory into a separate branch of your fork of
   [winget-pkgs](https://github.com/microsoft/winget-pkgs). Open one PR per
   package and track the validation checks and maintainer review.

## Verify after acceptance

```powershell
winget install --id DevNotify.CLI --exact --source winget
devnotify --version
winget install --id DevNotify.DevNotify --exact --source winget
winget upgrade --id DevNotify.CLI --exact --source winget
winget upgrade --id DevNotify.DevNotify --exact --source winget
```

An actual upgrade requires a later version to be published. The upgrade
commands report no available update until then.
