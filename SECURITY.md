# Security policy

[Report a vulnerability privately on GitHub](https://github.com/nts-sixblack/FileBridge/security/advisories/new). Include the version or commit, operating system, expected behavior and observed impact. Use a minimal example with synthetic data. Keep sensitive details out of public issues and pull requests.

The current preview is v0.1.0. Include whether you can reproduce the problem on main if you have already tested it. There is no published maintenance schedule for older versions.

## Using the preview

- FileBridge listens for incoming requests while running. On an untrusted network, use the device menu to pause receiving or quit the app.
- Device names are temporary. Compare the six digits on both screens with the intended sender before accepting. Selecting a receiver discloses the proposed filename and size to that peer.
- Check the selected files before exporting. A hidden file can contain credentials. FileBridge cannot detect secrets inside documents or determine whether a received file is safe to open.
- Work with copies on storage you control. Staged files can be visible to others with access to the destination. Keep the originals until you have checked the output.
