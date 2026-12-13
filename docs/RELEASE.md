# Release checklist

The [v0.1.0 source preview](../CHANGELOG.md) includes source code only. GitHub Actions produces test installers. Keep those separate from signed distribution builds.

## Prepare a source tag

1. Match the version in both Cargo manifests, package.json, both lockfiles and src-tauri/tauri.conf.json. Update the changelog and README checkout example.
2. Start from a clean checkout. Follow the [setup and test instructions](../CONTRIBUTING.md), including the optimized large-file test.
3. Review the diff for local paths, credentials, user data and binaries. Check the screenshots against the current UI.
4. Create an annotated tag on the reviewed commit. For a preview, mark the GitHub release as a prerelease and describe outstanding platform checks.

## Before distributing installers

Run the [desktop builds](https://github.com/nts-sixblack/FileBridge/actions/workflows/desktop.yml) for the tagged revision. Record the commit, operating systems, architectures, results and hashes.

1. Run the desktop workflow on a Windows runner. Install the NSIS package on a clean test machine, check WebView2 startup, high DPI, keyboard access, junctions and long paths. Record the package hash and uninstall result.
2. Copy a ZIP from each OS to the other. Extract with Finder and File Explorer. Compare names, counts and bytes with the original fixtures. Repeat with non-English names and both output formats.
3. Test a full destination, loss of access and disconnection using disposable external storage. Confirm no unrelated paths change and the preview retains settings for a fresh retry. Verify cleanup after forced termination.
4. Check performance with many small files and incompressible data on both systems. Review dependency notices before redistribution. Verify a clean macOS installation and removal.
5. Configure authorized signing credentials, replace ad hoc signing for distribution, notarize the Mac app, sign the Windows installer and verify both on clean machines. Publish only after review.

## LAN sharing checks before release

Run the same build on a Mac and a Windows PC on a private network. Check permission prompts on first launch. Leave the receiver on the home screen, in an archive preview and minimized in turn. Confirm each request automatically restores the window and presents the approval dialog. Verify pause, resume, folder selection and automatic readiness for a second request. Send a binary file from the Mac and a prepared ZIP from Windows, then swap roles. Compare SHA-256 hashes using `shasum -a 256` and PowerShell `Get-FileHash`. Check discovery with two receivers and verify that only the selected receiver gets a prompt. Repeat with manual address entry. Confirm that both devices display the same code and that selecting a receiver immediately offers the filename and size. Verify that a single click accepts the file, declining prevents transfer, cancellation removes temporary data, and an existing destination stays intact. Test a network interruption and retry with a new code. The automated loopback tests exercise both protocol roles on one host.
