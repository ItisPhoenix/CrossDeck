use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, Instant},
};

const DEFAULT_CAPACITY: usize = 2048;
const DEFAULT_LOCAL_WRITE_TTL: Duration = Duration::from_millis(3500);

#[derive(Debug)]
pub struct EchoDetector {
    capacity: usize,
    hashes: HashMap<[u8; 32], Instant>,
    hash_order: VecDeque<[u8; 32]>,
    ids: HashMap<String, Instant>,
    id_order: VecDeque<String>,
    last_local_write: Option<([u8; 32], Instant)>,
}

impl Default for EchoDetector {
    fn default() -> Self {
        Self::new(DEFAULT_CAPACITY)
    }
}

impl EchoDetector {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            hashes: HashMap::with_capacity(capacity),
            hash_order: VecDeque::with_capacity(capacity),
            ids: HashMap::with_capacity(capacity),
            id_order: VecDeque::with_capacity(capacity),
            last_local_write: None,
        }
    }

    pub fn is_duplicate_or_echo(&self, id: &str, hash: &[u8; 32]) -> bool {
        if self.ids.contains_key(id) || self.hashes.contains_key(hash) {
            return true;
        }
        self.is_recent_local_write(hash)
    }

    pub fn record_seen(&mut self, id: &str, hash: &[u8; 32]) {
        let now = Instant::now();

        if self.hashes.insert(*hash, now).is_none() {
            self.hash_order.push_back(*hash);
            while self.hash_order.len() > self.capacity {
                if let Some(oldest) = self.hash_order.pop_front() {
                    self.hashes.remove(&oldest);
                }
            }
        }

        if self.ids.insert(id.to_string(), now).is_none() {
            self.id_order.push_back(id.to_string());
            while self.id_order.len() > self.capacity {
                if let Some(oldest) = self.id_order.pop_front() {
                    self.ids.remove(&oldest);
                }
            }
        }
    }

    pub fn mark_local_write(&mut self, hash: [u8; 32]) {
        self.last_local_write = Some((hash, Instant::now()));
        self.record_seen("", &hash);
    }

    pub fn is_recent_local_write(&self, hash: &[u8; 32]) -> bool {
        self.last_local_write
            .as_ref()
            .is_some_and(|(local_hash, when)| {
                local_hash == hash && when.elapsed() < DEFAULT_LOCAL_WRITE_TTL
            })
    }

    pub fn clear(&mut self) {
        self.hashes.clear();
        self.hash_order.clear();
        self.ids.clear();
        self.id_order.clear();
        self.last_local_write = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_seen_hash_and_id() {
        let mut detector = EchoDetector::new(10);
        let hash = [7u8; 32];
        assert!(!detector.is_duplicate_or_echo("id-1", &hash));

        detector.record_seen("id-1", &hash);
        assert!(detector.is_duplicate_or_echo("id-1", &hash));
        assert!(detector.is_duplicate_or_echo("id-other", &hash));
        assert!(detector.is_duplicate_or_echo("id-1", &[8u8; 32]));
    }

    #[test]
    fn local_write_suppression() {
        let mut detector = EchoDetector::new(10);
        let hash = [42u8; 32];
        detector.mark_local_write(hash);
        assert!(detector.is_recent_local_write(&hash));
        assert!(detector.is_duplicate_or_echo("incoming-id", &hash));
    }

    #[test]
    fn bounded_capacity_eviction() {
        let mut detector = EchoDetector::new(3);
        let h1 = [1u8; 32];
        let h2 = [2u8; 32];
        let h3 = [3u8; 32];
        let h4 = [4u8; 32];

        detector.record_seen("1", &h1);
        detector.record_seen("2", &h2);
        detector.record_seen("3", &h3);
        detector.record_seen("4", &h4);

        assert!(!detector.is_duplicate_or_echo("1", &h1));
        assert!(detector.is_duplicate_or_echo("4", &h4));
    }
}
