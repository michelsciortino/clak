//! The other apps, as Rust reaches them. Only Kotlin can bind to an app's service: a request to
//! open one goes to it as news of the [`Screen`], and it hands back the app's end of a socket
//! pair, or why not. When the connection is dropped, it is told to let the app go.

use crate::Screen;
use clak_connectors::BoxFuture;
use clak_connectors::apps::{Apps, Stream};
use serde_json::json;
use std::collections::HashMap;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};
use tokio::sync::oneshot;

/// How long an app has to start and answer.
const OPENING: Duration = Duration::from_secs(20);

type Opened = Result<Box<dyn Stream>, String>;

#[derive(Clone)]
pub(crate) struct Doors {
    screen: Screen,
    waiting: Arc<Mutex<HashMap<String, oneshot::Sender<Opened>>>>,
}

impl Doors {
    pub fn new(screen: Screen) -> Doors {
        Doors {
            screen,
            waiting: Arc::default(),
        }
    }

    fn waiting(&self) -> MutexGuard<'_, HashMap<String, oneshot::Sender<Opened>>> {
        self.waiting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Kotlin's answer to `{"open": …}`. Too late, the stream is dropped, and so closed.
    pub fn opened(&self, id: &str, opened: Opened) {
        if let Some(waiting) = self.waiting().remove(id) {
            let _ = waiting.send(opened);
        }
    }
}

impl Apps for Doors {
    fn open<'a>(&'a self, address: &'a str) -> BoxFuture<'a, Opened> {
        Box::pin(async move {
            let id = clak_wire::json::new_id("door");
            let (answer, opened) = oneshot::channel();
            self.waiting().insert(id.clone(), answer);
            // From here on, whatever happens, Kotlin is told when it is over.
            let hold = Hold {
                id: id.clone(),
                doors: self.clone(),
            };
            self.screen
                .news(json!({ "open": { "id": id, "address": address } }));
            let stream = tokio::time::timeout(OPENING, opened)
                .await
                .map_err(|_| "the app didn't answer".to_owned())?
                .map_err(|_| "Clak is stopping".to_owned())??;
            Ok(Box::new(Door {
                stream,
                _hold: hold,
            }) as Box<dyn Stream>)
        })
    }
}

/// As long as this lives, Kotlin keeps the app bound.
struct Hold {
    id: String,
    doors: Doors,
}

impl Drop for Hold {
    fn drop(&mut self) {
        self.doors.waiting().remove(&self.id);
        self.doors.screen.news(json!({ "close": self.id }));
    }
}

struct Door {
    stream: Box<dyn Stream>,
    _hold: Hold,
}

impl AsyncRead for Door {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buffer: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_read(cx, buffer)
    }
}

impl AsyncWrite for Door {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bytes: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.stream).poll_write(cx, bytes)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}
