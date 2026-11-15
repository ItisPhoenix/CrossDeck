use identity::{DeviceIdentity, fingerprint};
use quinn::{
    ClientConfig, Endpoint, ServerConfig,
    crypto::rustls::{QuicClientConfig, QuicServerConfig},
};
use rustls::{
    DigitallySignedStruct, SignatureScheme,
    client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    pki_types::{CertificateDer, PrivatePkcs8KeyDer, ServerName, UnixTime},
    server::danger::{ClientCertVerified, ClientCertVerifier},
};
use std::{
    collections::HashSet,
    sync::{Arc, RwLock},
    time::{Duration, Instant},
};

#[derive(Debug, Default)]
pub struct Policy {
    pub trusted: HashSet<String>,
    pub pairing_until: Option<Instant>,
}
#[derive(Debug)]
struct Verifier {
    policy: Arc<RwLock<Policy>>,
    expected: Option<String>,
}
impl Verifier {
    fn check(&self, cert: &CertificateDer<'_>) -> Result<(), rustls::Error> {
        if cert.len() > 8192 || cert.is_empty() {
            return Err(rustls::Error::General("invalid certificate size".into()));
        }
        let id = fingerprint(cert.as_ref());
        if let Some(expected) = &self.expected {
            return if &id == expected {
                Ok(())
            } else {
                Err(rustls::Error::General(
                    "certificate does not match selected device".into(),
                ))
            };
        }
        let policy = self
            .policy
            .read()
            .map_err(|_| rustls::Error::General("trust policy unavailable".into()))?;
        if policy.trusted.contains(&id)
            || policy
                .pairing_until
                .is_some_and(|until| until > Instant::now())
        {
            Ok(())
        } else {
            Err(rustls::Error::General(
                "device not trusted; pairing is closed".into(),
            ))
        }
    }
    fn schemes(&self) -> Vec<SignatureScheme> {
        rustls::crypto::ring::default_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}
macro_rules! signatures {
    () => {
        fn verify_tls12_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls12_signature(
                message,
                cert,
                dss,
                &rustls::crypto::ring::default_provider().signature_verification_algorithms,
            )
        }
        fn verify_tls13_signature(
            &self,
            message: &[u8],
            cert: &CertificateDer<'_>,
            dss: &DigitallySignedStruct,
        ) -> Result<HandshakeSignatureValid, rustls::Error> {
            rustls::crypto::verify_tls13_signature(
                message,
                cert,
                dss,
                &rustls::crypto::ring::default_provider().signature_verification_algorithms,
            )
        }
        fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
            self.schemes()
        }
    };
}
impl ServerCertVerifier for Verifier {
    fn verify_server_cert(
        &self,
        cert: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        self.check(cert)?;
        Ok(ServerCertVerified::assertion())
    }
    signatures!();
}
impl ClientCertVerifier for Verifier {
    fn root_hint_subjects(&self) -> &[rustls::DistinguishedName] {
        &[]
    }
    fn verify_client_cert(
        &self,
        cert: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: UnixTime,
    ) -> Result<ClientCertVerified, rustls::Error> {
        self.check(cert)?;
        Ok(ClientCertVerified::assertion())
    }
    signatures!();
}
fn tuning() -> Result<Arc<quinn::TransportConfig>, String> {
    let mut config = quinn::TransportConfig::default();
    config.keep_alive_interval(Some(Duration::from_millis(250)));
    config.max_idle_timeout(Some(
        Duration::from_millis(2000)
            .try_into()
            .map_err(|e: quinn::VarIntBoundsExceeded| e.to_string())?,
    ));
    config.max_concurrent_bidi_streams(128u32.into());
    config.max_concurrent_uni_streams(64u32.into());
    config.stream_receive_window(quinn::VarInt::from_u32(16 * 1024 * 1024));
    config.receive_window(quinn::VarInt::from_u32(32 * 1024 * 1024));
    config.send_window(32 * 1024 * 1024);
    Ok(Arc::new(config))
}
pub fn endpoint(
    identity: &DeviceIdentity,
    policy: Arc<RwLock<Policy>>,
    port: u16,
) -> Result<Endpoint, String> {
    let tls = server_tls(identity, policy)?;
    let mut config = ServerConfig::with_crypto(Arc::new(
        QuicServerConfig::try_from(tls).map_err(|e| e.to_string())?,
    ));
    config.transport_config(tuning()?);
    Endpoint::server(config, ([0, 0, 0, 0], port).into()).map_err(|e| e.to_string())
}
pub(crate) fn server_tls(
    identity: &DeviceIdentity,
    policy: Arc<RwLock<Policy>>,
) -> Result<rustls::ServerConfig, String> {
    let mut tls = rustls::ServerConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_protocol_versions(&[&rustls::version::TLS13])
    .map_err(|e| e.to_string())?
    .with_client_cert_verifier(Arc::new(Verifier {
        policy,
        expected: None,
    }))
    .with_single_cert(
        vec![CertificateDer::from(identity.cert_der.clone())],
        PrivatePkcs8KeyDer::from(identity.key_der.clone()).into(),
    )
    .map_err(|e| e.to_string())?;
    tls.alpn_protocols = vec![b"crossdeck/1".to_vec()];
    Ok(tls)
}
pub fn client_config(
    identity: &DeviceIdentity,
    policy: Arc<RwLock<Policy>>,
    expected: Option<String>,
) -> Result<ClientConfig, String> {
    let tls = client_tls(identity, policy, expected)?;
    let mut config = ClientConfig::new(Arc::new(
        QuicClientConfig::try_from(tls).map_err(|e| e.to_string())?,
    ));
    config.transport_config(tuning()?);
    Ok(config)
}
pub(crate) fn client_tls(
    identity: &DeviceIdentity,
    policy: Arc<RwLock<Policy>>,
    expected: Option<String>,
) -> Result<rustls::ClientConfig, String> {
    let mut tls = rustls::ClientConfig::builder_with_provider(Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_protocol_versions(&[&rustls::version::TLS13])
    .map_err(|e| e.to_string())?
    .dangerous()
    .with_custom_certificate_verifier(Arc::new(Verifier { policy, expected }))
    .with_client_auth_cert(
        vec![CertificateDer::from(identity.cert_der.clone())],
        PrivatePkcs8KeyDer::from(identity.key_der.clone()).into(),
    )
    .map_err(|e| e.to_string())?;
    tls.alpn_protocols = vec![b"crossdeck/1".to_vec()];
    Ok(tls)
}
pub fn peer_certificate(connection: &quinn::Connection) -> Result<Vec<u8>, String> {
    let certs = connection
        .peer_identity()
        .ok_or("missing peer identity")?
        .downcast::<Vec<CertificateDer<'static>>>()
        .map_err(|_| "unexpected identity type")?;
    certs
        .first()
        .map(|c| c.to_vec())
        .ok_or("missing peer certificate".into())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unknown_and_wrong_pins_are_rejected() {
        let identity = identity::generate().unwrap();
        let cert = CertificateDer::from(identity.cert_der.clone());
        let policy = Arc::new(RwLock::new(Policy::default()));
        assert!(
            Verifier {
                policy: policy.clone(),
                expected: None
            }
            .check(&cert)
            .is_err()
        );
        assert!(
            Verifier {
                policy: policy.clone(),
                expected: Some("wrong".into())
            }
            .check(&cert)
            .is_err()
        );
        policy
            .write()
            .unwrap()
            .trusted
            .insert(fingerprint(cert.as_ref()));
        assert!(
            Verifier {
                policy,
                expected: None
            }
            .check(&cert)
            .is_ok()
        );
    }
}
