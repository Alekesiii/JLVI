//! The native versions against the title's code, bit for bit.
//!
//! The title's routine is read from the executable named by
//! `LARP_TEST_TITLE_EXE` (never stored here), checked against the build's
//! hash and the routine's, and run from a page of ours with its `clzero`
//! loops rewritten by the loader exactly as at load
//! (`larp_loader::patch_clzero_loops_in`) and the loader's exception handler
//! installed (`larp_loader::report_crashes`), which runs the thunk's own
//! `clzero` for a block on 32 bytes: the title's code as the layer runs it.
//! Without the variable the tests that need it say so and pass, and the
//! model tests still run. `LARP_TEST_NATIVE_INPUTS` sets how many random
//! inputs (20 000 by default; the proof of `opti/recherche/natif-fonctions-20261212.md`
//! ran 2 000 000).

use super::{
    STATE_RESET_SLOW, state_reset, state_reset_model, state_reset_registers, state_reset_wraps,
};
use std::sync::atomic::Ordering;
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READ, PAGE_READWRITE, VirtualAlloc,
    VirtualFree, VirtualProtect,
};

/// The build the table describes.
const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// Every register a call can change or must keep, as the trampoline loads
/// and stores them: the general registers by number (rsp's slot unused), the
/// flags, the 16 ymm registers whole.
#[repr(C, align(32))]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Ctx {
    gpr: [u64; 16],
    flags: u64,
    pad: [u64; 3],
    ymm: [[u64; 4]; 16],
}

const RCX: usize = 1;
const RSP: usize = 4;
/// The arithmetic flags (CF, PF, AF, ZF, SF, OF), and what an equal compare
/// leaves of them (ZF and PF).
const ARITHMETIC: u64 = 0x8D5;
const EQUAL: u64 = 0x44;

/// Calls `f` with every register `input` holds and stores in `output` every
/// register it returns with; keeps the caller's callee-saved registers
/// (xmm6 to xmm15 included). The callee is entered with the stack aligned
/// as a call leaves it.
///
/// # Safety
/// `f` is code that returns to its caller with the stack as it found it.
#[unsafe(naked)]
unsafe extern "win64" fn run_with(f: usize, input: *const Ctx, output: *mut Ctx) {
    core::arch::naked_asm!(
        "push rbx",
        "push rbp",
        "push rdi",
        "push rsi",
        "push r12",
        "push r13",
        "push r14",
        "push r15",
        "sub rsp, 200",
        "movdqa [rsp], xmm6",
        "movdqa [rsp + 16], xmm7",
        "movdqa [rsp + 32], xmm8",
        "movdqa [rsp + 48], xmm9",
        "movdqa [rsp + 64], xmm10",
        "movdqa [rsp + 80], xmm11",
        "movdqa [rsp + 96], xmm12",
        "movdqa [rsp + 112], xmm13",
        "movdqa [rsp + 128], xmm14",
        "movdqa [rsp + 144], xmm15",
        "mov [rsp + 160], r8",
        "mov [rsp + 168], rcx",
        "vmovdqu ymm0, [rdx + 160]",
        "vmovdqu ymm1, [rdx + 192]",
        "vmovdqu ymm2, [rdx + 224]",
        "vmovdqu ymm3, [rdx + 256]",
        "vmovdqu ymm4, [rdx + 288]",
        "vmovdqu ymm5, [rdx + 320]",
        "vmovdqu ymm6, [rdx + 352]",
        "vmovdqu ymm7, [rdx + 384]",
        "vmovdqu ymm8, [rdx + 416]",
        "vmovdqu ymm9, [rdx + 448]",
        "vmovdqu ymm10, [rdx + 480]",
        "vmovdqu ymm11, [rdx + 512]",
        "vmovdqu ymm12, [rdx + 544]",
        "vmovdqu ymm13, [rdx + 576]",
        "vmovdqu ymm14, [rdx + 608]",
        "vmovdqu ymm15, [rdx + 640]",
        "push qword ptr [rdx + 128]",
        "popfq",
        "mov rax, [rdx]",
        "mov rcx, [rdx + 8]",
        "mov rbx, [rdx + 24]",
        "mov rbp, [rdx + 40]",
        "mov rsi, [rdx + 48]",
        "mov rdi, [rdx + 56]",
        "mov r8, [rdx + 64]",
        "mov r9, [rdx + 72]",
        "mov r10, [rdx + 80]",
        "mov r11, [rdx + 88]",
        "mov r12, [rdx + 96]",
        "mov r13, [rdx + 104]",
        "mov r14, [rdx + 112]",
        "mov r15, [rdx + 120]",
        "mov rdx, [rdx + 16]",
        "call qword ptr [rsp + 168]",
        "mov [rsp + 176], rax",
        "pushfq",
        "pop rax",
        "mov [rsp + 184], rax",
        "mov rax, [rsp + 160]",
        "mov [rax + 8], rcx",
        "mov [rax + 16], rdx",
        "mov [rax + 24], rbx",
        "mov [rax + 40], rbp",
        "mov [rax + 48], rsi",
        "mov [rax + 56], rdi",
        "mov [rax + 64], r8",
        "mov [rax + 72], r9",
        "mov [rax + 80], r10",
        "mov [rax + 88], r11",
        "mov [rax + 96], r12",
        "mov [rax + 104], r13",
        "mov [rax + 112], r14",
        "mov [rax + 120], r15",
        "mov rcx, [rsp + 176]",
        "mov [rax], rcx",
        "mov rcx, [rsp + 184]",
        "mov [rax + 128], rcx",
        "vmovdqu [rax + 160], ymm0",
        "vmovdqu [rax + 192], ymm1",
        "vmovdqu [rax + 224], ymm2",
        "vmovdqu [rax + 256], ymm3",
        "vmovdqu [rax + 288], ymm4",
        "vmovdqu [rax + 320], ymm5",
        "vmovdqu [rax + 352], ymm6",
        "vmovdqu [rax + 384], ymm7",
        "vmovdqu [rax + 416], ymm8",
        "vmovdqu [rax + 448], ymm9",
        "vmovdqu [rax + 480], ymm10",
        "vmovdqu [rax + 512], ymm11",
        "vmovdqu [rax + 544], ymm12",
        "vmovdqu [rax + 576], ymm13",
        "vmovdqu [rax + 608], ymm14",
        "vmovdqu [rax + 640], ymm15",
        "movdqa xmm6, [rsp]",
        "movdqa xmm7, [rsp + 16]",
        "movdqa xmm8, [rsp + 32]",
        "movdqa xmm9, [rsp + 48]",
        "movdqa xmm10, [rsp + 64]",
        "movdqa xmm11, [rsp + 80]",
        "movdqa xmm12, [rsp + 96]",
        "movdqa xmm13, [rsp + 112]",
        "movdqa xmm14, [rsp + 128]",
        "movdqa xmm15, [rsp + 144]",
        "vzeroupper",
        "add rsp, 200",
        "pop r15",
        "pop r14",
        "pop r13",
        "pop r12",
        "pop rsi",
        "pop rdi",
        "pop rbp",
        "pop rbx",
        "ret",
    );
}

fn call(f: usize, input: &Ctx) -> Ctx {
    let mut output = Ctx {
        gpr: [0; 16],
        flags: 0,
        pad: [0; 3],
        ymm: [[0; 4]; 16],
    };
    // SAFETY: `f` is the title's routine or a version of it, which returns
    // with the stack as it found it; `input` names a block it may write.
    unsafe { run_with(f, input, &mut output) };
    output.gpr[RSP] = 0;
    output
}

/// xorshift64*: the inputs, reproducible from a seed.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    /// Registers to call with: random, or one of the edges (all clear, all
    /// set, alternate bits) for each register, and random arithmetic flags
    /// (DF, TF clear; IF and bit 1 set as user code runs).
    fn ctx(&mut self, rcx: u64) -> Ctx {
        let edges = [0, u64::MAX, 0x5555_5555_5555_5555, 0xAAAA_AAAA_AAAA_AAAA];
        let value = |rng: &mut Rng| match rng.below(8) {
            k @ 0..=3 => edges[k as usize],
            _ => rng.next(),
        };
        let mut gpr = [0u64; 16];
        for g in gpr.iter_mut() {
            *g = value(self);
        }
        gpr[RCX] = rcx;
        gpr[RSP] = 0;
        let mut ymm = [[0u64; 4]; 16];
        for y in ymm.iter_mut().flatten() {
            *y = value(self);
        }
        Ctx {
            gpr,
            flags: 0x202 | (self.next() & ARITHMETIC),
            pad: [0; 3],
            ymm,
        }
    }
}

/// Committed memory of ours, freed on drop.
struct Pages {
    at: *mut u8,
    len: usize,
}

impl Pages {
    fn new(len: usize) -> Self {
        // SAFETY: a fresh allocation.
        let at = unsafe {
            VirtualAlloc(
                std::ptr::null(),
                len,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_READWRITE,
            )
        } as *mut u8;
        assert!(!at.is_null(), "VirtualAlloc");
        Pages { at, len }
    }

    fn bytes(&self) -> &[u8] {
        // SAFETY: our committed pages.
        unsafe { std::slice::from_raw_parts(self.at, self.len) }
    }

    fn bytes_mut(&mut self) -> &mut [u8] {
        // SAFETY: our committed pages.
        unsafe { std::slice::from_raw_parts_mut(self.at, self.len) }
    }

    fn executable(&mut self) {
        let mut old = 0;
        // SAFETY: our pages.
        assert_ne!(
            unsafe { VirtualProtect(self.at as _, self.len, PAGE_EXECUTE_READ, &mut old) },
            0
        );
    }
}

impl Drop for Pages {
    fn drop(&mut self) {
        // SAFETY: ours, and nothing runs in them any more.
        unsafe { VirtualFree(self.at as _, 0, MEM_RELEASE) };
    }
}

/// The room a block's test buffer has: the block (0xDAE0 bytes written at
/// most), and room before and after it that must stay as it was.
const BUFFER: usize = 0x1_0000;
const BLOCK: usize = 0xDAE0;

/// Fills `buffer` for one input: one random byte everywhere (never 0, so
/// a zero written shows) and random quadwords at random places.
fn fill(buffer: &mut [u8], rng: &mut Rng) {
    let byte = 1 + rng.below(255) as u8;
    buffer.fill(byte);
    for _ in 0..256 {
        let at = rng.below((buffer.len() - 8) as u64) as usize;
        buffer[at..at + 8].copy_from_slice(&rng.next().to_le_bytes());
    }
}

/// Where the block starts in the buffer: on 64 bytes or on 32 and not 64,
/// at a random place; the edges (the buffer's first and last places, and
/// the zeroed range starting or ending on a page) are among them.
fn place(rng: &mut Rng) -> usize {
    let last = (BUFFER - BLOCK - 64) / 32;
    match rng.below(16) {
        0 => 32,
        1 => 64,
        2 => last * 32,
        // the zeroed range from a page's first byte: rcx + 0x40 on a page
        3 => 0x1000 - 0x40,
        // ... or from rcx + 0x20 on a page (a block on 32 bytes)
        4 => 0x1000 - 0x20,
        // the zeroed range ending on a page: rcx + 0x7440 on 0x2000... (0x2000 * 4)
        5 => 0x8000 - 0x7440,
        _ => 32 * (1 + rng.below(last as u64) as usize),
    }
}

/// What the routine must leave in the registers, by the model: the six it
/// sets, ymm0 zero, the upper halves of the others cleared, the flags of an
/// equal compare, everything else as it was.
fn expected(input: &Ctx) -> Ctx {
    let mut out = *input;
    for (number, value) in state_reset_registers(input.gpr[RCX]) {
        out.gpr[number] = value;
    }
    out.flags = input.flags & !ARITHMETIC | EQUAL;
    out.ymm[0] = [0; 4];
    for y in out.ymm.iter_mut().skip(1) {
        y[2] = 0;
        y[3] = 0;
    }
    out
}

fn inputs(default: usize) -> usize {
    std::env::var("LARP_TEST_NATIVE_INPUTS")
        .ok()
        .and_then(|v| v.trim().parse().ok())
        .unwrap_or(default)
}

/// Runs `f` on `inputs` random blocks and checks memory and registers
/// against the model. Returns how many blocks were on 32 bytes and not 64.
fn against_model(f: usize, count: usize, seed: u64) -> usize {
    let mut rng = Rng(seed);
    let mut run = Pages::new(BUFFER);
    let mut model = vec![0u8; BUFFER];
    let mut on_32 = 0;
    for i in 0..count {
        let at = place(&mut rng);
        fill(run.bytes_mut(), &mut rng);
        model.copy_from_slice(run.bytes());
        let rcx = run.at as u64 + at as u64;
        on_32 += usize::from(rcx % 64 == 32);
        let input = rng.ctx(rcx);
        let output = call(f, &input);
        state_reset_model(&mut model, rcx, at);
        assert!(
            run.bytes() == &model[..],
            "input {i} (seed {seed:#x}, block at +{at:#x}): memory differs from the model"
        );
        assert_eq!(
            output,
            expected(&input),
            "input {i} (seed {seed:#x}, block at +{at:#x}): registers"
        );
    }
    on_32
}

#[test]
fn the_native_state_reset_does_what_the_title_routine_does() {
    let on_32 = against_model(state_reset as *const () as usize, 4000, 0x5EED_0001);
    assert!(
        on_32 > 1000,
        "blocks on 32 bytes and not 64 were tried ({on_32})"
    );
}

#[test]
fn the_wrap_checks_are_the_routines() {
    // The five ranges of rcx each check refuses, one after the other, cover
    // 2^64 - 0x7440 to 2^64 - 0x41: rcx + 0x70C0 above 2^64 - 0x381 from
    // rcx = 2^64 - 0x7440, rcx + 0x40 above 2^64 - 0x3981 to rcx = 2^64 - 0x41.
    assert!(!state_reset_wraps(0));
    assert!(!state_reset_wraps(0x7FFF_FFFF_0000));
    assert!(!state_reset_wraps(0u64.wrapping_sub(0x7441)));
    assert!(state_reset_wraps(0u64.wrapping_sub(0x7440)));
    assert!(state_reset_wraps(0u64.wrapping_sub(0x41)));
    // From 2^64 - 0x40 every pointer has wrapped to a small value again and
    // every check passes (the routine then zeroes there, and faults).
    assert!(!state_reset_wraps(0u64.wrapping_sub(0x40)));
    assert!(!state_reset_wraps(u64::MAX));
    // Every boundary between two checks' ranges is refused by one of them.
    for k in 0x41..=0x7440u64 {
        assert!(state_reset_wraps(0u64.wrapping_sub(k)), "2^64 - {k:#x}");
    }
}

/// The title's routine as the layer runs it, from the executable, with the
/// table's entry: None without `LARP_TEST_TITLE_EXE`.
struct Title {
    /// The routine at its own address, its loops rewritten.
    code: Pages,
    /// The same with a `ret` at its path for wrapping addresses, to see the
    /// registers it goes there with.
    stopped: Pages,
    slow_offset: usize,
}

fn title() -> Option<Title> {
    let Some(path) = std::env::var_os("LARP_TEST_TITLE_EXE") else {
        eprintln!(
            "LARP_TEST_TITLE_EXE is not set: the title's code is not run (the model tests still are)"
        );
        return None;
    };
    let data = std::fs::read(&path).expect("the title's executable");
    assert_eq!(
        blake3::hash(&data).to_hex().as_str(),
        BUILD,
        "the executable is the build of the table"
    );
    let funcs = crate::hooks::hooks(BUILD)
        .and_then(|h| h.native_funcs)
        .expect("the build's native functions");
    let f = funcs.state_reset;
    let info = larp_pe::ImageInfo::parse(&data).expect("a PE image");
    let offset = info
        .rva_to_file_offset(f.function.rva as u32)
        .expect("the routine in the file") as usize;
    let body = &data[offset..offset + f.len];
    assert_eq!(
        blake3::hash(body).to_hex().as_str(),
        f.blake3,
        "the routine's bytes are the table's"
    );
    assert_eq!(
        &body[..f.function.entry.len()],
        f.function.entry,
        "the routine's first instructions"
    );
    for &(at, bytes) in f.loops {
        assert_eq!(&body[at..at + 12], &bytes, "a zeroing loop at +{at:#x}");
    }
    // Installs the loader's handler (the title's console instructions, as in
    // a run), once for the process.
    static HANDLER: std::sync::Once = std::sync::Once::new();
    HANDLER.call_once(larp_loader::report_crashes);
    let load = |stop: bool| {
        let mut code = Pages::new(0x1000);
        code.bytes_mut()[..f.len].copy_from_slice(body);
        // SAFETY: our page, run by nobody yet.
        let loops = unsafe { larp_loader::patch_clzero_loops_in(&mut code.bytes_mut()[..f.len]) }
            .expect("the loops rewritten as at load");
        assert_eq!(
            loops,
            f.loops.len(),
            "every zeroing loop of the table rewritten, and no other"
        );
        if stop {
            code.bytes_mut()[f.slow - f.function.rva] = 0xC3;
        }
        code.executable();
        code
    };
    Some(Title {
        code: load(false),
        stopped: load(true),
        slow_offset: f.slow - f.function.rva,
    })
}

/// Both versions on the same inputs: the same memory, the same registers,
/// and both as the model says.
fn against_title(title: &Title, count: usize, seed: u64) -> (usize, usize) {
    let mut rng = Rng(seed);
    let mut a = Pages::new(BUFFER);
    let mut b = Pages::new(BUFFER);
    let mut model = vec![0u8; BUFFER];
    let native = state_reset as *const () as usize;
    let mut on_32 = 0;
    for i in 0..count {
        let at = place(&mut rng);
        fill(a.bytes_mut(), &mut rng);
        b.bytes_mut().copy_from_slice(a.bytes());
        model.copy_from_slice(a.bytes());
        let input = rng.ctx(0);
        let (ra, rb) = (a.at as u64 + at as u64, b.at as u64 + at as u64);
        on_32 += usize::from(ra % 64 == 32);
        let (mut ia, mut ib) = (input, input);
        ia.gpr[RCX] = ra;
        ib.gpr[RCX] = rb;
        let oa = call(title.code.at as usize, &ia);
        let ob = call(native, &ib);
        assert!(
            a.bytes() == b.bytes(),
            "input {i} (seed {seed:#x}, block at +{at:#x}): memory differs"
        );
        state_reset_model(&mut model, ra, at);
        assert!(
            a.bytes() == &model[..],
            "input {i}: the title's routine differs from the model"
        );
        // Registers that hold the block's address differ by the buffers'
        // distance: compare them from the block.
        let from_block = |mut o: Ctx, base: u64| {
            for (number, _) in state_reset_registers(0).into_iter().skip(1) {
                o.gpr[number] = o.gpr[number].wrapping_sub(base);
            }
            o
        };
        assert_eq!(
            from_block(oa, ra),
            from_block(ob, rb),
            "input {i} (seed {seed:#x}, block at +{at:#x}): registers"
        );
        assert_eq!(
            oa,
            expected(&ia),
            "input {i}: the title's routine's registers differ from the model"
        );
    }
    (count, on_32)
}

/// Every block address of the top 32 KiB of the address space for which the
/// routine goes to its other path (and random ones above): both versions get
/// there with the same registers and flags.
fn wrapping(title: &Title, seed: u64) -> usize {
    STATE_RESET_SLOW.store(
        title.stopped.at as usize + title.slow_offset,
        Ordering::SeqCst,
    );
    let mut rng = Rng(seed);
    let mut tried = 0;
    let mut check = |rcx: u64, rng: &mut Rng| {
        if !state_reset_wraps(rcx) {
            return;
        }
        let input = rng.ctx(rcx);
        let oa = call(title.stopped.at as usize, &input);
        let ob = call(state_reset as *const () as usize, &input);
        assert_eq!(
            oa, ob,
            "rcx {rcx:#x}: the registers the other path is entered with"
        );
        tried += 1;
    };
    for k in 1..=0x8000u64 {
        check(0u64.wrapping_sub(k), &mut rng);
    }
    for _ in 0..0x8000 {
        let rcx = 0u64.wrapping_sub(1 + rng.below(0x7440));
        check(rcx, &mut rng);
    }
    STATE_RESET_SLOW.store(0, Ordering::SeqCst);
    tried
}

#[test]
fn the_native_state_reset_matches_the_title_code() {
    let Some(title) = title() else { return };
    let count = inputs(20_000);
    let (ran, on_32) = against_title(&title, count, 0x5EED_0002);
    assert!(
        on_32 > ran / 8,
        "blocks on 32 bytes and not 64 were tried ({on_32} of {ran})"
    );
    let wrapped = wrapping(&title, 0x5EED_0003);
    assert!(
        wrapped >= 0x7400,
        "addresses that wrap were tried ({wrapped})"
    );
    eprintln!(
        "state_reset: {ran} random blocks ({on_32} on 32 bytes and not 64) and {wrapped} wrapping addresses: \
         the native version and the title's code agree bit for bit"
    );
}

/// The two versions' times, and other ways of zeroing (`cargo test -p
/// larp-game --lib -- --ignored --nocapture state_reset_times`, with
/// `LARP_TEST_TITLE_EXE`; `LARP_TEST_NATIVE_ROUNDS` rounds, 7 by default).
/// On logical processor 0 (a P-core of this i5), every variant in turn in
/// each round, the best round of each kept; the harness alone (a `ret`) is
/// timed too, to be taken off.
#[test]
#[ignore = "a micro-benchmark: run by hand, with LARP_TEST_TITLE_EXE"]
fn state_reset_times() {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadAffinityMask};
    let Some(title) = title() else { return };
    let variants: [(&str, usize); 5] = [
        (
            "the harness alone (a ret)",
            variants::empty as *const () as usize,
        ),
        (
            "title code, loops as the layer runs them",
            title.code.at as usize,
        ),
        ("native (rep stosb)", state_reset as *const () as usize),
        ("32-byte stores", variants::stores as *const () as usize),
        (
            "non-temporal 32-byte stores",
            variants::stream as *const () as usize,
        ),
    ];
    // Hot: one block again and again. Cold: 512 blocks in turn (28 MiB, more
    // than this processor's last level cache).
    let blocks = 512;
    let stride = 0xDB00;
    let mut many = Pages::new(blocks * stride + 0x1000);
    many.bytes_mut().fill(1);
    let rounds = std::env::var("LARP_TEST_NATIVE_ROUNDS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(7);
    let n = 20_000usize;
    // SAFETY: this thread's own affinity, given back below.
    let was = unsafe { SetThreadAffinityMask(GetCurrentThread(), 1) };
    for (on, offset) in [("on 64 bytes", 0x40usize), ("on 32 bytes", 0x20)] {
        for (case, step) in [("hot", 0usize), ("cold", stride)] {
            let mut best = [f64::MAX; 5];
            for _ in 0..rounds {
                for (k, &(_, f)) in variants.iter().enumerate() {
                    let mut input = Ctx {
                        gpr: [0; 16],
                        flags: 0x202,
                        pad: [0; 3],
                        ymm: [[0; 4]; 16],
                    };
                    let start = std::time::Instant::now();
                    for i in 0..n {
                        input.gpr[RCX] =
                            many.at as u64 + offset as u64 + ((i % blocks) * step) as u64;
                        // SAFETY: a block of ours on 32 bytes with room for
                        // 0xDAE0 bytes; `f` returns as `call` requires.
                        unsafe { run_with_fast(f, &input) };
                    }
                    best[k] = best[k].min(start.elapsed().as_secs_f64() * 1e9 / n as f64);
                }
            }
            for (k, (name, _)) in variants.iter().enumerate() {
                let net = best[k] - best[0];
                eprintln!(
                    "state_reset {on}, {case}: {name}: {:.0} ns a call, {net:.0} without the harness (best of {rounds})",
                    best[k]
                );
            }
        }
    }
    // SAFETY: as above.
    unsafe { SetThreadAffinityMask(GetCurrentThread(), was) };
}

/// `run_with` without the stores of the result: for the times.
///
/// # Safety
/// As [`run_with`].
unsafe fn run_with_fast(f: usize, input: &Ctx) {
    let mut out = *input;
    // SAFETY: forwarded.
    unsafe { run_with(f, input, &mut out) };
    std::hint::black_box(&out);
}

/// Other ways of zeroing the 0x7400 bytes, for the times only (the rest of
/// the routine as the native version does it, the registers not set).
mod variants {
    /// Nothing: the harness's own time.
    #[unsafe(naked)]
    pub unsafe extern "win64" fn empty(_: *mut u8) {
        core::arch::naked_asm!("ret");
    }

    /// 32-byte stores, four a turn (the native version's first form).
    #[unsafe(naked)]
    pub unsafe extern "win64" fn stores(_: *mut u8) {
        core::arch::naked_asm!(
            "vxorps xmm0, xmm0, xmm0",
            "lea rax, [rcx + 0x40]",
            "and rax, -64",
            "lea rdx, [rax + 0x7400]",
            "2:",
            "vmovdqa ymmword ptr [rax], ymm0",
            "vmovdqa ymmword ptr [rax + 0x20], ymm0",
            "vmovdqa ymmword ptr [rax + 0x40], ymm0",
            "vmovdqa ymmword ptr [rax + 0x60], ymm0",
            "sub rax, -0x80",
            "cmp rax, rdx",
            "jne 2b",
            "mov rax, 0xffffffffff",
            "vmovaps ymmword ptr [rcx + 0xda40], ymm0",
            "vmovaps ymmword ptr [rcx + 0xdac0], ymm0",
            "sfence",
            "mov qword ptr [rcx + 0x20], rax",
            "vzeroupper",
            "ret",
        );
    }

    /// Non-temporal 32-byte stores (they bypass the caches).
    #[unsafe(naked)]
    pub unsafe extern "win64" fn stream(_: *mut u8) {
        core::arch::naked_asm!(
            "vxorps xmm0, xmm0, xmm0",
            "lea rax, [rcx + 0x40]",
            "and rax, -64",
            "lea rdx, [rax + 0x7400]",
            "2:",
            "vmovntdq ymmword ptr [rax], ymm0",
            "vmovntdq ymmword ptr [rax + 0x20], ymm0",
            "vmovntdq ymmword ptr [rax + 0x40], ymm0",
            "vmovntdq ymmword ptr [rax + 0x60], ymm0",
            "sub rax, -0x80",
            "cmp rax, rdx",
            "jne 2b",
            "mov rax, 0xffffffffff",
            "vmovaps ymmword ptr [rcx + 0xda40], ymm0",
            "vmovaps ymmword ptr [rcx + 0xdac0], ymm0",
            "sfence",
            "mov qword ptr [rcx + 0x20], rax",
            "vzeroupper",
            "ret",
        );
    }
}
