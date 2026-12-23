//! What the Android app does, on the computer that runs the tests: an app connects, Clak's
//! screen runs its command, and the user is asked at each step.

use clak_android::{Questions, Running, origin};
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
    let hub = Running::start(&home, Questions::default()).unwrap();
    assert_ne!(hub.port(), 0);
    assert!(location::lockfile(&home).exists());
    assert!(Running::start(&home, Questions::default()).is_err());

    hub.stop();
    assert!(!location::lockfile(&home).exists());
    Running::start(&home, Questions::default()).unwrap().stop();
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

/// The next question, checked and answered.
fn answer(questions: &Questions, kind: &str, answer: &str) -> Value {
    let news = questions.next().unwrap();
    let question = news["ask"].clone();
    assert_eq!(question["kind"], kind, "{news}");
    assert!(questions.answer(question["id"].as_str().unwrap(), answer, false));
    question
}

#[test]
fn an_app_offers_a_command_and_the_user_decides() {
    let home = folder("call");
    let questions = Questions::default();
    let hub = Running::start(&home, questions.clone()).unwrap();
    let apps = tokio::runtime::Runtime::new().unwrap();
    let connect = |certificate: &str| {
        let (ours, theirs) = tokio::io::duplex(64 * 1024);
        hub.connect(ours, origin("com.example.notes", certificate));
        apps.spawn(app(theirs))
    };

    let first = connect("AA");
    let question = answer(&questions, "app", "once");
    assert_eq!(question["who"][0]["label"], "Package");
    assert_eq!(question["who"][0]["value"], "com.example.notes");
    assert_eq!(question["warning"], Value::Null);

    let listed = ask(&hub, json!({ "op": "list" }));
    answer(&questions, "session", "once");
    let listed = listed.recv().unwrap();
    assert_eq!(listed["resources"][0]["name"], "notes", "{listed}");

    let call = json!({ "op": "call", "resource": "notes", "tool": "greet", "arguments": { "name": "Ada" } });
    let refused = ask(&hub, call.clone());
    answer(&questions, "use", "deny");
    assert_eq!(refused.recv().unwrap()["code"], "denied");

    // The same app comes back without a question; one with its name and another
    // certificate doesn't.
    first.abort();
    drop(connect("AA"));
    drop(connect("BB"));
    answer(&questions, "app", "deny");

    hub.stop();
    questions.close();
    assert_eq!(questions.next(), None);
    std::fs::remove_dir_all(&home).unwrap();
}

#[test]
fn a_command_runs_once_the_user_allows_it() {
    let home = folder("run");
    let questions = Questions::default();
    let hub = Running::start(&home, questions.clone()).unwrap();
    let apps = tokio::runtime::Runtime::new().unwrap();
    let (ours, theirs) = tokio::io::duplex(64 * 1024);
    hub.connect(ours, origin("com.example.notes", "AA"));
    apps.spawn(app(theirs));
    answer(&questions, "app", "once");
    let listed = ask(&hub, json!({ "op": "list" }));
    answer(&questions, "session", "once");
    listed.recv().unwrap();

    let call = json!({ "op": "call", "resource": "notes", "tool": "greet", "arguments": { "name": "Ada" } });
    let ran = ask(&hub, call);
    let mut asked = vec![];
    // One question or two: the hub may ask for the program and the command together.
    let ran = loop {
        match ran.recv_timeout(std::time::Duration::from_millis(300)) {
            Ok(answer) => break answer,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                let question = questions.next().unwrap()["ask"].clone();
                asked.push(question["kind"].as_str().unwrap().to_owned());
                assert!(questions.answer(question["id"].as_str().unwrap(), "once", false));
            }
            Err(e) => panic!("{e}"),
        }
    };
    assert_eq!(ran["content"], "hello Ada", "{ran}");
    assert!(!asked.is_empty());

    hub.stop();
    std::fs::remove_dir_all(&home).unwrap();
}
