---
title: Homebrew distribution
status: implemented
source:
  - packaging/homebrew/Formula/devnotify.rb
related:
  - OUM-32
last_updated: 2026-12-18
---

# Homebrew distribution

DevNotify is distributed through a community tap for macOS and Linux. The formula
currently targets macOS Apple Silicon, macOS Intel, and Linux x86_64. Linux ARM
is not supported because the release does not include a Linux ARM CLI archive.

## Install

Add the published tap:

```sh
brew tap OumarouSandaSouley/tap
brew install devnotify
```

Or install directly without separately adding the tap:

```sh
brew install OumarouSandaSouley/tap/devnotify
```

Verify the installation:

```sh
devnotify --version
```

On Linux x86_64, Homebrew installs the `alsa-lib` runtime dependency declared by
the formula.

## Upgrade and uninstall

```sh
brew update
brew upgrade devnotify
brew uninstall devnotify
```

## Maintainer workflow

The formula source is [devnotify.rb](../../packaging/homebrew/Formula/devnotify.rb).
Copy it to `Formula/devnotify.rb` in the `OumarouSandaSouley/homebrew-tap`
repository. Keep the Homebrew tap README aligned with this document. For each
release, update the formula version, archive URLs, and SHA-256 values from the
published GitHub release assets.

The tap workflow audits, installs, and tests the formula on Linux x86_64 and macOS\nApple Silicon. The Intel macOS archive is included in the formula but is not\ncovered by those hosted runners. For a local check:

```sh
brew tap OumarouSandaSouley/tap
brew audit --strict --new OumarouSandaSouley/tap/devnotify
brew install OumarouSandaSouley/tap/devnotify
brew test OumarouSandaSouley/tap/devnotify
```

The release binaries are prebuilt; users do not need Rust installed. This formula
installs the CLI only, not the desktop application.


