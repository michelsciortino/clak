//! An agent's side, over real HTTP: from the address to a command's answer, with the user's yes
//! at each step, and what must not get in.

use base64::Engine as _;
use clak_hub::consent::BoxFuture;
use clak_hub::{AgentIdentity, ConsentPrompt, ConsentRequest, Hub, HubOptions, Platform, Reply};
use clak_remote::tunnel::{Loopback, named};
use clak_remote::{Agents, Remote};
use reqwest::{Client, Response, StatusCode};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use tokio::sync::{Mutex, mpsc, oneshot};
use tokio_util::sync::CancellationToken;

struct Phone(Agents);

impl Platform for Phone {
    fn agent_of(
        &self,
        _: Option<u32>,
        _: &Map<String, Value>,
        _: &HashSet<String>,
    ) -> Option<AgentIdentity> {
        None
    }
    fn is_alive(&self, agent: &AgentIdentity) -> bool {
        self.0.alive(agent)
    }
    fn attest_loopback(&self, _: u16, _: u16) -> Value {
        json!({ "exe": "notes", "signed": "valid", "signer": "Example" })
    }
    fn executable_hash(&self, _: &str) -> Option<String> {
        None
    }
}

type Question = (ConsentRequest, oneshot::Sender<Reply>);

/// The user: the questions come out of `asked`.
struct User {
    ask: mpsc::UnboundedSender<Question>,
    asked: Mutex<mpsc::UnboundedReceiver<Question>>,
}

impl ConsentPrompt for User {
    fn ask(
        &self,
        request: ConsentRequest,
        cancel: CancellationToken,
    ) -> BoxFuture<Result<Reply, String>> {
        let (answer, reply) = oneshot::channel();
        let _ = self.ask.send((request, answer));
        Box::pin(async move {
            tokio::select! {
                reply = reply => reply.map_err(|e| e.to_string()),
                _ = cancel.cancelled() => Ok(Reply::Deny),
            }
        })
    }
}

impl User {
    async fn next(&self) -> Question {
        let wait = std::time::Duration::from_secs(5);
        tokio::time::timeout(wait, async { self.asked.lock().await.recv().await })
            .await
            .expect("a question")
            .unwrap()
    }
}

struct World {
    hub: Hub,
    remote: Remote,
    user: Arc<User>,
    base: String,
    http: Client,
    home: std::path::PathBuf,
}

const RETURNS: &str = "https://claude.ai/api/mcp/auth_callback";
/// `["Claude",["https://claude.ai/api/mcp/auth_callback"]]`: what registering gives.
const CLIENT: &str = "WyJDbGF1ZGUiLFsiaHR0cHM6Ly9jbGF1ZGUuYWkvYXBpL21jcC9hdXRoX2NhbGxiYWNrIl1d";
const VERIFIER: &str = "a-verifier-that-is-long-enough-to-be-one-0123456789";

async fn world() -> World {
    static COUNT: AtomicUsize = AtomicUsize::new(0);
    let n = COUNT.fetch_add(1, Ordering::SeqCst);
    let home = std::env::temp_dir().join(format!("clak-remote-{}-{n}", std::process::id()));
    let agents = Agents::default();
    let (ask, asked) = mpsc::unbounded_channel();
    let user = Arc::new(User {
        ask,
        asked: Mutex::new(asked),
    });
    let mut options = HubOptions::new(Arc::new(Phone(agents.clone())));
    options.settings = false;
    options.consent = Some(user.clone());
    let hub = Hub::try_start(&home, options, None).await.unwrap().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let remote = Remote::new(
        hub.broker().clone(),
        user.clone(),
        agents,
        &home,
        &base,
        || {},
    );
    let serving = remote.clone();
    tokio::spawn(async move { serving.serve(Box::new(Loopback(listener))).await });
    let http = Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    World {
        hub,
        remote,
        user,
        base,
        http,
        home,
    }
}

impl World {
    async fn get(&self, path: &str) -> Response {
        self.http
            .get(format!("{}{path}", self.base))
            .send()
            .await
            .unwrap()
    }

    fn authorize(&self, returns: &str) -> String {
        let proof =
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(Sha256::digest(VERIFIER));
        let query = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs([
                ("response_type", "code"),
                ("client_id", CLIENT),
                ("redirect_uri", returns),
                ("code_challenge", &proof),
                ("code_challenge_method", "S256"),
                ("state", "a&b"),
                ("resource", &format!("{}/mcp", self.base)),
            ])
            .finish();
        format!("/authorize?{query}")
    }

    /// The page's text and the id it asks with.
    async fn page(&self) -> (String, String) {
        let page = self.get(&self.authorize(RETURNS)).await;
        assert_eq!(page.status(), StatusCode::OK);
        assert!(
            page.headers()["content-security-policy"]
                .to_str()
                .unwrap()
                .contains("frame-ancestors 'none'")
        );
        let text = page.text().await.unwrap();
        let id = text.split("/authorize/answer?id=").nth(1).unwrap()[..64].to_owned();
        (text, id)
    }

    async fn step(&self, id: &str) -> Value {
        self.get(&format!("/authorize/answer?id={id}"))
            .await
            .json()
            .await
            .unwrap()
    }

    async fn token(&self, fields: &[(&str, &str)]) -> (StatusCode, Value) {
        let body = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(fields)
            .finish();
        let answer = self
            .http
            .post(format!("{}/token", self.base))
            .header("content-type", "application/x-www-form-urlencoded")
            .body(body)
            .send()
            .await
            .unwrap();
        (answer.status(), answer.json().await.unwrap())
    }

    /// From the user's «Connect an agent» to the code the agent receives.
    async fn code(&self) -> String {
        self.remote.pair();
        let (text, id) = self.page().await;
        let (question, answer) = self.user.next().await;
        assert!(
            text.contains(&question.what[0].value),
            "the same number on both"
        );
        assert_eq!(self.step(&id).await["step"], "waiting");
        answer.send(Reply::YES).unwrap();
        loop {
            let step = self.step(&id).await;
            if step["step"] == "allowed" {
                let to = url::Url::parse(step["to"].as_str().unwrap()).unwrap();
                assert!(to.as_str().starts_with(RETURNS));
                let query: std::collections::HashMap<_, _> =
                    to.query_pairs().into_owned().collect();
                assert_eq!(query["state"], "a&b");
                return query["code"].clone();
            }
        }
    }

    async fn sign_in(&self) -> (String, String) {
        let code = self.code().await;
        let (status, tokens) = self.token(&exchange(&code, VERIFIER)).await;
        assert_eq!(status, StatusCode::OK, "{tokens}");
        (
            text(&tokens["access_token"]),
            text(&tokens["refresh_token"]),
        )
    }

    async fn post(&self, token: &str, message: Value) -> Response {
        self.http
            .post(format!("{}/mcp", self.base))
            .bearer_auth(token)
            .header("accept", "application/json, text/event-stream")
            .json(&message)
            .send()
            .await
            .unwrap()
    }

    async fn call(&self, token: &str, name: &str, arguments: Value) -> Value {
        let message = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": name, "arguments": arguments}});
        let answer: Value = self.post(token, message).await.json().await.unwrap();
        answer["result"].clone()
    }

    /// An app with one command, which returns a picture.
    async fn app(&self) -> clak_kit::LiveResource {
        let app = clak_kit::LiveResource::new("Notes", "Note", None, Some(self.home.clone()));
        app.tool("draw", "Draws the note.", None, |_| async {
            Ok(json!([{ "type": "image", "mimeType": "image/png", "data": "AA==" }]))
        });
        let connecting = app.clone();
        let connected = tokio::spawn(async move { connecting.connect().await });
        self.user.next().await.1.send(Reply::YES).unwrap();
        connected.await.unwrap().unwrap();
        app
    }

    async fn end(self) {
        self.remote.stop();
        self.hub.stop().await;
        let _ = std::fs::remove_dir_all(self.home);
    }
}

fn text(value: &Value) -> String {
    value.as_str().unwrap().to_owned()
}

fn exchange<'a>(code: &'a str, verifier: &'a str) -> [(&'a str, &'a str); 5] {
    [
        ("grant_type", "authorization_code"),
        ("code", code),
        ("client_id", CLIENT),
        ("redirect_uri", RETURNS),
        ("code_verifier", verifier),
    ]
}

#[tokio::test]
async fn an_agent_signs_in_and_uses_an_app() {
    let w = world().await;
    let app = w.app().await;

    // As an agent discovers it: from the 401 to where the tokens are.
    let first = w.post("nothing", json!({})).await;
    assert_eq!(first.status(), StatusCode::UNAUTHORIZED);
    let from = first.headers()["www-authenticate"]
        .to_str()
        .unwrap()
        .to_owned();
    let from = from
        .split('"')
        .nth(1)
        .unwrap()
        .strip_prefix(&w.base)
        .unwrap()
        .to_owned();
    let resource: Value = w.get(&from).await.json().await.unwrap();
    assert_eq!(resource["resource"], format!("{}/mcp", w.base));
    assert_eq!(resource["authorization_servers"][0], w.base);
    let server: Value = w
        .get("/.well-known/oauth-authorization-server")
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(server["code_challenge_methods_supported"][0], "S256");
    let registered = w
        .http
        .post(text(&server["registration_endpoint"]))
        .json(&json!({ "redirect_uris": [RETURNS], "client_name": "Claude" }))
        .send()
        .await
        .unwrap();
    assert_eq!(registered.status(), StatusCode::CREATED);
    let registered: Value = registered.json().await.unwrap();
    assert_eq!(registered["client_id"], CLIENT);

    let (token, _) = w.sign_in().await;
    let hello = json!({"jsonrpc": "2.0", "id": 0, "method": "initialize", "params": {"protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": {"name": "claude", "version": "1"}}});
    let hello: Value = w.post(&token, hello).await.json().await.unwrap();
    assert_eq!(hello["result"]["protocolVersion"], "2025-11-25");
    let done = w
        .post(
            &token,
            json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        )
        .await;
    assert_eq!(done.status(), StatusCode::ACCEPTED);
    let tools: Value = w
        .post(
            &token,
            json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
        )
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 3);

    // Seeing the apps was allowed with the sign-in; using one asks, and so does its command.
    let programs = w.call(&token, "programs", json!({ "which": "all" })).await;
    assert!(
        programs["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("notes"),
        "{programs}"
    );
    let run = w.call(
        &token,
        "run",
        json!({ "program": "notes", "command": "draw" }),
    );
    let answers = async {
        let (question, answer) = w.user.next().await;
        assert!(question.title.contains("Claude"), "{}", question.title);
        assert!(
            question.who.iter().any(|l| l.value.contains("claude.ai")),
            "{:?}",
            question.who
        );
        assert!(question.note.contains("an hour"), "{}", question.note);
        answer.send(Reply::YES).unwrap();
        w.user.next().await.1.send(Reply::YES).unwrap();
    };
    let (picture, ()) = tokio::join!(run, answers);
    assert_eq!(picture["content"][0]["mimeType"], "image/png", "{picture}");
    assert_eq!(picture["isError"], false);

    // Revoked on the phone: the token is worth nothing, and the session is gone.
    let id = text(&w.remote.state()["agents"][0]["id"]);
    w.remote.revoke(&id);
    assert_eq!(
        w.post(&token, json!({})).await.status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(w.hub.broker().run(|c| c.snapshot())["sessions"], json!([]));
    app.close("done").await;
    w.end().await;
}

#[tokio::test]
async fn only_who_the_user_expects_can_ask() {
    let w = world().await;
    // The user hasn't said that an agent is coming: no question.
    let closed = w.get(&w.authorize(RETURNS)).await;
    assert_eq!(closed.status(), StatusCode::BAD_REQUEST);
    w.remote.pair();
    // Nothing goes to an address that the agent didn't register.
    for returns in [
        "https://claude.ai.evil.example/api/mcp/auth_callback",
        "http://claude.ai/api/mcp/auth_callback",
    ] {
        assert_eq!(
            w.get(&w.authorize(returns)).await.status(),
            StatusCode::BAD_REQUEST
        );
    }
    // Refused: the page says so, and there is no code.
    let (_, id) = w.page().await;
    w.user.next().await.1.send(Reply::Deny).unwrap();
    while w.step(&id).await["step"] == "waiting" {}
    assert_eq!(w.step(&id).await["step"], "refused");
    // A stranger can't fill the screen.
    let _pages = (w.page().await, w.page().await);
    assert_eq!(
        w.get(&w.authorize(RETURNS)).await.status(),
        StatusCode::BAD_REQUEST
    );
    w.end().await;
}

#[tokio::test]
async fn codes_and_refresh_tokens_are_good_once() {
    let w = world().await;
    let code = w.code().await;
    assert_eq!(
        w.token(&exchange(&code, "another verifier")).await.0,
        StatusCode::BAD_REQUEST
    );
    // Tried once, even badly, it is over.
    assert_eq!(
        w.token(&exchange(&code, VERIFIER)).await.0,
        StatusCode::BAD_REQUEST
    );

    let (old, refresh) = w.sign_in().await;
    let again = |token: String| {
        let w = &w;
        async move {
            w.token(&[
                ("grant_type", "refresh_token"),
                ("refresh_token", &token),
                ("client_id", CLIENT),
            ])
            .await
        }
    };
    let (status, tokens) = again(refresh.clone()).await;
    assert_eq!(status, StatusCode::OK);
    let ping = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"});
    assert_eq!(
        w.post(&old, ping.clone()).await.status(),
        StatusCode::UNAUTHORIZED
    );
    let new = text(&tokens["access_token"]);
    assert_eq!(w.post(&new, ping.clone()).await.status(), StatusCode::OK);
    // The answer may have been lost: the one before works for a moment more.
    let (status, tokens) = again(refresh).await;
    assert_eq!(status, StatusCode::OK);
    let new = text(&tokens["access_token"]);
    assert_eq!(again("unknown".into()).await.1["error"], "invalid_grant");

    // Only hashes are written.
    let file = std::fs::read_to_string(w.home.join("remote.json")).unwrap();
    assert!(!file.contains(&new) && !file.contains(&text(&tokens["refresh_token"])));
    // Another web page isn't the agent.
    let page = w
        .http
        .post(format!("{}/mcp", w.base))
        .bearer_auth(&new)
        .header("origin", "https://evil.example")
        .json(&ping)
        .send()
        .await
        .unwrap();
    assert_eq!(page.status(), StatusCode::FORBIDDEN);

    // Off means off, on a connection that is already open too.
    w.remote.stop();
    let after = w
        .http
        .post(format!("{}/mcp", w.base))
        .bearer_auth(&new)
        .json(&ping)
        .send()
        .await;
    assert!(after.is_err() || after.unwrap().status() == StatusCode::SERVICE_UNAVAILABLE);
    w.end().await;
}

#[tokio::test]
async fn any_agent_can_register_and_the_user_sees_where_it_goes() {
    let w = world().await;
    let register = async |name: &str, returns: &str| {
        let answer = w
            .http
            .post(format!("{}/register", w.base))
            .json(&json!({ "client_name": name, "redirect_uris": [returns] }))
            .send()
            .await
            .unwrap();
        let status = answer.status();
        (status, answer.json::<Value>().await.unwrap())
    };
    for returns in [
        "http://example.com/callback",
        "javascript://example.com/%0aalert(1)",
        "data:text/html,hello",
        "https://user@example.com/",
        "nothing",
    ] {
        let (status, _) = register("Agent", returns).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{returns}");
    }
    let open = async |client: &Value, returns: &str| {
        let query = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs([
                ("response_type", "code"),
                ("client_id", client["client_id"].as_str().unwrap()),
                ("redirect_uri", returns),
                ("code_challenge", &"a".repeat(43)),
                ("code_challenge_method", "S256"),
            ])
            .finish();
        w.get(&format!("/authorize?{query}")).await.status()
    };
    // The port of a program changes, and nothing else does.
    let (_, program) = register("My <b>agent</b>\n", "http://127.0.0.1/callback").await;
    w.remote.pair();
    assert_eq!(
        open(&program, "http://127.0.0.1:4567/other").await,
        StatusCode::BAD_REQUEST
    );
    for (client, returns, name, from) in [
        (
            program,
            "http://127.0.0.1:4567/callback",
            "My bagentb",
            "a program",
        ),
        (
            register("ChatGPT", "https://chatgpt.com/connector/oauth/x")
                .await
                .1,
            "https://chatgpt.com/connector/oauth/x",
            "ChatGPT",
            "chatgpt.com",
        ),
        (
            register("", "cursor://anysphere.cursor-mcp/oauth/callback")
                .await
                .1,
            "cursor://anysphere.cursor-mcp/oauth/callback",
            "An agent",
            "cursor:",
        ),
    ] {
        assert_eq!(open(&client, returns).await, StatusCode::OK, "{returns}");
        let (question, _) = w.user.next().await;
        assert_eq!(question.who[0].value, name);
        assert!(question.who[1].value.contains(from), "{:?}", question.who);
    }
    w.end().await;
}

#[test]
fn a_tunnel_is_chosen_by_name() {
    let settings = |value: Value| value.as_object().unwrap().clone();
    let own = |address: &str, port: &str| {
        named(
            "own",
            &settings(json!({ "address": address, "port": port })),
        )
        .is_ok()
    };
    assert!(own("https://clak.example.com", "8787"));
    assert!(!own("https://clak.example.com/mcp", "8787"));
    assert!(!own("http://clak.example.com", "8787"));
    assert!(!own("https://clak.example.com", "80"));
    assert!(named("carrier pigeon", &settings(json!({}))).is_err());
}
