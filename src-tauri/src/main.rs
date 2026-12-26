// Stops a console window from opening beside the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::HashMap;
use std::sync::Mutex;

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{Manager, State};
use reqzap_core::host::{Entry, Host, ModuleResponse, Run};
use reqzap_core::http::{self, Field, Request, Response};
use reqzap_core::modules::{Installed, Listing, Modules, Proposal, Registry};
use tokio::sync::{mpsc, oneshot};

/// Where the reviewed module list lives. Release builds set this once the
/// public repository exists; until then the Modules screen asks for it.
const REGISTRY: Option<&str> = option_env!("REQZAP_REGISTRY");

struct App {
    client: http::Client,
    host: Host,
    modules: Modules,
    runs: Mutex<HashMap<String, Active>>,
}

struct Active {
    outgoing: mpsc::UnboundedSender<String>,
    /// Dropping this stops the run.
    _stop: oneshot::Sender<()>,
}

type Reply<T> = Result<T, String>;

fn text(error: impl std::fmt::Display) -> String {
    format!("{error:#}")
}

#[tauri::command]
async fn send_http(app: State<'_, App>, request: Request) -> Reply<Response> {
    http::send(&app.client, request).await.map_err(text)
}

#[tauri::command]
fn default_registry() -> Option<String> {
    std::env::var("REQZAP_REGISTRY").ok().or(REGISTRY.map(String::from))
}

#[tauri::command]
async fn list_registry(app: State<'_, App>, address: String) -> Reply<Registry> {
    app.modules.registry(&address).await.map_err(text)
}

#[tauri::command]
fn list_installed(app: State<'_, App>) -> Reply<Vec<Installed>> {
    app.modules.installed().map_err(text)
}

#[tauri::command]
async fn propose_listed(app: State<'_, App>, listing: Listing) -> Reply<Proposal> {
    app.modules.propose_listed(&app.host, &listing).await.map_err(text)
}

#[tauri::command]
async fn propose_github(app: State<'_, App>, link: String) -> Reply<Proposal> {
    app.modules.propose_github(&app.host, &link).await.map_err(text)
}

#[tauri::command]
async fn propose_file(app: State<'_, App>, name: String, bytes: Vec<u8>) -> Reply<Proposal> {
    app.modules.propose_bytes(&app.host, &bytes, &name, false).map_err(text)
}

#[tauri::command]
fn confirm_install(app: State<'_, App>, sha256: String) -> Reply<Installed> {
    app.modules.confirm(&sha256).map_err(text)
}

#[tauri::command]
fn discard_install(app: State<'_, App>, sha256: String) {
    app.modules.discard(&sha256);
}

#[tauri::command]
fn remove_module(app: State<'_, App>, id: String) -> Reply<()> {
    app.modules.remove(&id).map_err(text)
}

#[derive(Serialize)]
struct Finished {
    response: Option<ModuleResponse>,
    stopped: bool,
}

#[tauri::command]
async fn run_module(
    app: State<'_, App>,
    run_id: String,
    module: String,
    url: String,
    mut input: Vec<Field>,
    headers: Vec<Field>,
    log: Channel<Entry>,
) -> Reply<Finished> {
    let (installed, wasm) = app.modules.load(&module).map_err(text)?;
    let (entries, mut entry_stream) = mpsc::unbounded_channel();
    let (outgoing, outgoing_stream) = mpsc::unbounded_channel();
    let (stop, mut stopped) = oneshot::channel();
    app.runs.lock().unwrap().insert(run_id.clone(), Active { outgoing, _stop: stop });

    input.push(Field { name: "url".into(), value: url.clone() });
    let run = app.host.run(
        &wasm,
        Run { permissions: installed.manifest.permissions, url, input, headers, entries, outgoing: outgoing_stream },
    );
    tokio::pin!(run);
    let result = loop {
        tokio::select! {
            biased;
            Some(entry) = entry_stream.recv() => { let _ = log.send(entry); }
            _ = &mut stopped => break Ok(Finished { response: None, stopped: true }),
            done = &mut run => break done.map(|response| Finished { response, stopped: false }).map_err(text),
        }
    };
    while let Ok(entry) = entry_stream.try_recv() {
        let _ = log.send(entry);
    }
    app.runs.lock().unwrap().remove(&run_id);
    result
}

#[tauri::command]
fn send_message(app: State<'_, App>, run_id: String, text: String) -> Reply<()> {
    let runs = app.runs.lock().unwrap();
    let run = runs.get(&run_id).ok_or("The connection is closed")?;
    run.outgoing.send(text).map_err(|_| "The connection is closed".to_string())
}

#[tauri::command]
fn stop_run(app: State<'_, App>, run_id: String) {
    app.runs.lock().unwrap().remove(&run_id);
}

fn main() {
    tauri::Builder::default()
        .setup(|tauri_app| {
            let folder = tauri_app.path().app_data_dir()?.join("modules");
            tauri_app.manage(App {
                client: http::client()?,
                host: Host::new()?,
                modules: Modules::open(folder)?,
                runs: Mutex::default(),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            send_http,
            default_registry,
            list_registry,
            list_installed,
            propose_listed,
            propose_github,
            propose_file,
            confirm_install,
            discard_install,
            remove_module,
            run_module,
            send_message,
            stop_run
        ])
        .run(tauri::generate_context!())
        .expect("the app window could not start");
}
