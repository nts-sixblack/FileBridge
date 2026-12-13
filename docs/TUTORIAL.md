# Make a ZIP, send it and check the result

You can complete the first and last sections on one computer. To try sharing, run the [desktop app](../README.md#build-from-source) on two computers on the same trusted network. The browser development server alone cannot read files or transfer them.

## 1. Make a practice archive

1. Create a folder named `Demo` on your Desktop. Inside it, save two plain text files named `notes.txt` and `draft.txt`. Put a different sentence in each.
2. Click **Choose folder** and select `Demo`. Under **All**, change the output name of `notes.txt` to `readme.txt`. Uncheck `draft.txt`.
3. Open **Skipped**. You should see the draft. On macOS you may also see Finder metadata. Check **Review** for any other changes.
4. Under **Save as**, enter `Practice` without the extension. Set **Format** to **ZIP archive** and **Destination** to your Desktop, outside `Demo`.
5. Click **Create ZIP**. Check the skip count on the button first. When **Output saved** appears, confirm that one file was saved. Both originals should still be in `Demo`.

![Example review with a suggested rename and a skipped link](preview.png)

If saving is disabled, check that a file is selected and the output names are valid and unique. Try naming two selected files `readme.txt` to see the conflict warning, then undo the edit.

## 2. Send the ZIP to a second computer (optional)

1. On the receiver, click the device name to check the save folder. If receiving is paused, click **Resume receiving**.
2. On the sender, click **Send ZIP** on the result screen, then **Find receivers**. Selecting a device immediately sends the file name and size for review. Use a harmless filename.
3. Compare the six digits on the two screens directly. If they differ or the request is unexpected, click **Decline**. Otherwise click **Accept and save** within two minutes.
4. Wait for **File sent** and **File saved**. Use the saved path shown on the receiver for the next step.

![Example incoming request with a verification code](incoming.png)

If the receiver is missing, open its device menu and enter the displayed address and port under **Connect by address** on the sender. Guest Wi-Fi may prevent direct connections. Use the current address each time you retry.

## 3. Extract and compare

Click **Open ZIP** and select the received ZIP or your local `Practice.zip`. Leave **Format** set to **Folder**, choose an unused output name, enable **Deep verification**, and click **Extract**.

Open `readme.txt` in the new folder. Its contents should match `notes.txt`. The draft should be absent. If you need it, return to the original folder and create a new ZIP with both files selected.

## What if an archive is damaged?

Work on a copy. If **Review recovered files** appears, inspect the failed and skipped names. **Keep** saves the verified subset. **Discard** removes the staged output. A partial recovery can leave documents without their linked assets. If FileBridge cannot read the archive index, request a fresh copy from the sender.

See the [format and size limits](../README.md#what-the-checks-cover) before trying a larger archive.
