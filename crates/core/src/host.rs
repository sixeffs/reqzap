//! Runs modules inside a WebAssembly sandbox.
//!
//! A module has no files, no environment variables and no sockets of its own.
//! Its only way out is the `host` interface below, where every call is checked.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use anyhow::{anyhow, bail, Context, Result};
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::{client::IntoClientRequest, http as ws_http, Message};
use url::Url;
use wasmtime::component::{Component, HasSelf, Linker, Resource, ResourceTable};
use wasmtime::{Config, Engine, Store, StoreLimits, StoreLimitsBuilder, UpdateDeadline};
use wasmtime_wasi::{WasiCtx, WasiCtxView, WasiView};

use crate::http::{self, Field};
use crate::modules::Permission;

mod bindings {
    wasmtime::component::bindgen!({
        path: "../../wit",
        world: "request-type",
        imports: { default: async | trappable },
        exports: { default: async },
        with: { "reqzap:module/host.live-connection": super::LiveConnection },
    });
}
use bindings::reqzap::module::{host as api, types};

const TICK: Duration = Duration::from_millis(50);
/// Ten seconds of solid computing. Waiting for a server doesn't count.
const MAX_BUSY_TICKS: u32 = 200;
const MAX_MEMORY: usize = 256 * 1024 * 1024;

type Socket = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;

pub struct LiveConnection {
    socket: Socket,
}

/// A line for the message log.
#[derive(Clone, Debug, Serialize)]
pub struct Entry {
    pub kind: &'static str,
    pub text: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct ModuleResponse {
    pub status: u16,
    pub headers: Vec<Field>,
    pub body: String,
}

pub struct Run {
    pub permissions: Vec<Permission>,
    /// The address the person typed. The module may reach only this server.
    pub url: String,
    pub input: Vec<Field>,
    pub headers: Vec<Field>,
    pub entries: mpsc::UnboundedSender<Entry>,
    pub outgoing: mpsc::UnboundedReceiver<String>,
}

pub struct Host {
    engine: Engine,
    linker: Linker<State>,
    compiled: Mutex<HashMap<String, Component>>,
}

impl Host {
    pub fn new() -> Result<Self> {
        let mut config = Config::new();
        config.epoch_interruption(true);
        let engine = Engine::new(&config).map_err(|e| anyhow!("{e:#}"))?;

        let mut linker = Linker::new(&engine);
        wasmtime_wasi::p2::add_to_linker_async(&mut linker).map_err(|e| anyhow!("{e:#}"))?;
        bindings::RequestType::add_to_linker::<_, HasSelf<_>>(&mut linker, |state: &mut State| state)
            .map_err(|e| anyhow!("{e:#}"))?;

        let ticker = engine.weak();
        std::thread::Builder::new().name("module-ticker".into()).spawn(move || {
            while let Some(engine) = ticker.upgrade() {
                engine.increment_epoch();
                drop(engine);
                std::thread::sleep(TICK);
            }
        })?;
        Ok(Self { engine, linker, compiled: Mutex::default() })
    }

    /// Makes sure a module is valid and asks only for things the app offers.
    pub fn check(&self, wasm: &[u8]) -> Result<()> {
        let component = self.compile(wasm)?;
        let ready = self.linker.instantiate_pre(&component).map_err(|e| anyhow!("{e:#}"))?;
        bindings::RequestTypePre::new(ready).map_err(|e| anyhow!("{e:#}"))?;
        Ok(())
    }

    fn compile(&self, wasm: &[u8]) -> Result<Component> {
        let key = crate::modules::checksum(wasm);
        if let Some(found) = self.compiled.lock().unwrap().get(&key) {
            return Ok(found.clone());
        }
        let component = Component::from_binary(&self.engine, wasm).map_err(|e| anyhow!("{e:#}"))?;
        self.compiled.lock().unwrap().insert(key, component.clone());
        Ok(component)
    }

    /// Dropping the returned future stops the module and closes its connections.
    pub async fn run(&self, wasm: &[u8], run: Run) -> Result<Option<ModuleResponse>> {
        let component = self.compile(wasm)?;
        let allowed = Url::parse(run.url.trim()).context("Enter a full address, including https:// or wss://")?;

        let same_server = allowed.clone();
        let client = http::client_with(reqwest::redirect::Policy::custom(move |hop| {
            if hop.previous().len() > 10 {
                hop.error("too many redirects")
            } else if origin(hop.url()) == origin(&same_server) {
                hop.follow()
            } else {
                // Hand the redirect itself back instead of leaving the server.
                hop.stop()
            }
        }))?;

        let state = State {
            wasi: WasiCtx::builder().build(),
            table: ResourceTable::new(),
            limits: StoreLimitsBuilder::new().memory_size(MAX_MEMORY).build(),
            permissions: run.permissions,
            allowed,
            client,
            entries: run.entries,
            outgoing: run.outgoing,
            busy_ticks: 0,
        };
        let mut store = Store::new(&self.engine, state);
        store.limiter(|state| &mut state.limits);
        store.set_epoch_deadline(1);
        store.epoch_deadline_callback(|mut context| {
            let state = context.data_mut();
            state.busy_ticks += 1;
            if state.busy_ticks > MAX_BUSY_TICKS {
                return Err(wasmtime::Error::msg("the module was stopped because it was stuck"));
            }
            Ok(UpdateDeadline::Yield(1))
        });

        let instance = bindings::RequestType::instantiate_async(&mut store, &component, &self.linker)
            .await
            .map_err(crashed)?;
        let input: Vec<_> = run.input.into_iter().map(into_wit).collect();
        let headers: Vec<_> = run
            .headers
            .into_iter()
            .filter(|h| !h.name.trim().is_empty())
            .map(into_wit)
            .collect();
        let reply = instance
            .call_run(&mut store, &input, &headers)
            .await
            .map_err(crashed)?
            .map_err(|message| anyhow!(message))?;
        Ok(reply.map(|r| ModuleResponse {
            status: r.status,
            headers: r.headers.into_iter().map(|f| Field { name: f.name, value: f.value }).collect(),
            body: r.body,
        }))
    }
}

fn crashed(error: wasmtime::Error) -> anyhow::Error {
    anyhow!("The module crashed: {}", error.root_cause())
}

fn into_wit(field: Field) -> types::Field {
    types::Field { name: field.name, value: field.value }
}

/// Server identity: whether it is encrypted, the host and the port. A module
/// for wss:// can also use https:// on the same server, but never drop to http.
fn origin(url: &Url) -> Option<(bool, String, u16)> {
    let secure = match url.scheme() {
        "https" | "wss" => true,
        "http" | "ws" => false,
        _ => return None,
    };
    Some((secure, url.host_str()?.to_ascii_lowercase(), url.port_or_known_default()?))
}

struct State {
    wasi: WasiCtx,
    table: ResourceTable,
    limits: StoreLimits,
    permissions: Vec<Permission>,
    allowed: Url,
    client: reqwest::Client,
    entries: mpsc::UnboundedSender<Entry>,
    outgoing: mpsc::UnboundedReceiver<String>,
    busy_ticks: u32,
}

impl State {
    fn permit(&self, address: &str) -> Result<Url> {
        let url = Url::parse(address.trim()).context("The address isn't valid")?;
        if !self.permissions.contains(&Permission::EnteredAddress) {
            bail!("This module has no permission to use the network");
        }
        if origin(&url).is_none() || origin(&url) != origin(&self.allowed) {
            bail!(
                "Blocked: the module tried to reach {}, which isn't the address you entered",
                url.host_str().unwrap_or("an unknown server")
            );
        }
        Ok(url)
    }
}

async fn open_socket(url: Url, headers: Vec<types::Field>) -> Result<LiveConnection> {
    if !matches!(url.scheme(), "ws" | "wss") {
        bail!("Live connections need an address that starts with ws:// or wss://");
    }
    let mut request = url.as_str().into_client_request()?;
    for header in headers {
        request.headers_mut().append(
            ws_http::HeaderName::from_bytes(header.name.trim().as_bytes())?,
            ws_http::HeaderValue::from_str(&header.value)?,
        );
    }
    let connect = tokio_tungstenite::connect_async(request);
    let (socket, _) = tokio::time::timeout(Duration::from_secs(20), connect)
        .await
        .context("The server didn't answer in time")?
        .map_err(|e| anyhow!(http::explain(&e)))?;
    Ok(LiveConnection { socket })
}

impl WasiView for State {
    fn ctx(&mut self) -> WasiCtxView<'_> {
        WasiCtxView { ctx: &mut self.wasi, table: &mut self.table }
    }
}

impl types::Host for State {}

impl api::Host for State {
    async fn http_send(&mut self, request: types::Request) -> wasmtime::Result<Result<types::Response, String>> {
        let permitted = self.permit(&request.url);
        let client = self.client.clone();
        let work = async move {
            let request = http::Request {
                method: request.method,
                url: permitted?.to_string(),
                headers: request.headers.into_iter().map(|f| Field { name: f.name, value: f.value }).collect(),
                body: request.body,
            };
            http::send(&client, request).await
        };
        Ok(match work.await {
            Ok(r) => Ok(types::Response {
                status: r.status,
                headers: r.headers.into_iter().map(into_wit).collect(),
                body: r.body,
            }),
            Err(e) => Err(format!("{e:#}")),
        })
    }

    async fn emit(&mut self, kind: types::EntryKind, text: String) -> wasmtime::Result<()> {
        let kind = match kind {
            types::EntryKind::Info => "info",
            types::EntryKind::Sent => "sent",
            types::EntryKind::Received => "received",
        };
        // The screen may already be gone; that is not the module's problem.
        let _ = self.entries.send(Entry { kind, text });
        Ok(())
    }
}

impl api::HostLiveConnection for State {
    async fn open(
        &mut self,
        url: String,
        headers: Vec<types::Field>,
    ) -> wasmtime::Result<Result<Resource<LiveConnection>, String>> {
        let opened = match self.permit(&url) {
            Ok(url) => open_socket(url, headers).await,
            Err(e) => Err(e),
        };
        Ok(match opened {
            Ok(connection) => Ok(self.table.push(connection)?),
            Err(e) => Err(format!("{e:#}")),
        })
    }

    async fn send(&mut self, this: Resource<LiveConnection>, text: String) -> wasmtime::Result<Result<(), String>> {
        let connection = self.table.get_mut(&this)?;
        Ok(connection.socket.send(Message::text(text)).await.map_err(|e| http::explain(&e)))
    }

    async fn next(&mut self, this: Resource<LiveConnection>) -> wasmtime::Result<types::LiveEvent> {
        let connection = self.table.get_mut(&this)?;
        loop {
            tokio::select! {
                Some(text) = self.outgoing.recv() => return Ok(types::LiveEvent::Outgoing(text)),
                message = connection.socket.next() => return Ok(match message {
                    Some(Ok(Message::Text(text))) => types::LiveEvent::Incoming(text.to_string()),
                    Some(Ok(Message::Binary(bytes))) => {
                        types::LiveEvent::Incoming(format!("[{} bytes of binary data]", bytes.len()))
                    }
                    Some(Ok(Message::Close(_))) | None => types::LiveEvent::Closed("The server closed the connection".into()),
                    // Pings are answered by the library.
                    Some(Ok(_)) => continue,
                    Some(Err(e)) => types::LiveEvent::Closed(http::explain(&e)),
                }),
            }
        }
    }

    async fn drop(&mut self, this: Resource<LiveConnection>) -> wasmtime::Result<()> {
        let mut connection = self.table.delete(this)?;
        let _ = tokio::time::timeout(Duration::from_secs(1), connection.socket.close(None)).await;
        Ok(())
    }
}
