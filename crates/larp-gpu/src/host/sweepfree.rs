use std::cell::RefCell;
use std::collections::VecDeque;
use std::sync::atomic::{
    AtomicBool,
    Ordering::{Acquire, Release},
};
use std::sync::{Arc, Mutex, OnceLock};

use super::Retired;

pub(super) fn enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED
        .get_or_init(|| !std::env::var("LARP_SWEEP").is_ok_and(|v| matches!(v.trim(), "0" | "off")))
}

fn lag() -> u64 {
    static LAG: OnceLock<u64> = OnceLock::new();
    *LAG.get_or_init(|| {
        std::env::var("LARP_BURY_LAG")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(64)
    })
}

thread_local! {
    static SWEEP_RETIRED: RefCell<Option<Vec<Retired>>> = const { RefCell::new(None) };
}

struct Deferred {
    /// Wait for this submission, including its copy-back, to finish.
    tag: u64,
    objects: Vec<Retired>,
}
static PENDING: Mutex<VecDeque<Deferred>> = Mutex::new(VecDeque::new());
static HAS_PENDING: AtomicBool = AtomicBool::new(false);

/// Capture retirements from this thread's sweep before the normal
/// retirement path can drop them or hand them to the reaper.
pub(super) fn capture<T: 'static>(object: T) -> Option<T> {
    let mut object = Some(object);
    let _ = SWEEP_RETIRED.try_with(|retired| {
        if let Some(retired) = retired.borrow_mut().as_mut() {
            retired.push(Retired(Box::new(
                object.take().expect("the object being retired"),
            )));
        }
    });
    object
}

impl super::Host {
    /// All the sweep's shadows wait for the same tag. Keep their existing
    /// vector as one captured object. Like individual shadows, it drops at
    /// burial and never enters the raw D3D12 resource reaper.
    pub(crate) fn retire_idle_shadows(shadows: Vec<Arc<crate::shadow::Shadow>>) {
        retire_idle_batch(shadows, super::retire);
    }
}

fn retire_idle_batch<T: Send + Sync + 'static>(shadows: Vec<Arc<T>>, retire: impl FnMut(Arc<T>)) {
    // Outside a captured sweep, preserve each object's normal fence check,
    // retirement count and target-view invalidation.
    if let Some(shadows) = capture(shadows) {
        shadows.into_iter().for_each(retire);
    }
}

/// Runs under the submission lock. The sweep's own idle and reference
/// checks still apply. After unlinking the objects, keep them alive behind
/// the current flights and the extra submission lag.
pub(super) fn sweep() {
    deferred(super::sweep);
}

/// Runs `sweep`, keeping what it retires on this thread alive behind the
/// current flights and the extra submission lag ([`bury`]).
fn deferred(sweep: impl FnOnce()) {
    SWEEP_RETIRED.with(|retired| *retired.borrow_mut() = Some(Vec::new()));
    sweep();
    let objects =
        SWEEP_RETIRED.with(|retired| retired.borrow_mut().take().expect("the sweep's objects"));
    if objects.is_empty() {
        return;
    }
    // (Outside the submission lock a tag may land behind a greater one:
    // `bury` then frees it later, never sooner.)
    let tag = super::started().saturating_add(lag());
    let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
    pending.push_back(Deferred { tag, objects });
    HAS_PENDING.store(true, Release);
}

/// The staged descriptor sweep (`crate::descriptor::stage::sweep`, a
/// quarter of each table at a time), run by a thread that submits before it
/// takes the submission lock: one thread at a time, a thread that finds
/// another sweeping goes on without waiting. What it retires is held back
/// as [`sweep`] holds back its own (unless `LARP_SWEEP=0`); the views it
/// lets go wait for every live list that may name them (`stage`'s order of
/// lists), so no settle is needed for it. (JLVI : porté de larpcity
/// e33e369 / MiniXS 81345dc, #3986, as MiniXS's
/// `sweep_staged_outside_lock`.)
pub(super) fn sweep_staged() {
    static SWEEPING: AtomicBool = AtomicBool::new(false);
    let Some(_guard) = try_enter_sweep(&SWEEPING) else { return };
    if enabled() {
        deferred(crate::descriptor::stage::sweep);
    } else {
        crate::descriptor::stage::sweep();
    }
}

/// `flag` taken for a sweep, or none if another holds it (no waiting).
fn try_enter_sweep(flag: &AtomicBool) -> Option<SweepGuard<'_>> {
    if flag.swap(true, Acquire) { None } else { Some(SweepGuard(flag)) }
}

/// Gives back the flag of [`try_enter_sweep`], also on unwinding.
struct SweepGuard<'a>(&'a AtomicBool);

impl Drop for SweepGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Release);
    }
}

/// Take fence-complete batches under the lock and release them outside it.
pub(super) fn bury(finished: u64) {
    if !HAS_PENDING.load(Acquire) {
        return;
    }
    let due = {
        let mut pending = PENDING.lock().unwrap_or_else(|e| e.into_inner());
        let count = pending
            .iter()
            .take_while(|batch| batch.tag <= finished)
            .count();
        let due: Vec<_> = pending.drain(..count).collect();
        HAS_PENDING.store(!pending.is_empty(), Release);
        due
    };
    super::drop_retired(due.into_iter().flat_map(|batch| batch.objects));
}

#[cfg(test)]
mod tests {
    use super::*;

    // (JLVI : porté de larpcity e33e369 / MiniXS 81345dc, #3986.)
    #[test]
    fn sweep_guard_rejects_concurrent_reentry_and_unwinds_cleanly() {
        let flag = AtomicBool::new(false);
        {
            let first = try_enter_sweep(&flag);
            assert!(first.is_some());
            assert!(flag.load(Acquire));
            // Concurrent second sweep skips non-blocking rather than stalling.
            assert!(try_enter_sweep(&flag).is_none());
        }
        assert!(!flag.load(Acquire));

        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let _guard = try_enter_sweep(&flag).expect("flag should be free");
            panic!("simulated panic in sweep");
        }));
        assert!(panicked.is_err());
        assert!(!flag.load(Acquire));
        assert!(try_enter_sweep(&flag).is_some());
    }
}

#[cfg(test)]
mod idle_sweep_tests {
    use super::*;

    #[test]
    fn one_capture_keeps_every_window_alive_until_burial() {
        let windows = vec![Arc::new(1), Arc::new(2)];
        let weak: Vec<_> = windows.iter().map(Arc::downgrade).collect();
        SWEEP_RETIRED.with(|slot| {
            assert!(slot.replace(Some(Vec::new())).is_none());
            retire_idle_batch(windows, |_| panic!("bypassed sweep capture"));
            let captured = slot.take().unwrap();
            assert_eq!(captured.len(), 1);
            assert!(weak.iter().all(|w| w.strong_count() == 1));
            drop(captured);
            assert!(weak.iter().all(|w| w.strong_count() == 0));
        });
    }

    #[test]
    fn uncaptured_sweep_retires_each_window_normally() {
        let mut retired = Vec::new();
        retire_idle_batch(vec![Arc::new(1), Arc::new(2)], |window| retired.push(*window));
        assert_eq!(retired, [1, 2]);
    }
}
