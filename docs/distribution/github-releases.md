# Manual GitHub Releases

Prepare releases locally for review. The build workflow uploads artifacts to
GitHub Actions and does not publish releases.

## Prepare

1. Align the Cargo workspace, Tauri and release versions. The npm migration plan
   proposes `2.0.0` for the breaking Rust transition. Confirm the version
   before tagging.
2. Choose the release commit and create its version tag. Push the tag when
   ready. Run **Release builds** against that tag and wait for the jobs to pass.
3. Confirm the workflow run's commit matches the tag. Download the artifacts
   with GitHub CLI, substituting the run ID and version.

```powershell
$version = "2.0.0"
$tag = "v$version"
$runId = "RUN_ID"
$incoming = "target/release-input/$version"
$review = "target/release-review/$version"
gh run view $runId --json headSha
git rev-parse "$tag^{commit}"
gh run download $runId --dir $incoming
```

4. Copy the [release notes template](release-notes-template.md) to a local
   file. Replace all `<!-- FILL IN -->` markers with the actual changes and
   migration notes. The preparation script rejects an unfinished template.
5. Prepare the review directory. The script checks versions, target coverage,
   artifact names and SHA-256 hashes. It refuses to overwrite an existing
   output directory.

```powershell
$notes = "target/release-notes-$version.md"
Copy-Item docs/distribution/release-notes-template.md $notes
# Edit $notes before continuing.
python scripts/release_review.py prepare --input $incoming --output $review --version $version --notes $notes
python scripts/release_review.py verify $review
```

The default target list matches the four release workflow jobs. For an
intentional partial release, repeat `--target <rust-target>` for each included
target. Record omitted platforms in the release notes.

## Create and review a draft

Inspect `RELEASE_NOTES.md`, `release-manifest.json` and `SHA256SUMS` in the
review directory. When ready, manually upload the reviewed artifacts to a draft
release for the existing tag.

```powershell
$manifest = Get-Content "$review/release-manifest.json" -Raw | ConvertFrom-Json
$assets = @($manifest.artifacts | ForEach-Object { Join-Path $review $_.name })
$assets += (Join-Path $review "SHA256SUMS"), (Join-Path $review "release-manifest.json")
gh release create $tag @assets --draft --verify-tag --title "DevNotify $version" --notes-file "$review/RELEASE_NOTES.md"
```

Download the draft into a new directory and verify the downloaded files.

```powershell
$download = "target/release-download/$version"
gh release download $tag --dir $download
python scripts/release_review.py verify $download
```

On each matching platform, extract the CLI archive and run `devnotify --version`
and `devnotify --help`. Install the desktop bundle and open the app. Check that
the displayed version matches the tag. Record any platform not tested.

Once the review is complete, publish the draft from the GitHub release page.
Package registry publication is tracked separately.
