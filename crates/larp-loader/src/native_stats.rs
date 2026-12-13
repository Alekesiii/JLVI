//! The `native:` line: how many instructions of the console's processor
//! still go through an illegal-instruction exception, which ones, and where.
//! (JLVI, natif-compteur.)
//!
//! The title was compiled for the console's processor; the host lacks some
//! of its instructions ([`crate::console_insn`]). Each one the title runs
//! raises an illegal-instruction exception (`0xC000001D`), which the
//! vectored handler ([`crate::crash`]) resolves by emulating it, at a few
//! microseconds each; a site rewritten at load or where it first faulted
//! raises none any more. This module counts what is left: the handler calls
//! [`emulated`] for each exception it resolves, with the instruction (read
//! from its bytes before emulation may rewrite them, [`Insn::at`]) and its
//! address. Counting takes no lock and allocates nothing: relaxed atomic
//! additions and a probe of a fixed table of [`SLOTS`] sites
//! ([`Counters::record`]). On an i5-12450H, in a release build, telling the
//! instruction and counting it take about 14 ns, against about 2 µs for the
//! emulated exception itself (`native_stats_cost_per_call`).
//!
//! A thread of this module writes one `info` line every 5 seconds, and one
//! more when the game ends ([`finish`]: the process's exit, or its console
//! closing). `LARP_NATIVE_STATS=0` stops the lines; the counting goes on.
//!
//! # The line, version 1
//!
//! Keys and values joined by `=`, separated by one space, all of them
//! always, in this order; no value holds a space:
//!
//! ```text
//! native: v=1 emulated_per_s=812.4 total=40620 by_insn=insertq:0,extrq:40000,movntss:0,movntsd:0,clzero:620,monitorx:0,mwaitx:0,clwb:0,rdpid:0,rdpru:0,other:0 top=0x4fb0bd7:3900,0x12340:162 patched_at_load=6 patched_on_first_use=9 runtime_patch=off window_s=5.0 sites=2 untracked=20
//! ```
//!
//! - `v`: the form's version; a key whose meaning changes makes a new one.
//! - `emulated_per_s`: exceptions per second over the line's window, one
//!   decimal.
//! - `total`: exceptions since the start.
//! - `by_insn`: exceptions since the start by instruction, `name:count`,
//!   every name of [`Insn::ALL`] in that order. `other`: an exception the
//!   handler resolved at bytes that are none of them (a thread resuming on
//!   a site another thread rewrote meanwhile).
//! - `top`: the window's hottest sites, hottest first, at most 8, as
//!   `site:count`; `-` when none. A site is `0x<hex>`, an RVA in the game's
//!   executable; `<module>+0x<hex>`, an offset in another module; or
//!   `@0x<hex>`, an address in no module (a thunk page of the layer's). The
//!   count is exact while the table has room, a lower bound after.
//! - `patched_at_load`: sites rewritten as the images were loaded, so that
//!   they never fault (the 12-byte `clzero` loops, and the sites the pass at
//!   load rewrites, `crate::console_insn::eager`).
//! - `patched_on_first_use`: sites rewritten where they first faulted
//!   (`insertq` made a call, `monitorx` and `mwaitx` patched, the 15-byte
//!   `clzero` loop made a call).
//! - `runtime_patch`: `on` while a site may still be rewritten where it
//!   faults, `off` once the pass at load succeeded (a site that faults is
//!   then only emulated; `LARP_PATCH_AT_RUNTIME=1` keeps it `on`). Added in
//!   JLVI 0.6; a reader that takes the keys by name reads both forms.
//! - `window_s`: the seconds the line covers, one decimal.
//! - `sites`: the sites the table holds, at most [`SLOTS`].
//! - `untracked`: exceptions since the start whose site the table does not
//!   know for sure, expected 0 (more sites than the table holds).
//!
//! At the end of the game the line has the same keys, then `end=1`: its
//! window is the whole run, its `top` the hottest sites since the start (at
//! most 16). `opti\natif\lire-native.py` sums the lines of a log up.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Once, OnceLock};
use std::time::{Duration, Instant};

/// The switch that stops the lines (the counting goes on).
pub(crate) const SWITCH: &str = "LARP_NATIVE_STATS";
/// A line every this long.
const EVERY: Duration = Duration::from_secs(5);
/// Sites the table holds (a power of two).
pub(crate) const SLOTS: usize = 256;
/// Slots a site may take, from the one its address hashes to.
const PROBE: usize = 8;
/// Sites on a window's line, and on the end's.
const TOP: usize = 8;
const TOP_AT_END: usize = 16;
/// The kinds of [`Insn`].
const INSNS: usize = 11;

/// What raised an illegal-instruction exception, as the line names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Insn {
    Insertq,
    Extrq,
    Movntss,
    Movntsd,
    Clzero,
    Monitorx,
    Mwaitx,
    Clwb,
    Rdpid,
    Rdpru,
    Other,
}

impl Insn {
    /// In the line's order (`by_insn`), which is the enum's.
    pub(crate) const ALL: [Insn; INSNS] = [
        Insn::Insertq,
        Insn::Extrq,
        Insn::Movntss,
        Insn::Movntsd,
        Insn::Clzero,
        Insn::Monitorx,
        Insn::Mwaitx,
        Insn::Clwb,
        Insn::Rdpid,
        Insn::Rdpru,
        Insn::Other,
    ];

    pub(crate) const fn name(self) -> &'static str {
        match self {
            Insn::Insertq => "insertq",
            Insn::Extrq => "extrq",
            Insn::Movntss => "movntss",
            Insn::Movntsd => "movntsd",
            Insn::Clzero => "clzero",
            Insn::Monitorx => "monitorx",
            Insn::Mwaitx => "mwaitx",
            Insn::Clwb => "clwb",
            Insn::Rdpid => "rdpid",
            Insn::Rdpru => "rdpru",
            Insn::Other => "other",
        }
    }

    /// The instruction whose bytes start `code`, from its encoding alone:
    /// legacy prefixes (the last of `f2`/`f3`, else `66`, is the mandatory
    /// one), a REX prefix, then the opcode. Only the instructions the
    /// console's processor has and a host may lack are named; any other is
    /// [`Insn::Other`]. No decoder: this runs on every exception.
    pub(crate) fn of(code: &[u8]) -> Insn {
        let mut i = 0;
        let mut repeat = 0u8;
        let mut operand_size = false;
        while let Some(&b) = code.get(i) {
            match b {
                0x66 => operand_size = true,
                0xf2 | 0xf3 => repeat = b,
                0x67 | 0xf0 | 0x26 | 0x2e | 0x36 | 0x3e | 0x64 | 0x65 => {}
                _ => break,
            }
            i += 1;
        }
        let mandatory = match (repeat, operand_size) {
            (0, true) => 0x66,
            (r, _) => r,
        };
        if code.get(i).is_some_and(|b| b & 0xf0 == 0x40) {
            i += 1;
        }
        let (Some(&0x0f), Some(&opcode), Some(&modrm)) =
            (code.get(i), code.get(i + 1), code.get(i + 2))
        else {
            return Insn::Other;
        };
        let (memory, reg) = (modrm >> 6 != 3, (modrm >> 3) & 7);
        match (opcode, modrm, mandatory) {
            (0x01, 0xfc, _) => Insn::Clzero,
            (0x01, 0xfd, _) => Insn::Rdpru,
            (0x01, 0xfa, _) => Insn::Monitorx,
            (0x01, 0xfb, _) => Insn::Mwaitx,
            (0x78 | 0x79, _, 0x66) => Insn::Extrq,
            (0x78 | 0x79, _, 0xf2) => Insn::Insertq,
            (0x2b, _, 0xf3) if memory => Insn::Movntss,
            (0x2b, _, 0xf2) if memory => Insn::Movntsd,
            (0xc7, _, 0xf3) if !memory && reg == 7 => Insn::Rdpid,
            (0xae, _, 0x66) if memory && reg == 6 => Insn::Clwb,
            _ => Insn::Other,
        }
    }

    /// The instruction at `rip`, from its bytes; none past `rip`'s page is
    /// read, the next page may not be mapped.
    ///
    /// # Safety
    /// `rip`'s page is readable.
    pub(crate) unsafe fn at(rip: u64) -> Insn {
        let mut bytes = [0u8; 15];
        let n = ((0x1000 - (rip & 0xfff)) as usize).min(bytes.len());
        // SAFETY: `n` bytes from `rip` stay inside its page, which the
        // caller says is readable.
        unsafe { std::ptr::copy_nonoverlapping(rip as *const u8, bytes.as_mut_ptr(), n) };
        Insn::of(bytes.get(..n).unwrap_or(&[]))
    }
}

/// A slot of the table: a site (0: none), its exceptions, and how many of
/// them it took over from the site whose slot it took (Space-Saving: the
/// count is an upper bound, `count - err` a lower one, exact when `err` is 0).
/// Alone on its cache line, so that two hot sites do not share one (the
/// table takes 16 KiB).
#[repr(align(64))]
struct Site {
    at: AtomicU64,
    count: AtomicU64,
    err: AtomicU64,
}

impl Site {
    const fn new() -> Site {
        Site {
            at: AtomicU64::new(0),
            count: AtomicU64::new(0),
            err: AtomicU64::new(0),
        }
    }
}

/// A counter alone on its cache line: threads counting different
/// instructions do not share one.
#[repr(align(64))]
struct Alone(AtomicU64);

/// The counts by instruction (their sum is the total), and by site in a
/// fixed table.
pub(crate) struct Counters {
    by_insn: [Alone; INSNS],
    sites: [Site; SLOTS],
}

/// The slot a site's address hashes to (Fibonacci hashing).
fn slot_of(at: u64) -> usize {
    (at.wrapping_mul(0x9e37_79b9_7f4a_7c15) >> (64 - SLOTS.trailing_zeros())) as usize
}

impl Counters {
    pub(crate) const fn new() -> Counters {
        Counters {
            by_insn: [const { Alone(AtomicU64::new(0)) }; INSNS],
            sites: [const { Site::new() }; SLOTS],
        }
    }

    /// One exception of `insn` at `at`. No lock, no allocation: relaxed
    /// atomic additions, and at most [`PROBE`] slots looked at. A site takes
    /// the first free slot from the one it hashes to; when they all hold
    /// other sites, it takes the place of the least counted one and goes on
    /// from its count (Space-Saving, so a site that turns hot late still
    /// shows, and one hotter than the table's share is never lost). Two
    /// threads racing for one slot may put an exception on the wrong site,
    /// never lose it from the total. Two atomic additions in all when the
    /// site is in the table: its instruction's and its own.
    pub(crate) fn record(&self, insn: Insn, at: u64) {
        if let Some(kind) = self.by_insn.get(insn as usize) {
            kind.0.fetch_add(1, Relaxed);
        }
        if at == 0 {
            return;
        }
        let first = slot_of(at);
        let mut least: Option<(&Site, u64, u64)> = None;
        for i in 0..PROBE {
            let Some(site) = self.sites.get((first + i) % SLOTS) else {
                continue;
            };
            let mut held = site.at.load(Relaxed);
            if held == 0 {
                held = match site.at.compare_exchange(0, at, Relaxed, Relaxed) {
                    Ok(_) => at,
                    Err(now) => now,
                };
            }
            if held == at {
                site.count.fetch_add(1, Relaxed);
                return;
            }
            let count = site.count.load(Relaxed);
            if least.is_none_or(|(_, _, c)| count < c) {
                least = Some((site, held, count));
            }
        }
        // Every slot it may take holds another site: the least counted one
        // gives way. Lost to another thread, the exception counts in the
        // total only (`untracked`).
        if let Some((site, held, _)) = least
            && site.at.compare_exchange(held, at, Relaxed, Relaxed).is_ok()
        {
            let inherited = site.count.fetch_add(1, Relaxed);
            site.err.store(inherited, Relaxed);
        }
    }

    /// The counts as they are now.
    pub(crate) fn snapshot(&self) -> Snapshot {
        let by_insn: [u64; INSNS] =
            std::array::from_fn(|i| self.by_insn.get(i).map_or(0, |k| k.0.load(Relaxed)));
        Snapshot {
            total: by_insn.iter().sum(),
            by_insn,
            slots: self
                .sites
                .iter()
                .map(|s| {
                    let at = s.at.load(Relaxed);
                    let sure = s.count.load(Relaxed).saturating_sub(s.err.load(Relaxed));
                    (at, if at == 0 { 0 } else { sure })
                })
                .collect(),
        }
    }
}

/// [`Counters`] read at one time.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Snapshot {
    pub(crate) total: u64,
    /// By [`Insn::ALL`]'s order.
    pub(crate) by_insn: [u64; INSNS],
    /// Each slot's site (0: none) and the exceptions known to be its.
    pub(crate) slots: Vec<(u64, u64)>,
}

impl Snapshot {
    /// The sites the table holds.
    pub(crate) fn sites(&self) -> usize {
        self.slots.iter().filter(|s| s.0 != 0).count()
    }

    /// The exceptions not known for sure to be any held site's.
    pub(crate) fn untracked(&self) -> u64 {
        let known: u64 = self.slots.iter().map(|s| s.1).sum();
        self.total.saturating_sub(known)
    }

    /// The `n` sites with the most exceptions since `before` (since the
    /// start without it), most first, then by address.
    pub(crate) fn hottest_since(&self, before: Option<&Snapshot>, n: usize) -> Vec<(u64, u64)> {
        let mut hot: Vec<(u64, u64)> = self
            .slots
            .iter()
            .enumerate()
            .filter(|(_, s)| s.0 != 0)
            .map(|(i, &(at, sure))| {
                // A slot that changed sites counts from its new site's start.
                let was = before
                    .and_then(|b| b.slots.get(i))
                    .filter(|b| b.0 == at)
                    .map_or(0, |b| b.1);
                (at, sure.saturating_sub(was))
            })
            .filter(|s| s.1 > 0)
            .collect();
        hot.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        hot.truncate(n);
        hot
    }
}

/// The line (see the module's documentation): `emulated` exceptions over
/// `window_s` seconds, the counts `now`, the named sites `top`, and the
/// sites patched at load and at first use, and whether sites are still
/// rewritten where they fault.
pub(crate) fn line(
    window_s: f64,
    emulated: u64,
    now: &Snapshot,
    top: &[(String, u64)],
    (at_load, on_first_use, runtime): (u64, u64, bool),
    end: bool,
) -> String {
    use std::fmt::Write;
    let per_s = if window_s > 0.0 {
        emulated as f64 / window_s
    } else {
        0.0
    };
    let mut s = String::with_capacity(400);
    let _ = write!(
        s,
        "native: v=1 emulated_per_s={per_s:.1} total={} by_insn=",
        now.total
    );
    for (i, insn) in Insn::ALL.iter().enumerate() {
        let comma = if i == 0 { "" } else { "," };
        let _ = write!(
            s,
            "{comma}{}:{}",
            insn.name(),
            now.by_insn.get(i).copied().unwrap_or(0)
        );
    }
    s.push_str(" top=");
    if top.is_empty() {
        s.push('-');
    }
    for (i, (site, count)) in top.iter().enumerate() {
        let comma = if i == 0 { "" } else { "," };
        let _ = write!(s, "{comma}{site}:{count}");
    }
    let _ = write!(
        s,
        " patched_at_load={at_load} patched_on_first_use={on_first_use} runtime_patch={} \
         window_s={window_s:.1} sites={} untracked={}",
        if runtime { "on" } else { "off" },
        now.sites(),
        now.untracked()
    );
    if end {
        s.push_str(" end=1");
    }
    s
}

/// How the line names the site `at`: its RVA in the game's executable
/// (`exe`: base and size), else its offset in the module `module` finds
/// (name and base; the name keeps letters, digits, `.`, `_` and `-`), else
/// its address after `@`.
fn site_name(
    at: u64,
    exe: Option<(u64, u64)>,
    module: impl Fn(u64) -> Option<(String, u64)>,
) -> String {
    if let Some((base, size)) = exe
        && at >= base
        && at - base < size
    {
        return format!("{:#x}", at - base);
    }
    match module(at) {
        Some((name, base)) => {
            let name: String = name
                .chars()
                .map(|c| {
                    if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') {
                        c
                    } else {
                        '_'
                    }
                })
                .collect();
            format!("{name}+{:#x}", at.wrapping_sub(base))
        }
        None => format!("@{at:#x}"),
    }
}

/// The module holding `at`: its file name and base.
fn module_at(at: u64) -> Option<(String, u64)> {
    use windows_sys::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        GetModuleFileNameW, GetModuleHandleExW,
    };
    let mut module = std::ptr::null_mut();
    // SAFETY: looks up the module holding `at`; no reference taken.
    let found = unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            at as *const u16,
            &mut module,
        )
    };
    if found == 0 {
        return None;
    }
    let mut path = [0u16; 260];
    // SAFETY: `module` is a loaded module; the buffer's length is passed.
    let len = unsafe { GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) } as usize;
    let path = String::from_utf16_lossy(path.get(..len).unwrap_or(&[]));
    let name = path.rsplit('\\').next().unwrap_or(&path);
    Some((
        if name.is_empty() { "module" } else { name }.to_owned(),
        module as u64,
    ))
}

/// The process's counts.
static COUNTERS: Counters = Counters::new();
/// Sites rewritten as images were loaded.
static PATCHED_AT_LOAD: AtomicU64 = AtomicU64::new(0);
/// The game's executable: base and size (0 until it is loaded).
static EXE_BASE: AtomicU64 = AtomicU64::new(0);
static EXE_SIZE: AtomicU64 = AtomicU64::new(0);
/// The lines are written ([`SWITCH`]).
static LINES: AtomicBool = AtomicBool::new(false);
/// The end's line was written: no other follows.
static ENDED: AtomicBool = AtomicBool::new(false);
/// When counting started, for the end's window.
static STARTED: OnceLock<Instant> = OnceLock::new();

/// One illegal-instruction exception the handler resolved: `insn` at `at`.
#[inline]
pub(crate) fn emulated(insn: Insn, at: u64) {
    COUNTERS.record(insn, at);
}

/// An image was mapped: the game's executable (`exe`) names sites by RVA.
pub(crate) fn image_loaded(base: usize, size: usize, exe: bool) {
    if exe {
        EXE_BASE.store(base as u64, Relaxed);
        EXE_SIZE.store(size as u64, Relaxed);
    }
}

/// `sites` of title code were rewritten at load, so that they never fault.
pub(crate) fn patched_at_load(sites: usize) {
    PATCHED_AT_LOAD.fetch_add(sites as u64, Relaxed);
}

/// Sites patched at load and where they first faulted, and whether sites
/// are still rewritten where they fault.
fn patched() -> (u64, u64, bool) {
    (
        PATCHED_AT_LOAD.load(Relaxed),
        crate::console_insn::patched_on_first_use(),
        crate::console_insn::patch_at_runtime(),
    )
}

/// The counts the line gives as `patched_at_load` and `patched_on_first_use`
/// (tests of the passes that count them).
#[cfg(test)]
pub(crate) fn patched_counts() -> (u64, u64) {
    let (at_load, on_first_use, _) = patched();
    (at_load, on_first_use)
}

/// `sites` with their names (see [`site_name`]).
fn named(sites: &[(u64, u64)]) -> Vec<(String, u64)> {
    let size = EXE_SIZE.load(Relaxed);
    let exe = (size != 0).then(|| (EXE_BASE.load(Relaxed), size));
    sites
        .iter()
        .map(|&(at, count)| (site_name(at, exe, module_at), count))
        .collect()
}

/// Starts the lines unless [`SWITCH`] says off: a thread writes one every
/// [`EVERY`], and [`finish`] the last, called at the process's exit
/// (`crate::threads`), when its console closes, or from the C runtime's
/// exit functions. Call once, as the handler is installed.
pub(crate) fn start() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        STARTED.get_or_init(Instant::now);
        let on = std::env::var_os(SWITCH).is_none() || larp_core::switch::on(SWITCH);
        LINES.store(on, Relaxed);
        if !on {
            tracing::info!("native: no lines ({SWITCH}=0); emulated instructions are still counted");
            return;
        }
        tracing::info!(
            "native: emulated instructions counted by kind and site, a line every {} s and one at the end ({SWITCH}=0 stops them)",
            EVERY.as_secs()
        );
        let spawned = std::thread::Builder::new()
            .name("native-stats".into())
            .spawn(every_window);
        if let Err(e) = spawned {
            tracing::warn!("native: no line every {} s: {e}", EVERY.as_secs());
        }
        // SAFETY: registers functions with the system's and the C runtime's
        // static lifetime and calling conventions.
        unsafe {
            SetConsoleCtrlHandler(Some(on_console_event), 1);
            atexit(at_exit);
        }
    });
}

/// The window's line, every [`EVERY`], until the end's.
fn every_window() {
    let mut before = COUNTERS.snapshot();
    let mut since = Instant::now();
    loop {
        std::thread::sleep(EVERY);
        let now_at = Instant::now();
        let now = COUNTERS.snapshot();
        if ENDED.load(Relaxed) {
            return;
        }
        let window_s = now_at.duration_since(since).as_secs_f64();
        let top = named(&now.hottest_since(Some(&before), TOP));
        let emulated = now.total.saturating_sub(before.total);
        tracing::info!("{}", line(window_s, emulated, &now, &top, patched(), false));
        before = now;
        since = now_at;
    }
}

/// The end's line, once: its window is the whole run. Nothing when the
/// lines are off.
pub(crate) fn finish() {
    if !LINES.load(Relaxed) || ENDED.swap(true, Relaxed) {
        return;
    }
    let now = COUNTERS.snapshot();
    let window_s = STARTED.get().map_or(0.0, |s| s.elapsed().as_secs_f64());
    let top = named(&now.hottest_since(None, TOP_AT_END));
    tracing::info!("{}", line(window_s, now.total, &now, &top, patched(), true));
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn SetConsoleCtrlHandler(handler: Option<extern "system" fn(u32) -> i32>, add: i32) -> i32;
}

unsafe extern "C" {
    fn atexit(f: extern "C" fn()) -> i32;
}

/// Ctrl+C, Ctrl+Break, the console closed, logoff, shutdown: the process
/// ends, the end's line first; the next handler decides the rest.
extern "system" fn on_console_event(event: u32) -> i32 {
    if matches!(event, 0 | 1 | 2 | 5 | 6) {
        finish();
    }
    0
}

/// The C runtime's exit, when no title image detached first (which calls
/// [`finish`] before ending the other threads).
extern "C" fn at_exit() {
    finish();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty() -> Snapshot {
        Snapshot {
            total: 0,
            by_insn: [0; INSNS],
            slots: vec![(0, 0); SLOTS],
        }
    }

    /// Every instruction the handler emulates, told from its encoding, with
    /// the prefixes compilers put before them.
    #[test]
    fn native_stats_classifies_amd_only_encodings() {
        let cases: &[(&[u8], Insn)] = &[
            // insertq xmm1, xmm2, 8, 4 / insertq xmm1, xmm2 / with REX.
            (&[0xf2, 0x0f, 0x78, 0xca, 0x08, 0x04], Insn::Insertq),
            (&[0xf2, 0x0f, 0x79, 0xca], Insn::Insertq),
            (&[0xf2, 0x45, 0x0f, 0x78, 0xca, 0x08, 0x04], Insn::Insertq),
            // extrq xmm0, 8, 4 / extrq xmm1, xmm2.
            (&[0x66, 0x0f, 0x78, 0xc0, 0x08, 0x04], Insn::Extrq),
            (&[0x66, 0x41, 0x0f, 0x79, 0xca], Insn::Extrq),
            // movntss [rax], xmm0 / movntsd [rcx+8], xmm1.
            (&[0xf3, 0x0f, 0x2b, 0x00], Insn::Movntss),
            (&[0xf2, 0x0f, 0x2b, 0x49, 0x08], Insn::Movntsd),
            // clzero, with an address-size prefix too.
            (&[0x0f, 0x01, 0xfc], Insn::Clzero),
            (&[0x67, 0x0f, 0x01, 0xfc], Insn::Clzero),
            (&[0x0f, 0x01, 0xfa], Insn::Monitorx),
            (&[0x0f, 0x01, 0xfb], Insn::Mwaitx),
            (&[0x0f, 0x01, 0xfd], Insn::Rdpru),
            // rdpid rax / rdpid r9.
            (&[0xf3, 0x0f, 0xc7, 0xf8], Insn::Rdpid),
            (&[0xf3, 0x41, 0x0f, 0xc7, 0xf9], Insn::Rdpid),
            // clwb [rax] / clwb [r8+0x40].
            (&[0x66, 0x0f, 0xae, 0x30], Insn::Clwb),
            (&[0x66, 0x41, 0x0f, 0xae, 0x70, 0x40], Insn::Clwb),
            // What every host has: movntps, movntpd, rdseed, clflushopt, a
            // short jump (a patched site), ud2; and too few bytes.
            (&[0x0f, 0x2b, 0x00], Insn::Other),
            (&[0x66, 0x0f, 0x2b, 0x00], Insn::Other),
            (&[0x0f, 0xc7, 0xf8], Insn::Other),
            (&[0x66, 0x0f, 0xae, 0x38], Insn::Other),
            (&[0xeb, 0x04], Insn::Other),
            (&[0x0f, 0x0b], Insn::Other),
            (&[0x0f, 0x01], Insn::Other),
            (&[], Insn::Other),
        ];
        for &(code, want) in cases {
            assert_eq!(Insn::of(code), want, "{code:02x?}");
        }
    }

    /// Eight threads at once on four sites: no count is lost.
    #[test]
    fn native_stats_counts_exactly_under_many_threads() {
        const THREADS: u64 = 8;
        const EACH: u64 = 60_000;
        let counters = Counters::new();
        std::thread::scope(|scope| {
            for _ in 0..THREADS {
                let counters = &counters;
                scope.spawn(move || {
                    for i in 0..EACH {
                        let insn = Insn::ALL[(i % 3) as usize];
                        counters.record(insn, 0x7ff6_0000_1000 + (i % 4) * 0x10);
                    }
                });
            }
        });
        let now = counters.snapshot();
        assert_eq!(now.total, THREADS * EACH);
        assert_eq!(now.by_insn[0], THREADS * EACH / 3);
        assert_eq!(now.by_insn[1], THREADS * EACH / 3);
        assert_eq!(now.by_insn[2], THREADS * EACH / 3);
        assert_eq!(now.by_insn[3..].iter().sum::<u64>(), 0);
        assert_eq!(now.sites(), 4);
        assert_eq!(now.untracked(), 0);
        let hot = now.hottest_since(None, 8);
        assert_eq!(
            hot,
            (0..4u64)
                .map(|k| (0x7ff6_0000_1000 + k * 0x10, THREADS * EACH / 4))
                .collect::<Vec<_>>()
        );
    }

    /// More sites than the table holds: the hot ones stay, counted exactly,
    /// one that turns hot late takes a cold one's place, and what the table
    /// cannot name is `untracked`.
    #[test]
    fn native_stats_hot_table_keeps_hot_sites_when_full() {
        let counters = Box::new(Counters::new());
        let hot = 0x7ff6_1234_5000;
        let late = 0x7ff6_9999_0000;
        for _ in 0..1000 {
            counters.record(Insn::Extrq, hot);
        }
        let cold = 4 * SLOTS as u64;
        for k in 0..cold {
            counters.record(Insn::Clzero, 0x1_0000_0000 + k * 0x40);
        }
        for _ in 0..10 {
            counters.record(Insn::Extrq, hot);
        }
        for _ in 0..500 {
            counters.record(Insn::Insertq, late);
        }
        let now = counters.snapshot();
        assert_eq!(now.total, 1010 + cold + 500);
        assert_eq!(now.sites(), SLOTS, "the table is full");
        assert_eq!(now.hottest_since(None, 2), vec![(hot, 1010), (late, 500)]);
        // Each cold site left in the table is known for its one exception;
        // the others are not.
        assert_eq!(now.untracked(), cold - (SLOTS as u64 - 2));
        // A window counts only its own exceptions, also for a site that
        // took another's slot.
        let before = now;
        for _ in 0..7 {
            counters.record(Insn::Insertq, late);
        }
        counters.record(Insn::Extrq, hot);
        let after = counters.snapshot();
        assert_eq!(
            after.hottest_since(Some(&before), 8),
            vec![(late, 7), (hot, 1)]
        );
    }

    /// The line, to the byte, for a window and for the end of the game.
    #[test]
    fn native_stats_line_has_the_documented_form() {
        let mut now = empty();
        now.total = 40620;
        now.by_insn[1] = 40000;
        now.by_insn[4] = 620;
        now.slots[3] = (0x7ff6_04fb_0bd7, 40000);
        now.slots[9] = (0x7ff6_0001_2340, 600);
        let top = [
            ("0x4fb0bd7".to_string(), 3900),
            ("0x12340".to_string(), 162),
        ];
        assert_eq!(
            line(5.0, 4062, &now, &top, (6, 9, false), false),
            "native: v=1 emulated_per_s=812.4 total=40620 \
             by_insn=insertq:0,extrq:40000,movntss:0,movntsd:0,clzero:620,monitorx:0,mwaitx:0,clwb:0,rdpid:0,rdpru:0,other:0 \
             top=0x4fb0bd7:3900,0x12340:162 patched_at_load=6 patched_on_first_use=9 \
             runtime_patch=off window_s=5.0 sites=2 untracked=20"
        );
        assert_eq!(
            line(0.0, 0, &empty(), &[], (0, 0, true), true),
            "native: v=1 emulated_per_s=0.0 total=0 \
             by_insn=insertq:0,extrq:0,movntss:0,movntsd:0,clzero:0,monitorx:0,mwaitx:0,clwb:0,rdpid:0,rdpru:0,other:0 \
             top=- patched_at_load=0 patched_on_first_use=0 runtime_patch=on window_s=0.0 sites=0 untracked=0 end=1"
        );
        // Sites: an RVA in the game's executable, an offset in another
        // module (its name without spaces), an address in none.
        let module = |at: u64| {
            (0x7ffa_0000_0000..0x7ffa_0010_0000)
                .contains(&at)
                .then(|| ("nt dll.dll".to_string(), 0x7ffa_0000_0000))
        };
        let exe = Some((0x7ff6_0000_0000, 0x0800_0000));
        assert_eq!(site_name(0x7ff6_04fb_0bd7, exe, module), "0x4fb0bd7");
        assert_eq!(
            site_name(0x7ffa_0000_1234, exe, module),
            "nt_dll.dll+0x1234"
        );
        assert_eq!(site_name(0x1_2000_0040, exe, module), "@0x120000040");
        assert_eq!(
            site_name(0x7ff6_04fb_0bd7, None, |_| None),
            "@0x7ff604fb0bd7"
        );
    }

    /// Marks the test process's child, which runs the illegal instruction.
    const CHILD: &str = "LARP_NATIVE_STATS_TEST_CHILD";
    /// Times the child runs it.
    const RUNS: u64 = 2000;

    /// Whether this processor runs SSE4a (CPUID 8000_0001h, ECX bit 6): then
    /// `extrq` raises nothing to count.
    fn host_has_sse4a() -> bool {
        use std::arch::x86_64::__cpuid;
        __cpuid(0x8000_0000).eax >= 0x8000_0001 && __cpuid(0x8000_0001).ecx & 1 << 6 != 0
    }

    /// A real `extrq` on a host without SSE4a: an illegal-instruction
    /// exception that the layer's vectored handler emulates and counts. Run
    /// in a child process (this test binary again), so that the handler is
    /// the process's own and a fault there ends only the child.
    #[test]
    fn native_stats_real_illegal_instruction_is_counted() {
        if std::env::var_os(CHILD).is_some() {
            child();
            return;
        }
        if host_has_sse4a() {
            eprintln!("native_stats: this processor runs SSE4a, no exception to count");
            return;
        }
        let exe = std::env::current_exe().expect("the test binary");
        let out = std::process::Command::new(exe)
            .args([
                "--exact",
                "native_stats::tests::native_stats_real_illegal_instruction_is_counted",
                "--nocapture",
                "--test-threads=1",
            ])
            .env(CHILD, "1")
            .output()
            .expect("the child runs");
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            out.status.success(),
            "child: {:?}\n{stdout}\n{stderr}",
            out.status
        );
        let said = stdout
            .lines()
            // The harness's `test ... ` may start the same line.
            .find_map(|l| l.split_once("native-stats-child: ").map(|(_, said)| said))
            .unwrap_or_else(|| panic!("no result from the child:\n{stdout}\n{stderr}"));
        let field = |key: &str| {
            said.split(' ')
                .find_map(|kv| kv.strip_prefix(key)?.strip_prefix('='))
                .unwrap_or_else(|| panic!("no {key} in {said}"))
        };
        assert_eq!(field("value"), "0xaf", "extrq's result");
        assert_eq!(field("total"), RUNS.to_string());
        assert_eq!(field("extrq"), RUNS.to_string());
        assert_eq!(field("at_site"), RUNS.to_string());
        // The site by its RVA in the executable, in the line itself.
        let rva = field("rva");
        let line = said.split_once("line=").map(|(_, l)| l).expect("the line");
        assert!(line.starts_with("native: v=1 "), "{line}");
        assert!(line.contains(&format!(" total={RUNS} ")), "{line}");
        assert!(line.contains(&format!(",extrq:{RUNS},")), "{line}");
        assert!(line.contains(&format!(" top={rva}:{RUNS} ")), "{line}");
        eprintln!("native_stats: child said {said}");
    }

    /// The child: installs the layer's vectored handler, runs `extrq` RUNS
    /// times, and prints what was counted.
    fn child() {
        use windows_sys::Win32::System::Diagnostics::Debug::{
            AddVectoredExceptionHandler, RemoveVectoredExceptionHandler,
        };
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        // SAFETY: the layer's handler, as `crate::crash::report_crashes` installs it.
        let handler = unsafe { AddVectoredExceptionHandler(1, Some(crate::crash::handler)) };
        assert!(!handler.is_null());
        let mut site = 0u64;
        let mut value = 0u64;
        let started = std::time::Instant::now();
        for _ in 0..RUNS {
            let mut x: u64 = 0xabcd_1234_5678_9af0;
            // SAFETY: `extrq xmm0, 8, 4` (66 0f 78 c0 08 04) on xmm0, which is
            // declared clobbered; the handler emulates it on this host.
            unsafe {
                std::arch::asm!(
                    "movq xmm0, {x}",
                    "lea {site}, [rip + 2f]",
                    "2:",
                    ".byte 0x66, 0x0f, 0x78, 0xc0, 0x08, 0x04",
                    "movq {x}, xmm0",
                    x = inout(reg) x,
                    site = out(reg) site,
                    out("xmm0") _,
                );
            }
            value = x;
        }
        let per_exception = started.elapsed().as_nanos() / u128::from(RUNS);
        // SAFETY: the handle `AddVectoredExceptionHandler` gave.
        unsafe { RemoveVectoredExceptionHandler(handler) };
        // SAFETY: the module handle of this process's executable.
        let exe = unsafe { GetModuleHandleW(std::ptr::null()) } as u64;
        // The test binary stands for the game's executable.
        image_loaded(exe as usize, 0x1000_0000, true);
        let now = COUNTERS.snapshot();
        let at_site = now.slots.iter().find(|s| s.0 == site).map_or(0, |s| s.1);
        let top = named(&now.hottest_since(None, TOP_AT_END));
        let line = line(1.0, now.total, &now, &top, patched(), false);
        println!(
            "native-stats-child: value={value:#x} total={} extrq={} at_site={at_site} rva={:#x} \
             ns_per_exception={per_exception} line={line}",
            now.total,
            now.by_insn[Insn::Extrq as usize],
            site - exe,
        );
    }

    /// What counting adds to each exception, in nanoseconds a call. A
    /// measurement, not a check:
    /// `cargo test --release -p larp-loader native_stats_cost -- --ignored --nocapture`.
    #[test]
    #[ignore = "a measurement; run it in a release build"]
    fn native_stats_cost_per_call() {
        use std::hint::black_box;
        const N: u64 = 20_000_000;
        let ns = |started: std::time::Instant, calls: u64| {
            started.elapsed().as_nanos() as f64 / calls as f64
        };
        let extrq = [
            0x66, 0x0f, 0x78, 0xc0, 0x08, 0x04, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90, 0x90,
            0x90,
        ];
        // The handler's whole addition: the bytes told, the exception counted,
        // at one of 64 sites (the table has room).
        let counters = Box::new(Counters::new());
        let started = std::time::Instant::now();
        for i in 0..N {
            let insn = Insn::of(black_box(&extrq));
            counters.record(insn, black_box(0x7ff6_0000_1000 + (i & 63) * 16));
        }
        let handler = ns(started, N);
        // One site, one thread.
        let started = std::time::Instant::now();
        for _ in 0..N {
            counters.record(Insn::Extrq, black_box(0x7ff6_0000_1000));
        }
        let one_site = ns(started, N);
        // Six threads on one site: the worst sharing of its cache line.
        let counters = Box::new(Counters::new());
        let started = std::time::Instant::now();
        std::thread::scope(|scope| {
            for _ in 0..6 {
                let counters = &counters;
                scope.spawn(move || {
                    for _ in 0..N / 6 {
                        counters.record(Insn::Extrq, black_box(0x7ff6_0000_1000));
                    }
                });
            }
        });
        let contended = ns(started, N / 6);
        // The table full: every call a new site, which takes the least
        // counted one's place.
        let counters = Box::new(Counters::new());
        let started = std::time::Instant::now();
        for i in 0..N {
            counters.record(Insn::Clzero, black_box(0x1_0000_0000 + i * 64));
        }
        let full = ns(started, N);
        assert_eq!(counters.snapshot().total, N);
        eprintln!(
            "native_stats cost per call: classify + record (64 sites) {handler:.1} ns; record, one site \
             {one_site:.1} ns; 6 threads on one site {contended:.1} ns per thread's call; table full, \
             new site each call {full:.1} ns"
        );
    }
}
