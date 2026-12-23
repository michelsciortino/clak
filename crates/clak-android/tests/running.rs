//! What the Android app does, on the computer that runs the tests: an app connects, Clak's
//! screen runs its command, and the user is asked at each step.

use clak_android::{Running, Screen, origin};
use clak_wire::location;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Map, Value, json};
use std::path::PathBuf;
use std::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

fn folder(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("clak-android-{name}-{}", std::process::id()))
}

#[test]
fn starts_once_and_leaves_nothing_behind() {
    let home = folder("start");
    let hub = Running::start(&home, Screen::default()).unwrap();
    assert_ne!(hub.port(), 0);
    assert!(location::lockfile(&home).exists());
    assert!(Running::start(&home, Screen::default()).is_err());

    hub.stop();
    assert!(!location::lockfile(&home).exists());
    Running::start(&home, Screen::default()).unwrap().stop();
    std::fs::remove_dir_all(&home).unwrap();
}

/// An app with one command, `greet`, which answers with the name it is given.
async fn app(stream: tokio::io::DuplexStream) {
    let (mut socket, _) = tokio_tungstenite::client_async("ws://clak/", stream)
        .await
        .unwrap();
    let register = json!({
        "type": "register",
        "protocol": 1,
        "resource": { "app": "Notes", "title": "Notes", "instance_id": "1" },
        "tools": [{ "name": "greet", "description": "Says hello.", "input_schema": { "type": "object" } }],
    });
    socket
        .send(Message::text(register.to_string()))
        .await
        .unwrap();
    while let Some(Ok(message)) = socket.next().await {
        let Message::Text(text) = message else {
            continue;
        };
        let message: Value = serde_json::from_str(&text).unwrap();
        if message["type"] == "call" {
            let answer = json!({
                "type": "result",
                "call_id": message["call_id"],
                "content": format!("hello {}", message["arguments"]["name"].as_str().unwrap()),
            });
            socket
                .send(Message::text(answer.to_string()))
                .await
                .unwrap();
        }
    }
}

fn ask(hub: &Running, request: Value) -> mpsc::Receiver<Value> {
    let (sender, receiver) = mpsc::channel();
    let request: Map<String, Value> = request.as_object().unwrap().clone();
    hub.request(request, move |answer| {
        let _ = sender.send(answer);
    });
    receiver
}

/// The next news that has `kind` in it, past the others.
fn next(screen: &Screen, kind: &str) -> Value {
    loop {
        let news = screen.next().unwrap();
        if !news[kind].is_null() {
            return news;
        }
    }
}

/// The next question, checked and answered.
fn answer(screen: &Screen, kind: &str, answer: &str) -> Value {
    let news = next(screen, "ask");
    let question = news["ask"].clone();
    assert_eq!(question["kind"], kind, "{news}");
    assert!(screen.answer(question["id"].as_str().unwrap(), answer, false));
    question
}

#[test]
fn an_app_offers_a_command_and_the_user_decides() {
    let home = folder("call");
    let screen = Screen::default();
    let hub = Running::start(&home, screen.clone()).unwrap();
    let apps = tokio::runtime::Runtime::new().unwrap();
    let connect = |certificate: &str| {
        let (ours, theirs) = tokio::io::duplex(64 * 1024);
        hub.connect(ours, origin("com.example.notes", certificate));
        apps.spawn(app(theirs))
    };

    let first = connect("AA");
    let question = answer(&screen, "app", "once");
    assert_eq!(question["who"][0]["label"], "Package");
    assert_eq!(question["who"][0]["value"], "com.example.notes");
    assert_eq!(question["warning"], Value::Null);

    let listed = ask(&hub, json!({ "op": "list" }));
    answer(&screen, "session", "once");
    let listed = listed.recv().unwrap();
    assert_eq!(listed["resources"][0]["name"], "notes", "{listed}");

    let call = json!({ "op": "call", "resource": "notes", "tool": "greet", "arguments": { "name": "Ada" } });
    let refused = ask(&hub, call.clone());
    answer(&screen, "use", "deny");
    assert_eq!(refused.recv().unwrap()["code"], "denied");

    // The same app comes back without a question; one with its name and another
    // certificate doesn't.
    first.abort();
    drop(connect("AA"));
    drop(connect("BB"));
    answer(&screen, "app", "deny");

    hub.stop();
    screen.close();
    while screen.next().is_some() {}
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn a_command_runs_once_the_user_allows_it() {
    let home = folder("run");
    let screen = Screen::default();
    let hub = Running::start(&home, screen.clone()).unwrap();
    let apps = tokio::runtime::Runtime::new().unwrap();
    let (ours, theirs) = tokio::io::duplex(64 * 1024);
    hub.connect(ours, origin("com.example.notes", "AA"));
    apps.spawn(app(theirs));
    answer(&screen, "app", "once");
    let listed = ask(&hub, json!({ "op": "list" }));
    answer(&screen, "session", "once");
    listed.recv().unwrap();

    let call = json!({ "op": "call", "resource": "notes", "tool": "greet", "arguments": { "name": "Ada" } });
    let ran = ask(&hub, call);
    let mut asked = vec![];
    // One question or two: the hub may ask for the program and the command together.
    let ran = loop {
        match ran.recv_timeout(std::time::Duration::from_millis(300)) {
            Ok(answer) => break answer,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let question = next(&screen, "ask")["ask"].clone();
                asked.push(question["kind"].as_str().unwrap().to_owned());
                assert!(screen.answer(question["id"].as_str().unwrap(), "once", false));
            }
            Err(e) => panic!("{e}"),
        }
    };
    assert_eq!(ran["content"], "hello Ada", "{ran}");
    assert!(!asked.is_empty());

    // From the panel the user runs it without a question.
    hub.panel(
        json!({ "type": "describe", "resource_id": "?" })
            .as_object()
            .unwrap(),
    );
    let state = loop {
        let news = next(&screen, "panel")["panel"].clone();
        if news["type"] == "state" && !news["resources"].as_array().unwrap().is_empty() {
            break news;
        }
    };
    let (sender, receiver) = mpsc::channel();
    let id = state["resources"][0]["id"].as_str().unwrap();
    let arguments = json!({ "name": "Eva" }).as_object().unwrap().clone();
    hub.run(id, "greet", arguments, move |answer| {
        sender.send(answer).unwrap()
    });
    assert_eq!(receiver.recv().unwrap()["content"], "hello Eva");

    hub.stop();
    std::fs::remove_dir_all(&home).unwrap();
}

/// The next state of remote access that is as `wanted`.
fn remote(screen: &Screen, wanted: impl Fn(&Value) -> bool) -> Value {
    loop {
        let state = next(screen, "panel")["panel"].clone();
        if state["type"] == "remote" && wanted(&state) {
            return state;
        }
    }
}

#[test]
fn remote_access_is_the_users_to_open_and_close() {
    let home = folder("remote");
    let screen = Screen::default();
    let hub = Running::start(&home, screen.clone()).unwrap();
    let say = |message: Value| hub.remote(message.as_object().unwrap());
    let off = remote(&screen, |_| true);
    assert!(off["on"].is_null() && off["error"].is_null(), "{off}");

    // What the user wrote can't work: it says so, and stays off.
    say(json!({ "do": "on", "tunnel": "own", "address": "http://example.com", "port": "8787" }));
    let wrong = remote(&screen, |s| s["error"].is_string());
    assert!(
        wrong["error"].as_str().unwrap().contains("https"),
        "{wrong}"
    );

    let port = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let local = port.local_addr().unwrap().port().to_string();
    drop(port);
    say(
        json!({ "do": "on", "tunnel": "own", "address": "https://clak.example.com/", "port": local }),
    );
    let on = remote(&screen, |s| s["on"] == true);
    assert_eq!(on["address"], "https://clak.example.com/mcp");
    let address = format!("http://127.0.0.1:{local}/mcp");
    assert!(
        on["pairing_until"].is_null(),
        "nobody can sign in yet: {on}"
    );
    let web = tokio::runtime::Runtime::new().unwrap();
    let status = || {
        let post = reqwest::Client::new().post(&address).body("{}");
        web.block_on(async { post.send().await.map(|r| r.status().as_u16()) })
    };
    assert_eq!(status().unwrap(), 401);

    say(json!({ "do": "pair" }));
    remote(&screen, |s| s["pairing_until"].is_number());

    say(json!({ "do": "off" }));
    remote(&screen, |s| s["on"].is_null());
    let closed = std::time::Instant::now();
    while status().is_ok() {
        assert!(closed.elapsed().as_secs() < 5, "it still answers");
    }
    hub.stop();
    std::fs::remove_dir_all(&home).unwrap();
}
