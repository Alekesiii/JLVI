//! `monitorx` and `mwaitx` patched in place where they fault.
//! (JLVI : porté de larpcity 491a9eb2 = 11b82f72 + 3d84911a + a02c3003, #4581.)
//!
//! The title waits in spin loops of `monitorx` and `mwaitx`: on a host
//! without them (Intel), one illegal-instruction exception per turn of the
//! loop, emulated by [`super::emulate`] (about 30,000 a second in one
//! measured run). The first time a plain `monitorx` or `mwaitx` faults in a
//! code section of a title image, its three bytes are rewritten in place
//! ([`patch_wait`]), so that the loop then runs without exceptions.
//!
//! JLVI: the title's main wait, the fence wait at `+0x4fb_0ad0`, is already
//! detoured to `WaitOnAddress` (larpcity #4477, with #5602's timeout, in
//! `apps/larp/src/hooks.rs`). The two never replace the same bytes. The
//! detour displaces the function's first 16 bytes (pushes and the frame's
//! allocation, no wait) into a page of ours outside every image, which
//! [`patch_wait`] refuses as outside the title's code; the waits further in
//! the function run only on the detour's fallback (`LARP_OPT_FENCE_WAIT=0`,
//! or a call the detour does not take), and only this module patches them,
//! at their first fault (the unaligned `monitorx` at `+0x4fb_0bd7` with a
//! 16-byte compare-exchange). No startup patch of a wait site, as larpcity
//! #2289's of `+0x4fb_0bd7`, is carried: no site has two owners.
//!
//! The patch's bytes, its span and the table of sites touch no Windows
//! interface; the rest is compiled for Windows only.

use super::Op;
#[cfg(windows)]
use std::sync::atomic::AtomicBool;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
#[cfg(windows)]
use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
#[cfg(windows)]
use windows_sys::Win32::System::Memory::{PAGE_EXECUTE_READWRITE, VirtualProtect};
#[cfg(windows)]
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// The switch that turns the in-place patch of `monitorx` and `mwaitx` off,
/// so that each is emulated at every execution (for comparison).
#[cfg(windows)]
const PATCH_WAITS: &str = "LARP_PATCH_WAITS";
/// The plain encodings of `monitorx` and `mwaitx`, the only ones patched.
pub(super) const MONITORX: [u8; 3] = [0x0f, 0x01, 0xfa];
pub(super) const MWAITX: [u8; 3] = [0x0f, 0x01, 0xfb];
/// What a patched `monitorx` becomes: `nop dword [rax]`, which reads nothing.
pub(super) const MONITORX_PATCHED: [u8; 3] = [0x0f, 0x1f, 0x00];
/// What a patched `mwaitx` becomes: `pause`, `nop`.
pub(super) const MWAITX_PATCHED: [u8; 3] = [0xf3, 0x90, 0x90];
/// The wait sites remembered; once they are all taken, no more are patched.
const SITES: usize = 64;

/// What [`patch_wait`] writes over `op`: the instruction's bytes and theirs.
/// Only the plain 3-byte encodings are patched: the patch checks that the
/// site holds them ([`splice`]), so a prefixed one is left to be emulated.
///
/// `mwaitx` waits for a store to the range `monitorx` armed, for its
/// optional timer, or for any other event, and may also return at once for
/// no reason at all; code that uses it checks its condition again after it
/// returns, in a loop. So a `pause`, which returns at once and tells the
/// processor this is a spin-wait loop, keeps the loop's meaning: it only
/// spins instead of sleeping. `monitorx` only arms the range for `mwaitx`,
/// which no longer looks at it, so it becomes a no-op. Both are what the
/// emulation already did, without the exception.
fn wait_patch(op: Op) -> Option<([u8; 3], [u8; 3])> {
    match op {
        Op::Monitorx => Some((MONITORX, MONITORX_PATCHED)),
        Op::Mwaitx => Some((MWAITX, MWAITX_PATCHED)),
        _ => None,
    }
}

/// The naturally aligned span of 8 or 16 bytes that holds a patch, written
/// with one compare-exchange so that a thread running the code sees the old
/// bytes or the new, never a mix.
/// (JLVI, natif-instructions : réutilisé par `native`.)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Span {
    /// The span's address.
    pub(super) at: u64,
    /// 8 or 16.
    pub(super) width: usize,
    /// Where the patch starts in it.
    pub(super) offset: usize,
}

/// The span for `len` bytes at `at`: the aligned 8 bytes that hold them, or
/// else the aligned 16; None when they cross a 16-byte boundary (no one
/// compare-exchange covers them). An aligned 16-byte span never crosses a
/// page.
pub(super) fn span(at: u64, len: usize) -> Option<Span> {
    [8, 16].into_iter().find_map(|width| {
        let offset = (at % width as u64) as usize;
        (offset + len <= width).then_some(Span {
            at: at - offset as u64,
            width,
            offset,
        })
    })
}

/// What a span's bytes, `now` (little-endian, in the low `width` bytes),
/// say of the patch from `old` to `new` at `offset`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Splice {
    /// The old bytes are there: the span with the new ones in their place.
    Write(u128),
    /// The new bytes are already there.
    Done,
    /// Neither: the code is not what was decoded.
    Changed,
}

fn splice(now: u128, offset: usize, old: &[u8], new: &[u8]) -> Splice {
    let mut bytes = now.to_le_bytes();
    let Some(here) = bytes.get_mut(offset..offset + new.len()) else {
        return Splice::Changed;
    };
    if here == new {
        Splice::Done
    } else if here == old {
        here.copy_from_slice(new);
        Splice::Write(u128::from_le_bytes(bytes))
    } else {
        Splice::Changed
    }
}

/// The wait sites [`patch_wait`] has tried, each with whether it was
/// patched; a site is tried once. Lock-free: each slot holds a site's
/// address shifted left by one, its low bit set when it was patched, or 0.
struct Sites {
    slots: [AtomicU64; SITES],
}

impl Sites {
    const fn new() -> Sites {
        Sites {
            slots: [const { AtomicU64::new(0) }; SITES],
        }
    }

    /// Whether the site at `at` was patched; None when it was never tried.
    fn find(&self, at: u64) -> Option<bool> {
        self.slots
            .iter()
            .map(|s| s.load(Relaxed))
            .take_while(|&v| v != 0)
            .find(|v| v >> 1 == at)
            .map(|v| v & 1 == 1)
    }

    /// Remembers how the site at `at` went; false when every slot is taken.
    fn put(&self, at: u64, patched: bool) -> bool {
        let value = at << 1 | u64::from(patched);
        self.slots
            .iter()
            .any(|s| s.compare_exchange(0, value, Relaxed, Relaxed).is_ok())
    }

    /// Whether no slot is left.
    fn full(&self) -> bool {
        self.slots.last().is_some_and(|s| s.load(Relaxed) != 0)
    }
}

/// `monitorx` and `mwaitx` are patched where they fault ([`configure`]).
#[cfg(windows)]
static PATCHING: AtomicBool = AtomicBool::new(false);
/// The wait sites tried ([`patch_wait`]).
#[cfg(windows)]
static WAIT_SITES: Sites = Sites::new();
/// Wait sites patched, and left to be emulated (diagnostics).
#[cfg(windows)]
static SITES_PATCHED: AtomicU64 = AtomicU64::new(0);
#[cfg(windows)]
static SITES_REFUSED: AtomicU64 = AtomicU64::new(0);
/// Wait exceptions at a site never tried because every one of the [`SITES`]
/// was taken: each is emulated, as without the patch (diagnostics; the first
/// is logged as a warning, so that a partial patch shows).
#[cfg(windows)]
static SITES_FULL: AtomicU64 = AtomicU64::new(0);

/// Decides, once and before any title code runs, whether `monitorx` and
/// `mwaitx` are patched where they fault: when the host lacks them (on one
/// that has them they never fault) and [`PATCH_WAITS`] is not off.
/// (JLVI : porté de larpcity 11b82f72, #4581 ; `crate::crash::report_crashes`
/// l'appelle.)
#[cfg(windows)]
pub(crate) fn configure() {
    use std::arch::x86_64::__cpuid;
    // CPUID 8000_0001h ECX bit 29: MONITORX and MWAITX; the extended leaf is
    // read only when the processor says it has it.
    let has_monitorx =
        __cpuid(0x8000_0000).eax >= 0x8000_0001 && __cpuid(0x8000_0001).ecx & 1 << 29 != 0;
    if has_monitorx {
        return;
    }
    let on = std::env::var_os(PATCH_WAITS).is_none() || larp_core::switch::on(PATCH_WAITS);
    PATCHING.store(on, Relaxed);
    if on {
        tracing::info!(
            "console instructions: monitorx/mwaitx patched in place where they fault ({PATCH_WAITS}=0 emulates them each time)"
        );
    } else {
        tracing::info!(
            "console instructions: monitorx/mwaitx emulated each time ({PATCH_WAITS}=0)"
        );
    }
}

/// Whether waits are patched where they fault ([`configure`]): a thread
/// that faulted on a wait another thread then patched resumes on the patch
/// ([`Op::Patched`]).
#[cfg(windows)]
pub(super) fn patching() -> bool {
    PATCHING.load(Relaxed)
}

/// The wait sites patched, refused, and the wait exceptions taken at a site
/// once the table was full, for the log.
#[cfg(windows)]
pub(super) fn sites() -> (u64, u64, u64) {
    (
        SITES_PATCHED.load(Relaxed),
        SITES_REFUSED.load(Relaxed),
        SITES_FULL.load(Relaxed),
    )
}

/// Whether the instruction at `rip`, whose bytes did not decode, should be
/// run again rather than left to crash: bytes read while another thread
/// patched a wait there may be a mix of old and new; resumed at the same
/// address, the thread faults again on the old instruction or runs the new.
/// (JLVI : porté de larpcity 3d84911a, #4581.)
#[cfg(windows)]
pub(super) fn retries(rip: u64) -> bool {
    // Read after the bytes were. The site is remembered before `REPLACING`
    // clears, so a patch that finished after the bytes were read still shows.
    let replacing = super::REPLACING.load(std::sync::atomic::Ordering::Acquire);
    retry_undecoded(PATCHING.load(Relaxed), replacing, WAIT_SITES.find(rip))
}

/// Whether an instruction that did not decode should be run again rather
/// than left to crash: while patching is on, when a patch is under way or
/// the site was patched (its bytes may have been read mid-patch).
fn retry_undecoded(patching: bool, replacing: bool, site: Option<bool>) -> bool {
    patching && (replacing || site == Some(true))
}

/// Patches the `monitorx` or `mwaitx` at `at` in place ([`wait_patch`]), so
/// that the title's spin loop no longer faults at every turn. Tried once per
/// site, and only in a code section of a title image; where anything fails
/// (a span no compare-exchange covers, protection that cannot be changed,
/// bytes that are not the instruction's), the site is remembered and its
/// instruction is emulated at every execution, as without the patch.
///
/// Atomic as `jump_over`'s replacement of a `clwb`: the bytes change with
/// one compare-exchange of their aligned 8 or 16 bytes ([`span`]), so a
/// thread running the code sees the old instruction or the new one; one
/// that faulted on the old finds the new ([`Op::Patched`]) and resumes at
/// the same address. One thread patches at a time (the module's
/// `REPLACING`), so that each gives the page back the protection it found.
///
/// # Safety
/// `at` is the address of code of the process.
#[cfg(windows)]
pub(super) unsafe fn patch_wait(at: u64, op: Op) {
    if !PATCHING.load(Relaxed) || WAIT_SITES.find(at).is_some() {
        return;
    }
    if WAIT_SITES.full() {
        if SITES_FULL.fetch_add(1, Relaxed) == 0 {
            tracing::warn!(
                at = format_args!("{at:#x}"),
                "console instructions: all {SITES} wait sites are taken; waits at other sites are emulated at every execution"
            );
        }
        return;
    }
    let Some((old, new)) = wait_patch(op) else {
        return;
    };
    if super::REPLACING.swap(true, std::sync::atomic::Ordering::Acquire) {
        return;
    }
    // Another thread may have tried the site, or taken the last slot,
    // meanwhile; sites are remembered only by the thread that patches, and
    // a site is patched only where it can be remembered (a patched site
    // that faults mid-patch is told apart by it, see `retry_undecoded`).
    if WAIT_SITES.find(at).is_none() && !WAIT_SITES.full() {
        let tried = match span(at, new.len()) {
            None => Err("crosses a 16-byte boundary"),
            Some(span) => match crate::threads::in_title_code(at as usize, new.len() as u32) {
                // The list of images is in use: another time.
                None => Ok(false),
                // A detour's copy (`crate::detour`) among others: never
                // patched, so the fence wait's detour keeps its bytes.
                Some(false) => Err("outside the title's code"),
                // SAFETY: forwarded from the caller; the span holds the
                // site's bytes, in a title's code.
                Some(true) => unsafe { exchange(span, &old, &new) }.map(|()| true),
            },
        };
        match tried {
            Ok(false) => {}
            Ok(true) => {
                WAIT_SITES.put(at, true);
                SITES_PATCHED.fetch_add(1, Relaxed);
                let name = op.kind().0;
                tracing::debug!(
                    at = format_args!("{at:#x}"),
                    "console instruction: patched {name} in place"
                );
            }
            Err(why) => {
                WAIT_SITES.put(at, false);
                SITES_REFUSED.fetch_add(1, Relaxed);
                tracing::debug!(
                    at = format_args!("{at:#x}"),
                    "console instruction: wait left to emulation: {why}"
                );
            }
        }
    }
    super::REPLACING.store(false, std::sync::atomic::Ordering::Release);
}

/// Writes `new` over `old` in `span` with one compare-exchange, the span
/// made writable meanwhile and given its protection back. Ok when the new
/// bytes are there after it.
///
/// # Safety
/// `span` lies in code of the process.
#[cfg(windows)]
pub(super) unsafe fn exchange(span: Span, old: &[u8], new: &[u8]) -> Result<(), &'static str> {
    use std::sync::atomic::Ordering::SeqCst;
    if span.width == 16 && !std::arch::is_x86_feature_detected!("cmpxchg16b") {
        return Err("no 16-byte compare-exchange");
    }
    let word = span.at as *mut u8;
    let mut was = 0;
    // SAFETY: the span is code of the process (whole pages are protected).
    if unsafe { VirtualProtect(word.cast(), span.width, PAGE_EXECUTE_READWRITE, &mut was) } == 0 {
        return Err("its protection cannot be changed");
    }
    // One compare-exchange of the span: the bytes found there (`now` when
    // it wrote `next`). A span of 8 is the low 8 bytes of the value.
    let swap = |now: u128, next: u128| -> u128 {
        if span.width == 8 {
            // SAFETY: the span is aligned, mapped and now writable.
            let cell = unsafe { AtomicU64::from_ptr(word.cast()) };
            let found = cell.compare_exchange(now as u64, next as u64, SeqCst, SeqCst);
            u128::from(found.unwrap_or_else(|found| found))
        } else {
            // SAFETY: as above, aligned to 16.
            unsafe { std::arch::x86_64::cmpxchg16b(word.cast(), now, next, SeqCst, SeqCst) }
        }
    };
    // Exchanging 0 for 0 reads the span whole. Code does not change under
    // the patch, but a span of it might be patched by someone else: a few
    // turns, then the site is left alone.
    let mut now = swap(0, 0);
    let mut done = Err("its bytes kept changing");
    for _ in 0..4 {
        match splice(now, span.offset, old, new) {
            Splice::Done => done = Ok(()),
            Splice::Changed => done = Err("its bytes are not the instruction's"),
            Splice::Write(next) => {
                // JLVI (natif-verif): in three steps, others possibly running
                // the wait (one compare-exchange is not enough, see
                // `super::write_live`).
                // SAFETY: the span, aligned, mapped and now writable; this
                // thread holds `REPLACING`.
                if !unsafe { super::write_live(word, span.width, span.offset, now, next) } {
                    now = swap(0, 0);
                    continue;
                }
                done = Ok(());
            }
        }
        break;
    }
    // SAFETY: gives back the protection found; the bytes the processor may
    // have fetched before the change are dropped.
    unsafe {
        VirtualProtect(word.cast(), span.width, was, &mut was);
        FlushInstructionCache(GetCurrentProcess(), word.cast(), span.width);
    }
    done
}

/// (JLVI : tests portés de larpcity 11b82f72, 3d84911a et a02c3003, #4581.)
#[cfg(test)]
mod tests {
    use super::super::classify;
    use super::{
        MONITORX, MONITORX_PATCHED, MWAITX, MWAITX_PATCHED, Op, SITES, Sites, Span, Splice,
        retry_undecoded, span, splice, wait_patch,
    };

    /// A span's bytes as the value [`splice`] takes.
    fn value(bytes: [u8; 16]) -> u128 {
        u128::from_le_bytes(bytes)
    }

    #[test]
    fn the_wait_instructions_and_their_patches_are_told_apart() {
        let op = |bytes: &[u8]| classify(bytes, 0x1000).op;
        assert_eq!(op(&MONITORX), Some(Op::Monitorx));
        assert_eq!(op(&MWAITX), Some(Op::Mwaitx));
        assert_eq!(op(&MONITORX_PATCHED), Some(Op::Patched { mwaitx: false }));
        assert_eq!(op(&MWAITX_PATCHED), Some(Op::Patched { mwaitx: true }));
        // A lone `pause` or another nop is nothing of ours.
        assert_eq!(op(&[0xf3, 0x90, 0xc3]), None);
        assert_eq!(op(&[0x0f, 0x1f, 0x40, 0x00]), None);
        // Patches are as long as what they replace.
        assert_eq!(classify(&MONITORX, 0x1000).next, 0x1003);
        assert_eq!(classify(&MWAITX, 0x1000).next, 0x1003);
    }

    #[test]
    fn only_the_wait_instructions_are_patched() {
        assert_eq!(wait_patch(Op::Monitorx), Some((MONITORX, MONITORX_PATCHED)));
        assert_eq!(wait_patch(Op::Mwaitx), Some((MWAITX, MWAITX_PATCHED)));
        assert_eq!(wait_patch(Op::Rdpru), None);
        assert_eq!(wait_patch(Op::Patched { mwaitx: true }), None);
    }

    #[test]
    fn a_patch_inside_an_aligned_8_bytes_takes_those() {
        for (at, offset) in [(0x1000, 0), (0x1003, 3), (0x1005, 5), (0x100d, 5)] {
            assert_eq!(
                span(at, 3),
                Some(Span {
                    at: at - offset as u64,
                    width: 8,
                    offset
                }),
                "{at:#x}"
            );
        }
    }

    #[test]
    fn a_patch_across_8_bytes_takes_the_aligned_16() {
        assert_eq!(
            span(0x1006, 3),
            Some(Span {
                at: 0x1000,
                width: 16,
                offset: 6
            })
        );
        assert_eq!(
            span(0x100f - 2, 3),
            Some(Span {
                at: 0x1008,
                width: 8,
                offset: 5
            })
        );
        assert_eq!(
            span(0x1007, 3),
            Some(Span {
                at: 0x1000,
                width: 16,
                offset: 7
            })
        );
    }

    /// JLVI: the fence wait's unaligned `monitorx` (`+0x4fb_0bd7`, 7 mod 16
    /// in an image mapped on 64 KiB) takes a 16-byte span, so it is patched
    /// at its first fault and needs no startup patch (larpcity #2289's).
    #[test]
    fn the_fence_waits_unaligned_monitorx_takes_a_16_byte_span() {
        let base = 0x7ff6_1000_0000u64;
        assert_eq!(
            span(base + 0x4fb_0bd7, MONITORX.len()),
            Some(Span {
                at: base + 0x4fb_0bd0,
                width: 16,
                offset: 7
            })
        );
    }

    #[test]
    fn a_patch_across_16_bytes_or_a_page_is_refused() {
        assert_eq!(span(0x100e, 3), None);
        assert_eq!(span(0x100f, 3), None);
        // The last bytes of a page: a 16-byte boundary too.
        assert_eq!(span(0x1ffe, 3), None);
        assert_eq!(span(0x1ffd, 3).map(|s| s.at + s.width as u64), Some(0x2000));
    }

    #[test]
    fn the_old_bytes_are_replaced_and_the_rest_kept() {
        let mut bytes: [u8; 16] = std::array::from_fn(|i| i as u8 + 1);
        bytes[7..10].copy_from_slice(&MWAITX);
        let mut want = bytes;
        want[7..10].copy_from_slice(&MWAITX_PATCHED);
        assert_eq!(
            splice(value(bytes), 7, &MWAITX, &MWAITX_PATCHED),
            Splice::Write(value(want))
        );
    }

    #[test]
    fn an_8_byte_span_keeps_its_high_bytes_clear() {
        let mut bytes = [0xccu8; 16];
        bytes[8..].fill(0);
        bytes[2..5].copy_from_slice(&MONITORX);
        let Splice::Write(next) = splice(value(bytes), 2, &MONITORX, &MONITORX_PATCHED) else {
            panic!("not written");
        };
        assert_eq!(next >> 64, 0);
        assert_eq!(&next.to_le_bytes()[2..5], &MONITORX_PATCHED);
        assert_eq!(&next.to_le_bytes()[..2], &[0xcc, 0xcc]);
    }

    #[test]
    fn a_patched_site_is_found_patched() {
        let mut bytes = [0x90u8; 16];
        bytes[4..7].copy_from_slice(&MWAITX_PATCHED);
        assert_eq!(
            splice(value(bytes), 4, &MWAITX, &MWAITX_PATCHED),
            Splice::Done
        );
    }

    #[test]
    fn other_bytes_are_left_alone() {
        let mut bytes = [0x90u8; 16];
        // A prefixed `monitorx` (address size): not the plain encoding.
        bytes[4..8].copy_from_slice(&[0x67, 0x0f, 0x01, 0xfa]);
        assert_eq!(
            splice(value(bytes), 4, &MONITORX, &MONITORX_PATCHED),
            Splice::Changed
        );
        // A patch that would run past the span.
        assert_eq!(splice(0, 14, &MWAITX, &MWAITX_PATCHED), Splice::Changed);
    }

    /// JLVI: the fence wait's detour (#4477) leaves a jump and traps where
    /// the function began; were a wait there, the patch would find other
    /// bytes and leave them alone.
    #[test]
    fn a_detours_jump_is_not_patched() {
        let mut bytes = [0xccu8; 16];
        bytes[0] = 0xe9;
        bytes[1..5].copy_from_slice(&0x1234_5678i32.to_le_bytes());
        for offset in 0..=13 {
            assert_eq!(
                splice(value(bytes), offset, &MWAITX, &MWAITX_PATCHED),
                Splice::Changed,
                "{offset}"
            );
            assert_eq!(
                splice(value(bytes), offset, &MONITORX, &MONITORX_PATCHED),
                Splice::Changed,
                "{offset}"
            );
        }
    }

    #[test]
    fn sites_are_remembered_with_how_they_went() {
        let sites = Sites::new();
        assert_eq!(sites.find(0x7ff6_1234_5678), None);
        assert!(sites.put(0x7ff6_1234_5678, true));
        assert!(sites.put(0x7ff6_1234_9000, false));
        assert_eq!(sites.find(0x7ff6_1234_5678), Some(true));
        assert_eq!(sites.find(0x7ff6_1234_9000), Some(false));
        assert_eq!(sites.find(0x7ff6_1234_5679), None);
        assert!(!sites.full());
    }

    #[test]
    fn sites_stop_being_taken_when_full() {
        let sites = Sites::new();
        for i in 0..SITES as u64 {
            assert!(sites.put(0x1000 + i, i % 2 == 0));
        }
        assert!(sites.full());
        assert!(!sites.put(0x9000, true));
        assert_eq!(sites.find(0x1000 + SITES as u64 - 1), Some(false));
        assert_eq!(sites.find(0x9000), None);
    }

    /// JLVI: each exception counts under its kind's name in the log's info
    /// line, a resumed patch under its instruction's.
    #[test]
    fn each_exception_counts_under_its_kind() {
        use super::super::{Field, KINDS};
        let name = |op: Op| KINDS[op.tally()];
        assert_eq!(name(Op::Clzero { addr32: false }), "clzero");
        assert_eq!(name(Op::ZeroLoop { limit: 2 }), "clzero");
        assert_eq!(name(Op::Monitorx), "monitorx");
        assert_eq!(name(Op::Patched { mwaitx: false }), "monitorx");
        assert_eq!(name(Op::Mwaitx), "mwaitx");
        assert_eq!(name(Op::Patched { mwaitx: true }), "mwaitx");
        assert_eq!(name(Op::Clwb { plain: true }), "clwb");
        assert_eq!(name(Op::Replaced), "clwb");
        let field = Field::Immediate { len: 8, index: 0 };
        assert_eq!(name(Op::Insertq { dst: 0, src: 1, field }), "insertq");
        assert_eq!(name(Op::Extrq { dst: 0, field }), "extrq");
        assert_eq!(name(Op::Rdpid { reg: 0 }), "rdpid");
        assert_eq!(name(Op::Rdpru), "rdpru");
    }

    #[test]
    fn undecoded_bytes_retry_when_their_patch_finished_after_the_read() {
        // Mid-patch, or patched since the bytes were read: run it again.
        assert!(retry_undecoded(true, true, None));
        assert!(retry_undecoded(true, false, Some(true)));
        // Refused, never tried, or patching off: an undecodable instruction.
        assert!(!retry_undecoded(true, false, Some(false)));
        assert!(!retry_undecoded(true, false, None));
        assert!(!retry_undecoded(false, true, Some(true)));
    }
}
