//! Instructions of the console's processor that the host's may lack, done in
//! software.
//!
//! The title was compiled for the console's processor (Zen 2) and uses some
//! of its instructions that other processors do not have: `clzero`, `rdpru`,
//! `monitorx` and `mwaitx`, SSE4a's `extrq` and `insertq`, and `rdpid` and
//! `clwb`, which older processors lack. On a host without one, the
//! instruction raises an illegal-instruction exception; [`emulate`], called
//! by the crate's vectored handler on the faulting thread, does its work on
//! the thread's context and steps over it. Everything else is left to the
//! caller (`ud2`, the title's own trap, among it).
//!
//! The handler runs very often: the title zeroes memory with a `clzero` loop
//! all through a frame, one exception per 64-byte line. So that loop is
//! recognised and done whole in one exception, and Windows is asked as little
//! as possible. Whether memory may be written is asked once per region and
//! remembered per thread ([`Regions`]): a `VirtualQuery` walks the pages of
//! the region it answers for and takes milliseconds in the title's large
//! heaps. Whether the page after the faulting instruction's may be read, once
//! per instruction address ([`Answers`]). Nothing on the path of every
//! exception allocates or blocks.
//!
//! The title also waits in spin loops of `monitorx` and `mwaitx`, one
//! exception per turn of the loop (tens of thousands a second). On a host
//! without them each one's site in the title's code is patched in place the
//! first time it faults ([`wait_patch`]), so that the loop runs natively.
//! The exceptions handled are counted by kind, in an info line of the log.
//! (JLVI : porté de larpcity 491a9eb2, #4581.)
//!
//! The decoding, the bit-field arithmetic and the loop's arithmetic touch no
//! Windows interface; the rest is compiled for Windows only.
//!
//! `insertq` with immediates is not emulated past its first execution at a
//! site: it becomes a call to native code ([`insertq_thunk`]).
//! (JLVI : porté de larpcity d540178c, #5559/#5616.)
//!
//! The zeroing routine's other loop, of 15 bytes (`mov rax, cur; add cur,
//! 40h; clzero; cmp cur, end; jb`), is done whole in one exception and
//! patched at its first fault into a call to a thunk; [`native::thunk_for`]
//! tells the load-time rewriter what each console instruction the title
//! holds becomes ([`native`]). (JLVI, natif-instructions, 12/12.)
//!
//! JLVI (natif-chargement): the sites the image's code reaches from the
//! functions it declares are rewritten at load ([`eager`]), with
//! natif-instructions' native forms and thunks, so that most of them never
//! fault at all; this handler keeps the rest.

mod eager;
mod insertq_thunk;
#[cfg(windows)]
pub(crate) use eager::rewrite_at_load;

/// (JLVI natif-verif, 12/12) The verification of this module against
/// reference models of AMD's manuals, on the host processor.
#[cfg(all(test, windows, target_arch = "x86_64"))]
mod verif;

use iced_x86::{Code, Decoder, DecoderError, DecoderOptions, OpKind, Register};
#[cfg(windows)]
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
#[cfg(windows)]
use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, FlushInstructionCache, M128A};
#[cfg(windows)]
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE,
    PAGE_EXECUTE_WRITECOPY, PAGE_GUARD, PAGE_NOCACHE, PAGE_READONLY, PAGE_READWRITE,
    PAGE_WRITECOMBINE, PAGE_WRITECOPY, VirtualProtect, VirtualQuery,
};
#[cfg(windows)]
use windows_sys::Win32::System::Performance::QueryPerformanceCounter;
#[cfg(windows)]
use windows_sys::Win32::System::Threading::{
    FlushProcessWriteBuffers, GetCurrentProcess, GetCurrentProcessorNumber,
};

/// (JLVI : porté de larpcity 491a9eb2, #4581.)
mod wait_patch;

/// What the load-time rewriter ([`eager`]) makes of the title's console
/// instructions ([`native::thunk_for`], [`native::rewrite_in`]), and the
/// 15-byte `clzero` loop made native. (JLVI, natif-instructions, 12/12.)
mod native;
#[cfg(windows)]
pub(crate) use wait_patch::configure as configure_waits;

/// The host's page size: the faulting instruction's page is readable, the
/// next one need not be.
const PAGE: u64 = 0x1000;
/// The line `clzero` zeroes.
const LINE: u64 = 64;
/// The bytes decoded at `Rip`: the zeroing loop's four instructions at their
/// longest (15 bytes each).
const WINDOW: usize = 64;
/// The most bytes one exception zeroes in a loop; the loop resumes with the
/// next exception.
const ZERO_BUDGET: u64 = 1 << 30;
/// The answers a remembered region gives before it is forgotten, so that a
/// region freed or protected meanwhile does not stay writable for long.
const REGION_USES: u32 = 4096;
/// The lengths a `clwb` with a memory operand can have.
const CLWB_LEN: std::ops::RangeInclusive<u64> = 4..=15;
/// The bytes left in the faulting instruction's page from which the caller
/// tells a `clwb` (it reads no further than the page).
const CALLER_READS: u64 = 15;
/// The emulated count from which every power of two is reported, by kind.
/// JLVI: 1 << 10 (vodka: 1 << 16, at debug), so that a run whose waits are
/// patched still logs the exceptions left; about twenty lines a run.
const REPORT_FROM: u64 = 1 << 10;

/// The arithmetic flags in RFLAGS.
const CF: u32 = 1 << 0;
const PF: u32 = 1 << 2;
const AF: u32 = 1 << 4;
const ZF: u32 = 1 << 6;
const SF: u32 = 1 << 7;
const OF: u32 = 1 << 11;
const ARITHMETIC: u32 = CF | PF | AF | ZF | SF | OF;

/// The instructions handled, by what they do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    /// `clzero`; with an address-size prefix the address is EAX.
    Clzero {
        addr32: bool,
    },
    /// The title's zeroing loop at `Rip`: `clzero` (64-bit address), `add rax,
    /// 40h`, `cmp rax, limit`, `jb` back to the `clzero`. `limit` is a general
    /// register's number.
    ZeroLoop {
        limit: usize,
    },
    /// The title's other zeroing loop, from its `clzero` at `Rip`: `head: mov
    /// rax, cur; add cur, 40h; clzero; cmp cur, end; jb head` ([`native::loop15`]).
    /// `cur` and `end` are general registers' numbers. (JLVI, natif-instructions.)
    ZeroLoop15 {
        cur: usize,
        end: usize,
    },
    Rdpru,
    /// `rdpid`, into the general register of this number.
    Rdpid {
        reg: usize,
    },
    Monitorx,
    Mwaitx,
    /// `clwb`. `plain`: encoded as the caller's own handling knows it (`66`,
    /// a REX prefix or none, `0F AE`).
    Clwb {
        plain: bool,
    },
    /// SSE4a `extrq` on XMM register `dst`.
    Extrq {
        dst: usize,
        field: Field,
    },
    /// SSE4a `insertq` of XMM register `src`'s low bits into `dst`.
    Insertq {
        dst: usize,
        src: usize,
        field: Field,
    },
    /// A short jump where an instruction faulted: another thread put it over
    /// a `clwb` ([`jump_over`]) after this one faulted on it, so the thread
    /// resumes at the same address. Only the jump that function writes
    /// counts: two bytes, to the end of an instruction a `clwb` can be.
    Replaced,
    /// What [`wait_patch::patch_wait`] writes over a `monitorx` (or,
    /// `mwaitx`: true, an `mwaitx`) where an instruction faulted: as
    /// [`Op::Replaced`], another thread patched it after this one faulted on
    /// it. (JLVI : porté de larpcity 11b82f72, #4581.)
    Patched {
        mwaitx: bool,
    },
}

/// Where an `extrq` or `insertq` takes its field's length and index from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    /// The two immediates, length first.
    Immediate { len: u8, index: u8 },
    /// The source register: its low quadword for `extrq`, its high one for
    /// `insertq` (see [`field_of`]).
    Register(usize),
}

impl Op {
    /// The name in the log, and the bit that says it was logged once.
    fn kind(self) -> (&'static str, u32) {
        match self {
            Op::Clzero { .. } => ("clzero", 1 << 0),
            Op::ZeroLoop { .. } => ("clzero loop", 1 << 1),
            Op::Rdpru => ("rdpru", 1 << 2),
            Op::Rdpid { .. } => ("rdpid", 1 << 3),
            Op::Monitorx => ("monitorx", 1 << 4),
            Op::Mwaitx => ("mwaitx", 1 << 5),
            Op::Clwb { .. } => ("clwb", 1 << 6),
            Op::Extrq { .. } => ("extrq", 1 << 7),
            Op::Insertq { .. } => ("insertq", 1 << 8),
            Op::Replaced => ("replaced clwb", 1 << 9),
            Op::Patched { .. } => ("patched wait", 1 << 10),
            Op::ZeroLoop15 { .. } => ("clzero loop15", 1 << 11),
        }
    }

    /// The counter of [`KINDS`] its exceptions add to: a resumed patch
    /// counts as its instruction's. (JLVI : larpcity 11b82f72 compte
    /// `clzero`, `monitorx`, `mwaitx` et `other` ; ici `other` est détaillé.)
    fn tally(self) -> usize {
        match self {
            Op::Clzero { .. } | Op::ZeroLoop { .. } | Op::ZeroLoop15 { .. } => 0,
            Op::Monitorx | Op::Patched { mwaitx: false } => 1,
            Op::Mwaitx | Op::Patched { mwaitx: true } => 2,
            Op::Clwb { .. } | Op::Replaced => 3,
            Op::Insertq { .. } => 4,
            Op::Extrq { .. } => 5,
            Op::Rdpid { .. } => 6,
            Op::Rdpru => 7,
        }
    }
}

/// The names of the counters [`Op::tally`] picks, as the log names them.
const KINDS: [&str; 8] = [
    "clzero", "monitorx", "mwaitx", "clwb", "insertq", "extrq", "rdpid", "rdpru",
];

/// What the bytes at an address are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Decoded {
    /// None: nothing of this module's.
    op: Option<Op>,
    /// The address after the instruction, or after the loop's `jb`.
    next: u64,
    /// The bytes ended before the answer was certain: the instruction at
    /// the address, or the loop that may follow a `clzero`, runs past them.
    short: bool,
}

/// What the bytes at `ip` are, decoded in 64-bit mode.
fn classify(bytes: &[u8], ip: u64) -> Decoded {
    let mut decoder = Decoder::with_ip(64, bytes, ip, DecoderOptions::NONE);
    let ins = decoder.decode();
    let short = decoder.last_error() == DecoderError::NoMoreBytes;
    let next = ins.next_ip();
    let xmm = |i: u32| xmm_number(ins.op_register(i));
    let op = match ins.code() {
        Code::Clzeroq => match zero_loop(&mut decoder, ip) {
            Tail::Loop { limit, end } => {
                return Decoded {
                    op: Some(Op::ZeroLoop { limit }),
                    next: end,
                    short: false,
                };
            }
            Tail::Not => Some(Op::Clzero { addr32: false }),
            Tail::Short => {
                return Decoded {
                    op: Some(Op::Clzero { addr32: false }),
                    next,
                    short: true,
                };
            }
        },
        Code::Clzerod => Some(Op::Clzero { addr32: true }),
        Code::Rdpru => Some(Op::Rdpru),
        Code::Rdpid_r64 => gpr_number(ins.op0_register()).map(|reg| Op::Rdpid { reg }),
        Code::Monitorxq | Code::Monitorxd => Some(Op::Monitorx),
        Code::Mwaitx => Some(Op::Mwaitx),
        Code::Clwb_m8 if ins.op0_kind() == OpKind::Memory => Some(Op::Clwb {
            plain: matches!(
                bytes,
                [0x66, 0x0f, 0xae, ..] | [0x66, 0x40..=0x4f, 0x0f, 0xae, ..]
            ),
        }),
        Code::Extrq_xmm_imm8_imm8 => xmm(0).map(|dst| Op::Extrq {
            dst,
            field: Field::Immediate {
                len: ins.immediate8(),
                index: ins.immediate8_2nd(),
            },
        }),
        Code::Extrq_xmm_xmm => match (xmm(0), xmm(1)) {
            (Some(dst), Some(src)) => Some(Op::Extrq {
                dst,
                field: Field::Register(src),
            }),
            _ => None,
        },
        Code::Insertq_xmm_xmm_imm8_imm8 => match (xmm(0), xmm(1)) {
            (Some(dst), Some(src)) => Some(Op::Insertq {
                dst,
                src,
                field: Field::Immediate {
                    len: ins.immediate8(),
                    index: ins.immediate8_2nd(),
                },
            }),
            _ => None,
        },
        Code::Insertq_xmm_xmm => match (xmm(0), xmm(1)) {
            (Some(dst), Some(src)) => Some(Op::Insertq {
                dst,
                src,
                field: Field::Register(src),
            }),
            _ => None,
        },
        Code::Jmp_rel8_64
            if ins.len() == 2 && CLWB_LEN.contains(&ins.near_branch_target().wrapping_sub(ip)) =>
        {
            Some(Op::Replaced)
        }
        // Neither faults: only a patch made after the fault puts them there.
        // (JLVI : porté de larpcity 11b82f72, #4581.)
        _ if bytes.starts_with(&wait_patch::MONITORX_PATCHED) => Some(Op::Patched { mwaitx: false }),
        _ if bytes.starts_with(&wait_patch::MWAITX_PATCHED) => Some(Op::Patched { mwaitx: true }),
        _ => None,
    };
    Decoded { op, next, short }
}

/// What follows a `clzero`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tail {
    /// The zeroing loop, with its limit register's number and the address
    /// after its `jb`.
    Loop {
        limit: usize,
        end: u64,
    },
    Not,
    /// The bytes end before the loop could be told from other code.
    Short,
}

/// Whether the instructions after the `clzero` at `at` (the decoder is past
/// it) are the rest of the zeroing loop.
fn zero_loop(decoder: &mut Decoder<'_>, at: u64) -> Tail {
    // Each step decodes one instruction and checks it; the bytes running out
    // at any step leave the answer open.
    let mut next = || {
        let ins = decoder.decode();
        (decoder.last_error() != DecoderError::NoMoreBytes).then_some(ins)
    };
    let Some(add) = next() else {
        return Tail::Short;
    };
    let adds = matches!(
        add.code(),
        Code::Add_rm64_imm8 | Code::Add_rm64_imm32 | Code::Add_RAX_imm32
    ) && add.op0_kind() == OpKind::Register
        && add.op0_register() == Register::RAX
        && add.try_immediate(1).is_ok_and(|v| v == LINE);
    if !adds {
        return Tail::Not;
    }
    let Some(cmp) = next() else {
        return Tail::Short;
    };
    let limit = match cmp.code() {
        Code::Cmp_rm64_r64 | Code::Cmp_r64_rm64
            if cmp.op0_kind() == OpKind::Register
                && cmp.op1_kind() == OpKind::Register
                && cmp.op0_register() == Register::RAX
                && cmp.op1_register() != Register::RAX =>
        {
            gpr_number(cmp.op1_register())
        }
        _ => None,
    };
    let Some(limit) = limit else { return Tail::Not };
    let Some(jb) = next() else { return Tail::Short };
    if matches!(jb.code(), Code::Jb_rel8_64 | Code::Jb_rel32_64) && jb.near_branch_target() == at {
        Tail::Loop {
            limit,
            end: jb.next_ip(),
        }
    } else {
        Tail::Not
    }
}

/// A 64-bit general register's number in the encoding (RAX 0 to R15 15).
fn gpr_number(reg: Register) -> Option<usize> {
    reg.is_gpr64().then(|| reg.number())
}

/// An XMM register's number, for the 16 a context holds.
fn xmm_number(reg: Register) -> Option<usize> {
    (reg.is_xmm() && reg.number() < 16).then(|| reg.number())
}

/// The mask of a field of this length (six bits; 0 means 64).
fn field_mask(len: u8) -> u64 {
    match len & 63 {
        0 => u64::MAX,
        n => (1 << n) - 1,
    }
}

/// `extrq`: the field of `value` at `index`, moved down to bit 0 and
/// zero-extended. A field that runs past bit 63 gives the bits up to 63.
fn extrq(value: u64, len: u8, index: u8) -> u64 {
    (value >> (index & 63)) & field_mask(len)
}

/// `insertq`: `dst` with its field at `index` replaced by the low bits of
/// `src`. The bits of a field that would run past bit 63 are dropped.
fn insertq(dst: u64, src: u64, len: u8, index: u8) -> u64 {
    let mask = field_mask(len);
    let at = index & 63;
    (dst & !(mask << at)) | ((src & mask) << at)
}

/// A field's length and index as a register holds them: bits 5:0 and 13:8
/// of the quadword (`extrq`'s source's low one, `insertq`'s source's high
/// one).
fn field_of(control: u64) -> (u8, u8) {
    ((control & 63) as u8, ((control >> 8) & 63) as u8)
}

/// The arithmetic flags of `cmp a, b` (of `a - b`).
fn cmp_flags(a: u64, b: u64) -> u32 {
    let r = a.wrapping_sub(b);
    let mut flags = 0;
    if a < b {
        flags |= CF;
    }
    if (r as u8).count_ones().is_multiple_of(2) {
        flags |= PF;
    }
    if (a ^ b ^ r) & 0x10 != 0 {
        flags |= AF;
    }
    if r == 0 {
        flags |= ZF;
    }
    if r >> 63 != 0 {
        flags |= SF;
    }
    if ((a ^ b) & (a ^ r)) >> 63 != 0 {
        flags |= OF;
    }
    flags
}

/// A stretch of the zeroing loop's iterations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Run {
    /// Iterations run, 1 or more.
    iterations: u64,
    /// RAX after them.
    rax: u64,
    /// The arithmetic flags of the last one's `cmp`.
    flags: u32,
    /// That `cmp` found RAX below the limit: the loop goes on.
    more: bool,
}

/// The loop's next iterations from `rax`, `max` (1 or more) at most, as the
/// processor runs them: iteration k zeroes the line of `rax + 64k`, then
/// compares `rax + 64(k + 1)` with `limit`, going on while it is below. The
/// lines zeroed are the `iterations` lines from `rax`'s.
fn zero_loop_run(rax: u64, limit: u64, max: u64) -> Run {
    let start = u128::from(rax);
    let line = u128::from(LINE);
    // The iteration whose `cmp` first finds RAX not below, counted without
    // wrapping. RAX cannot wrap before it (a wrap passes every limit), only
    // at it: then the wrapped value is compared, as the processor does, and
    // the loop may go on from there.
    let until_end = (u128::from(limit).saturating_sub(start))
        .div_ceil(line)
        .max(1);
    let iterations = until_end.min(u128::from(max.max(1)));
    let after = (start + line * iterations) as u64;
    Run {
        iterations: iterations as u64,
        rax: after,
        flags: cmp_flags(after, limit),
        more: after < limit,
    }
}

/// Writable regions Windows named, remembered by a thread.
#[derive(Debug, Clone, Copy)]
struct Regions {
    /// Start, end, answers left (0: the slot is empty).
    slots: [(u64, u64, u32); 4],
    /// The slot the next region takes.
    next: usize,
}

impl Regions {
    const EMPTY: Regions = Regions {
        slots: [(0, 0, 0); 4],
        next: 0,
    };

    /// The end of a remembered region that holds `at`; each answer is one of
    /// the region's [`REGION_USES`].
    fn find(&mut self, at: u64) -> Option<u64> {
        let slot = self
            .slots
            .iter_mut()
            .find(|(start, end, uses)| *uses > 0 && *start <= at && at < *end)?;
        slot.2 -= 1;
        Some(slot.1)
    }

    fn remember(&mut self, start: u64, end: u64) {
        let i = self
            .slots
            .iter()
            .position(|s| s.2 == 0)
            .unwrap_or(self.next % self.slots.len());
        if let Some(slot) = self.slots.get_mut(i) {
            *slot = (start, end, REGION_USES);
        }
        self.next = (i + 1) % self.slots.len();
    }
}

/// How many reads of an `Answers` slot before re-checking Windows (larpcity #4362).
const ANSWER_USES: u32 = 4096;

/// Answers Windows gave a thread about the page after an instruction's: the
/// instruction's address, whether that page is readable, and remaining uses.
#[derive(Debug, Clone, Copy)]
struct Answers {
    slots: [Option<(u64, bool, u32)>; 4],
    next: usize,
}

impl Answers {
    const EMPTY: Answers = Answers {
        slots: [None; 4],
        next: 0,
    };

    fn get(&mut self, at: u64) -> Option<bool> {
        for slot in &mut self.slots {
            if let Some((a, readable, uses)) = slot
                && *a == at
                && *uses > 0
            {
                *uses -= 1;
                return Some(*readable);
            }
        }
        None
    }

    fn put(&mut self, at: u64, readable: bool) {
        let i = self.next % self.slots.len();
        if let Some(slot) = self.slots.get_mut(i) {
            *slot = Some((at, readable, ANSWER_USES));
        }
        self.next = (i + 1) % self.slots.len();
    }
}

#[cfg(windows)]
thread_local! {
    static REGIONS: std::cell::Cell<Regions> = const { std::cell::Cell::new(Regions::EMPTY) };
    static ANSWERS: std::cell::Cell<Answers> = const { std::cell::Cell::new(Answers::EMPTY) };
    /// The last run of resident, writable pages [`resident_writable_end`]
    /// found (start, end, answers left as a region's [`REGION_USES`]).
    /// Kept apart from [`REGIONS`]: a run is at most [`RESIDENT_ASK`] pages,
    /// and a large zeroing loop walks many of them, which would push the
    /// thread's whole regions out. (JLVI : porté de larpcity 20517945, #4991.)
    static RUN: std::cell::Cell<(u64, u64, u32)> = const { std::cell::Cell::new((0, 0, 0)) };
}

/// Exceptions handled (diagnostics).
#[cfg(windows)]
static EMULATED: AtomicU64 = AtomicU64::new(0);
/// Exceptions handled, by [`Op::tally`] (diagnostics).
/// (JLVI : porté de larpcity 11b82f72, #4581.)
#[cfg(windows)]
static BY_KIND: [AtomicU64; KINDS.len()] = [const { AtomicU64::new(0) }; KINDS.len()];
/// Questions to Windows about memory (diagnostics).
#[cfg(windows)]
static QUERIES: AtomicU64 = AtomicU64::new(0);
/// `QueryWorkingSetEx` answers that gave a resident writable run, so no
/// `VirtualQuery` was asked (diagnostics). (JLVI : porté de larpcity
/// 20517945, #4991.)
#[cfg(windows)]
static RESIDENT_ANSWERS: AtomicU64 = AtomicU64::new(0);
/// `QueryWorkingSetEx` answers that did not, so `writable_end` went on to
/// `VirtualQuery` (diagnostics).
#[cfg(windows)]
static RESIDENT_MISSES: AtomicU64 = AtomicU64::new(0);
/// Bytes the zeroing loops zeroed (diagnostics).
#[cfg(windows)]
static ZEROED: AtomicU64 = AtomicU64::new(0);
/// The kinds of [`Op`] logged once, by [`Op::kind`]'s bits.
#[cfg(windows)]
static LOGGED: AtomicU32 = AtomicU32::new(0);
/// A thread is replacing a `clwb` (see [`jump_over`]) or an `insertq`
/// ([`insertq_thunk`]).
#[cfg(windows)]
static REPLACING: AtomicBool = AtomicBool::new(false);

/// The switch that keeps sites rewritten where they first fault once the
/// pass at load succeeded (JLVI 0.6).
const AT_RUNTIME: &str = "LARP_PATCH_AT_RUNTIME";

/// Whether a site may still be rewritten where it faults while the title
/// runs (an `insertq` made a call, a wait patched, a 15-byte `clzero` loop
/// made a call, a `clwb` jumped over). On until the pass at load
/// ([`eager`]) succeeds; then off unless [`AT_RUNTIME`] says on. (JLVI 0.6,
/// after natif-verif: even in three steps, `write_live`, rewriting code
/// other threads run kept a residual risk on this host, 4 torn runs in
/// 240 000 under 12 threads; the pass at load rewrites the title's 33 sites
/// before any of its code runs, so a site that still faults is only
/// emulated, right and a little slower, never rewritten in play.)
#[cfg(windows)]
static PATCH_AT_RUNTIME: AtomicBool = AtomicBool::new(true);

/// Whether sites are rewritten where they first fault (see
/// [`PATCH_AT_RUNTIME`]); the `native:` line says it (`runtime_patch`).
#[cfg(windows)]
pub(crate) fn patch_at_runtime() -> bool {
    PATCH_AT_RUNTIME.load(Relaxed)
}

/// The pass at load rewrote an image's sites (from a scan or the saved
/// list): from now on no site is rewritten where it faults, unless
/// `LARP_PATCH_AT_RUNTIME=1`. Returns whether rewriting at runtime stays on.
#[cfg(windows)]
pub(crate) fn pass_at_load_succeeded() -> bool {
    let keep = larp_core::switch::on(AT_RUNTIME);
    if !keep {
        PATCH_AT_RUNTIME.store(false, Relaxed);
    }
    keep
}

/// Reads this module's switches; call once before running title code.
/// (JLVI : porté de larpcity d540178c, #5559/#5616.)
#[cfg(windows)]
pub(crate) fn configure() {
    insertq_thunk::configure();
    // JLVI (natif-instructions) : lit LARP_PATCH_NATIVE.
    native::configure();
}

/// Sites of title code rewritten where they first faulted (an `insertq` made
/// a call, a `monitorx` or `mwaitx` patched, a 15-byte `clzero` loop made a
/// call), for the `native:` line (`crate::native_stats`). (JLVI,
/// natif-compteur and natif-instructions.)
#[cfg(windows)]
pub(crate) fn patched_on_first_use() -> u64 {
    wait_patch::sites().0 + insertq_thunk::patched() + native::sites().0
}

/// Does the work of the instruction at `ctx.Rip` if it is one the console's
/// processor has and this one may lack. Returns -1
/// (`EXCEPTION_CONTINUE_EXECUTION`) when it did, `ctx` then holding the
/// state the instruction would have left; 0 when it did not, `ctx`
/// unchanged.
///
/// # Safety
/// `ctx` is the faulting thread's context, from the exception being dispatched.
#[cfg(windows)]
pub(crate) unsafe fn emulate(ctx: &mut CONTEXT) -> i32 {
    let rip = ctx.Rip;
    let mut bytes = [0u8; WINDOW];
    let room = (PAGE - (rip & (PAGE - 1))).min(WINDOW as u64) as usize;
    // SAFETY: `room` bytes from `Rip` stay inside its page, which the
    // processor fetched the instruction from.
    unsafe { std::ptr::copy_nonoverlapping(rip as *const u8, bytes.as_mut_ptr(), room) };
    let mut avail = room;
    let mut decoded = classify(bytes.get(..room).unwrap_or(&[]), rip);
    if decoded.short && room < WINDOW && next_page_readable(rip) {
        // SAFETY: the rest of the window lies in the page after `Rip`'s,
        // which Windows said is readable.
        unsafe { std::ptr::copy_nonoverlapping(rip as *const u8, bytes.as_mut_ptr(), WINDOW) };
        avail = WINDOW;
        decoded = classify(&bytes, rip);
    }
    // An `insertq`, or a 15-byte `clzero` loop, this thread faulted on became
    // a call meanwhile: run it again. JLVI (natif-verif, 12/12): asked
    // whatever the bytes decoded to, not only when they did not decode.
    // Bytes read while another thread replaced the site may mix old and new
    // ones, and a mix can decode as another `insertq` (same registers, other
    // immediates: see
    // `verif_torn_read_of_a_site_being_patched_is_resumed_not_emulated`),
    // which emulated would corrupt the destination without a trace. A site
    // is marked before its bytes change, and asked after they were read, so
    // a mixed read always finds it marked; resumed, the thread runs the call
    // (or, if the replacement failed, faults once more on the instruction).
    // (JLVI : porté de larpcity d540178c, #5559/#5616 ; natif-instructions :
    // de même pour la boucle `clzero` de 15 octets.)
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
    if insertq_thunk::resumes(rip) || native::resumes(rip) {
        return -1;
    }
    let Some(mut op) = decoded.op else {
        // A wait it faulted on was being patched: run it again.
        // (JLVI : porté de larpcity 3d84911a, #4581.)
        return if wait_patch::retries(rip) { -1 } else { 0 };
    };
    let mut next = decoded.next;
    // JLVI (natif-instructions) : un `clzero` hors de la boucle de 12 octets
    // peut être celui de la boucle de 15 octets, dont la tête précède `Rip` :
    // les octets d'avant, dans sa page, la prouvent ; la boucle entière est
    // alors faite en une exception, et corrigée à sa première faute.
    let mut native_done = false;
    if op == (Op::Clzero { addr32: false }) && !decoded.short {
        let mut head = [0u8; native::BEFORE];
        let back = ((rip & (PAGE - 1)) as usize).min(native::BEFORE);
        // SAFETY: `back` bytes before `Rip`, inside its page, which the
        // processor fetched the instruction from.
        unsafe {
            std::ptr::copy_nonoverlapping((rip - back as u64) as *const u8, head.as_mut_ptr(), back)
        };
        let (before, after) = (
            head.get(..back).unwrap_or(&[]),
            bytes.get(..avail).unwrap_or(&[]),
        );
        if let Some(l) = native::loop15(before, after, rip) {
            op = Op::ZeroLoop15 { cur: l.cur, end: l.end };
            next = l.next;
            // SAFETY: `Rip` is the instruction the processor ran; `before`
            // and `after` are its bytes. Patched, the thread runs the call
            // now at `Rip`.
            // (JLVI 0.6: not once the pass at load succeeded, `patch_at_runtime`.)
            native_done = patch_at_runtime() && unsafe { native::first_fault(before, after, rip) };
        }
    }
    // SAFETY: forwarded from the caller.
    if !native_done && !unsafe { apply(ctx, op, next) } {
        return 0;
    }
    let (name, bit) = op.kind();
    if LOGGED.fetch_or(bit, Relaxed) & bit == 0 {
        tracing::debug!(
            at = format_args!("{rip:#x}"),
            "console instruction: emulating {name}"
        );
    }
    if let Some(kind) = BY_KIND.get(op.tally()) {
        kind.fetch_add(1, Relaxed);
    }
    let count = EMULATED.fetch_add(1, Relaxed) + 1;
    if count >= REPORT_FROM && count.is_power_of_two() {
        let (thunk_aligned, thunk_unaligned) = clzero_thunk_stats();
        let kind = |i: usize| BY_KIND.get(i).map_or(0, |k| k.load(Relaxed));
        let (wait_sites_patched, wait_sites_refused, wait_sites_full) = wait_patch::sites();
        let (loop15_sites_patched, loop15_sites_refused) = native::sites();
        // JLVI : au niveau info (debug chez larpcity 11b82f72 et a02c3003), pour
        // lire dans le journal d'une version normale les exceptions restantes
        // par type ; les champs suivent l'ordre de `KINDS`.
        tracing::info!(
            emulated = count,
            clzero = kind(0),
            monitorx = kind(1),
            mwaitx = kind(2),
            clwb = kind(3),
            insertq = kind(4),
            extrq = kind(5),
            rdpid = kind(6),
            rdpru = kind(7),
            wait_sites_patched,
            wait_sites_refused,
            wait_sites_full,
            loop15_sites_patched,
            loop15_sites_refused,
            memory_queries = QUERIES.load(Relaxed),
            resident_answers = RESIDENT_ANSWERS.load(Relaxed),
            resident_misses = RESIDENT_MISSES.load(Relaxed),
            zeroed_mib = ZEROED.load(Relaxed) >> 20,
            thunk_aligned,
            thunk_unaligned,
            "console instructions"
        );
    }
    -1
}

/// Does `op`'s work on `ctx`, `next` the address after it. False when it
/// cannot be done (memory that may not be written), `ctx` then unchanged.
///
/// # Safety
/// As [`emulate`].
#[cfg(windows)]
unsafe fn apply(ctx: &mut CONTEXT, op: Op, next: u64) -> bool {
    match op {
        Op::Clzero { addr32 } => {
            let address = if addr32 {
                ctx.Rax & 0xffff_ffff
            } else {
                ctx.Rax
            };
            let line = address & !(LINE - 1);
            if writable_end(line).is_none() {
                return false;
            }
            // SAFETY: the line lies in a region Windows said is writable
            // (lines are aligned, regions are whole pages).
            unsafe { std::ptr::write_bytes(line as *mut u8, 0, LINE as usize) };
        }
        Op::ZeroLoop { limit } => {
            let Some(limit) = gpr(ctx, limit).map(|r| *r) else {
                return false;
            };
            // SAFETY: forwarded from the caller.
            return unsafe { zero(ctx, limit, next) };
        }
        // SAFETY: forwarded from the caller. (JLVI, natif-instructions.)
        Op::ZeroLoop15 { cur, end } => return unsafe { zero15(ctx, cur, end, next) },
        Op::Rdpru => {
            // MPERF and APERF; any other register reads as zero.
            let value = if ctx.Rcx as u32 <= 1 {
                let mut count = 0i64;
                // SAFETY: writes the counter to a local.
                unsafe { QueryPerformanceCounter(&mut count) };
                count as u64
            } else {
                0
            };
            ctx.Rax = value & 0xffff_ffff;
            ctx.Rdx = value >> 32;
        }
        Op::Rdpid { reg } => {
            // SAFETY: no arguments; reads the thread's processor number.
            let processor = unsafe { GetCurrentProcessorNumber() };
            let Some(r) = gpr(ctx, reg) else { return false };
            *r = u64::from(processor);
        }
        Op::Monitorx | Op::Mwaitx => {
            // SAFETY: the instruction's bytes, which the processor fetched.
            // (JLVI : porté de larpcity 11b82f72, #4581 ; JLVI 0.6 : pas une
            // fois la passe au chargement réussie, `patch_at_runtime`.)
            if patch_at_runtime() {
                unsafe { wait_patch::patch_wait(ctx.Rip, op) };
            }
            // This time it is done here, as before: the patch's work.
            if op == Op::Mwaitx {
                std::hint::spin_loop();
            }
        }
        Op::Clwb { plain } => {
            let len = next.saturating_sub(ctx.Rip) as usize;
            // SAFETY: the instruction's bytes, which the processor fetched.
            // (JLVI 0.6: not once the pass at load succeeded.)
            let replaced = patch_at_runtime() && unsafe { jump_over(ctx.Rip, len) };
            // One that stays faults at every execution, and the title
            // writes whole buffers back with a loop of them: the caller
            // does such a loop in one exception, so it is left to the
            // caller wherever the caller knows it: in its plain encoding,
            // with enough of the page left for the caller to read.
            if !replaced && plain && PAGE - (ctx.Rip & (PAGE - 1)) >= CALLER_READS {
                return false;
            }
        }
        Op::Extrq { dst, field } => {
            // SAFETY: an exception's context carries the XMM registers.
            let xmm = unsafe { &mut ctx.Anonymous.FltSave.XmmRegisters };
            let (len, index) = match field {
                Field::Immediate { len, index } => (len, index),
                Field::Register(src) => match xmm.get(src) {
                    Some(s) => field_of(s.Low),
                    None => return false,
                },
            };
            let Some(d) = xmm.get_mut(dst) else {
                return false;
            };
            *d = M128A {
                Low: extrq(d.Low, len, index),
                High: 0,
            };
        }
        Op::Insertq { dst, src, field } => {
            if let Field::Immediate { len, index } = field
                && patch_at_runtime()
            {
                // SAFETY: the instruction the processor ran, ending at `next`.
                // (JLVI : porté de larpcity d540178c, #5559/#5616 ; JLVI 0.6 :
                // pas une fois la passe au chargement réussie.)
                unsafe { insertq_thunk::patch(ctx.Rip, next, dst, src, len, index) };
            }
            // SAFETY: as above.
            let xmm = unsafe { &mut ctx.Anonymous.FltSave.XmmRegisters };
            let Some(&s) = xmm.get(src) else { return false };
            let (len, index) = match field {
                Field::Immediate { len, index } => (len, index),
                Field::Register(_) => field_of(s.High as u64),
            };
            let Some(d) = xmm.get_mut(dst) else {
                return false;
            };
            *d = M128A {
                Low: insertq(d.Low, s.Low, len, index),
                High: 0,
            };
        }
        Op::Replaced => return true,
        // Resumes where it faulted, to run what is there now.
        // (JLVI : porté de larpcity 11b82f72, #4581.)
        Op::Patched { .. } => return wait_patch::patching(),
    }
    ctx.Rip = next;
    true
}

/// The zeroing loop at `ctx.Rip`, `end` the address after its `jb`: runs
/// it to its end, region by region, or until a line that may not be written
/// or [`ZERO_BUDGET`]; then `Rip` stays at the `clzero` and the loop goes on
/// from there (with a fault of the processor's own at a line it may not
/// write). False when not even the first line may be written.
///
/// # Safety
/// As [`emulate`].
#[cfg(windows)]
unsafe fn zero(ctx: &mut CONTEXT, limit: u64, end: u64) -> bool {
    // SAFETY: forwarded from the caller.
    let Some((rax, flags, done)) = (unsafe { zero_lines(ctx.Rax, limit) }) else {
        return false;
    };
    ctx.Rax = rax;
    ctx.EFlags = (ctx.EFlags & !ARITHMETIC) | flags;
    if done {
        ctx.Rip = end;
    }
    true
}

/// The 15-byte zeroing loop from its `clzero` at `ctx.Rip` (`head: mov rax,
/// cur; add cur, 40h; clzero; cmp cur, end; jb head`), `cur` and `end` its
/// registers' numbers, `next` the address after its `jb`: does what the
/// loop does from there, as [`zero`] for the 12-byte one. The line of RAX
/// first; then, while `cur` is below `end`, RAX takes `cur`, `cur` grows by
/// 40h and the line of RAX is zeroed, which is the 12-byte loop's work from
/// RAX = `cur` ([`zero_lines`]). At the end RAX is the last line's address
/// as `mov` set it, `cur` past it, the flags those of the last `cmp`, and
/// `Rip` after the `jb`; stopped short (budget, a line that may not be
/// written), `Rip` stays at the `clzero` with RAX and `cur` as the loop's
/// `mov` and `add` would leave them for the next line (the flags, which the
/// `cmp` after it sets, are dead there). False when not even RAX's line may
/// be written. (JLVI, natif-instructions.)
///
/// # Safety
/// As [`emulate`].
#[cfg(windows)]
unsafe fn zero15(ctx: &mut CONTEXT, cur: usize, end: usize, next: u64) -> bool {
    let (Some(c), Some(limit)) = (gpr(ctx, cur).map(|r| *r), gpr(ctx, end).map(|r| *r)) else {
        return false;
    };
    let line = ctx.Rax & !(LINE - 1);
    if writable_end(line).is_none() {
        return false;
    }
    // SAFETY: the line lies in a region Windows said is writable (lines are
    // aligned, regions are whole pages).
    unsafe { std::ptr::write_bytes(line as *mut u8, 0, LINE as usize) };
    ZEROED.fetch_add(LINE, Relaxed);
    if c >= limit {
        ctx.EFlags = (ctx.EFlags & !ARITHMETIC) | cmp_flags(c, limit);
        ctx.Rip = next;
        return true;
    }
    // SAFETY: forwarded from the caller.
    let (rax, cur_after) = match unsafe { zero_lines(c, limit) } {
        Some((after, flags, true)) => {
            ctx.EFlags = (ctx.EFlags & !ARITHMETIC) | flags;
            ctx.Rip = next;
            (after.wrapping_sub(LINE), after)
        }
        // The next line, at `after` (or at `c` when not even it may be
        // written), from the `clzero` again.
        Some((after, _, false)) => (after, after.wrapping_add(LINE)),
        None => (c, c.wrapping_add(LINE)),
    };
    ctx.Rax = rax;
    if let Some(r) = gpr(ctx, cur) {
        *r = cur_after;
    }
    true
}

/// The lines the 12-byte loop zeroes from RAX = `rax` ([`zero_loop_run`]),
/// zeroed region by region, until the loop's end, a line that may not be
/// written or [`ZERO_BUDGET`]: RAX after the iterations done, the flags of
/// the last one's `cmp`, and whether the loop ended. None when not even the
/// first line may be written. (JLVI : extrait de [`zero`] tel quel, pour
/// `zero15`.)
///
/// # Safety
/// As [`emulate`].
#[cfg(windows)]
unsafe fn zero_lines(rax: u64, limit: u64) -> Option<(u64, u32, bool)> {
    let mut rax = rax;
    let mut flags = None;
    let mut zeroed = 0u64;
    let mut done = false;
    while zeroed < ZERO_BUDGET {
        let line = rax & !(LINE - 1);
        let Some(region_end) = writable_end(line) else {
            break;
        };
        let fits = region_end.saturating_sub(line) / LINE;
        let run = zero_loop_run(rax, limit, fits.min((ZERO_BUDGET - zeroed) / LINE));
        let bytes = run.iterations * LINE;
        // SAFETY: `run.iterations` lines from `line`'s, which fit in the
        // writable region that holds it.
        unsafe { std::ptr::write_bytes(line as *mut u8, 0, bytes as usize) };
        zeroed += bytes;
        rax = run.rax;
        flags = Some(run.flags);
        if !run.more {
            done = true;
            break;
        }
    }
    let flags = flags?;
    ZEROED.fetch_add(zeroed, Relaxed);
    Some((rax, flags, done))
}

/// The general register of this number in `ctx`.
#[cfg(windows)]
fn gpr(ctx: &mut CONTEXT, number: usize) -> Option<&mut u64> {
    Some(match number {
        0 => &mut ctx.Rax,
        1 => &mut ctx.Rcx,
        2 => &mut ctx.Rdx,
        3 => &mut ctx.Rbx,
        4 => &mut ctx.Rsp,
        5 => &mut ctx.Rbp,
        6 => &mut ctx.Rsi,
        7 => &mut ctx.Rdi,
        8 => &mut ctx.R8,
        9 => &mut ctx.R9,
        10 => &mut ctx.R10,
        11 => &mut ctx.R11,
        12 => &mut ctx.R12,
        13 => &mut ctx.R13,
        14 => &mut ctx.R14,
        15 => &mut ctx.R15,
        _ => return None,
    })
}

/// What Windows says of the region that holds `at`.
#[cfg(windows)]
fn query(at: u64) -> Option<MEMORY_BASIC_INFORMATION> {
    QUERIES.fetch_add(1, Relaxed);
    // SAFETY: the structure is plain data, which VirtualQuery fills.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<MEMORY_BASIC_INFORMATION>();
    // SAFETY: asks about an address, any address, into a local.
    (unsafe { VirtualQuery(at as *const _, &mut info, size) } != 0).then_some(info)
}

/// The end of the writable region that holds `at`, or None if `at` may not
/// be written. Writable includes committed copy-on-write views. Ignore
/// caching modifiers but never a guard page. Asks Windows only when the
/// thread remembers no such region.
#[cfg(windows)]
fn writable_end(at: u64) -> Option<u64> {
    let remembered = REGIONS.try_with(|r| {
        let mut regions = r.get();
        let end = regions.find(at);
        r.set(regions);
        end
    });
    if let Ok(Some(end)) = remembered {
        return Some(end);
    }
    // (JLVI : porté de larpcity 20517945, #4991 ; `LARP_RESIDENT_QUERY=0`
    // asks `VirtualQuery` alone, as before.)
    if resident_query() {
        let in_run = RUN.try_with(|r| {
            let (start, end, uses) = r.get();
            let inside = uses > 0 && start <= at && at < end;
            if inside {
                r.set((start, end, uses - 1));
            }
            inside.then_some(end)
        });
        if let Ok(Some(end)) = in_run {
            return Some(end);
        }
        if let Some(end) = resident_writable_end(at) {
            let _ = RUN.try_with(|r| r.set((at & !(PAGE - 1), end, REGION_USES)));
            return Some(end);
        }
    }
    let info = query(at)?;
    let protect = info.Protect & !(PAGE_NOCACHE | PAGE_WRITECOMBINE);
    if info.State != MEM_COMMIT
        || !matches!(protect, PAGE_READWRITE | PAGE_EXECUTE_READWRITE | PAGE_WRITECOPY | PAGE_EXECUTE_WRITECOPY)
    {
        return None;
    }
    let start = info.BaseAddress as u64;
    let end = start.saturating_add(info.RegionSize as u64);
    let _ = REGIONS.try_with(|r| {
        let mut regions = r.get();
        regions.remember(start, end);
        r.set(regions);
    });
    Some(end)
}

/// Whether the page after the one holding `rip` is readable, asked once per
/// address and thread.
#[cfg(windows)]
fn next_page_readable(rip: u64) -> bool {
    let remembered = ANSWERS.try_with(|a| {
        let mut answers = a.get();
        let readable = answers.get(rip);
        a.set(answers);
        readable
    });
    if let Ok(Some(readable)) = remembered {
        return readable;
    }
    let page = (rip & !(PAGE - 1)).wrapping_add(PAGE);
    let readable = query(page).is_some_and(|info| {
        let readable = [
            PAGE_READONLY,
            PAGE_READWRITE,
            PAGE_WRITECOPY,
            PAGE_EXECUTE_READ,
            PAGE_EXECUTE_READWRITE,
            PAGE_EXECUTE_WRITECOPY,
        ];
        info.State == MEM_COMMIT
            && info.Protect & PAGE_GUARD == 0
            && readable.contains(&(info.Protect & 0xff))
    });
    let _ = ANSWERS.try_with(|a| {
        let mut answers = a.get();
        answers.put(rip, readable);
        a.set(answers);
    });
    readable
}

/// Puts a short jump to the next instruction over the first two bytes of
/// the `len`-byte instruction at `at`, so that a `clwb` there does not fault
/// again. Another thread may be running the same code, so the two bytes
/// change in one atomic store, which it sees whole or not at all (one that
/// faulted before it finds the jump and resumes: [`Op::Replaced`]); that
/// needs them inside one aligned 8-byte word, as they are at seven addresses
/// of eight. One thread replaces at a time, so that each gives the page back
/// the protection it found. False where any of this cannot be had: the
/// instruction is as it was.
///
/// # Safety
/// `len` bytes at `at` are code of the process.
#[cfg(windows)]
unsafe fn jump_over(at: u64, len: usize) -> bool {
    let word = at & !7;
    let shift = 8 * (at - word);
    // `EB rel8`: the displacement counts from the jump's end.
    let Some(Ok(displacement)) = len.checked_sub(2).map(i8::try_from) else {
        return false;
    };
    if shift > 48 {
        return false;
    }
    if REPLACING.swap(true, std::sync::atomic::Ordering::Acquire) {
        return false;
    }
    let jump = (0xeb | u64::from(displacement as u8) << 8) << shift;
    let mask: u64 = 0xffff << shift;
    let mut old = 0;
    // SAFETY: an aligned word of code, made writable while it changes and
    // given its protection back; written by `write_live`, so a thread running
    // the code runs the old instruction, an `int3` it is resumed from, or the
    // jump. (JLVI natif-verif: one atomic store was not enough, see
    // `write_live`.)
    let replaced = unsafe {
        let writable = VirtualProtect(word as *const _, 8, PAGE_EXECUTE_READWRITE, &mut old) != 0;
        if writable {
            let now = u128::from(AtomicU64::from_ptr(word as *mut u64).load(Relaxed));
            let next = (now & !u128::from(mask)) | u128::from(jump);
            let _ = write_live(word as *mut u8, 8, (at - word) as usize, now, next);
            VirtualProtect(word as *const _, 8, old, &mut old);
            FlushInstructionCache(GetCurrentProcess(), at as *const _, 2);
        }
        writable
    };
    REPLACING.store(false, std::sync::atomic::Ordering::Release);
    replaced
}

/// The site [`write_live`] is rewriting, 0 when none.
#[cfg(windows)]
static REWRITING: AtomicU64 = AtomicU64::new(0);
/// The last sites [`write_live`] rewrote, so that a thread stopped on its
/// `int3` whose handler runs late still finds its site.
#[cfg(windows)]
static REWRITTEN: [AtomicU64; 1024] = [const { AtomicU64::new(0) }; 1024];
#[cfg(windows)]
static REWRITTEN_NEXT: AtomicU32 = AtomicU32::new(0);

/// One compare-exchange of the aligned 8 or 16 bytes at `word`: the bytes
/// found there (`now` when it wrote `next`). A span of 8 is the low 8 bytes.
///
/// # Safety
/// `word` is aligned to `width`, mapped and writable.
#[cfg(windows)]
unsafe fn swap_span(word: *mut u8, width: usize, now: u128, next: u128) -> u128 {
    use std::sync::atomic::Ordering::SeqCst;
    if width == 8 {
        // SAFETY: forwarded from the caller.
        let cell = unsafe { AtomicU64::from_ptr(word.cast()) };
        u128::from(
            cell.compare_exchange(now as u64, next as u64, SeqCst, SeqCst)
                .unwrap_or_else(|found| found),
        )
    } else {
        // SAFETY: forwarded from the caller.
        unsafe { std::arch::x86_64::cmpxchg16b(word.cast(), now, next, SeqCst, SeqCst) }
    }
}

/// Writes `next` over `now` in the aligned 8 or 16 bytes at `word`, an
/// instruction starting at `offset` in them, while other threads may be
/// running that instruction. False when the bytes were not `now`.
///
/// JLVI (natif-verif, 12/12): one compare-exchange of the span is atomic
/// for data, not for a processor that is fetching those bytes as code: on
/// this host (i5-12450H) a thread running bytes that another thread changes
/// with one compare-exchange executes a mix of old and new ones, the more
/// so when the instruction boundaries change (one in a hundred to nearly
/// all the calls in `verif_long_cross_modifying_code_on_this_host`; once a
/// patched `insertq` site ran as `F2 41 EE`, `out dx, al`, a privileged
/// instruction fault, in the test that patches sites under 12 threads). As
/// Intel's manual asks of code changed under a running processor, every
/// processor of the process is serialized between the steps
/// (`FlushProcessWriteBuffers`: an interrupt on each, whose return
/// serializes it): first an `int3` over the instruction's first byte, then
/// the rest of the new bytes, then the new first byte. A thread that meets
/// the `int3` meanwhile is resumed at the instruction when the rewrite ends
/// ([`resume_rewritten`]); none can run the old first byte with new ones
/// after it, nor the new first byte with old ones.
///
/// # Safety
/// `word` is aligned to `width` (8 or 16), mapped and writable, and the
/// caller holds `REPLACING` (one rewriter at a time).
#[cfg(windows)]
unsafe fn write_live(word: *mut u8, width: usize, offset: usize, now: u128, next: u128) -> bool {
    use std::sync::atomic::Ordering::{Release, SeqCst};
    let trap = |v: u128| {
        let mut b = v.to_le_bytes();
        b[offset] = 0xCC;
        u128::from_le_bytes(b)
    };
    let at = word as u64 + offset as u64;
    REWRITING.store(at, SeqCst);
    let (first, second) = (trap(now), trap(next));
    // SAFETY: forwarded from the caller; the bytes of a span of 8 above the
    // low 8 are zero in all four values, as `swap_span` reads them.
    let written = unsafe { swap_span(word, width, now, first) } == now;
    if written {
        // SAFETY: as above; `FlushProcessWriteBuffers` takes no argument.
        unsafe {
            FlushProcessWriteBuffers();
            swap_span(word, width, first, second);
            FlushProcessWriteBuffers();
            swap_span(word, width, second, next);
            FlushProcessWriteBuffers();
        }
        let i = REWRITTEN_NEXT.fetch_add(1, Relaxed) as usize % REWRITTEN.len();
        if let Some(slot) = REWRITTEN.get(i) {
            slot.store(at, Release);
        }
    }
    REWRITING.store(0, Release);
    written
}

/// For a breakpoint exception: whether it is the `int3` [`write_live`] puts
/// over the first byte of an instruction it rewrites. If so, waits for the
/// rewrite to end and leaves `ctx` resuming at the instruction, which holds
/// its new bytes. (JLVI natif-verif, 12/12.)
#[cfg(windows)]
pub(crate) fn resume_rewritten(ctx: &mut CONTEXT) -> bool {
    use std::sync::atomic::Ordering::Acquire;
    // Windows reports an `int3` at its address, or after it.
    for at in [ctx.Rip, ctx.Rip.wrapping_sub(1)] {
        let ours = at != 0
            && (REWRITING.load(Acquire) == at || REWRITTEN.iter().any(|s| s.load(Acquire) == at));
        if !ours {
            continue;
        }
        let mut turns = 0u32;
        loop {
            if REWRITING.load(Acquire) == at {
                turns = turns.wrapping_add(1);
                if turns.is_multiple_of(64) {
                    std::thread::yield_now();
                } else {
                    std::hint::spin_loop();
                }
                continue;
            }
            // SAFETY: the first byte of an instruction of the process, which
            // the processor fetched.
            if unsafe { std::ptr::read_volatile(at as *const u8) } != 0xCC {
                ctx.Rip = at;
                return true;
            }
            // `CC` again: another rewrite of the site began (it says so
            // before it writes), or an `int3` of someone else's (a
            // debugger's) is there: theirs.
            if REWRITING.load(Acquire) != at {
                return false;
            }
        }
    }
    false
}

#[cfg(windows)]
const SCN_MEM_EXECUTE: u32 = 0x2000_0000;
#[cfg(windows)]
const ZERO_THUNK_SIZE: usize = 128;
#[cfg(windows)]
const THUNK_STATS_PAGE_OFFSET: usize = 4096;
#[cfg(windows)]
const THUNK_ALIGNED_HITS_OFFSET: usize = 0;
#[cfg(windows)]
const THUNK_UNALIGNED_FALLBACKS_OFFSET: usize = 64;

#[cfg(windows)]
static THUNK_STATS_PAGES: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());

/// Returns `(aligned_hits, unaligned_fallbacks)` recorded across all patched
/// `clzero` zeroing thunks when diagnostic counters are enabled, or `(0, 0)`.
#[cfg(windows)]
pub fn clzero_thunk_stats() -> (u64, u64) {
    let pages = THUNK_STATS_PAGES.lock().unwrap_or_else(|e| e.into_inner());
    let mut aligned = 0u64;
    let mut unaligned = 0u64;
    for &page in pages.iter() {
        unsafe {
            aligned = aligned.saturating_add(
                AtomicU64::from_ptr((page + THUNK_ALIGNED_HITS_OFFSET) as *mut u64).load(Relaxed),
            );
            unaligned = unaligned.saturating_add(
                AtomicU64::from_ptr((page + THUNK_UNALIGNED_FALLBACKS_OFFSET) as *mut u64)
                    .load(Relaxed),
            );
        }
    }
    (aligned, unaligned)
}

/// Whether the host processor natively implements AMD's `CLZERO` instruction
/// (CPUID leaf `0x8000_0008`, EBX bit 0).
#[cfg(windows)]
fn host_has_clzero() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        let max_ext = std::arch::x86_64::__cpuid(0x8000_0000).eax;
        if max_ext < 0x8000_0008 {
            return false;
        }
        let ext = std::arch::x86_64::__cpuid(0x8000_0008);
        ext.ebx & 1 != 0
    }
    #[cfg(not(target_arch = "x86_64"))]
    {
        false
    }
}

/// Whether load-time `clzero` loop patching is enabled (`LARP_PATCH_CLZERO`,
/// on by default when the host CPU lacks `CLZERO`).
#[cfg(windows)]
fn clzero_patch_enabled() -> bool {
    std::env::var_os("LARP_PATCH_CLZERO")
        .and_then(|v| v.into_string().ok())
        .is_none_or(|v| {
            let v = v.trim();
            v != "0" && !v.eq_ignore_ascii_case("off")
        })
}

#[cfg(windows)]
fn clzero_stats_env_enabled() -> bool {
    std::env::var_os("LARP_CLZERO_STATS")
        .and_then(|v| v.into_string().ok())
        .is_some_and(|v| {
            let v = v.trim();
            v == "1"
                || v.eq_ignore_ascii_case("on")
                || v.eq_ignore_ascii_case("true")
                || v.eq_ignore_ascii_case("yes")
        })
}

#[cfg(windows)]
fn clzero_stats_enabled() -> bool {
    cfg!(feature = "diagnostics") || clzero_stats_env_enabled()
}

#[cfg(windows)]
fn maybe_start_clzero_stats_reporter() {
    if !clzero_stats_env_enabled() {
        return;
    }
    static STARTED: std::sync::Once = std::sync::Once::new();
    STARTED.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("clzero-stats".into())
            .spawn(|| {
                let mut last = (0u64, 0u64, 0u64);
                loop {
                    std::thread::sleep(std::time::Duration::from_secs(10));
                    let (aligned, unaligned) = clzero_thunk_stats();
                    let emulated = EMULATED.load(Relaxed);
                    if (aligned, unaligned, emulated) == last {
                        continue;
                    }
                    last = (aligned, unaligned, emulated);
                    let total = aligned.saturating_add(unaligned);
                    let aligned_pct = if total > 0 {
                        (aligned as f64) * 100.0 / (total as f64)
                    } else {
                        0.0
                    };
                    tracing::info!(
                        aligned_hits = aligned,
                        unaligned_fallbacks = unaligned,
                        aligned_pct = format_args!("{aligned_pct:.4}%"),
                        veh_emulated = emulated,
                        veh_queries = QUERIES.load(Relaxed),
                        "clzero thunk stats"
                    );
                }
            });
    });
}

#[cfg(windows)]
fn fill_nops(mut buf: &mut [u8]) {
    const NOPS: [&[u8]; 9] = [
        &[0x90],
        &[0x66, 0x90],
        &[0x0F, 0x1F, 0x00],
        &[0x0F, 0x1F, 0x40, 0x00],
        &[0x0F, 0x1F, 0x44, 0x00, 0x00],
        &[0x66, 0x0F, 0x1F, 0x44, 0x00, 0x00],
        &[0x0F, 0x1F, 0x80, 0x00, 0x00, 0x00, 0x00],
        &[0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00],
        &[0x66, 0x0F, 0x1F, 0x84, 0x00, 0x00, 0x00, 0x00, 0x00],
    ];
    while !buf.is_empty() {
        let n = buf.len().min(NOPS.len());
        buf[..n].copy_from_slice(NOPS[n - 1]);
        buf = &mut buf[n..];
    }
}

#[cfg(windows)]
fn emit_lock_inc_rip(code: &mut Vec<u8>, thunk_offset: usize, counter_off: usize) {
    let next_rip = thunk_offset + code.len() + 8;
    let disp = i32::try_from(counter_off as i64 - next_rip as i64)
        .expect("clzero thunk counter within rip-rel32 reach");
    code.extend_from_slice(&[0xF0, 0x48, 0xFF, 0x05]);
    code.extend_from_slice(&disp.to_le_bytes());
}

/// Builds a leaf native x86-64 zeroing thunk for `Op::ZeroLoop { limit }`
/// (`larpcity/larp#4648`).
#[cfg(windows)]
fn build_zero_loop_thunk(
    limit: u8,
    thunk_offset: usize,
    stats_page_offset: Option<usize>,
) -> Vec<u8> {
    debug_assert!(limit != 0 && limit != 4 && limit < 16);
    let cmp_rex = 0x48u8 | ((limit >> 3) << 2);
    let cmp_modrm = 0xC0u8 | ((limit & 7) << 3);

    let mut code = Vec::with_capacity(112);
    // test al, 0x3f; jnz .unaligned
    code.extend_from_slice(&[0xA8, 0x3F, 0x75, 0x00]);
    let jnz_disp_at = code.len() - 1;

    if let Some(stats_off) = stats_page_offset {
        emit_lock_inc_rip(&mut code, thunk_offset, stats_off + THUNK_ALIGNED_HITS_OFFSET);
    }

    let aligned_start = code.len();
    code.extend_from_slice(&[0x48, 0xC7, 0x00, 0, 0, 0, 0]);
    for off in [8u8, 16, 24, 32, 40, 48, 56] {
        code.extend_from_slice(&[0x48, 0xC7, 0x40, off, 0, 0, 0, 0]);
    }
    code.extend_from_slice(&[0x48, 0x83, 0xC0, 0x40]);
    code.extend_from_slice(&[cmp_rex, 0x39, cmp_modrm]);
    let aligned_rel = (aligned_start as isize) - ((code.len() as isize) + 2);
    code.extend_from_slice(&[0x72, aligned_rel as i8 as u8]);
    code.push(0xC3);

    let unaligned_entry = code.len();
    let jnz_rel = (unaligned_entry as isize) - ((jnz_disp_at as isize) + 1);
    code[jnz_disp_at] = jnz_rel as i8 as u8;
    if let Some(stats_off) = stats_page_offset {
        emit_lock_inc_rip(
            &mut code,
            thunk_offset,
            stats_off + THUNK_UNALIGNED_FALLBACKS_OFFSET,
        );
    }
    let unaligned_loop_start = code.len();
    code.extend_from_slice(&[0x0F, 0x01, 0xFC]);
    code.extend_from_slice(&[0x48, 0x83, 0xC0, 0x40]);
    code.extend_from_slice(&[cmp_rex, 0x39, cmp_modrm]);
    let unaligned_rel = (unaligned_loop_start as isize) - ((code.len() as isize) + 2);
    code.extend_from_slice(&[0x72, unaligned_rel as i8 as u8]);
    code.push(0xC3);

    debug_assert!(code.len() <= ZERO_THUNK_SIZE);
    code
}

#[cfg(windows)]
fn emit_zero_thunks(block: *mut u8, with_stats: bool) -> anyhow::Result<usize> {
    let stats_off = with_stats.then_some(THUNK_STATS_PAGE_OFFSET);
    unsafe {
        std::ptr::write_bytes(block, 0xCC, 4096);
        if with_stats {
            std::ptr::write_bytes(block.add(THUNK_STATS_PAGE_OFFSET), 0, 4096);
        }
    }
    for reg in 1..16u8 {
        if reg == 4 {
            continue;
        }
        let thunk_offset = usize::from(reg) * ZERO_THUNK_SIZE;
        let code = build_zero_loop_thunk(reg, thunk_offset, stats_off);
        unsafe {
            std::ptr::copy_nonoverlapping(code.as_ptr(), block.add(thunk_offset), code.len());
        }
    }
    let mut old = 0;
    if unsafe { VirtualProtect(block as _, 4096, PAGE_EXECUTE_READ, &mut old) } == 0 {
        anyhow::bail!(
            "VirtualProtect(clzero thunks) failed: {}",
            std::io::Error::last_os_error()
        );
    }
    unsafe { FlushInstructionCache(GetCurrentProcess(), block as _, 4096) };
    Ok(block as usize)
}

#[cfg(windows)]
fn find_zero_loops(code: &[u8], at: usize) -> Vec<(usize, usize, u8)> {
    let mut sites = Vec::new();
    let mut i = 0;
    while i + 12 <= code.len() {
        if code[i] == 0x0F && code[i + 1] == 0x01 && code[i + 2] == 0xFC {
            if i > 0 && code[i - 1] == 0x67 {
                i += 3;
                continue;
            }
            let end = (i + WINDOW).min(code.len());
            let ip = (at + i) as u64;
            let decoded = classify(&code[i..end], ip);
            if let Some(Op::ZeroLoop { limit }) = decoded.op {
                let len = (decoded.next - ip) as usize;
                if limit != 0 && limit != 4 && limit < 16 && len >= 5 && i + len <= code.len() {
                    sites.push((i, len, limit as u8));
                    i += len;
                    continue;
                }
            }
        }
        i += 1;
    }
    sites
}

#[cfg(windows)]
fn patch_zero_loop_sites(
    code: &mut [u8],
    at: usize,
    thunks: usize,
    sites: &[(usize, usize, u8)],
) -> anyhow::Result<usize> {
    for &(off, len, limit) in sites {
        let target = thunks + usize::from(limit) * ZERO_THUNK_SIZE;
        let rel = target as i64 - (at + off + 5) as i64;
        let Ok(rel) = i32::try_from(rel) else {
            anyhow::bail!("clzero thunk out of rel32 reach");
        };
        code[off] = 0xE8;
        code[off + 1..off + 5].copy_from_slice(&rel.to_le_bytes());
        fill_nops(&mut code[off + 5..off + len]);
    }
    Ok(sites.len())
}

/// On hosts without native `CLZERO`, rewrites every `clzero` zeroing loop in
/// executable sections of the freshly mapped image into a `call` to a native
/// register-preserving zeroing thunk, eliminating `#UD` VEH traps.
///
/// # Safety
/// `base` is the mapped image described by `info`, and no title code is
/// running in it yet.
#[cfg(windows)]
pub(crate) unsafe fn patch_clzero_loops(
    base: usize,
    info: &larp_pe::ImageInfo,
) -> anyhow::Result<usize> {
    if host_has_clzero() {
        return Ok(0);
    }
    maybe_start_clzero_stats_reporter();
    if !clzero_patch_enabled() {
        return Ok(0);
    }
    let mut section_sites: Vec<(usize, usize, Vec<(usize, usize, u8)>)> = Vec::new();
    for section in info
        .sections
        .iter()
        .filter(|s| s.characteristics & SCN_MEM_EXECUTE != 0)
    {
        let start = base + section.rva as usize;
        let len = section.virtual_size as usize;
        if len < 12 {
            continue;
        }
        let code = unsafe { std::slice::from_raw_parts(start as *const u8, len) };
        let sites = find_zero_loops(code, start);
        if !sites.is_empty() {
            section_sites.push((start, len, sites));
        }
    }
    if section_sites.is_empty() {
        return Ok(0);
    }
    let with_stats = clzero_stats_enabled();
    let block_len = if with_stats { 8192 } else { 4096 };
    let block = crate::tls::near_block(base, info.size_of_image as usize, block_len)?;
    let thunks = emit_zero_thunks(block, with_stats)?;
    if with_stats {
        THUNK_STATS_PAGES
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(thunks + THUNK_STATS_PAGE_OFFSET);
    }
    let mut patched = 0;
    for (start, len, sites) in section_sites {
        let mut old = 0;
        if unsafe { VirtualProtect(start as _, len, PAGE_EXECUTE_READWRITE, &mut old) } == 0 {
            anyhow::bail!(
                "VirtualProtect(clzero code) failed: {}",
                std::io::Error::last_os_error()
            );
        }
        let code = unsafe { std::slice::from_raw_parts_mut(start as *mut u8, len) };
        let res = patch_zero_loop_sites(code, start, thunks, &sites);
        unsafe {
            VirtualProtect(start as _, len, old, &mut old);
            FlushInstructionCache(GetCurrentProcess(), start as _, len);
        }
        patched += res?;
    }
    tracing::info!(
        patched,
        stats = with_stats,
        "clzero: patched zeroing loops into native thunks"
    );
    Ok(patched)
}

/// Rewrites the `clzero` zeroing loops of `code` (title code at the address
/// it runs from, writable) into calls to native zeroing thunks, exactly as
/// [`patch_clzero_loops`] does to the whole image at load: the same search,
/// the same thunks (without statistics) in a page of their own within reach
/// of `code`, the same call and no-ops over each loop. Whatever the host and
/// the switches: for tests that run title code as the layer runs it (JLVI,
/// `LARP_NATIVE_FUNCS`: the title's routine against its native version).
/// Returns how many loops were rewritten.
///
/// # Safety
/// `code` is code no thread runs while it is rewritten.
#[cfg(windows)]
pub unsafe fn patch_clzero_loops_in(code: &mut [u8]) -> anyhow::Result<usize> {
    let at = code.as_ptr() as usize;
    let sites = find_zero_loops(code, at);
    if sites.is_empty() {
        return Ok(0);
    }
    let block = crate::tls::near_block(at, code.len(), 4096)?;
    let thunks = emit_zero_thunks(block, false)?;
    patch_zero_loop_sites(code, at, thunks, &sites)
}

/// Rewrites the sites of `code` (title code at the address it runs from,
/// writable) that natif-instructions has a native form for (`insertq`, the
/// plain waits, the 15-byte `clzero` loop) exactly as the pass at load
/// writes them ([`native::thunk_for`] and [`native::rewrite_in`]: the same
/// forms, the same thunks placed near `code`), whatever the host and the
/// switches. `code` is decoded from its start, one instruction after the
/// other; a site whose rewritten bytes a branch of `code` jumps into is
/// left. For tests that run title code as the layer runs it (JLVI,
/// `LARP_NATIVE_FUNCS` placed after the pass at load). Returns how many
/// sites were rewritten.
///
/// # Safety
/// `code` is code no thread runs while it is rewritten.
#[cfg(windows)]
pub unsafe fn patch_native_sites_in(code: &mut [u8]) -> anyhow::Result<usize> {
    let at = code.as_ptr() as u64;
    let mut starts = Vec::new();
    let mut targets = Vec::new();
    for ins in Decoder::with_ip(64, code, at, DecoderOptions::NONE) {
        if ins.is_invalid() {
            break;
        }
        starts.push(ins.ip());
        if matches!(
            ins.op0_kind(),
            OpKind::NearBranch16 | OpKind::NearBranch32 | OpKind::NearBranch64
        ) {
            targets.push(ins.near_branch_target());
        }
    }
    let sites: Vec<(usize, native::Native)> = starts
        .iter()
        .filter_map(|&ip| {
            let off = (ip - at) as usize;
            let n = native::thunk_for(code, off, ip)?;
            let inside = n.at + 1..n.at + n.len() as u64;
            (!targets.iter().any(|t| inside.contains(t))).then_some((off, n))
        })
        .collect();
    for (off, n) in &sites {
        // SAFETY: forwarded from the caller; `code[off]` runs at `n.at`.
        unsafe { native::rewrite_in(code, *off, n) }.map_err(|e| anyhow::anyhow!("{e}"))?;
    }
    Ok(sites.len())
}

#[cfg(all(test, windows))]
mod clzero_patch_tests {
    use super::*;

    #[test]
    fn clzero_writes_private_copy_without_zeroing_the_shared_view() {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Memory::{
            CreateFileMappingW, FILE_MAP_COPY, FILE_MAP_WRITE, MapViewOfFile, UnmapViewOfFile,
        };

        // SAFETY: one anonymous page, with a shared view and a private copy.
        // Initialize the backing before the first access to the private view.
        let (shared, copy) = unsafe {
            let handle = CreateFileMappingW(
                INVALID_HANDLE_VALUE, std::ptr::null(), PAGE_READWRITE, 0, 4096, std::ptr::null(),
            );
            assert!(!handle.is_null());
            let shared = MapViewOfFile(handle, FILE_MAP_WRITE, 0, 0, 4096);
            assert!(!shared.Value.is_null());
            shared.Value.cast::<u8>().write_bytes(0xa5, 128);
            let copy = MapViewOfFile(handle, FILE_MAP_COPY, 0, 0, 4096);
            CloseHandle(handle);
            assert!(!copy.Value.is_null());
            (shared, copy)
        };
        #[repr(align(64))]
        struct CodeBytes([u8; 64]);
        let mut code = CodeBytes([0xcc; 64]);
        code.0[..3].copy_from_slice(&[0x0f, 0x01, 0xfc]);
        // SAFETY: the context is plain data. Both views and the entire
        // instruction window remain live until after the emulated write.
        let (result, private, original) = unsafe {
            let mut ctx: CONTEXT = std::mem::zeroed();
            ctx.Rip = code.0.as_ptr() as u64;
            ctx.Rax = copy.Value as u64 + 17;
            let result = emulate(&mut ctx);
            let private = copy.Value.cast::<[u8; 128]>().read();
            let original = shared.Value.cast::<[u8; 128]>().read();
            UnmapViewOfFile(copy);
            UnmapViewOfFile(shared);
            (result, private, original)
        };
        assert_eq!(result, -1);
        assert_eq!(private[..64], [0; 64]);
        assert_eq!(private[64..], [0xa5; 64]);
        assert_eq!(original, [0xa5; 128]);
    }

    #[test]
    fn zero_loop_thunks_decode_cleanly_for_all_limit_regs() {
        for with_stats in [false, true] {
            let stats_off = with_stats.then_some(THUNK_STATS_PAGE_OFFSET);
            for reg in 1..16u8 {
                if reg == 4 {
                    continue;
                }
                let thunk_offset = usize::from(reg) * ZERO_THUNK_SIZE;
                let bytes = build_zero_loop_thunk(reg, thunk_offset, stats_off);
                assert!(bytes.len() <= ZERO_THUNK_SIZE);
                if with_stats {
                    let base_ip = 0x10_0000u64;
                    let mut dec = Decoder::with_ip(
                        64,
                        &bytes,
                        base_ip + thunk_offset as u64,
                        DecoderOptions::NONE,
                    );
                    let mut inc_targets = Vec::new();
                    while dec.can_decode() {
                        let ins = dec.decode();
                        assert_ne!(dec.last_error(), DecoderError::InvalidInstruction);
                        if ins.code() == Code::Inc_rm64 && ins.has_lock_prefix() {
                            inc_targets.push(ins.ip_rel_memory_address() - base_ip);
                        }
                    }
                    assert_eq!(
                        inc_targets,
                        vec![
                            (THUNK_STATS_PAGE_OFFSET + THUNK_ALIGNED_HITS_OFFSET) as u64,
                            (THUNK_STATS_PAGE_OFFSET + THUNK_UNALIGNED_FALLBACKS_OFFSET) as u64,
                        ],
                        "reg={reg} stats counter targets"
                    );
                }
                let clzero_pos = bytes
                    .windows(3)
                    .position(|w| w == [0x0F, 0x01, 0xFC])
                    .expect("cold unaligned clzero loop present");
                let d = classify(&bytes[clzero_pos..], 0x1000 + clzero_pos as u64);
                assert_eq!(d.op, Some(Op::ZeroLoop { limit: usize::from(reg) }));
            }
        }
    }

    #[test]
    fn find_and_patch_zero_loops_rewrites_matching_site_and_skips_clzerod() {
        let loop_bytes: [u8; 12] = [
            0x0F, 0x01, 0xFC,
            0x48, 0x83, 0xC0, 0x40,
            0x48, 0x39, 0xD0,
            0x72, 0xF4,
        ];
        let mut buf = vec![0x90u8; 64];
        buf[4] = 0x67;
        buf[5..17].copy_from_slice(&loop_bytes);
        buf[24..36].copy_from_slice(&loop_bytes);

        let at = 0x0000_7FF6_8000_0000usize;
        let thunks = 0x0000_7FF6_8010_0000usize;
        let sites = find_zero_loops(&buf, at);
        assert_eq!(sites, vec![(24, 12, 2)]);

        let count = patch_zero_loop_sites(&mut buf, at, thunks, &sites).unwrap();
        assert_eq!(count, 1);
        assert_eq!(buf[24], 0xE8);
        let expected_rel = (thunks + 2 * ZERO_THUNK_SIZE) as i64 - (at + 24 + 5) as i64;
        assert_eq!(&buf[25..29], &i32::try_from(expected_rel).unwrap().to_le_bytes());
        assert_eq!(&buf[29..36], &[0x0F, 0x1F, 0x80, 0x00, 0x00, 0x00, 0x00]);
        assert_eq!(&buf[5..17], &loop_bytes);
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn native_zero_thunk_executes_and_zeroes_aligned_range_preserving_regs() {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, VirtualAlloc, VirtualFree,
        };
        let page = unsafe {
            VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE)
        } as *mut u8;
        assert!(!page.is_null());
        let base = emit_zero_thunks(page, false).unwrap();
        #[repr(C, align(64))]
        struct AlignedBuf([u8; 64 * 7]);
        let mut buf = AlignedBuf([0xA5; 64 * 7]);
        let start = buf.0.as_mut_ptr().wrapping_add(64) as u64;
        let limit = buf.0.as_mut_ptr().wrapping_add(64 * 6) as u64;
        let thunk_addr = base + 2 * ZERO_THUNK_SIZE;
        let end_rax: u64;
        let out_rdx: u64;
        let out_r8: u64;
        let zf_set: u8;
        unsafe {
            std::arch::asm!(
                "call {thunk}",
                "sete cl",
                thunk = in(reg) thunk_addr,
                inout("rax") start => end_rax,
                inout("rdx") limit => out_rdx,
                inout("r8") 0x1234_5678_9ABC_DEF0u64 => out_r8,
                out("cl") zf_set,
            );
        }
        assert_eq!(end_rax, limit);
        assert_eq!(out_rdx, limit);
        assert_eq!(out_r8, 0x1234_5678_9ABC_DEF0);
        assert_eq!(zf_set, 1, "final cmp rax, rdx should set ZF when equal");
        assert!(buf.0[..64].iter().all(|&b| b == 0xA5));
        assert!(buf.0[64..64 * 6].iter().all(|&b| b == 0));
        assert!(buf.0[64 * 6..].iter().all(|&b| b == 0xA5));
        unsafe { VirtualFree(page as _, 0, MEM_RELEASE) };
    }

    #[cfg(target_arch = "x86_64")]
    #[test]
    fn forced_unaligned_thunk_clzero_emulates_through_emulate_on_any_cpu() {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, VirtualAlloc, VirtualFree,
        };
        let page = unsafe {
            VirtualAlloc(std::ptr::null(), 4096, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE)
        } as *mut u8;
        assert!(!page.is_null());
        let base = emit_zero_thunks(page, false).unwrap();

        #[repr(C, align(64))]
        struct AlignedBuf([u8; 64 * 6]);
        let mut buf = AlignedBuf([0x5A; 64 * 6]);

        for &reg in &[2u8, 9, 12, 15] {
            let thunk_start = base + usize::from(reg) * ZERO_THUNK_SIZE;
            let thunk_bytes = unsafe {
                std::slice::from_raw_parts(thunk_start as *const u8, ZERO_THUNK_SIZE)
            };
            let clzero_off = thunk_bytes
                .windows(3)
                .position(|w| w == [0x0F, 0x01, 0xFC])
                .expect("cold clzero present in thunk");
            let clzero_rip = (thunk_start + clzero_off) as u64;

            for &(off, align_limit) in &[(1usize, false), (7, true), (63, false)] {
                buf.0.fill(0x5A);
                let start_u = buf.0.as_mut_ptr().wrapping_add(64 + off) as u64;
                let limit_u = if align_limit {
                    buf.0.as_mut_ptr().wrapping_add(64 * 3) as u64
                } else {
                    buf.0.as_mut_ptr().wrapping_add(64 * 3 + off) as u64
                };
                let mut ctx: CONTEXT = unsafe { std::mem::zeroed() };
                ctx.Rip = clzero_rip;
                ctx.Rax = start_u;
                *gpr(&mut ctx, usize::from(reg)).expect("valid limit reg") = limit_u;

                let emulated_before = EMULATED.load(Relaxed);
                let status = unsafe { emulate(&mut ctx) };
                assert_eq!(status, -1);
                assert!(EMULATED.load(Relaxed) > emulated_before);
                assert_eq!(unsafe { *(ctx.Rip as *const u8) }, 0xC3);
                let expected_rax = buf.0.as_mut_ptr().wrapping_add(64 * 3 + off) as u64;
                assert_eq!(ctx.Rax, expected_rax);
                assert_eq!(ctx.EFlags & CF, 0);
                assert_eq!(ctx.EFlags & ZF != 0, !align_limit);
                assert!(buf.0[..64].iter().all(|&b| b == 0x5A));
                assert!(buf.0[64..64 * 3].iter().all(|&b| b == 0));
                assert!(buf.0[64 * 3..].iter().all(|&b| b == 0x5A));
            }
        }
        unsafe { VirtualFree(page as _, 0, MEM_RELEASE) };
    }
}

/// Pages [`resident_writable_end`] asks about at once.
#[cfg(windows)]
const RESIDENT_ASK: usize = 64;

/// The end of the run of resident, writable pages from `at`'s on (at most
/// [`RESIDENT_ASK`] of them), asking the kernel about each page alone
/// (`QueryWorkingSetEx`, no walk), or None when `at`'s page is not one:
/// the caller then asks [`query`]. A `VirtualQuery` walks from `at` to the
/// end of its region, which in the title's 0.3-2 GB blocks took 1-18 ms a
/// question (measured in game, i7-10700K), on the submitting thread, at
/// every region a thread's [`Regions`] had forgotten; these answers take
/// microseconds. A page with `PAGE_GUARD`, or not in the working set, is not
/// taken here. (JLVI : porté de larpcity 20517945, #4991.)
#[cfg(windows)]
fn resident_writable_end(at: u64) -> Option<u64> {
    use windows_sys::Win32::System::ProcessStatus::{K32QueryWorkingSetEx, PSAPI_WORKING_SET_EX_INFORMATION};
    let first = at & !(PAGE - 1);
    // SAFETY: plain data.
    let mut info: [PSAPI_WORKING_SET_EX_INFORMATION; RESIDENT_ASK] = unsafe { std::mem::zeroed() };
    for (i, entry) in info.iter_mut().enumerate() {
        entry.VirtualAddress = first.wrapping_add(i as u64 * PAGE) as *mut _;
    }
    // SAFETY: `RESIDENT_ASK` entries of the size given; our own process.
    let asked = unsafe {
        K32QueryWorkingSetEx(GetCurrentProcess(), info.as_mut_ptr().cast(), std::mem::size_of_val(&info) as u32)
    } != 0;
    let run = if asked {
        info.iter()
            // SAFETY: plain data the query filled in.
            .take_while(|entry| resident_writable(unsafe { entry.VirtualAttributes.Flags } as u64))
            .count() as u64
    } else {
        0
    };
    let counter = if run > 0 { &RESIDENT_ANSWERS } else { &RESIDENT_MISSES };
    counter.fetch_add(1, Relaxed);
    (run > 0).then(|| first + run * PAGE)
}

/// Whether a `QueryWorkingSetEx` answer is a page in the working set
/// (bit 0) whose protection (bits 4-14) is read-write or
/// execute-read-write, a caching modifier aside (as [`writable_end`] takes).
fn resident_writable(flags: u64) -> bool {
    const RW: u32 = 0x04;
    const ERW: u32 = 0x40;
    const NOCACHE_WRITECOMBINE: u32 = 0x200 | 0x400;
    let protect = ((flags >> 4) & 0x7ff) as u32 & !NOCACHE_WRITECOMBINE;
    flags & 1 != 0 && (protect == RW || protect == ERW)
}

/// `LARP_RESIDENT_QUERY`, read once.
#[cfg(windows)]
fn resident_query() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| resident_query_wanted(std::env::var("LARP_RESIDENT_QUERY").ok().as_deref()))
}

/// Whether a value of `LARP_RESIDENT_QUERY` lets [`writable_end`] ask
/// `QueryWorkingSetEx` first: on when unset, off for `0`, `off`, `false` or
/// `no` (any case, spaces around).
fn resident_query_wanted(value: Option<&str>) -> bool {
    !value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// (JLVI : tests portés de larpcity 20517945, #4991.)
#[cfg(all(test, windows))]
mod resident_tests {
    use super::*;

    /// 16 pages reserved, the first 8 committed read-write and touched: a
    /// resident run that ends at `base + 8 pages` whatever other test threads
    /// do to the heap.
    struct Fixed(u64);

    impl Fixed {
        fn new() -> Self {
            use windows_sys::Win32::System::Memory::{MEM_RESERVE, PAGE_NOACCESS, VirtualAlloc};
            // SAFETY: fresh reservation of our own, released in `drop`.
            let base = unsafe {
                let size = 16 * PAGE as usize;
                let base = VirtualAlloc(std::ptr::null(), size, MEM_RESERVE, PAGE_NOACCESS);
                assert!(!base.is_null());
                let committed = VirtualAlloc(base, 8 * PAGE as usize, MEM_COMMIT, PAGE_READWRITE);
                assert!(!committed.is_null());
                std::ptr::write_bytes(base.cast::<u8>(), 1, 8 * PAGE as usize);
                base as u64
            };
            Fixed(base)
        }

        fn end(&self) -> u64 {
            self.0 + 8 * PAGE
        }
    }

    impl Drop for Fixed {
        fn drop(&mut self) {
            use windows_sys::Win32::System::Memory::{MEM_RELEASE, VirtualFree};
            // SAFETY: made by `new`, released once.
            unsafe { VirtualFree(self.0 as *mut _, 0, MEM_RELEASE) };
        }
    }

    #[test]
    fn resident_writable_reads_valid_and_protection() {
        let page = |valid: u64, protect: u64| valid | protect << 4;
        assert!(resident_writable(page(1, 0x04)));
        assert!(resident_writable(page(1, 0x40)));
        assert!(resident_writable(page(1, 0x04 | 0x400)), "write-combined read-write");
        assert!(!resident_writable(page(0, 0x04)), "not in the working set");
        assert!(!resident_writable(page(1, 0x02)), "read-only (a guarded block)");
        assert!(!resident_writable(page(1, 0x04 | 0x100)), "a guard page");
        assert!(!resident_writable(page(1, 0x08)), "copy-on-write");
        // Share count, shared and node bits around the protection change nothing.
        assert!(resident_writable(page(1, 0x04) | 0b1110 | 1 << 15 | 0x3f << 16));
    }

    #[test]
    fn resident_writable_end_takes_touched_heap_pages_only() {
        let fixed = Fixed::new();
        let at = fixed.0 + 100;
        let end = resident_writable_end(at);
        assert_eq!(end, Some(fixed.end()), "the 8 touched pages, not the reserved rest");
        assert!(resident_writable_end(0x10).is_none(), "the null page");
        let code = resident_writable_end as *const () as usize as u64;
        assert!(resident_writable_end(code).is_none(), "code is not writable");
    }

    /// A resident run answers from the thread's one run entry, not from a
    /// region slot: walking many runs leaves the remembered regions alone.
    #[test]
    fn a_resident_run_takes_no_region_slot() {
        let fixed = Fixed::new();
        let (at, end) = (fixed.0, fixed.end());
        REGIONS.with(|r| r.set(Regions::EMPTY));
        RUN.with(|r| r.set((0, 0, 0)));
        assert_eq!(writable_end(at), Some(end), "the 8 touched pages");
        let (start, run_end, uses) = RUN.with(|r| r.get());
        assert_eq!((start, run_end, uses), (at, end, REGION_USES));
        assert!(REGIONS.with(|r| r.get().slots.iter().all(|s| s.2 == 0)), "no region slot taken");
        // Asked again inside the run, the answer is the run's own, one use spent.
        assert_eq!(writable_end(at + 64), Some(end));
        assert_eq!(RUN.with(|r| r.get().2), REGION_USES - 1);
        // Spent, it is asked again rather than trusted.
        RUN.with(|r| r.set((start, end, 0)));
        assert_eq!(writable_end(at), Some(end));
        assert_eq!(RUN.with(|r| r.get().2), REGION_USES, "a fresh answer");
    }

    /// (JLVI.) `LARP_RESIDENT_QUERY=0` asks `VirtualQuery` alone, as before
    /// the port.
    #[test]
    fn the_resident_query_has_a_switch() {
        assert!(resident_query_wanted(None));
        assert!(resident_query_wanted(Some("1")));
        for off in ["0", "off", " Off ", "false", "no"] {
            assert!(!resident_query_wanted(Some(off)), "{off}");
        }
    }
}
