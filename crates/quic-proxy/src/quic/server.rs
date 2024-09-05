use crate::defaults::*;
use net_parse::Host;
use quinn::{crypto::rustls::QuicServerConfig, rustls, Endpoint};
use std::{io, net::SocketAddr, path::Path, sync::Arc};

use super::mtls::PlatformClientVerifier;

pub async fn init_server(
    bind: SocketAddr,
    key: &Path,
    cert: &Path,
    client_sni: &Host,
) -> io::Result<Endpoint> {
    let key = tokio::fs::read(key).await?;
    let key = rustls_pemfile::private_key(&mut &*key)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "no private key found"))?;
    let cert_chain = tokio::fs::read(cert).await?;
    let cert_chain = rustls_pemfile::certs(&mut &*cert_chain).collect::<Result<_, _>>()?;
    let server_crypto = rustls::ServerConfig::builder()
        .with_client_cert_verifier(Arc::new(PlatformClientVerifier::new(client_sni.0.clone())?))
        .with_single_cert(cert_chain, key)
        .map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("failed to build server crypto: {}", e),
            )
        })?;
    let mut server_config = quinn::ServerConfig::with_crypto(Arc::new(
        QuicServerConfig::try_from(server_crypto).map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("failed to build server config: {}", e),
            )
        })?,
    ));
    server_config.transport_config(DEFAULT_TRANSPORT_CONFIG.clone());
    let server = quinn::Endpoint::server(server_config, bind).map_err(|e| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("failed to build server: {}", e),
        )
    })?;
    Ok(server)
}
