# Contributing to Kindle Manager

## Run the app

From the repository root, install the frontend dependencies and start the browser simulator.

```powershell
npm install
npm run dev
```

Open [the local simulator](http://127.0.0.1:1420/). Use **Simulator** when developing or testing without a Kindle. The desktop app requires the Windows toolchain described in the [README](README.md).

```powershell
npx tauri dev
npx tauri build
```

After building, copy `src-tauri/target/release/kindle-manager.exe` to the folder where you want to run it.

## Run the checks

Run `npm run build` from the repository root and `cargo test` from `src-tauri`. The build checks translation keys, interpolation placeholders, and Rust error code coverage. Run `npm run check:i18n` to check translations on their own.

## Refresh the bundled app store

Run `node scripts/sync-store.mjs` to download the latest `kapps.koplugin` launcher files into `src-tauri/resources/kapps.koplugin`. If the file list changes, update `FILES` in [store.rs](src-tauri/src/store.rs).

## Add a language

1. Copy [src/i18n/en.ts](src/i18n/en.ts) to a dictionary for the new language. Type the new dictionary as `typeof en` so TypeScript checks every key.
2. Register the dictionary and its locale in [the translation provider](src/i18n/index.tsx). Add the language to the preference types in TypeScript and Rust, handle it when reading browser preferences, and add its own-language name to the sidebar selector in [App.tsx](src/App.tsx).
3. Add the dictionary to the translation check in [scripts/check-i18n.mjs](scripts/check-i18n.mjs). Preserve placeholders like `{name}` and translate the explicit plural keys. Add any new Rust error codes to every dictionary.

Write commit messages in English.

## Publish a release

Push one new stable tag in the form `vX.Y.Z` from the reviewed commit on `main`. For example, replace `vX.Y.Z` with the next unused version in the following commands.

```sh
git fetch origin main --tags
git tag -a vX.Y.Z origin/main -m "Kindle Manager vX.Y.Z"
git push origin refs/tags/vX.Y.Z
```

[CI](.github/workflows/ci.yml) applies the tag version to the Tauri build on both platforms. It checks the Windows executable, opens both Linux packages under X11 and assembles the three downloads with `SHA256SUMS.txt`. Pull requests and pushes to `main` produce a `release-packages` artifact for inspection without publishing.

Only a new version tag publishes. The job verifies the uploaded draft against the local hashes before making it public. Existing releases are never replaced. If an upload fails, inspect the draft and remove only the incomplete draft before rerunning the failed job on the original tag. Download all three files and run `sha256sum -c SHA256SUMS.txt` in the same folder to verify them.
