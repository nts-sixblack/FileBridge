import { useEffect, useMemo, useState, useRef } from "react";
import { createRoot } from "react-dom/client";
import { invoke, isTauri } from "@tauri-apps/api/core";
import { getCurrentWindow, LogicalSize } from "@tauri-apps/api/window";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import {
  ArrowRight,
  ArrowLeft,
  FolderOpen,
  Folder,
  FileArchive,
  ShieldCheck,
  CheckCircle2,
  TriangleAlert,
  Search,
  RefreshCw,
  File,
  ChevronDown,
  FolderInput,
  LoaderCircle,
} from "lucide-react";
import {
  Entry,
  Report,
  Scan,
  bytes,
  select,
  rename,
  conflicts,
  invalid,
  leaf,
} from "./model";
import Inbox from "./Inbox";
import Share from "./Share";
import "./style.css";

function resize(large: boolean) {
  if (!isTauri()) return;
  const w = getCurrentWindow();
  void w
    .setSize(new LogicalSize(large ? 1000 : 620, large ? 740 : 510))
    .then(() => w.center())
    .catch(console.warn);
}
function App() {
  const [sharing, setSharing] = useState<string>();
  const [input, setInput] = useState<Scan>(),
    [rows, setRows] = useState<Entry[]>([]);
  const [busy, setBusy] = useState(""),
    [error, setError] = useState(""),
    [drag, setDrag] = useState(false);
  const [dest, setDest] = useState(""),
    [zip, setZip] = useState(true),
    [deep, setDeep] = useState(false),
    [title, setTitle] = useState("");
  const [report, setReport] = useState<Report>(),
    [pending, setPending] = useState(false),
    [progress, setProgress] = useState(0);
  const [query, setQuery] = useState(""),
    [filter, setFilter] = useState("All"),
    [page, setPage] = useState(0);
  const load = useRef<(path: string) => void>(() => {});
  async function task(label: string, action: () => Promise<void>) {
    setBusy(label);
    setError("");
    setProgress(0);
    try {
      await action();
    } catch (e) {
      setError(String(e));
    } finally {
      setBusy("");
    }
  }
  async function scan(source: string) {
    await task("Checking files", async () => {
      const data = await invoke<Scan>("inspect", { source });
      setInput(data);
      setRows(data.entries);
      setZip(!data.archive);
      setTitle(data.stem + (data.archive ? " recovered" : " ready"));
      setDeep(false);
      setDest(
        source.slice(
          0,
          Math.max(source.lastIndexOf("/"), source.lastIndexOf("\\")) + 1,
        ),
      );
      setReport(undefined);
      setPage(0);
      setQuery("");
      setFilter("All");
      resize(true);
    });
  }
  load.current = (path) => {
    setDrag(false);
    if (!busy && !input && sharing === undefined) void scan(path);
  };
  useEffect(() => {
    if (!isTauri()) return;
    const dragListener = getCurrentWebview().onDragDropEvent(
      ({ payload: p }) => {
        if (p.type === "drop") {
          setDrag(false);
          if (p.paths.length === 1) load.current(p.paths[0]);
          else setError("Choose one folder or ZIP at a time.");
        } else setDrag(p.type !== "leave");
      },
    );
    const progressListener = listen<[number, number]>(
      "progress",
      ({ payload: [i, n] }) => setProgress(i / n),
    );
    return () => {
      void dragListener.then((f) => f());
      void progressListener.then((f) => f());
    };
  }, []);
  async function browse(folder: boolean, target = false) {
    try {
      const result = await open(
        folder
          ? { directory: true }
          : { filters: [{ name: "ZIP archive", extensions: ["zip"] }] },
      );
      if (result) {
        if (target) setDest(result);
        else await scan(result);
      }
    } catch (e) {
      setError(String(e));
    }
  }
  function reset() {
    setInput(undefined);
    setReport(undefined);
    setError("");
    setDrag(false);
    resize(false);
  }
  const bad = useMemo(() => conflicts(rows), [rows]);
  const selected = rows.filter((r) => r.keep),
    files = selected.filter((r) => !r.dir);
  const skips = rows.length - selected.length;
  const review = (r: Entry, i: number) =>
    r.notes.length ||
    !r.keep ||
    bad.has(i) ||
    r.original !== r.name ||
    (!zip && dest.length + title.length + r.name.length >= 257);
  const visible = rows
    .map((r, i) => ({ r, i }))
    .filter(
      ({ r, i }) =>
        (filter === "All" || (filter === "Skipped" ? !r.keep : review(r, i))) &&
        [r.name, r.original, ...r.notes]
          .join(" ")
          .toLowerCase()
          .includes(query.toLowerCase()),
    );
  const pageIndex = Math.min(
    page,
    Math.max(0, Math.ceil(visible.length / 60) - 1),
  );
  function save() {
    void task("Preparing and verifying", async () => {
      const result = await invoke<Report>("process", {
        job: {
          destination: dest,
          title,
          zip,
          deep,
          choices: rows.map(({ name, keep }) => ({ name, keep })),
        },
      });
      setReport(result);
      setPending(!!result.failed.length);
    });
  }
  function resolve(keep: boolean) {
    void task(keep ? "Saving" : "Discarding", async () => {
      await invoke("resolve", { keep });
      setPending(false);
      if (!keep) setReport(undefined);
    });
  }
  return (
    <main className={input ? "workspace" : "home"}>
      <header>
        {input && sharing === undefined && !pending && !busy && (
          <button aria-label="Back to start" className="flat" onClick={reset}>
            <ArrowLeft />
          </button>
        )}
        <img
          src={new URL("./mark.svg", import.meta.url).href}
          width="32"
          alt=""
        />
        FileBridge <span className="spacer" />
        <Inbox />
      </header>
      {error && (
        <div role="alert" className="warning">
          <TriangleAlert />
          {error}
          <button className="flat" onClick={() => setError("")}>
            Dismiss
          </button>
        </div>
      )}
      {sharing !== undefined ? (
        <Share initial={sharing} back={() => setSharing(undefined)} />
      ) : busy ? (
        <section className="center" role="status">
          <LoaderCircle className="spin" />
          <h2>{busy}…</h2>
          {busy.startsWith("Preparing") && (
            <>
              <progress value={progress} max={1} />
              <button onClick={() => void invoke("cancel")}>Cancel</button>
            </>
          )}
        </section>
      ) : !input ? (
        <section className={"drop " + (drag ? "drag" : "")}>
          <div className="art">
            <Folder size={68} />
            <FileArchive size={47} />
            <span>
              <ArrowRight />
            </span>
          </div>
          <h1>
            {drag ? "Release to check files" : "Drop a folder or ZIP here"}
          </h1>
          <p>Prepare a folder for sharing or recover files from a ZIP.</p>
          <div className="actions">
            <button className="primary" onClick={() => browse(true)}>
              <FolderOpen />
              Choose folder
            </button>
            <button onClick={() => browse(false)}>
              <FileArchive />
              Open ZIP
            </button>
          </div>
          <button
            className="shareLink"
            onClick={() => {
              setError("");
              setSharing("");
            }}
          >
            Send a file
          </button>
          <small>
            <ShieldCheck />
            Review changes before saving. Originals stay intact.
          </small>
        </section>
      ) : report ? (
        <section className="center result">
          {pending || report.incomplete ? (
            <TriangleAlert size={42} />
          ) : (
            <CheckCircle2 size={42} />
          )}
          <h1>
            {pending
              ? "Review recovered files"
              : report.incomplete
                ? "Partial recovery saved"
                : "Output saved"}
          </h1>
          <p>
            {report.saved} {report.saved === 1 ? "file" : "files"}{" "}
            {pending ? "verified" : "saved"} · {report.skipped.length} skipped{" "}
            {report.skipped.length === 1 ? "entry" : "entries"} ·{" "}
            {report.failed.length} failed
          </p>
          <code>{report.path}</code>
          <div className="list">
            {[...report.failed, ...report.skipped].map((x, i) => (
              <div key={i}>{x}</div>
            ))}
          </div>
          <div className="actions">
            {pending ? (
              <>
                <button onClick={() => resolve(false)}>Discard</button>
                <button className="primary" onClick={() => resolve(true)}>
                  Keep {report.saved} files
                </button>
              </>
            ) : (
              <>
                {" "}
                {zip && (
                  <button onClick={() => setSharing(report.path)}>
                    Send ZIP
                  </button>
                )}{" "}
                <button className="primary" onClick={reset}>
                  Check more files
                </button>
              </>
            )}
          </div>
        </section>
      ) : (
        <>
          <div className="summary">
            <div className="badge">
              {input.archive ? <FileArchive /> : <Folder />}
            </div>
            <div className="grow">
              <h2 title={input.source}>
                {input.stem}
                {input.archive ? ".zip" : ""}
              </h2>
              <small>
                {files.length} {files.length === 1 ? "file" : "files"} selected
                · {bytes(files.reduce((n, r) => n + r.size, 0))} · {skips}{" "}
                skipped {skips === 1 ? "entry" : "entries"}
              </small>
            </div>
            <button
              onClick={() => {
                setRows(input.entries);
                setError("");
              }}
            >
              <RefreshCw />
              Reset fixes
            </button>
          </div>
          <div className="toolbar">
            <div className="tabs">
              {["All", "Review", "Skipped"].map((x) => (
                <button
                  key={x}
                  aria-pressed={filter === x}
                  onClick={() => {
                    setFilter(x);
                    setPage(0);
                  }}
                >
                  {x} {x === "Review" ? rows.filter(review).length : ""}
                </button>
              ))}
            </div>
            <div className="spacer" />
            <label className="search">
              <Search />
              <input
                placeholder="Find a file"
                value={query}
                onChange={(e) => {
                  setPage(0);
                  setQuery(e.target.value);
                }}
              />
            </label>
          </div>
          <div className="table">
            <div className="row labels">
              <span>Original path</span>
              <span>Output name</span>
              <span>Status</span>
            </div>
            {visible
              .slice(pageIndex * 60, pageIndex * 60 + 60)
              .map(({ r, i }) => (
                <div key={i} className={"row " + (!r.keep ? "muted" : "")}>
                  <label title={r.original}>
                    <input
                      type="checkbox"
                      disabled={r.blocked}
                      checked={r.keep}
                      onChange={(e) =>
                        setRows(select(rows, i, e.target.checked))
                      }
                    />
                    {r.dir ? <Folder /> : <File />}
                    <span>{r.original}</span>
                  </label>
                  {r.blocked ? (
                    <span>Blocked</span>
                  ) : (
                    <input
                      aria-label={"Output name for " + r.original}
                      title={r.name}
                      disabled={!r.keep}
                      value={leaf(r.name)}
                      onChange={(e) => {
                        if (!e.target.value.includes("/"))
                          setRows(rename(rows, i, e.target.value));
                      }}
                    />
                  )}
                  <span
                    className={
                      bad.has(i) ? "red" : review(r, i) ? "warn" : "ok"
                    }
                  >
                    {bad.has(i)
                      ? "Invalid or duplicate"
                      : !zip &&
                          dest.length + title.length + r.name.length >= 257
                        ? "Long path · shorten destination"
                        : r.notes.join(" · ") ||
                          (!r.keep
                            ? "Skipped"
                            : r.name === r.original
                              ? "Ready"
                              : "Renamed")}
                  </span>
                </div>
              ))}
            {!visible.length && (
              <p className="empty">
                {rows.length ? "No matching entries" : "This input is empty."}
              </p>
            )}
          </div>
          {visible.length > 60 && (
            <div className="pages">
              <button
                disabled={!pageIndex}
                onClick={() => setPage(pageIndex - 1)}
              >
                Previous
              </button>
              {pageIndex + 1} / {Math.ceil(visible.length / 60)}
              <button
                disabled={(pageIndex + 1) * 60 >= visible.length}
                onClick={() => setPage(pageIndex + 1)}
              >
                Next
              </button>
            </div>
          )}
          <section className="settings">
            <label>
              Save as
              <div className="field">
                <input
                  value={title}
                  onChange={(e) => setTitle(e.target.value)}
                />
                {zip && ".zip"}
              </div>
            </label>
            <label>
              Format
              <select
                value={zip ? "zip" : "folder"}
                onChange={(e) => setZip(e.target.value === "zip")}
              >
                <option value="zip">ZIP archive</option>
                <option value="folder">Folder</option>
              </select>
            </label>
            <label>
              Destination
              <button title={dest} onClick={() => browse(true, true)}>
                <FolderInput />
                <span>{dest}</span>
                <ChevronDown />
              </button>
            </label>
          </section>
          <footer>
            {bad.size || invalid(title) ? (
              <span className="red">
                Fix invalid or duplicate names before saving.
              </span>
            ) : zip ? (
              <small>
                <ShieldCheck />
                Verify ZIP after creation
              </small>
            ) : (
              <label>
                <input
                  type="checkbox"
                  checked={deep}
                  onChange={(e) => setDeep(e.target.checked)}
                />
                Deep verification
              </label>
            )}
            <div className="spacer" />
            <button
              className="primary"
              disabled={
                !!bad.size || !selected.length || invalid(title) || !dest
              }
              onClick={save}
            >
              {zip ? "Create ZIP" : input.archive ? "Extract" : "Copy"}
              {skips ? " · skip " + skips : ""}
              <ArrowRight />
            </button>
          </footer>
        </>
      )}
    </main>
  );
}
createRoot(document.getElementById("root")!).render(<App />);
