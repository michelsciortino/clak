//! The hub's questions, for a screen that isn't Rust: they wait here until Kotlin takes them,
//! shows them and answers.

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
pub struct Questions(Arc<Shared>);

impl Questions {
    fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn tell(&self, state: &mut State, news: Value) {
        state.news.push_back(news);
        self.0.changed.notify_all();
    }

    /// Waits for what comes next: `{"ask": question}`, or `{"withdrawn": id}` when an answer
    /// is no longer needed. None once the hub has stopped.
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

    /// Nothing more to ask: whoever waits in [`Questions::next`] is let go.
    pub fn close(&self) {
        let mut state = self.state();
        state.closed = true;
        state.open.clear();
        self.0.changed.notify_all();
    }
}

impl ConsentPrompt for Questions {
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
        let questions = self.clone();
        Box::pin(async move {
            tokio::select! {
                reply = receiver => reply.map_err(|_| "Clak is stopping".into()),
                _ = cancel.cancelled() => {
                    let mut state = questions.state();
                    state.open.remove(&id);
                    questions.tell(&mut state, json!({ "withdrawn": id }));
                    Ok(Reply::Deny)
                }
            }
        })
    }
}
