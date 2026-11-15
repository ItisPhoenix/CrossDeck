//! Dual BLAKE3 + SHA-256 streaming hasher for file integrity verification.
use sha2::Digest;
use std::fs::File;
use std::io::{BufReader, Read};
use std::path::Path;

#[derive(Clone)]
pub struct DualHasher {
    blake3: blake3::Hasher,
    sha256: sha2::Sha256,
}

impl Default for DualHasher {
    fn default() -> Self {
        Self::new()
    }
}

impl DualHasher {
    pub fn new() -> Self {
        Self {
            blake3: blake3::Hasher::new(),
            sha256: sha2::Sha256::new(),
        }
    }

    pub fn update(&mut self, bytes: &[u8]) {
        self.blake3.update(bytes);
        self.sha256.update(bytes);
    }

    /// Finalizes the hashers and returns `(sha256_hex, blake3_hex)`.
    pub fn finalize(self) -> (String, String) {
        let sha256_result = self.sha256.finalize();
        let sha256_hex = hex_encode(&sha256_result);
        let blake3_result = self.blake3.finalize();
        let blake3_hex = blake3_result.to_hex().to_string();
        (sha256_hex, blake3_hex)
    }
}

/// Computes raw 32-byte hashes for a single chunk: `(sha256, blake3)`.
pub fn compute_chunk_hashes(bytes: &[u8]) -> ([u8; 32], [u8; 32]) {
    let mut sha = sha2::Sha256::new();
    sha.update(bytes);
    let sha_out: [u8; 32] = sha.finalize().into();

    let blake_out = *blake3::hash(bytes).as_bytes();

    (sha_out, blake_out)
}

/// Hashes an entire file from disk in 1 MiB streaming buffers.
/// Returns `(file_size, sha256_hex, blake3_hex)`.
pub fn hash_file_path(path: &Path) -> Result<(u64, String, String), String> {
    let file = File::open(path).map_err(|e| format!("cannot open file for hashing: {}", e))?;
    let metadata = file
        .metadata()
        .map_err(|e| format!("cannot read metadata: {}", e))?;
    let total_size = metadata.len();

    let mut reader = BufReader::with_capacity(1024 * 1024, file);
    let mut hasher = DualHasher::new();
    let mut buffer = vec![0u8; 1024 * 1024];

    loop {
        let n = reader
            .read(&mut buffer)
            .map_err(|e| format!("read error while hashing: {}", e))?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }

    let (sha256, blake3) = hasher.finalize();
    Ok((total_size, sha256, blake3))
}

fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        use std::fmt::Write;
        let _ = write!(s, "{:02x}", b);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dual_hasher_matches_individual() {
        let data = b"crossdeck 3.0 file transfer dual hash test payload";
        let mut dual = DualHasher::new();
        dual.update(data);
        let (sha256, blake3) = dual.finalize();

        let mut expected_sha = sha2::Sha256::new();
        expected_sha.update(data);
        assert_eq!(sha256, hex_encode(&expected_sha.finalize()));

        let expected_blake3 = blake3::hash(data).to_hex().to_string();
        assert_eq!(blake3, expected_blake3);
    }

    #[test]
    fn chunk_hashes_match() {
        let chunk = b"chunk of 1mb or small test data";
        let (sha, blake) = compute_chunk_hashes(chunk);

        assert_eq!(sha, <[u8; 32]>::from(sha2::Sha256::digest(chunk)));
        assert_eq!(blake, *blake3::hash(chunk).as_bytes());
    }
}
