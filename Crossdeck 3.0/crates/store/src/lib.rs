use identity::DeviceIdentity;
use ring::{
    aead,
    rand::{SecureRandom, SystemRandom},
};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{path::Path, sync::Mutex};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct TrustedPeer {
    pub id: String,
    pub name: String,
    pub certificate_der: Vec<u8>,
    pub last_address: String,
    pub permissions: Vec<String>,
}

pub struct TrustStore {
    connection: Mutex<Connection>,
    key: [u8; 32],
}

impl TrustStore {
    pub fn open(path: &Path, master_key: [u8; 32]) -> Result<Self, String> {
        let connection = Connection::open(path).map_err(db_error)?;
        connection.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE IF NOT EXISTS encrypted_records (id TEXT PRIMARY KEY, nonce BLOB NOT NULL, ciphertext BLOB NOT NULL);")
            .map_err(db_error)?;
        Ok(Self {
            connection: Mutex::new(connection),
            key: master_key,
        })
    }

    pub fn load_identity(&self) -> Result<Option<DeviceIdentity>, String> {
        self.load("identity")
    }

    pub fn save_identity(&self, identity: &DeviceIdentity) -> Result<(), String> {
        self.save("identity", identity)
    }

    pub fn load_name(&self) -> Result<Option<String>, String> {
        self.load::<String>("device_name")?
            .map(|name| validate_name(&name).map(|()| name))
            .transpose()
    }

    pub fn save_name(&self, name: &str) -> Result<(), String> {
        validate_name(name)?;
        self.save("device_name", &name)
    }

    pub fn peers(&self) -> Result<Vec<TrustedPeer>, String> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| "store mutex poisoned".to_owned())?;
        let mut statement = connection.prepare("SELECT id, nonce, ciphertext FROM encrypted_records WHERE id LIKE 'peer:%' ORDER BY id")
            .map_err(db_error)?;
        let rows = statement
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Vec<u8>>(1)?,
                    row.get::<_, Vec<u8>>(2)?,
                ))
            })
            .map_err(db_error)?;
        rows.map(|row| {
            let (id, nonce, ciphertext) = row.map_err(db_error)?;
            let peer: TrustedPeer = self.decrypt(&id, &nonce, &ciphertext)?;
            validate_peer(&peer)?;
            if id != format!("peer:{}", peer.id) {
                return Err("trusted peer row id mismatch".into());
            }
            Ok(peer)
        })
        .collect()
    }

    pub fn trust(&self, peer: &TrustedPeer) -> Result<(), String> {
        validate_peer(peer)?;
        self.save(&format!("peer:{}", peer.id), peer)
    }

    pub fn revoke(&self, id: &str) -> Result<(), String> {
        self.connection
            .lock()
            .map_err(|_| "store mutex poisoned".to_owned())?
            .execute(
                "DELETE FROM encrypted_records WHERE id = ?1",
                [format!("peer:{id}")],
            )
            .map_err(db_error)?;
        Ok(())
    }

    fn load<T: DeserializeOwned>(&self, id: &str) -> Result<Option<T>, String> {
        let connection = self
            .connection
            .lock()
            .map_err(|_| "store mutex poisoned".to_owned())?;
        let record = connection
            .query_row(
                "SELECT nonce, ciphertext FROM encrypted_records WHERE id = ?1",
                [id],
                |row| Ok((row.get::<_, Vec<u8>>(0)?, row.get::<_, Vec<u8>>(1)?)),
            )
            .optional()
            .map_err(db_error)?;
        record
            .map(|(nonce, ciphertext)| self.decrypt(id, &nonce, &ciphertext))
            .transpose()
    }

    fn save<T: Serialize>(&self, id: &str, value: &T) -> Result<(), String> {
        let plaintext =
            serde_json::to_vec(value).map_err(|e| format!("serialize store record: {e}"))?;
        let rng = SystemRandom::new();
        let mut nonce = [0u8; 12];
        rng.fill(&mut nonce)
            .map_err(|_| "OS random generation failed".to_owned())?;
        let unbound = aead::UnboundKey::new(&aead::AES_256_GCM, &self.key)
            .map_err(|_| "invalid store key".to_owned())?;
        let key = aead::LessSafeKey::new(unbound);
        let mut ciphertext = plaintext;
        key.seal_in_place_append_tag(
            aead::Nonce::assume_unique_for_key(nonce),
            aead::Aad::from(id.as_bytes()),
            &mut ciphertext,
        )
        .map_err(|_| "store encryption failed".to_owned())?;
        self.connection.lock().map_err(|_| "store mutex poisoned".to_owned())?
            .execute("INSERT INTO encrypted_records(id, nonce, ciphertext) VALUES(?1, ?2, ?3) ON CONFLICT(id) DO UPDATE SET nonce=excluded.nonce, ciphertext=excluded.ciphertext", params![id, nonce.as_slice(), ciphertext])
            .map_err(db_error)?;
        Ok(())
    }

    fn decrypt<T: DeserializeOwned>(
        &self,
        id: &str,
        nonce: &[u8],
        ciphertext: &[u8],
    ) -> Result<T, String> {
        let nonce: [u8; 12] = nonce
            .try_into()
            .map_err(|_| "invalid store nonce".to_owned())?;
        let unbound = aead::UnboundKey::new(&aead::AES_256_GCM, &self.key)
            .map_err(|_| "invalid store key".to_owned())?;
        let key = aead::LessSafeKey::new(unbound);
        let mut plaintext = ciphertext.to_vec();
        let bytes = key
            .open_in_place(
                aead::Nonce::assume_unique_for_key(nonce),
                aead::Aad::from(id.as_bytes()),
                &mut plaintext,
            )
            .map_err(|_| "store record authentication failed".to_owned())?;
        serde_json::from_slice(bytes).map_err(|e| format!("invalid store record: {e}"))
    }
}

fn db_error(error: rusqlite::Error) -> String {
    format!("SQLite error: {error}")
}

fn validate_peer(peer: &TrustedPeer) -> Result<(), String> {
    if peer.id != identity::fingerprint(&peer.certificate_der) {
        return Err("peer id does not match certificate fingerprint".into());
    }
    if peer.name.is_empty()
        || peer.name.chars().count() > 64
        || peer.name.chars().any(char::is_control)
    {
        return Err("invalid peer name".into());
    }
    peer.last_address
        .parse::<std::net::SocketAddr>()
        .map_err(|_| "invalid peer socket address".to_owned())?;
    if !peer.permissions.is_empty() {
        return Err("newly trusted peers must start with no permissions".into());
    }
    Ok(())
}

fn validate_name(name: &str) -> Result<(), String> {
    if name.trim().is_empty() || name.chars().count() > 64 || name.chars().any(char::is_control) {
        return Err("invalid device name".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        time::{SystemTime, UNIX_EPOCH},
    };

    fn db() -> std::path::PathBuf {
        std::env::temp_dir().join(format!(
            "crossdeck-store-{}-{}.db",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ))
    }
    fn peer(id: &str, secret: &str) -> TrustedPeer {
        let certificate_der = secret.as_bytes().to_vec();
        TrustedPeer {
            id: identity::fingerprint(&certificate_der),
            name: id.into(),
            certificate_der,
            last_address: "127.0.0.1:1234".into(),
            permissions: vec![],
        }
    }

    #[test]
    fn encrypted_rows_reject_wrong_key_and_tampering_and_revoke_persists() {
        let path = db();
        let store = TrustStore::open(&path, [7; 32]).unwrap();
        assert!(store.load_name().unwrap().is_none());
        store.save_name("Workstation").unwrap();
        assert_eq!(store.load_name().unwrap().as_deref(), Some("Workstation"));
        assert!(store.save_name(" \n").is_err());
        let identity = identity::generate().unwrap();
        store.save_identity(&identity).unwrap();
        assert!(store.load_identity().unwrap().as_ref() == Some(&identity));
        store.trust(&peer("a", "secret-unique-value")).unwrap();
        let mut privileged = peer("c", "third-secret");
        privileged.permissions.push("run_command".into());
        assert!(store.trust(&privileged).is_err());
        store
            .save(&format!("peer:{}", privileged.id), &privileged)
            .unwrap();
        assert!(store.peers().is_err());
        store.revoke(&privileged.id).unwrap();
        store.trust(&peer("b", "other-secret")).unwrap();
        drop(store);
        let bytes = fs::read(&path).unwrap();
        assert!(!String::from_utf8_lossy(&bytes).contains("secret-unique-value"));
        assert!(!String::from_utf8_lossy(&bytes).contains("Workstation"));
        let store = TrustStore::open(&path, [8; 32]).unwrap();
        assert!(store.peers().is_err());
        drop(store);
        let store = TrustStore::open(&path, [7; 32]).unwrap();
        assert_eq!(store.peers().unwrap().len(), 2);
        let db = Connection::open(&path).unwrap();
        db.execute(
            "UPDATE encrypted_records SET ciphertext = zeroblob(length(ciphertext)) WHERE id = ?1",
            [format!("peer:{}", peer("a", "secret-unique-value").id)],
        )
        .unwrap();
        drop(db);
        assert!(store.peers().is_err());
        store.revoke(&peer("a", "secret-unique-value").id).unwrap();
        drop(store);
        assert_eq!(
            TrustStore::open(&path, [7; 32])
                .unwrap()
                .peers()
                .unwrap()
                .len(),
            1
        );
        let _ = fs::remove_file(path);
    }
}
