import { useEffect, useRef, useState } from "react";
import { Channel, invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { Download } from "lucide-react";
import type { Update } from "./Share";
import { bytes } from "./model";

type Ready = Extract<Update, { stage: "waiting" }>;
type Alert =
  | Exclude<Update, Ready>
  | { stage: "saved"; path: string }
  | { stage: "error"; message: string };

export default function Inbox() {
  const [ready, setReady] = useState<Ready>(),
    [alert, setAlert] = useState<Alert>(),
    [settings, setSettings] = useState(false),
    [paused, setPaused] = useState(false),
    [folder, setFolder] = useState<string>(),
    [problem, setProblem] = useState(""),
    [responding, setResponding] = useState(false);
  const request = useRef(""),
    modal = useRef<HTMLDialogElement>(null);
  const visible = !!alert || settings;
  useEffect(() => {
    if (visible) modal.current?.showModal();
    else modal.current?.close();
  }, [visible]);
  useEffect(() => {
    if (paused || !("__TAURI_INTERNALS__" in window)) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    async function listen() {
      const id = crypto.randomUUID();
      request.current = id;
      let offered = false;
      try {
        const updates = new Channel<Update>();
        updates.onmessage = (event) => {
          if (stopped || request.current !== id) return;
          if (event.stage === "waiting") {
            setReady(event);
            setProblem("");
            return;
          }
          offered = true;
          setSettings(false);
          setResponding(false);
          setAlert(event);
        };
        const path = await invoke<string>("receive", {
          id,
          folder: folder ?? null,
          updates,
        });
        if (!stopped) setAlert({ stage: "saved", path });
      } catch (e) {
        if (stopped) return;
        if (offered)
          setAlert(
            String(e) === "Transfer cancelled"
              ? undefined
              : { stage: "error", message: String(e) },
          );
        else setProblem(String(e));
      } finally {
        if (!stopped) {
          request.current = "";
          setReady(undefined);
          timer = setTimeout(listen, offered ? 150 : 3000);
        }
      }
    }
    void listen();
    return () => {
      stopped = true;
      clearTimeout(timer);
      if (request.current)
        void invoke("respond_incoming", {
          id: request.current,
          accept: false,
        }).catch(() => {});
      setReady(undefined);
    };
  }, [folder, paused]);
  async function respond(accept: boolean) {
    const id = request.current;
    setResponding(true);
    try {
      await invoke("respond_incoming", { id, accept });
    } catch (e) {
      if (request.current === id) {
        setResponding(false);
        setProblem(String(e));
      }
    }
  }
  async function choose() {
    try {
      const result = await open({ directory: true });
      if (result && modal.current?.querySelector("[data-settings]"))
        setFolder(result);
    } catch (e) {
      setProblem(String(e));
    }
  }
  function dismiss() {
    if (alert?.stage === "review" || alert?.stage === "progress")
      void respond(false);
    else {
      setAlert(undefined);
      setSettings(false);
    }
  }
  return (
    <>
      <button
        className="flat inboxStatus"
        aria-label="Receiving settings"
        onClick={() => setSettings(true)}
      >
        <Download />
        {paused
          ? "Receiving paused"
          : (ready?.name ?? (problem ? "Receiving offline" : "Receiving"))}
      </button>
      <dialog
        ref={modal}
        className="inbox"
        role={alert?.stage === "review" ? "alertdialog" : "dialog"}
        aria-labelledby="inboxTitle"
        onCancel={(e) => {
          e.preventDefault();
          dismiss();
        }}
      >
        {alert?.stage === "review" ? (
          <>
            <h1 id="inboxTitle">Accept this file?</h1>
            <small>From {alert.peer} · Request expires in 2 minutes</small>
            <strong>
              <bdi>{alert.name}</bdi> · {bytes(alert.size)}
            </strong>
            <code>Save to {ready?.folder}</code>
            <p>
              Only accept files you expect. Compare the code with the sender to
              verify the connection.
            </p>
            <strong>
              Verification code · {alert.code.slice(0, 3)} {alert.code.slice(3)}
            </strong>
            <div className="actions">
              <button disabled={responding} onClick={dismiss}>
                Decline
              </button>
              <button
                className="primary"
                disabled={responding}
                onClick={() => respond(true)}
              >
                Accept and save
              </button>
            </div>
          </>
        ) : alert?.stage === "progress" ? (
          <>
            <h1 id="inboxTitle">Receiving file</h1>
            <progress value={alert.done} max={alert.size || 1} />
            <small>
              {bytes(alert.done)} of {bytes(alert.size)}
            </small>
            <button disabled={responding} onClick={dismiss}>
              Cancel
            </button>
          </>
        ) : alert ? (
          <>
            <h1 id="inboxTitle">
              {alert.stage === "saved" ? "File saved" : "Transfer ended"}
            </h1>
            <code>{alert.stage === "saved" ? alert.path : alert.message}</code>
            <button onClick={dismiss}>Done</button>
          </>
        ) : settings ? (
          <>
            <h1 id="inboxTitle" data-settings>
              Receiving settings
            </h1>
            <p>
              {paused
                ? "Receiving is paused."
                : "Nearby FileBridge users can send requests while the app is open. You approve each file."}
            </p>
            {ready && (
              <>
                <strong>{ready.name}</strong>
                <code>{ready.addresses.join(" · ")}</code>
              </>
            )}
            <code>Save to {folder ?? ready?.folder ?? "Downloads"}</code>
            {problem && <div role="alert">{problem}</div>}
            <button onClick={choose}>Change folder</button>
            <div className="actions">
              <button onClick={() => setPaused(!paused)}>
                {paused ? "Resume receiving" : "Pause receiving"}
              </button>
              <button className="primary" onClick={dismiss}>
                Done
              </button>
            </div>
          </>
        ) : null}
      </dialog>
    </>
  );
}
