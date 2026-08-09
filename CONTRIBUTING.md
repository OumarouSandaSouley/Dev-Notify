# Contributing to devnotify

Thanks for taking the time to contribute. This guide covers the basics to keep changes small, reviewable and consistent with the rest of the project.

## Ways to help

- Report bugs with clear reproduction steps
- Suggest features or UX improvements
- Improve docs (README, comments, examples)
- Fix bugs or add focused features via pull requests

## Development setup

```bash
git clone https://github.com/OumarouSandaSouley/Dev-Notify.git
cd Dev-Notify
npm install
npm run build
node dist/cli.js --min-duration 0 -- echo hello
```

Requirements: Node.js 18+.

Useful scripts:

| Script | Description |
|--------|-------------|
| `npm run build` | Compile TypeScript to `dist/` |
| `npm run dev` | Rebuild on file changes |

## Coding conventions

- Keep the CLI minimal — prefer clear defaults over new flags
- TypeScript, ESM, strict mode
- Match existing naming and file layout under `src/`
- Do not expose branding assets (logo / icon) as user-configurable options
- Prefer small, focused commits with conventional messages (`feat:`, `fix:`, `docs:`, `refactor:`, `chore:`)

## Pull requests

1. Fork and create a branch from `main`
2. Make your change and keep the diff focused on one concern
3. Run `npm run build` and smoke-test the CLI locally
4. Update the README when behavior, flags or config change
5. Open a PR with a short summary of the *why*, plus how you tested it

Please do not include AI / tool co-author trailers in commit messages unless the maintainers ask for them.

## Reporting bugs

Include:

- OS (Windows / macOS / Linux) and Node version
- Exact command you ran
- Expected vs actual behavior
- Whether desktop and/or sound notifications were enabled
- On Windows: whether `devnotify --install-shortcut` was run

## License

By contributing, you agree that your contributions will be licensed under the [MIT License](LICENSE).
