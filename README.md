# FileBridge

FileBridge sends files directly between Macs and Windows PCs, prepares compatible ZIPs and recovers files from archives. No account or cloud service is required.

**v0.1.0 · Source preview for macOS and Windows**

[Build from source](#build-from-source) · [First ZIP tutorial](docs/TUTORIAL.md) · [Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md)

This preview is for testing with copies of your files. Signed installers are not included. Windows installation and transfers between physical Macs and PCs still need [manual testing](docs/RELEASE.md).

| Start with | Choose | Result |
| --- | --- | --- |
| One file | **Send a file** | A transfer request on another computer |
| A folder | **Choose folder** → **Create ZIP** | A checked archive ready to share |
| A ZIP | **Open ZIP** → **Extract** | A new folder containing the recovered files |

![FileBridge entry screen](docs/home.png)

## Send or receive a file

1. Keep FileBridge open on both computers on the same private Wi-Fi or Ethernet network. The receiver can stay on any screen or minimize the window. FileBridge automatically advertises a temporary device name such as **Mac 2345** while listening.
2. On the sender, click **Send a file**, choose a file, click **Find receivers**, and select the other computer. To share a folder, export a ZIP and click **Send ZIP** on the results screen.
3. The receiver gets an automatic request with the sender address, filename, size and destination. Click **Accept and save** within two minutes or choose **Decline**. No file contents are sent before approval.
4. Wait for **File sent** before closing. FileBridge automatically listens for the next request.

![Automatic file request](docs/incoming.png)

Files go to Downloads by default. Click the device name in the header to change the destination, check the current addresses, or pause receiving for this session. FileBridge stops listening when you close it.

Device names can be imitated. Both screens display a six-digit code for optional verification. Compare it directly with the other person before accepting. Decline unexpected requests or mismatched codes. Each connection supports one regular file up to 100 GiB. FileBridge encrypts the connection with Noise, checks a BLAKE3 digest, applies compatible filename rules, and saves without overwriting existing files.

If discovery is blocked, choose **Connect by address** on the sender and enter the receiver's displayed IPv4 address and port. Allow local network access and incoming connections on the private network if prompted. Discovery uses UDP port 45862 and transfers use a temporary TCP port. Guest networks may isolate devices. After a cancellation or disconnection, reselect the receiver from the refreshed list.

## Prepare a folder or recover a ZIP

1. Drop a folder or ZIP on the home screen, or choose it with the keyboard.
2. Open **Review** to inspect proposed names, hidden files, long paths and skipped links. Edit an output name or uncheck a file to exclude it. **Reset fixes** restores the suggestions.
3. Choose a destination outside the input folder. Folders default to ZIP output. ZIPs default to a new folder. Switch the format to create a folder copy or a repaired ZIP instead.
4. Confirm the action, including any skipped entries. If another file fails verification, review the list and keep the verified files or discard the staged result.

![Sample preview with a rename and blocked link](docs/preview.png)

**Example.** Sending a folder containing `Design?.png` and `Design_.png` preserves the second name and suggests `Design_ (1).png` for the first. Review linked documents after renaming their assets. FileBridge does not rewrite internal references.

## What the checks cover

- Detect invalid characters, Windows device names, trailing spaces and dots, duplicate names, case and Unicode collisions. Long path warnings are estimates. The recipient’s extraction location affects the final length.
- Suggest excluding Finder settings. Keep AppleDouble files by default and flag potential sensitive items such as `.env` and `.git`. This is a name check, not a content scan. ZIPs may omit filesystem attributes, permissions, resource forks and timestamps. Keep the originals.
- Skip links, junctions, unsupported entries and unsafe paths. Recover isolated damaged files only to the extent possible. Stop if the archive index is unreliable or destination writes fail. FileBridge does not check for malware or prove authenticity.
- Check sizes and CRCs on extraction. Reopen exported ZIPs to compare names and BLAKE3 hashes. Optional **Deep verification** reads folder output again.
- Stage data under a temporary `.filebridge-*` directory on the destination drive. Allow room for output and, for ZIP-to-ZIP, the largest expanded entry. Use trusted storage. Temporary files can be visible on shared drives.
- If a drive disconnects, reconnect it and retry from the preview. Settings stay in the current window. The job starts over. Check the reported temporary location if cleanup failed. Never edit inputs while processing.
- Each job accepts one folder or a single-volume ZIP. Stored and Deflate entries are supported. Encrypted files and other compression methods may be skipped or rejected. Limits include 50,000 entries including folders, 128 path components, 4,096 bytes per relative path, a 64 MiB ZIP directory and 100 GiB of declared expanded ZIP data. Some unusual ZIP64 layouts are rejected.

## Build from source

Install stable Rust, Node.js 22.19 or later and the [Tauri desktop prerequisites](https://v2.tauri.app/start/prerequisites/) for your system. Use Xcode command line tools on macOS and the MSVC C++ tools and WebView2 on Windows.

```sh
git clone --branch v0.1.0 https://github.com/nts-sixblack/FileBridge.git
cd FileBridge
npm ci
npm run notices
npm run tauri -- dev
```

To create an installer, run the command for your operating system from the repository root.

| System | Command | Output directory |
| --- | --- | --- |
| macOS | `npm run package -- --bundles app,dmg --ci` | `target/release/bundle/macos` and `target/release/bundle/dmg` |
| Windows | `npm run package -- --bundles nsis --ci` | `target/release/bundle/nsis` |

The macOS configuration uses a local ad hoc signature. Public distribution requires separate signing and notarization. The Windows test installer is unsigned. See [release checks](docs/RELEASE.md).

## Development

For ongoing work, check out the main branch. See the [contributor guide](CONTRIBUTING.md) for setup and how to report problems.

The React and TypeScript UI lives in `src/`. Tauri commands in `src-tauri/src/` run background work and keep the pending recovery in memory. The Rust library in `crates/filebridge-core/` owns scanning, approval checks, transfer and publication. The frontend sends choices in scan order. Rust verifies that the source inventory matches before writing.

```sh
npm test
npm run build
npx playwright install chromium
npx playwright test
cargo fmt --check
cargo clippy --locked --workspace --all-targets -- -D warnings
cargo test --locked --workspace
cargo test --release -p filebridge-core --test workflows -- --ignored
```

Browser tests use simulated native calls. Rust integration tests create temporary fixtures on disk and exercise the real file engine. The desktop workflow builds both installers when run on GitHub Actions. For contributions, add a regression test alongside any compatibility rule change and run the checks above.

## License

[MIT](LICENSE). The packaging script generates a platform-specific dependency inventory and includes available license texts in the app resources.
