// Stops a console window from opening beside the app on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{Manager, State};
use tauri_plugin_dialog::DialogExt;
use reqzap_core::folder::{self, Choice};
use reqzap_core::host::{Entry, Host, Imported, ImportedRequest, ModuleResponse, Run};
use reqzap_core::http::{self, Field, Request, Response};
use reqzap_core::library::{Collection, ImportDone, Library, Saved, Stored, Variable};
use reqzap_core::modules::{Installed, Listing, Modules, Proposal, Source};
use reqzap_core::secrets::{Secrets, SystemStore};
use reqzap_core::variables::{fill, fill_all};
use tokio::sync::{mpsc, oneshot};

/// Where modules come from until the person chooses another place.
const MODULE_SOURCE: &str = match option_env!("REQZAP_REGISTRY") {
    Some(chosen) => chosen,
    None => "sixeffs/reqzap",
};

struct App {
    client: http::Client,
    host: Host,
    modules: Modules,
    library: RwLock<Arc<Library>>,
    /// Where requests go until the person chooses another folder.
    standard: PathBuf,
    choice: Choice,
    secrets: Arc<Secrets>,
    runs: Mutex<HashMap<String, Active>>,
}

impl App {
    fn library(&self) -> Arc<Library> {
        self.library.read().unwrap().clone()
    }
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
fn default_source() -> String {
    std::env::var("REQZAP_REGISTRY").unwrap_or_else(|_| MODULE_SOURCE.into())
}

#[tauri::command]
async fn list_modules(app: State<'_, App>, source: String) -> Reply<Vec<Listing>> {
    app.modules.list(&Source::parse(&source).map_err(text)?).await.map_err(text)
}

#[tauri::command]
fn list_installed(app: State<'_, App>) -> Reply<Vec<Installed>> {
    app.modules.installed().map_err(text)
}

#[tauri::command]
async fn propose_listed(app: State<'_, App>, listing: Listing) -> Reply<Proposal> {
    // Only the app's own source counts as reviewed, whatever another list says.
    let own = Source::parse(&default_source()).map_err(text)?;
    let reviewed = own.name.eq_ignore_ascii_case(&listing.repository);
    app.modules.propose_listed(&app.host, &listing, reviewed).await.map_err(text)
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
    standard: String,
    /// The person chose this folder and it isn't there now, for example on a drive that is unplugged.
    missing: bool,
    collections: Vec<Collection>,
}

#[tauri::command]
async fn list_library(app: State<'_, App>) -> Reply<LibraryView> {
    let library = app.library();
    Ok(LibraryView {
        folder: library.root().display().to_string(),
        standard: app.standard.display().to_string(),
        missing: library.root() != app.standard && !library.root().exists(),
        collections: library.collections().map_err(text)?,
    })
}

/// Shows the system's window for choosing a folder.
#[tauri::command]
async fn pick_folder(app: State<'_, App>, window: tauri::WebviewWindow) -> Reply<Option<String>> {
    let (answer, picked) = oneshot::channel();
    let mut dialog = window.dialog().file().set_parent(&window);
    if let Some(start) = app.library().root().ancestors().find(|f| f.is_dir()) {
        dialog = dialog.set_directory(start);
    }
    dialog.pick_folder(|folder| drop(answer.send(folder)));
    let Some(folder) = picked.await.map_err(text)? else { return Ok(None) };
    Ok(Some(folder.into_path().map_err(text)?.display().to_string()))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FolderView {
    /// Some originals couldn't be deleted after they were copied to another drive.
    left: bool,
    /// Why saved secrets couldn't follow their collections.
    secrets_problem: Option<String>,
}

#[tauri::command]
async fn change_folder(app: State<'_, App>, folder: String, bring: bool) -> Reply<FolderView> {
    let old = app.library();
    let folder = folder::prepare(&folder).map_err(text)?;
    if folder::same(old.root(), &folder) {
        return Ok(FolderView { left: false, secrets_problem: None });
    }
    let new = Arc::new(Library::open(folder));
    let moved = if bring {
        let (from, to) = (old.clone(), new.clone());
        let work = move || folder::move_collections(&from, &to).map_err(text);
        tauri::async_runtime::spawn_blocking(work).await.map_err(text)??
    } else {
        folder::Moved::default()
    };
    let standard = folder::same(new.root(), &app.standard);
    if let Err(error) = app.choice.write((!standard).then(|| new.root())) {
        moved.undo();
        return Err(text(error));
    }
    *app.library.write().unwrap() = new;

    let show = |p: PathBuf| p.display().to_string();
    let places: Vec<_> = moved.places().into_iter().map(|(from, to)| (show(from), show(to))).collect();
    let secrets_problem = with_secrets(&app, move |secrets| secrets.follow(&places)).await.err();
    let left = tauri::async_runtime::spawn_blocking(move || moved.finish()).await.map_err(text)?;
    if bring && old.root() == app.standard {
        // This only ever removes an empty folder.
        let _ = std::fs::remove_dir(old.root());
    }
    Ok(FolderView { left, secrets_problem })
}

/// Secrets belong to a collection's full location, so another library's collection of the
/// same name never gets them.
fn home(app: &App, collection: &str) -> String {
    app.library().root().join(collection).display().to_string()
}

/// Runs work that can wait for the system's password prompt, away from the window's own thread.
/// Returns what went wrong, because saved secrets failing never undoes the rest of a command.
async fn with_secrets<T: Send + 'static>(
    app: &App,
    work: impl FnOnce(&Secrets) -> anyhow::Result<T> + Send + 'static,
) -> Reply<T> {
    let secrets = app.secrets.clone();
    tauri::async_runtime::spawn_blocking(move || work(&secrets).map_err(text)).await.map_err(text)?
}

async fn keep_secrets(app: &App, collection: &str, variables: Vec<Variable>) -> Option<String> {
    let home = home(app, collection);
    with_secrets(app, move |secrets| secrets.save(&home, &variables)).await.err()
}

#[tauri::command]
fn secrets_saved(app: State<'_, App>) -> bool {
    app.secrets.on()
}

/// Turns saving on, starting with the values the window knows, or off, which deletes what is saved.
#[tauri::command]
async fn save_secrets(app: State<'_, App>, on: bool, known: HashMap<String, Vec<Variable>>) -> Reply<()> {
    let known: Vec<_> = known.into_iter().map(|(id, variables)| (home(&app, &id), variables)).collect();
    with_secrets(&app, move |secrets| {
        if on {
            secrets.turn_on(known.iter().map(|(home, variables)| (home.clone(), &variables[..])))
        } else {
            secrets.turn_off()
        }
    })
    .await
}

#[tauri::command]
async fn create_collection(app: State<'_, App>, name: String) -> Reply<String> {
    let id = app.library().create(&name).map_err(text)?;
    // An earlier collection of this name may have been deleted by hand.
    keep_secrets(&app, &id, vec![]).await;
    Ok(id)
}

#[tauri::command]
async fn delete_collection(app: State<'_, App>, collection: String) -> Reply<bool> {
    let left = app.library().delete_collection(&collection).map_err(text)?;
    keep_secrets(&app, &collection, vec![]).await;
    Ok(left)
}

/// The names of imported requests that a collection already has.
#[tauri::command]
async fn already_saved(app: State<'_, App>, collection: String, requests: Vec<ImportedRequest>) -> Reply<Vec<String>> {
    app.library().already_saved(&collection, &requests).map_err(text)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ImportView {
    #[serde(flatten)]
    done: ImportDone,
    /// Why its secrets couldn't be saved, if they should have been.
    secrets_problem: Option<String>,
}

#[tauri::command]
async fn import_collection(
    app: State<'_, App>,
    name: String,
    into: Option<String>,
    requests: Vec<ImportedRequest>,
    variables: Vec<Variable>,
    replace: bool,
) -> Reply<ImportView> {
    let done = app.library().import(&name, into.as_deref(), &requests, &variables, replace).map_err(text)?;
    let secrets_problem = keep_secrets(&app, &done.collection, variables).await;
    Ok(ImportView { done, secrets_problem })
}

#[tauri::command]
fn read_request(app: State<'_, App>, path: String) -> Reply<Saved> {
    app.library().read(&path).map_err(text)
}

#[tauri::command]
fn save_new_request(app: State<'_, App>, collection: String, request: Saved, replace: bool) -> Reply<Stored> {
    app.library().save_new(&collection, &[], &request, replace).map_err(text)
}

#[tauri::command]
fn update_request(app: State<'_, App>, path: String, request: Saved) -> Reply<Stored> {
    app.library().update(&path, &request).map_err(text)
}

#[tauri::command]
fn delete_request(app: State<'_, App>, path: String) -> Reply<()> {
    app.library().delete(&path).map_err(text)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct VariablesView {
    variables: Vec<Variable>,
    /// Why saved secrets couldn't be filled in.
    secrets_problem: Option<String>,
}

#[tauri::command]
async fn read_variables(app: State<'_, App>, collection: String) -> Reply<VariablesView> {
    let variables = app.library().variables(&collection).map_err(text)?;
    let (home, mut filled) = (home(&app, &collection), variables.clone());
    let done = with_secrets(&app, move |secrets| secrets.fill_in(&home, &mut filled).map(|()| filled)).await;
    Ok(match done {
        Ok(variables) => VariablesView { variables, secrets_problem: None },
        Err(problem) => VariablesView { variables, secrets_problem: Some(problem) },
    })
}

/// Returns why the secrets among them couldn't be saved, if they should have been.
#[tauri::command]
async fn save_variables(app: State<'_, App>, collection: String, variables: Vec<Variable>) -> Reply<Option<String>> {
    app.library().set_variables(&collection, &variables).map_err(text)?;
    Ok(keep_secrets(&app, &collection, variables).await)
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .setup(|tauri_app| {
            let paths = tauri_app.path();
            let data = paths.app_data_dir()?;
            // Some systems have no Documents folder.
            let standard: PathBuf = match std::env::var_os("REQZAP_LIBRARY") {
                Some(chosen) => chosen.into(),
                None => paths.document_dir().or_else(|_| paths.app_data_dir())?.join("Reqzap"),
            };
            let choice = Choice::at(data.join("library-folder.txt"));
            let library = choice.read()?.unwrap_or_else(|| standard.clone());
            tauri_app.manage(App {
                client: http::client()?,
                host: Host::new()?,
                modules: Modules::open(data.join("modules"))?,
                library: RwLock::new(Arc::new(Library::open(library))),
                standard,
                choice,
                // The uninstaller removes a Windows credential by this name.
                secrets: Arc::new(Secrets::open(data.join("secrets.bin"), SystemStore { name: "Reqzap saved secrets" })),
                runs: Mutex::default(),
            });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            send_http,
            default_source,
            list_modules,
            list_installed,
            propose_listed,
            propose_file,
            confirm_install,
            discard_install,
            remove_module,
            run_module,
            send_message,
            stop_run,
            convert,
            list_library,
            pick_folder,
            change_folder,
            secrets_saved,
            save_secrets,
            create_collection,
            delete_collection,
            already_saved,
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
