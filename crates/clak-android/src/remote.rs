//! Remote access on the phone: off until the user turns it on, off again by itself, and shown
//! on the screen as it goes.

use crate::Screen;
use clak_hub::Broker;
use clak_remote::grants::Grants;
use clak_remote::tunnel::{self, Opened, Tunnel};
use clak_remote::{Agents, Remote};
use serde_json::{Map, Value, json};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio_util::sync::CancellationToken;

/// How long it stays on, if nobody turns it off.
const LASTS: Duration = Duration::from_secs(12 * 3600);

enum Now {
    /// With what went wrong, if it didn't go off by itself.
    Off(Option<String>),
    Starting(CancellationToken),
    On(Remote, f64),
}

struct Shared {
    broker: Broker,
    screen: Screen,
    agents: Agents,
    home: PathBuf,
    now: Mutex<Now>,
}

#[derive(Clone)]
pub(crate) struct Access(Arc<Shared>);

fn epoch() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}

impl Access {
    pub fn new(broker: Broker, screen: Screen, agents: Agents, home: PathBuf) -> Access {
        let access = Access(Arc::new(Shared {
            broker,
            screen,
            agents,
            home,
            now: Mutex::new(Now::Off(None)),
        }));
        access.tell();
        access
    }

    fn now(&self) -> MutexGuard<'_, Now> {
        self.0.now.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn remote(&self) -> Option<Remote> {
        match &*self.now() {
            Now::On(remote, _) => Some(remote.clone()),
            _ => None,
        }
    }

    /// Its state, for the screen: `on`, `starting`, `error`, `until`, and what
    /// [`Remote::state`] says. Who signed in is there also when it is off.
    fn tell(&self) {
        let mut state = match self.remote() {
            Some(remote) => remote.state(),
            None => json!({ "agents": Grants::load(&self.0.home).list() }),
        };
        state["type"] = "remote".into();
        match &*self.now() {
            Now::Off(error) => state["error"] = json!(error),
            Now::Starting(_) => state["starting"] = true.into(),
            Now::On(_, until) => {
                state["on"] = true.into();
                state["until"] = json!(until);
            }
        }
        self.0.screen.panel(state);
    }

    fn off(&self, error: Option<String>) {
        let before = std::mem::replace(&mut *self.now(), Now::Off(error));
        match before {
            Now::On(remote, _) => remote.stop(),
            Now::Starting(opening) => opening.cancel(),
            Now::Off(_) => {}
        }
        self.tell();
    }

    /// What the user does on the page: `{"do": "on", "tunnel", …}` with the
    /// tunnel's settings, `off`, `pair`, or `{"do": "revoke", "id"}`. On a thread of the hub's runtime.
    pub fn act(&self, message: &Map<String, Value>) {
        let text = |name: &str| message.get(name).and_then(Value::as_str).map(str::trim);
        match text("do") {
            Some("on") => match tunnel::named(text("tunnel").unwrap_or_default(), message) {
                Ok(tunnel) => self.open(tunnel),
                Err(e) => self.off(Some(e)),
            },
            Some("off") => self.off(None),
            Some("pair") => {
                if let Some(remote) = self.remote() {
                    remote.pair();
                }
            }
            Some("revoke") => {
                let id = text("id").unwrap_or_default();
                match self.remote() {
                    Some(remote) => remote.revoke(id),
                    None => {
                        Grants::load(&self.0.home).revoke(id);
                        self.tell();
                    }
                }
            }
            _ => {}
        }
    }

    /// Whatever the tunnel is, from here on it is the same.
    pub fn open(&self, tunnel: Box<dyn Tunnel>) {
        let opening = CancellationToken::new();
        {
            let mut now = self.now();
            // Two taps are one tunnel.
            if !matches!(*now, Now::Off(_)) {
                return;
            }
            *now = Now::Starting(opening.clone());
        }
        self.tell();
        let access = self.clone();
        tokio::spawn(async move {
            let opened = tokio::select! {
                _ = opening.cancelled() => return,
                opened = tunnel.open() => opened,
            };
            match opened {
                Ok(opened) => access.serve(opened, &opening).await,
                // The user may have turned it off in the meantime: nothing to say, then.
                Err(e) if !opening.is_cancelled() => access.off(Some(e)),
                Err(_) => {}
            }
        });
    }

    /// Serves until the user turns it off, its time is up, the tunnel ends or the hub stops.
    async fn serve(&self, opened: Opened, opening: &CancellationToken) {
        let shared: Weak<Shared> = Arc::downgrade(&self.0);
        let remote = Remote::new(
            self.0.broker.clone(),
            Arc::new(self.0.screen.clone()),
            self.0.agents.clone(),
            &self.0.home,
            &opened.address,
            move || {
                if let Some(shared) = shared.upgrade() {
                    Access(shared).tell();
                }
            },
        );
        let until = epoch() + LASTS.as_secs_f64();
        {
            let mut now = self.now();
            if opening.is_cancelled() {
                return;
            }
            *now = Now::On(remote.clone(), until);
        }
        self.tell();
        let why = tokio::select! {
            turned_off = remote.serve(opened.connections) => {
                if turned_off {
                    return;
                }
                Some("The tunnel ended.".to_owned())
            }
            _ = until_then(until) => None,
        };
        self.off(why);
    }
}

/// By the clock on the wall: the other one stops while the phone sleeps.
async fn until_then(until: f64) {
    while epoch() < until {
        let left = (until - epoch()).clamp(1.0, 600.0);
        tokio::time::sleep(Duration::from_secs_f64(left)).await;
    }
}
