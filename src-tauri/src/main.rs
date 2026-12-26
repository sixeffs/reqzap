// Stops a console window from opening beside the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::HashMap;
use std::sync::Mutex;

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{Manager, State};
use reqzap_core::host::{Entry, Host, Imported, ImportedRequest, ModuleResponse, Run};
use reqzap_core::http::{self, Field, Request, Response};
use reqzap_core::library::{Collection, Library, Saved, Stored, Variable};
use reqzap_core::modules::{Installed, Listing, Modules, Proposal, Registry};
use reqzap_core::variables::{fill, fill_all};
use tokio::sync::{mpsc, oneshot};

/// Where the reviewed module list lives. Release builds set this once the
/// public repository exists; until then the Modules screen asks for it.
const REGISTRY: Option<&str> = option_env!("REQZAP_REGISTRY");

struct App {
    client: http::Client,
    host: Host,
    modules: Modules,
    library: Library,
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
async fn send_http(app: State<'_, App>, mut request: Request, variables: Vec<Field>) -> Reply<Response> {
    request.url = fill_all(&request.url, &variables).map_err(text)?;
    fill_headers(&mut request.headers, &variables)?;
    request.body = request.body.map(|body| fill(&body, &variables));
    http::send(&app.client, request).await.map_err(text)
}

fn fill_headers(headers: &mut [Field], variables: &[Field]) -> Reply<()> {
    for header in headers {
        header.value = fill_all(&header.value, variables).map_err(text)?;
    }
    Ok(())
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
    mut headers: Vec<Field>,
    variables: Vec<Field>,
    log: Channel<Entry>,
) -> Reply<Finished> {
    let url = fill_all(&url, &variables).map_err(text)?;
    fill_headers(&mut headers, &variables)?;
    for field in &mut input {
        field.value = fill(&field.value, &variables);
    }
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

/// Reads text with an importer module. Nothing is saved yet.
#[tauri::command]
async fn convert(app: State<'_, App>, module: String, source: String) -> Reply<Imported> {
    let (_, wasm) = app.modules.load(&module).map_err(text)?;
    app.host.import(&wasm, &source).await.map_err(text)
}

#[derive(Serialize)]
struct LibraryView {
    folder: String,
    collections: Vec<Collection>,
}

#[tauri::command]
async fn list_library(app: State<'_, App>) -> Reply<LibraryView> {
    Ok(LibraryView {
        folder: app.library.root().display().to_string(),
        collections: app.library.collections().map_err(text)?,
    })
}

#[tauri::command]
fn create_collection(app: State<'_, App>, name: String) -> Reply<String> {
    app.library.create(&name).map_err(text)
}

#[derive(Serialize)]
struct ImportDone {
    collection: String,
    withheld: Vec<String>,
}

#[tauri::command]
async fn import_collection(
    app: State<'_, App>,
    name: String,
    requests: Vec<ImportedRequest>,
    variables: Vec<Variable>,
) -> Reply<ImportDone> {
    let (collection, withheld) = app.library.import(&name, &requests, &variables).map_err(text)?;
    Ok(ImportDone { collection, withheld })
}

#[tauri::command]
fn read_request(app: State<'_, App>, path: String) -> Reply<Saved> {
    app.library.read(&path).map_err(text)
}

#[tauri::command]
fn save_new_request(app: State<'_, App>, collection: String, request: Saved) -> Reply<Stored> {
    app.library.save_new(&collection, &[], &request).map_err(text)
}

#[tauri::command]
fn update_request(app: State<'_, App>, path: String, request: Saved) -> Reply<Stored> {
    app.library.update(&path, &request).map_err(text)
}

#[tauri::command]
fn delete_request(app: State<'_, App>, path: String) -> Reply<()> {
    app.library.delete(&path).map_err(text)
}

#[tauri::command]
fn read_variables(app: State<'_, App>, collection: String) -> Reply<Vec<Variable>> {
    app.library.variables(&collection).map_err(text)
}

#[tauri::command]
fn save_variables(app: State<'_, App>, collection: String, variables: Vec<Variable>) -> Reply<()> {
    app.library.set_variables(&collection, &variables).map_err(text)
}

fn main() {
    tauri::Builder::default()
        .setup(|tauri_app| {
            let paths = tauri_app.path();
            let folder = paths.app_data_dir()?.join("modules");
            // Some systems have no Documents folder.
            let library = match std::env::var_os("REQZAP_LIBRARY") {
                Some(chosen) => chosen.into(),
                None => paths.document_dir().or_else(|_| paths.app_data_dir())?.join("Reqzap"),
            };
            tauri_app.manage(App {
                client: http::client()?,
                host: Host::new()?,
                modules: Modules::open(folder)?,
                library: Library::open(library),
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
            stop_run,
            convert,
            list_library,
            create_collection,
            import_collection,
            read_request,
            save_new_request,
            update_request,
            delete_request,
            read_variables,
            save_variables
        ])
        .run(tauri::generate_context!())
        .expect("the app window could not start");
}
