//! CrossDeck 3.0 File Transfer crate.
//!
//! Provides chunked streaming, dual BLAKE3 + SHA-256 integrity verification,
//! resumability after disconnects, folder hierarchy preservation, path traversal
//! prevention, priorities, and persistent SQLite transfer history.

pub mod engine;
pub mod hasher;
pub mod model;
pub mod security;
pub mod store;

pub use engine::TransferManager;
pub use hasher::{DualHasher, compute_chunk_hashes, hash_file_path};
pub use model::{
    ChunkHeader, DEFAULT_CHUNK_SIZE, FileEntry, MAX_CHUNK_SIZE, MIN_CHUNK_SIZE, SpeedTracker,
    TransferDirection, TransferManifest, TransferPriority, TransferProgress, TransferState,
};
pub use security::{resolve_safe_path, sanitize_relative_path, unique_destination_path};
pub use store::TransferStore;
