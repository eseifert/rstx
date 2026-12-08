// SPDX-FileCopyrightText: 2026 Erich Seifert <dev@erichseifert.de>
// SPDX-License-Identifier: MIT OR Apache-2.0

//! Hash maps whose hashes attackers cannot predict.
//!
//! The parser keys hash maps with names from the document (targets,
//! references, substitutions, ids). If hashes were predictable, a document
//! could be crafted with names that collide, which makes the maps slow
//! (hash flooding). `std`'s `RandomState` seeds its hashes from the
//! operating system, but on `wasm32-unknown-unknown`, which has no source
//! of randomness, its seeds are the same in every run. There, rstx's
//! [`RandomState`] uses keyed `SipHash` with a seed the host sets with
//! [`set_hash_seed`] (the JavaScript package does so from
//! `crypto.getRandomValues`); on every other target it is `std`'s.
//!
//! rstx's crates use [`HashMap`] and [`HashSet`] from here instead of
//! `std`'s (clippy's `disallowed-types` enforces it).

#[allow(clippy::disallowed_types)]
mod aliases {
    /// A hash map with rstx's [`super::RandomState`].
    pub type HashMap<K, V> = std::collections::HashMap<K, V, super::RandomState>;
    /// A hash set with rstx's [`super::RandomState`].
    pub type HashSet<T> = std::collections::HashSet<T, super::RandomState>;
}

pub use aliases::{HashMap, HashSet};

/// The hashers' seeds of rstx's hash maps: `std`'s `RandomState`, except
/// on `wasm32-unknown-unknown` (see the [module](self)).
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
pub type RandomState = std::hash::RandomState;

/// The hashers' seeds of rstx's hash maps: `std`'s `RandomState`, except
/// on `wasm32-unknown-unknown` (see the [module](self)).
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub type RandomState = seeded::RandomState;

/// Seeds the hashes of the hash maps of documents parsed afterwards, on
/// targets without a source of randomness (`wasm32-unknown-unknown`); on
/// others, where the seeds are random anyway, it does nothing. The host
/// passes random bytes, once, before it parses untrusted input.
pub fn set_hash_seed(seed: [u8; 16]) {
    #[cfg(all(target_family = "wasm", target_os = "unknown"))]
    seeded::set_seed(seed);
    #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
    let _ = seed;
}

/// Keyed `SipHash` with a seed set at run time.
#[cfg(any(test, all(target_family = "wasm", target_os = "unknown")))]
mod seeded {
    use std::hash::BuildHasher;
    use std::sync::atomic::{AtomicU64, Ordering};

    static K0: AtomicU64 = AtomicU64::new(0);
    static K1: AtomicU64 = AtomicU64::new(0);
    /// Makes the keys of each map different, as `std`'s do.
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    pub(super) fn set_seed(seed: [u8; 16]) {
        let k0 = seed
            .first_chunk::<8>()
            .map_or(0, |b| u64::from_le_bytes(*b));
        let k1 = seed.last_chunk::<8>().map_or(0, |b| u64::from_le_bytes(*b));
        K0.store(k0, Ordering::Relaxed);
        K1.store(k1, Ordering::Relaxed);
    }

    /// The keys of one map's hashers.
    // Public as `super::RandomState` on wasm32-unknown-unknown only.
    #[allow(unreachable_pub)]
    #[derive(Debug, Clone)]
    pub struct RandomState {
        k0: u64,
        k1: u64,
    }

    impl Default for RandomState {
        fn default() -> Self {
            let count = COUNTER.fetch_add(1, Ordering::Relaxed);
            RandomState {
                k0: K0.load(Ordering::Relaxed).wrapping_add(count),
                k1: K1.load(Ordering::Relaxed),
            }
        }
    }

    impl BuildHasher for RandomState {
        // `std`'s only keyed SipHash: deprecated as a hasher to name, but
        // stable and SipHash-2-4, which is as strong as `std`'s default.
        #[allow(deprecated)]
        type Hasher = std::hash::SipHasher;

        #[allow(deprecated)]
        fn build_hasher(&self) -> Self::Hasher {
            std::hash::SipHasher::new_with_keys(self.k0, self.k1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::seeded;
    use std::hash::BuildHasher;

    #[test]
    fn seeds_change_hashes() {
        // Tests run in parallel and share the seed, so all of this is one
        // test.
        seeded::set_seed([1; 16]);
        let a = seeded::RandomState::default();
        let a2 = a.clone();
        assert_eq!(a.hash_one("name"), a2.hash_one("name"));
        let b = seeded::RandomState::default();
        assert_ne!(
            a.hash_one("name"),
            b.hash_one("name"),
            "each map has its own keys"
        );
        seeded::set_seed([2; 16]);
        let c = seeded::RandomState::default();
        assert_ne!(b.hash_one("name"), c.hash_one("name"));

        let mut map = super::aliases::HashMap::<&str, u32>::default();
        map.insert("x", 1);
        assert_eq!(map.get("x"), Some(&1));
    }
}
