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

#[cfg(all(test, not(feature = "diagnostics")))]
thread_local! {
    /// Tests, on this thread: the checks made once for all of a list's
    /// fills at its close ([`SPAN_CHECK`]), and the fills done the per-fill
    /// way, each through `crate::host::copy_mapped` and its own checks
    /// ([`PER_FILL`]).
    static COUNTED: std::cell::Cell<[usize; 2]> = const { std::cell::Cell::new([0; 2]) };
}
#[cfg(all(test, not(feature = "diagnostics")))]
const SPAN_CHECK: usize = 0;
#[cfg(all(test, not(feature = "diagnostics")))]
const PER_FILL: usize = 1;

#[cfg(all(test, not(feature = "diagnostics")))]
fn counted(i: usize) {
    COUNTED.with(|c| {
        let mut n = c.get();
        n[i] += 1;
        c.set(n);
    });
}

/// A list's fills held for its close: (destination in its scratch memory,
/// source in title memory, bytes); with the check, the bytes each copied
/// and where they are kept.
#[derive(Default)]
pub(crate) struct AtClose {
    fills: Vec<(usize, usize, usize)>,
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
        {
            let started = std::time::Instant::now();
            for &(dst, src, len) in &self.fills {
                // Its source in place where views the runtime mapped show it
                // (`crate::safecopy::read`), as the step at submission reads it.
                let read = crate::safecopy::step();
                // With the check, the bytes are kept for [`Self::check`].
                let offset = self.kept.len();
                self.kept.resize(offset + len, 0);
                crate::host::copy_mapped(self.kept[offset..].as_mut_ptr(), src as *const u8, len, false);
                // SAFETY: `dst` is `len` bytes of the list's scratch memory,
                // which it holds until its reset; `kept` is ours.
                unsafe { std::ptr::copy_nonoverlapping(self.kept[offset..].as_ptr(), dst as *mut u8, len) };
                self.copied.push((src, len, offset));
                crate::safecopy::count_step(crate::host::StepFrom::FillTable, read.how(), len);
                drop(read);
                add(if closed { at::DONE_BYTES } else { at::LEFT_BYTES }, len as u64);
            }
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
        // The checks `crate::host::copy_mapped` makes for each fill (a
        // taken buffer met; a heap committed at its reservation; the mapping
        // held still, `crate::watch::title_memory_reading_now`, whose span
        // lock is taken again when it is given back, and views showing the
        // source, `crate::titleviews::shown`, under the views' lock), made
        // once over the span the sources lie in ([`source_bounds`]), as
        // larpcity #5409 does. Where they answer, each fill is copied in
        // place (`crate::safecopy::copy_known`) and only one whose read
        // faulted goes the per-fill way. A span they refuse (gaps included),
        // or one only the guards' rule would take, sends every fill the
        // per-fill way, as before.
        #[cfg(not(feature = "diagnostics"))]
        {
            let _ = closed;
            let fills = &self.fills;
            let mut failed: Vec<usize> = Vec::new();
            let mut in_place = || {
                for (i, &(dst, src, len)) in fills.iter().enumerate() {
                    if len > 0 && !crate::safecopy::copy_known(src as *const u8, dst as *mut u8, len) {
                        failed.push(i);
                    }
                }
            };
            let batched = match source_bounds(fills) {
                // Every fill empty: nothing to read.
                None => true,
                Some((at, span)) => {
                    #[cfg(test)]
                    counted(SPAN_CHECK);
                    if crate::regions::touches_taken(at, span) {
                        // Stale bytes there are counted per fill
                        // (`crate::regions::stale_read`).
                        false
                    } else if crate::regions::in_committed_heap(at, span) {
                        in_place();
                        true
                    } else if let Some(_held) = crate::watch::title_memory_reading_now(at, span) {
                        // Held over the copies, given back before any
                        // per-fill one below, which takes it again (not
                        // twice by one thread).
                        let shown = crate::titleviews::shown(at, span);
                        if shown {
                            in_place();
                        }
                        shown
                    } else {
                        false
                    }
                }
            };
            let per_fill = |&(dst, src, len): &(usize, usize, usize)| {
                #[cfg(test)]
                counted(PER_FILL);
                crate::host::copy_mapped(dst as *mut u8, src as *const u8, len, false);
            };
            if batched {
                failed.iter().map(|&i| &fills[i]).for_each(per_fill);
            } else {
                fills.iter().for_each(per_fill);
            }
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

/// The span of title memory the sources of `fills` (`(dst, src, len)`)
/// lie in: its start and length, from the first byte of the lowest to the
/// end of the highest, empty fills left out. None when every fill is
/// empty. The batched checks at the close look at it once for all the
/// fills: a span that touches what they refuse (gaps included) sends every
/// fill the per-fill way, as before.
#[cfg_attr(feature = "diagnostics", allow(dead_code))]
fn source_bounds(fills: &[(usize, usize, usize)]) -> Option<(usize, usize)> {
    let mut min_src = usize::MAX;
    let mut max_end = 0usize;
    for &(_, src, len) in fills {
        if len > 0 {
            min_src = min_src.min(src);
            max_end = max_end.max(src.saturating_add(len));
        }
    }
    (max_end > min_src).then(|| (min_src, max_end - min_src))
}

#[cfg(test)]
mod source_bounds_tests {
    use super::source_bounds;

    #[test]
    fn the_span_runs_from_the_lowest_source_to_the_highest_end() {
        assert_eq!(source_bounds(&[]), None);
        assert_eq!(source_bounds(&[(1, 0x5000, 0), (2, 0x9000, 0)]), None);
        assert_eq!(source_bounds(&[(1, 0x5000, 0x100)]), Some((0x5000, 0x100)));
        // Out of order, with a gap and an empty fill outside the others.
        assert_eq!(
            source_bounds(&[(1, 0x8000, 0x40), (2, 0x5000, 0x100), (3, 0x1000, 0), (4, 0x6000, 0x1000)]),
            Some((0x5000, 0x3040))
        );
        // A source at the top of memory does not wrap.
        assert_eq!(source_bounds(&[(1, usize::MAX - 4, 16)]), Some((usize::MAX - 4, 4)));
    }
}

/// The fills at a close against the same fills done the per-fill way, as
/// before (`crate::host::copy_mapped` each): the same bytes written in the
/// same places, and the sources checked once for all of them where a check
/// over their span answers. Release builds' way only: diagnostics builds
/// keep the per-fill way.
#[cfg(all(test, not(feature = "diagnostics")))]
mod tests {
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
    /// there, into a fresh destination: it, and the counts of
    /// [`COUNTED`] they made.
    fn at_close(src: usize, fills: &[(usize, usize, usize)]) -> (Vec<u8>, [usize; 2]) {
        let mut dst = vec![UNTOUCHED; SIZE];
        let mut held = AtClose::default();
        for &(d, s, len) in fills {
            held.fills.push((dst.as_mut_ptr() as usize + d, src + s, len));
        }
        COUNTED.with(|c| c.set([0; 2]));
        held.run(true);
        assert!(held.is_empty());
        (dst, COUNTED.with(|c| c.get()))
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
        let (dst, counts) = at_close(base, &FILLS);
        let before = per_fill(base, &FILLS);
        crate::titleviews::views_gone(base, SIZE);
        assert_eq!(dst, expected(&src, &FILLS));
        assert_eq!(dst, before);
        assert_eq!(counts, [1, 0], "one check for the list's fills, none per fill");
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
        let (dst, counts) = at_close(base, &FILLS);
        assert_eq!(dst, expected(src, &FILLS));
        assert_eq!(dst, per_fill(base, &FILLS));
        assert_eq!(counts, [1, 0], "one check for the list's fills, none per fill");
    }

    #[test]
    fn fills_from_memory_no_check_knows_go_the_per_fill_way() {
        let mut src = vec![0u8; SIZE].into_boxed_slice();
        pattern(src.as_mut_ptr());
        let base = src.as_ptr() as usize;
        let (dst, counts) = at_close(base, &FILLS);
        assert_eq!(dst, expected(&src, &FILLS));
        assert_eq!(dst, per_fill(base, &FILLS));
        assert_eq!(counts, [1, FILLS.len()], "the check said no: every fill the per-fill way");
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
        let (dst, counts) = at_close(base, &fills);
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
        assert_eq!(counts, [1, 1], "one check for the list's fills, the one that faulted alone per fill");
    }
}
