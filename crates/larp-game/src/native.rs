//! Title functions replaced whole by native versions (JLVI, recommendation 4
//! of the « natif » plan): where the title's own code runs an instruction of
//! the console's processor that this one lacks in a loop, the whole function
//! is done in code written for the host, so no thunk is called at each turn.
//!
//! Only functions whose whole behaviour reads without ambiguity from their
//! machine code are done here, and each is proved equal to the title's code
//! (run with the layer's own replacements of the console instructions) bit
//! for bit, memory written and registers returned, on millions of inputs
//! (`tests` below, `LARP_TEST_TITLE_EXE`). They are placed by `apps/larp`
//! (`hooks.rs` `native_funcs`) only when `LARP_NATIVE_FUNCS` is on (off by
//! default until a measure in play shows a gain), only for the build whose
//! hash the table names, and only when the function's bytes are the build's
//! (`crate::hooks::NativeFuncs`).
//!
//! # `state_reset` (title+0x4E8_AA10, retail 1.0.2.1)
//!
//! The routine that resets a state block, called through title+0x4E8_A9F0
//! some 300 to 400 times a frame (`opti/recherche/larp-intel-fautes-20261207.md`,
//! 5 faults a call at ~35 000 to 45 000 a second before the loops were
//! patched). With the block's address in `rcx`, it does exactly:
//!
//! 1. `rax = rcx + 0x40`, `r10 = rcx + 0x39C0`, `r9 = rcx + 0x5540`,
//!    `r8 = rcx + 0x6200`, `rdx = rcx + 0x70C0` (wrapping).
//! 2. If `rax > 2^64 - 0x3981`, or `r10 > 2^64 - 0x1B81`, or
//!    `r9 > 2^64 - 0xCC1`, or `r8 > 2^64 - 0xEC1`, or `rdx > 2^64 - 0x381`
//!    (unsigned: a loop's pointer would wrap), it goes to another path
//!    (title+0x4E8_AB25) with those five registers. No block the title can
//!    write lies there (it is the top 30 KiB of the address space), and that
//!    path's loops address memory there; the native version jumps to it with
//!    the same registers, so it stays the title's.
//! 3. Five `clzero` loops, one after the other: `clzero` zeroes the 64-byte
//!    line holding `rax`, then `rax += 0x40` while `rax < limit`, the limits
//!    being `r10`, then `r10 += 0x1B80`, `r9 += 0xCC0`, `r8 += 0xEC0`,
//!    `rdx += 0x380`, each loop starting where the last one ended. Together:
//!    the 464 lines (0x7400 bytes) from `(rcx + 0x40) & !63` are zeroed; a
//!    block on 64 bytes from `rcx + 0x40`, one on 32 (and not 64) from
//!    `rcx + 0x20`. After them `r10 = rcx + 0x5540`, `r9 = rcx + 0x6200`,
//!    `r8 = rcx + 0x70C0`, `rdx = rcx + 0x7440`, and the flags are those of
//!    the last `cmp rax, rdx` (equal: ZF and PF set, CF, SF, OF and AF
//!    clear).
//! 4. `vxorps xmm0` (ymm0 = 0); `rax = 0xFF_FFFF_FFFF`; 32 zero bytes at
//!    `rcx + 0xDA40` and at `rcx + 0xDAC0` (`vmovaps`: `rcx` is on 32
//!    bytes, or both versions fault there); `sfence`; the quadword at
//!    `rcx + 0x20` = `0xFF_FFFF_FFFF`; `vzeroupper`; `ret`.
//!
//! It reads no memory, calls nothing, touches no other register (`r11`,
//! `rcx` and every callee-saved register are left as they were; the upper
//! halves of ymm1 to ymm15 are cleared by `vzeroupper`) and nothing on the
//! stack. The layer runs each loop as a call to a thunk of eight 8-byte
//! stores a line (`larp_loader` `patch_clzero_loops`), five calls a block,
//! and a block on 32 bytes through an exception (the thunk's own `clzero`,
//! emulated); the native version zeroes the 0x7400 bytes in one `rep
//! stosb`, whatever the alignment, and sets every register and
//! flag the routine leaves.

#[cfg(target_arch = "x86_64")]
use std::sync::atomic::AtomicUsize;

/// Where [`state_reset`] goes for a block whose addresses would wrap: the
/// title's own path for it (title+0x4E8_AB25 in the build's image), set by
/// `apps/larp` before the replacement is placed. 0 until then, and the
/// native version is not placed while it is 0.
#[cfg(target_arch = "x86_64")]
pub static STATE_RESET_SLOW: AtomicUsize = AtomicUsize::new(0);

/// The native version of the title's state block reset (module docs): in
/// place of title+0x4E8_AA10, same arguments, same memory written, same
/// registers and flags on return.
///
/// # Safety
/// As the title's routine: `state` is a block of at least 0xDAE0 bytes the
/// caller may write, on 32 bytes; [`STATE_RESET_SLOW`] holds the title's
/// path for wrapping addresses. Needs AVX (as the title's routine).
#[cfg(target_arch = "x86_64")]
#[unsafe(naked)]
pub unsafe extern "win64" fn state_reset(state: *mut u8) {
    core::arch::naked_asm!(
        // 1. The five pointers, as the routine computes them.
        "lea rax, [rcx + 0x40]",
        "lea r10, [rcx + 0x39c0]",
        "lea r9, [rcx + 0x5540]",
        "lea r8, [rcx + 0x6200]",
        "lea rdx, [rcx + 0x70c0]",
        // 2. Its checks, in its order; past one, its own path.
        "cmp rax, -0x3981",
        "ja 3f",
        "cmp r10, -0x1b81",
        "ja 3f",
        "cmp r9, -0xcc1",
        "ja 3f",
        "cmp r8, -0xec1",
        "ja 3f",
        "cmp rdx, -0x381",
        "ja 3f",
        // 3. The 464 lines from the one holding rcx + 0x40, in one `rep
        // stosb` (faster than 32-byte stores here, `tests` `state_reset_times`):
        // rdi kept in xmm0 (zero at the end anyway), rcx found again from r9;
        // `cld` only matters to a caller that broke the ABI.
        "vmovq xmm0, rdi",
        "and rax, -64",
        "mov rdi, rax",
        "mov ecx, 0x7400",
        "xor eax, eax",
        "cld",
        "rep stosb",
        "lea rcx, [r9 - 0x5540]",
        "vmovq rdi, xmm0",
        "vxorps xmm0, xmm0, xmm0",
        // The registers the five loops leave, and the flags of their last
        // compare (equal); nothing below changes the flags.
        "lea r10, [rcx + 0x5540]",
        "lea r9, [rcx + 0x6200]",
        "lea r8, [rcx + 0x70c0]",
        "lea rdx, [rcx + 0x7440]",
        "cmp rdx, rdx",
        // 4. The routine's tail, instruction for instruction.
        "mov rax, 0xffffffffff",
        "vmovaps ymmword ptr [rcx + 0xda40], ymm0",
        "vmovaps ymmword ptr [rcx + 0xdac0], ymm0",
        "sfence",
        "mov qword ptr [rcx + 0x20], rax",
        "vzeroupper",
        "ret",
        "3:",
        "jmp qword ptr [rip + {slow}]",
        slow = sym STATE_RESET_SLOW,
    );
}

/// What [`state_reset`] leaves, by the module docs (the model the tests hold
/// both versions to): the general registers by number (rax 0, rcx 1, rdx 2,
/// r8 to r10 8 to 10) given `rcx`, for a block whose addresses do not wrap.
pub fn state_reset_registers(rcx: u64) -> [(usize, u64); 6] {
    [
        (0, 0xFF_FFFF_FFFF),
        (1, rcx),
        (2, rcx.wrapping_add(0x7440)),
        (8, rcx.wrapping_add(0x70C0)),
        (9, rcx.wrapping_add(0x6200)),
        (10, rcx.wrapping_add(0x5540)),
    ]
}

/// Whether the routine goes to its other path for this `rcx` (step 2 of the
/// module docs).
pub fn state_reset_wraps(rcx: u64) -> bool {
    let over = |offset: u64, room: u64| rcx.wrapping_add(offset) > 0u64.wrapping_sub(room);
    over(0x40, 0x3981)
        || over(0x39C0, 0x1B81)
        || over(0x5540, 0xCC1)
        || over(0x6200, 0xEC1)
        || over(0x70C0, 0x381)
}

/// The memory the routine writes, by the module docs, on a copy of the
/// block: `block[at..]` is the block (`rcx` = its address + `at`), and
/// `block` holds every byte written.
pub fn state_reset_model(block: &mut [u8], rcx: u64, at: usize) {
    // The line holding rcx + 0x40, from the block's start (0x40, or 0x20 for
    // a block on 32 bytes and not 64).
    let start = at + (((rcx + 0x40) & !63) - rcx) as usize;
    block[start..start + 0x7400].fill(0);
    block[at + 0xDA40..at + 0xDA60].fill(0);
    block[at + 0xDAC0..at + 0xDAE0].fill(0);
    block[at + 0x20..at + 0x28].copy_from_slice(&0xFF_FFFF_FFFFu64.to_le_bytes());
}

#[cfg(all(test, windows, target_arch = "x86_64"))]
mod tests;
