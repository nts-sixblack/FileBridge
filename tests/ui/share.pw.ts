import { test, expect } from "@playwright/test";

test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => {
    let cancel: (reason: string) => void;
    let respond: (accept: boolean, id: string) => void;
    const request = {
      stage: "review",
      name: "design.png",
      size: 1024,
      peer: "192.168.1.3",
      code: "032617",
    };
    Object.assign(window, {
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: async (cmd: string, args: any) => {
          if (cmd === "plugin:dialog|open")
            return args.options.directory
              ? "C:\\Downloads"
              : "/Users/me/design.png";
          if (cmd === "discover_receivers")
            return [
              { name: "Mac 2345", address: "192.168.1.2:5050" },
              { name: "Windows PC 3075", address: "192.168.1.3:5051" },
            ];
          if (cmd === "receive") {
            args.updates.onmessage({
              stage: "waiting",
              name: "Mac 9012",
              addresses: ["192.168.1.4:5050"],
              folder: args.folder ?? "C:\\Downloads",
            });
            return new Promise<string>((resolve, reject) => {
              const incoming = () => args.updates.onmessage(request);
              window.addEventListener("incoming", incoming, { once: true });
              respond = (accept, id) => {
                if (id !== args.id) throw Error("Wrong request");
                window.removeEventListener("incoming", incoming);
                if (accept) resolve("C:\\Downloads\\design.png");
                else reject("Transfer cancelled");
              };
            });
          }
          if (cmd === "respond_incoming") respond(args.accept, args.id);
          if (cmd === "share") {
            if (args.address !== "192.168.1.3:5051")
              throw Error("Incorrect receiver");
            args.updates.onmessage(request);
            return new Promise<string>((resolve, reject) => {
              window.addEventListener(
                "accepted",
                () => resolve("/Users/me/design.png"),
                { once: true },
              );
              cancel = reject;
            });
          }
          if (cmd === "cancel") cancel("Transfer cancelled");
        },
      },
    });
  });
  await page.goto("/");
  await expect(page.getByText("Mac 9012")).toBeVisible();
});

test("selecting a receiver immediately requests approval", async ({ page }) => {
  await page.getByText("Send a file").click();
  await page.getByText("Choose file").click();
  await page.getByText("Find receivers").click();
  await expect(page.getByText("Mac 2345")).toBeVisible();
  await page.getByText("Windows PC 3075").click();
  await expect(page.getByText("032 617")).toBeVisible();
  await page.getByRole("button", { name: "Cancel" }).click();
  await page.getByText("Find receivers").click();
  await page.getByText("Connect by address").click();
  await page.getByLabel("Receiver address").fill("192.168.1.3:5051");
  await page.getByRole("button", { name: "Connect", exact: true }).click();
  await expect(page.getByText("Waiting for receiver approval")).toBeVisible();
  await page.evaluate(() => window.dispatchEvent(new Event("accepted")));
  await expect(page.getByText("File sent")).toBeVisible();
});
test("automatic request on home, then another request after saving", async ({
  page,
}) => {
  await page.evaluate(() => window.dispatchEvent(new Event("incoming")));
  const dialog = page.getByRole("alertdialog");
  await expect(dialog).toContainText("design.png");
  await expect(dialog).toContainText("Downloads");
  await expect(dialog).toContainText("032 617");
  await page.screenshot({ path: "target/incoming.png" });
  await dialog.getByText("Accept and save").click();
  await expect(page.getByText("File saved")).toBeVisible();
  await page.getByText("Done").click();
  await expect(page.getByText("Mac 9012")).toBeVisible();
  await page.evaluate(() => window.dispatchEvent(new Event("incoming")));
  await page.getByRole("button", { name: "Decline" }).click();
  await expect(dialog).toHaveCount(0);
  await expect(page.getByText("Drop a folder or ZIP here")).toBeVisible();
});
test("automatic alert preserves a selected outgoing file", async ({ page }) => {
  await page.getByText("Send a file").click();
  await page.getByText("Choose file").click();
  await page.evaluate(() => window.dispatchEvent(new Event("incoming")));
  await page.getByRole("button", { name: "Decline" }).click();
  await expect(page.getByText("Find receivers")).toBeEnabled();
  await expect(page.getByText("File saved")).toHaveCount(0);
});
test("pause and resume automatic requests", async ({ page }) => {
  await page.getByRole("button", { name: "Receiving settings" }).click();
  await page.getByText("Pause receiving").click();
  await page.evaluate(() => window.dispatchEvent(new Event("incoming")));
  await expect(page.getByRole("alertdialog")).toHaveCount(0);
  await page.getByText("Resume receiving").click();
  await page.getByText("Done").click();
  await expect(page.getByText("Mac 9012")).toBeVisible();
});
