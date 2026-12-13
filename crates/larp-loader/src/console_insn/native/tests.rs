//! Tests of [`super`]: the 15-byte `clzero` loop in every encoding, its
//! emulation and its thunk against a reference model written from the
//! manual (AMD64 APM vol. 3 r3.39: CLZERO, MOV, ADD, CMP, Jcc), on thousands
//! of random inputs and the edges; what the load-time rewriter gets for the
//! title's four forms, and their rewrite run by the processor.
//! (JLVI, natif-instructions, 12/12.)

use super::*;

/// xorshift64*: reproducible inputs without a dependency.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    fn coin(&mut self) -> bool {
        self.next() >> 63 == 1
    }
    fn pick<T: Copy>(&mut self, v: &[T]) -> T {
        v[self.below(v.len() as u64) as usize]
    }
}

// ---------------------------------------------------------------------------
// Reference models, written from the manuals.
// ---------------------------------------------------------------------------

const CF: u64 = 1;
const PF: u64 = 1 << 2;
const AF: u64 = 1 << 4;
const ZF: u64 = 1 << 6;
const SF: u64 = 1 << 7;
const OF: u64 = 1 << 11;
const OSZAPC: u64 = CF | PF | AF | ZF | SF | OF;

/// CLZERO (APM vol. 3 r3.39): "clears the cache line specified by the logical
/// address in rAX by writing a zero to every byte in the line"; the line is
/// 64 bytes (CPUID Fn0000_0001_EBX[CLFlush] = 8 quadwords on Zen 2); with an
/// address-size prefix in 64-bit mode rAX is EAX. "rFLAGS Affected: None".
/// `mem` holds the bytes from address `base`.
fn manual_clzero(mem: &mut [u8], base: u64, rax: u64, addr32: bool) {
    let address = if addr32 { rax & 0xFFFF_FFFF } else { rax };
    let line = (address & !63) - base;
    for byte in &mut mem[line as usize..line as usize + 64] {
        *byte = 0;
    }
}

/// CMP (APM vol. 3): the flags of `a - b`, 64 bits.
fn manual_cmp(a: u64, b: u64) -> u64 {
    let r = a.wrapping_sub(b);
    let mut f = 0;
    if a < b {
        f |= CF;
    }
    if (r as u8).count_ones() % 2 == 0 {
        f |= PF;
    }
    if (a & 0xF) < (b & 0xF) {
        f |= AF;
    }
    if r == 0 {
        f |= ZF;
    }
    if r >> 63 == 1 {
        f |= SF;
    }
    if ((a ^ b) & (a ^ r)) >> 63 == 1 {
        f |= OF;
    }
    f
}

/// The 15-byte loop from its `clzero`, one instruction at a time as the
/// manual has each: `clzero`, `cmp cur, end`, `jb head` (taken when CF is
/// set), `mov rax, cur`, `add cur, 40h`, `clzero` again. The state when the
/// `jb` falls through: (RAX, cur, flags). (`add`'s flags are dead: the
/// `cmp` after it sets them all.)
fn manual_loop15(
    mem: &mut [u8],
    base: u64,
    rax: u64,
    cur: u64,
    end: u64,
    flags: u64,
) -> (u64, u64, u64) {
    let (mut rax, mut cur) = (rax, cur);
    loop {
        manual_clzero(mem, base, rax, false);
        let flags = (flags & !OSZAPC) | manual_cmp(cur, end);
        if flags & CF == 0 {
            return (rax, cur, flags);
        }
        rax = cur;
        cur = cur.wrapping_add(0x40);
    }
}

/// INSERTQ, immediate form (APM vol. 4 r3.27): bits `len - 1:0` of the
/// source's low quadword into bits `index + len - 1:index` of the
/// destination's, no other bit of it modified; a length of 0 is 64; a field
/// past bit 63 is undefined (not asked here); "the upper 64 bits of the
/// destination are undefined": cleared, as the emulator and the thunk do.
fn manual_insertq(dst: u64, src: u64, len: u8, index: u8) -> [u64; 2] {
    let len = if len & 63 == 0 {
        64
    } else {
        u32::from(len & 63)
    };
    let index = u32::from(index & 63);
    assert!(len + index <= 64);
    let field = if len == 64 {
        u64::MAX
    } else {
        (1u64 << len) - 1
    };
    [(dst & !(field << index)) | ((src & field) << index), 0]
}

// ---------------------------------------------------------------------------
// Encodings of the 15-byte loop.
// ---------------------------------------------------------------------------

/// `head: mov rax, cur; add cur, 40h; clzero; cmp cur, end; jb head`, in the
/// encoding asked (`mov` by `8B` or `89`, `add` by `81` or `83`, `cmp` by
/// `3B` or `39`, `jb` rel32 or rel8); the `clzero`'s offset.
fn loop15_bytes(
    cur: usize,
    end: usize,
    mov_8b: bool,
    add_32: bool,
    cmp_3b: bool,
    jb_32: bool,
) -> (Vec<u8>, usize) {
    let (c, e) = (cur as u8, end as u8);
    let mut b = Vec::new();
    if mov_8b {
        b.extend_from_slice(&[0x48 | c >> 3, 0x8B, 0xC0 | (c & 7)]);
    } else {
        b.extend_from_slice(&[0x48 | (c >> 3) << 2, 0x89, 0xC0 | (c & 7) << 3]);
    }
    if add_32 {
        b.extend_from_slice(&[0x48 | c >> 3, 0x81, 0xC0 | (c & 7), 0x40, 0, 0, 0]);
    } else {
        b.extend_from_slice(&[0x48 | c >> 3, 0x83, 0xC0 | (c & 7), 0x40]);
    }
    let clzero = b.len();
    b.extend_from_slice(&[0x0F, 0x01, 0xFC]);
    if cmp_3b {
        b.extend_from_slice(&[
            0x48 | (c >> 3) << 2 | e >> 3,
            0x3B,
            0xC0 | (c & 7) << 3 | (e & 7),
        ]);
    } else {
        b.extend_from_slice(&[
            0x48 | (e >> 3) << 2 | c >> 3,
            0x39,
            0xC0 | (e & 7) << 3 | (c & 7),
        ]);
    }
    if jb_32 {
        let rel = -(b.len() as i32 + 6);
        b.extend_from_slice(&[0x0F, 0x82]);
        b.extend_from_slice(&rel.to_le_bytes());
    } else {
        let rel = -(b.len() as i32 + 2);
        b.extend_from_slice(&[0x72, rel as i8 as u8]);
    }
    (b, clzero)
}

/// The four 15-byte loops of the title's zeroing routine (`+0x4E8AA10`):
/// their `clzero`'s address and their registers (inventory of 12/12; the
/// encodings are those `loop15_bytes` builds by default).
const TITLE_LOOPS: [(u64, usize, usize); 4] = [
    (0x4E8_AB53, 10, 11),
    (0x4E8_AB72, 9, 10),
    (0x4E8_AB91, 8, 9),
    (0x4E8_ABB4, 2, 8),
];

/// The bytes a call rewrite writes, for a thunk at `thunk`.
fn call_bytes(at: u64, len: usize, thunk: u64) -> Vec<u8> {
    let rel = i32::try_from(thunk as i64 - (at as i64 + 5)).expect("in reach");
    let mut b = vec![0xE8];
    b.extend_from_slice(&rel.to_le_bytes());
    let fill: &[u8] = match len - 5 {
        0 => &[],
        1 => &[0x90],
        2 => &[0x66, 0x90],
        3 => &[0x0F, 0x1F, 0x00],
        4 => &[0x0F, 0x1F, 0x40, 0x00],
        5 => &[0x0F, 0x1F, 0x44, 0x00, 0x00],
        6 => &[0x66, 0x0F, 0x1F, 0x44, 0x00, 0x00],
        7 => &[0x0F, 0x1F, 0x80, 0x00, 0x00, 0x00, 0x00],
        _ => panic!("rewrites are 12 bytes at most"),
    };
    b.extend_from_slice(fill);
    b
}

// ---------------------------------------------------------------------------
// Pure tests.
// ---------------------------------------------------------------------------

/// The 15-byte loop is recognised from its `clzero` in every encoding of
/// its instructions and every pair of registers it can use, and nothing
/// else is: another increment, another register in the `mov`, the
/// operands of the `cmp` swapped, a `jb` elsewhere or a `jbe`, bytes
/// missing, the 12-byte loop.
#[test]
fn natif_loop15_is_recognised_in_every_encoding() {
    let ip0 = 0x7FF6_0000_1000u64;
    for cur in 0..16 {
        for end in 0..16 {
            for variant in 0..16u8 {
                let (bytes, at) = loop15_bytes(
                    cur,
                    end,
                    variant & 1 != 0,
                    variant & 2 != 0,
                    variant & 4 != 0,
                    variant & 8 != 0,
                );
                let ip = ip0 + at as u64;
                let mut after = bytes[at..].to_vec();
                after.extend_from_slice(&[0xCC; 8]);
                let before = &bytes[..at];
                let found = loop15(before, &after, ip);
                let valid = cur != end && ![0, 4].contains(&cur) && ![0, 4].contains(&end);
                if !valid {
                    assert_eq!(found, None, "cur {cur} end {end} variant {variant}");
                    assert_eq!(native_parts(before, &after, ip), None);
                    continue;
                }
                let cmp = ip + 3;
                let jb = cmp + 3;
                let next = ip0 + bytes.len() as u64;
                assert_eq!(
                    found,
                    Some(Loop15 {
                        cur,
                        end,
                        head: ip0,
                        cmp,
                        jb,
                        next
                    }),
                    "cur {cur} end {end} variant {variant}"
                );
                let native = native_parts(before, &after, ip).expect("the loop made native");
                assert_eq!(
                    native.kind,
                    Kind::ClzeroLoop15 {
                        cur: cur as u8,
                        end: end as u8
                    }
                );
                assert_eq!((native.at, native.old.as_slice()), (ip, &bytes[at..]));
                assert_eq!(native.inner, vec![cmp, jb]);
                assert!(matches!(native.fix, Fix::Call(_)));
                // Too few bytes before: the head cannot be proven.
                assert_eq!(loop15(&before[1..], &after, ip), None);
            }
        }
    }
    let (good, at) = loop15_bytes(10, 11, false, false, false, false);
    assert_eq!(
        good[at + 3..at + 6],
        [0x4D, 0x39, 0xDA],
        "cmp r10, r11 as the title has it"
    );
    let ip = ip0 + at as u64;
    let check = |bytes: &[u8], why: &str| {
        let mut after = bytes[at..].to_vec();
        after.extend_from_slice(&[0xCC; 8]);
        assert_eq!(
            loop15(&bytes[..at], &after, ip),
            None,
            "{why}: {bytes:02x?}"
        );
    };
    let mut b = good.clone();
    b[6] = 0x80;
    check(&b, "add 80h");
    let mut b = good.clone();
    b[2] = 0xD3;
    check(&b, "mov rbx, r10");
    let mut b = good.clone();
    b[at + 5] = 0xD3;
    check(&b, "cmp r11, r10");
    let mut b = good.clone();
    b[at + 7] = b[at + 7].wrapping_add(1);
    check(&b, "jb past the head");
    let mut b = good.clone();
    b[at + 6] = 0x76;
    check(&b, "jbe");
    let twelve = [
        0x0F, 0x01, 0xFC, 0x48, 0x83, 0xC0, 0x40, 0x4C, 0x39, 0xD0, 0x72, 0xF4, 0xC3,
    ];
    assert_eq!(loop15(&[0x90; 16], &twelve, 0x5000), None);
    assert_eq!(native_parts(&[0x90; 16], &twelve, 0x5000), None);
}

/// The title's four loops: recognised, and their rewrite (8 bytes from the
/// `clzero`) fits one 16-byte compare-exchange where they are; a loop at an
/// offset where the 8 bytes cross a 16-byte boundary is refused (it stays
/// emulated, one exception a loop).
#[test]
fn natif_loop15_title_sites_patch_in_one_exchange() {
    let base = 0x7FF6_C000_0000u64;
    for (rva, cur, end) in TITLE_LOOPS {
        let (bytes, at) = loop15_bytes(cur, end, false, false, false, false);
        let ip = base + rva;
        let native = native_parts(&bytes[..at], &bytes[at..], ip).expect("a title loop");
        assert_eq!(native.len(), 8);
        let new = native.site_bytes(Some(ip + 0x1000)).expect("in reach");
        let (span, old, nb) = plan(ip, &native.old, &new).expect("one exchange");
        assert_eq!((span.width, span.at), (16, ip & !15), "{rva:#x}");
        assert_eq!(
            (old.as_slice(), nb.as_slice()),
            (native.old.as_slice(), new.as_slice())
        );
    }
    let (bytes, at) = loop15_bytes(10, 11, false, false, false, false);
    for offset in 0..16u64 {
        let ip = 0x7FF6_0000_0040 + offset;
        let native = native_parts(&bytes[..at], &bytes[at..], ip).expect("a loop");
        let new = native.site_bytes(Some(ip + 0x1000)).expect("in reach");
        assert_eq!(
            plan(ip, &native.old, &new).is_some(),
            offset <= 8,
            "offset {offset}"
        );
    }
}

/// A patch made while threads run the code changes its bytes in one
/// compare-exchange of the aligned 8 or 16 bytes that hold every byte that
/// changes, comparing the site's bytes there: the waits' 3 bytes at every
/// offset, and only their changed bytes.
#[test]
fn natif_patch_plans_fit_one_exchange() {
    use super::super::wait_patch::{MONITORX, MONITORX_PATCHED, MWAITX, MWAITX_PATCHED};
    for (old, new) in [(MONITORX, MONITORX_PATCHED), (MWAITX, MWAITX_PATCHED)] {
        for offset in 0..32u64 {
            let at = 0x7FF6_0000_1000 + offset;
            let first = old
                .iter()
                .zip(&new)
                .position(|(a, b)| a != b)
                .expect("a change") as u64;
            let last = old
                .iter()
                .zip(&new)
                .rposition(|(a, b)| a != b)
                .expect("a change") as u64
                + 1;
            let fits = (at + first) / 16 == (at + last - 1) / 16;
            let Some((span, o, n)) = plan(at, &old, &new) else {
                assert!(!fits, "offset {offset}");
                continue;
            };
            assert!(span.width == 8 || span.width == 16);
            assert_eq!(span.at % span.width as u64, 0);
            let start = span.at + span.offset as u64;
            assert!(start <= at + first && at + last <= start + o.len() as u64);
            assert!(start >= at && span.offset + o.len() <= span.width);
            let a = (start - at) as usize;
            assert_eq!(
                (o.as_slice(), n.as_slice()),
                (&old[a..a + o.len()], &new[a..a + n.len()])
            );
        }
    }
    assert_eq!(plan(0x1000, &[1, 2], &[1, 2, 3]), None);
    assert_eq!(plan(0x1000, &[1, 2], &[1, 2]), None);
}

/// A call rewrite is `call rel32` to the thunk and NOPs to the rewrite's
/// end; out of reach, or without a thunk, there is none.
#[test]
fn natif_call_sites_are_a_call_and_nops() {
    let at = 0x7FF6_0000_2000u64;
    let mut sites = Vec::new();
    for jb_32 in [false, true] {
        let (bytes, c) = loop15_bytes(8, 9, false, false, false, jb_32);
        sites.push(native_parts(&bytes[..c], &bytes[c..], at).expect("a loop"));
    }
    for insertq in [
        &[0xF2u8, 0x0F, 0x78, 0xC1, 0x10, 0x10][..],
        &[0xF2, 0x45, 0x0F, 0x78, 0xF5, 0x10, 0x10],
    ] {
        sites.push(native_parts(&[], insertq, at).expect("an insertq"));
    }
    assert_eq!(
        sites.iter().map(Native::len).collect::<Vec<_>>(),
        [8, 12, 6, 7]
    );
    for native in sites {
        for thunk in [at + 0x1000, at - 0x7000_0000, at + 0x7FFF_0000] {
            let bytes = native.site_bytes(Some(thunk)).expect("in reach");
            assert_eq!(bytes, call_bytes(at, native.len(), thunk));
            let mut d = Decoder::with_ip(64, &bytes, at, DecoderOptions::NONE);
            let call = d.decode();
            assert_eq!(
                (call.code(), call.near_branch_target()),
                (Code::Call_rel32_64, thunk)
            );
            while d.can_decode() {
                assert_eq!(d.decode().mnemonic(), iced_x86::Mnemonic::Nop);
            }
        }
        assert_eq!(native.site_bytes(None), None);
        assert_eq!(native.site_bytes(Some(at + (1 << 31) + 5)), None);
        assert_eq!(native.site_bytes(Some(at.wrapping_sub(1 << 32))), None);
    }
}

/// Each loop thunk is code the host has, ending in a `ret`, with the unwind
/// data of what it does to the stack: 16 bytes allocated by its 5-byte
/// prolog (`lea rsp, [rsp - 16]`), freed by `lea rsp, [rsp + 16]` just
/// before its `ret`, which a second function without unwind codes covers.
#[test]
fn natif_layouts_carry_their_unwind_data() {
    let mut count = 0;
    for cur in 0..16u8 {
        for end in 0..16u8 {
            let layout = emit::loop15(cur, end);
            if cur == end || [0, 4].contains(&cur) || [0, 4].contains(&end) {
                assert_eq!(layout, None);
                continue;
            }
            let layout = layout.expect("the loop's thunk");
            let code = &layout.bytes[..layout.end];
            assert_eq!((code.last(), layout.ret + 1), (Some(&0xC3), layout.end));
            assert!(layout.end <= layout.unwind);
            assert_eq!(
                (
                    layout.unwind % 4,
                    layout.unwind_ret % 4,
                    layout.functions % 4
                ),
                (0, 0, 0)
            );
            assert!(layout.functions + 24 <= THUNK_MAX);
            assert_eq!(code[..5], [0x48, 0x8D, 0x64, 0x24, 0xF0]);
            assert_eq!(
                code[layout.ret - 5..layout.ret],
                [0x48, 0x8D, 0x64, 0x24, 0x10]
            );
            assert_eq!(
                layout.bytes[layout.unwind..layout.unwind + 8],
                [1, 5, 1, 0, 5, 0x12, 0, 0]
            );
            assert_eq!(
                layout.bytes[layout.unwind_ret..layout.unwind_ret + 4],
                [1, 0, 0, 0]
            );
            let mut d = Decoder::with_ip(64, code, 0x1000, DecoderOptions::NONE);
            while d.can_decode() {
                let ins = d.decode();
                assert_eq!(d.last_error(), DecoderError::None, "{code:02x?}");
                assert!(
                    !matches!(ins.code(), Code::Clzeroq | Code::Clzerod),
                    "clzero in a thunk"
                );
            }
            count += 1;
        }
    }
    assert_eq!(count, 14 * 13);
}

/// What the load-time rewriter gets for each of the title's four forms:
/// `insertq` (its SSE2 thunk), the plain waits (in place), the 15-byte loop
/// (its thunk); nothing for the 12-byte loop ([`super::super::patch_clzero_loops`]),
/// a field past bit 63, a prefixed wait, a lone `clzero`, nor for the
/// instructions the title does not hold.
#[test]
fn natif_thunk_for_covers_the_title_forms() {
    let ip = 0x7FF6_0000_3000u64;
    let pad = |b: &[u8]| {
        let mut v = b.to_vec();
        v.extend_from_slice(&[0xCC; 16]);
        v
    };
    for (bytes, dst, src, len, index) in [
        (
            &[0xF2u8, 0x44, 0x0F, 0x78, 0xCF, 0x08, 0x00][..],
            9usize,
            7usize,
            8u8,
            0u8,
        ),
        (&[0xF2, 0x44, 0x0F, 0x78, 0xC7, 0x18, 0x00], 8, 7, 0x18, 0),
        (&[0xF2, 0x0F, 0x78, 0xC1, 0x10, 0x10], 0, 1, 0x10, 0x10),
        (
            &[0xF2, 0x45, 0x0F, 0x78, 0xF5, 0x10, 0x10],
            14,
            13,
            0x10,
            0x10,
        ),
        (&[0xF2, 0x0F, 0x78, 0xE5, 0x10, 0x30], 4, 5, 0x10, 0x30),
        (&[0xF2, 0x0F, 0x78, 0xC9, 0x08, 0x18], 1, 1, 8, 0x18),
    ] {
        let native = thunk_for(&pad(bytes), 0, ip).expect("insertq made native");
        assert_eq!(
            (native.kind, native.old.as_slice(), native.inner.len()),
            (Kind::Insertq, bytes, 0)
        );
        let want = super::super::insertq_thunk::layout(dst, src, len, index).expect("a thunk");
        assert_eq!(native.fix, Fix::Call(Thunk(want)));
    }
    assert_eq!(
        thunk_for(&pad(&[0xF2, 0x0F, 0x78, 0xC1, 0x10, 0x38]), 0, ip),
        None
    );
    use super::super::wait_patch::{MONITORX, MONITORX_PATCHED, MWAITX_PATCHED};
    let n = thunk_for(&pad(&MONITORX), 0, ip).expect("monitorx");
    assert_eq!(
        (n.kind, n.fix),
        (Kind::Monitorx, Fix::InPlace(MONITORX_PATCHED.to_vec()))
    );
    let n = thunk_for(&pad(&[0x90, 0x0F, 0x01, 0xFB]), 1, ip).expect("mwaitx");
    assert_eq!(
        (n.kind, n.at, n.fix),
        (Kind::Mwaitx, ip, Fix::InPlace(MWAITX_PATCHED.to_vec()))
    );
    let (bytes, at) = loop15_bytes(2, 8, false, false, false, false);
    let mut code = vec![0x90; 32];
    code.extend_from_slice(&bytes);
    let n = thunk_for(&pad(&code), 32 + at, ip).expect("the loop");
    assert_eq!((n.kind, n.at), (Kind::ClzeroLoop15 { cur: 2, end: 8 }, ip));
    for absent in [
        &[
            0x0F, 0x01, 0xFC, 0x48, 0x83, 0xC0, 0x40, 0x4C, 0x39, 0xD0, 0x72, 0xF4,
        ][..], // the 12-byte loop
        &[0x0F, 0x01, 0xFC, 0xC3],             // a lone clzero
        &[0x67, 0x0F, 0x01, 0xFC],             // clzero, EAX
        &[0x66, 0x0F, 0x01, 0xFA],             // a prefixed monitorx
        &[0x0F, 0x01, 0xFD],                   // rdpru
        &[0xF3, 0x0F, 0x2B, 0x07],             // movntss
        &[0xF2, 0x0F, 0x2B, 0x07],             // movntsd
        &[0x66, 0x0F, 0x78, 0xC0, 0x08, 0x00], // extrq
        &[0x90],
    ] {
        assert_eq!(thunk_for(&pad(absent), 0, ip), None, "{absent:02x?}");
    }
}

// ---------------------------------------------------------------------------
// The machine: running code natively with every register set.
// ---------------------------------------------------------------------------

#[cfg(all(windows, target_arch = "x86_64"))]
mod machine {
    use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, M128A};
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualFree,
    };

    /// Every register code can see, in and out.
    #[repr(C)]
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub(super) struct State {
        /// RAX to R15 (RSP: after a call, the stack pointer after it).
        pub(super) gpr: [u64; 16],
        pub(super) flags: u64,
        pub(super) xmm: [[u64; 2]; 16],
        /// The code called.
        pub(super) entry: u64,
        /// The stack pointer before the call.
        pub(super) rsp: u64,
    }

    impl State {
        pub(super) fn random(rng: &mut super::Rng) -> State {
            let mut s = State {
                gpr: [0; 16],
                flags: 0x202 | (rng.next() & super::OSZAPC),
                xmm: [[0; 2]; 16],
                entry: 0,
                rsp: 0,
            };
            s.gpr.iter_mut().for_each(|r| *r = rng.next());
            s.xmm.iter_mut().for_each(|x| *x = [rng.next(), rng.next()]);
            s
        }

        /// What to compare after a call: RSP and the flags code cannot set
        /// (IF, reserved) aside.
        pub(super) fn seen(&self) -> ([u64; 16], u64, [[u64; 2]; 16]) {
            let mut gpr = self.gpr;
            gpr[4] = 0;
            (
                gpr,
                self.flags & (super::OSZAPC | 1 << 10 | 1 << 8),
                self.xmm,
            )
        }
    }

    /// Calls `state.entry` with every general register but RSP, the flags
    /// and every XMM register as `state` says, and reads them all back.
    ///
    /// # Safety
    /// `state.entry` is code that returns with the stack pointer it had.
    pub(super) unsafe fn run(state: &mut State) {
        let p: *mut State = state;
        // SAFETY: saves what the compiler keeps (RBX, RBP, RDI), loads the
        // state, calls, stores the state, restores.
        unsafe {
            std::arch::asm!(
                "push rbx",
                "push rbp",
                "push rdi",
                "push qword ptr [rdi + 392]",
                "mov [rdi + 400], rsp",
                "movdqu xmm0, [rdi + 136]",
                "movdqu xmm1, [rdi + 152]",
                "movdqu xmm2, [rdi + 168]",
                "movdqu xmm3, [rdi + 184]",
                "movdqu xmm4, [rdi + 200]",
                "movdqu xmm5, [rdi + 216]",
                "movdqu xmm6, [rdi + 232]",
                "movdqu xmm7, [rdi + 248]",
                "movdqu xmm8, [rdi + 264]",
                "movdqu xmm9, [rdi + 280]",
                "movdqu xmm10, [rdi + 296]",
                "movdqu xmm11, [rdi + 312]",
                "movdqu xmm12, [rdi + 328]",
                "movdqu xmm13, [rdi + 344]",
                "movdqu xmm14, [rdi + 360]",
                "movdqu xmm15, [rdi + 376]",
                "push qword ptr [rdi + 128]",
                "popfq",
                "mov rax, [rdi]",
                "mov rcx, [rdi + 8]",
                "mov rdx, [rdi + 16]",
                "mov rbx, [rdi + 24]",
                "mov rbp, [rdi + 40]",
                "mov rsi, [rdi + 48]",
                "mov r8, [rdi + 64]",
                "mov r9, [rdi + 72]",
                "mov r10, [rdi + 80]",
                "mov r11, [rdi + 88]",
                "mov r12, [rdi + 96]",
                "mov r13, [rdi + 104]",
                "mov r14, [rdi + 112]",
                "mov r15, [rdi + 120]",
                "mov rdi, [rdi + 56]",
                "call qword ptr [rsp]",
                "pushfq",
                "push rdi",
                "mov rdi, [rsp + 24]",
                "mov [rdi], rax",
                "lea rax, [rsp + 16]",
                "mov [rdi + 32], rax",
                "mov [rdi + 8], rcx",
                "mov [rdi + 16], rdx",
                "mov [rdi + 24], rbx",
                "mov [rdi + 40], rbp",
                "mov [rdi + 48], rsi",
                "mov [rdi + 64], r8",
                "mov [rdi + 72], r9",
                "mov [rdi + 80], r10",
                "mov [rdi + 88], r11",
                "mov [rdi + 96], r12",
                "mov [rdi + 104], r13",
                "mov [rdi + 112], r14",
                "mov [rdi + 120], r15",
                "pop qword ptr [rdi + 56]",
                "pop qword ptr [rdi + 128]",
                "movdqu [rdi + 136], xmm0",
                "movdqu [rdi + 152], xmm1",
                "movdqu [rdi + 168], xmm2",
                "movdqu [rdi + 184], xmm3",
                "movdqu [rdi + 200], xmm4",
                "movdqu [rdi + 216], xmm5",
                "movdqu [rdi + 232], xmm6",
                "movdqu [rdi + 248], xmm7",
                "movdqu [rdi + 264], xmm8",
                "movdqu [rdi + 280], xmm9",
                "movdqu [rdi + 296], xmm10",
                "movdqu [rdi + 312], xmm11",
                "movdqu [rdi + 328], xmm12",
                "movdqu [rdi + 344], xmm13",
                "movdqu [rdi + 360], xmm14",
                "movdqu [rdi + 376], xmm15",
                "add rsp, 8",
                "pop rdi",
                "pop rbp",
                "pop rbx",
                in("rdi") p,
                out("rax") _, out("rcx") _, out("rdx") _, out("rsi") _,
                out("r8") _, out("r9") _, out("r10") _, out("r11") _,
                out("r12") _, out("r13") _, out("r14") _, out("r15") _,
                out("xmm0") _, out("xmm1") _, out("xmm2") _, out("xmm3") _,
                out("xmm4") _, out("xmm5") _, out("xmm6") _, out("xmm7") _,
                out("xmm8") _, out("xmm9") _, out("xmm10") _, out("xmm11") _,
                out("xmm12") _, out("xmm13") _, out("xmm14") _, out("xmm15") _,
            );
        }
    }

    /// Runs `code` (a `ret` is put after it) from `state`, at `at`.
    ///
    /// # Safety
    /// `at` is an executable page of ours with room for the code.
    pub(super) unsafe fn run_code(at: *mut u8, code: &[u8], state: &State) -> State {
        // SAFETY: as the caller says.
        unsafe {
            std::ptr::copy_nonoverlapping(code.as_ptr(), at, code.len());
            *at.add(code.len()) = 0xC3;
        }
        let mut s = *state;
        s.entry = at as u64;
        // SAFETY: the code returns.
        unsafe { run(&mut s) };
        assert_eq!(s.gpr[4], s.rsp, "stack pointer");
        s
    }

    /// Executable pages of ours.
    pub(super) fn rwx(len: usize) -> *mut u8 {
        // SAFETY: asks for fresh pages.
        let p = unsafe {
            VirtualAlloc(
                std::ptr::null(),
                len,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_EXECUTE_READWRITE,
            )
        };
        assert!(!p.is_null());
        p.cast()
    }

    /// Executable pages below 2 GiB, for 32-bit addresses.
    pub(super) fn low_rwx(len: usize) -> Option<*mut u8> {
        (0x10u64..0x7E).find_map(|k| {
            // SAFETY: asks for fresh pages at an address hint.
            let p = unsafe {
                VirtualAlloc(
                    (k << 24) as *const _,
                    len,
                    MEM_COMMIT | MEM_RESERVE,
                    PAGE_EXECUTE_READWRITE,
                )
            };
            (!p.is_null()).then_some(p.cast())
        })
    }

    pub(super) fn free(p: *mut u8) {
        // SAFETY: pages from `rwx` or `low_rwx`.
        unsafe { VirtualFree(p.cast(), 0, MEM_RELEASE) };
    }

    /// A faulting thread's context as `emulate` gets it.
    pub(super) fn context(s: &State, rip: u64) -> CONTEXT {
        // SAFETY: plain data.
        let mut c: CONTEXT = unsafe { std::mem::zeroed() };
        let g = &s.gpr;
        (c.Rax, c.Rcx, c.Rdx, c.Rbx, c.Rsp, c.Rbp, c.Rsi, c.Rdi) =
            (g[0], g[1], g[2], g[3], g[4], g[5], g[6], g[7]);
        (c.R8, c.R9, c.R10, c.R11, c.R12, c.R13, c.R14, c.R15) =
            (g[8], g[9], g[10], g[11], g[12], g[13], g[14], g[15]);
        c.EFlags = s.flags as u32;
        c.Rip = rip;
        for (i, x) in s.xmm.iter().enumerate() {
            // SAFETY: the context's XMM area, plain data.
            unsafe {
                c.Anonymous.FltSave.XmmRegisters[i] = M128A {
                    Low: x[0],
                    High: x[1] as i64,
                }
            };
        }
        c
    }

    /// The registers of a context, as a [`State`] (RSP kept).
    pub(super) fn state_of(c: &CONTEXT) -> State {
        let mut s = State {
            gpr: [0; 16],
            flags: u64::from(c.EFlags),
            xmm: [[0; 2]; 16],
            entry: 0,
            rsp: 0,
        };
        s.gpr = [
            c.Rax, c.Rcx, c.Rdx, c.Rbx, c.Rsp, c.Rbp, c.Rsi, c.Rdi, c.R8, c.R9, c.R10, c.R11,
            c.R12, c.R13, c.R14, c.R15,
        ];
        for (i, x) in s.xmm.iter_mut().enumerate() {
            // SAFETY: as above.
            let m = unsafe { c.Anonymous.FltSave.XmmRegisters[i] };
            *x = [m.Low, m.High as u64];
        }
        s
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
use machine::{State, context, free, low_rwx, run_code, rwx, state_of};

/// Runs `emulate` as the vectored handler would, for the instruction at `rip`.
#[cfg(all(windows, target_arch = "x86_64"))]
fn emulated(s: &State, rip: u64) -> (i32, State, u64) {
    let mut c = context(s, rip);
    // SAFETY: `rip` holds the instruction, in a page of ours; the context is the test's.
    let r = unsafe { super::super::emulate(&mut c) };
    (r, state_of(&c), c.Rip)
}

/// A `clzero` in no loop, emulated (with and without 67h), the fallback
/// when no loop can be told: the manual's line zeroed, nothing else, the
/// thread past it. (Already so before this module: a guard.)
#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn natif_clzero_emulation_matches_the_manual() {
    let mut rng = Rng(0x636C_656D);
    let page = rwx(0x3000);
    let low = low_rwx(0x3000);
    for addr32 in [false, true] {
        let Some(area) = (if addr32 { low } else { Some(page) }) else {
            eprintln!("natif: no page below 4 GiB, 67h clzero skipped");
            continue;
        };
        let code = area as u64 + 0x40;
        let insn: &[u8] = if addr32 {
            &[0x67, 0x0F, 0x01, 0xFC, 0xC3]
        } else {
            &[0x0F, 0x01, 0xFC, 0xC3]
        };
        // SAFETY: our page.
        unsafe { std::ptr::copy_nonoverlapping(insn.as_ptr(), code as *mut u8, insn.len()) };
        let data = area as u64 + 0x1000;
        // SAFETY: ours.
        let mem = unsafe { std::slice::from_raw_parts_mut(data as *mut u8, 0x2000) };
        for _ in 0..1500 {
            let mut s = State::random(&mut rng);
            let at = data + rng.below(0x2000);
            s.gpr[0] = if addr32 { at | rng.next() << 32 } else { at };
            mem.fill(rng.next() as u8 | 1);
            let mut want = mem.to_vec();
            manual_clzero(&mut want, data, s.gpr[0], addr32);
            let (r, after, rip) = emulated(&s, code);
            assert_eq!((r, rip), (-1, code + insn.len() as u64 - 1));
            assert_eq!(after, s);
            assert!(mem == want.as_slice(), "rax {:#x}", s.gpr[0]);
        }
    }
    free(page);
    low.map(free);
}

/// The 15-byte loop, emulated from its `clzero` and run by its thunk: the
/// manual's lines zeroed, RAX, the two registers and the flags as the
/// manual's loop leaves them, nothing else changed; the emulated thread
/// after the `jb`, in one exception. Every register pair (RBX and RBP
/// among them), every encoding, aligned and unaligned starts, one line or
/// many, limits on a line or not, below the start.
#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn natif_loop15_emulation_and_thunk_match_the_manual() {
    let mut rng = Rng(0x6C6F_6F70);
    let page = rwx(0x6000);
    let regs: Vec<usize> = (1..16).filter(|&r| r != 4).collect();
    let data = page as u64 + 0x2000;
    // SAFETY: ours.
    let mem = unsafe { std::slice::from_raw_parts_mut(data as *mut u8, 0x4000) };
    let mut one_line = 0;
    for i in 0..4000 {
        let cur = rng.pick(&regs);
        let end = loop {
            let e = rng.pick(&regs);
            if e != cur {
                break e;
            }
        };
        let (bytes, at) = loop15_bytes(cur, end, rng.coin(), rng.coin(), rng.coin(), rng.coin());
        let head = page as u64 + 0x100;
        let clzero = head + at as u64;
        // SAFETY: our page.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), head as *mut u8, bytes.len()) };
        let mut s = State::random(&mut rng);
        let start = data + rng.below(0x400) + rng.below(64);
        let start = if i % 2 == 0 { start & !63 } else { start };
        s.gpr[0] = start;
        s.gpr[cur] = start.wrapping_add(0x40);
        let lines = rng.below(40);
        s.gpr[end] = match i % 4 {
            0 => s.gpr[cur].wrapping_sub(rng.below(0x80)),
            1 => (s.gpr[cur] + 64 * lines) & !63,
            _ => s.gpr[cur] + 64 * lines + rng.below(64),
        };
        mem.fill(rng.next() as u8 | 1);
        let mut want_mem = mem.to_vec();
        let (rax, c, flags) = manual_loop15(
            &mut want_mem,
            data,
            s.gpr[0],
            s.gpr[cur],
            s.gpr[end],
            s.flags,
        );
        let mut want = s;
        (want.gpr[0], want.gpr[cur], want.flags) = (rax, c, flags);
        if want_mem
            .iter()
            .zip(mem.iter())
            .filter(|(a, b)| a != b)
            .count()
            <= 64
        {
            one_line += 1;
        }

        let (r, after, rip) = emulated(&s, clzero);
        assert_eq!(
            (r, rip),
            (-1, head + bytes.len() as u64),
            "cur {cur} end {end}"
        );
        assert_eq!(after.gpr, want.gpr, "emulated, cur {cur} end {end}");
        assert_eq!(after.flags & OSZAPC, want.flags & OSZAPC, "emulated flags");
        assert_eq!(after.flags & !OSZAPC, s.flags & !OSZAPC);
        assert_eq!(after.xmm, want.xmm);
        assert!(
            mem == want_mem.as_slice(),
            "emulated memory, cur {cur} end {end}"
        );

        let native =
            native_parts(&bytes[..at], &bytes[at..], clzero).expect("the loop made native");
        let Fix::Call(thunk) = &native.fix else {
            panic!("a thunk")
        };
        mem.fill(rng.next() as u8 | 1);
        let mut want_mem = mem.to_vec();
        manual_loop15(
            &mut want_mem,
            data,
            s.gpr[0],
            s.gpr[cur],
            s.gpr[end],
            s.flags,
        );
        // SAFETY: our page; the thunk returns.
        let out = unsafe { run_code(page.wrapping_add(0x1000), thunk.code(), &s) };
        assert_eq!(out.seen(), want.seen(), "thunk, cur {cur} end {end}");
        assert!(
            mem == want_mem.as_slice(),
            "thunk memory, cur {cur} end {end}"
        );
    }
    assert!(one_line > 400, "{one_line} runs of one line");
    free(page);
}

/// The load-time rewriter's path, whole, for each of the title's forms:
/// `thunk_for` on code, `rewrite_in` (a thunk placed and its unwind data
/// registered, the site rewritten), then the code run by the processor from
/// its start: the manual's work, every other register kept.
#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn natif_load_time_rewrite_runs_like_the_manual() {
    let mut rng = Rng(0x6C6F_6164);
    let page = rwx(0x3000);
    let data = page as u64 + 0x1000;
    // SAFETY: ours.
    let mem = unsafe { std::slice::from_raw_parts_mut(data as *mut u8, 0x2000) };
    let code_at = page.wrapping_add(0x100);
    // SAFETY: ours.
    let code = unsafe { std::slice::from_raw_parts_mut(code_at, 0x100) };
    let (loop_bytes, loop_at) = loop15_bytes(9, 14, false, false, false, false);
    let cases: [(&[u8], usize); 5] = [
        (&loop_bytes, loop_at),
        (&[0xF2, 0x0F, 0x78, 0xC1, 0x10, 0x10], 0), // insertq xmm0, xmm1, 10h, 10h
        (&[0xF2, 0x45, 0x0F, 0x78, 0xF5, 0x10, 0x30], 0), // insertq xmm14, xmm13, 10h, 30h
        (&[0x0F, 0x01, 0xFA], 0),                   // monitorx
        (&[0x0F, 0x01, 0xFB], 0),                   // mwaitx
    ];
    for (bytes, at) in cases {
        code.fill(0xCC);
        code[..bytes.len()].copy_from_slice(bytes);
        code[bytes.len()] = 0xC3;
        let native = thunk_for(code, at, code_at as u64 + at as u64).expect("made native");
        // SAFETY: the code is ours and runs nowhere yet.
        unsafe { rewrite_in(code, at, &native) }.expect("rewritten");
        assert_ne!(&code[..bytes.len()], bytes);
        assert_eq!(
            unsafe { rewrite_in(code, at, &native) },
            Err("its bytes are not the instruction's")
        );
        for _ in 0..300 {
            let mut s = State::random(&mut rng);
            s.gpr[9] = data + rng.below(0x400);
            s.gpr[14] = s.gpr[9] + rng.below(0x400);
            mem.fill(0x5A);
            let mut want_mem = mem.to_vec();
            let mut want = s;
            match native.kind {
                Kind::ClzeroLoop15 { .. } => {
                    let (rax, c, flags) = manual_loop15(
                        &mut want_mem,
                        data,
                        s.gpr[9],
                        s.gpr[9] + 0x40,
                        s.gpr[14],
                        s.flags,
                    );
                    (want.gpr[0], want.gpr[9], want.flags) = (rax, c, flags);
                }
                Kind::Insertq if bytes.len() == 6 => {
                    want.xmm[0] = manual_insertq(s.xmm[0][0], s.xmm[1][0], 0x10, 0x10)
                }
                Kind::Insertq => {
                    want.xmm[14] = manual_insertq(s.xmm[14][0], s.xmm[13][0], 0x10, 0x30)
                }
                Kind::Monitorx | Kind::Mwaitx => {}
            }
            let mut out = s;
            out.entry = code_at as u64;
            // SAFETY: the rewritten code returns.
            unsafe { machine::run(&mut out) };
            assert_eq!(out.gpr[4], out.rsp, "stack pointer");
            assert!(mem == want_mem.as_slice(), "{:?}", native.kind);
            assert_eq!(out.seen(), want.seen(), "{:?}", native.kind);
        }
    }
    free(page);
}

/// The patch made where the loop first faults, on live code: its 8 bytes
/// from the `clzero` become `call thunk` and NOPs in one compare-exchange,
/// the site is remembered first, so that a thread that faulted on the old
/// `clzero` and reads the call resumes there (`emulate` answers -1 and
/// changes nothing), and the code then runs the loop natively, as the
/// manual says. A loop whose 8 bytes cross a 16-byte boundary is refused
/// before any thunk is placed.
#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn natif_first_fault_rewrite_runs_and_resumes() {
    use std::sync::atomic::Ordering::{Acquire, Release};
    configure();
    let mut rng = Rng(0x6661_756C);
    let page = rwx(0x3000);
    let data = page as u64 + 0x1000;
    // SAFETY: ours.
    let mem = unsafe { std::slice::from_raw_parts_mut(data as *mut u8, 0x2000) };
    let hold = || {
        while super::super::REPLACING.swap(true, Acquire) {
            std::thread::yield_now();
        }
    };
    for (cur, end, head_offset) in [(10usize, 11usize, 0x100u64), (2, 8, 0x1A5), (5, 3, 0x219)] {
        let (bytes, at) = loop15_bytes(cur, end, false, false, false, false);
        let head = page as u64 + head_offset;
        let ip = head + at as u64;
        // SAFETY: our page.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), head as *mut u8, bytes.len()) };
        // SAFETY: as above.
        unsafe { *((head + bytes.len() as u64) as *mut u8) = 0xC3 };
        let native = native_parts(&bytes[..at], &bytes[at..], ip).expect("a loop");
        hold();
        // SAFETY: our code, which no thread runs; this thread holds `REPLACING`.
        let done = unsafe { exchange_site(&native) };
        super::super::REPLACING.store(false, Release);
        if ip % 16 > 8 {
            assert_eq!(done, Err("its bytes cross a 16-byte boundary"));
            assert!(!resumes(ip));
            continue;
        }
        done.expect("patched");
        assert!(resumes(ip));
        // SAFETY: our page.
        let now = unsafe { std::slice::from_raw_parts(ip as *const u8, 8) };
        assert_eq!(now[0], 0xE8);
        assert_eq!(now[5..], [0x0F, 0x1F, 0x00]);
        let s = State::random(&mut rng);
        let (r, after, rip) = emulated(&s, ip);
        assert_eq!(
            (r, rip, after),
            (-1, ip, s),
            "a thread that faulted on the old clzero runs the call"
        );
        for _ in 0..500 {
            let mut s = State::random(&mut rng);
            s.gpr[cur] = data + rng.below(0x800) + rng.below(64);
            s.gpr[end] = s.gpr[cur] + rng.below(0x800);
            mem.fill(rng.next() as u8 | 1);
            let mut want_mem = mem.to_vec();
            let (rax, c, flags) = manual_loop15(
                &mut want_mem,
                data,
                s.gpr[cur],
                s.gpr[cur] + 0x40,
                s.gpr[end],
                s.flags,
            );
            let mut want = s;
            (want.gpr[0], want.gpr[cur], want.flags) = (rax, c, flags);
            let mut out = s;
            out.entry = head;
            // SAFETY: the patched loop returns through the `ret` after it.
            unsafe { machine::run(&mut out) };
            assert_eq!(out.gpr[4], out.rsp, "stack pointer");
            assert!(mem == want_mem.as_slice(), "memory, cur {cur} end {end}");
            assert_eq!(out.seen(), want.seen(), "cur {cur} end {end}");
        }
    }
    free(page);
}

/// Patched where it faults only inside a title's code: a test page is not,
/// so the site is refused, remembered so, and stays emulated; no thread
/// resumes there. (A try while another thread patches, or while the list of
/// images is in use, is put off without being remembered: the faults are
/// tried again until one is.) Nothing but the 15-byte loop is patched by
/// this module where it faults.
#[cfg(windows)]
#[test]
fn natif_first_fault_patches_only_title_code() {
    configure();
    let (loop_bytes, at) = loop15_bytes(10, 11, false, false, false, false);
    let mut code = loop_bytes.clone();
    code.extend_from_slice(&[0xC3, 0xCC, 0xCC, 0xCC]);
    let ip = code.as_ptr() as u64 + at as u64;
    for _ in 0..100_000 {
        // SAFETY: the bytes are readable; nothing is written outside title code.
        assert!(!unsafe { first_fault(&code[..at], &code[at..], ip) });
        if tried(ip).is_some() {
            break;
        }
        std::thread::yield_now();
    }
    assert_eq!(tried(ip), Some(false), "refused and remembered");
    let (_, refused) = sites();
    assert!(refused >= 1);
    // SAFETY: as above.
    assert!(!unsafe { first_fault(&code[..at], &code[at..], ip) });
    assert_eq!(tried(ip), Some(false));
    assert!(!resumes(ip));
    let insertq = [0xF2, 0x0F, 0x78, 0xC1, 0x10, 0x10, 0xC3, 0xCC];
    let at = insertq.as_ptr() as u64;
    // SAFETY: as above.
    assert!(!unsafe { first_fault(&[], &insertq, at) });
    assert_ne!(tried(at), Some(true), "insertq is insertq_thunk's");
    assert!(!resumes(at));
}
