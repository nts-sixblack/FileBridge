export type Entry = {
  original: string;
  name: string;
  size: number;
  dir: boolean;
  blocked: boolean;
  keep: boolean;
  notes: string[];
};
export type Scan = {
  source: string;
  stem: string;
  archive: boolean;
  entries: Entry[];
};
export type Report = {
  path: string;
  failed: string[];
  skipped: string[];
  saved: number;
  incomplete: boolean;
};
export const leaf = (name: string) => name.slice(name.lastIndexOf("/") + 1);
export const parent = (name: string) =>
  name.slice(0, name.lastIndexOf("/") + 1);
export function rename(rows: Entry[], index: number, next: string) {
  const row = rows[index],
    name = parent(row.name) + next;
  return rows.map((r, i) =>
    i === index
      ? { ...r, name }
      : row.dir && r.original.startsWith(row.original + "/") && !r.blocked
        ? { ...r, name: name + r.name.slice(row.name.length) }
        : r,
  );
}
export function select(rows: Entry[], index: number, keep: boolean) {
  const row = rows[index];
  return rows.map((r, i) =>
    i === index ||
    (row.dir && r.original.startsWith(row.original + "/")) ||
    (keep && r.dir && row.original.startsWith(r.original + "/"))
      ? {
          ...r,
          keep:
            !r.blocked &&
            keep &&
            (i === index || !r.original.endsWith("/.DS_Store")),
        }
      : r,
  );
}
export function invalid(s: string) {
  return (
    !s ||
    /[. ]$|[<>:"/\\|?*\x00-\x1f]|^(con|prn|aux|nul|conin\$|conout\$|(?:com|lpt)[1-9¹²³]) *(\.|$)/i.test(
      s,
    ) ||
    new TextEncoder().encode(s).length > 240
  );
}
export function conflicts(rows: Entry[]) {
  const seen = new Map<string, number>(),
    bad = new Set<number>();
  rows.forEach((r, i) => {
    if (!r.keep) return;
    if (r.name.split("/").some(invalid)) bad.add(i);
    const k = r.name.normalize().toUpperCase().toLowerCase();
    const prev = seen.get(k);
    if (prev !== undefined) {
      bad.add(i);
      bad.add(prev);
    }
    seen.set(k, i);
  });
  return bad;
}
export function bytes(size: number) {
  const i = Math.min(
    4,
    Math.floor(Math.log(Math.max(1, size)) / Math.log(1024)),
  );
  return (
    (size / 1024 ** i).toFixed(i ? 1 : 0) +
    " " +
    ["B", "KB", "MB", "GB", "TB"][i]
  );
}
