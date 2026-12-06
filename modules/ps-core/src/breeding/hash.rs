//! A FxHash-style hasher for the solver's small integer keys.
//!
//! The pair loop does millions of lookups on keys like `(u16, u16)` and
//! `GroupKey`. SipHash (the `HashMap` default) is built to resist attackers
//! choosing keys, which nothing here can do, and it is a real share of that
//! loop's cost. This is the usual multiply-xor-rotate construction instead.

use std::hash::{BuildHasherDefault, Hasher};

/// Multiplier and rotation from FxHash: nothing up my sleeve, just a
/// well-tested pair that spreads consecutive integers well.
const SEED: u64 = 0x517c_c1b7_2722_0a95;

#[derive(Default, Clone, Copy)]
pub(super) struct FastHasher {
    hash: u64,
}

impl FastHasher {
    #[inline]
    fn add(&mut self, value: u64) {
        self.hash = (self.hash.rotate_left(5) ^ value).wrapping_mul(SEED);
    }
}

impl Hasher for FastHasher {
    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.add(byte as u64);
        }
    }
    #[inline]
    fn write_u8(&mut self, n: u8) {
        self.add(n as u64);
    }
    #[inline]
    fn write_u16(&mut self, n: u16) {
        self.add(n as u64);
    }
    #[inline]
    fn write_u32(&mut self, n: u32) {
        self.add(n as u64);
    }
    #[inline]
    fn write_u64(&mut self, n: u64) {
        self.add(n);
    }
    #[inline]
    fn write_usize(&mut self, n: usize) {
        self.add(n as u64);
    }
    #[inline]
    fn finish(&self) -> u64 {
        self.hash
    }
}

pub(super) type FastBuild = BuildHasherDefault<FastHasher>;

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use std::hash::Hash;

    #[test]
    fn equals_hash_equal_and_differing_keys_spread() {
        let mut map: HashMap<(u16, u16), u8, FastBuild> = HashMap::default();
        for a in 0..300u16 {
            for b in a..300u16 {
                map.insert((a, b), 1);
            }
        }
        assert_eq!(map.len(), 300 * 301 / 2);
        assert_eq!(map.get(&(7, 12)), Some(&1));

        // Derived `Hash` on fieldless enums goes through write_isize → write_usize.
        #[derive(Hash, PartialEq, Eq)]
        enum Flag {
            A,
            B = 9,
        }
        let mut flags: HashMap<Flag, u8, FastBuild> = HashMap::default();
        flags.insert(Flag::A, 1);
        flags.insert(Flag::B, 2);
        assert_eq!(flags.get(&Flag::B), Some(&2));
        assert_ne!(
            {
                let mut h = FastHasher::default();
                Flag::A.hash(&mut h);
                h.finish()
            },
            {
                let mut h = FastHasher::default();
                Flag::B.hash(&mut h);
                h.finish()
            }
        );
    }
}
