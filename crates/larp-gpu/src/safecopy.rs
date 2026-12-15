//! Reads of title memory in place, without a call into the system (x86_64
//! builds), where we know the pages are readable before touching them.
//!
//! A refresh reads title memory through the kernel
//! (`crate::host::copy_mapped`, `ReadProcessMemory` of our own process) so
//! that a page that is not there (the runtime remapping it, a streamed
//! texture's missing mips) makes the read fail instead of faulting. That is
//! a system call per range: 19,592 a frame in the refresh phase of one run,
//! 75.9 ms with their bytes, and under Wine each one also takes the lock
//! over the process's memory map.
//!
//! Here the bytes are copied by a leaf SSE2 routine up to 1 KiB, with no
//! `rep` start and no saved registers ([`SMALL_COPY_MAX`]; larpcity #4774,
//! `LARP_SAFECOPY_SMALL=0` leaves it out), and above that by 32-byte AVX2
//! moves where the CPU has them, else `rep movs`, only where the source is
//! known readable from our own notes, decided before the copy
//! (`crate::watch::read_only_why`): every 64 KiB block of the range is
//! view memory we made read-only ourselves and the runtime has not remapped
//! since, and the copy runs while the runtime cannot remap it
//! (`crate::watch::title_memory_reading_now`). Only into memory of ours
//! (`crate::host::read_to`). Anything else (write-watched heaps, whose
//! protection is the title's; blocks open for writing; memory that is no
//! title memory, such as the thread stack beside title memory that one run
//! read through its guard page) goes through the kernel, as before.
//!
//! Two kinds of memory are read in place with the guards not asked:
//! - a range that lies whole in one of the title's heaps committed at their
//!   reservation, the write-combined heap and the coherent heaps
//!   (`crate::regions::in_committed_heap`), with nothing asked at all: the
//!   title makes each with one call that reserves and commits it readable
//!   and writable, the runtime answers the call with plain committed memory
//!   and maps no view into it (`larp_hle`, `XMemVirtualAlloc`), the
//!   title has no call that changes a protection, and it frees them only as
//!   it ends. Buffer objects' and taken buffers' bytes are read from them
//!   at every close of a lock;
//! - a range that views the runtime mapped show whole
//!   (`crate::titleviews::shown`), asked while the mapping holds still, for
//!   every reader ([`read`] says why such a view is readable).
//!
//! A vectored handler stays as a backstop: an access violation or in-page
//! error within a routine's loads and stores sends the thread to that
//! routine's failure return, and the kernel then reads the range. The reads above
//! expect none; one reader relies on it ([`copy_known`] of memory that
//! may be gone). Guard pages and stack overflows are not taken.

#[cfg(target_arch = "x86_64")]
std::arch::global_asm!(
    ".section .text,\"xr\"",
    // (larpcity #4774, shreezzz.) A leaf routine for up to
    // `SMALL_COPY_MAX` bytes: 64-byte then 16-byte SSE2 moves, then 8, 4, 2
    // and 1 bytes; no `rep` start, no register saved, only volatile
    // registers (rax, xmm0 to xmm3). A fault between `_start` and `_end`
    // goes to `_fault`.
    ".p2align 4",
    ".globl larp_read_in_place_small",
    ".def larp_read_in_place_small; .scl 2; .type 32; .endef",
    ".seh_proc larp_read_in_place_small",
    "larp_read_in_place_small:",
    ".seh_endprologue",
    ".globl larp_read_in_place_small_start",
    "larp_read_in_place_small_start:",
    "cmp r8, 64",
    "jb 2f",
    "1:",
    "movdqu xmm0, xmmword ptr [rdx]",
    "movdqu xmm1, xmmword ptr [rdx + 16]",
    "movdqu xmm2, xmmword ptr [rdx + 32]",
    "movdqu xmm3, xmmword ptr [rdx + 48]",
    "movdqu xmmword ptr [rcx], xmm0",
    "movdqu xmmword ptr [rcx + 16], xmm1",
    "movdqu xmmword ptr [rcx + 32], xmm2",
    "movdqu xmmword ptr [rcx + 48], xmm3",
    "add rdx, 64",
    "add rcx, 64",
    "sub r8, 64",
    "cmp r8, 64",
    "jae 1b",
    "2:",
    "cmp r8, 16",
    "jb 4f",
    "3:",
    "movdqu xmm0, xmmword ptr [rdx]",
    "movdqu xmmword ptr [rcx], xmm0",
    "add rdx, 16",
    "add rcx, 16",
    "sub r8, 16",
    "cmp r8, 16",
    "jae 3b",
    "4:",
    "test r8, r8",
    "jz 8f",
    "test r8, 8",
    "jz 5f",
    "mov rax, qword ptr [rdx]",
    "mov qword ptr [rcx], rax",
    "add rdx, 8",
    "add rcx, 8",
    "5:",
    "test r8, 4",
    "jz 6f",
    "mov eax, dword ptr [rdx]",
    "mov dword ptr [rcx], eax",
    "add rdx, 4",
    "add rcx, 4",
    "6:",
    "test r8, 2",
    "jz 7f",
    "movzx eax, word ptr [rdx]",
    "mov word ptr [rcx], ax",
    "add rdx, 2",
    "add rcx, 2",
    "7:",
    "test r8, 1",
    "jz 8f",
    "mov al, byte ptr [rdx]",
    "mov byte ptr [rcx], al",
    "8:",
    ".globl larp_read_in_place_small_end",
    "larp_read_in_place_small_end:",
    "xor eax, eax",
    "ret",
    ".globl larp_read_in_place_small_fault",
    "larp_read_in_place_small_fault:",
    "mov eax, 1",
    "ret",
    ".seh_endproc",
    ".p2align 4",
    ".globl larp_read_in_place",
    ".def larp_read_in_place; .scl 2; .type 32; .endef",
    ".seh_proc larp_read_in_place",
    "larp_read_in_place:",
    "push rdi",
    ".seh_pushreg rdi",
    "push rsi",
    ".seh_pushreg rsi",
    ".seh_endprologue",
    "mov rdi, rcx",
    "mov rsi, rdx",
    "mov rcx, r8",
    "shr rcx, 3",
    ".globl larp_read_in_place_at",
    "larp_read_in_place_at:",
    "rep movsq",
    "mov rcx, r8",
    "and rcx, 7",
    "rep movsb",
    ".globl larp_read_in_place_end",
    "larp_read_in_place_end:",
    "xor eax, eax",
    "pop rsi",
    "pop rdi",
    "ret",
    ".globl larp_read_in_place_fault",
    "larp_read_in_place_fault:",
    "mov eax, 1",
    "pop rsi",
    "pop rdi",
    "ret",
    ".seh_endproc",
    ".p2align 4",
    ".globl larp_read_in_place_avx2",
    ".def larp_read_in_place_avx2; .scl 2; .type 32; .endef",
    ".seh_proc larp_read_in_place_avx2",
    "larp_read_in_place_avx2:",
    "push rdi",
    ".seh_pushreg rdi",
    "push rsi",
    ".seh_pushreg rsi",
    ".seh_endprologue",
    "mov rdi, rcx",
    "mov rsi, rdx",
    "mov rcx, r8",
    "shr rcx, 7",
    "jz 3f",
    ".globl larp_read_in_place_avx2_at",
    "larp_read_in_place_avx2_at:",
    "4:",
    "vmovdqu ymm0, ymmword ptr [rsi]",
    "vmovdqu ymm1, ymmword ptr [rsi + 32]",
    "vmovdqu ymm2, ymmword ptr [rsi + 64]",
    "vmovdqu ymm3, ymmword ptr [rsi + 96]",
    "vmovdqu ymmword ptr [rdi], ymm0",
    "vmovdqu ymmword ptr [rdi + 32], ymm1",
    "vmovdqu ymmword ptr [rdi + 64], ymm2",
    "vmovdqu ymmword ptr [rdi + 96], ymm3",
    "add rsi, 128",
    "add rdi, 128",
    "dec rcx",
    "jnz 4b",
    "3:",
    "mov rcx, r8",
    "and rcx, 127",
    "shr rcx, 5",
    "jz 5f",
    "1:",
    "vmovdqu ymm0, ymmword ptr [rsi]",
    "vmovdqu ymmword ptr [rdi], ymm0",
    "add rsi, 32",
    "add rdi, 32",
    "dec rcx",
    "jnz 1b",
    "5:",
    "vzeroupper",
    "2:",
    "mov rcx, r8",
    "and rcx, 31",
    "shr rcx, 3",
    "rep movsq",
    "mov rcx, r8",
    "and rcx, 7",
    "rep movsb",
    ".globl larp_read_in_place_avx2_end",
    "larp_read_in_place_avx2_end:",
    "xor eax, eax",
    "pop rsi",
    "pop rdi",
    "ret",
    ".globl larp_read_in_place_avx2_fault",
    "larp_read_in_place_avx2_fault:",
    "vzeroupper",
    "mov eax, 1",
    "pop rsi",
    "pop rdi",
    "ret",
    ".seh_endproc",
);

#[cfg(target_arch = "x86_64")]
unsafe extern "C" {
    /// Copies `len` bytes from `src` to `dst`; 0 if done, 1 if a page
    /// faulted (part of `dst` may be written). Forward copies: `src` and
    /// `dst` do not overlap.
    fn larp_read_in_place(dst: *mut u8, src: *const u8, len: usize) -> u32;
    fn larp_read_in_place_avx2(dst: *mut u8, src: *const u8, len: usize) -> u32;
    /// As above, for `len <= SMALL_COPY_MAX`: the leaf SSE2 routine.
    fn larp_read_in_place_small(dst: *mut u8, src: *const u8, len: usize) -> u32;
    /// The copy instruction range `[at, end)`, and where a fault in it goes on.
    static larp_read_in_place_at: u8;
    static larp_read_in_place_end: u8;
    static larp_read_in_place_fault: u8;
    static larp_read_in_place_avx2_at: u8;
    static larp_read_in_place_avx2_end: u8;
    static larp_read_in_place_avx2_fault: u8;
    static larp_read_in_place_small_start: u8;
    static larp_read_in_place_small_end: u8;
    static larp_read_in_place_small_fault: u8;
}

/// Up to this many bytes the leaf SSE2 routine copies: it has no `rep`
/// start (tens of cycles each, and the other routines end with two) and
/// saves no register. Above it, 32-byte AVX2 moves or `rep movs` keep their
/// throughput. (larpcity #4774.)
const SMALL_COPY_MAX: usize = 1024;

/// The switch that leaves the SSE2 routine out (`LARP_SAFECOPY_SMALL=0`):
/// every copy then goes as before it, AVX2 from 64 bytes, `rep movs` under.
const SMALL_SWITCH: &str = "LARP_SAFECOPY_SMALL";

/// Whether a value of [`SMALL_SWITCH`] leaves the SSE2 routine in: on when
/// unset, off for `0`, `off`, `false` or `no` (any case, spaces around).
fn small_wanted(value: Option<&str>) -> bool {
    !value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// Which routine copies `len` bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Routine {
    /// `larp_read_in_place_small` (SSE2, leaf).
    Small,
    /// `larp_read_in_place_avx2`.
    Avx2,
    /// `larp_read_in_place` (`rep movsq`, `rep movsb`).
    Rep,
}

/// The routine for `len` bytes, with AVX2 or not and the SSE2 routine
/// wanted or not ([`SMALL_SWITCH`]).
fn routine(len: usize, avx2: bool, small: bool) -> Routine {
    if small && len <= SMALL_COPY_MAX {
        Routine::Small
    } else if avx2 && len >= 64 {
        Routine::Avx2
    } else {
        Routine::Rep
    }
}

#[cfg(target_arch = "x86_64")]
#[inline]
unsafe fn read_in_place(dst: *mut u8, src: *const u8, len: usize) -> u32 {
    use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
    // 0: not asked yet, 1: no, 2: yes.
    static HAS_AVX2: AtomicU8 = AtomicU8::new(0);
    static SMALL: AtomicU8 = AtomicU8::new(0);
    let avx2 = match HAS_AVX2.load(Relaxed) {
        2 => true,
        1 => false,
        _ => {
            let has = std::arch::is_x86_feature_detected!("avx2");
            HAS_AVX2.store(if has { 2 } else { 1 }, Relaxed);
            has
        }
    };
    let small = match SMALL.load(Relaxed) {
        2 => true,
        1 => false,
        _ => {
            let on = small_wanted(std::env::var(SMALL_SWITCH).ok().as_deref());
            if !on {
                tracing::info!("safecopy: {SMALL_SWITCH}=0, copies of 1 KiB or less as before (no SSE2 routine)");
            }
            SMALL.store(if on { 2 } else { 1 }, Relaxed);
            on
        }
    };
    // SAFETY: caller guarantees `dst` is writable for `len` bytes, that
    // `src` and `dst` do not overlap, and that the VEH handler is installed.
    match routine(len, avx2, small) {
        Routine::Small => unsafe { larp_read_in_place_small(dst, src, len) },
        Routine::Avx2 => unsafe { larp_read_in_place_avx2(dst, src, len) },
        Routine::Rep => unsafe { larp_read_in_place(dst, src, len) },
    }
}

#[cfg(target_arch = "x86_64")]
fn install() {
    use windows_sys::Win32::Foundation::{EXCEPTION_ACCESS_VIOLATION, EXCEPTION_IN_PAGE_ERROR, NTSTATUS};
    use windows_sys::Win32::System::Diagnostics::Debug::{
        AddVectoredExceptionHandler, EXCEPTION_CONTINUE_EXECUTION, EXCEPTION_CONTINUE_SEARCH, EXCEPTION_POINTERS,
    };
    unsafe extern "system" fn on_fault(info: *mut EXCEPTION_POINTERS) -> i32 {
        // SAFETY: the system passes the exception being dispatched and the
        // faulting thread's context.
        unsafe {
            let r = &*(*info).ExceptionRecord;
            let code = r.ExceptionCode;
            if code != EXCEPTION_ACCESS_VIOLATION as NTSTATUS && code != EXCEPTION_IN_PAGE_ERROR as NTSTATUS {
                return EXCEPTION_CONTINUE_SEARCH;
            }
            let context = &mut *(*info).ContextRecord;
            let rip = context.Rip as usize;
            let at = std::ptr::addr_of!(larp_read_in_place_at) as usize;
            let end = std::ptr::addr_of!(larp_read_in_place_end) as usize;
            let avx2_at = std::ptr::addr_of!(larp_read_in_place_avx2_at) as usize;
            let avx2_end = std::ptr::addr_of!(larp_read_in_place_avx2_end) as usize;
            let small_at = std::ptr::addr_of!(larp_read_in_place_small_start) as usize;
            let small_end = std::ptr::addr_of!(larp_read_in_place_small_end) as usize;
            if (small_at..small_end).contains(&rip) {
                // Not expected (the source is known readable, the
                // destination is ours): the kernel reads the range.
                context.Rip = std::ptr::addr_of!(larp_read_in_place_small_fault) as u64;
                return EXCEPTION_CONTINUE_EXECUTION;
            }
            if rip >= at && rip < end {
                context.Rip = std::ptr::addr_of!(larp_read_in_place_fault) as u64;
                return EXCEPTION_CONTINUE_EXECUTION;
            }
            if rip >= avx2_at && rip < avx2_end {
                context.Rip = std::ptr::addr_of!(larp_read_in_place_avx2_fault) as u64;
                return EXCEPTION_CONTINUE_EXECUTION;
            }
            EXCEPTION_CONTINUE_SEARCH
        }
    }
    static ONCE: std::sync::Once = std::sync::Once::new();
    // SAFETY: the handler reads the exception and moves only a thread that
    // faulted within our copy routines to that routine's failure return.
    ONCE.call_once(|| unsafe {
        AddVectoredExceptionHandler(1, Some(on_fault));
    });
}

/// Since the last frame-rate line, reads of title memory that went through
/// the kernel, by why, as (reads, bytes): 0 into title memory (a title
/// buffer copy), 1 unused, 2 the runtime was changing the
/// range's mapping, 3 the guards' lock was held, 4 view memory the guards
/// know but do not hold read-only now, 5 memory the guards do not keep.
pub(crate) static NOT_IN_PLACE: [[std::sync::atomic::AtomicU64; 2]; 6] =
    [const { [const { std::sync::atomic::AtomicU64::new(0) }; 2] }; 6];

/// Counts a read the kernel does, `why` as in [`NOT_IN_PLACE`].
pub(crate) fn not_in_place(why: usize, len: usize) {
    NOT_IN_PLACE[why][0].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    NOT_IN_PLACE[why][1].fetch_add(len as u64, std::sync::atomic::Ordering::Relaxed);
}

/// How a copy or fill step's first read of title memory went
/// ([`step`]); the index of a row of [`STEPS`].
pub(crate) mod how {
    /// In place: views the runtime mapped show every byte ([`super::read`]).
    pub(crate) const VIEWS: u8 = 0;
    /// In place by the guards' rule (blocks read-only by our hand).
    pub(crate) const GUARDS: u8 = 1;
    /// Done on the card (`host::copy_late`, `host::fill_late`): no
    /// read on the CPU.
    #[cfg(feature = "diagnostics")]
    pub(crate) const CARD: u8 = 2;
    /// Through the kernel: the destination is title memory (a title buffer
    /// copy on the CPU), which is only written through it.
    pub(crate) const TITLE_DST: u8 = 3;
    /// Through the kernel: views do not show every byte and the guards'
    /// rule says no.
    pub(crate) const NOT_SHOWN: u8 = 4;
    /// Through the kernel: the runtime was changing the range's mapping.
    pub(crate) const CHANGING: u8 = 5;
    /// Through the kernel: the copy in place faulted (expected never).
    pub(crate) const FAULTED: u8 = 6;
    /// In place: the source lies whole in a heap of the title's committed
    /// at its reservation, for the run ([`super::read`]).
    pub(crate) const HEAPS: u8 = 7;
    /// No read of title memory (nothing to copy, or a diagnostics copy
    /// mode).
    #[cfg(feature = "diagnostics")]
    pub(crate) const NONE: u8 = 8;
    #[cfg(feature = "diagnostics")]
    pub(crate) const N: usize = 9;
}

/// Outside a step.
#[cfg(feature = "diagnostics")]
const NOT_STEP: u8 = u8::MAX;

#[cfg(feature = "diagnostics")]
thread_local! {
    /// In a copy or fill step: [`how::NONE`] until its first read says how
    /// it went; [`NOT_STEP`] outside one.
    static STEP: std::cell::Cell<u8> = const { std::cell::Cell::new(NOT_STEP) };
}

/// Tracks a step's first read only for diagnostics. As in larpcity/larp#1260,
/// keep the same zero-sized guard at call sites without touching TLS otherwise.
pub(crate) struct Step(());

impl Step {
    /// How the step's first read went ([`how`]).
    #[cfg(feature = "diagnostics")]
    pub(crate) fn how(&self) -> u8 {
        STEP.with(|s| s.get())
    }
}

impl Drop for Step {
    #[inline]
    fn drop(&mut self) {
        #[cfg(feature = "diagnostics")]
        STEP.with(|s| s.set(NOT_STEP));
    }
}

/// Reads of title memory on this thread are a copy or fill step's until
/// what it returns is dropped.
#[inline]
pub(crate) fn step() -> Step {
    #[cfg(feature = "diagnostics")]
    STEP.with(|s| s.set(how::NONE));
    Step(())
}

/// Notes how a read went, if it is a step's first.
#[inline]
pub(crate) fn step_read(how: u8) {
    #[cfg(feature = "diagnostics")]
    STEP.with(|s| {
        if s.get() == how::NONE {
            s.set(how);
        }
    });
    #[cfg(not(feature = "diagnostics"))]
    let _ = how;
}

/// Diagnostics: copy and fill steps since the last line, by producer
/// (`crate::host::StepFrom`) and [`how`] their first read went, as
/// (steps, bytes).
#[cfg(feature = "diagnostics")]
static STEPS: [[[std::sync::atomic::AtomicU64; 2]; how::N]; crate::host::StepFrom::N] =
    [const { [const { [const { std::sync::atomic::AtomicU64::new(0) }; 2] }; how::N] }; crate::host::StepFrom::N];

/// Diagnostics: counts a step of `from` of `len` bytes that went `how`.
#[cfg(feature = "diagnostics")]
pub(crate) fn count_step(from: crate::host::StepFrom, how: u8, len: usize) {
    use std::sync::atomic::Ordering::Relaxed;
    let row = &STEPS[from as usize][usize::from(how).min(how::N - 1)];
    row[0].fetch_add(1, Relaxed);
    row[1].fetch_add(len as u64, Relaxed);
}

/// Diagnostics: the steps' lines, one per producer that made steps, per
/// frame.
#[cfg(feature = "diagnostics")]
pub(crate) fn steps_line(frames: f64) {
    use std::sync::atomic::Ordering::Relaxed;
    for from in crate::host::StepFrom::ALL {
        let r: Vec<[f64; 2]> = STEPS[from as usize]
            .iter()
            .map(|r| [r[0].swap(0, Relaxed) as f64 / frames, r[1].swap(0, Relaxed) as f64 / 1e6 / frames])
            .collect();
        let (steps, mb) = r.iter().fold((0.0, 0.0), |(n, b), r| (n + r[0], b + r[1]));
        if steps == 0.0 {
            continue;
        }
        let kernel: f64 = [how::TITLE_DST, how::NOT_SHOWN, how::CHANGING, how::FAULTED]
            .iter()
            .map(|&h| r[usize::from(h)][0])
            .sum();
        let f = |h: u8| {
            let r = r[usize::from(h)];
            format!("{:.0} ({:.2} MB)", r[0], r[1])
        };
        tracing::debug!(
            "  copy and fill steps per frame, {}: {steps:.0} steps, {mb:.2} MB; in place by the runtime's views {}, \
             by the guards' rule {}, in a heap committed at its reservation {}; on the card {}; through the kernel {kernel:.0}: the destination title memory {}, \
             views not showing every byte {}, the runtime changing the mapping {}, the copy in place faulted {}; \
             no read {}",
            from.name(),
            f(how::VIEWS),
            f(how::GUARDS),
            f(how::HEAPS),
            f(how::CARD),
            f(how::TITLE_DST),
            f(how::NOT_SHOWN),
            f(how::CHANGING),
            f(how::FAULTED),
            f(how::NONE),
        );
    }
}

/// Copies `len` bytes of title memory at `src` to `dst` with the routine's
/// one instruction and nothing asked first: for a source the caller knows
/// committed (the fed heap's memory, `crate::heapfeed`, shown whole by the
/// runtime's views when its card buffer was made, and reserved for the
/// run), or for one that may be gone, where a failed read is the answer
/// (a piece's system copy in the streaming allocator's arena, read by the
/// rectangle expansion at submission: `crate::draw`). False if a page
/// faulted (the vectored handler's backstop; part of `dst` may be
/// written): the caller then reads through the kernel or gives up. `dst`
/// is mapped writable memory of ours of `len` bytes that does not overlap
/// `[src, src + len)` (forward copies, not `memmove`).
pub(crate) fn copy_known(src: *const u8, dst: *mut u8, len: usize) -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        install();
        // SAFETY: `dst` is the caller's mapped writable memory of `len`
        // bytes; a fault reading the source goes to the failure return.
        unsafe { read_in_place(dst, src, len) == 0 }
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = (src, dst, len);
        false
    }
}

/// Copies `len` bytes of title memory at `src` to `dst` in place; false if
/// it did not (the source is not known readable, the runtime is changing
/// the range's mapping, or reads in place are off): the caller then reads
/// through the kernel. `dst` is mapped writable memory of ours of `len`
/// bytes that does not overlap `[src, src + len)`.
///
/// A source that views the runtime mapped show whole is read in place,
/// whoever reads it. The guards' rule
/// ([`crate::watch::read_only_why`]) knows readable only what they made
/// read-only themselves; memory nothing guards would go to the kernel. A
/// view the runtime mapped and told of (`crate::titleviews::title_memory_view`) is
/// committed (`xmem` commits a reserved section's pages before it tells;
/// under Wine the section is committed whole) and read-write, or read-only
/// by the guards' hand; it stays so until the runtime changes the mapping,
/// which it does only under [`crate::watch::title_memory_remapping`] and
/// after taking the view out of the table
/// ([`crate::watch::title_memory_remapped`]). The read holds
/// [`crate::watch::title_memory_reading_now`] across the question and the
/// copy, so a view found there stays mapped until the bytes are read.
///
/// What it assumes, as the guards do: the title changes view memory's
/// mapping and protection only through the runtime. If not, the copy
/// faults, the vectored handler sends it to the failure return, and the
/// kernel reads the range (counted as "the copy faulted").
pub(crate) fn read(src: *const u8, dst: *mut u8, len: usize) -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        install();
        // A heap the title committed at its reservation: no view of the
        // runtime's, so nothing there is remapped or guarded and neither is
        // asked.
        if crate::regions::in_committed_heap(src as usize, len) {
            // SAFETY: `dst` is the caller's mapped writable memory of `len`
            // bytes; the source is committed readable memory of the
            // title's for the run (a fault goes to the failure return).
            let done = crate::vmcalls::timed(
                || unsafe { read_in_place(dst, src, len) } == 0,
                |_| crate::vmcalls::Vm::ReadInPlace,
            );
            step_read(if done { how::HEAPS } else { how::FAULTED });
            return done;
        }
        // While the runtime cannot change what the range shows; if it is
        // changing it now, the kernel reads it (and waits for it there).
        let Some(_held) = crate::watch::title_memory_reading_now(src as usize, len) else {
            not_in_place(2, len);
            step_read(how::CHANGING);
            return false;
        };
        // A source that views the runtime mapped show whole, asked while
        // the mapping holds still: a step's or any other reader's.
        let shown = crate::titleviews::shown(src as usize, len);
        let taken = if shown {
            how::VIEWS
        } else {
            // Known readable (0 = read-only by us, 4 = committed non-absent title view
            // memory open for writing; guaranteed never a thread stack guard page).
            let why = crate::watch::read_only_why(src as usize, len);
            if why != 0 && why != 4 {
                not_in_place(2 + usize::from(why), len);
                step_read(how::NOT_SHOWN);
                return false;
            }
            how::GUARDS
        };
        // SAFETY: `dst` is the caller's mapped writable memory of `len`
        // bytes; the source's pages are committed title view memory (never a stack
        // guard page), stay mapped while `_held` is held, and any unexpected page
        // fault is caught by the VEH backstop.
        let done = crate::vmcalls::timed(
            || unsafe { read_in_place(dst, src, len) } == 0,
            |_| crate::vmcalls::Vm::ReadInPlace,
        );
        step_read(if done { taken } else { how::FAULTED });
        done
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        let _ = (src, dst, len);
        false
    }
}

#[cfg(test)]
mod small_copy_tests {
    use super::{Routine, SMALL_COPY_MAX, routine, small_wanted};

    /// (JLVI.) Up to 1 KiB the SSE2 routine copies, with AVX2 or not;
    /// above, the routines as before; with the switch off, all as before.
    #[test]
    fn a_copy_of_a_kib_or_less_takes_the_sse2_routine() {
        for len in [0, 1, 15, 63, 64, 65, 512, SMALL_COPY_MAX] {
            assert_eq!(routine(len, true, true), Routine::Small, "{len} bytes with AVX2");
            assert_eq!(routine(len, false, true), Routine::Small, "{len} bytes without AVX2");
        }
        for len in [SMALL_COPY_MAX + 1, 4096, 1 << 20] {
            assert_eq!(routine(len, true, true), Routine::Avx2, "{len} bytes with AVX2");
            assert_eq!(routine(len, false, true), Routine::Rep, "{len} bytes without AVX2");
        }
        // `LARP_SAFECOPY_SMALL=0`: as before the port.
        for (len, avx2, before) in
            [(0, true, Routine::Rep), (63, true, Routine::Rep), (64, true, Routine::Avx2), (1024, false, Routine::Rep)]
        {
            assert_eq!(routine(len, avx2, false), before, "{len} bytes, AVX2 {avx2}, switch off");
        }
    }

    #[test]
    fn the_sse2_routine_is_on_unless_an_off_word() {
        assert!(small_wanted(None));
        for on in ["1", "on", "yes", "", "anything"] {
            assert!(small_wanted(Some(on)), "{on:?}");
        }
        for off in ["0", "off", "false", "no", " 0 ", "OFF", "No"] {
            assert!(!small_wanted(Some(off)), "{off:?}");
        }
    }
}

/// (larpcity #4774, shreezzz: its tests, on this file's routines.)
#[cfg(all(test, target_arch = "x86_64"))]
mod tests {
    use super::{
        SMALL_COPY_MAX, copy_known, install, larp_read_in_place, larp_read_in_place_avx2, larp_read_in_place_small,
    };

    #[test]
    fn small_copy_matches_exact_bytes_across_lengths_and_alignments() {
        install();
        let mut src = vec![0u8; SMALL_COPY_MAX + 256];
        for (i, b) in src.iter_mut().enumerate() {
            *b = ((i * 73 + 19) & 0xff) as u8;
        }
        let mut dst = vec![0xA5u8; SMALL_COPY_MAX + 256];
        let lengths = [
            0, 1, 2, 3, 4, 5, 7, 8, 9, 15, 16, 17, 31, 32, 33, 47, 48, 63, 64, 65, 95, 96, 127, 128, 129, 255, 256,
            512, 1023, SMALL_COPY_MAX, SMALL_COPY_MAX + 1, SMALL_COPY_MAX + 137,
        ];
        for len in lengths {
            for src_off in [0usize, 1, 7, 15, 31] {
                for dst_off in [0usize, 1, 3, 15, 31] {
                    dst.fill(0xA5);
                    assert!(copy_known(src[src_off..].as_ptr(), dst[dst_off..].as_mut_ptr(), len));
                    assert!(dst[..dst_off].iter().all(|&b| b == 0xA5));
                    assert_eq!(&dst[dst_off..dst_off + len], &src[src_off..src_off + len]);
                    assert_eq!(dst[dst_off + len], 0xA5);
                    // The SSE2 routine alone, at every length it takes.
                    if len <= SMALL_COPY_MAX {
                        dst.fill(0xA5);
                        // SAFETY: `dst` is writable for `len` bytes past
                        // `dst_off`, apart from `src`; the handler is in.
                        let failed =
                            unsafe { larp_read_in_place_small(dst[dst_off..].as_mut_ptr(), src[src_off..].as_ptr(), len) };
                        assert_eq!(failed, 0);
                        assert_eq!(&dst[dst_off..dst_off + len], &src[src_off..src_off + len]);
                        assert_eq!(dst[dst_off + len], 0xA5);
                    }
                }
            }
        }
    }

    #[test]
    fn small_and_large_copy_recover_cleanly_from_faults() {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_NOACCESS, PAGE_READWRITE, VirtualAlloc, VirtualFree,
            VirtualProtect,
        };
        let mut dst = vec![0u8; SMALL_COPY_MAX + 128];
        // A null source: the 64- and 16-byte loops, the 8/4/2/1 tails, and
        // the routines above 1 KiB.
        for len in [1, 2, 4, 8, 15, 16, 32, 64, 128, 256, SMALL_COPY_MAX, SMALL_COPY_MAX + 64] {
            assert!(!copy_known(std::ptr::null(), dst.as_mut_ptr(), len));
        }
        // A readable page, then a page of no access: the fault comes mid-copy.
        // SAFETY: two pages for this test, freed before it returns.
        let base = unsafe { VirtualAlloc(std::ptr::null(), 8192, MEM_RESERVE | MEM_COMMIT, PAGE_READWRITE) };
        assert!(!base.is_null());
        let mut old = 0u32;
        // SAFETY: the second page lies within the 8192-byte allocation.
        let ok = unsafe { VirtualProtect((base as *mut u8).add(4096).cast(), 4096, PAGE_NOACCESS, &mut old) };
        assert_ne!(ok, 0);
        for back in [1usize, 4, 8, 16, 32, 64, 100, 128, 200] {
            // SAFETY: `base + 4096 - back` is in the readable page; the
            // copy runs into the page of no access.
            let src = unsafe { (base as *const u8).add(4096 - back) };
            let len = back + 32;
            assert!(!copy_known(src, dst.as_mut_ptr(), len));
            // SAFETY: the handler is in (`copy_known` above); `dst` is
            // writable for `len` bytes.
            assert_ne!(unsafe { larp_read_in_place_small(dst.as_mut_ptr(), src, len) }, 0);
            // SAFETY: as above.
            assert_ne!(unsafe { larp_read_in_place(dst.as_mut_ptr(), src, len) }, 0);
            if std::arch::is_x86_feature_detected!("avx2") {
                // SAFETY: as above, on a CPU with AVX2.
                assert_ne!(unsafe { larp_read_in_place_avx2(dst.as_mut_ptr(), src, len) }, 0);
            }
        }
        // Above 1 KiB, through `copy_known`, faulting mid-copy.
        // SAFETY: `base + 4096 - 64` runs into the page of no access.
        let src_large = unsafe { (base as *const u8).add(4096 - 64) };
        assert!(!copy_known(src_large, dst.as_mut_ptr(), SMALL_COPY_MAX + 64));
        // SAFETY: the VirtualAlloc above.
        unsafe {
            VirtualFree(base, 0, MEM_RELEASE);
        }
    }

    /// The routine chosen before the port against the one chosen now, each
    /// called directly (the same call either way, so the build's level of
    /// optimisation does not favour one): `cargo test -p larp-gpu --lib
    /// bench_safecopy -- --ignored --nocapture`.
    #[test]
    #[ignore = "microbenchmark: run with -- --ignored --nocapture"]
    fn bench_safecopy_small_against_before() {
        use super::{Routine, routine};
        use std::hint::black_box;
        use std::time::Instant;

        type Copy = unsafe extern "C" fn(*mut u8, *const u8, usize) -> u32;
        let of = |r: Routine| -> Copy {
            match r {
                Routine::Small => larp_read_in_place_small,
                Routine::Avx2 => larp_read_in_place_avx2,
                Routine::Rep => larp_read_in_place,
            }
        };
        install();
        let avx2 = std::arch::is_x86_feature_detected!("avx2");
        let src = vec![0x5Au8; 4096 + 64];
        let mut dst = vec![0u8; 4096 + 64];
        println!("off |  size | before (ns)          | now (ns)             | speedup");
        for &off in &[0usize, 16, 3] {
            for &len in &[8usize, 16, 24, 48, 64, 100, 128, 256, 512, 1024] {
                let (before, now) = (routine(len, avx2, false), routine(len, avx2, true));
                let iters = 2_000_000usize;
                let s = src[off..].as_ptr();
                let d = dst[off..].as_mut_ptr();
                let time = |f: Copy| {
                    for _ in 0..4096 {
                        // SAFETY: `d` and `s` are valid for `len` bytes, apart; the handler is in.
                        black_box(unsafe { f(black_box(d), black_box(s), black_box(len)) });
                    }
                    let t = Instant::now();
                    for _ in 0..iters {
                        // SAFETY: as above.
                        black_box(unsafe { f(black_box(d), black_box(s), black_box(len)) });
                    }
                    t.elapsed().as_secs_f64() * 1e9 / iters as f64
                };
                let (b, n) = (time(of(before)), time(of(now)));
                println!("{off:>3} | {len:>5} | {b:>6.2} ({before:?}) | {n:>6.2} ({now:?}) | {:>5.2}x", b / n);
            }
        }
    }
}

/// (vodka v0.7.4's tests of this file.)
#[cfg(test)]
mod vodka_tests {
    use super::*;

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn known_copy_handles_unaligned_sources_and_tails_without_overwriting() {
        let src: [u8; 260] = std::array::from_fn(|i| i as u8);
        for len in [0, 1, 7, 8, 31, 32, 63, 64, 65, 127, 128, 129, 257] {
            let mut dst = [0xcc; 260];
            let _step = step();
            assert!(copy_known(src[1..].as_ptr(), dst[2..].as_mut_ptr(), len));
            assert_eq!(&dst[2..2 + len], &src[1..1 + len]);
            assert_eq!(&dst[..2], &[0xcc; 2]);
            assert!(dst[2 + len..].iter().all(|&x| x == 0xcc));
        }
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn mapped_read_respects_remapping_and_retirement() {
        // Use an aligned block of real memory so registration follows the
        // same path as a distinct, non-aliased xmem view.
        const BLOCK: usize = 64 << 10;
        let bytes = vec![0x5au8; 2 * BLOCK];
        let start = bytes.as_ptr().align_offset(BLOCK);
        let src = bytes[start..].as_ptr();
        let at = src as usize;
        let mut dst = [0; 128];
        crate::titleviews::title_memory_view(at, BLOCK, at, 0);
        let guard = step();
        assert!(read(src, dst.as_mut_ptr(), dst.len()));
        assert_eq!(dst, [0x5a; 128]);
        #[cfg(feature = "diagnostics")]
        assert_eq!(guard.how(), how::VIEWS);
        drop(guard);

        dst.fill(0);
        let changing = crate::watch::title_memory_remapping(at, BLOCK);
        assert!(!read(src, dst.as_mut_ptr(), dst.len()));
        crate::titleviews::views_gone(at, BLOCK);
        drop(changing);
        assert!(!read(src, dst.as_mut_ptr(), dst.len()));
        assert_eq!(dst, [0; 128]);
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn faulting_sources_return_failure_and_the_next_copy_succeeds() {
        let mut dst = [0xcc; 128];
        for len in [1, 8, 64, 128] {
            // The null page is inaccessible. Exercise both the scalar and,
            // where available, AVX2 fault returns with a valid destination.
            assert!(!copy_known(std::ptr::null(), dst.as_mut_ptr(), len));
            assert_eq!(dst, [0xcc; 128]);
        }
        assert!(copy_known([42; 128].as_ptr(), dst.as_mut_ptr(), dst.len()));
        assert_eq!(dst, [42; 128]);
    }

    #[cfg(feature = "diagnostics")]
    #[test]
    fn diagnostics_record_only_the_first_read_on_this_thread() {
        step_read(how::CHANGING);
        assert_eq!(STEP.get(), NOT_STEP);
        let first = step();
        assert_eq!(first.how(), how::NONE);
        step_read(how::VIEWS);
        step_read(how::FAULTED);
        std::thread::spawn(|| {
            let other = step();
            step_read(how::HEAPS);
            assert_eq!(other.how(), how::HEAPS);
        })
        .join()
        .unwrap();
        assert_eq!(first.how(), how::VIEWS);
        drop(first);
        assert_eq!(STEP.get(), NOT_STEP);
        assert_eq!(step().how(), how::NONE);
    }
}
