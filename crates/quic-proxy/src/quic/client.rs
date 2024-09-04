use crate::defaults::*;
use quinn::{crypto::rustls::QuicClientConfig, rustls, Endpoint};
use rustls_platform_verifier::Verifier;
use std::{fs, io, net::Ipv6Addr, path::PathBuf, sync::Arc};

pub struct ClientAuthConfig {
    /// client auth key
    pub key: PathBuf,
    /// client auth cert
    pub cert: PathBuf,
}

/// Best save this for reuse (Blocking).
pub fn quinn_client_config(config: ClientAuthConfig) -> io::Result<quinn::ClientConfig> {
    let key = fs::read(config.key)?;
    let key = rustls_pemfile::private_key(&mut &*key)?
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, "no private key found"))?;
    let cert_chain = fs::read(config.cert)?;
    let cert_chain = rustls_pemfile::certs(&mut &*cert_chain).collect::<Result<_, _>>()?;
    let mut client_crypto = rustls::ClientConfig::builder()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(Verifier::new()))
        .with_client_auth_cert(cert_chain, key)
        .map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("failed to build client crypto: {}", e),
            )
        })?;
    client_crypto.enable_early_data = true;
    let mut client_config = quinn::ClientConfig::new(Arc::new(
        QuicClientConfig::try_from(client_crypto).map_err(|e| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("failed to build server config: {}", e),
            )
        })?,
    ));
    client_config.transport_config(DEFAULT_TRANSPORT_CONFIG.clone());
    Ok(client_config)
}

pub fn quinn_client() -> io::Result<Endpoint> {
    quinn::Endpoint::client((Ipv6Addr::UNSPECIFIED, 0).into())
}
