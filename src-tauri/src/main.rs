#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use filebridge_core::share::{Transfer, Update};
use filebridge_core::{prepare, scan, Job, Pending, Report, Scan};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex,
    },
};
use tauri::{Emitter, Manager, State};

#[derive(Default)]
struct Session {
    input: Option<Scan>,
    pending: Option<Pending>,
}
#[derive(Default, Clone)]
struct Engine {
    session: Arc<Mutex<Session>>,
    cancel: Arc<AtomicBool>,
    inbox: Arc<Mutex<Option<Arc<Incoming>>>>,
}

type Reply<T> = Result<T, String>;
async fn run<T: Send + 'static>(
    state: State<'_, Engine>,
    work: impl FnOnce(&mut Session, &AtomicBool) -> Reply<T> + Send + 'static,
) -> Reply<T> {
    let engine = state.inner().clone();
    tauri::async_runtime::spawn_blocking(move || {
        let mut s = engine
            .session
            .try_lock()
            .map_err(|_| "Another operation is running")?;
        engine.cancel.store(false, Ordering::Release);
        work(&mut s, &engine.cancel)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn inspect(source: PathBuf, state: State<'_, Engine>) -> Reply<Scan> {
    run(state, move |s, _| {
        if s.pending.is_some() {
            return Err("Review the previous job first".into());
        }
        let input = scan(source).map_err(|e| format!("{e:#}"))?;
        s.input = Some(input.clone());
        Ok(input)
    })
    .await
}
#[tauri::command]
async fn process(job: Job, state: State<'_, Engine>, app: tauri::AppHandle) -> Reply<Report> {
    run(state, move |s, cancel| {
        if s.pending.is_some() {
            return Err("Review the previous job first".into());
        }
        let source = s.input.as_ref().ok_or("Scan a folder or ZIP first")?;
        let result = prepare(source, &job, &|| cancel.load(Ordering::Acquire), &|i, n| {
            if i % ((n / 200).max(1)) == 0 || i == n {
                let _ = app.emit("progress", (i, n));
            }
        })
        .map_err(|e| format!("{e:#}"))?;
        let report = result.report.clone();
        if report.failed.is_empty() {
            result.publish().map_err(|e| format!("{e:#}"))?
        } else {
            s.pending = Some(result)
        }
        Ok(report)
    })
    .await
}
#[tauri::command]
async fn resolve(keep: bool, state: State<'_, Engine>) -> Reply<()> {
    run(state, move |s, _| {
        if keep {
            s.pending
                .as_ref()
                .ok_or("No pending files")?
                .publish()
                .map_err(|e| format!("{e:#}"))?
        }
        s.pending = None;
        Ok(())
    })
    .await
}
#[tauri::command]
fn cancel(state: State<Engine>) {
    state.cancel.store(true, Ordering::Release)
}
struct Incoming {
    id: String,
    cancelled: AtomicBool,
    approved: AtomicBool,
    offered: AtomicBool,
}

#[tauri::command]
fn respond_incoming(id: String, accept: bool, state: State<Engine>) -> Reply<()> {
    let guard = state.inbox.lock().unwrap();
    let current = guard
        .as_ref()
        .filter(|item| item.id == id)
        .ok_or("Request expired")?;
    if accept {
        if !current.offered.load(Ordering::Acquire) {
            return Err("No pending file".into());
        }
        current.approved.store(true, Ordering::Release);
    } else {
        current.cancelled.store(true, Ordering::Release);
    }
    Ok(())
}

// Receiving runs independently of archive jobs and outgoing transfers.
#[tauri::command]
async fn receive(
    id: String,
    folder: Option<PathBuf>,
    updates: tauri::ipc::Channel<Update>,
    app: tauri::AppHandle,
    state: State<'_, Engine>,
) -> Reply<PathBuf> {
    let folder = match folder {
        Some(path) => path,
        None => app.path().download_dir().map_err(|e| e.to_string())?,
    };
    let inbox = state.inbox.clone();
    let current = Arc::new(Incoming {
        id,
        cancelled: false.into(),
        approved: false.into(),
        offered: false.into(),
    });
    if let Some(old) = inbox.lock().unwrap().replace(current.clone()) {
        old.cancelled.store(true, Ordering::Release);
    }
    tauri::async_runtime::spawn_blocking(move || {
        let transfer = Transfer {
            notify: &|event| {
                if current.cancelled.load(Ordering::Acquire) {
                    return;
                }
                if matches!(event, Update::Review { .. }) {
                    current.offered.store(true, Ordering::Release);
                    if let Some(window) = app.get_webview_window("main") {
                        let _ = window.show();
                        let _ = window.unminimize();
                        let _ = window.set_focus();
                    }
                }
                if updates.send(event).is_err() {
                    current.cancelled.store(true, Ordering::Release);
                }
            },
            cancelled: &|| current.cancelled.load(Ordering::Acquire),
            approved: &|| current.approved.load(Ordering::Acquire),
        };
        let result = transfer.receive(&folder).map_err(|e| format!("{e:#}"));
        let mut guard = inbox.lock().unwrap();
        if guard
            .as_ref()
            .is_some_and(|item| Arc::ptr_eq(item, &current))
        {
            *guard = None
        }
        result
    })
    .await
    .map_err(|e| e.to_string())?
}

#[tauri::command]
async fn discover_receivers() -> Reply<Vec<filebridge_core::share::Device>> {
    tauri::async_runtime::spawn_blocking(filebridge_core::share::discover)
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| format!("{e:#}"))
}

#[tauri::command]
async fn share(
    source: PathBuf,
    address: String,
    updates: tauri::ipc::Channel<filebridge_core::share::Update>,
    state: State<'_, Engine>,
) -> Reply<PathBuf> {
    run(state, move |session, cancel| {
        if session.pending.is_some() {
            return Err("Review the previous job first".into());
        }

        let transfer = filebridge_core::share::Transfer {
            notify: &|update| {
                if updates.send(update).is_err() {
                    cancel.store(true, Ordering::Release)
                }
            },
            cancelled: &|| cancel.load(Ordering::Acquire),
            approved: &|| false,
        };
        transfer
            .send(&source, &address)
            .map(|_| source)
            .map_err(|e| format!("{e:#}"))
    })
    .await
}

fn main() {
    tauri::Builder::default()
        .manage(Engine::default())
        .plugin(tauri_plugin_dialog::init())
        .on_window_event(|window, event| {
            if matches!(event, tauri::WindowEvent::Destroyed) {
                if let Some(item) = window.state::<Engine>().inbox.lock().unwrap().take() {
                    item.cancelled.store(true, Ordering::Release);
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            inspect,
            process,
            resolve,
            cancel,
            share,
            receive,
            respond_incoming,
            discover_receivers
        ])
        .run(tauri::generate_context!())
        .expect("FileBridge launch failed");
}
