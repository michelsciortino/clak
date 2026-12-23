//! Who signed in. A grant is one connector of one client: its access token lasts an hour, its
//! refresh token a month from the last use, and changes at every use. The file keeps only
//! their hashes: who reads it can't come in.

use crate::{now, secret};
use clak_hub::AgentIdentity;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

pub const ACCESS_SECONDS: f64 = 3600.0;
const REFRESH_SECONDS: f64 = 30.0 * 24.0 * 3600.0;

/// How long the refresh token just replaced still works: the answer with the new one can get
/// lost on the way. After that, someone who uses it has a copy.
const LOST_ANSWER: f64 = 60.0;

/// A remote agent's session in the hub: without a call for this long, its permissions end.
pub const SESSION: Duration = Duration::from_secs(3600);

pub fn hash(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

struct Grant {
    id: String,
    name: String,
    /// Where it signed in from, in words.
    from: String,
    since: f64,
    last: f64,
    access: (String, f64),
    refresh: (String, f64),
    /// The one before, and until when it still works.
    previous: Option<(String, f64)>,
}

/// Who a good token belongs to.
#[derive(Clone)]
pub struct Bearer {
    pub grant: String,
    pub name: String,
    pub from: String,
}

/// What the client gets, once.
pub struct Tokens {
    pub access: String,
    pub refresh: String,
}

pub struct Grants {
    path: PathBuf,
    list: Vec<Grant>,
}

impl Grants {
    pub fn load(home: &Path) -> Grants {
        let path = home.join("remote.json");
        let list = std::fs::read(&path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .and_then(|file| file["grants"].as_array().cloned())
            .into_iter()
            .flatten()
            .filter_map(|item| read(&item))
            .collect();
        Grants { path, list }
    }

    fn save(&self) {
        let grants: Vec<Value> = self.list.iter().map(write).collect();
        let draft = self.path.with_extension("json.tmp");
        // If it can't be written, the grants last as long as the hub.
        let _ = write_private(&draft, json!({ "grants": grants }).to_string().as_bytes())
            .and_then(|()| std::fs::rename(&draft, &self.path));
    }

    pub fn add(&mut self, name: &str, from: &str) -> Tokens {
        let tokens = Tokens {
            access: secret(),
            refresh: secret(),
        };
        self.list.push(Grant {
            id: clak_wire::json::new_id("remote"),
            name: name.to_owned(),
            from: from.to_owned(),
            since: now(),
            last: now(),
            access: (hash(&tokens.access), now() + ACCESS_SECONDS),
            refresh: (hash(&tokens.refresh), now() + REFRESH_SECONDS),
            previous: None,
        });
        self.save();
        tokens
    }

    /// Whose access token this is, if it is still good.
    pub fn access(&mut self, token: &str) -> Option<Bearer> {
        let hash = hash(token);
        let grant = self
            .list
            .iter_mut()
            .find(|g| g.access.0 == hash && g.access.1 > now())?;
        grant.last = now();
        Some(Bearer {
            grant: grant.id.clone(),
            name: grant.name.clone(),
            from: grant.from.clone(),
        })
    }

    /// New tokens for a refresh token. One already replaced, and not a moment ago, means that
    /// two have it: nobody can say which is the thief, so the grant ends. `Err` has its id.
    pub fn refresh(&mut self, token: &str) -> Result<Tokens, Option<String>> {
        let hash = hash(token);
        let at = self
            .list
            .iter()
            .position(|g| g.refresh.0 == hash || g.previous.as_ref().is_some_and(|p| p.0 == hash));
        let grant = &mut self.list[at.ok_or(None)?];
        let current = grant.refresh.0 == hash;
        let good = if current {
            grant.refresh.1 > now()
        } else {
            grant.previous.as_ref().is_some_and(|p| p.1 > now())
        };
        if !good {
            let id = grant.id.clone();
            self.revoke(&id);
            return Err(Some(id));
        }
        let tokens = Tokens {
            access: secret(),
            refresh: secret(),
        };
        if current {
            grant.previous = Some((hash, now() + LOST_ANSWER));
        }
        grant.last = now();
        grant.access = (self::hash(&tokens.access), now() + ACCESS_SECONDS);
        grant.refresh = (self::hash(&tokens.refresh), now() + REFRESH_SECONDS);
        self.save();
        Ok(tokens)
    }

    pub fn revoke(&mut self, id: &str) {
        self.list.retain(|g| g.id != id);
        self.save();
    }

    pub fn list(&self) -> Value {
        self.list
            .iter()
            .filter(|g| g.refresh.1 > now())
            .map(|g| json!({ "id": g.id, "name": g.name, "from": g.from, "since": g.since, "last": g.last }))
            .collect()
    }
}

fn write(grant: &Grant) -> Value {
    json!({
        "id": grant.id,
        "name": grant.name,
        "from": grant.from,
        "since": grant.since,
        "last": grant.last,
        "access": grant.access,
        "refresh": grant.refresh,
        "previous": grant.previous,
    })
}

fn read(item: &Value) -> Option<Grant> {
    let token = |value: &Value| Some((value[0].as_str()?.to_owned(), value[1].as_f64()?));
    Some(Grant {
        id: item["id"].as_str()?.to_owned(),
        name: item["name"].as_str()?.to_owned(),
        from: item["from"].as_str()?.to_owned(),
        since: item["since"].as_f64()?,
        last: item["last"].as_f64()?,
        access: token(&item["access"])?,
        refresh: token(&item["refresh"])?,
        previous: token(&item["previous"]),
    })
}

fn write_private(path: &Path, content: &[u8]) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.create(true).write(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    std::io::Write::write_all(&mut options.open(path)?, content)
}

/// The remote agents at work, for the hub: a grant is an agent, and its session ends after
/// [`SESSION`] without a call. The next call is another session, which has to ask again.
#[derive(Clone, Default)]
pub struct Agents(Arc<Mutex<HashMap<String, Session>>>);

struct Session {
    agent: AgentIdentity,
    last: Instant,
}

impl Agents {
    fn sessions(&self) -> MutexGuard<'_, HashMap<String, Session>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The agent of a grant, and whether its session begins now.
    pub fn of(&self, bearer: &Bearer) -> (AgentIdentity, bool) {
        let mut sessions = self.sessions();
        if let Some(session) = sessions.get_mut(&bearer.grant)
            && session.last.elapsed() < SESSION
        {
            session.last = Instant::now();
            return (session.agent.clone(), false);
        }
        let agent = AgentIdentity::remote(&bearer.name, &bearer.from, (now() * 1e6) as i64);
        let session = Session {
            agent: agent.clone(),
            last: Instant::now(),
        };
        sessions.insert(bearer.grant.clone(), session);
        (agent, true)
    }

    /// For [`clak_hub::Platform::is_alive`].
    pub fn alive(&self, agent: &AgentIdentity) -> bool {
        self.sessions()
            .values()
            .any(|s| s.agent == *agent && s.last.elapsed() < SESSION)
    }

    /// The agent's key in the hub, if it had a session.
    pub fn forget(&self, grant: &str) -> Option<String> {
        self.sessions().remove(grant).map(|s| s.agent.key())
    }

    pub fn clear(&self) {
        self.sessions().clear();
    }
}
