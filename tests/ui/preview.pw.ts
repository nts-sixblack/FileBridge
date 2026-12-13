import { test, expect } from "@playwright/test";
test("review edits and decide whether to keep partial output", async ({
  page,
}) => {
  await page.addInitScript(() => {
    const entry = (original: string, name: string) => ({
      original,
      name,
      keep: true,
      blocked: false,
      dir: false,
      notes: original === name ? [] : ["Rename for compatibility"],
      size: 755448,
    });
    Object.assign(window, {
      __TAURI_INTERNALS__: {
        transformCallback: () => 1,
        invoke: async (cmd: string, args: any) => {
          if (cmd === "receive") {
            args.updates.onmessage({
              stage: "waiting",
              name: "Mac 2345",
              addresses: ["192.168.1.2:5050"],
              folder: "/Downloads",
            });
            return new Promise(() => {});
          }
          if (cmd === "plugin:dialog|open")
            return "/Downloads/Design Assets.zip";
          if (cmd === "inspect")
            return {
              source: args.source,
              stem: "Design Assets",
              archive: true,
              entries: [
                entry("Brand guide.pdf", "Brand guide.pdf"),
                entry("Cover?.png", "Cover_.png"),
                entry("Hero photo.jpg", "Hero photo.jpg"),
                {
                  ...entry("Reference", ""),
                  blocked: true,
                  keep: false,
                  notes: ["Link or special file"],
                },
              ],
            };
          if (cmd === "process")
            return {
              incomplete: true,
              saved: 2,
              failed: ["Hero photo.jpg"],
              skipped: ["Reference"],
              path: "/Downloads/Design Assets recovered",
            };
        },
      },
    });
  });
  await page.goto("/");
  await page.screenshot({ path: "target/home.png" });
  await page.getByText("Open ZIP").click();
  await page.setViewportSize({ width: 1000, height: 740 });
  const field = page.getByLabel("Output name for Cover?.png");
  await expect(field).toHaveValue("Cover_.png");
  await page.screenshot({ path: "target/preview.png" });
  await field.fill("Brand guide.pdf");
  await expect(page.getByText(/Extract ·/)).toBeDisabled();
  await field.fill("New cover.png");
  await page.getByText(/Extract ·/).click();
  await expect(page.getByText("Review recovered files")).toBeVisible();
  await page.getByText("Keep 2 files").click();
  await expect(page.getByText("Partial recovery saved")).toBeVisible();
});
