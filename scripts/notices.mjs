import { execFileSync } from "node:child_process";
import { readFileSync, writeFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
const platform = execFileSync("rustc", ["-vV"], { encoding: "utf8" })
  .match(/^host: (.+)$/m)[1]
  .trim();
const crates = JSON.parse(
  execFileSync(
    "cargo",
    [
      "metadata",
      "--locked",
      "--format-version",
      "1",
      "--filter-platform",
      platform,
    ],
    { maxBuffer: 20_000_000 },
  ),
).packages;
const licenses = new Map();
const rows = [];
function record(name, license, dir) {
  const files = readdirSync(dir).filter(
    (x) =>
      /^(LICENSE|LICENCE|COPYING|NOTICE)(\b|_)/i.test(x) &&
      statSync(join(dir, x)).isFile(),
  );
  const refs = files.map((f) => {
    const txt = readFileSync(join(dir, f), "utf8").trim();
    if (!licenses.has(txt)) licenses.set(txt, licenses.size + 1);
    return licenses.get(txt);
  });
  rows.push(
    name +
      " — " +
      (license || "see upstream license") +
      " " +
      refs.map((x) => "[" + x + "]").join(" "),
  );
}
for (const p of crates.filter((p) => p.source))
  record(p.name + " " + p.version, p.license, dirname(p.manifest_path));
for (const [dir, p] of Object.entries(
  JSON.parse(readFileSync("package-lock.json")).packages,
)) {
  if (dir && !p.dev) record(dir.slice(13) + " " + p.version, p.license, dir);
}
writeFileSync(
  "src-tauri/THIRD-PARTY.txt",
  [
    "FileBridge dependencies (" + platform + ")",
    ...rows.sort(),
    ...[...licenses].map(([text, id]) => "\n[" + id + "]\n" + text),
  ].join("\n"),
);
