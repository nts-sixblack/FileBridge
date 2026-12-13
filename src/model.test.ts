import { it, expect } from "vitest";
import { type Entry, rename, select, conflicts, invalid, bytes } from "./model";
const row = (name: string, dir = false): Entry => ({
  original: name,
  name,
  dir,
  notes: [],
  blocked: false,
  keep: true,
  size: 100,
});
it("shows both ends of a collision", () => {
  expect([...conflicts([row("Résumé"), row("re\u0301sume\u0301")])]).toEqual([
    1, 0,
  ]);
});
it("moves child paths when renaming a folder", () => {
  const rows = [row("a", true), row("a/b"), row("ab/c")];
  expect(rename(rows, 0, "x").map((r) => r.name)).toEqual(["x", "x/b", "ab/c"]);
  expect([...conflicts(rename(rows, 0, ""))]).toEqual([0, 1]);
});
it("includes ancestors but never blocked links", () => {
  const rows = [
    row("a", true),
    row("a/b"),
    { ...row("a/l"), blocked: true, keep: false },
  ];
  const off = select(rows, 0, false);
  expect(off.every((r) => !r.keep)).toBe(true);
  expect(select(off, 1, true).map((r) => r.keep)).toEqual([true, true, false]);
});
it("rejects invalid edits and formats sizes", () => {
  for (const name of ["", "..", "CON.pdf", "lpt1", "a/", "bad?", "trailing."])
    expect(invalid(name)).toBe(true);
  expect(invalid("report (2).pdf")).toBe(false);
  expect(bytes(1024)).toBe("1.0 KB");
});
