//! The console processor's instructions the title holds, as the load-time
//! rewriter makes them native, and the 15-byte `clzero` loop made native.
//! (JLVI, natif-instructions, 12/12 : recommandation 3, « la couche la plus
//! native possible ». Inventaire du 12/12 : le jeu ne contient que `insertq`
//! immédiat (19 sites), `clzero` (10, tous en boucle), `monitorx` (2) et
//! `mwaitx` (2) ; sémantique et références dans
//! `opti/recherche/natif-instructions-20261212.md`.)
//!
//! [`thunk_for`] tells the load-time rewriter what each of these becomes:
//!
//! | instruction | native form |
//! |---|---|
//! | `insertq xmm, xmm, len, index` | a call to [`super::insertq_thunk`]'s SSE2 thunk |
//! | `monitorx`, `mwaitx` (plain) | [`super::wait_patch`]'s bytes, in place |
//! | the 15-byte `clzero` loop | from its `clzero` to its `jb`'s end, a call to a thunk that runs the loop to its end |
//! | the 12-byte `clzero` loop | nothing here: [`super::patch_clzero_loops`] rewrites it at load |
//!
//! The 15-byte loop (`head: mov rax, cur; add cur, 40h; clzero; cmp cur,
//! end; jb head`) is the title's zeroing routine's on its paths that guard
//! against the address wrapping (four loops, dead code in practice). It is
//! recognised from its `clzero` ([`loop15`]): emulated, a whole loop takes
//! one exception (`super::emulate`); where it first faults, it is patched
//! ([`first_fault`]) as `insertq` is, its bytes from the `clzero` on becoming
//! a call to its thunk in one compare-exchange. A thread never resumes in
//! those bytes: the handler resumes one at the `clzero` or after the `jb`.
//! `LARP_PATCH_NATIVE=0` leaves it to emulation at every execution.
//!
//! Every thunk is a function with unwind data, placed with `insertq`'s pool,
//! and keeps every register and flag the instructions it replaces keep.

use super::insertq_thunk::Layout;
use iced_x86::{Code, Decoder, DecoderError, DecoderOptions, Instruction, OpKind};

/// The bytes looked at before an instruction (the 15-byte loop's head).
pub(super) const BEFORE: usize = 16;

/// [`rewrite_in`]'s refusal of a site whose bytes are no longer the ones
/// [`thunk_for`] read (the pass at load counts it apart).
pub(crate) const NOT_THE_INSTRUCTION: &str = "its bytes are not the instruction's";

/// The most bytes a thunk of this module takes in its page, unwind data and
/// RUNTIME_FUNCTION entries included.
const THUNK_MAX: usize = 256;

/// A console instruction, or the loop it is part of, and what it becomes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Native {
    pub(crate) kind: Kind,
    /// The first byte rewritten: the instruction's start (for the 15-byte
    /// loop, its `clzero`'s).
    pub(crate) at: u64,
    /// The bytes there now; this many bytes are rewritten.
    pub(crate) old: Vec<u8>,
    pub(crate) fix: Fix,
    /// The other instructions that start in the bytes rewritten (the 15-byte
    /// loop's `cmp` and `jb`): a branch to one of them would land inside the
    /// rewrite, so the load-time rewriter must check none targets them.
    pub(crate) inner: Vec<u64>,
}

/// What the instruction is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Insertq,
    Monitorx,
    Mwaitx,
    /// The 15-byte `clzero` loop, rewritten from its `clzero`; `cur` and
    /// `end` are general registers' numbers.
    ClzeroLoop15 {
        cur: u8,
        end: u8,
    },
}

impl Kind {
    /// Its name in the log.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Kind::Insertq => "insertq",
            Kind::Monitorx => "monitorx",
            Kind::Mwaitx => "mwaitx",
            Kind::ClzeroLoop15 { .. } => "clzero loop15",
        }
    }
}

/// The rewrite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Fix {
    /// These bytes, as many as [`Native::old`], in place: no thunk.
    InPlace(Vec<u8>),
    /// A `call rel32` to this thunk, then NOPs to the rewrite's end, where
    /// the thunk returns.
    Call(Thunk),
}

/// A thunk's code and unwind data, as [`place_thunk`] places them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Thunk(Layout);

impl Thunk {
    /// The thunk's code (its unwind data after it is not code).
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn code(&self) -> &[u8] {
        self.0.bytes.get(..self.0.end).unwrap_or(&[])
    }
}

impl Native {
    /// The bytes rewritten.
    pub(crate) fn len(&self) -> usize {
        self.old.len()
    }

    /// The bytes the site holds once rewritten; `thunk` is where the thunk
    /// of a [`Fix::Call`] was placed. None when it is out of `rel32` reach,
    /// or not given for a call.
    pub(crate) fn site_bytes(&self, thunk: Option<u64>) -> Option<Vec<u8>> {
        match &self.fix {
            Fix::InPlace(new) => (new.len() == self.old.len()).then(|| new.clone()),
            Fix::Call(_) => {
                let rel = i128::from(thunk?) - (i128::from(self.at) + 5);
                let rel = i32::try_from(rel).ok()?;
                if self.old.len() < 5 {
                    return None;
                }
                let mut bytes = vec![0u8; self.old.len()];
                bytes[0] = 0xE8;
                bytes[1..5].copy_from_slice(&rel.to_le_bytes());
                fill_nops(&mut bytes[5..]);
                Some(bytes)
            }
        }
    }
}

/// NOPs over `buf`, the longest first (the encodings of
/// [`super::patch_clzero_loops`]'s `fill_nops`).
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

/// What the instruction at `code[at]`, at address `ip`, becomes natively, if
/// it is one of the console's the title holds: the load-time rewriter's
/// entry point. `code` is the code around it (a section; up to [`BEFORE`]
/// bytes before `at` are looked at, for the 15-byte loop); `at` must be an
/// instruction's start, `ip` where it runs. None for anything else, and for
/// what needs nothing here: a 12-byte `clzero` loop
/// ([`super::patch_clzero_loops`] does it), an `insertq` whose field runs
/// past bit 63 (left to emulation), a prefixed wait, a `clzero` in no loop
/// known (left to emulation; the title has none).
///
/// To rewrite: check that no branch targets [`Native::inner`], then
/// [`rewrite_in`] (or [`place_thunk`] and [`Native::site_bytes`]). The pass
/// at load (`super::eager`) does so.
pub(crate) fn thunk_for(code: &[u8], at: usize, ip: u64) -> Option<Native> {
    let before = code.get(at.saturating_sub(BEFORE)..at)?;
    let after = code.get(at..code.len().min(at + super::WINDOW))?;
    native_parts(before, after, ip)
}

/// [`thunk_for`] from the bytes before the instruction and from it on.
pub(super) fn native_parts(before: &[u8], after: &[u8], ip: u64) -> Option<Native> {
    let mut decoder = Decoder::with_ip(64, after, ip, DecoderOptions::NONE);
    let ins = decoder.decode();
    if decoder.last_error() != DecoderError::None {
        return None;
    }
    let old = after.get(..ins.len())?;
    let simple = |kind, fix| {
        Some(Native {
            kind,
            at: ip,
            old: old.to_vec(),
            fix,
            inner: Vec::new(),
        })
    };
    match ins.code() {
        Code::Clzeroq => {
            let l = loop15(before, after, ip)?;
            let n = usize::try_from(l.next - ip).ok()?;
            let (cur, end) = (u8::try_from(l.cur).ok()?, u8::try_from(l.end).ok()?);
            Some(Native {
                kind: Kind::ClzeroLoop15 { cur, end },
                at: ip,
                old: after.get(..n)?.to_vec(),
                fix: Fix::Call(Thunk(emit::loop15(cur, end)?)),
                inner: vec![l.cmp, l.jb],
            })
        }
        Code::Insertq_xmm_xmm_imm8_imm8 => {
            let xmm = |i: u32| super::xmm_number(ins.op_register(i));
            let layout = super::insertq_thunk::layout(
                xmm(0)?,
                xmm(1)?,
                ins.immediate8(),
                ins.immediate8_2nd(),
            )?;
            if old.len() < 5 {
                return None;
            }
            simple(Kind::Insertq, Fix::Call(Thunk(layout)))
        }
        Code::Monitorxq if old == super::wait_patch::MONITORX => simple(
            Kind::Monitorx,
            Fix::InPlace(super::wait_patch::MONITORX_PATCHED.to_vec()),
        ),
        Code::Mwaitx if old == super::wait_patch::MWAITX => simple(
            Kind::Mwaitx,
            Fix::InPlace(super::wait_patch::MWAITX_PATCHED.to_vec()),
        ),
        _ => None,
    }
}

/// The 15-byte `clzero` loop: `head: mov rax, cur; add cur, 40h; clzero;
/// cmp cur, end; jb head`, as the title's zeroing routine builds it on the
/// paths that guard against the address wrapping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Loop15 {
    /// General registers' numbers.
    pub(super) cur: usize,
    pub(super) end: usize,
    /// The `mov`'s address, the `jb`'s target.
    pub(super) head: u64,
    /// The `cmp`'s and the `jb`'s.
    pub(super) cmp: u64,
    pub(super) jb: u64,
    /// The address after the `jb`.
    pub(super) next: u64,
}

/// The 15-byte loop around the `clzero` at `ip`: `after` holds the bytes from
/// it on, `before` those just before it. The `jb`'s target and the decoding
/// from it to the `clzero` prove the loop's `mov` and `add` are instructions
/// there, ending at the `clzero`. `cur` and `end` are neither RAX nor RSP
/// nor the same register.
pub(super) fn loop15(before: &[u8], after: &[u8], ip: u64) -> Option<Loop15> {
    let mut decoder = Decoder::with_ip(64, after, ip, DecoderOptions::NONE);
    let mut next = || {
        let ins = decoder.decode();
        (decoder.last_error() == DecoderError::None).then_some(ins)
    };
    let (clzero, cmp, jb) = (next()?, next()?, next()?);
    if clzero.code() != Code::Clzeroq
        || !matches!(cmp.code(), Code::Cmp_rm64_r64 | Code::Cmp_r64_rm64)
        || !matches!(jb.code(), Code::Jb_rel8_64 | Code::Jb_rel32_64)
    {
        return None;
    }
    let (cur, end) = (gpr64(&cmp, 0)?, gpr64(&cmp, 1)?);
    if cur == end || [0, 4].contains(&cur) || [0, 4].contains(&end) {
        return None;
    }
    let head = jb.near_branch_target();
    let back = usize::try_from(ip.checked_sub(head)?).ok()?;
    if back == 0 || back > before.len() {
        return None;
    }
    let mut decoder = Decoder::with_ip(
        64,
        &before[before.len() - back..],
        head,
        DecoderOptions::NONE,
    );
    let mut next = || {
        let ins = decoder.decode();
        (decoder.last_error() == DecoderError::None).then_some(ins)
    };
    let (mov, add) = (next()?, next()?);
    let moves = matches!(mov.code(), Code::Mov_rm64_r64 | Code::Mov_r64_rm64)
        && gpr64(&mov, 0) == Some(0)
        && gpr64(&mov, 1) == Some(cur);
    let adds = matches!(add.code(), Code::Add_rm64_imm8 | Code::Add_rm64_imm32)
        && gpr64(&add, 0) == Some(cur)
        && add.immediate(1) == 0x40;
    (moves && adds && add.next_ip() == ip).then_some(Loop15 {
        cur,
        end,
        head,
        cmp: cmp.ip(),
        jb: jb.ip(),
        next: jb.next_ip(),
    })
}

/// The number of the 64-bit general register operand `i` of `ins` is.
fn gpr64(ins: &Instruction, i: u32) -> Option<usize> {
    let reg = ins.op_register(i);
    (ins.op_kind(i) == OpKind::Register && reg.is_gpr64()).then(|| reg.number())
}

/// The bytes compared and written to patch a site while threads may run it:
/// the naturally aligned 8 or 16 bytes holding every byte that changes
/// (one compare-exchange), and in them the site's old and new bytes. None
/// when no one compare-exchange covers what changes.
pub(super) fn plan(
    at: u64,
    old: &[u8],
    new: &[u8],
) -> Option<(super::wait_patch::Span, Vec<u8>, Vec<u8>)> {
    if old.len() != new.len() {
        return None;
    }
    let first = old.iter().zip(new).position(|(a, b)| a != b)?;
    let last = old.iter().zip(new).rposition(|(a, b)| a != b)? + 1;
    let span = super::wait_patch::span(at + first as u64, last - first)?;
    let start = span.at.max(at);
    let end = (span.at + span.width as u64).min(at + old.len() as u64);
    let (a, b) = ((start - at) as usize, (end - at) as usize);
    let span = super::wait_patch::Span {
        at: span.at,
        width: span.width,
        offset: (start - span.at) as usize,
    };
    Some((span, old.get(a..b)?.to_vec(), new.get(a..b)?.to_vec()))
}

#[cfg(windows)]
pub(super) use host::{configure, first_fault, resumes, sites};
#[cfg(all(windows, test))]
use host::{exchange_site, tried};
#[cfg(windows)]
// `place_thunk`: the API's other half, for a caller that writes the site's
// bytes itself ([`Native::site_bytes`]); the pass at load calls `rewrite_in`.
#[allow(unused_imports)]
pub(crate) use host::{place_thunk, rewrite_in};

#[cfg(windows)]
mod host {
    use super::super::insertq_thunk::{
        Pool, forget_patch_in, has_free_slot_in, remember_in, tried_in,
    };
    use super::{Fix, Kind, Native, native_parts, plan};
    use std::sync::atomic::{
        AtomicBool, AtomicU64,
        Ordering::{Acquire, Relaxed, Release},
    };
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    /// The switch that leaves the 15-byte loop to emulation at every execution.
    const SWITCH: &str = "LARP_PATCH_NATIVE";
    /// Sites remembered (patched or refused); past this, sites stay emulated.
    const SITES: usize = 64;

    /// Whether sites are patched where they fault (read once, before the
    /// title runs).
    static ON: AtomicBool = AtomicBool::new(false);
    /// Sites tried, as `insertq_thunk`'s table: the address shifted left by
    /// one, the low bit set when its bytes are (being) replaced.
    static TRIED: [AtomicU64; SITES] = [const { AtomicU64::new(0) }; SITES];
    /// The thunk pages of this module (only the thread holding the module's
    /// `REPLACING` touches them).
    static POOL: Pool = Pool::new();
    /// Sites patched where they faulted, and refused (diagnostics).
    static PATCHED: AtomicU64 = AtomicU64::new(0);
    static REFUSED: AtomicU64 = AtomicU64::new(0);

    /// Reads [`SWITCH`] once, before the title runs: on unless it says off.
    pub(in super::super) fn configure() {
        let on = std::env::var_os(SWITCH).is_none() || larp_core::switch::on(SWITCH);
        ON.store(on, Relaxed);
    }

    /// Sites patched and refused where they faulted, for the log.
    pub(in super::super) fn sites() -> (u64, u64) {
        (PATCHED.load(Relaxed), REFUSED.load(Relaxed))
    }

    /// How the site at `at` went: None when never tried. (Tests.)
    #[cfg(test)]
    pub(in super::super) fn tried(at: u64) -> Option<bool> {
        tried_in(&TRIED, at)
    }

    /// Whether the instruction at `at`, which did not decode as one of the
    /// console's, is a site patched here: a thread that faulted on the old
    /// bytes and read the new ones runs them by resuming there.
    pub(in super::super) fn resumes(at: u64) -> bool {
        ON.load(Relaxed) && tried_in(&TRIED, at) == Some(true)
    }

    /// Patches the 15-byte loop whose `clzero` at `ip` faulted (`before` and
    /// `after` its bytes), once per site; true when its bytes now call the
    /// thunk, the thread then resuming at `ip` (the call). False when it
    /// stays emulated: not such a loop, the switch off, outside a title's
    /// code, bytes no compare-exchange covers, no slot left.
    ///
    /// # Safety
    /// `ip` is the address of an instruction the processor ran.
    pub(in super::super) unsafe fn first_fault(before: &[u8], after: &[u8], ip: u64) -> bool {
        if !ON.load(Relaxed) || tried_in(&TRIED, ip).is_some() || !has_free_slot_in(&TRIED) {
            return false;
        }
        let Some(native) = native_parts(before, after, ip) else {
            return false;
        };
        if !matches!(native.kind, Kind::ClzeroLoop15 { .. }) {
            return false;
        }
        if super::super::REPLACING.swap(true, Acquire) {
            return false;
        }
        let mut patched = false;
        if tried_in(&TRIED, ip).is_none() && has_free_slot_in(&TRIED) {
            // SAFETY: forwarded from the caller; this thread holds `REPLACING`.
            match unsafe { rewrite_live(&native) } {
                Ok(true) => {
                    patched = true;
                    let sites = PATCHED.fetch_add(1, Relaxed) + 1;
                    let name = native.kind.name();
                    tracing::info!(
                        sites,
                        at = format_args!("{ip:#x}"),
                        "console instruction: {name} runs natively (thunk)"
                    );
                }
                // The list of images was in use: another time.
                Ok(false) => {}
                Err(why) => {
                    remember_in(&TRIED, ip, false);
                    REFUSED.fetch_add(1, Relaxed);
                    let name = native.kind.name();
                    tracing::debug!(
                        at = format_args!("{ip:#x}"),
                        "console instruction: {name} left to emulation: {why}"
                    );
                }
            }
        }
        super::super::REPLACING.store(false, Release);
        patched
    }

    /// Rewrites `native` while threads may run it: in a title's code only,
    /// the thunk placed first, the site remembered before its bytes change
    /// in one compare-exchange (`wait_patch::exchange`). Ok(false) when the
    /// list of images was in use.
    ///
    /// # Safety
    /// `native.at` is an instruction the processor ran; `REPLACING` held.
    unsafe fn rewrite_live(native: &Native) -> Result<bool, &'static str> {
        match crate::threads::in_title_code(native.at as usize, native.old.len() as u32) {
            None => Ok(false),
            Some(false) => Err("outside the title's code"),
            // SAFETY: forwarded from the caller.
            Some(true) => unsafe { exchange_site(native) }.map(|()| true),
        }
    }

    /// [`rewrite_live`]'s work once the site is known to be code: the
    /// thunk placed, the site remembered, its bytes exchanged.
    ///
    /// # Safety
    /// As [`rewrite_live`], `native.at` in code of the process.
    pub(super) unsafe fn exchange_site(native: &Native) -> Result<(), &'static str> {
        let n = native.old.len();
        // A call changes nearly all its bytes: no thunk is placed for a site
        // that no one compare-exchange covers.
        if super::super::wait_patch::span(native.at, n).is_none() {
            return Err("its bytes cross a 16-byte boundary");
        }
        let thunk = match &native.fix {
            // SAFETY: this thread holds `REPLACING`.
            Fix::Call(thunk) => Some(unsafe { POOL.place(native.at, &thunk.0) }?),
            Fix::InPlace(_) => None,
        };
        let new = native.site_bytes(thunk).ok_or("its thunk out of reach")?;
        let (span, old, new) =
            plan(native.at, &native.old, &new).ok_or("its bytes cross a 16-byte boundary")?;
        // Remembered before the bytes change, so that a thread reading them
        // after resumes ([`resumes`]).
        if !remember_in(&TRIED, native.at, true) {
            return Err("no slot left to remember it");
        }
        // SAFETY: the span holds the site's bytes, in a title's code.
        let written = unsafe { super::super::wait_patch::exchange(span, &old, &new) };
        if written.is_err() {
            forget_patch_in(&TRIED, native.at);
        }
        written
    }

    /// Places the thunk of a [`Fix::Call`] within `rel32` reach of
    /// `native.at`, its unwind data registered; its address (None for a
    /// [`Fix::InPlace`]). For the load-time rewriter.
    ///
    /// # Safety
    /// None beyond the call's: it writes only pages of its own.
    pub(crate) unsafe fn place_thunk(native: &Native) -> Result<Option<u64>, &'static str> {
        let Fix::Call(thunk) = &native.fix else {
            return Ok(None);
        };
        // A thread patching a site where it faulted holds the pool for
        // microseconds: wait for it (a second at most).
        let mut turns = 0u32;
        while super::super::REPLACING.swap(true, Acquire) {
            turns += 1;
            if turns > 100_000 {
                return Err("another thread is patching");
            }
            std::thread::yield_now();
        }
        // SAFETY: this thread holds `REPLACING`.
        let placed = unsafe { POOL.place(native.at, &thunk.0) };
        super::super::REPLACING.store(false, Release);
        placed.map(Some)
    }

    /// Rewrites `native` in `code`, the bytes of its section the caller made
    /// writable, `code[at]` being the instruction that runs at `native.at`:
    /// checks the old bytes, places the thunk, writes the new bytes. For the
    /// load-time rewriter, before any title code runs (the bytes do not
    /// change atomically).
    ///
    /// # Safety
    /// As [`place_thunk`]; `code` runs at `native.at - at`.
    pub(crate) unsafe fn rewrite_in(
        code: &mut [u8],
        at: usize,
        native: &Native,
    ) -> Result<(), &'static str> {
        let n = native.old.len();
        let site = code
            .get_mut(at..at + n)
            .ok_or("the site runs past the code")?;
        if *site != *native.old {
            return Err(super::NOT_THE_INSTRUCTION);
        }
        // SAFETY: forwarded from the caller.
        let thunk = unsafe { place_thunk(native) }?;
        let new = native.site_bytes(thunk).ok_or("its thunk out of reach")?;
        site.copy_from_slice(&new);
        // SAFETY: flushes what changed.
        unsafe { FlushInstructionCache(GetCurrentProcess(), site.as_ptr().cast(), n) };
        Ok(())
    }
}

/// Thunks' code, assembled.
mod emit {
    use super::{Layout, THUNK_MAX};

    /// `lea rsp, [rsp + n]`: moves the stack pointer, keeps the flags.
    fn lea_rsp(n: i8) -> [u8; 5] {
        [0x48, 0x8D, 0x64, 0x24, n as u8]
    }

    /// `code` (ending in `ret`) with its unwind data: its 5-byte prolog
    /// allocates `frame` bytes, undone before `tail`, where the second
    /// function (no unwind codes) starts.
    fn finish(mut code: Vec<u8>, frame: u8, tail: usize) -> Option<Layout> {
        let end = code.len();
        code.resize(end.next_multiple_of(4), 0xCC);
        let unwind = code.len();
        // UNWIND_INFO version 1, a 5-byte prolog, one code: UWOP_ALLOC_SMALL
        // ((frame - 8) / 8) at its end; the codes padded to an even count.
        code.extend_from_slice(&[0x01, 5, 1, 0, 5, 0x02 | ((frame - 8) / 8) << 4, 0, 0]);
        let unwind_ret = code.len();
        code.extend_from_slice(&[0x01, 0, 0, 0]);
        let functions = code.len();
        (functions + 2 * 12 <= THUNK_MAX).then_some(Layout {
            bytes: code,
            ret: tail,
            end,
            unwind,
            unwind_ret,
            functions,
        })
    }

    /// The 15-byte loop's thunk, called in place of its `clzero; cmp cur,
    /// end; jb head` with the state at the `clzero`: runs the loop to its
    /// end and returns after the `jb`. The line of RAX is zeroed with the
    /// help of a scratch register (neither RAX, RSP, `cur` nor `end`) kept
    /// in the 16 bytes its prolog allocates:
    ///
    /// ```text
    ///       lea  rsp, [rsp - 16]
    ///       mov  [rsp], s
    /// top:  mov  s, rax
    ///       and  s, -64
    ///       mov  qword [s + 8k], 0     ; k = 0 to 7: the line
    ///       cmp  cur, end
    ///       jae  done
    ///       mov  rax, cur
    ///       add  cur, 40h
    ///       jmp  top
    /// done: mov  s, [rsp]
    ///       lea  rsp, [rsp + 16]
    ///       ret
    /// ```
    ///
    /// RAX, `cur`, `end` and the flags end as the loop leaves them (the last
    /// `cmp`'s flags; `and` and `add` set flags no one reads); the stores are
    /// temporal, as the 12-byte loop's thunk's (see the research note).
    pub(super) fn loop15(cur: u8, end: u8) -> Option<Layout> {
        if cur > 15 || end > 15 || cur == end || [0, 4].contains(&cur) || [0, 4].contains(&end) {
            return None;
        }
        let s = (1..16u8).find(|&r| r != 4 && r != cur && r != end)?;
        let (sb, sr) = (s >> 3, (s >> 3) << 2);
        let mut c = Vec::with_capacity(128);
        c.extend_from_slice(&lea_rsp(-16));
        // mov [rsp], s
        c.extend_from_slice(&[0x48 | sr, 0x89, (s & 7) << 3 | 4, 0x24]);
        let top = c.len();
        // mov s, rax
        c.extend_from_slice(&[0x48 | sb, 0x89, 0xC0 | (s & 7)]);
        // and s, -64
        c.extend_from_slice(&[0x48 | sb, 0x83, 0xE0 | (s & 7), 0xC0]);
        for k in 0..8u8 {
            // mov qword [s + 8k], 0
            c.extend_from_slice(&[0x48 | sb, 0xC7, 0x40 | (s & 7)]);
            if s & 7 == 4 {
                c.push(0x24);
            }
            c.push(8 * k);
            c.extend_from_slice(&[0, 0, 0, 0]);
        }
        // cmp cur, end
        c.extend_from_slice(&[
            0x48 | (end >> 3) << 2 | cur >> 3,
            0x39,
            0xC0 | (end & 7) << 3 | (cur & 7),
        ]);
        c.extend_from_slice(&[0x73, 0]);
        let jae = c.len();
        // mov rax, cur
        c.extend_from_slice(&[0x48 | (cur >> 3) << 2, 0x89, 0xC0 | (cur & 7) << 3]);
        // add cur, 40h
        c.extend_from_slice(&[0x48 | cur >> 3, 0x83, 0xC0 | (cur & 7), 0x40]);
        let back = i8::try_from(top as isize - (c.len() as isize + 2)).ok()?;
        c.extend_from_slice(&[0xEB, back as u8]);
        c[jae - 1] = u8::try_from(c.len() - jae).ok()?;
        // mov s, [rsp]
        c.extend_from_slice(&[0x48 | sr, 0x8B, (s & 7) << 3 | 4, 0x24]);
        c.extend_from_slice(&lea_rsp(16));
        let tail = c.len();
        c.push(0xC3);
        finish(c, 16, tail)
    }
}

/// (JLVI, natif-instructions.) Each test is named `natif_…`, for the proof
/// script's list (`JLVI_NEED`).
#[cfg(test)]
mod tests;
