# Publishing to crates.io

`devnotify-core` is the library and `devnotify-cli` provides the `devnotify`
executable. The desktop application is distributed separately and is excluded
from Cargo publication. The current workspace version is defined in `Cargo.toml`.

## Prepare and verify

Use a clean checkout of the intended release and check that the crate names
are available to your account on [crates.io](https://crates.io/). Names and
versions cannot be reused once published.

```sh
cargo test --locked -p devnotify-core -p devnotify-cli
cargo package --locked -p devnotify-core
cargo publish --dry-run --locked -p devnotify-core
```

The core archive contains the notification icons and license. Before the core
version exists on crates.io, Cargo cannot verify the CLI against the public
registry. For a local rehearsal, package both crates with
`cargo package --locked -p devnotify-core -p devnotify-cli --no-verify`, then
extract the two `.crate` archives from `target/package` into a temporary
directory. Install the extracted CLI with a Cargo patch pointing at the
extracted core directory. This checks the packaged sources locally. The final
registry-based verification follows publication of core.

## Manual publication

1. Create a crates.io API token with permission to publish the intended crates.
   Run `cargo login` locally and enter it at the prompt. Keep the token out of
   the repository and chat.
2. After approving the release, publish core with
   `cargo publish --locked -p devnotify-core`.
3. Wait for the core version to appear in the registry. Run
   `cargo publish --dry-run --locked -p devnotify-cli`, then publish it with
   `cargo publish --locked -p devnotify-cli` after approval.
4. Verify a fresh installation with `cargo install devnotify-cli --locked`.
   Run `devnotify --version` and `devnotify --help`.

On Linux, building from source may require the ALSA development package and
`pkg-config`. The prebuilt distributions are documented in
[multi-platform release builds](multiplatform-builds.md).
