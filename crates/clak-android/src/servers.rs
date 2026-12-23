//! The MCP servers the user adds in Clak: inside the other apps, or at an address. The list is
//! in the hub's state, as `connectors`.

use crate::apps::Doors;
use chacha20poly1305::aead::{Aead, KeyInit};
use chacha20poly1305::{XChaCha20Poly1305, XNonce};
use clak_connectors::{ConnectorHub, ConnectorStore};
use clak_hub::{Broker, ConnectorTiming};
use clak_platform::{BlobCipher, FileBox, SecretError};
use serde_json::{Map, Value, json};
use std::path::Path;
use std::sync::Arc;

/// The key of the servers' tokens. Kotlin keeps it, encrypted by the phone's Keystore.
pub type Key = [u8; 32];

struct Sealed(XChaCha20Poly1305);

const NONCE: usize = 24;

impl BlobCipher for Sealed {
    fn protect(&self, plain: &[u8]) -> Result<Vec<u8>, SecretError> {
        let mut nonce = [0; NONCE];
        let failed = |_| SecretError("The secret can't be encrypted.".into());
        getrandom::fill(&mut nonce).map_err(|e| SecretError(e.to_string()))?;
        let sealed = self
            .0
            .encrypt(XNonce::from_slice(&nonce), plain)
            .map_err(failed)?;
        Ok([nonce.as_slice(), &sealed].concat())
    }

    fn unprotect(&self, sealed: &[u8]) -> Result<Vec<u8>, SecretError> {
        let failed = || SecretError("The secret can't be read.".into());
        let (nonce, sealed) = sealed.split_at_checked(NONCE).ok_or_else(failed)?;
        self.0
            .decrypt(XNonce::from_slice(nonce), sealed)
            .map_err(|_| failed())
    }
}

pub(crate) fn start(
    broker: Broker,
    home: &Path,
    key: &Key,
    timing: ConnectorTiming,
    doors: Doors,
) -> Arc<ConnectorHub> {
    let secrets = FileBox::new(
        home.join("connectors.secrets"),
        Sealed(XChaCha20Poly1305::new(key.into())),
    );
    let store = Arc::new(ConnectorStore::new(home, Arc::new(secrets)));
    let servers = ConnectorHub::new(broker, store, timing);
    servers.set_apps(Arc::new(doors));
    servers.start_all();
    servers
}

/// What the user does on the pages: `{"do": "add_app", "name", "address"}`,
/// `{"do": "add", "name", "url", "token"}`, which tries the server first, `{"do": "enable",
/// "id", "on"}`, `retry` and `remove`. The answer is `{"ok": true}`, or has an `error`.
pub(crate) async fn act(servers: &ConnectorHub, message: &Map<String, Value>) -> Value {
    let text = |name: &str| message.get(name).and_then(Value::as_str).map(str::trim);
    let id = text("id").unwrap_or_default();
    let name = text("name").unwrap_or_default();
    let done = match text("do") {
        Some("add_app") => servers
            .add_app(name, text("address").unwrap_or_default())
            .map(drop),
        Some("add") => {
            let token = text("token").filter(|token| !token.is_empty());
            add(servers, name, text("url").unwrap_or_default(), token).await
        }
        Some("enable") => {
            let on = message.get("on").and_then(Value::as_bool).unwrap_or(true);
            servers.set_enabled(id, on).await
        }
        Some("retry") => {
            servers.retry_stdio(id);
            Ok(())
        }
        Some("remove") => servers.remove(id).await,
        _ => Err("Clak doesn't know what to do.".into()),
    };
    match done {
        Ok(()) => json!({ "ok": true }),
        Err(error) => json!({ "ok": false, "error": error }),
    }
}

async fn add(
    servers: &ConnectorHub,
    name: &str,
    url: &str,
    token: Option<&str>,
) -> Result<(), String> {
    if let Some(problem) = ConnectorHub::problem(Some(name), Some(url)) {
        return Err(problem);
    }
    if servers.find_by_url(url).is_some() {
        return Err("This server is already here.".into());
    }
    let probe = ConnectorHub::probe(url, token).await;
    if probe.sign_in && token.is_none() {
        return Err(
            "This server asks you to sign in, and Clak can't do that yet on the phone. If it accepts a token, write it above."
                .into(),
        );
    }
    if !probe.ok {
        return Err(probe.message);
    }
    servers.add(name, url, token, None).map(drop)
}
