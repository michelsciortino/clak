//! The shim: the MCP server for clients that have no shell (Claude Desktop, the chats).
//! It does the same three things as the command line, with three tools that never
//! change — so the tool list doesn't shift under the model's feet, and the prompt cache
//! isn't lost.
//!
//! ```text
//!     programs                          the connected programs
//!     commands {program, search?}       a program's commands, with their parameters
//!     run      {program, command, arguments}
//! ```
//!
//! It decides nothing and asks nothing: every request goes to the hub, which knows who is
//! behind it (the client that launched this process) and asks the user when needed.
//!
//! It speaks both MCP eras: the one with the handshake (`initialize`) and the 2026-07-28
//! one, in which every request carries its own version and capabilities.

use crate::clock::Local;
use crate::hub::{self, HubUnavailable};
use crate::mcp::{self, Incoming, Server};
use crate::util::Object;
use serde_json::Value;
use std::io::{BufRead, Write};
use std::panic::AssertUnwindSafe;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

/// The computer's own server: the agent and the programs are on it.
const SERVER: Server = Server {
    instructions: INSTRUCTIONS,
    place: "computer",
};

/// The same rule as the skill, in a few lines.
pub const INSTRUCTIONS: &str = "The programs and services the user has connected to Clak. Whenever the user names a program or service, \
or asks for something done in a program or on a file you cannot edit directly, call `programs` before anything else. \
If the program is there: `commands` (its instructions come first), then `run`. If it is missing, or lacks what you need, \
do not look for other ways: tell the user what is missing and how to proceed (a program on the computer: open it and \
connect it to Clak from inside it; a network service: connect its MCP server or REST API, which you can do with the \
program `settings` once they agree), then ask whether to proceed another way. By default Clak asks for permission on \
first use of a program and for each command without approval. The user can enable automatic approval. Tell them before \
the call, and prefer one command that does the work to many small ones. If they refuse, or block the \
program for you, do not retry until they ask.";

/// This process's shim: stdin and stdout are the MCP channel, everything else goes to stderr.
pub fn main() {
    let stdin = std::io::stdin();
    Shim::new().run(stdin.lock(), std::io::stdout());
}

fn log(text: &str) {
    eprintln!("[shim {}] {text}", Local::now().clock());
}

/// The MCP server.
pub struct Shim {
    home: Option<PathBuf>,
}

impl Default for Shim {
    fn default() -> Self {
        Shim::new()
    }
}

/// What the call threads share: where to write, and how many calls are in flight.
struct Shared {
    home: Option<PathBuf>,
    // Stdout is the MCP channel: one line per message, written in one go.
    output: Mutex<Box<dyn Write + Send>>,
    calls: Mutex<usize>,
    done: Condvar,
}

impl Shim {
    pub fn new() -> Shim {
        Shim { home: None }
    }

    /// A shim that talks to the hub of a given folder, not the user's.
    pub fn with_home(home: PathBuf) -> Shim {
        Shim { home: Some(home) }
    }

    /// Reads messages until the client closes; replies already in flight go out, waited
    /// for at most one second, then it exits.
    pub fn run(&self, input: impl BufRead, output: impl Write + Send + 'static) {
        let shared = Arc::new(Shared {
            home: self.home.clone(),
            output: Mutex::new(Box::new(output)),
            calls: Mutex::new(0),
            done: Condvar::new(),
        });
        for line in input.split(b'\n') {
            let Ok(line) = line else { break };
            let line = line.strip_suffix(b"\r").unwrap_or(&line);
            let Some(message) = clak_wire::json::object(line) else {
                continue;
            };
            let handled =
                std::panic::catch_unwind(AssertUnwindSafe(|| dispatch(&shared, &message)));
            if handled.is_err() {
                log("unhandled message");
                if let (Some(id), true) =
                    (mcp::request_id(&message), message.contains_key("method"))
                {
                    send(&shared, mcp::failed(id, -32603, "internal error"));
                }
            }
        }
        if let Ok(calls) = shared.calls.lock() {
            let _ = shared
                .done
                .wait_timeout_while(calls, Duration::from_secs(1), |n| *n > 0);
        }
        if let Ok(mut output) = shared.output.lock() {
            let _ = output.flush();
        }
    }
}

fn send(shared: &Shared, message: Value) {
    let line = clak_wire::json::encode_line(&message);
    if let Ok(mut output) = shared.output.lock() {
        // The client has gone: there is no one to tell.
        let _ = output.write_all(&line).and_then(|()| output.flush());
    }
}

fn dispatch(shared: &Arc<Shared>, message: &Object) {
    match SERVER.read(message) {
        Incoming::Nothing => {}
        Incoming::Reply(reply) => send(shared, reply),
        Incoming::Call {
            id,
            parameters,
            modern,
        } => {
            // On its own thread: a call waiting for the user must not stop the rest.
            if let Ok(mut calls) = shared.calls.lock() {
                *calls += 1;
            }
            let shared = Arc::clone(shared);
            std::thread::spawn(move || {
                let called = std::panic::catch_unwind(AssertUnwindSafe(|| {
                    call(shared.home.as_deref(), &parameters)
                }));
                match called {
                    Ok(result) => send(&shared, mcp::called(id, result, modern)),
                    Err(_) => {
                        log("call failed");
                        send(&shared, mcp::failed(id, -32603, "internal error"));
                    }
                }
                if let Ok(mut calls) = shared.calls.lock() {
                    *calls -= 1;
                }
                shared.done.notify_all();
            });
        }
    }
}

/// A call to one of the three tools: the request to the hub, the response written for the model.
fn call(home: Option<&std::path::Path>, parameters: &Object) -> Object {
    let (request, wait) = match mcp::request(parameters) {
        Ok(asked) => asked,
        Err(refused) => return refused,
    };

    // The waiting lines are not shown: the model doesn't read the shim's stderr.
    // `ask` reads them anyway, and if time runs out it says what was being waited for.
    let home = home
        .map(PathBuf::from)
        .unwrap_or_else(clak_wire::location::home);
    let response = match hub::ask(request, hub::seconds(wait), &home, |_| {}) {
        Ok(response) => response,
        Err(HubUnavailable(message)) => return mcp::result(&message, true),
    };
    mcp::answer(parameters, &response)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake_hub::FakeHub;
    use crate::mcp::*;
    use serde_json::json;
    use std::io::Cursor;

    /// A stdout to read afterwards.
    #[derive(Clone, Default)]
    struct Sink(Arc<Mutex<Vec<u8>>>);

    impl Write for Sink {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    /// Runs the shim on some lines, and returns the replies in order of arrival.
    fn talk(shim: &Shim, lines: &[Value]) -> Vec<Value> {
        let input: String = lines
            .iter()
            .map(|l| format!("{}\n", clak_wire::json::text(l)))
            .collect();
        let sink = Sink::default();
        shim.run(Cursor::new(input.into_bytes()), sink.clone());
        let bytes = sink.0.lock().unwrap().clone();
        String::from_utf8(bytes)
            .unwrap()
            .lines()
            .map(|l| clak_wire::json::parse_str(l).unwrap())
            .collect()
    }

    fn by_id(replies: &[Value], id: i64) -> Value {
        replies
            .iter()
            .find(|r| r["id"] == id)
            .cloned()
            .unwrap_or(Value::Null)
    }

    #[test]
    fn the_handshake_and_the_tool_list() {
        let replies = talk(
            &Shim::new(),
            &[
                json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2025-06-18"}}),
                json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
                json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"}),
                json!({"jsonrpc": "2.0", "id": 3, "method": "initialize", "params": {"protocolVersion": "1999-01-01"}}),
                json!({"jsonrpc": "2.0", "id": 4, "method": "nonexistent"}),
                json!({"jsonrpc": "2.0", "id": 5, "result": {}}),
            ],
        );
        assert_eq!(replies.len(), 4);
        let init = by_id(&replies, 1);
        assert_eq!(init["result"]["protocolVersion"], "2025-06-18");
        assert_eq!(
            init["result"]["serverInfo"],
            json!({"name": "clak", "version": env!("CARGO_PKG_VERSION")})
        );
        assert_eq!(
            init["result"]["capabilities"],
            json!({"tools": {"listChanged": false}})
        );
        assert_eq!(init["result"]["instructions"], INSTRUCTIONS);
        let listed = by_id(&replies, 2);
        let names: Vec<&str> = listed["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap())
            .collect();
        assert_eq!(names, ["programs", "commands", "run"]);
        assert!(by_id(&replies, 2)["result"].get("_meta").is_none());
        assert_eq!(
            by_id(&replies, 3)["result"]["protocolVersion"],
            "2025-11-25"
        );
        assert_eq!(
            by_id(&replies, 4)["error"],
            json!({"code": -32601, "message": "Method not found: nonexistent"})
        );
    }

    #[test]
    fn the_modern_protocol_brings_the_envelope() {
        let meta = json!({"_meta": {META_VERSION: MODERN}});
        let replies = talk(
            &Shim::new(),
            &[
                json!({"jsonrpc": "2.0", "id": 1, "method": "server/discover"}),
                json!({"jsonrpc": "2.0", "id": 2, "method": "ping", "params": meta}),
                json!({"jsonrpc": "2.0", "id": 3, "method": "tools/list", "params": meta}),
                json!({"jsonrpc": "2.0", "id": 4, "method": "subscriptions/listen", "params": meta}),
            ],
        );
        let discover = &by_id(&replies, 1)["result"];
        assert_eq!(discover["supportedVersions"], json!([MODERN]));
        assert_eq!(discover["resultType"], "complete");
        assert_eq!(discover["_meta"][META_SERVER]["name"], "clak");
        assert_eq!(
            by_id(&replies, 2)["result"],
            json!({"resultType": "complete", "_meta": {META_SERVER: server_info()}})
        );
        assert_eq!(by_id(&replies, 3)["result"]["resultType"], "complete");
        let acknowledged = replies
            .iter()
            .find(|r| r["method"] == "notifications/subscriptions/acknowledged")
            .unwrap();
        assert_eq!(acknowledged["params"]["_meta"][META_SUBSCRIPTION], 4);
    }

    #[test]
    fn tools_ask_the_hub_and_answer_for_the_model() {
        let hub = FakeHub::new(vec![FakeHub::response(json!({
            "ok": true, "content": [{"type": "text", "text": "done"}, {"type": "image", "data": "AA==", "mimeType": "image/png"}],
        }))]);
        let replies = talk(
            &Shim::with_home(hub.home.clone()),
            &[
                json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {"name": "run", "arguments": {
                    "program": "revit", "command": "capture", "arguments": {"view": 3}, "wait_seconds": 5}}}),
                json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "other"}}),
            ],
        );
        let run = &by_id(&replies, 1)["result"];
        assert_eq!(run["isError"], false);
        assert_eq!(run["content"][1]["mimeType"], "image/png");
        let request = &hub.requests()[0];
        assert_eq!(request["op"], "call");
        assert_eq!(request["via"], "mcp");
        assert_eq!(request["resource"], "revit");
        assert_eq!(request["tool"], "capture");
        assert_eq!(request["arguments"], json!({"view": 3}));
        let other = &by_id(&replies, 2)["result"];
        assert_eq!(other["isError"], true);
        assert_eq!(
            other["content"][0]["text"],
            "There is no tool 'other': the tools are programs, commands and run."
        );
    }

    #[test]
    fn a_hub_error_is_a_result_with_is_error() {
        let hub = FakeHub::new(vec![FakeHub::response(
            json!({"ok": false, "code": "denied", "error": "The user refused."}),
        )]);
        let replies = talk(
            &Shim::with_home(hub.home.clone()),
            &[
                json!({"jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": {"name": "programs"}}),
            ],
        );
        assert_eq!(
            by_id(&replies, 7)["result"],
            json!({"content": [{"type": "text", "text": "The user refused."}], "isError": true})
        );
    }
}
