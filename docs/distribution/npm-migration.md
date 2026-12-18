# npm naming and migration plan

## Public name

Use `devnotify` as the target unscoped npm package name and keep
`devnotify` as the executable name. This avoids a personal name in the
installation command. The registry returned 404 for `devnotify` on
2026-12-18. Recheck immediately before publishing. A 404 does not reserve
the name or guarantee that npm will accept a publication.

If the name is unavailable, consider `@devnotify/cli` after establishing
ownership of the `@devnotify` npm scope. Its registry lookup also returned
404 on 2026-12-18. Keep the executable name unchanged.

## Existing package

The public registry lists `@oumarou_sanda_souley/devnotify` version
`1.0.0`, maintained by `oumarou_sanda_souley`, with an MIT license,
Node.js >=18, and a `devnotify` executable at `dist/cli.js`. Its repository
metadata points to Dev-Notify. This is the previous JavaScript distribution.

## Release and migration

1. Prepare the Rust CLI npm distribution under the chosen name in OUM-27.
   Publish manually after testing installation and `devnotify --version`.
2. Treat the Rust transition as a breaking release. Plan version `2.0.0`
   for the public distribution and align the workspace and release metadata
   before the first release. The workspace currently reports `0.1.0`.
3. Keep the old scoped package available. After the new package is published
   and verified, add a deprecation notice pointing to the new installation
   instructions. Do not silently replace the old package with a redirect.
4. Document the global migration for existing users. Remove the old global
   package first because both packages expose the same executable:

   ```powershell
   npm uninstall -g @oumarou_sanda_souley/devnotify
   npm install -g devnotify
   devnotify --version
   ```

   If the fallback scope is used, substitute `@devnotify/cli` in the install
   command. Local project dependencies require a separate migration.
5. Verify existing configuration and command behavior with the new release.
   Document any compatibility changes before deprecating the old package.

No package is published or deprecated as part of this plan.
