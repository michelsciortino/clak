//! The hub inside an Android app. A prototype: the programs are MCP servers, in the other apps or
//! at an address (`servers`), and apps with an extension for Clak, which reach it through the
//! bound service, that says who they are. The panel is the app's own screen, which gets what the desktop's
//! gets. The agents are that screen too, to try a command as an agent would, and whoever signs
//! in from outside while the user lets it (`clak-remote`).
//! What comes next is in `docs/android.md`.

mod apps;
#[cfg(target_os = "android")]
mod jni;
mod remote;
mod screen;
mod servers;

pub use screen::Screen;
pub use servers::Key;

use apps::Doors;
use clak_connectors::ConnectorHub;
use clak_hub::control_channel::panel_message;
use clak_hub::{AgentIdentity, Hub, HubOptions, Outbox, Platform, Progress, requests};
use clak_remote::Agents;
use clak_remote::tunnel::Tunnel;
use remote::Access;
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::runtime::Runtime;
use tokio_util::sync::CancellationToken;

/// Android hides `/proc` of the other apps, so nobody who comes through the port or the
/// control channel is recognized, and the hub refuses whoever it can't recognize.
struct Android {
    remote: Agents,
}

impl Platform for Android {
    fn agent_of(
        &self,
        _pid: Option<u32>,
        _request: &Map<String, Value>,
        _authorized: &HashSet<String>,
    ) -> Option<AgentIdentity> {
        None
    }

    fn is_alive(&self, agent: &AgentIdentity) -> bool {
        *agent == this_app() || self.remote.alive(agent)
    }

    fn attest_loopback(&self, _peer_port: u16, _local_port: u16) -> Value {
        json!({})
    }

    fn executable_hash(&self, _path: &str) -> Option<String> {
        None
    }
}

/// Clak's own screen, as the agent that tries the commands: it asks for every permission, as
/// any other agent would.
fn this_app() -> AgentIdentity {
    AgentIdentity {
        pid: std::process::id(),
        started: 0,
        started_at: None,
        exe: None,
        name: "Clak on this phone".into(),
        chain: vec![],
        signed: "unknown".into(),
        signer: None,
    }
}

/// An app as Android knows it: its package, and the certificate its APK is signed with. An
/// update keeps them; another app can take the package's name, never the certificate.
pub fn origin(package: &str, certificate: &str) -> Value {
    json!({
        "kind": "package",
        "exe": package,
        "signed": "valid",
        "signer": format!("certificate {certificate}"),
    })
}

/// A hub at work, with the threads it runs on.
pub struct Running {
    runtime: Runtime,
    hub: Hub,
    /// Where the hub's replies to the panel go: the screen.
    panel: Outbox,
    access: Access,
    servers: Arc<ConnectorHub>,
    doors: Doors,
}

impl Running {
    /// Starts the hub on `home`, a folder of the app's own; `screen` is where it asks, and what
    /// shows it; `key` encrypts the tokens of the MCP servers.
    pub fn start(home: &Path, screen: Screen, key: &Key) -> Result<Running, String> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let agents = Agents::default();
        let mut options = HubOptions::new(Arc::new(Android {
            remote: agents.clone(),
        }));
        options.settings = false;
        let timing = options.connector_timing;
        options.consent = Some(Arc::new(screen.clone()));
        let hub = runtime
            .block_on(Hub::try_start(home, options, None))
            .map_err(|e| e.to_string())?
            .ok_or("the hub is already running")?;
        let (panel, mut messages) = Outbox::channel();
        hub.broker().run(|c| c.watch("screen", panel.clone()));
        let access = Access::new(
            hub.broker().clone(),
            screen.clone(),
            agents,
            home.to_owned(),
        );
        let doors = Doors::new(screen.clone());
        let servers = {
            let _inside = runtime.enter();
            servers::start(hub.broker().clone(), home, key, timing, doors.clone())
        };
        runtime.spawn(async move {
            while let Some(message) = messages.recv().await {
                screen.panel(message);
            }
        });
        Ok(Running {
            runtime,
            hub,
            panel,
            access,
            servers,
            doors,
        })
    }

    /// The loopback port the hub listens on.
    pub fn port(&self) -> u16 {
        self.hub.ws_port()
    }

    /// An app's connection, made for it by the bound service.
    pub fn connect<S>(&self, stream: S, origin: Value)
    where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        let _inside = self.runtime.enter();
        self.hub.connect(stream, origin);
    }

    /// The same, from the hub's end of a socket pair.
    #[cfg(unix)]
    pub fn connect_socket(
        &self,
        socket: std::os::fd::OwnedFd,
        origin: Value,
    ) -> std::io::Result<()> {
        let socket = std::os::unix::net::UnixStream::from(socket);
        socket.set_nonblocking(true)?;
        let _inside = self.runtime.enter();
        self.connect(tokio::net::UnixStream::from_std(socket)?, origin);
        Ok(())
    }

    /// What the user does on the panel, in the desktop's words (`revoke`, `command_state`…). A
    /// reply, when there is one, comes on the screen.
    pub fn panel(&self, message: &Map<String, Value>) {
        panel_message(self.hub.broker(), message, &self.panel, true);
    }

    /// What the user does about the MCP servers (`servers::act`); `done` gets how it went.
    pub fn servers(&self, message: Map<String, Value>, done: impl FnOnce(Value) + Send + 'static) {
        let servers = self.servers.clone();
        self.runtime
            .spawn(async move { done(servers::act(&servers, &message).await) });
    }

    /// The answer to the news `open`: the socket on which the app speaks, or why there isn't one.
    #[cfg(unix)]
    pub fn opened(&self, id: &str, socket: Result<std::os::fd::OwnedFd, String>) {
        let _inside = self.runtime.enter();
        let stream = socket.and_then(|socket| {
            let socket = std::os::unix::net::UnixStream::from(socket);
            let ready = socket.set_nonblocking(true);
            ready
                .and_then(|()| tokio::net::UnixStream::from_std(socket))
                .map(|stream| Box::new(stream) as Box<dyn clak_connectors::apps::Stream>)
                .map_err(|e| e.to_string())
        });
        self.doors.opened(id, stream);
    }

    /// What the user does about remote access: `{"do": "on", "tunnel", …}` with the
    /// tunnel's settings, `off`, `pair`, or `{"do": "revoke", "id"}`. What comes of it is on the screen, as `remote`.
    pub fn remote(&self, message: &Map<String, Value>) {
        let _inside = self.runtime.enter();
        self.access.act(message);
    }

    /// Turns remote access on through a tunnel of any kind.
    pub fn remote_through(&self, tunnel: Box<dyn Tunnel>) {
        let _inside = self.runtime.enter();
        self.access.open(tunnel);
    }

    /// A command the user runs on the panel: no question, the user is the one who answers
    /// them. `done` gets the answer as in [`Running::request`].
    pub fn run(
        &self,
        resource_id: &str,
        tool: &str,
        arguments: Map<String, Value>,
        done: impl FnOnce(Value) + Send + 'static,
    ) {
        let broker = self.hub.broker().clone();
        let begun = broker.run(|c| c.begin_user_call(resource_id, tool, arguments));
        self.runtime.spawn(async move {
            let Some((_, answer)) = begun else {
                return done(Value::Object(requests::error(
                    "gone",
                    "The app has disconnected.",
                )));
            };
            done(match answer.await {
                Ok(mut result) => {
                    result["ok"] = Value::Bool(true);
                    result
                }
                Err(_) => Value::Object(requests::error("gone", "The app has disconnected.")),
            });
        });
    }

    /// What Clak's screen asks as an agent (`list`, `tools`, `call`): the answer, once it has
    /// it, which can take as long as the user's. It goes to `done` on one of the hub's threads.
    pub fn request(&self, request: Map<String, Value>, done: impl FnOnce(Value) + Send + 'static) {
        let broker = self.hub.broker().clone();
        let gone = self.hub.broker().stopping().child_token();
        self.runtime.spawn(async move {
            let answer = answer(&broker, &request, &gone).await;
            done(Value::Object(answer));
        });
    }

    pub fn stop(self) {
        self.runtime.block_on(async {
            self.servers.stop("hub closed").await;
            self.hub.stop().await;
        });
    }
}

async fn answer(
    broker: &clak_hub::Broker,
    request: &Map<String, Value>,
    gone: &CancellationToken,
) -> Map<String, Value> {
    requests::handle(broker, Some(this_app()), request, gone, Progress::new(None))
        .await
        .unwrap_or_else(|_| requests::error("gone", "Clak is stopping."))
}

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
