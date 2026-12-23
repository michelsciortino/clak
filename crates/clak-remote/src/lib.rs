//! The way in from outside, for an agent that isn't a process on this device: any that uses a
//! remote MCP server, such as Claude's and ChatGPT's connectors, or a program on a computer.
//!
//! ```text
//!   agent ──HTTPS──▶ tunnel ──▶ [`Remote`] ──▶ hub ──▶ programs
//!                                   │
//!                                   └─ sign-in: approved by the user on this device
//! ```
//!
//! It is off until somebody starts it, and goes off by itself. What it lets in is an agent
//! like the others: the hub asks for each program and each command that isn't approved.
//!
//! - [`grants`]: who signed in, and their tokens, kept only as hashes;
//! - [`oauth`]: the sign-in, OAuth 2.1 as MCP's specification wants it;
//! - [`mcp`]: the MCP server, with the same tools as `clak-shim`;
//! - [`tunnel`]: the way from a public address to here, of which there can be many kinds.

pub mod grants;
mod mcp;
mod oauth;
pub mod tunnel;

use axum::Router;
use axum::extract::{DefaultBodyLimit, Request, State};
use axum::http::StatusCode;
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use clak_hub::{Broker, ConsentPrompt};
pub use grants::Agents;
use grants::Grants;
use serde_json::{Value, json};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio_util::sync::CancellationToken;
use tunnel::Connections;

/// How long a new agent can sign in, once the user says that one is coming.
pub const PAIRING: Duration = Duration::from_secs(10 * 60);

/// What a request may send: a command's arguments, not files.
const MOST_BYTES: usize = 1024 * 1024;

pub(crate) fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

/// 256 random bits, for what must not be guessed.
pub(crate) fn secret() -> String {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).expect("the system gives random bytes");
    hex::encode(bytes)
}

pub(crate) struct Inner {
    pub broker: Broker,
    pub prompt: Arc<dyn ConsentPrompt>,
    pub agents: Agents,
    grants: Mutex<Grants>,
    pub signing: Mutex<oauth::Signing>,
    /// The public address, without a slash at the end: `https://….ngrok-free.app`.
    pub base: String,
    pub stop: CancellationToken,
    changed: Box<dyn Fn() + Send + Sync>,
}

impl Inner {
    pub fn grants(&self) -> MutexGuard<'_, Grants> {
        self.grants.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn signing(&self) -> MutexGuard<'_, oauth::Signing> {
        self.signing.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn changed(&self) {
        (self.changed)();
    }

    /// The connector's address, and the OAuth resource: the two must be the same text.
    pub fn resource(&self) -> String {
        format!("{}/mcp", self.base)
    }
}

/// A connection opened before outlives the listener: once it is off, nothing answers there
/// either.
async fn while_on(State(inner): State<Arc<Inner>>, request: Request, next: Next) -> Response {
    let off = StatusCode::SERVICE_UNAVAILABLE;
    tokio::select! {
        biased;
        _ = inner.stop.cancelled() => off.into_response(),
        answer = next.run(request) => answer,
    }
}

/// The server, for as long as it is on.
#[derive(Clone)]
pub struct Remote(Arc<Inner>);

impl Remote {
    /// `home` keeps who signed in; `agents` is what the hub's platform asks whether a remote
    /// agent is still there; `changed` is called when [`Remote::state`] has something new.
    pub fn new(
        broker: Broker,
        prompt: Arc<dyn ConsentPrompt>,
        agents: Agents,
        home: &Path,
        base: &str,
        changed: impl Fn() + Send + Sync + 'static,
    ) -> Remote {
        let stop = broker.stopping().child_token();
        Remote(Arc::new(Inner {
            broker,
            prompt,
            agents,
            grants: Mutex::new(Grants::load(home)),
            signing: Mutex::default(),
            base: base.trim_end_matches('/').to_owned(),
            stop,
            changed: Box::new(changed),
        }))
    }

    fn router(&self) -> Router {
        Router::new()
            .route("/mcp", post(mcp::message).fallback(mcp::no_stream))
            .route(
                "/.well-known/oauth-protected-resource",
                get(oauth::resource),
            )
            .route(
                "/.well-known/oauth-protected-resource/mcp",
                get(oauth::resource),
            )
            .route(
                "/.well-known/oauth-authorization-server",
                get(oauth::metadata),
            )
            .route("/register", post(oauth::register))
            .route("/authorize", get(oauth::authorize))
            .route("/authorize/answer", get(oauth::answer))
            .route("/token", post(oauth::token))
            .layer(DefaultBodyLimit::max(MOST_BYTES))
            .layer(middleware::from_fn_with_state(self.0.clone(), while_on))
            .with_state(self.0.clone())
    }

    /// Serves what comes through a tunnel. True when it was turned off, or the hub stopped;
    /// false if the tunnel ended by itself.
    pub async fn serve(&self, connections: Box<dyn Connections>) -> bool {
        let ended = CancellationToken::new();
        let listener = tunnel::Listener {
            connections,
            ended: ended.clone(),
        };
        // Not the graceful way: a call that waits for the user would keep the door open.
        tokio::select! {
            _ = self.0.stop.cancelled() => true,
            _ = ended.cancelled() => false,
            _ = axum::serve(listener, self.router()) => false,
        }
    }

    pub fn stop(&self) {
        self.0.stop.cancel();
        self.0.agents.clear();
    }

    /// The user is about to connect an agent: for [`PAIRING`] the sign-in page works.
    pub fn pair(&self) {
        self.0.signing().open(PAIRING);
        self.0.changed();
    }

    /// Ends an agent's access: its tokens stop working at once.
    pub fn revoke(&self, id: &str) {
        let key = self.0.agents.forget(id);
        self.0.grants().revoke(id);
        if let Some(key) = key {
            self.0.broker.run(|c| {
                if let Some(session) = c.session_by_key(&key).map(|s| s.id.clone()) {
                    c.forget_session(Some(&session), "user");
                }
            });
        }
        self.0.changed();
    }

    /// For the screen.
    pub fn state(&self) -> Value {
        json!({
            "address": self.0.resource(),
            "pairing_until": self.0.signing().until(),
            "agents": self.0.grants().list(),
        })
    }
}
