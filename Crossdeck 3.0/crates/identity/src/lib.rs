use rcgen::{CertifiedKey, generate_simple_self_signed};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct DeviceIdentity {
    pub device_id: String,
    pub cert_der: Vec<u8>,
    pub key_der: Vec<u8>,
}

pub fn generate() -> Result<DeviceIdentity, String> {
    let CertifiedKey { cert, signing_key } =
        generate_simple_self_signed(vec!["crossdeck.local".to_owned()])
            .map_err(|e| format!("identity generation failed: {e}"))?;
    let cert_der = cert.der().to_vec();
    Ok(DeviceIdentity {
        device_id: hex::encode(Sha256::digest(&cert_der)),
        cert_der,
        key_der: signing_key.serialize_der(),
    })
}

pub fn fingerprint(cert: &[u8]) -> String {
    hex::encode(Sha256::digest(cert))
}

pub fn comparison_code(exported: &[u8; 32]) -> String {
    let value = u32::from_be_bytes(exported[..4].try_into().expect("fixed exporter")) % 1_000_000;
    format!("{value:06}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fingerprint_is_stable_and_identity_id_matches() {
        let identity = generate().unwrap();
        assert_eq!(
            fingerprint(&identity.cert_der),
            fingerprint(&identity.cert_der)
        );
        assert_eq!(identity.device_id, fingerprint(&identity.cert_der));
    }
}
