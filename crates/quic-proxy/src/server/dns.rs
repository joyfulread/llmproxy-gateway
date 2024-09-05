use std::net::SocketAddr;

use net_parse::Host;
use quinn::{rustls::pki_types::ServerName, RecvStream};
use tokio::{io::AsyncReadExt as _, net::lookup_host, sync::watch, time::sleep};

use crate::{error::Error, HOST_NAME_MAX};

use super::opts::NsResolveOptions;

/// dns refresh timsed task.
pub fn spawn_dns_refresh(
    initial_addr: SocketAddr,
    options: NsResolveOptions,
    host: Host,
    port: u16,
) -> watch::Receiver<SocketAddr> {
    let (tx, rx) = watch::channel(initial_addr);
    tokio::spawn(async move {
        loop {
            sleep(options.ns_refresh_duration).await;
            let mut retry = 0;
            let addr = loop {
                if retry >= options.ns_resolve_max_retry {
                    // max retry exceeded, end dns resolve task.
                    break None;
                }
                retry += 1;
                if let Some(addr) = lookup_host((host.0.as_str(), port))
                    .await
                    .ok()
                    .and_then(|mut addrs| addrs.next())
                {
                    log::info!("successfully resolved {} to {}", host.0, addr);
                    break Some(addr);
                }
                log::warn!(
                    "dns resolve of {} failed, will retry in {} sec ({}/{})",
                    host.0,
                    options.ns_resolve_retry_gap.as_secs(),
                    retry,
                    options.ns_resolve_max_retry
                );
                sleep(options.ns_resolve_retry_gap).await;
            };
            // if connection closed, stop DNS refresh task.
            if tx.is_closed() {
                break;
            }
            if let Some(addr) = addr {
                tx.send(addr).ok();
            }
        }
    });
    rx
}

/// Parse host name and resolve address.
pub async fn resolve_addr(
    mut r: RecvStream,
    options: NsResolveOptions,
) -> Result<(ServerName<'static>, watch::Receiver<SocketAddr>), Error> {
    let mut bytes = [0u8; HOST_NAME_MAX];
    let Ok(host_len) = r.read_u8().await else {
        return Err(Error::ConnectionError);
    };
    let host_len = host_len as usize;
    if host_len > HOST_NAME_MAX {
        return Err(Error::HostNameTooLong);
    }
    if r.read_exact(&mut bytes[0..host_len]).await.is_err() {
        return Err(Error::IncompleteHostName);
    }
    let Ok(port) = r.read_u16().await else {
        return Err(Error::IncompleteHostName);
    };
    let host = std::str::from_utf8(&bytes[0..host_len]).map_err(|e| {
        log::error!("error parsing host name: {}", e);
        Error::HostNameError
    })?;
    let host = Host::try_from(host).map_err(|e| {
        log::error!("error parsing host name: {}", e);
        Error::HostNameError
    })?;
    let sni = ServerName::try_from(host.0.clone()).map_err(|e| {
        log::error!("error parsing host name: {}", e);
        Error::HostNameError
    })?;

    // DNS lookup
    let Some(addr) = lookup_host((host.0.as_str(), port))
        .await
        .map_err(|e| {
            log::error!("error looking up host {} :{}", host.0, e);
            Error::DnsLookupError
        })?
        .next()
    else {
        return Err(Error::DnsLookupError);
    };

    Ok((sni, spawn_dns_refresh(addr, options, host, port)))
}
