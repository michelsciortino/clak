//! A tunnel the user already has (Cloudflare's with a domain, or a server of theirs): it brings a public address to a port of this device, and Clak only listens there.

use super::{Connection, Connections, Next, Opened, Tunnel};
use clak_hub::consent::BoxFuture;
use std::time::Duration;
use tokio::net::TcpListener;

pub struct Own {
    address: String,
    port: u16,
}

impl Own {
    pub fn new(address: Option<&str>, port: Option<&str>) -> Result<Own, String> {
        let address = address
            .and_then(|address| url::Url::parse(address).ok())
            .filter(|a| a.scheme() == "https" && a.host_str().is_some())
            .filter(|a| a.path() == "/" && a.query().is_none() && a.fragment().is_none())
            .ok_or("The address must be like https://clak.example.com, with nothing after it.")?;
        let port = port
            .and_then(|port| port.parse().ok())
            .filter(|port| *port >= 1024)
            .ok_or("The port must be a number from 1024 to 65535.")?;
        Ok(Own {
            address: address.origin().ascii_serialization(),
            port,
        })
    }
}

impl Tunnel for Own {
    fn open(&self) -> BoxFuture<Result<Opened, String>> {
        let (address, port) = (self.address.clone(), self.port);
        Box::pin(async move {
            // Only from this device: whoever is on the same Wi-Fi goes through the tunnel too.
            let listener = TcpListener::bind(("127.0.0.1", port))
                .await
                .map_err(|e| format!("Clak can't listen on port {port}: {e}"))?;
            Ok(Opened {
                address,
                connections: Box::new(Loopback(listener)),
            })
        })
    }
}

/// Connections that come to a port of this device.
pub struct Loopback(pub TcpListener);

impl Connections for Loopback {
    fn next(&mut self) -> Next<'_> {
        Box::pin(async {
            loop {
                match self.0.accept().await {
                    Ok((stream, _)) => return Some(Box::new(stream) as Box<dyn Connection>),
                    // Too many open files, or one that has already gone: the port is still ours.
                    Err(_) => tokio::time::sleep(Duration::from_millis(500)).await,
                }
            }
        })
    }
}
