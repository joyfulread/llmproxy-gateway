use std::io;

use quinn::rustls::{
    client::danger::ServerCertVerifier as _,
    pki_types::{DnsName, ServerName},
    server::danger::ClientCertVerifier,
};
use rustls_platform_verifier::Verifier;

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
