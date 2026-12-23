//! The hub inside an Android app. A prototype: it starts and stops the hub, and nothing can
//! use it yet. No agent and no program is recognized, and with no interface for the
//! questions every permission is denied. What comes next is in `docs/android.md`.

#[cfg(target_os = "android")]
mod jni;

use clak_hub::{AgentIdentity, Hub, HubOptions, Platform};
use serde_json::{Map, Value, json};
use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;
use tokio::runtime::Runtime;

/// Android hides `/proc` of the other apps: until the bound service says who is calling,
/// nobody is recognized, and the hub refuses whoever it can't recognize.
struct Nobody;

impl Platform for Nobody {
    fn agent_of(
        &self,
        _pid: Option<u32>,
        _request: &Map<String, Value>,
        _authorized: &HashSet<String>,
    ) -> Option<AgentIdentity> {
        None
    }

    fn is_alive(&self, _agent: &AgentIdentity) -> bool {
        false
    }

    fn attest_loopback(&self, _peer_port: u16, _local_port: u16) -> Value {
        json!({})
    }

    fn executable_hash(&self, _path: &str) -> Option<String> {
        None
    }
}

/// A hub at work, with the threads it runs on.
pub struct Running {
    runtime: Runtime,
    hub: Hub,
}

impl Running {
    /// Starts the hub on `home`, a folder of the app's own.
    pub fn start(home: &Path) -> Result<Running, String> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .map_err(|e| e.to_string())?;
        let mut options = HubOptions::new(Arc::new(Nobody));
        options.settings = false;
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

    pub fn stop(self) {
        self.runtime.block_on(self.hub.stop());
    }
}

pub fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}
