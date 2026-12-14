//! Fills of table constant views done at the list's close, on the thread
//! that records it, instead of by the submitting thread at submission.
//! A fill the close does not take stays a step of the submission.
//!
//! A table's constant view reads its bytes from the list's scratch memory,
//! filled from title memory (`draw.rs` `table_constants`). A fill whose
//! source lies in the transient pool, the one reservation labelled GPU
//! execute-read (`crate::regions::in_execute_read`), is done when the
//! title closes the list (`HostList::close`, at the title's Close or at a
//! cut): the GPU never writes that memory, so no title copy, shader or
//! flight changes it and no step of a submission orders against it; its
//! pages are reused only once the GPU passed the submission that released
//! them; the title's upload functions write a range before they bind it;
//! and what the title hands its callers to write is written by the
//! recording context before it closes the list (the premise; the check
//! below counts it).

#[cfg(feature = "diagnostics")]
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

/// Since the last report: fills done at a close and their bytes, their
/// microseconds summed over threads, the closes that did any; fills left
/// to the submission with the source outside the transient pool, and the
/// bytes of those left; fills held for a
/// close that the submission did (no close came); the check's fills
/// compared, different and their bytes that differ.
#[cfg(feature = "diagnostics")]
static COUNTS: [AtomicU64; 11] = [const { AtomicU64::new(0) }; 11];

#[cfg(feature = "diagnostics")]
mod at {
    pub(super) const DONE: usize = 0;
    pub(super) const DONE_BYTES: usize = 1;
    pub(super) const DONE_US: usize = 2;
    pub(super) const CLOSES: usize = 3;
    pub(super) const LEFT_ELSEWHERE: usize = 4;
    pub(super) const LEFT: usize = 5;
    pub(super) const LEFT_BYTES: usize = 6;
    pub(super) const UNCLOSED: usize = 7;
    pub(super) const COMPARED: usize = 8;
    pub(super) const DIFFERENT: usize = 9;
    pub(super) const DIFFERENT_BYTES: usize = 10;
}

#[cfg(feature = "diagnostics")]
fn add(i: usize, n: u64) {
    COUNTS[i].fetch_add(n, Relaxed);
}

type Fill = (usize, usize, usize);

// Adapted from SnakeD's larpcity/larp #5409 (07309a08, GPL-3.0-or-later).
// Only consecutive fills whose sources touch or overlap can share a check.
// The union stays a single interval, so no unrelated mapping is held across
// a gap. Keep recording order, including when scratch destinations overlap.
#[cfg(any(not(feature = "diagnostics"), test))]
fn copy_fills<G>(
    mut fills: &[Fill],
    mut readable: impl FnMut(usize, usize) -> Option<G>,
    mut direct: impl FnMut(Fill) -> bool,
    mut mapped: impl FnMut(Fill),
) {
    while let Some(&(_, mut start, len)) = fills.first() {
        let mut n = 1;
        let mut copied = 0;
        if len != 0 && let Some(mut end) = start.checked_add(len) {
            for &(_, src, bytes) in &fills[1..] {
                let Some(stop) = src.checked_add(bytes) else { break };
                if bytes == 0 || src > end || stop < start {
                    break;
                }
                start = start.min(src);
                end = end.max(stop);
                n += 1;
            }
            if n > 1 && let Some(_held) = readable(start, end - start) {
                while copied < n && direct(fills[copied]) {
                    copied += 1;
                }
            }
        }
        // The mapping guard is non-reentrant. Release it before retrying a
        // partial copy and the rest of its run through the usual path.
        for &fill in &fills[copied..n] {
            mapped(fill);
        }
        fills = &fills[n..];
    }
}

#[cfg(not(feature = "diagnostics"))]
enum Readable {
    Committed,
    Views { _held: crate::watch::Reading },
}

/// The two whole-range proofs used by safecopy::read. If neither succeeds,
/// leave the individual read-only checks and kernel fallback to copy_mapped.
#[cfg(not(feature = "diagnostics"))]
fn readable(start: usize, len: usize) -> Option<Readable> {
    if crate::regions::touches_taken(start, len) {
        return None;
    }
    if crate::regions::in_committed_heap(start, len) {
        return Some(Readable::Committed);
    }
    let held = crate::watch::title_memory_reading_now(start, len)?;
    crate::titleviews::shown(start, len).then_some(Readable::Views { _held: held })
}

/// A list's fills held for its close: (destination in its scratch memory,
/// source in title memory, bytes); with the check, the bytes each copied
/// and where they are kept.
#[derive(Default)]
pub(crate) struct AtClose {
    fills: Vec<Fill>,
    #[cfg(feature = "diagnostics")]
    kept: Vec<u8>,
    /// (source, bytes, offset in `kept`).
    #[cfg(feature = "diagnostics")]
    copied: Vec<(usize, usize, usize)>,
}

impl AtClose {
    /// Whether a fill of `len` bytes from `src` (made by `from`) is held for
    /// the close, then held; else it stays a step of the submission.
    pub(crate) fn hold(&mut self, dst: usize, src: usize, len: usize, from: crate::host::StepFrom) -> bool {
        if from != crate::host::StepFrom::FillTable {
            return false;
        }
        if !crate::regions::in_execute_read(src, len) {
            #[cfg(feature = "diagnostics")]
            {
                add(at::LEFT_ELSEWHERE, 1);
                add(at::LEFT, 1);
                add(at::LEFT_BYTES, len as u64);
            }
            return false;
        }
        self.fills.push((dst, src, len));
        true
    }

    /// The held fills, done now on this thread: at the list's close, or
    /// (`closed` false) by the submission for a list that came to it
    /// without one.
    pub(crate) fn run(&mut self, closed: bool) {
        if self.fills.is_empty() {
            return;
        }
        let _zone = larp_tracy::zone!("list: fills of table constant views at the close");
        // Diagnostics builds: each fill the per-fill way, its bytes kept for
        // the check.
        #[cfg(feature = "diagnostics")]
        let started = std::time::Instant::now();
        #[cfg(feature = "diagnostics")]
        for &(dst, src, len) in &self.fills {
            // Its source in place where views the runtime mapped show it
            // (`crate::safecopy::read`), as the step at submission reads it.
            let read = crate::safecopy::step();
            // With the check, the bytes are kept for [`Self::check`].
            {
                let offset = self.kept.len();
                self.kept.resize(offset + len, 0);
                crate::host::copy_mapped(self.kept[offset..].as_mut_ptr(), src as *const u8, len, false);
                // SAFETY: `dst` is `len` bytes of the list's scratch memory,
                // which it holds until its reset; `kept` is ours.
                unsafe { std::ptr::copy_nonoverlapping(self.kept[offset..].as_ptr(), dst as *mut u8, len) };
                self.copied.push((src, len, offset));
            }
            crate::safecopy::count_step(crate::host::StepFrom::FillTable, read.how(), len);
            drop(read);
            add(if closed { at::DONE_BYTES } else { at::LEFT_BYTES }, len as u64);
        }
        #[cfg(feature = "diagnostics")]
        {
            let n = self.fills.len() as u64;
            if closed {
                add(at::DONE, n);
                add(at::CLOSES, 1);
                add(at::DONE_US, started.elapsed().as_micros() as u64);
            } else {
                add(at::UNCLOSED, n);
                add(at::LEFT, n);
            }
        }
        // (larpcity #5409, SnakeD; JLVI 0.5 ported it as one check over the
        // span of all of a list's fills, vodka v0.7.1 as one per run of
        // touching sources, [`copy_fills`], which JLVI 0.6.1 keeps: no
        // mapping is held across a gap.) Where the checks of
        // `crate::host::copy_mapped` answer for a run ([`readable`]), each
        // fill of it is copied in place (`crate::safecopy::copy_known`);
        // the rest, and a fill whose read faulted, go the per-fill way.
        #[cfg(not(feature = "diagnostics"))]
        {
            let _ = closed;
            copy_fills(
                &self.fills,
                readable,
                |(dst, src, len)| crate::safecopy::copy_known(src as *const u8, dst as *mut u8, len),
                |(dst, src, len)| {
                    let _read = crate::safecopy::step();
                    crate::host::copy_mapped(dst as *mut u8, src as *const u8, len, false);
                },
            );
        }
        self.fills.clear();
    }

    /// Diagnostics builds, at the list's submission: each fill's bytes, kept
    /// at the close, against its source now, which the fill at submission
    /// would copy.
    #[cfg(feature = "diagnostics")]
    pub(crate) fn check(&mut self) {
        if self.copied.is_empty() {
            return;
        }
        static SAID: AtomicU64 = AtomicU64::new(0);
        let mut now: Vec<u8> = Vec::new();
        for &(src, len, offset) in &self.copied {
            now.clear();
            now.resize(len, 0);
            // Read as the fill at submission reads it.
            let read = crate::safecopy::step();
            crate::host::copy_mapped(now.as_mut_ptr(), src as *const u8, len, false);
            drop(read);
            add(at::COMPARED, 1);
            let then = &self.kept[offset..offset + len];
            if then != now.as_slice() {
                let differ = then.iter().zip(&now).filter(|(a, b)| a != b).count();
                let first = then.iter().zip(&now).position(|(a, b)| a != b).unwrap_or(0);
                add(at::DIFFERENT, 1);
                add(at::DIFFERENT_BYTES, differ as u64);
                if SAID.fetch_add(1, Relaxed) < 16 {
                    tracing::warn!(
                        "fills of table constant views: one filled at its list's close differs from its source at \
                         submission: {src:#x}+{len:#x}, {differ} bytes, the first at +{first:#x} ({}) (the first 16)",
                        crate::regions::describe(crate::regions::base_of(src))
                    );
                }
            }
        }
        self.kept.clear();
        self.copied.clear();
    }

    /// Whether no fill is held.
    pub(crate) fn is_empty(&self) -> bool {
        self.fills.is_empty()
    }

    /// At the list's reset.
    pub(crate) fn reuse(&mut self) {
        use crate::host::Reuse;
        self.fills.reuse();
        #[cfg(feature = "diagnostics")]
        {
            self.kept.reuse();
            self.copied.reuse();
        }
    }
}

/// Diagnostics: the report's line, per frame.
#[cfg(feature = "diagnostics")]
pub(crate) fn line(frames: f64) {
    let c: Vec<f64> = COUNTS.iter().map(|c| c.swap(0, Relaxed) as f64).collect();
    let f = |i: usize| c[i] / frames;
    if f(at::DONE) + f(at::LEFT) == 0.0 {
        return;
    }
    let check = format!(
        "; check: {:.0} compared with their source at submission, {:.1} different ({:.0} bytes)",
        f(at::COMPARED),
        f(at::DIFFERENT),
        f(at::DIFFERENT_BYTES)
    );
    tracing::debug!(
        "  fills of table constant views per frame: {:.0} done at their list's close ({:.2} MB, {:.2} ms summed over the \
         recording threads, at {:.0} closes); {:.0} left to the submission ({:.2} MB): {:.0} with the source \
         outside the transient pool, {:.0} held for a close that did not come{check}",
        f(at::DONE),
        f(at::DONE_BYTES) / 1e6,
        f(at::DONE_US) / 1e3,
        f(at::CLOSES),
        f(at::LEFT),
        f(at::LEFT_BYTES) / 1e6,
        f(at::LEFT_ELSEWHERE),
        f(at::UNCLOSED),
    );
}

/// The fills at a close against the same fills done the per-fill way, as
/// before (`crate::host::copy_mapped` each): the same bytes written in the
/// same places. Release builds' way only: diagnostics builds keep the
/// per-fill way. (JLVI's tests of its port of larpcity #5409; in JLVI 0.6.1
/// the batching is vodka v0.7.1's [`copy_fills`], whose own tests count the
/// checks: these keep the bytes, on real memory of each kind.)
#[cfg(all(test, not(feature = "diagnostics")))]
mod close_tests {
    use super::*;

    const SIZE: usize = 64 << 10;
    /// What the destination holds where no fill writes.
    const UNTOUCHED: u8 = 0xee;

    /// (offset in the destination, offset in the source, bytes): out of
    /// order, with gaps between the sources, an empty fill outside the
    /// others, from 16 bytes (not a multiple of 8, under the 64 of the wide
    /// copy) to 4 KiB, as the title's tables make them.
    const FILLS: [(usize, usize, usize); 6] = [
        (0x0000, 0x8000, 0x40),
        (0x0100, 0x5000, 0x100),
        (0x0300, 0x1000, 0),
        (0x0400, 0x6000, 0x1000),
        (0x1400, 0x5100, 0x13),
        (0x1500, 0x9ff0, 0x10),
    ];

    /// Writes `SIZE` bytes at `at`, each a function of its offset.
    fn pattern(at: *mut u8) {
        for i in 0..SIZE {
            // SAFETY: the callers' `SIZE` bytes of writable memory.
            unsafe { at.add(i).write((i * 7 + i / 251) as u8) };
        }
    }

    /// `fills` from the source at `src` held for a list's close and done
    /// there, into a fresh destination.
    fn at_close(src: usize, fills: &[(usize, usize, usize)]) -> Vec<u8> {
        let mut dst = vec![UNTOUCHED; SIZE];
        let mut held = AtClose::default();
        for &(d, s, len) in fills {
            held.fills.push((dst.as_mut_ptr() as usize + d, src + s, len));
        }
        held.run(true);
        assert!(held.is_empty());
        dst
    }

    /// The same fills each the per-fill way, as before.
    fn per_fill(src: usize, fills: &[(usize, usize, usize)]) -> Vec<u8> {
        let mut dst = vec![UNTOUCHED; SIZE];
        for &(d, s, len) in fills {
            crate::host::copy_mapped(dst.as_mut_ptr().wrapping_add(d), (src + s) as *const u8, len, false);
        }
        dst
    }

    /// What the fills write: each its source's bytes, nothing else.
    fn expected(src: &[u8], fills: &[(usize, usize, usize)]) -> Vec<u8> {
        let mut dst = vec![UNTOUCHED; SIZE];
        for &(d, s, len) in fills {
            dst[d..d + len].copy_from_slice(&src[s..s + len]);
        }
        dst
    }

    #[test]
    fn fills_from_views_the_runtime_mapped_are_checked_once() {
        let mut src = vec![0u8; SIZE].into_boxed_slice();
        pattern(src.as_mut_ptr());
        let base = src.as_ptr() as usize;
        // Its own section: no other view shows these bytes.
        crate::titleviews::title_memory_view(base, SIZE, base, 0);
        let dst = at_close(base, &FILLS);
        let before = per_fill(base, &FILLS);
        crate::titleviews::views_gone(base, SIZE);
        assert_eq!(dst, expected(&src, &FILLS));
        assert_eq!(dst, before);
    }

    #[test]
    fn fills_from_a_committed_heap_are_checked_once() {
        // Never freed: a heap committed at its reservation is one for the
        // run (`crate::regions::in_committed_heap`), so its addresses must
        // not come back to another test.
        let src: &'static mut [u8] = Box::leak(vec![0u8; SIZE].into_boxed_slice());
        pattern(src.as_mut_ptr());
        let base = src.as_ptr() as usize;
        // A coherent heap reserved and committed read-write.
        crate::regions::reserved(base, SIZE, 0x3000, 0x183, 0x2_2004, false);
        assert!(crate::regions::in_committed_heap(base, SIZE));
        let dst = at_close(base, &FILLS);
        assert_eq!(dst, expected(src, &FILLS));
        assert_eq!(dst, per_fill(base, &FILLS));
    }

    #[test]
    fn fills_from_memory_no_check_knows_go_the_per_fill_way() {
        let mut src = vec![0u8; SIZE].into_boxed_slice();
        pattern(src.as_mut_ptr());
        let base = src.as_ptr() as usize;
        let dst = at_close(base, &FILLS);
        assert_eq!(dst, expected(&src, &FILLS));
        assert_eq!(dst, per_fill(base, &FILLS));
    }

    #[test]
    fn a_fill_whose_read_faults_alone_goes_the_per_fill_way() {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree};
        // Two blocks reserved, only the first committed, and views said to
        // show both: the read in place of the second faults (the vectored
        // handler's backstop, `crate::safecopy::copy_known`).
        // SAFETY: plain reservations of our own.
        let base = unsafe { VirtualAlloc(std::ptr::null(), 2 * SIZE, MEM_RESERVE, PAGE_READWRITE) } as usize;
        assert_ne!(base, 0);
        // SAFETY: the first block of the reservation above.
        let first = unsafe { VirtualAlloc(base as *const _, SIZE, MEM_COMMIT, PAGE_READWRITE) } as usize;
        assert_eq!(first, base);
        pattern(base as *mut u8);
        crate::titleviews::title_memory_view(base, 2 * SIZE, base, 0);
        let fills: Vec<_> = FILLS.iter().copied().chain([(0x2000, SIZE + 0x100, 0x200)]).collect();
        let dst = at_close(base, &fills);
        let before = per_fill(base, &fills);
        crate::titleviews::views_gone(base, 2 * SIZE);
        // SAFETY: the committed block above, until it is released below.
        let mut want = expected(unsafe { std::slice::from_raw_parts(base as *const u8, SIZE) }, &FILLS);
        // SAFETY: the reservation above, nothing of it in use now.
        unsafe { VirtualFree(base as *mut _, 0, MEM_RELEASE) };
        // What cannot be read is zeros, as the per-fill way writes it.
        want[0x2000..0x2200].fill(0);
        assert_eq!(dst, want);
        assert_eq!(dst, before);
    }
}

#[cfg(test)]
mod tests {
    use super::copy_fills;
    use std::cell::{Cell, RefCell};

    #[test]
    fn batches_match_scalar_copies_even_after_a_partial_read_or_refused_span() {
        struct Held<'a>(&'a Cell<bool>);
        impl Drop for Held<'_> {
            fn drop(&mut self) {
                assert!(self.0.replace(false));
            }
        }

        // Touching sources in reverse order, an overlap, a gap and a single
        // fill. Overlapping destinations make out-of-order retries observable.
        let fills = [(0, 8, 4), (2, 4, 4), (4, 10, 6), (8, 20, 3), (10, 22, 4), (13, 37, 1)];
        let src: [u8; 40] = std::array::from_fn(|i| i as u8);
        let mut expected = [0; 16];
        for (dst, at, n) in fills {
            expected[dst..dst + n].copy_from_slice(&src[at..at + n]);
        }
        for allow in [true, false] {
            for fault in [None, Some(0), Some(2), Some(4), Some(8), Some(10)] {
                let mut checks = Vec::new();
                let held = Cell::new(false);
                let out = RefCell::new([0; 16]);
                let mut fallback = Vec::new();
                copy_fills(
                    &fills,
                    |start, len| {
                        checks.push((start, len));
                        allow.then(|| {
                            assert!(!held.replace(true));
                            Held(&held)
                        })
                    },
                    |(dst, at, n)| {
                        assert!(held.get());
                        let failed = fault == Some(dst);
                        let bytes = if failed { 1 } else { n };
                        out.borrow_mut()[dst..dst + bytes].copy_from_slice(&src[at..at + bytes]);
                        !failed
                    },
                    |(dst, at, n)| {
                        assert!(!held.get());
                        fallback.push(dst);
                        out.borrow_mut()[dst..dst + n].copy_from_slice(&src[at..at + n]);
                    },
                );
                assert_eq!(checks, [(4, 12), (20, 6)]);
                assert_eq!(out.into_inner(), expected);
                assert!(!held.get());
                if !allow {
                    assert_eq!(fallback, [0, 2, 4, 8, 10, 13]);
                } else if fault.is_none() {
                    assert_eq!(fallback, [13]);
                } else {
                    assert_eq!(fallback.first().copied(), fault);
                }
            }
        }
    }

    #[test]
    fn empty_and_overflowing_sources_never_enter_a_batch() {
        let fills = [
            (0, usize::MAX - 8, 4),
            (1, usize::MAX - 4, 8),
            (2, 0, 0),
            (3, usize::MAX - 4, 2),
            (4, usize::MAX - 2, 2),
        ];
        let mut checks = Vec::new();
        let mut direct = Vec::new();
        let mut mapped = Vec::new();
        copy_fills(
            &fills,
            |start, len| {
                checks.push((start, len));
                Some(())
            },
            |(dst, _, _)| {
                direct.push(dst);
                true
            },
            |(dst, _, _)| mapped.push(dst),
        );
        assert_eq!(checks, [(usize::MAX - 4, 4)]);
        assert_eq!(direct, [3, 4]);
        assert_eq!(mapped, [0, 1, 2]);
    }
}
