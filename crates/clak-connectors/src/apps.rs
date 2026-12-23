//! MCP servers inside other apps of the device, where the system lets apps talk to each other
//! (on Android, a bound service: docs/android-mcp.md). The app knows nothing of Clak: it only
//! speaks MCP, one message per line, as a program does over stdio.
//!
//! Which app an address names, whether it is still the same one, and how it is reached, is the
//! system's business, behind [`Apps`]. Without one, an app's server is out of reach.

use crate::BoxFuture;
use tokio::io::{AsyncRead, AsyncWrite};

/// An app's address starts with this: `app:<package>/<service>#<certificate>` on Android.
pub const SCHEME: &str = "app:";

/// A connection to an app. Dropping it lets the app go.
pub trait Stream: AsyncRead + AsyncWrite + Send + Unpin {}
impl<T: AsyncRead + AsyncWrite + Send + Unpin> Stream for T {}

pub trait Apps: Send + Sync {
    /// Opens a connection to the server at `address`, or says why it can't.
    fn open<'a>(&'a self, address: &'a str) -> BoxFuture<'a, Result<Box<dyn Stream>, String>>;
}

pub(crate) fn is_app(address: &str) -> bool {
    address.starts_with(SCHEME)
}

/// The app's own identifier: its package.
pub(crate) fn package(address: &str) -> &str {
    let rest = address.strip_prefix(SCHEME).unwrap_or(address);
    rest.split(['/', '#']).next().unwrap_or(rest)
}
