use crate::quic::defaults::*;
use net_parse::Host;
use quinn::{
    crypto::rustls::QuicServerConfig,
    rustls::{
        self,
        client::danger::ServerCertVerifier as _,
        pki_types::{DnsName, ServerName},
        server::danger::ClientCertVerifier,
    },
    Endpoint,
};
use rustls_platform_verifier::Verifier;
use std::{io, net::SocketAddr, path::Path, sync::Arc};

/// Blocking.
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

#[derive(Debug)]
pub struct PlatformClientVerifier {
    sni: ServerName<'static>,
    inner: Verifier,
}

impl PlatformClientVerifier {
    pub fn new(sni: String) -> io::Result<Self> {
        let dns_name = DnsName::try_from(sni)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e.to_string()))?;
        Ok(Self {
            sni: ServerName::DnsName(dns_name),
            inner: Verifier::new(),
        })
    }
}

impl ClientCertVerifier for PlatformClientVerifier {
    fn root_hint_subjects(&self) -> &[quinn::rustls::DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &quinn::rustls::pki_types::CertificateDer<'_>,
        intermediates: &[quinn::rustls::pki_types::CertificateDer<'_>],
        now: quinn::rustls::pki_types::UnixTime,
    ) -> Result<quinn::rustls::server::danger::ClientCertVerified, quinn::rustls::Error> {
        self.inner
            .verify_server_cert(end_entity, intermediates, &self.sni, &[], now)?;
        Ok(quinn::rustls::server::danger::ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &quinn::rustls::pki_types::CertificateDer<'_>,
        dss: &quinn::rustls::DigitallySignedStruct,
    ) -> Result<quinn::rustls::client::danger::HandshakeSignatureValid, quinn::rustls::Error> {
        self.inner.verify_tls12_signature(message, cert, dss)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &quinn::rustls::pki_types::CertificateDer<'_>,
        dss: &quinn::rustls::DigitallySignedStruct,
    ) -> Result<quinn::rustls::client::danger::HandshakeSignatureValid, quinn::rustls::Error> {
        self.inner.verify_tls13_signature(message, cert, dss)
    }

    fn supported_verify_schemes(&self) -> Vec<quinn::rustls::SignatureScheme> {
        self.inner.supported_verify_schemes()
    }
}
