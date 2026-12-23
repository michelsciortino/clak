//! What the hub has to show, for a screen that isn't Rust: its questions, its state and its log
//! wait here until Kotlin takes them. Kotlin answers the questions here too.

use clak_hub::consent::BoxFuture;
use clak_hub::{Choices, ConsentPrompt, ConsentRequest, Reply, Scope};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;

#[derive(Default)]
struct State {
    open: HashMap<String, (Option<Choices>, oneshot::Sender<Reply>)>,
    /// What the screen hasn't read yet, in order.
    news: std::collections::VecDeque<Value>,
    closed: bool,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

/// Cheap to clone: the hub holds one, the screen another.
#[derive(Clone, Default)]
pub struct Screen(Arc<Shared>);

impl Screen {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tell(&self, state: &mut State, news: Value) {
        state.news.push_back(news);
        self.0.changed.notify_all();
    }

    /// Something for Kotlin to do: `{"open": {"id", "address"}}`, an app to reach, and
    /// `{"close": id}`, one to let go.
    pub(crate) fn news(&self, news: Value) {
        let mut state = self.state();
        if !state.closed {
            self.tell(&mut state, news);
        }
    }

    /// What the panel shows, as the hub sends it to who watches: the state, lines of the log,
    /// replies. A state that nobody read yet gives way to the new one.
    pub(crate) fn panel(&self, message: Value) {
        let mut state = self.state();
        if state.closed {
            return;
        }
        let is_state = |message: &Value| message["type"] == "state";
        if is_state(&message) {
            state.news.retain(|news| !is_state(&news["panel"]));
        }
        self.tell(&mut state, json!({ "panel": message }));
    }

    /// Waits for what comes next: `{"ask": question}`, `{"withdrawn": id}` when an answer is no
    /// longer needed, `{"panel": message}`, or what [`Screen::news`] says. None once the hub has
    /// stopped.
    pub fn next(&self) -> Option<Value> {
        let mut state = self.state();
        loop {
            if let Some(news) = state.news.pop_front() {
                return Some(news);
            }
            if state.closed {
                return None;
            }
            state = self
                .0
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// The user's answer: `deny`, `block`, or how far the yes goes (`once`, `session`,
    /// `approve`). Anything else is a no. False if the question is no longer open.
    pub fn answer(&self, id: &str, answer: &str, always: bool) -> bool {
        let Some((choices, sender)) = self.state().open.remove(id) else {
            return false;
        };
        let reply = match answer {
            "block" => Reply::Block,
            answer => {
                Scope::parse(answer).map_or(Reply::Deny, |scope| Reply::Allow { scope, always })
            }
        };
        sender
            .send(Choices::allowed(choices.as_ref(), reply))
            .is_ok()
    }

    /// Nothing more to ask: whoever waits in [`Screen::next`] is let go.
    pub fn close(&self) {
        let mut state = self.state();
        state.closed = true;
        state.open.clear();
        self.0.changed.notify_all();
    }
}

impl ConsentPrompt for Screen {
    fn ask(
        &self,
        request: ConsentRequest,
        cancel: CancellationToken,
    ) -> BoxFuture<Result<Reply, String>> {
        let (sender, receiver) = oneshot::channel();
        let id = request.id.clone();
        {
            let mut state = self.state();
            if state.closed {
                return Box::pin(async { Err("Clak is stopping".into()) });
            }
            state
                .open
                .insert(id.clone(), (request.choices.clone(), sender));
            self.tell(&mut state, json!({ "ask": request.to_json() }));
        }
        let screen = self.clone();
        Box::pin(async move {
            tokio::select! {
                reply = receiver => reply.map_err(|_| "Clak is stopping".into()),
                _ = cancel.cancelled() => {
                    let mut state = screen.state();
                    state.open.remove(&id);
                    screen.tell(&mut state, json!({ "withdrawn": id }));
                    Ok(Reply::Deny)
                }
            }
        })
    }
}
