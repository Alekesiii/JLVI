//! Bounded per-thread lookup adapted from Bud-Open (LarpCity #1279,
//! 1b3a83d589b9) via ka1qux/clancy-larp 072268e50d1a. On by default since
//! JLVI 0.6.2; `LARP_TEXTURE_AT_CACHE=0` (or `off`, `false`, `no`) turns it off.
//!
//! Only [`super::PLACED_TEXTURES`] qualifies. Its first reference stays in
//! the append-only table for the run. We borrow that same identity, without
//! keeping a host texture, a view, an alias decision or a new reference.
//! If the table ever evicts entries this cache must be invalidated too.
//! (JLVI 0.6.2) JLVI's table does evict (`release_placed_now`, vodka PR #961,
//! `LARP_PLACED_TEXTURES_LET_GO`): each eviction moves [`EPOCH`] on
//! ([`invalidate`]), and a thread's entries of an older epoch are dropped
//! before its next lookup, so an evicted entry (a refused tombstone) is never
//! handed out again from here.

use std::cell::RefCell;
use std::sync::OnceLock;
#[cfg(not(test))]
use std::sync::atomic::{AtomicU64, Ordering};

use super::This;
use crate::host::FastMap;

fn requested(raw: Option<&str>) -> bool {
    crate::perf_flags::default_on(raw.map(std::ffi::OsStr::new))
}

/// Read once; its state is said in the log then (at the device's making,
/// `crate::perf_flags::say_maj_soir_larpcity`).
pub(super) fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let on = requested(std::env::var("LARP_TEXTURE_AT_CACHE").ok().as_deref());
        tracing::info!(on, "perf: placed texture lookups kept per thread (LarpCity #1279) (LARP_TEXTURE_AT_CACHE)");
        on
    })
}

type Entries = FastMap<(u64, [u32; 14]), This>;
const LIMIT: usize = 16_384;

/// Moved on by every eviction of the table ([`invalidate`]).
#[cfg(not(test))]
static EPOCH: AtomicU64 = AtomicU64::new(0);

// The tests run in parallel: there the epoch is each thread's own, so that one
// test's eviction does not empty another's entries.
#[cfg(test)]
thread_local! {
    static TEST_EPOCH: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn epoch() -> u64 {
    #[cfg(not(test))]
    return EPOCH.load(Ordering::Acquire);
    #[cfg(test)]
    return TEST_EPOCH.with(std::cell::Cell::get);
}

/// The table let entries go: every thread's entries are dropped before its next
/// lookup.
pub(super) fn invalidate() {
    #[cfg(not(test))]
    EPOCH.fetch_add(1, Ordering::AcqRel);
    #[cfg(test)]
    TEST_EPOCH.with(|e| e.set(e.get() + 1));
}

thread_local! {
    static LOCAL: RefCell<(u64, Entries)> = RefCell::new((0, Entries::default()));
}

pub(super) fn lookup(
    address: u64,
    key: &[u32; 14],
    table: impl FnOnce(u64, &[u32; 14]) -> Option<This>,
) -> Option<This> {
    let epoch = epoch();
    // If thread-local storage is being torn down, use the shared table alone.
    if let Ok(Some(found)) = LOCAL.try_with(|map| {
        let mut map = map.borrow_mut();
        if map.0 != epoch {
            map.1.clear();
            map.0 = epoch;
        }
        map.1.get(&(address, *key)).copied()
    }) {
        return Some(found);
    }
    // Drop the borrow before going through the driver and creation callbacks.
    // Publish only once all initialization under the table lock has finished.
    let found = table(address, key)?;
    // Not kept if the table let entries go meanwhile (it may be this one).
    if !found.is_null() && self::epoch() == epoch {
        let _ = LOCAL.try_with(|map| {
            let mut map = map.borrow_mut();
            if map.0 != epoch {
                return;
            }
            if map.1.len() >= LIMIT {
                map.1.clear();
            }
            map.1.insert((address, *key), found);
        });
    }
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resource::placed_desc_key;

    #[test]
    fn an_eviction_drops_the_threads_entries() {
        // (JLVI 0.6.2) After `invalidate`, a lookup asks the table again.
        let key = [7u32; 14];
        let first = 0x1000 as This;
        assert_eq!(lookup(0x5000, &key, |_, _| Some(first)), Some(first));
        assert_eq!(lookup(0x5000, &key, |_, _| panic!("kept")), Some(first));
        invalidate();
        let fresh = 0x2000 as This;
        assert_eq!(lookup(0x5000, &key, |_, _| Some(fresh)), Some(fresh));
        assert_eq!(lookup(0x5000, &key, |_, _| panic!("kept")), Some(fresh));
    }

    #[test]
    fn on_unless_turned_off() {
        // (JLVI 0.6.2) On by default; `0`, `off`, `false` or `no` turns it off.
        for off in [Some("off"), Some(" 0 "), Some("false"), Some("NO")] {
            assert!(!requested(off), "{off:?}");
        }
        for on in [None, Some(""), Some(" 1 "), Some("ON"), Some("True"), Some("typo")] {
            assert!(requested(on), "{on:?}");
        }
    }

    #[test]
    fn canonical_hits_retry_failures_and_distinguish_address_and_description() {
        // Use a fresh TLS lifetime for synthetic identities that must never
        // escape into another test. No pointer in these tests is dereferenced.
        std::thread::spawn(|| {
            let first: This = std::ptr::without_provenance(0x1000);
            let other: This = std::ptr::without_provenance(0x2000);
            let mut desc = [3; 14];
            let key = placed_desc_key(&desc);
            assert_eq!(lookup(7, &key, |_, _| None), None);
            assert_eq!(
                lookup(7, &key, |_, _| Some(std::ptr::null())),
                Some(std::ptr::null())
            );
            assert_eq!(lookup(7, &key, |_, _| Some(first)), Some(first));
            desc[1] = 8;
            desc[13] = 9;
            assert_eq!(
                lookup(7, &placed_desc_key(&desc), |_, _| unreachable!()),
                Some(first)
            );
            assert_eq!(lookup(8, &key, |_, _| Some(other)), Some(other));
            desc[2] += 1;
            assert_eq!(
                lookup(7, &placed_desc_key(&desc), |_, _| Some(other)),
                Some(other)
            );
        })
        .join()
        .unwrap();
    }

    #[test]
    fn misses_allow_nested_lookup_and_remain_bounded() {
        std::thread::spawn(|| {
            let key = [0; 14];
            let id: This = std::ptr::without_provenance(0x1000);
            let nested = lookup(1, &key, |_, _| lookup(2, &key, |_, _| Some(id)));
            assert_eq!(nested, Some(id));
            for addr in 3..=LIMIT as u64 {
                assert_eq!(lookup(addr, &key, |_, _| Some(id)), Some(id));
            }
            LOCAL.with(|map| assert_eq!(map.borrow().1.len(), LIMIT));
            assert_eq!(lookup(0, &key, |_, _| Some(id)), Some(id));
            LOCAL.with(|map| assert_eq!(map.borrow().1.len(), 1));
            assert_eq!(lookup(1, &key, |_, _| None), None);
        })
        .join()
        .unwrap();
    }
}
