//! The way from a public address to this device. [`Remote`](crate::Remote) knows only
//! [`Tunnel`]: a new kind is a file here and a line in [`named`], and nothing else changes.

#[cfg(feature = "ngrok")]
mod ngrok;
mod own;

#[cfg(feature = "ngrok")]
pub use self::ngrok::Ngrok;
pub use own::{Loopback, Own};

use clak_hub::consent::BoxFuture;
use serde_json::{Map, Value};
use std::pin::Pin;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio_util::sync::CancellationToken;

/// A tunnel, with what it needs to open.
pub trait Tunnel: Send + Sync {
    /// Opens it, or says why it can't, in words for the user.
    fn open(&self) -> BoxFuture<Result<Opened, String>>;
}

/// A tunnel that is open. Dropping it closes it.
pub struct Opened {
    /// Where agents find it: `https://…`, without a path.
    pub address: String,
    pub connections: Box<dyn Connections>,
}

/// The answer of [`Connections::next`], as a trait object needs it.
pub type Next<'a> = Pin<Box<dyn Future<Output = Option<Box<dyn Connection>>> + Send + 'a>>;

/// What comes through a tunnel: HTTP, already decrypted.
pub trait Connections: Send + 'static {
    /// The next connection; none once the tunnel has ended.
    fn next(&mut self) -> Next<'_>;
}

pub trait Connection: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Connection for T {}

/// The tunnel with this name, set up with what the user wrote.
pub fn named(name: &str, settings: &Map<String, Value>) -> Result<Box<dyn Tunnel>, String> {
    let text = |name: &str| {
        let text = settings.get(name).and_then(Value::as_str).map(str::trim);
        text.filter(|text| !text.is_empty())
    };
    match name {
        #[cfg(feature = "ngrok")]
        "ngrok" => Ok(Box::new(Ngrok::new(text("token"), text("domain"))?)),
        "own" => Ok(Box::new(Own::new(text("address"), text("port"))?)),
        _ => Err(format!("Clak doesn't know the tunnel “{name}”.")),
    }
}

/// [`Connections`] as axum takes them. It never says that there are no more: `ended` does.
pub(crate) struct Listener {
    pub connections: Box<dyn Connections>,
    pub ended: CancellationToken,
}

impl axum::serve::Listener for Listener {
    type Io = Box<dyn Connection>;
    type Addr = ();

    async fn accept(&mut self) -> (Self::Io, ()) {
        if let Some(connection) = self.connections.next().await {
            return (connection, ());
        }
        self.ended.cancel();
        std::future::pending().await
    }

    fn local_addr(&self) -> std::io::Result<()> {
        Ok(())
    }
}
