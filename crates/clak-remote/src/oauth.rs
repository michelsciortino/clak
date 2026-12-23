//! The sign-in, for any agent that speaks MCP with a remote server: OAuth 2.1 with PKCE, dynamic
//! registration and one-time codes, as the MCP specification asks.
//!
//! The page is on the internet, so opening it proves nothing. Two things do:
//!
//! - the user has just said, on this device, that an agent is coming ([`Signing::open`]);
//! - the user reads the same number on the page and on this device, and allows it there.
//!
//! An agent chooses its own name. What it can't choose is where its access goes: the code is sent
//! to the address it signs in from, so the question shows that ([`Client::from`]).

use crate::grants::ACCESS_SECONDS;
use crate::{Inner, now, secret};
use axum::extract::{Form, Json, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{Html, IntoResponse, Response};
use base64::Engine as _;
use clak_hub::consent::ConsentLine;
use clak_hub::{ConsentKind, ConsentRequest, Reply};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;

type Fields = HashMap<String, String>;
type Shared = State<Arc<Inner>>;

/// An agent's own name, and the addresses it can return to, are short.
const LONGEST_NAME: usize = 40;
const LONGEST_ADDRESS: usize = 512;
const MOST_ADDRESSES: usize = 10;

/// What an agent said of itself when it registered. Nothing is kept here: its id is this, and
/// comes back with it. It proves nothing, as registering doesn't.
struct Client {
    name: String,
    returns: Vec<String>,
}

impl Client {
    fn id(&self) -> String {
        let said = json!([self.name, self.returns]).to_string();
        base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(said)
    }

    fn of(id: &str) -> Option<Client> {
        let said = base64::engine::general_purpose::URL_SAFE_NO_PAD
            .decode(id)
            .ok()?;
        let said: Value = serde_json::from_slice(&said).ok()?;
        Client::new(said[0].as_str(), &said[1])
    }

    fn new(name: Option<&str>, returns: &Value) -> Option<Client> {
        let returns: Vec<String> = returns
            .as_array()?
            .iter()
            .map(|uri| uri.as_str().map(str::to_owned))
            .collect::<Option<_>>()?;
        let sound = !returns.is_empty()
            && returns.len() <= MOST_ADDRESSES
            && returns.iter().all(|uri| from(uri).is_some());
        let name: String = name
            .unwrap_or_default()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .chars()
            .filter(|c| c.is_alphanumeric() || " .,-_()+&'".contains(*c))
            .take(LONGEST_NAME)
            .collect();
        let name = match name.trim() {
            "" => "An agent".to_owned(),
            name => name.to_owned(),
        };
        sound.then_some(Client { name, returns })
    }

    /// Whether it registered this address. The port of an agent on the user's own computer
    /// changes each time.
    fn returns_to(&self, uri: &str) -> bool {
        let portless = |uri: &str| {
            let mut uri = url::Url::parse(uri).ok()?;
            uri.set_port(None).ok()?;
            Some(uri)
        };
        self.returns
            .iter()
            .any(|known| known == uri || (is_loopback(uri) && portless(known) == portless(uri)))
    }
}

fn is_loopback(uri: &str) -> bool {
    url::Url::parse(uri).is_ok_and(|uri| {
        uri.scheme() == "http"
            && matches!(uri.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"))
    })
}

/// Where an address goes, for the user to judge: the site, or an app on the computer or phone
/// the page is open on. None if a sign-in can't return there: it isn't encrypted, or it isn't
/// an address but something a browser runs or opens.
fn from(uri: &str) -> Option<String> {
    if uri.len() > LONGEST_ADDRESS {
        return None;
    }
    if is_loopback(uri) {
        return Some("a program on the device where its page is open".into());
    }
    let uri = url::Url::parse(uri).ok()?;
    let host = uri.host_str().filter(|host| !host.is_empty())?;
    if !uri.username().is_empty() || uri.password().is_some() || uri.fragment().is_some() {
        return None;
    }
    match uri.scheme() {
        "https" => Some(host.to_owned()),
        "http" | "ws" | "wss" | "ftp" | "file" | "javascript" | "data" | "blob" | "vbscript"
        | "about" | "intent" | "content" | "view-source" => None,
        app => Some(format!("the app that opens {app}: links")),
    }
}

/// How long the user has to answer, and then the client to use the code.
const ANSWER: Duration = Duration::from_secs(120);
const CODE_SECONDS: f64 = 60.0;

/// Pages open at the same time: a stranger can't fill the screen with questions.
const MOST_PAGES: usize = 3;

enum Step {
    Waiting,
    Refused,
    /// The user allowed it: where the page goes.
    Allowed(String),
}

struct Page {
    step: Step,
    until: f64,
}

/// A code, good once: what it was given for must come back with it.
struct Code {
    name: String,
    from: String,
    client: String,
    returns: String,
    challenge: String,
    until: f64,
}

#[derive(Default)]
pub struct Signing {
    until: f64,
    pages: HashMap<String, Page>,
    codes: HashMap<String, Code>,
}

impl Signing {
    pub fn open(&mut self, lasts: Duration) {
        self.until = now() + lasts.as_secs_f64();
    }

    /// Until when an agent can sign in; none when it can't.
    pub fn until(&self) -> Option<f64> {
        (self.until > now()).then_some(self.until)
    }

    fn tidy(&mut self) {
        self.pages.retain(|_, page| page.until > now());
        self.codes.retain(|_, code| code.until > now());
    }
}

// --- what the client reads first ------------------------------------------------------------

pub async fn resource(State(inner): Shared) -> Json<Value> {
    Json(json!({
        "resource": inner.resource(),
        "authorization_servers": [inner.base],
        "bearer_methods_supported": ["header"],
        "resource_name": "Clak",
    }))
}

pub async fn metadata(State(inner): Shared) -> Json<Value> {
    let base = &inner.base;
    Json(json!({
        "issuer": base,
        "authorization_endpoint": format!("{base}/authorize"),
        "token_endpoint": format!("{base}/token"),
        "registration_endpoint": format!("{base}/register"),
        "response_types_supported": ["code"],
        "grant_types_supported": ["authorization_code", "refresh_token"],
        "code_challenge_methods_supported": ["S256"],
        "token_endpoint_auth_methods_supported": ["none"],
        "authorization_response_iss_parameter_supported": true,
    }))
}

fn refuse(code: &str, why: &str) -> Response {
    let body = Json(json!({ "error": code, "error_description": why }));
    (StatusCode::BAD_REQUEST, no_store(), body).into_response()
}

fn no_store() -> [(header::HeaderName, &'static str); 1] {
    [(header::CACHE_CONTROL, "no-store")]
}

/// Anyone can register, and it gives nothing.
pub async fn register(Json(asked): Json<Value>) -> Response {
    let Some(client) = Client::new(asked["client_name"].as_str(), &asked["redirect_uris"]) else {
        return refuse(
            "invalid_redirect_uri",
            "Return to an https address, to the loopback, or to an app's own scheme.",
        );
    };
    let registered = json!({
        "client_id": client.id(),
        "client_id_issued_at": now() as i64,
        "client_name": client.name,
        "redirect_uris": client.returns,
        "grant_types": ["authorization_code", "refresh_token"],
        "response_types": ["code"],
        "token_endpoint_auth_method": "none",
    });
    (StatusCode::CREATED, no_store(), Json(registered)).into_response()
}

// --- the page -------------------------------------------------------------------------------

/// A page of ours: only its own script runs, and nobody can put it in a frame.
fn page(status: StatusCode, title: &str, body: &str, script: &str) -> Response {
    let nonce = secret();
    let html = format!(
        r#"<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><meta name="robots" content="noindex"><title>{title} · Clak</title>
<style nonce="{nonce}">:root{{color-scheme:light dark;--text:#1c1f26;--quiet:#59606e;--solid:#f5f6f8;--card:#fff;--stroke:rgba(22,30,48,.11);--accent:#2F5BEA}}
@media (prefers-color-scheme:dark){{:root{{--text:#f1f2f5;--quiet:#b3b8c3;--solid:#1d1e21;--card:rgba(255,255,255,.055);--stroke:rgba(255,255,255,.09);--accent:#7FA0FF}}}}
body{{margin:0;min-height:100vh;display:grid;place-items:center;background:var(--solid);color:var(--text);font:16px/1.45 system-ui,sans-serif}}
main{{max-width:22rem;margin:16px;padding:24px;background:var(--card);border:1px solid var(--stroke);border-radius:10px}}
h1{{font-size:20px;margin:0 0 8px}}p{{margin:0 0 8px;color:var(--quiet)}}strong{{display:block;margin:16px 0;font-size:40px;letter-spacing:.06em;color:var(--accent);text-align:center}}</style>
<main><h1>{title}</h1>{body}</main><script nonce="{nonce}">{script}</script></html>"#
    );
    let policy = format!(
        "default-src 'none'; style-src 'nonce-{nonce}'; script-src 'nonce-{nonce}'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
    );
    let mut headers = HeaderMap::new();
    headers.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    if let Ok(policy) = HeaderValue::from_str(&policy) {
        headers.insert(header::CONTENT_SECURITY_POLICY, policy);
    }
    (status, headers, Html(html)).into_response()
}

fn stop(title: &str, why: &str) -> Response {
    page(StatusCode::BAD_REQUEST, title, &format!("<p>{why}</p>"), "")
}

pub async fn authorize(State(inner): Shared, Query(asked): Query<Fields>) -> Response {
    let field = |name: &str| asked.get(name).map(String::as_str).unwrap_or_default();
    let returns = field("redirect_uri");
    // Nothing goes back to an address that the agent didn't register, not even an error.
    let agent = Client::of(field("client_id"))
        .filter(|client| client.returns_to(returns))
        .and_then(|client| Some((client.name, from(returns)?)));
    let Some((name, from)) = agent else {
        return stop(
            "This link doesn't work",
            "Go back to your agent and connect again.",
        );
    };
    let challenge = field("code_challenge");
    let sound = field("response_type") == "code"
        && field("code_challenge_method") == "S256"
        && challenge.len() == 43
        && asked
            .get("resource")
            .is_none_or(|r| r.trim_end_matches('/') == inner.resource());
    if !sound {
        return stop(
            "This link doesn't work",
            "Go back to your agent and connect again.",
        );
    }

    let id = secret();
    {
        let mut signing = inner.signing();
        signing.tidy();
        if signing.until().is_none() {
            return stop(
                "Clak isn't waiting for an agent",
                "On your phone open Clak, Settings, Remote access, and choose “Connect an agent”. Then connect again from your agent.",
            );
        }
        if signing.pages.len() >= MOST_PAGES {
            return stop(
                "Too many attempts",
                "Wait a few minutes and connect again from your agent.",
            );
        }
        let until = now() + ANSWER.as_secs_f64() + CODE_SECONDS;
        let step = Step::Waiting;
        signing.pages.insert(id.clone(), Page { step, until });
    }
    let number = number();
    let code = Code {
        name,
        from,
        client: field("client_id").to_owned(),
        returns: returns.to_owned(),
        challenge: challenge.to_owned(),
        until: 0.0,
    };
    tokio::spawn(ask(
        inner.clone(),
        id.clone(),
        number.clone(),
        code,
        asked.get("state").cloned(),
    ));
    let body = format!(
        "<p>On your phone, Clak asks whether to let your agent in. Allow it if it shows this number:</p><strong>{number}</strong><p id=\"now\" role=\"status\">Waiting for your answer…</p>"
    );
    // It asks until the user has answered; the header skips ngrok's own page. `id` is
    // hexadecimal: nothing to escape.
    let script = format!(
        r#"const now=document.getElementById("now");const look=async()=>{{let a;try{{a=await(await fetch("/authorize/answer?id={id}",{{headers:{{"ngrok-skip-browser-warning":"1"}}}})).json()}}catch{{a={{step:"waiting"}}}}if(a.step==="allowed"){{now.textContent="Allowed. Back to your agent…";location.replace(a.to)}}else if(a.step==="waiting")setTimeout(look,1500);else now.textContent=a.step==="refused"?"Not allowed. You can close this page.":"Time is up. Connect again from your agent."}};look()"#
    );
    page(StatusCode::OK, "Connect an agent to Clak", &body, &script)
}

/// Six digits, to compare by eye. The space between them doesn't break the line.
fn number() -> String {
    let mut bytes = [0; 4];
    getrandom::fill(&mut bytes).expect("the system gives random bytes");
    let n = u32::from_le_bytes(bytes) % 1_000_000;
    format!("{:03}\u{a0}{:03}", n / 1000, n % 1000)
}

/// The question on this device, and what its answer makes of the page.
async fn ask(inner: Arc<Inner>, id: String, number: String, code: Code, state: Option<String>) {
    let name = &code.name;
    let request = ConsentRequest {
        id: clak_wire::json::new_id("ask"),
        kind: ConsentKind::Session,
        title: format!("{name} wants to connect to Clak"),
        question: format!("Allow {name} to connect? Its page must show {number}"),
        who: vec![
            ConsentLine::new("Agent, as it calls itself", name.clone()),
            ConsentLine::new("Signs in from", code.from.clone()),
        ],
        what: vec![ConsentLine::new("Number", number)],
        tools: vec![],
        warning: Some(
            "Allow it only if you are connecting it right now, its page shows this number, and you know where it signs in from."
                .into(),
        ),
        note: "It will see which apps are connected. Each app, and each command you haven't approved, still asks you. You can end it in Settings, Remote access.".into(),
        arguments: vec![],
        choices: None,
        asks: None,
        about: Default::default(),
    };
    let late = CancellationToken::new();
    let answer = inner.prompt.ask(request, late.clone());
    let answer = tokio::select! {
        answer = answer => Some(answer.unwrap_or(Reply::Deny)),
        _ = tokio::time::sleep(ANSWER) => None,
        _ = inner.stop.cancelled() => None,
    };
    // It also withdraws the question, if it is still there.
    late.cancel();
    let mut signing = inner.signing();
    let step = match answer {
        Some(reply) if reply.allows() => {
            let secret = secret();
            let mut to = url::Url::parse(&code.returns).expect("checked by authorize");
            to.query_pairs_mut().append_pair("code", &secret);
            if let Some(state) = &state {
                to.query_pairs_mut().append_pair("state", state);
            }
            to.query_pairs_mut().append_pair("iss", &inner.base);
            let until = now() + CODE_SECONDS;
            signing.codes.insert(secret, Code { until, ..code });
            // One agent, one opening.
            signing.until = 0.0;
            Step::Allowed(to.into())
        }
        Some(_) => Step::Refused,
        None => {
            signing.pages.remove(&id);
            return;
        }
    };
    if let Some(page) = signing.pages.get_mut(&id) {
        page.step = step;
    }
    drop(signing);
    inner.changed();
}

/// What the page asks while it waits. Who has the page's id is who opened it.
pub async fn answer(State(inner): Shared, Query(asked): Query<Fields>) -> Response {
    let mut signing = inner.signing();
    signing.tidy();
    let body = match asked.get("id").and_then(|id| signing.pages.get(id)) {
        Some(page) => match &page.step {
            Step::Waiting => json!({ "step": "waiting" }),
            Step::Refused => json!({ "step": "refused" }),
            Step::Allowed(to) => json!({ "step": "allowed", "to": to }),
        },
        None => json!({ "step": "late" }),
    };
    (no_store(), Json(body)).into_response()
}

// --- the tokens -----------------------------------------------------------------------------

pub async fn token(State(inner): Shared, Form(asked): Form<Fields>) -> Response {
    let field = |name: &str| asked.get(name).map(String::as_str).unwrap_or_default();
    let tokens = match field("grant_type") {
        "authorization_code" => {
            // Out of the list whatever comes next: a code is tried once.
            let code = inner.signing().codes.remove(field("code"));
            let good = code.filter(|code| {
                let verifier = Sha256::digest(field("code_verifier").as_bytes());
                let proof = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(verifier);
                code.until > now()
                    && code.client == field("client_id")
                    && code.returns == field("redirect_uri")
                    && code.challenge == proof
            });
            let Some(code) = good else {
                return refuse("invalid_grant", "The code isn't good, or not any more.");
            };
            inner.grants().add(&code.name, &code.from)
        }
        "refresh_token" => {
            let refreshed = inner.grants().refresh(field("refresh_token"));
            match refreshed {
                Ok(tokens) => tokens,
                Err(ended) => {
                    if let Some(id) = ended {
                        inner.agents.forget(&id);
                        inner.changed();
                    }
                    return refuse("invalid_grant", "Connect again.");
                }
            }
        }
        _ => return refuse("unsupported_grant_type", "Only codes and refresh tokens."),
    };
    inner.changed();
    let body = json!({
        "access_token": tokens.access,
        "token_type": "Bearer",
        "expires_in": ACCESS_SECONDS as i64,
        "refresh_token": tokens.refresh,
    });
    (no_store(), Json(body)).into_response()
}
