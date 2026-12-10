# Contributing to devnotify

Thanks for taking the time to contribute. This guide covers the basics to keep changes small, reviewable and consistent with the rest of the project.

## Ways to help

- Report bugs with clear reproduction steps
- Suggest features or UX improvements
- Improve docs (README, comments, examples)
- Fix bugs or add focused features via pull requests

## Development setup

Requirements: [Rust toolchain](https://rustup.rs/) (`rustc` and `cargo`).

```bash
git clone https://github.com/OumarouSandaSouley/Dev-Notify.git
cd Dev-Notify
cargo build --workspace
cargo test --workspace
cargo run -p devnotify-cli -- --help
cargo run -p devnotify-cli -- --version
```

Useful commands:

| Command | Description |
|---------|-------------|
| `cargo build --workspace` | Build `devnotify-core` and `devnotify-cli` |
| `cargo test --workspace` | Run workspace unit and integration tests |
| `cargo clippy --workspace --all-targets -- -D warnings` | Run Clippy lints across all workspace targets |
| `cargo fmt --check` | Check Rust formatting |

## Coding conventions

- Keep the CLI minimal — prefer clear defaults over new flags
- Idiomatic Rust; keep `devnotify-core` free of CLI-specific dependencies
- Match existing workspace layout under `crates/`
- Do not expose branding assets (logo / icon) as user-configurable options
- Prefer small, focused commits with conventional messages (`feat:`, `fix:`, `docs:`, `refactor:`, `chore:`)

## Pull requests

1. Fork and create a branch from `main`
2. Make your change and keep the diff focused on one concern
3. Run `cargo test --workspace` and smoke-test `cargo run -p devnotify-cli -- --version`
4. Update the README when behavior, flags or config change
5. Open a PR with a short summary of the *why*, plus how you tested it

Please do not include AI / tool co-author trailers in commit messages unless the maintainers ask for them.

## Reporting bugs

Include:

- OS (Windows / macOS / Linux)
- Rust version (`rustc --version`) and devnotify version (`devnotify --version`)
- Exact command you ran
- Expected vs actual behavior
- Which flags you used (`--no-desktop`, `--no-sound`, suppression flags)
- Whether `devnotify history` shows the run
- On Windows: whether the Start Menu shortcut for `dev.devnotify.cli` exists

## License

By contributing, you agree that your contributions will be licensed under the [MIT License](LICENSE).
