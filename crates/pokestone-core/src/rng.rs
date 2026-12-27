//! Deterministic, serializable pseudorandom number generator for `pokestone-core`.
//!
//! Wraps `rand_chacha::ChaCha8Rng` and tracks its seed and word offset so that
//! full `GameState` snapshots serialize and resume with bit-for-bit identical rolls.

use std::ops::Range;

use rand::RngCore;
use rand_chacha::rand_core::SeedableRng;
use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// Deterministic PRNG backed by `ChaCha8Rng`.
///
/// Identical seeds produce identical sequences across runs and platforms,
/// including after JSON serialization/deserialization mid-match.
#[derive(Debug, Clone)]
pub struct DeterministicRng {
    seed: u64,
    inner: ChaCha8Rng,
}

#[derive(Serialize, Deserialize)]
struct RngSnapshot {
    seed: u64,
    word_pos_lo: u64,
    word_pos_hi: u64,
}

impl DeterministicRng {
    /// Creates a new deterministic RNG initialized from a 64-bit seed.
    pub fn from_seed(seed: u64) -> Self {
        Self {
            seed,
            inner: ChaCha8Rng::seed_from_u64(seed),
        }
    }

    /// Returns the original 64-bit seed used to initialize this RNG.
    pub fn seed(&self) -> u64 {
        self.seed
    }

    /// Returns the current 128-bit word offset inside the ChaCha8 stream.
    pub fn word_pos(&self) -> u128 {
        self.inner.get_word_pos()
    }

    /// Returns the next deterministic `u32`.
    pub fn next_u32(&mut self) -> u32 {
        self.inner.next_u32()
    }

    /// Returns the next deterministic `u64`.
    pub fn next_u64(&mut self) -> u64 {
        self.inner.next_u64()
    }

    /// Returns a fair 50/50 boolean (e.g. for the opening coin flip).
    pub fn gen_bool(&mut self) -> bool {
        (self.next_u32() & 1) == 1
    }

    /// Returns a uniformly distributed `u32` in `range` using rejection sampling
    /// (platform-independent across 32-bit WASM and 64-bit native targets).
    ///
    /// # Panics
    /// Panics if `range.start >= range.end`.
    pub fn gen_range_u32(&mut self, range: Range<u32>) -> u32 {
        assert!(
            range.start < range.end,
            "cannot sample from empty range {:?}..{:?}",
            range.start,
            range.end
        );
        let span = range.end - range.start;
        if span == 1 {
            return range.start;
        }
        let zone = u32::MAX - (u32::MAX % span);
        loop {
            let v = self.next_u32();
            if v < zone {
                return range.start + (v % span);
            }
        }
    }

    /// Returns a uniformly distributed `usize` in `range`.
    ///
    /// # Panics
    /// Panics if `range.start >= range.end` or the span exceeds `u32::MAX`.
    pub fn gen_range_usize(&mut self, range: Range<usize>) -> usize {
        assert!(
            range.start < range.end,
            "cannot sample from empty range {:?}..{:?}",
            range.start,
            range.end
        );
        let span = range.end - range.start;
        let span_u32 = u32::try_from(span).expect("range span exceeds u32::MAX");
        range.start + (self.gen_range_u32(0..span_u32) as usize)
    }

    /// Returns a uniformly distributed `i32` in `range`.
    ///
    /// # Panics
    /// Panics if `range.start >= range.end`.
    pub fn gen_range_i32(&mut self, range: Range<i32>) -> i32 {
        assert!(
            range.start < range.end,
            "cannot sample from empty range {:?}..{:?}",
            range.start,
            range.end
        );
        let span = (range.end as i64 - range.start as i64) as u32;
        let offset = self.gen_range_u32(0..span) as i64;
        (range.start as i64 + offset) as i32
    }

    /// Deterministically shuffles `slice` in place using Fisher-Yates.
    pub fn shuffle<T>(&mut self, slice: &mut [T]) {
        let len = slice.len();
        if len <= 1 {
            return;
        }
        for i in (1..len).rev() {
            let j = self.gen_range_usize(0..(i + 1));
            slice.swap(i, j);
        }
    }

    /// Deterministically chooses a reference to one element of `slice`.
    pub fn choose<'a, T>(&mut self, slice: &'a [T]) -> Option<&'a T> {
        if slice.is_empty() {
            None
        } else {
            let idx = self.gen_range_usize(0..slice.len());
            slice.get(idx)
        }
    }
}

impl PartialEq for DeterministicRng {
    fn eq(&self, other: &Self) -> bool {
        self.seed == other.seed && self.inner.get_word_pos() == other.inner.get_word_pos()
    }
}

impl Eq for DeterministicRng {}

impl Serialize for DeterministicRng {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let pos = self.inner.get_word_pos();
        let snapshot = RngSnapshot {
            seed: self.seed,
            word_pos_lo: pos as u64,
            word_pos_hi: (pos >> 64) as u64,
        };
        snapshot.serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for DeterministicRng {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let snapshot = RngSnapshot::deserialize(deserializer)?;
        let mut inner = ChaCha8Rng::seed_from_u64(snapshot.seed);
        let pos = ((snapshot.word_pos_hi as u128) << 64) | (snapshot.word_pos_lo as u128);
        inner.set_word_pos(pos);
        Ok(Self {
            seed: snapshot.seed,
            inner,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_seeds_produce_identical_sequences() {
        let mut a = DeterministicRng::from_seed(42);
        let mut b = DeterministicRng::from_seed(42);

        for _ in 0..64 {
            assert_eq!(a.next_u64(), b.next_u64());
        }
        assert_eq!(a, b);
    }

    #[test]
    fn different_seeds_diverge() {
        let mut a = DeterministicRng::from_seed(1);
        let mut b = DeterministicRng::from_seed(2);
        let seq_a: Vec<u64> = (0..8).map(|_| a.next_u64()).collect();
        let seq_b: Vec<u64> = (0..8).map(|_| b.next_u64()).collect();
        assert_ne!(seq_a, seq_b);
    }

    #[test]
    fn deterministic_shuffle_is_reproducible() {
        let mut deck_a: Vec<u32> = (0..30).collect();
        let mut deck_b: Vec<u32> = (0..30).collect();

        let mut rng_a = DeterministicRng::from_seed(1337);
        let mut rng_b = DeterministicRng::from_seed(1337);

        rng_a.shuffle(&mut deck_a);
        rng_b.shuffle(&mut deck_b);

        assert_eq!(deck_a, deck_b);
        assert_ne!(deck_a, (0..30).collect::<Vec<u32>>());
    }

    #[test]
    fn range_helpers_stay_within_bounds() {
        let mut rng = DeterministicRng::from_seed(999);
        for _ in 0..200 {
            let u = rng.gen_range_u32(3..10);
            assert!((3..10).contains(&u));

            let s = rng.gen_range_usize(0..7);
            assert!(s < 7);

            let i = rng.gen_range_i32(-5..5);
            assert!((-5..5).contains(&i));
        }

        let items = ["pikachu", "charizard", "mewtwo"];
        for _ in 0..20 {
            let pick = rng.choose(&items).expect("non-empty slice");
            assert!(items.contains(pick));
        }
        let empty: [&str; 0] = [];
        assert_eq!(rng.choose(&empty), None);
    }

    #[test]
    fn serde_round_trip_preserves_mid_stream_replay() {
        let mut rng = DeterministicRng::from_seed(2026);
        for _ in 0..17 {
            let _ = rng.next_u32();
        }

        let json = serde_json::to_string(&rng).expect("serialize rng");
        let mut restored: DeterministicRng = serde_json::from_str(&json).expect("deserialize rng");

        assert_eq!(rng, restored);
        for _ in 0..32 {
            assert_eq!(rng.next_u64(), restored.next_u64());
        }
    }
}
