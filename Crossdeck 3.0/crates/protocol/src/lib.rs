//! M0 echo probe only. This is not the production device protocol.
pub const MAGIC: [u8; 4] = *b"CDK0";
pub const VERSION: u16 = 0;
pub const FRAME_LEN: usize = 14;

pub fn encode_probe(sequence: u64) -> [u8; FRAME_LEN] {
    let mut bytes = [0; FRAME_LEN];
    bytes[..4].copy_from_slice(&MAGIC);
    bytes[4..6].copy_from_slice(&VERSION.to_be_bytes());
    bytes[6..].copy_from_slice(&sequence.to_be_bytes());
    bytes
}

pub fn decode_probe(bytes: &[u8]) -> Result<u64, &'static str> {
    if bytes.len() != FRAME_LEN {
        return Err("invalid probe length");
    }
    if bytes[..4] != MAGIC || bytes[4..6] != VERSION.to_be_bytes() {
        return Err("unsupported probe format");
    }
    Ok(u64::from_be_bytes(
        bytes[6..].try_into().map_err(|_| "invalid sequence")?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_extremes() {
        for sequence in [0, 1, u64::MAX] {
            assert_eq!(decode_probe(&encode_probe(sequence)), Ok(sequence));
        }
    }

    #[test]
    fn rejects_malformed_and_future_frames() {
        for size in [0, 1, FRAME_LEN - 1, FRAME_LEN + 1] {
            assert!(decode_probe(&vec![0; size]).is_err());
        }
        for position in 0..6 {
            let mut bytes = encode_probe(1);
            bytes[position] ^= 1;
            assert!(decode_probe(&bytes).is_err());
        }
    }
}
