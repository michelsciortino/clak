//! ngrok's tunnel, inside Clak: nothing else to install, and an account's address stays the same.
//! ngrok ends the TLS, so it can read what passes: whoever turns this on must be told.

use super::{Connection, Connections, Next, Opened, Tunnel};
use clak_hub::consent::BoxFuture;
use futures_util::TryStreamExt;
use ngrok::prelude::*;
use ngrok::tunnel::HttpTunnel;
use std::time::Duration;

/// How often it checks that the tunnel is still there. ngrok's 10 seconds would wake a phone
/// all the time.
const HEARTBEAT: Duration = Duration::from_secs(45);

/// How long it has to open: without a network, the library would go on trying.
const OPENING: Duration = Duration::from_secs(30);

pub struct Ngrok {
    token: String,
    domain: String,
}

impl Ngrok {
    /// `domain` is the account's, or another of the user's. Without it some accounts get a new
    /// address each time, and every agent would have to be connected again.
    pub fn new(token: Option<&str>, domain: Option<&str>) -> Result<Ngrok, String> {
        let domain = domain.ok_or("ngrok needs the account's domain.")?;
        Ok(Ngrok {
            token: token.ok_or("ngrok needs the account's authtoken.")?.into(),
            domain: domain
                .trim_start_matches("https://")
                .trim_end_matches('/')
                .into(),
        })
    }
}

impl Tunnel for Ngrok {
    fn open(&self) -> BoxFuture<Result<Opened, String>> {
        let opening = connect(self.token.clone(), self.domain.clone());
        Box::pin(async move {
            tokio::time::timeout(OPENING, opening)
                .await
                .map_err(|_| "ngrok didn't answer. Check this device's connection.".to_owned())?
        })
    }
}

async fn connect(token: String, domain: String) -> Result<Opened, String> {
    let mut builder = ngrok::Session::builder();
    builder
        .authtoken(token)
        .client_info("clak", env!("CARGO_PKG_VERSION"), None::<String>)
        .heartbeat_interval(HEARTBEAT)
        .map_err(|e| whole(&e))?;
    let session = builder.connect().await.map_err(|e| whole(&e))?;
    let mut endpoint = session.http_endpoint();
    endpoint.domain(domain);
    let tunnel = endpoint.listen().await.map_err(|e| whole(&e))?;
    Ok(Opened {
        address: tunnel.url().to_owned(),
        connections: Box::new(Open {
            tunnel,
            _session: session,
        }),
    })
}

struct Open {
    tunnel: HttpTunnel,
    // The tunnel lasts as long as its session.
    _session: ngrok::Session,
}

impl Connections for Open {
    fn next(&mut self) -> Next<'_> {
        Box::pin(async {
            let connection = self.tunnel.try_next().await.ok().flatten()?;
            Some(Box::new(connection) as Box<dyn Connection>)
        })
    }
}

/// An error with its causes: ngrok's say little without.
fn whole(error: &dyn std::error::Error) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(error) = cause {
        let more = error.to_string();
        if !text.contains(&more) {
            text = format!("{text}: {more}");
        }
        cause = error.source();
    }
    text
}
