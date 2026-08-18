//! Seed handling and the deterministic PRNG for environment generation.
//!
//! Keres does not depend on a `rand` crate. Generation uses:
//!
//! - `fnv1a64` — a stable 64-bit FNV-1a hash of the seed string, so a seed
//!   always maps to the same PRNG state across platforms and releases.
//! - `SplitMix64` — a well-known deterministic PRNG seeded from that hash.
//!
//! Determinism is a hard requirement: regeneration of the same profile must
//! reproduce the same environment, and the environment must not depend on the
//! host's clock, entropy, or process id.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// 64-bit FNV-1a hash of `bytes`. Stable across platforms and releases.
pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Deterministic 64-bit PRNG (SplitMix64). Never call `next` with a `state`
/// value of zero without mixing in a non-zero seed first.
pub struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    /// Creates a PRNG whose first output is derived from `seed_bytes`.
    pub fn from_seed(seed_bytes: &[u8]) -> Self {
        Self {
            state: fnv1a64(seed_bytes),
        }
    }

    pub fn next(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// Uniform value in `0..bound` (biased only by `2^64 % bound`, which is
    /// negligible for the bounded ranges used by the generator).
    pub fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len() as u64) as usize]
    }
}

/// Generates a non-cryptographic seed string. Enough entropy for identity
/// separation; the seed itself is not a secret. Mixes a nanosecond timestamp,
/// the process id, and a per-process counter to reduce collision odds across
/// parallel creates.
pub fn generate_seed() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let counter = COUNTER.fetch_add(1, Ordering::Relaxed);
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id() as u64;
    let mut bytes = Vec::with_capacity(24);
    bytes.extend_from_slice(&nanos.to_le_bytes());
    bytes.extend_from_slice(&pid.to_le_bytes());
    bytes.extend_from_slice(&counter.to_le_bytes());
    let mixed = fnv1a64(&bytes);
    format!("{mixed:016x}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv1a64_is_stable() {
        assert_eq!(fnv1a64(b"profile_1"), fnv1a64(b"profile_1"));
        assert_ne!(fnv1a64(b"profile_1"), fnv1a64(b"profile_2"));
    }

    #[test]
    fn splitmix64_reproduces_sequence_for_same_seed() {
        let mut a = SplitMix64::from_seed(b"seed");
        let mut b = SplitMix64::from_seed(b"seed");
        for _ in 0..100 {
            assert_eq!(a.next(), b.next());
        }
    }

    #[test]
    fn splitmix64_sequence_differs_for_different_seeds() {
        let mut a = SplitMix64::from_seed(b"one");
        let mut b = SplitMix64::from_seed(b"two");
        assert_ne!(a.next(), b.next());
    }

    #[test]
    fn below_never_exceeds_bound() {
        let mut rng = SplitMix64::from_seed(b"bound-test");
        for _ in 0..10_000 {
            assert!(rng.below(17) < 17);
        }
    }

    #[test]
    fn generated_seeds_are_hex_and_unique() {
        let a = generate_seed();
        let b = generate_seed();
        assert_ne!(a, b);
        assert_eq!(a.len(), 16);
        assert!(a.chars().all(|c| c.is_ascii_hexdigit()));
    }
}
