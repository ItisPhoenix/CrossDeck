use serde::{Deserialize, Serialize};
pub const MAX_FRAME: usize = 16 * 1024 * 1024;
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Serialize, Deserialize)]
pub enum Message {
    Hello {
        name: String,
        platform: String,
        trusted: bool,
        port: u16,
    },
    Approval {
        accepted: bool,
    },
    Heartbeat,
    Revoked,
    Ack,
    Clipboard {
        item: clipboard::ClipboardItem,
    },
    TransferOffer {
        manifest: transfer::TransferManifest,
    },
    TransferAccept {
        transfer_id: String,
        accepted: bool,
        reason: Option<String>,
        resume_offsets: Vec<(u32, u64)>,
    },
    TransferChunk {
        header: transfer::ChunkHeader,
        data: Vec<u8>,
    },
    TransferPause {
        transfer_id: String,
    },
    TransferResume {
        transfer_id: String,
        file_index: u32,
        offset: u64,
    },
    TransferCancel {
        transfer_id: String,
        reason: String,
    },
    TransferAck {
        transfer_id: String,
        file_index: u32,
        offset: u64,
    },
    TransferCompleted {
        transfer_id: String,
    },
}
pub fn encode(message: &Message) -> Result<Vec<u8>, String> {
    let mut result = vec![1];
    result.extend(postcard::to_allocvec(message).map_err(|e| e.to_string())?);
    if result.len() > MAX_FRAME {
        return Err("control frame too large".into());
    }
    Ok(result)
}
pub fn decode(bytes: &[u8]) -> Result<Message, String> {
    if bytes.first() != Some(&1) || bytes.len() > MAX_FRAME {
        return Err(format!(
            "unsupported control frame (len={}, first={:?})",
            bytes.len(),
            bytes.first()
        ));
    }
    let (message, remaining): (Message, &[u8]) =
        postcard::take_from_bytes(&bytes[1..]).map_err(|e| e.to_string())?;
    if !remaining.is_empty() {
        return Err("trailing control data".into());
    }
    if let Message::Hello {
        name,
        platform,
        port,
        ..
    } = &message
        && (!discovery::valid_name(name)
            || !matches!(platform.as_str(), "windows" | "android" | "test")
            || *port == 0)
    {
        return Err("invalid device description".into());
    }
    Ok(message)
}
pub async fn request(
    connection: &transport::Channel,
    message: &Message,
) -> Result<Message, String> {
    tokio::time::timeout(std::time::Duration::from_secs(15), async {
        decode(&connection.request(encode(message)?).await?)
    })
    .await
    .map_err(|_| "control request timed out".to_string())?
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn schema_reference_vectors_are_stable() {
        assert_eq!(
            encode(&Message::Hello {
                name: "PC".into(),
                platform: "windows".into(),
                trusted: false,
                port: 45455
            })
            .unwrap(),
            vec![
                1, 0, 2, 80, 67, 7, 119, 105, 110, 100, 111, 119, 115, 0, 143, 227, 2
            ]
        );
        assert_eq!(
            encode(&Message::Approval { accepted: true }).unwrap(),
            vec![1, 1, 1]
        );
        assert_eq!(encode(&Message::Heartbeat).unwrap(), vec![1, 2]);
        assert_eq!(encode(&Message::Revoked).unwrap(), vec![1, 3]);
        assert_eq!(encode(&Message::Ack).unwrap(), vec![1, 4]);
    }
    #[test]
    fn bounded_versioned_frames() {
        assert!(matches!(
            decode(&encode(&Message::Heartbeat).unwrap()),
            Ok(Message::Heartbeat)
        ));
        for bytes in [vec![], vec![2, 0], vec![1; MAX_FRAME + 1], vec![1, 2, 0]] {
            assert!(decode(&bytes).is_err());
        }
        assert!(
            decode(
                &encode(&Message::Hello {
                    name: "\n".into(),
                    platform: "test".into(),
                    trusted: false,
                    port: 45455
                })
                .unwrap()
            )
            .is_err()
        );
    }
}
