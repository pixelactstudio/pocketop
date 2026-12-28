use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// A map by PID or another number that the system gives out. The usual hasher of maps costs many times
/// as much, to be safe against keys that somebody chose to make it slow.
pub type ByNumber<K, V> = HashMap<K, V, BuildHasherDefault<NumberHasher>>;

#[derive(Default)]
pub struct NumberHasher(u64);

impl Hasher for NumberHasher {
    fn finish(&self) -> u64 {
        self.0 ^ self.0 >> 32
    }

    fn write(&mut self, bytes: &[u8]) {
        for byte in bytes {
            self.write_u64((*byte).into());
        }
    }

    fn write_u32(&mut self, number: u32) {
        self.write_u64(number.into());
    }

    fn write_u64(&mut self, number: u64) {
        self.0 = (self.0.rotate_left(32) ^ number).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_in_a_row_are_spread() {
        let mut map: ByNumber<(u32, u64), u32> = ByNumber::default();
        let mut buckets = [0; 256];
        for pid in 0..10_000 {
            map.insert((pid, 7), pid);
            let mut hasher = NumberHasher::default();
            hasher.write_u32(pid);
            buckets[(hasher.finish() % 256) as usize] += 1;
        }
        assert!((0..10_000).all(|pid| map[&(pid, 7)] == pid));
        assert!(buckets.iter().all(|count| (20..60).contains(count)));
    }
}
