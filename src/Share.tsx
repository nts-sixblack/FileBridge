import { useState, useEffect } from "react";
import { Channel, invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { ArrowLeft, Monitor, CheckCircle2, File } from "lucide-react";
import { bytes } from "./model";

export type Update =
  | { stage: "waiting"; addresses: string[]; name: string; folder: string }
  | { stage: "review"; code: string; peer: string; name: string; size: number }
  | { stage: "progress"; done: number; size: number };
type SenderState =
  | Exclude<Update, { stage: "waiting" }>
  | { stage: "connecting" | "cancelling" }
  | { stage: "complete"; path: string };

type Device = { name: string; address: string };

function Receivers({
  pick,
  back,
}: {
  pick: (device: Device) => void;
  back: () => void;
}) {
  const [devices, setDevices] = useState<Device[]>([]),
    [address, setAddress] = useState(""),
    [problem, setProblem] = useState("");
  useEffect(() => {
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    async function scan() {
      try {
        const list = await invoke<Device[]>("discover_receivers");
        if (stopped) return;
        setDevices(list);
        setProblem("");
      } catch (e) {
        if (stopped) return;
        setDevices([]);
        setProblem(String(e));
      }
      timer = setTimeout(scan, 1800);
    }
    void scan();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, []);
  return (
    <>
      <div className="actions">
        <button className="flat" onClick={back} aria-label="Go back">
          <ArrowLeft />
        </button>
        <h1>Choose a receiver</h1>
      </div>
      <p>
        Keep FileBridge open on the other computer. Its name appears in the
        header.
      </p>
      {devices.map((d) => (
        <button className="receiver" key={d.address} onClick={() => pick(d)}>
          <Monitor />
          {d.name}
          <span className="spacer" />
          <small>{d.address}</small>
        </button>
      ))}
      {!devices.length && (
        <small role="status">
          {problem || "Looking for nearby receivers…"}
        </small>
      )}
      <details>
        <summary>Connect by address</summary>
        <form
          className="actions"
          onSubmit={(e) => {
            e.preventDefault();
            pick({ address: address.trim(), name: "" });
          }}
        >
          <input
            aria-label="Receiver address"
            className="field grow"
            placeholder="192.168.1.10:53120"
            value={address}
            onChange={(e) => setAddress(e.target.value)}
          />
          <button disabled={!address.trim()}>Connect</button>
        </form>
      </details>
    </>
  );
}

export default function Share({
  initial,
  back,
}: {
  initial: string;
  back: () => void;
}) {
  const [source, setSource] = useState(initial),
    [searching, setSearching] = useState(false),
    [receiver, setReceiver] = useState<Device>(),
    [error, setError] = useState(""),
    [status, setStatus] = useState<SenderState>();

  async function choose() {
    try {
      const result = await open({ directory: false });
      if (result) setSource(result);
    } catch (e) {
      setError(String(e));
    }
  }
  async function start(device: Device) {
    setReceiver(device);
    setSearching(false);
    setStatus({ stage: "connecting" });
    setError("");
    try {
      const updates = new Channel<SenderState>();
      updates.onmessage = (update) =>
        setStatus((prev) =>
          prev && prev.stage !== "complete" && prev.stage !== "cancelling"
            ? update
            : prev,
        );
      const path = await invoke<string>("share", {
        source,
        address: device.address,
        updates,
      });
      setStatus({ stage: "complete", path });
    } catch (e) {
      setStatus(undefined);
      if (String(e) !== "Transfer cancelled") setError(String(e));
    }
  }
  async function cancel() {
    setStatus({ stage: "cancelling" });
    try {
      await invoke("cancel");
    } catch (e) {
      setError(String(e));
      setStatus(status);
    }
  }
  return (
    <section className="sharing">
      {searching ? (
        <Receivers pick={start} back={() => setSearching(false)} />
      ) : !status ? (
        <>
          <div className="actions">
            <button className="flat" onClick={back} aria-label="Go back">
              <ArrowLeft />
            </button>
            <h1>Share a file</h1>
          </div>
          <p>
            Choose one file, or prepare a ZIP first to share a folder. Both
            computers must be on the same private network.
          </p>
          <div className="actions">
            <button onClick={choose}>
              <File />
              Choose file
            </button>
            <span title={source} dir="auto">
              {source || "No file selected"}
            </span>
          </div>
          <button
            className="primary"
            disabled={!source}
            onClick={() => setSearching(true)}
          >
            Find receivers
          </button>
        </>
      ) : status.stage === "complete" ? (
        <>
          <CheckCircle2 size={36} />
          <h1>File sent</h1>
          <code>{status.path}</code>
          <button className="primary" onClick={back}>
            Done
          </button>
        </>
      ) : (
        <div role="status">
          {status.stage === "review" ? (
            <>
              <h1>Waiting for receiver approval</h1>
              <small>
                To · {receiver?.name} {status.peer}
              </small>
              <strong>
                {status.name} · {bytes(status.size)}
              </strong>

              <div className="pairCode">
                Verification code{" "}
                <strong>
                  {status.code.slice(0, 3)} {status.code.slice(3)}
                </strong>
              </div>
              <p>
                The transfer starts when the receiver accepts. Request expires
                in 2 minutes.
              </p>
            </>
          ) : status.stage === "progress" ? (
            <>
              <h1>{status.done === status.size ? "Verifying" : "Sending"}…</h1>
              <progress value={status.done} max={status.size || 1} />
              <span>
                {bytes(status.done)} of {bytes(status.size)}
              </span>
            </>
          ) : (
            <h2>
              {
                {
                  connecting: "Connecting to receiver",
                  cancelling: "Cancelling",
                }[status.stage]
              }
              …
            </h2>
          )}
          <button disabled={status.stage === "cancelling"} onClick={cancel}>
            Cancel
          </button>
        </div>
      )}
      {error && (
        <div className="warning" role="alert">
          {error}
        </div>
      )}
    </section>
  );
}
