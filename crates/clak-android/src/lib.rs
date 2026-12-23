//! The hub inside an Android app. A prototype: other apps reach it through the bound service,
//! which says who they are, and the only agent is Clak's own screen, to try their commands.
//! What comes next is in `docs/android.md`.

#[cfg(target_os = "android")]
mod jni;
mod questions;

pub use questions::Questions;

use clak_hub::{AgentIdentity, Hub, HubOptions, Platform, Progress, requests};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::runtime::Runtime;
use tokio_util::sync::CancellationToken;

/// Android hides `/proc` of the other apps, so nobody who comes through the port or the
/// control channel is recognized, and the hub refuses whoever it can't recognize.
struct Android;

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
        *agent == this_app()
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
}

impl Running {
    /// Starts the hub on `home`, a folder of the app's own; `questions` is where it asks.
    pub fn start(home: &Path, questions: Questions) -> Result<Running, String> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let mut options = HubOptions::new(Arc::new(Android));
        options.settings = false;
        options.consent = Some(Arc::new(questions));
        let hub = runtime
            .block_on(Hub::try_start(home, options, None))
            .map_err(|e| e.to_string())?
            .ok_or("the hub is already running")?;
        Ok(Running { runtime, hub })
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
        self.runtime.block_on(self.hub.stop());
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
