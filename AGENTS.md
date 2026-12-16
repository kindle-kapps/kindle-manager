# AGENTS.md

Instructions for AI coding agents working in this repository. Humans: see [CONTRIBUTING.md](CONTRIBUTING.md), which also explains how to run the app.

## What this is

Kindle Manager: a Windows and Linux desktop app (Tauri 2) to manage a jailbroken Kindle with KOReader.

- `src/`: React + TypeScript frontend. Every visible string lives in `src/i18n/` and exists in every language.
- `src-tauri/src/`: Rust backend (device access, store, covers, jobs). Tests are `#[cfg(test)]` modules next to the code; fixtures in `src-tauri/fixtures/`.
- `src-tauri/resources/catalog.zip`: the app catalog embedded in the binary and installed from it. Rebuild it with `python scripts/catalog.py PATH_TO_KAPPS` (see README). `src-tauri/resources/kapps.koplugin`: copy of the K-Apps launcher from [koreader-apps](https://github.com/kindle-kapps/koreader-apps), refreshed with `node scripts/sync-store.mjs`. Never edit either by hand.

## Rules

1. Change only what the task needs. No unrelated refactors, no new dependencies without a reason in the pull request.
2. Code, comments, identifiers and commit messages in English.
3. Commands exposed to the frontend validate their input: no paths outside the Kindle or the app's folders, no `unwrap()` on user or device data.
4. Do not claim something was tested on a Kindle unless it was. Say what was checked and how.
5. Never commit personal data: IPs, device serials, local paths, e-mail addresses, keys.

## Pull requests

`main` is protected: every change goes through a pull request, and a pull request can only be merged when all CI checks pass. Never push to `main`.

1. Work on a branch (`feat/...`, `fix/...`), one feature or one fix per pull request.
2. Add or update tests for what you change. Rust: add a `#[test]` in the module you change. Frontend: keep `npm run build` (i18n check, TypeScript, Vite) passing. A pull request that adds behavior without a test is not finished.
3. Run the checks locally before pushing: `npm run build` and `cargo test --manifest-path src-tauri/Cargo.toml` from the root. CI runs the same checks on every pull request.
4. Open the pull request with the template in `.github/pull_request_template.md` and fill every section:
   - **What and why**: what changes and why, linking the issue (`Closes #12`).
   - **Screenshots**: before/after captures of everything visible you add or change (browser simulator with `npm run dev` or the desktop app, English and Spanish). Write "No visible change" only when nothing on screen changes. Never invent or reuse unrelated captures: if you cannot take them, say so in the pull request and ask the human to add them.
   - **How it was tested**: the exact commands and manual steps, and on which device.
   - **Checklist**: tick only what is true.
5. Answer every CodeRabbit review comment: fix it or reply why not. On repositories with few stars, ask for the review with a `@coderabbitai review` comment.
