# Contributing to FileBridge

For a bug, [open an issue](https://github.com/nts-sixblack/FileBridge/issues/new) with the version or commit, OS and architecture, steps, expected result and actual result. Use invented filenames and small synthetic fixtures. Remove personal paths, device addresses and private data from screenshots. Follow the [security policy](SECURITY.md) for vulnerabilities.

## Run a development checkout

Fork the project and clone your fork. Install the [desktop prerequisites](README.md#build-from-source), then run these commands from the repository root.

```sh
git switch -c improve-preview
npm ci
npm run notices
npm run tauri -- dev
```

The notices command creates the platform-specific resource required by Tauri. Repeat it after changing dependencies. Commit the affected lockfiles. Keep generated notices, build output and installers out of Git.

## Find the right tests

| Change | Implementation | Tests |
| --- | --- | --- |
| Filename rules, ZIP processing or staging | `crates/filebridge-core/src/` | `crates/filebridge-core/tests/workflows.rs` |
| LAN discovery and transfer | `share.rs` and `share/discovery.rs` in the core crate | Rust tests in those modules |
| Desktop commands and dialogs | `src-tauri/src/main.rs`, `src/` | `tests/ui/` and a native smoke test |
| Preview edits and conflicts | `src/model.ts` | `src/model.test.ts` |

Run the [development checks](README.md#development). Playwright simulates Tauri commands. For changes to native behavior, also run the desktop app against disposable files. The optimized round-trip test creates a 256 MiB input plus its extracted copy.

## Submit a pull request

Target `main`. Explain the user-visible change, link the issue if applicable, and list the checks and platforms you tested. Include a regression test for a bug fix or filename rule change. For UI changes, include a screenshot with sample data. Call out any change to overwrite protection, receiver approval or partial recovery.
