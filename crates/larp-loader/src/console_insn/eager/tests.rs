//! The pass at load on a PE image made by hand, whose functions hold each
//! case, and on the title's own executable when it is at hand.

use super::list::{self, Refusal};
use super::rewrite::{self, Block, Rewrite, Thunk};
use super::scan::{self, Image, Kind, Missing, Reason, Scan};
use super::{Outcome, Source, Switches, choose, sites};
use crate::console_insn::native;

const TEXT: u32 = 0x1000;
const PDATA: u32 = 0x3000;
const RDATA: u32 = 0x4000;
const RELOC: u32 = 0x5000;
const TEXT_FILE: usize = 0x400;
const TEXT_SIZE: usize = 0x2000;
const PDATA_FILE: usize = TEXT_FILE + TEXT_SIZE;
const PDATA_SIZE: usize = 0x200;
const RDATA_FILE: usize = PDATA_FILE + PDATA_SIZE;
const RELOC_FILE: usize = RDATA_FILE + PDATA_SIZE;
const IMAGE_BASE: u64 = 0x1_4000_0000;

/// A PE32+ image: one code section at [`TEXT`] holding `text`, an
/// exception directory at [`PDATA`] declaring `functions` (begin, end,
/// prologue length), each with an UNWIND_INFO of no codes, and at [`RDATA`]
/// absolute pointers to `pointers` (offsets in the image), which the base
/// relocations at [`RELOC`] name.
fn fake_pe(text: &[u8], functions: &[(u32, u32, u8)], pointers: &[u32]) -> Vec<u8> {
    assert!(text.len() <= TEXT_SIZE);
    let mut f = vec![0u8; RELOC_FILE + PDATA_SIZE];
    let put = |f: &mut Vec<u8>, at: usize, v: &[u8]| f[at..at + v.len()].copy_from_slice(v);
    put(&mut f, 0, b"MZ");
    put(&mut f, 0x3C, &0x80u32.to_le_bytes());
    put(&mut f, 0x80, b"PE\0\0");
    let fh = 0x84;
    put(&mut f, fh, &0x8664u16.to_le_bytes());
    put(&mut f, fh + 2, &4u16.to_le_bytes());
    put(&mut f, fh + 16, &240u16.to_le_bytes());
    put(&mut f, fh + 18, &0x0022u16.to_le_bytes());
    let opt = fh + 20;
    put(&mut f, opt, &0x20Bu16.to_le_bytes());
    put(&mut f, opt + 4, &(TEXT_SIZE as u32).to_le_bytes());
    put(&mut f, opt + 20, &TEXT.to_le_bytes());
    put(&mut f, opt + 24, &IMAGE_BASE.to_le_bytes());
    put(&mut f, opt + 32, &0x1000u32.to_le_bytes());
    put(&mut f, opt + 36, &0x200u32.to_le_bytes());
    put(&mut f, opt + 40, &6u16.to_le_bytes());
    put(&mut f, opt + 48, &6u16.to_le_bytes());
    put(&mut f, opt + 56, &(RELOC + 0x1000).to_le_bytes());
    put(&mut f, opt + 60, &(TEXT_FILE as u32).to_le_bytes());
    put(&mut f, opt + 68, &3u16.to_le_bytes());
    put(&mut f, opt + 70, &0x8160u16.to_le_bytes());
    put(&mut f, opt + 72, &0x10_0000u64.to_le_bytes());
    put(&mut f, opt + 80, &0x1000u64.to_le_bytes());
    put(&mut f, opt + 88, &0x10_0000u64.to_le_bytes());
    put(&mut f, opt + 96, &0x1000u64.to_le_bytes());
    put(&mut f, opt + 108, &16u32.to_le_bytes());
    // Exception directory.
    put(&mut f, opt + 112 + 8 * 3, &PDATA.to_le_bytes());
    put(
        &mut f,
        opt + 112 + 8 * 3 + 4,
        &(12 * functions.len() as u32).to_le_bytes(),
    );
    let section =
        |f: &mut Vec<u8>, at: usize, name: &[u8], rva: u32, size: usize, file: usize, ch: u32| {
            put(f, at, name);
            put(f, at + 8, &(size as u32).to_le_bytes());
            put(f, at + 12, &rva.to_le_bytes());
            put(f, at + 16, &(size as u32).to_le_bytes());
            put(f, at + 20, &(file as u32).to_le_bytes());
            put(f, at + 36, &ch.to_le_bytes());
        };
    let sections = opt + 240;
    section(
        &mut f,
        sections,
        b".text\0\0\0",
        TEXT,
        TEXT_SIZE,
        TEXT_FILE,
        0x6000_0020,
    );
    section(
        &mut f,
        sections + 40,
        b".pdata\0\0",
        PDATA,
        PDATA_SIZE,
        PDATA_FILE,
        0x4000_0040,
    );
    section(
        &mut f,
        sections + 80,
        b".rdata\0\0",
        RDATA,
        PDATA_SIZE,
        RDATA_FILE,
        0x4000_0040,
    );
    section(
        &mut f,
        sections + 120,
        b".reloc\0\0",
        RELOC,
        PDATA_SIZE,
        RELOC_FILE,
        0x4200_0040,
    );
    // The pointers, and one block of DIR64 relocations naming them.
    let block = (8 + 2 * pointers.len()).next_multiple_of(4);
    put(&mut f, opt + 112 + 8 * 5, &RELOC.to_le_bytes());
    put(&mut f, opt + 112 + 8 * 5 + 4, &(block as u32).to_le_bytes());
    put(&mut f, RELOC_FILE, &RDATA.to_le_bytes());
    put(&mut f, RELOC_FILE + 4, &(block as u32).to_le_bytes());
    for (i, &target) in pointers.iter().enumerate() {
        put(
            &mut f,
            RDATA_FILE + 8 * i,
            &(IMAGE_BASE + u64::from(target)).to_le_bytes(),
        );
        put(
            &mut f,
            RELOC_FILE + 8 + 2 * i,
            &(0xA000u16 | (8 * i) as u16).to_le_bytes(),
        );
    }
    put(&mut f, TEXT_FILE, text);
    // The code beyond `text` is int3, as a linker pads it.
    f[TEXT_FILE + text.len()..TEXT_FILE + TEXT_SIZE].fill(0xCC);
    let unwind_at = (12 * functions.len()).next_multiple_of(4);
    for (i, &(begin, end, prolog)) in functions.iter().enumerate() {
        let entry = PDATA_FILE + 12 * i;
        let unwind = unwind_at + 4 * i;
        put(&mut f, entry, &begin.to_le_bytes());
        put(&mut f, entry + 4, &end.to_le_bytes());
        put(&mut f, entry + 8, &(PDATA + unwind as u32).to_le_bytes());
        put(&mut f, PDATA_FILE + unwind, &[0x01, prolog, 0, 0]);
    }
    f
}

/// Code at `TEXT + offset`.
struct Text(Vec<u8>);

impl Text {
    fn at(&mut self, rva: u32, bytes: &[u8]) {
        let at = (rva - TEXT) as usize;
        if self.0.len() < at + bytes.len() {
            self.0.resize(at + bytes.len(), 0xCC);
        }
        self.0[at..at + bytes.len()].copy_from_slice(bytes);
    }
}

const INSERTQ: [u8; 6] = [0xF2, 0x0F, 0x78, 0xC1, 0x08, 0x00]; // insertq xmm0, xmm1, 8, 0
/// mov rax, r10; add r10, 40h; clzero; cmp r10, r11; jb (15 bytes back).
const LOOP15: [u8; 15] = [
    0x4C, 0x89, 0xD0, 0x49, 0x83, 0xC2, 0x40, 0x0F, 0x01, 0xFC, 0x4D, 0x39, 0xDA, 0x72, 0xF1,
];
const EXTRQ: [u8; 6] = [0x66, 0x0F, 0x78, 0xC2, 0x10, 0x08]; // extrq xmm2, 16, 8

/// The hand-made title: each case at its own address.
fn title() -> (Vec<u8>, Vec<(u32, u32, u8)>) {
    let mut t = Text(Vec::new());
    let mut functions = Vec::new();
    // A: the sites of a function, after a 4-byte prologue.
    t.at(0x1000, &[0x48, 0x83, 0xEC, 0x28]); // sub rsp, 28h
    t.at(0x1004, &INSERTQ);
    t.at(0x100A, &EXTRQ);
    t.at(0x1010, &[0x0F, 0x01, 0xFA]); // monitorx
    t.at(0x1013, &[0x0F, 0x01, 0xFB]); // mwaitx
    t.at(0x1016, &[0x48, 0x83, 0xC4, 0x28, 0xC3]); // add rsp, 28h; ret
    functions.push((0x1000, 0x101B, 4));
    // Data that reads as the same instructions, between functions.
    t.at(0x1020, &INSERTQ);
    t.at(0x1026, &EXTRQ);
    t.at(0x102C, &[0x0F, 0x01, 0xFA]);
    // B: a jump into the middle of its `insertq`.
    t.at(0x1040, &[0x74, 0x03]); // jz 1045h
    t.at(0x1042, &INSERTQ);
    t.at(0x1048, &[0xC3]);
    functions.push((0x1040, 0x1049, 0));
    // C: an `insertq` inside the prologue the unwind data declares.
    t.at(0x1060, &INSERTQ);
    t.at(0x1066, &[0xC3]);
    functions.push((0x1060, 0x1067, 6));
    // D: a call, then an `insertq`, then bytes that are no instruction (as
    // after a call that does not return): uncertain.
    t.at(0x1080, &[0xE8, 0x1B, 0x00, 0x00, 0x00]); // call 10A0h
    t.at(0x1085, &INSERTQ);
    t.at(0x108B, &[0x06]); // push es: invalid in 64-bit mode
    functions.push((0x1080, 0x108C, 0));
    t.at(0x10A0, &[0xC3]); // E: a leaf
    // F: a leaf function the table does not list, reached by G's call.
    t.at(0x10C0, &[0xF2, 0x0F, 0x78, 0xD3, 0x04, 0x04, 0xC3]); // insertq xmm2, xmm3, 4, 4; ret
    t.at(0x10E0, &[0xE8, 0xDB, 0xFF, 0xFF, 0xFF, 0xC3]); // call 10C0h; ret
    functions.push((0x10E0, 0x10E6, 0));
    // H: a function of the table starts inside an `insertq`.
    t.at(0x1100, &[0x90, 0x90]);
    t.at(0x1102, &INSERTQ);
    t.at(0x1108, &[0xC3]);
    functions.push((0x1100, 0x1109, 0));
    functions.push((0x1104, 0x1108, 0));
    // I: forms without a native form here.
    t.at(0x1140, &[0xF2, 0x0F, 0x78, 0xC1, 0x10, 0x38]); // insertq xmm0, xmm1, 16, 56: past bit 63
    t.at(0x1146, &[0xF2, 0x0F, 0x79, 0xC1]); // insertq xmm0, xmm1
    t.at(0x114A, &[0x66, 0x41, 0x0F, 0x79, 0xC0]); // extrq xmm0, xmm8
    t.at(0x114F, &[0x0F, 0x01, 0xFD]); // rdpru
    t.at(0x1152, &[0x67, 0x0F, 0x01, 0xFA]); // monitorx with eax
    t.at(0x1156, &[0x0F, 0x01, 0xFC]); // clzero on its own
    t.at(0x1159, &[0xF3, 0x0F, 0x2B, 0x01]); // movntss [rcx], xmm0
    t.at(0x115D, &[0xC3]);
    functions.push((0x1140, 0x115E, 0));
    // J: the title's zeroing loop: clzero; add rax, 40h; cmp rax, rcx; jb.
    t.at(
        0x1180,
        &[
            0x0F, 0x01, 0xFC, 0x48, 0x83, 0xC0, 0x40, 0x48, 0x39, 0xC8, 0x72, 0xF4, 0xC3,
        ],
    );
    functions.push((0x1180, 0x118D, 0));
    // K: an `extrq` with REX (xmm9) in a loop, and a `clwb`.
    t.at(0x11C0, &[0x66, 0x41, 0x0F, 0x78, 0xC1, 0x08, 0x10]); // extrq xmm9, 8, 16
    t.at(0x11C7, &[0x66, 0x0F, 0xAE, 0x31]); // clwb [rcx]
    t.at(0x11CB, &[0x75, 0xF3, 0xC3]); // jnz 11C0h; ret
    functions.push((0x11C0, 0x11CE, 0));
    // L: a leaf function only a pointer names (a table of methods), shaped
    // as a function's start: found.
    t.at(0x1200, &[0xF2, 0x0F, 0x78, 0xE5, 0x08, 0x08, 0xC3]); // insertq xmm4, xmm5, 8, 8; ret
    // M: a pointer to bytes that read as the same, not after padding: data
    // in the code, never followed.
    t.at(
        0x123E,
        &[0x00, 0x00, 0xF2, 0x0F, 0x78, 0xE5, 0x08, 0x08, 0xC3],
    );
    // N: a pointer that is not 16-byte aligned: never followed.
    t.at(0x1261, &[0xF2, 0x0F, 0x78, 0xE5, 0x08, 0x08, 0xC3]);
    // O: the title's other zeroing loop, 15 bytes: mov rax, r10; add r10,
    // 40h; clzero; cmp r10, r11; jb (to the mov); ret.
    t.at(0x1280, &LOOP15);
    t.at(0x128F, &[0xC3]);
    functions.push((0x1280, 0x1290, 0));
    // P: the same loop, and a jump to its `cmp` from outside it.
    t.at(0x12C0, &[0x74, 0x0A]); // jz 12CCh
    t.at(0x12C2, &LOOP15);
    t.at(0x12D1, &[0xC3]);
    functions.push((0x12C0, 0x12D2, 0));
    functions.sort_unstable();
    (t.0, functions)
}

/// The pointers the hand-made title's relocations name.
const POINTERS: [u32; 3] = [0x1200, 0x1240, 0x1261];

fn title_image() -> (Vec<u8>, larp_pe::ImageInfo) {
    let (text, functions) = title();
    let file = fake_pe(&text, &functions, &POINTERS);
    let info = larp_pe::ImageInfo::parse(&file).expect("the hand-made image parses");
    (file, info)
}

fn scan_title() -> Scan {
    let (file, info) = title_image();
    scan::scan(&Image::new(&file, &info))
}

fn verdict(scan: &Scan, rva: u32) -> Option<Result<Kind, (Kind, Reason)>> {
    scan.sites
        .iter()
        .find(|s| s.rva == rva)
        .map(|s| Ok(s.kind))
        .or_else(|| {
            scan.skipped
                .iter()
                .find(|s| s.rva == rva)
                .map(|s| Err((s.kind, s.reason)))
        })
}

#[test]
fn eager_sites_in_functions_are_found_with_their_form() {
    let scan = scan_title();
    assert_eq!(scan.stats.functions, 12);
    assert_eq!(verdict(&scan, 0x1004), Some(Ok(Kind::Insertq)));
    assert_eq!(verdict(&scan, 0x100A), Some(Ok(Kind::Extrq)));
    assert_eq!(verdict(&scan, 0x1010), Some(Ok(Kind::Monitorx)));
    assert_eq!(verdict(&scan, 0x1013), Some(Ok(Kind::Mwaitx)));
    // A leaf function, reached by a call.
    assert_eq!(verdict(&scan, 0x10C0), Some(Ok(Kind::Insertq)));
    assert_eq!(verdict(&scan, 0x11C0), Some(Ok(Kind::Extrq)));
    assert_eq!(verdict(&scan, 0x11C7), Some(Ok(Kind::Clwb)));
    // A leaf function only a relocation's pointer names.
    assert_eq!(verdict(&scan, 0x1200), Some(Ok(Kind::Insertq)));
    assert_eq!(scan.stats.pointers, 1);
    let rvas: Vec<u32> = scan.sites.iter().map(|s| s.rva).collect();
    assert_eq!(
        rvas,
        [
            0x1004, 0x100A, 0x1010, 0x1013, 0x10C0, 0x11C0, 0x11C7, 0x1200, 0x1287
        ]
    );
}

#[test]
fn eager_the_15_byte_clzero_loop_is_rewritten_whole_unless_jumped_into() {
    let scan = scan_title();
    assert_eq!(verdict(&scan, 0x1287), Some(Ok(Kind::ClzeroLoop15)));
    let site = scan.sites.iter().find(|s| s.rva == 0x1287).unwrap();
    // From the `clzero` to the `jb`'s end; the `mov` and the `add` stay.
    assert_eq!(site.bytes, LOOP15[7..]);
    // natif-instructions' form: the loop over r10 and r11, its `cmp` and
    // `jb` inside the bytes rewritten.
    let (form, len) = rewrite::thunk_for(&LOOP15, 7, 0x1287).expect("the loop");
    assert_eq!(len, 8);
    let Rewrite::Native(n) = form else {
        panic!("not natif-instructions' form: {form:?}")
    };
    assert_eq!(n.kind, native::Kind::ClzeroLoop15 { cur: 10, end: 11 });
    assert_eq!(n.inner, [0x128A, 0x128D]);
    // A jump to its `cmp` (the first of `inner`), inside the bytes the
    // rewrite would take.
    assert_eq!(
        verdict(&scan, 0x12C9),
        Some(Err((Kind::ClzeroLoop15, Reason::Ambiguous)))
    );
    // A jump to its `jb` (the last of `inner`), in an image of its own.
    let mut t = Text(Vec::new());
    t.at(0x1000, &[0x74, 0x0D]); // jz 100Fh: the loop's `jb`
    t.at(0x1002, &LOOP15); // mov 1002h, add 1005h, clzero 1009h, cmp 100Ch, jb 100Fh
    t.at(0x1011, &[0xC3]);
    let file = fake_pe(&t.0, &[(0x1000, 0x1012, 0)], &[]);
    let info = larp_pe::ImageInfo::parse(&file).expect("parses");
    let jumped = scan::scan(&Image::new(&file, &info));
    assert_eq!(
        verdict(&jumped, 0x1009),
        Some(Err((Kind::ClzeroLoop15, Reason::Ambiguous)))
    );
    assert!(jumped.sites.is_empty());
    // Not the loop: its `jb` to elsewhere; the `clzero` alone has no form.
    let mut other = LOOP15.to_vec();
    other[14] = 0xF0;
    assert_eq!(rewrite::thunk_for(&other, 7, 0x1287), Err(Reason::TooShort));
}

/// The thunk of the 15-byte loop (natif-instructions', the one the pass at
/// load and the handler of the first fault both place), decoded, for every
/// pair of registers the loop can use: the loop as its documentation says,
/// no `clzero` left in it, and a scratch register kept on the stack.
#[test]
fn eager_the_15_byte_loop_thunk_decodes_as_the_loop() {
    use iced_x86::{Code, Register};
    let regs: Vec<u8> = (1..16).filter(|&r| r != 4).collect();
    for &cur in &regs {
        for &end in regs.iter().filter(|&&e| e != cur) {
            let (c, e) = (cur >> 3, end >> 3);
            let mut lp = Vec::new();
            // mov rax, cur; add cur, 40h; clzero; cmp cur, end; jb (15 back)
            lp.extend_from_slice(&[0x48 | c << 2, 0x89, 0xC0 | (cur & 7) << 3]);
            lp.extend_from_slice(&[0x48 | c, 0x83, 0xC0 | (cur & 7), 0x40]);
            lp.extend_from_slice(&[0x0F, 0x01, 0xFC]);
            lp.extend_from_slice(&[0x48 | e << 2 | c, 0x39, 0xC0 | (end & 7) << 3 | (cur & 7)]);
            lp.extend_from_slice(&[0x72, 0xF1]);
            let (form, len) = rewrite::thunk_for(&lp, 7, 0x1007).expect("the loop");
            assert_eq!(len, 8);
            let Rewrite::Native(native::Native {
                kind,
                fix: native::Fix::Call(thunk),
                ..
            }) = form
            else {
                panic!("cur {cur} end {end}: {form:?}")
            };
            assert_eq!(kind, native::Kind::ClzeroLoop15 { cur, end });
            let ins: Vec<iced_x86::Instruction> =
                iced_x86::Decoder::with_ip(64, thunk.code(), 0, iced_x86::DecoderOptions::NONE)
                    .into_iter()
                    .collect();
            let codes: Vec<Code> = ins.iter().map(|i| i.code()).collect();
            let mut want = vec![Code::Lea_r64_m, Code::Mov_rm64_r64, Code::Mov_rm64_r64, Code::And_rm64_imm8];
            want.extend([Code::Mov_rm64_imm32; 8]);
            want.extend([
                Code::Cmp_rm64_r64,
                Code::Jae_rel8_64,
                Code::Mov_rm64_r64,
                Code::Add_rm64_imm8,
                Code::Jmp_rel8_64,
                Code::Mov_r64_rm64,
                Code::Lea_r64_m,
                Code::Retnq,
            ]);
            assert_eq!(codes, want, "cur {cur} end {end}");
            // The scratch register: neither rax, rsp, cur nor end, kept at [rsp].
            let s = ins[1].op1_register();
            assert!(![Register::RAX, Register::RSP].contains(&s));
            assert!(![cur, end].contains(&(s.number() as u8)), "cur {cur} end {end}");
            assert_eq!(ins[1].memory_base(), Register::RSP);
            assert_eq!(ins[2].op0_register(), s);
            assert_eq!(ins[2].op1_register(), Register::RAX);
            assert_eq!(ins[3].op0_register(), s);
            assert_eq!(ins[3].immediate(1), (-64i64) as u64);
            for (k, i) in ins[4..12].iter().enumerate() {
                assert_eq!(i.memory_base(), s);
                assert_eq!(i.memory_displacement64(), 8 * k as u64);
                assert_eq!(i.immediate(1), 0);
            }
            assert_eq!(ins[12].op0_register().number() as u8, cur);
            assert_eq!(ins[12].op1_register().number() as u8, end);
            assert_eq!(ins[14].op0_register(), Register::RAX);
            assert_eq!(ins[14].op1_register().number() as u8, cur);
            assert_eq!(ins[15].op0_register().number() as u8, cur);
            assert_eq!(ins[15].immediate(1), 0x40);
            // jae to the scratch register's restore, jmp back to the line.
            assert_eq!(ins[13].near_branch_target(), ins[17].ip());
            assert_eq!(ins[16].near_branch_target(), ins[2].ip());
            assert_eq!(ins[17].op0_register(), s);
            assert!(codes.iter().all(|&c| c != Code::Clzeroq));
        }
    }
}

/// Memory of ours holding the hand-made title's code section, executable,
/// as if the image were mapped at [`Mem::base`], rewritten by the pass's own
/// writing ([`super::write_sites`]: natif-instructions' native forms through
/// its `rewrite_in`, the block of `extrq` thunks near the image).
#[cfg(all(windows, target_arch = "x86_64"))]
struct Mem(*mut u8);

#[cfg(all(windows, target_arch = "x86_64"))]
impl Mem {
    /// The hand-made title's code section, as mapped, changed by `change`.
    fn title(change: impl FnOnce(&mut [u8])) -> Mem {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc,
        };
        let (file, _) = title_image();
        // SAFETY: test memory.
        let mem = unsafe {
            VirtualAlloc(
                std::ptr::null(),
                TEXT_SIZE,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_EXECUTE_READWRITE,
            )
        } as *mut u8;
        assert!(!mem.is_null());
        let mut m = Mem(mem);
        m.code().copy_from_slice(&mapped_text(&file));
        change(m.code());
        m
    }

    fn base(&self) -> usize {
        self.0 as usize - TEXT as usize
    }

    fn code(&mut self) -> &mut [u8] {
        // SAFETY: the memory holds the section.
        unsafe { std::slice::from_raw_parts_mut(self.0, TEXT_SIZE) }
    }

    /// The pass's writing of the sites of `scan`, as at load.
    fn rewrite(&mut self, scan: &Scan) -> Outcome {
        let sites: Vec<&scan::Site> = scan.sites.iter().collect();
        let mut outcome = Outcome::default();
        // SAFETY: our memory, which no thread runs; its section is TEXT.
        unsafe {
            super::write_sites(
                self.base(),
                TEXT as usize + TEXT_SIZE,
                &[(TEXT, TEXT_SIZE as u32)],
                &sites,
                &mut outcome,
            )
        };
        outcome
    }

    /// The target of the `call rel32` at `rva`.
    fn call_target(&mut self, rva: u32) -> usize {
        let at = (rva - TEXT) as usize;
        let code = self.code();
        assert_eq!(code[at], 0xE8, "a call at {rva:#x}");
        let rel = i32::from_le_bytes(code[at + 1..at + 5].try_into().unwrap());
        (self.0 as usize + at + 5).wrapping_add_signed(rel as isize)
    }
}

#[cfg(all(windows, target_arch = "x86_64"))]
impl Drop for Mem {
    fn drop(&mut self) {
        use windows_sys::Win32::System::Memory::{MEM_RELEASE, VirtualFree};
        // SAFETY: frees the test memory (the thunks placed for it stay).
        unsafe { VirtualFree(self.0 as _, 0, MEM_RELEASE) };
    }
}

/// The hand-made title's function O (the 15-byte `clzero` loop) rewritten in
/// memory of ours and run: the lines from `r10` up to `r11` zeroed and
/// nothing after them, `rax`, `r10` and the flags as the loop leaves them,
/// on a processor without `clzero` (no `clzero` is left to run).
#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn eager_a_rewritten_clzero_loop_runs_natively() {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree,
    };
    let scan = scan_title();
    // SAFETY: test memory.
    let buf = unsafe {
        VirtualAlloc(
            std::ptr::null(),
            4096,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        )
    } as *mut u8;
    assert!(!buf.is_null());
    let mut mem = Mem::title(|_| {});
    let outcome = mem.rewrite(&scan);
    assert_eq!(outcome.patched.get(&Kind::ClzeroLoop15), Some(&1), "{outcome:?}");
    let code = mem.code();
    assert_eq!(code[0x287], 0xE8);
    assert_eq!(code[0x280..0x287], LOOP15[..7]);
    let mem_at = mem.0;
    // SAFETY: the buffer is 4096 bytes.
    let lines = unsafe { std::slice::from_raw_parts_mut(buf, 4096) };
    // From a line's start, and from inside one: the lines that hold the
    // five addresses are zeroed, `rax` is the last address itself.
    for skew in [0u64, 8] {
        lines.fill(0xAA);
        let start = buf as u64 + skew;
        let end = start + 5 * 64;
        let (rax, r10, flags): (u64, u64, u64);
        // SAFETY: function O: `mov rax, r10; add r10, 40h`, then the call to the
        // thunk, which writes the lines of the buffer from `r10` below `r11`.
        unsafe {
            std::arch::asm!(
                "call {f}",
                "pushfq",
                "pop {fl}",
                f = in(reg) mem_at.add(0x280),
                fl = out(reg) flags,
                out("rax") rax,
                inout("r10") start => r10,
                in("r11") end,
            );
        }
        assert_eq!(rax, start + 4 * 64);
        assert_eq!(r10, end);
        let arithmetic = u64::from(super::super::ARITHMETIC);
        assert_eq!(
            flags & arithmetic,
            u64::from(super::super::cmp_flags(end, end))
        );
        assert!(lines[..320].iter().all(|&b| b == 0));
        assert!(lines[320..].iter().all(|&b| b == 0xAA));
    }
    // SAFETY: frees the test buffer.
    unsafe { VirtualFree(buf as _, 0, MEM_RELEASE) };
}

#[test]
fn eager_data_like_instructions_outside_functions_are_never_patched() {
    let scan = scan_title();
    for rva in [0x1020, 0x1026, 0x102C] {
        assert_eq!(
            verdict(&scan, rva),
            None,
            "{rva:#x}: data between functions"
        );
    }
    // Nothing found at all between A's end and B's start.
    assert!(
        scan.sites
            .iter()
            .all(|s| !(0x101B..0x1040).contains(&s.rva))
    );
    assert!(
        scan.skipped
            .iter()
            .all(|s| !(0x101B..0x1040).contains(&s.rva))
    );
    // Pointers to code not shaped as a function's start are not followed.
    for rva in [0x1240, 0x1261] {
        assert_eq!(
            verdict(&scan, rva),
            None,
            "{rva:#x}: named by a pointer, not a function's start"
        );
    }
}

#[test]
fn eager_a_jump_target_inside_a_site_refuses_it() {
    let scan = scan_title();
    // A branch into its middle.
    assert_eq!(
        verdict(&scan, 0x1042),
        Some(Err((Kind::Insertq, Reason::Ambiguous)))
    );
    // A function of the table starting inside it.
    assert_eq!(
        verdict(&scan, 0x1102),
        Some(Err((Kind::Insertq, Reason::Ambiguous)))
    );
    assert!(scan.stats.conflicts >= 2);
}

#[test]
fn eager_prologue_and_uncertain_sites_are_left_to_the_first_execution() {
    let scan = scan_title();
    assert_eq!(
        verdict(&scan, 0x1060),
        Some(Err((Kind::Insertq, Reason::Prologue)))
    );
    assert_eq!(
        verdict(&scan, 0x1085),
        Some(Err((Kind::Insertq, Reason::Uncertain)))
    );
    assert!(scan.stats.bad_runs >= 1);
}

#[test]
fn eager_forms_without_a_native_form_say_why() {
    let scan = scan_title();
    assert_eq!(
        verdict(&scan, 0x1140),
        Some(Err((Kind::Insertq, Reason::Field)))
    );
    assert_eq!(
        verdict(&scan, 0x1146),
        Some(Err((Kind::InsertqReg, Reason::TooShort)))
    );
    assert_eq!(
        verdict(&scan, 0x114A),
        Some(Err((Kind::ExtrqReg, Reason::NoThunk)))
    );
    assert_eq!(
        verdict(&scan, 0x114F),
        Some(Err((Kind::Rdpru, Reason::TooShort)))
    );
    assert_eq!(
        verdict(&scan, 0x1152),
        Some(Err((Kind::Monitorx, Reason::Encoding)))
    );
    assert_eq!(
        verdict(&scan, 0x1156),
        Some(Err((Kind::Clzero, Reason::TooShort)))
    );
    assert_eq!(
        verdict(&scan, 0x1159),
        Some(Err((Kind::Movntss, Reason::TooShort)))
    );
    assert_eq!(
        verdict(&scan, 0x1180),
        Some(Err((Kind::ClzeroLoop, Reason::ClzeroPass)))
    );
}

/// The image's code section, as mapped.
fn mapped_text(file: &[u8]) -> Vec<u8> {
    file[TEXT_FILE..TEXT_FILE + TEXT_SIZE].to_vec()
}

/// The forms of the sites of `scan`, read from the hand-made title's file.
fn forms_of(scan: &Scan) -> Vec<Rewrite> {
    let (file, info) = title_image();
    let image = Image::new(&file, &info);
    scan.sites
        .iter()
        .map(|s| {
            let (code, at) = image.code_around(s.rva, native::BEFORE).expect("in code");
            let (form, len) = rewrite::thunk_for(code, at, u64::from(s.rva)).expect("a form");
            assert_eq!(len, s.bytes.len());
            assert_eq!(form.kind(), s.kind);
            form
        })
        .collect()
}

#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn eager_sites_become_calls_and_in_place_forms() {
    let scan = scan_title();
    // The block holds this module's own thunks only: the two `extrq`s'.
    let forms = forms_of(&scan);
    let block = Block::new(&rewrite::thunks_of(&forms));
    assert_eq!(block.thunks.len(), 2);
    assert!(
        forms
            .iter()
            .filter(|f| matches!(f, Rewrite::Native(_)))
            .count()
            == 6,
        "{forms:?}"
    );
    let mut mem = Mem::title(|_| {});
    let outcome = mem.rewrite(&scan);
    assert_eq!(outcome.patched_count(), scan.sites.len(), "{outcome:?}");
    assert_eq!(outcome.skipped_count(), 0, "{outcome:?}");
    // `insertq`: a call to natif-instructions' thunk, `insertq_thunk`'s SSE2
    // code, then a NOP.
    let thunk = mem.call_target(0x1004);
    let layout = crate::console_insn::insertq_thunk::layout(0, 1, 8, 0).unwrap();
    // SAFETY: the thunk the pass placed, its code `layout.end` bytes.
    let placed = unsafe { std::slice::from_raw_parts(thunk as *const u8, layout.end) };
    assert_eq!(placed, &layout.bytes[..layout.end]);
    // `extrq`: a call to the block's leaf thunk.
    let extrq = mem.call_target(0x100A);
    let want = rewrite::extrq_code(2, 16, 8);
    // SAFETY: the block the pass placed.
    let placed = unsafe { std::slice::from_raw_parts(extrq as *const u8, want.len()) };
    assert_eq!(placed, &want[..]);
    // The 15-byte loop: a call from its `clzero` to natif-instructions'
    // thunk, NOPs to its `jb`'s end.
    let looped = mem.call_target(0x1287);
    let (Rewrite::Native(native::Native {
        fix: native::Fix::Call(t),
        ..
    }), _) = rewrite::thunk_for(&LOOP15, 7, 0x1287).unwrap()
    else {
        panic!("the loop's form")
    };
    // SAFETY: the thunk the pass placed.
    let placed = unsafe { std::slice::from_raw_parts(looped as *const u8, t.code().len()) };
    assert_eq!(placed, t.code());
    let code = mem.code();
    let at = |rva: u32, n: usize| code[(rva - TEXT) as usize..][..n].to_vec();
    assert_eq!(at(0x1009, 1), [0x90]);
    assert_eq!(at(0x1010, 3), [0x0F, 0x1F, 0x00]);
    assert_eq!(at(0x1013, 3), [0xF3, 0x90, 0x90]);
    assert_eq!(at(0x11C7, 4), [0x0F, 0x1F, 0x40, 0x00]);
    assert_eq!(at(0x128C, 3), [0x0F, 0x1F, 0x00]);
    assert_eq!(at(0x1280, 7), LOOP15[..7]);
    // The code between sites, and the data between functions, unchanged.
    assert_eq!(at(0x1000, 4), [0x48, 0x83, 0xEC, 0x28]);
    assert_eq!(at(0x1020, 6), INSERTQ);
}

#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn eager_unexpected_bytes_are_refused() {
    let scan = scan_title();
    // Another write changed the `extrq` (this module's block) and an
    // `insertq` (natif-instructions' form) since they were found.
    let mut mem = Mem::title(|code| {
        code[(0x100A - TEXT) as usize + 4] = 0x11;
        code[(0x1200 - TEXT) as usize + 4] = 0x10;
    });
    let outcome = mem.rewrite(&scan);
    assert_eq!(outcome.skipped.get(&Reason::Bytes), Some(&2), "{outcome:?}");
    assert_eq!(outcome.patched_count(), scan.sites.len() - 2);
    let code = mem.code();
    assert_eq!(
        code[(0x100A - TEXT) as usize..][..6],
        [0x66, 0x0F, 0x78, 0xC2, 0x11, 0x08]
    );
    assert_eq!(
        code[(0x1200 - TEXT) as usize..][..6],
        [0xF2, 0x0F, 0x78, 0xE5, 0x10, 0x08]
    );
}

#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn eager_no_site_is_patched_twice() {
    let scan = scan_title();
    let mut rvas: Vec<u32> = scan
        .sites
        .iter()
        .map(|s| s.rva)
        .chain(scan.skipped.iter().map(|s| s.rva))
        .collect();
    let all = rvas.len();
    rvas.sort_unstable();
    rvas.dedup();
    assert_eq!(rvas.len(), all, "each site once in a scan");
    let mut mem = Mem::title(|_| {});
    let first = mem.rewrite(&scan);
    assert_eq!(first.patched_count(), scan.sites.len());
    let after_first = mem.code().to_vec();
    // The same sites again (a second load of the same list): nothing.
    let second = mem.rewrite(&scan);
    assert_eq!(second.patched_count(), 0);
    assert_eq!(second.skipped.get(&Reason::Bytes), Some(&scan.sites.len()));
    assert_eq!(mem.code(), &after_first[..]);
    // Nor does a list read back write a site the scan did not give.
    let exe = list::ExeId {
        sha256: [1; 32],
        blake3: [4; 32],
    };
    let text = list::to_text(&scan, &exe, &[2; 32]);
    let back = list::parse(&text, &exe, &[2; 32]).expect("a whole list");
    assert_eq!(back.sites, scan.sites);
    assert_eq!(back.skipped, scan.skipped);
    assert_eq!(back.stats, scan.stats);
}

#[test]
fn eager_a_corrupt_list_or_another_exes_is_made_again() {
    use std::cell::Cell;
    let (file, info) = title_image();
    let dir = std::env::temp_dir().join(format!("jlvi-eager-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (blake3, sha, layer) = ([5u8; 32], [7u8; 32], [9u8; 32]);
    let path = dir.join(list::file_name(&sha));
    let hashed = Cell::new(0);
    let sha256 = || {
        hashed.set(hashed.get() + 1);
        sha
    };
    let source = |layer: &[u8; 32]| sites(&file, &info, &blake3, sha256, layer, Some(&dir)).1;
    let (first, from, exe) = sites(&file, &info, &blake3, sha256, &layer, Some(&dir));
    assert_eq!(from, Source::Scan(Refusal::Missing, true));
    assert_eq!(
        exe,
        list::ExeId {
            sha256: sha,
            blake3
        }
    );
    assert_eq!(hashed.get(), 1);
    let (again, from, _) = sites(&file, &info, &blake3, sha256, &layer, Some(&dir));
    assert_eq!(from, Source::List);
    assert_eq!(again.sites, first.sites);
    assert_eq!(hashed.get(), 1, "the key file spares the SHA-256");
    // One byte changed: refused, scanned, saved again.
    let mut text = std::fs::read(&path).unwrap();
    let at = text.iter().position(|&b| b == b's').unwrap() + 40;
    text[at] ^= 1;
    std::fs::write(&path, &text).unwrap();
    assert_eq!(source(&layer), Source::Scan(Refusal::Corrupt, true));
    assert_eq!(source(&layer), Source::List);
    // A truncated list.
    let whole = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, &whole[..whole.len() / 2]).unwrap();
    assert_eq!(source(&layer), Source::Scan(Refusal::Corrupt, true));
    // Another executable's list under this one's name: another SHA-256, or
    // the same with another BLAKE3.
    let other = list::ExeId {
        sha256: [8; 32],
        blake3,
    };
    std::fs::write(&path, list::to_text(&first, &other, &layer)).unwrap();
    assert_eq!(source(&layer), Source::Scan(Refusal::OtherExe, true));
    let other = list::ExeId {
        sha256: sha,
        blake3: [6; 32],
    };
    std::fs::write(&path, list::to_text(&first, &other, &layer)).unwrap();
    assert_eq!(source(&layer), Source::Scan(Refusal::OtherExe, true));
    // Another layer's.
    assert_eq!(source(&[3; 32]), Source::Scan(Refusal::OtherLayer, true));
    // A key file that is wrong: the SHA-256 is computed, the list used.
    std::fs::write(dir.join(list::key_name(&blake3)), "sha256 00\n").unwrap();
    let before = hashed.get();
    assert_eq!(source(&[3; 32]), Source::List);
    assert_eq!(hashed.get(), before + 1);
    assert_eq!(source(&[3; 32]), Source::List);
    assert_eq!(hashed.get(), before + 1, "the key file is right again");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn eager_the_host_and_the_switches_choose_the_sites() {
    let scan = scan_title();
    let sse4a = Missing::NONE.with(scan::Feature::Sse4a);
    let chosen = choose(&scan, sse4a, Switches::ALL);
    let kinds: Vec<Kind> = chosen.sites.iter().map(|s| s.kind).collect();
    assert_eq!(
        kinds,
        [
            Kind::Insertq,
            Kind::Extrq,
            Kind::Insertq,
            Kind::Extrq,
            Kind::Insertq
        ]
    );
    // The waits and the `clwb` are not this host's to rewrite; nor are their skips counted.
    assert_eq!(chosen.skipped.get(&Reason::Encoding), None);
    let off = Switches {
        insertq: false,
        ..Switches::ALL
    };
    let chosen = choose(&scan, Missing::ALL, off);
    assert!(chosen.sites.iter().all(|s| s.kind != Kind::Insertq));
    assert_eq!(chosen.skipped.get(&Reason::Switch), Some(&3));
    let no_clzero = Switches {
        clzero: false,
        ..Switches::ALL
    };
    let chosen = choose(&scan, Missing::ALL, no_clzero);
    assert_eq!(chosen.skipped.get(&Reason::ClzeroPass), None);
    assert_eq!(chosen.skipped.get(&Reason::Switch), Some(&2));
    assert!(choose(&scan, Missing::NONE, Switches::ALL).sites.is_empty());
}

#[test]
fn eager_prepared_image_gives_the_original_sha256() {
    use sha2::Digest;
    let (file, _) = title_image();
    let prepared = crate::prepare(&file).expect("prepared");
    assert_ne!(prepared.bytes, file, "prepare changes the headers");
    let want: [u8; 32] = sha2::Sha256::digest(&file).into();
    assert_eq!(prepared.original_sha256(), want);
}

#[test]
fn eager_extrq_thunk_encodes_its_operands() {
    // psrlq xmm2, 8; psllq xmm2, 48; psrlq xmm2, 48; movq xmm2, xmm2; ret
    assert_eq!(
        rewrite::extrq_code(2, 16, 8),
        [
            0x66, 0x0F, 0x73, 0xD2, 8, 0x66, 0x0F, 0x73, 0xF2, 48, 0x66, 0x0F, 0x73, 0xD2, 48,
            0xF3, 0x0F, 0x7E, 0xD2, 0xC3
        ]
    );
    assert_eq!(
        rewrite::thunk_for(&EXTRQ, 0, 0),
        Ok((
            Rewrite::Call(Thunk::Extrq {
                dst: 2,
                len: 16,
                index: 8
            }),
            6
        ))
    );
}

/// The thunks of `extrq`, run natively, against the emulator's `extrq`:
/// every other XMM register, the flags and the stack pointer unchanged.
#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn eager_extrq_thunks_do_what_the_emulator_does() {
    use std::arch::x86_64::__m128i;
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualFree,
    };
    // SAFETY: one RWX test page.
    let page = unsafe {
        VirtualAlloc(
            std::ptr::null(),
            4096,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_EXECUTE_READWRITE,
        )
    } as *mut u8;
    assert!(!page.is_null());
    let m = |v: [u64; 2]| -> __m128i {
        // SAFETY: both are 16 bytes of plain data.
        unsafe { std::mem::transmute(v) }
    };
    let back = |v: __m128i| -> [u64; 2] {
        // SAFETY: as above.
        unsafe { std::mem::transmute(v) }
    };
    let fields = [
        (16u8, 8u8),
        (8, 16),
        (0, 0),
        (1, 63),
        (63, 1),
        (32, 32),
        (40, 40),
        (0, 5),
    ];
    for &(len, index) in &fields {
        for dst in 0..16u8 {
            let code = rewrite::extrq_code(dst, len, index);
            // SAFETY: the code fits the page.
            unsafe { std::ptr::copy_nonoverlapping(code.as_ptr(), page, code.len()) };
            let mut regs = [[0u64; 2]; 16];
            for (r, v) in regs.iter_mut().enumerate() {
                *v = [0x0123_4567_89AB_CDEF ^ (r as u64 * 0x1111), !(r as u64)];
            }
            let want = super::super::extrq(regs[dst as usize][0], len, index);
            let mut x = regs.map(m);
            let (flags_in, flags_out, rsp_in, rsp_out): (u64, u64, u64, u64);
            // SAFETY: the thunk is called and returns, touching no memory.
            unsafe {
                std::arch::asm!(
                    "stc",
                    "pushfq", "pop {fi}",
                    "mov {ri}, rsp",
                    "call {thunk}",
                    "mov {ro}, rsp",
                    "pushfq", "pop {fo}",
                    thunk = in(reg) page,
                    fi = out(reg) flags_in, fo = out(reg) flags_out,
                    ri = out(reg) rsp_in, ro = out(reg) rsp_out,
                    inout("xmm0") x[0], inout("xmm1") x[1], inout("xmm2") x[2], inout("xmm3") x[3],
                    inout("xmm4") x[4], inout("xmm5") x[5], inout("xmm6") x[6], inout("xmm7") x[7],
                    inout("xmm8") x[8], inout("xmm9") x[9], inout("xmm10") x[10], inout("xmm11") x[11],
                    inout("xmm12") x[12], inout("xmm13") x[13], inout("xmm14") x[14], inout("xmm15") x[15],
                );
            }
            for (r, v) in x.into_iter().map(back).enumerate() {
                let expected = if r == dst as usize {
                    [want, 0]
                } else {
                    regs[r]
                };
                assert_eq!(v, expected, "xmm{r} after extrq xmm{dst}, {len}, {index}");
            }
            assert_eq!(flags_out, flags_in, "flags");
            assert_eq!(rsp_out, rsp_in, "stack pointer");
        }
    }
    // SAFETY: frees the test page.
    unsafe { VirtualFree(page as _, 0, MEM_RELEASE) };
}

/// The hand-made title's function A rewritten in memory of ours and run: its
/// `insertq` and `extrq` run as calls to their thunks (natif-instructions'
/// SSE2 thunk, the block's), its waits as NOPs, on any processor (no SSE4a
/// instruction is left), and leave the registers as the emulator would.
#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn eager_a_rewritten_function_runs_natively() {
    use std::arch::x86_64::__m128i;
    let scan = scan_title();
    let mut mem = Mem::title(|_| {});
    let outcome = mem.rewrite(&scan);
    assert_eq!(outcome.patched_count(), scan.sites.len(), "{outcome:?}");
    let code = mem.code();
    // Function A: no SSE4a or MONITORX instruction left in it.
    let a = &code[..0x1B];
    let mut decoder = iced_x86::Decoder::with_ip(64, a, 0, iced_x86::DecoderOptions::NONE);
    for ins in &mut decoder {
        assert_eq!(
            Kind::of(&ins),
            None,
            "{:?} left at {:#x}",
            ins.code(),
            ins.ip()
        );
    }
    let m = |v: [u64; 2]| -> __m128i {
        // SAFETY: plain data.
        unsafe { std::mem::transmute(v) }
    };
    let back = |v: __m128i| -> [u64; 2] {
        // SAFETY: plain data.
        unsafe { std::mem::transmute(v) }
    };
    let (d0, s1, e2) = (
        0x0123_4567_89AB_CDEFu64,
        0xFEDC_BA98_7654_3210u64,
        0x1122_3344_5566_7788u64,
    );
    let (mut x0, mut x1, mut x2) = (m([d0, 0x5555]), m([s1, 0x7777]), m([e2, 0x9999]));
    // SAFETY: function A of the rewritten code: it takes 28h bytes of stack,
    // calls two thunks, and returns; rax is valid for the NOP
    // that took `monitorx`'s place (it reads nothing).
    unsafe {
        std::arch::asm!(
            "call {f}",
            f = in(reg) mem.0,
            inout("xmm0") x0, inout("xmm1") x1, inout("xmm2") x2,
            out("rax") _,
        );
    }
    assert_eq!(back(x0), [super::super::insertq(d0, s1, 8, 0), 0]);
    assert_eq!(back(x1), [s1, 0x7777]);
    assert_eq!(back(x2), [super::super::extrq(e2, 16, 8), 0]);
}

/// The hand-made title mapped by the Windows loader, as `crate::load` maps
/// the title, rewritten at load by the pass itself (protections, the block
/// of thunks near the image, its unwind data), then run: on a host without
/// SSE4a its `insertq` and `extrq` no longer exist in it. A second pass over
/// the same mapping writes nothing; a new mapping takes the saved list.
#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn eager_a_mapped_image_is_rewritten_at_load_and_runs() {
    use std::arch::x86_64::__m128i;
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::FreeLibrary;
    use windows_sys::Win32::System::LibraryLoader::LoadLibraryExW;
    if !Missing::host().lacks(scan::Feature::Sse4a) {
        println!(
            "eager mapped: SKIPPED (this processor has SSE4a: nothing to rewrite) [skipped=1]"
        );
        return;
    }
    let (file, _) = title_image();
    let prepared = crate::prepare(&file).expect("prepared");
    let dir = std::env::temp_dir().join(format!("jlvi-eager-map-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("eager-title.dll");
    std::fs::write(&path, &prepared.bytes).unwrap();
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let map = || {
        // SAFETY: a terminated path; the image has no entry point and no imports.
        let module = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), 0) };
        assert!(!module.is_null(), "{}", std::io::Error::last_os_error());
        module
    };
    let module = map();
    let base = module as usize;
    let (at_load, _) = crate::native_stats::patched_counts();
    // SAFETY: just mapped; none of its code has run.
    let first = unsafe { super::rewrite_at_load_in(base, &prepared, Some(&dir)) }
        .expect("a host without SSE4a");
    assert_eq!(first.source, Source::Scan(Refusal::Missing, true));
    // The `native:` line counts them (natif-compteur): at least these, other
    // tests may count theirs meanwhile.
    let (counted, _) = crate::native_stats::patched_counts();
    assert!(
        counted - at_load >= first.outcome.patched_count() as u64,
        "{counted} - {at_load} < {}",
        first.outcome.patched_count()
    );
    let sse4a = first
        .outcome
        .patched
        .get(&Kind::Insertq)
        .copied()
        .unwrap_or(0)
        + first
            .outcome
            .patched
            .get(&Kind::Extrq)
            .copied()
            .unwrap_or(0);
    assert_eq!(sse4a, 5, "{:?}", first.outcome);
    // SAFETY: the mapped image's code section.
    let code = unsafe { std::slice::from_raw_parts((base + TEXT as usize) as *const u8, 0x300) };
    assert_eq!(code[4], 0xE8, "the insertq of function A is a call");
    assert_eq!(
        code[0x20..0x26],
        INSERTQ,
        "data between functions untouched"
    );
    assert_eq!(code[0x42..0x48], INSERTQ, "an ambiguous site untouched");
    let mut decoder =
        iced_x86::Decoder::with_ip(64, &code[..0x1B], 0, iced_x86::DecoderOptions::NONE);
    for ins in &mut decoder {
        assert_ne!(
            Kind::of(&ins).map(|k| k.feature()),
            Some(scan::Feature::Sse4a)
        );
    }
    let m = |v: [u64; 2]| -> __m128i {
        // SAFETY: plain data.
        unsafe { std::mem::transmute(v) }
    };
    let back = |v: __m128i| -> [u64; 2] {
        // SAFETY: plain data.
        unsafe { std::mem::transmute(v) }
    };
    let (d0, s1, e2) = (
        0x0123_4567_89AB_CDEFu64,
        0xFEDC_BA98_7654_3210u64,
        0x1122_3344_5566_7788u64,
    );
    let (mut x0, mut x1, mut x2) = (m([d0, 0x5555]), m([s1, 0x7777]), m([e2, 0x9999]));
    // SAFETY: function A of the mapped, rewritten image (see
    // `eager_a_rewritten_function_runs_natively`).
    unsafe {
        std::arch::asm!(
            "call {f}",
            f = in(reg) base + TEXT as usize,
            inout("xmm0") x0, inout("xmm1") x1, inout("xmm2") x2,
            out("rax") _,
        );
    }
    assert_eq!(back(x0), [super::super::insertq(d0, s1, 8, 0), 0]);
    assert_eq!(back(x1), [s1, 0x7777]);
    assert_eq!(back(x2), [super::super::extrq(e2, 16, 8), 0]);
    // The same mapping again: every site's bytes are already the new ones.
    // SAFETY: as above.
    let again = unsafe { super::rewrite_at_load_in(base, &prepared, Some(&dir)) }.unwrap();
    assert_eq!(again.source, Source::List);
    assert_eq!(again.outcome.patched_count(), 0);
    assert_eq!(
        again.outcome.skipped.get(&Reason::Bytes),
        Some(&first.outcome.patched_count())
    );
    // A new mapping: from the saved list, the same sites.
    // SAFETY: the module this test loaded.
    unsafe { FreeLibrary(module) };
    let module = map();
    // SAFETY: just mapped.
    let fresh =
        unsafe { super::rewrite_at_load_in(module as usize, &prepared, Some(&dir)) }.unwrap();
    assert_eq!(fresh.source, Source::List);
    assert_eq!(fresh.outcome.patched, first.outcome.patched);
    // SAFETY: as above.
    unsafe { FreeLibrary(module) };
    let _ = std::fs::remove_dir_all(&dir);
}

/// The title's executable, if this machine has it (`JLVI_NATIF_EXE`).
fn title_exe() -> Option<Vec<u8>> {
    let path = std::env::var_os("JLVI_NATIF_EXE")?;
    std::fs::read(path).ok()
}

/// The sites of the title's executable, compared with the inventory made
/// apart from this code (`JLVI_NATIF_INVENTAIRE`, a JSON file or a folder of
/// `inventaire-*.json`, the newest taken): the oracle. Without the
/// executable or the inventory the comparison is skipped, and says so.
#[test]
fn eager_title_exe_sites_match_the_inventory() {
    let Some(file) = title_exe() else {
        println!("eager oracle: SKIPPED (JLVI_NATIF_EXE not set or unreadable) [skipped=1]");
        return;
    };
    let info = larp_pe::ImageInfo::parse(&file).expect("the title's executable parses");
    let started = std::time::Instant::now();
    let scan = scan::scan(&Image::new(&file, &info));
    let took = started.elapsed();
    let mut by_kind = std::collections::BTreeMap::<(&str, &str), usize>::new();
    for s in &scan.sites {
        *by_kind.entry((s.kind.name(), "rewrite")).or_default() += 1;
    }
    for s in &scan.skipped {
        *by_kind.entry((s.kind.name(), s.reason.name())).or_default() += 1;
    }
    println!(
        "eager oracle: scan of the title in {took:?}: {:?}",
        scan.stats
    );
    for ((kind, verdict), n) in &by_kind {
        println!("eager oracle:   {kind:12} {verdict:12} {n}");
    }
    let chosen = choose(&scan, Missing::host(), Switches::ALL);
    println!(
        "eager oracle: this host ({}): {} sites rewritten at load, {} left: {:?}",
        Missing::host().names(),
        chosen.sites.len(),
        chosen.skipped.values().sum::<usize>(),
        chosen.skipped
    );
    // Each site once.
    let mut rvas: Vec<u32> = scan
        .sites
        .iter()
        .map(|s| s.rva)
        .chain(scan.skipped.iter().map(|s| s.rva))
        .collect();
    let n = rvas.len();
    rvas.sort_unstable();
    rvas.dedup();
    assert_eq!(rvas.len(), n);
    // Each site's bytes are the file's, and decode as its form.
    let image = Image::new(&file, &info);
    for s in &scan.sites {
        let here = image.code_at(s.rva).expect("in code");
        assert_eq!(&here[..s.bytes.len()], &s.bytes[..]);
        let (code, at) = image.code_around(s.rva, native::BEFORE).expect("in code");
        let (form, len) = rewrite::thunk_for(code, at, u64::from(s.rva)).expect("a form");
        assert_eq!((len, form.kind()), (s.bytes.len(), s.kind), "{:#x}", s.rva);
    }
    let Some(inventory) = inventory::read() else {
        println!(
            "eager oracle: inventory SKIPPED (JLVI_NATIF_INVENTAIRE not set or no inventaire-*.json) [skipped=1]"
        );
        return;
    };
    inventory::compare(&inventory, &scan, &image);
}

/// The inventory of the title's console instructions made apart from this
/// code (`natif-inventaire`, format `natif-inventaire/1`): a JSON object
/// whose `sites` each carry `rva` (a hex string) and `mnemonique`, with the
/// function `.pdata` or the inventory's own search gives (`fonction.source`).
mod inventory {
    use super::{Image, Scan};
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    pub(super) struct Inventory {
        pub(super) path: PathBuf,
        /// rva -> (mnemonic, where the inventory found its function).
        pub(super) sites: BTreeMap<u32, (String, String)>,
        /// The extensions its processor lacks (`cpu.absentes`): it lists the
        /// sites of those only.
        pub(super) absent: Vec<String>,
    }

    fn newest_in(dir: &std::path::Path) -> Option<PathBuf> {
        std::fs::read_dir(dir)
            .ok()?
            .filter_map(Result::ok)
            .filter(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.starts_with("inventaire-") && name.ends_with(".json")
            })
            .max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())
            .map(|e| e.path())
    }

    pub(super) fn read() -> Option<Inventory> {
        let given = PathBuf::from(std::env::var_os("JLVI_NATIF_INVENTAIRE")?);
        let path = if given.is_dir() {
            newest_in(&given)?
        } else {
            given
        };
        let text = std::fs::read_to_string(&path).ok()?;
        let absent = json(&text)
            .and_then(
                |root| match root.get("cpu").and_then(|c| c.get("absentes")) {
                    Some(Json::Arr(names)) => Some(
                        names
                            .iter()
                            .filter_map(|n| n.str().map(str::to_owned))
                            .collect(),
                    ),
                    _ => None,
                },
            )
            .unwrap_or_default();
        Some(Inventory {
            sites: parse(&text),
            path,
            absent,
        })
    }

    /// A JSON value, as much of JSON as an inventory uses.
    #[derive(Debug, Clone, PartialEq)]
    pub(super) enum Json {
        Null,
        Bool(bool),
        Num(f64),
        Str(String),
        Arr(Vec<Json>),
        Obj(Vec<(String, Json)>),
    }

    impl Json {
        pub(super) fn get(&self, key: &str) -> Option<&Json> {
            match self {
                Json::Obj(fields) => fields.iter().find(|(k, _)| k == key).map(|(_, v)| v),
                _ => None,
            }
        }

        pub(super) fn str(&self) -> Option<&str> {
            match self {
                Json::Str(s) => Some(s),
                _ => None,
            }
        }
    }

    /// Parses a JSON text.
    pub(super) fn json(text: &str) -> Option<Json> {
        let mut p = Parser {
            s: text.as_bytes(),
            at: 0,
        };
        let v = p.value()?;
        p.ws();
        (p.at == p.s.len()).then_some(v)
    }

    struct Parser<'t> {
        s: &'t [u8],
        at: usize,
    }

    impl Parser<'_> {
        fn ws(&mut self) {
            while self.s.get(self.at).is_some_and(|c| c.is_ascii_whitespace()) {
                self.at += 1;
            }
        }

        fn eat(&mut self, c: u8) -> Option<()> {
            self.ws();
            (self.s.get(self.at) == Some(&c)).then(|| self.at += 1)
        }

        fn value(&mut self) -> Option<Json> {
            self.ws();
            match *self.s.get(self.at)? {
                b'{' => {
                    self.at += 1;
                    let mut fields = Vec::new();
                    if self.eat(b'}').is_some() {
                        return Some(Json::Obj(fields));
                    }
                    loop {
                        self.ws();
                        let Json::Str(key) = self.string()? else {
                            return None;
                        };
                        self.eat(b':')?;
                        fields.push((key, self.value()?));
                        if self.eat(b',').is_none() {
                            self.eat(b'}')?;
                            return Some(Json::Obj(fields));
                        }
                    }
                }
                b'[' => {
                    self.at += 1;
                    let mut items = Vec::new();
                    if self.eat(b']').is_some() {
                        return Some(Json::Arr(items));
                    }
                    loop {
                        items.push(self.value()?);
                        if self.eat(b',').is_none() {
                            self.eat(b']')?;
                            return Some(Json::Arr(items));
                        }
                    }
                }
                b'"' => self.string(),
                b't' => self.word("true", Json::Bool(true)),
                b'f' => self.word("false", Json::Bool(false)),
                b'n' => self.word("null", Json::Null),
                _ => {
                    let from = self.at;
                    while self
                        .s
                        .get(self.at)
                        .is_some_and(|c| b"+-0123456789.eE".contains(c))
                    {
                        self.at += 1;
                    }
                    std::str::from_utf8(&self.s[from..self.at])
                        .ok()?
                        .parse()
                        .ok()
                        .map(Json::Num)
                }
            }
        }

        fn word(&mut self, w: &str, v: Json) -> Option<Json> {
            self.s[self.at..].starts_with(w.as_bytes()).then(|| {
                self.at += w.len();
                v
            })
        }

        fn string(&mut self) -> Option<Json> {
            if self.s.get(self.at) != Some(&b'"') {
                return None;
            }
            self.at += 1;
            let mut out = Vec::new();
            loop {
                let c = *self.s.get(self.at)?;
                self.at += 1;
                match c {
                    b'"' => return String::from_utf8(out).ok().map(Json::Str),
                    b'\\' => {
                        let e = *self.s.get(self.at)?;
                        self.at += 1;
                        match e {
                            b'u' => {
                                let hex =
                                    std::str::from_utf8(self.s.get(self.at..self.at + 4)?).ok()?;
                                self.at += 4;
                                let c = char::from_u32(u32::from_str_radix(hex, 16).ok()?)
                                    .unwrap_or('?');
                                let mut buf = [0; 4];
                                out.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
                            }
                            b'n' => out.push(b'\n'),
                            b't' => out.push(b'\t'),
                            b'r' => out.push(b'\r'),
                            b'b' => out.push(8),
                            b'f' => out.push(12),
                            other => out.push(other),
                        }
                    }
                    c => out.push(c),
                }
            }
        }
    }

    /// The sites of an inventory: rva -> (mnemonic, `fonction.source`).
    pub(super) fn parse(text: &str) -> BTreeMap<u32, (String, String)> {
        let mut sites = BTreeMap::new();
        let Some(root) = json(text) else { return sites };
        let Some(Json::Arr(list)) = root.get("sites") else {
            return sites;
        };
        for site in list {
            let rva = site.get("rva").and_then(Json::str).and_then(|v| {
                u32::from_str_radix(v.trim_start_matches("0x").trim_start_matches("0X"), 16).ok()
            });
            let name = site.get("mnemonique").and_then(Json::str);
            let source = site
                .get("fonction")
                .and_then(|f| f.get("source"))
                .and_then(Json::str)
                .unwrap_or("?");
            if let (Some(rva), Some(name)) = (rva, name) {
                sites.insert(rva, (name.to_ascii_lowercase(), source.to_owned()));
            }
        }
        sites
    }

    /// The extension of one of our kinds, as an inventory names it.
    fn extension(kind: super::Kind) -> &'static str {
        use super::scan::Feature;
        match kind.feature() {
            Feature::Sse4a => "SSE4A",
            Feature::Clzero => "CLZERO",
            Feature::Monitorx => "MONITORX",
            Feature::Rdpru => "RDPRU",
            Feature::Rdpid => "RDPID",
            Feature::Clwb => "CLWB",
        }
    }

    /// The mnemonic of one of our kinds, as an inventory names it.
    fn mnemonic(kind: super::Kind) -> &'static str {
        use super::Kind;
        match kind {
            Kind::Insertq | Kind::InsertqReg => "insertq",
            Kind::Extrq | Kind::ExtrqReg => "extrq",
            Kind::Movntss => "movntss",
            Kind::Movntsd => "movntsd",
            Kind::Clzero | Kind::ClzeroLoop | Kind::ClzeroLoop15 => "clzero",
            Kind::Monitorx => "monitorx",
            Kind::Mwaitx => "mwaitx",
            Kind::Rdpru => "rdpru",
            Kind::Rdpid => "rdpid",
            Kind::Clwb => "clwb",
        }
    }

    /// Prints, site by site, what the inventory says and what the scan
    /// does, and the differences with their reason: a site of the inventory
    /// the scan has not (no clean path from a function of `.pdata` reaches
    /// it), a site of the scan the inventory has not. Fails where the two
    /// name another instruction at the same address, and where the scan
    /// would rewrite a site the inventory does not know: neither has a
    /// reason that makes it right.
    pub(super) fn compare(inv: &Inventory, scan: &Scan, image: &Image<'_>) {
        // The inventory lists the instructions its processor lacks; the scan
        // finds every form this module knows (a `clwb` on a processor that
        // has CLWB is outside the inventory's scope, and not rewritten here).
        let in_scope = |kind: super::Kind| {
            inv.absent.is_empty()
                || inv
                    .absent
                    .iter()
                    .any(|a| a.eq_ignore_ascii_case(extension(kind)))
        };
        let mut ours: BTreeMap<u32, (&'static str, String)> = BTreeMap::new();
        let mut out_of_scope: BTreeMap<&'static str, usize> = BTreeMap::new();
        for s in &scan.sites {
            if !in_scope(s.kind) {
                *out_of_scope.entry(s.kind.name()).or_default() += 1;
                continue;
            }
            ours.insert(
                s.rva,
                (mnemonic(s.kind), format!("rewritten ({})", s.kind.name())),
            );
        }
        for s in &scan.skipped {
            if !in_scope(s.kind) {
                *out_of_scope.entry(s.kind.name()).or_default() += 1;
                continue;
            }
            ours.insert(
                s.rva,
                (
                    mnemonic(s.kind),
                    format!("left: {} ({})", s.reason.name(), s.kind.name()),
                ),
            );
        }
        if !out_of_scope.is_empty() {
            println!(
                "eager oracle: outside the inventory's scope (its processor has them, nothing rewritten here): {out_of_scope:?}"
            );
        }
        println!(
            "eager oracle: inventory {} ({} sites) against the scan ({} sites)",
            inv.path.display(),
            inv.sites.len(),
            ours.len()
        );
        let mut differ = Vec::new();
        let mut absent = 0usize;
        for (&rva, (name, source)) in &inv.sites {
            let ours_here = ours.get(&rva);
            let said = match ours_here {
                Some((m, verdict)) => {
                    if !(name.starts_with(m) || m.starts_with(name.as_str())) {
                        differ.push((rva, name.clone(), *m));
                    }
                    verdict.clone()
                }
                None => {
                    absent += 1;
                    let pdata = match image.function_at(rva) {
                        Some(f) => format!("in .pdata function {:#x}..{:#x}", f.begin, f.end),
                        None => "outside every .pdata function".to_owned(),
                    };
                    format!("not found: {pdata}; no clean path from a function start reaches it")
                }
            };
            println!("eager oracle:   {rva:#9x} {name:9} ({source:10}) -> {said}");
        }
        let only_scan: Vec<(u32, &str, &String)> = ours
            .iter()
            .filter(|(rva, _)| !inv.sites.contains_key(rva))
            .map(|(&rva, (m, v))| (rva, *m, v))
            .collect();
        println!(
            "eager oracle: in both {}; only in the inventory {absent}; only in the scan {}; other instruction {}",
            inv.sites.len() - absent,
            only_scan.len(),
            differ.len()
        );
        for (rva, m, verdict) in &only_scan {
            println!("eager oracle:   only in the scan: {m} at {rva:#x}: {verdict}");
        }
        assert!(
            differ.is_empty(),
            "another instruction at the same address: {differ:x?}"
        );
        let rewritten_unknown: Vec<u32> = only_scan
            .iter()
            .filter(|(_, _, v)| v.starts_with("rewritten"))
            .map(|&(rva, ..)| rva)
            .collect();
        assert!(
            rewritten_unknown.is_empty(),
            "rewritten, unknown to the inventory: {rewritten_unknown:x?}"
        );
    }
}

/// What the pass costs at a start on the title's executable, from a scan and
/// from the saved list: the layer's identity, the list (through the key
/// file, or the SHA-256 of the file then the list) or the scan, the block of
/// thunks and the writes (into a copy of each site's bytes here, as
/// `VirtualProtect` would not be timed). Run in release:
/// `cargo test --release -p larp-loader --lib eager_cost -- --ignored --nocapture`.
#[test]
#[ignore = "needs the title's executable (JLVI_NATIF_EXE); a measurement, run in release"]
fn eager_cost_at_a_start_on_the_title_exe() {
    let Some(file) = title_exe() else {
        println!("eager cost: SKIPPED (JLVI_NATIF_EXE not set)");
        return;
    };
    let prepared = crate::prepare(&file).expect("prepared");
    drop(file);
    let dir = std::env::temp_dir().join(format!("jlvi-eager-cost-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let image = Image::new(&prepared.bytes, &prepared.info);
    let t = std::time::Instant::now();
    let _ = prepared.original_sha256();
    println!(
        "eager cost: SHA-256 of the executable alone {:.1} ms",
        t.elapsed().as_secs_f64() * 1e3
    );
    for round in ["scan", "list", "list", "list"] {
        if round == "list" && std::fs::read_dir(&dir).map_or(0, Iterator::count) == 0 {
            break;
        }
        let t0 = std::time::Instant::now();
        let layer = super::layer_identity();
        let t_layer = t0.elapsed();
        let sha_took = std::cell::Cell::new(None);
        let sha256 = || {
            let t = std::time::Instant::now();
            let sha = prepared.original_sha256();
            sha_took.set(Some(t.elapsed()));
            sha
        };
        let (scan, source, _) = sites(
            &prepared.bytes,
            &prepared.info,
            prepared.original_hash.as_bytes(),
            sha256,
            &layer,
            Some(&dir),
        );
        let t_sites = t0.elapsed();
        let chosen = choose(&scan, Missing::host(), Switches::ALL);
        // The forms of the sites, as the pass reads them again at load
        // (here from the file's bytes, at their offsets: no image is mapped).
        let mut formed = 0usize;
        let mut forms = Vec::new();
        for s in &chosen.sites {
            if let Some((code, at)) = image.code_around(s.rva, native::BEFORE)
                && let Ok((form, len)) = rewrite::thunk_for(code, at, u64::from(s.rva))
                && code.get(at..at + len) == Some(&s.bytes[..])
            {
                formed += 1;
                forms.push(form);
            }
        }
        let thunks = rewrite::thunks_of(&forms);
        let total = t0.elapsed();
        let sha = sha_took.get().map_or("not computed".to_owned(), |d| {
            format!("{:.1} ms", d.as_secs_f64() * 1e3)
        });
        println!(
            "eager cost ({round}, source {source:?}): total {:.1} ms = layer {:.1} + sites {:.1} (SHA-256 in it: {sha}) + forms {:.1}; {} formed, {} block thunks",
            total.as_secs_f64() * 1e3,
            t_layer.as_secs_f64() * 1e3,
            (t_sites - t_layer).as_secs_f64() * 1e3,
            (total - t_sites).as_secs_f64() * 1e3,
            formed,
            thunks.len(),
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The title's executable loaded by the layer's whole chain of load, in a
/// process of its own, and what its sites hold after it.
/// (JLVI 0.6: the native work merged, natif-compteur to natif-fonctions.)
mod chain {
    use super::{Kind, Missing, inventory, scan};

    /// Set in the child: the inventory's sites to read, `rva:hex,...`.
    const CHILD: &str = "JLVI_EAGER_CHAIN_CHILD";

    /// A site of the inventory: its offset and its bytes in the executable.
    pub(super) fn inventory_sites() -> Option<Vec<(u32, Vec<u8>)>> {
        let inv = inventory::read()?;
        let text = std::fs::read_to_string(&inv.path).ok()?;
        let root = inventory::json(&text)?;
        let inventory::Json::Arr(sites) = root.get("sites")? else {
            return None;
        };
        let unhex = |s: &str| -> Option<Vec<u8>> {
            s.split_whitespace()
                .map(|b| u8::from_str_radix(b, 16).ok())
                .collect()
        };
        sites
            .iter()
            .map(|s| {
                let rva = s.get("rva")?.str()?;
                let rva = u32::from_str_radix(rva.trim_start_matches("0x"), 16).ok()?;
                Some((rva, unhex(s.get("octets")?.str()?)?))
            })
            .collect()
    }

    /// What the child read at each site after the load, and the `native:`
    /// line's counts.
    pub(super) struct Loaded {
        pub(super) sites: Vec<(u32, Vec<u8>, Vec<u8>)>,
        pub(super) at_load: u64,
    }

    /// Runs the child test `name` with `LARP_NATIVE_EAGER` set to `eager`
    /// (None: unset, the default), its cache in a folder of the test's;
    /// None when the executable or the inventory is not at hand.
    pub(super) fn load_in_a_child(name: &str, eager: Option<&str>) -> Option<Loaded> {
        let exe = std::env::var_os("JLVI_NATIF_EXE")?;
        let sites = inventory_sites()?;
        let list: Vec<String> = sites
            .iter()
            .map(|(rva, bytes)| format!("{rva:x}:{}", bytes.len()))
            .collect();
        let dir = std::env::temp_dir().join(format!(
            "jlvi-eager-chain-{}-{}",
            std::process::id(),
            eager.unwrap_or("on")
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", name, "--nocapture", "--test-threads=1"])
            .env(CHILD, list.join(","))
            .env("JLVI_NATIF_EXE", exe)
            .env("LARP_CACHE_DIR", dir.join("cache"))
            .env("JLVI_EAGER_CHAIN_DIR", dir.join("image"));
        match eager {
            Some(v) => command.env("LARP_NATIVE_EAGER", v),
            None => command.env_remove("LARP_NATIVE_EAGER"),
        };
        let out = command.output().expect("the child runs");
        let _ = std::fs::remove_dir_all(&dir);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "child: {:?}\n{stdout}\n{stderr}", out.status);
        let unhex = |s: &str| -> Vec<u8> {
            (0..s.len())
                .step_by(2)
                .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
                .collect()
        };
        let mut loaded = Loaded {
            sites: Vec::new(),
            at_load: u64::MAX,
        };
        for line in stdout.lines() {
            let Some((_, said)) = line.split_once("eager-chain: ") else {
                continue;
            };
            let words: Vec<&str> = said.split(' ').collect();
            match words.as_slice() {
                ["site", rva, now] => {
                    let rva = u32::from_str_radix(rva, 16).unwrap();
                    let was = sites.iter().find(|(r, _)| *r == rva).unwrap().1.clone();
                    loaded.sites.push((rva, was, unhex(now)));
                }
                ["patched_at_load", n] => loaded.at_load = n.parse().unwrap(),
                _ => {}
            }
        }
        assert_eq!(loaded.sites.len(), sites.len(), "{stdout}\n{stderr}");
        Some(loaded)
    }

    /// The child: the executable loaded as the layer loads it, then each
    /// site's bytes and the count of sites patched at load printed. Returns
    /// false when not the child.
    pub(super) fn child() -> bool {
        let Some(list) = std::env::var_os(CHILD) else {
            return false;
        };
        let file = std::fs::read(title_exe_path()).expect("the title's executable");
        let prepared = crate::prepare(&file).expect("prepared");
        drop(file);
        let dir = std::path::PathBuf::from(std::env::var_os("JLVI_EAGER_CHAIN_DIR").unwrap());
        let loaded = crate::load(&prepared, &dir).expect("loaded as the layer loads it");
        let base = loaded.base();
        for entry in list.to_string_lossy().split(',') {
            let (rva, len) = entry.split_once(':').unwrap();
            let (rva, len) = (
                usize::from_str_radix(rva, 16).unwrap(),
                len.parse::<usize>().unwrap(),
            );
            // SAFETY: the mapped image's code, `len` bytes of an instruction.
            let now = unsafe { std::slice::from_raw_parts((base + rva) as *const u8, len) };
            let hex: String = now.iter().map(|b| format!("{b:02x}")).collect();
            println!("eager-chain: site {rva:x} {hex}");
        }
        let (at_load, _) = crate::native_stats::patched_counts();
        println!("eager-chain: patched_at_load {at_load}");
        true
    }

    fn title_exe_path() -> std::path::PathBuf {
        std::path::PathBuf::from(std::env::var_os("JLVI_NATIF_EXE").unwrap())
    }

    /// Whether `bytes` start with one of the console's instructions this
    /// module knows.
    pub(super) fn amd(bytes: &[u8]) -> Option<Kind> {
        let ins = iced_x86::Decoder::with_ip(64, bytes, 0, iced_x86::DecoderOptions::NONE).decode();
        Kind::of(&ins)
    }

    /// Whether this host lacks what the title's sites need.
    pub(super) fn host_lacks_them() -> bool {
        let m = Missing::host();
        m.lacks(scan::Feature::Sse4a) && m.lacks(scan::Feature::Clzero) && m.lacks(scan::Feature::Monitorx)
    }

}

/// (JLVI 0.6.) The title's executable (`JLVI_NATIF_EXE`, read only) loaded by
/// the layer's whole chain of load (`crate::prepare`, `crate::load`: its copy
/// written to a folder of the test's and mapped by Windows, TLS redirected,
/// the `clzero` pass, the pass at load with its list in a cache folder of the
/// test's), in a process of its own on this host: none of the inventory's
/// sites (`JLVI_NATIF_INVENTAIRE`) still holds its AMD bytes or decodes as a
/// console instruction; the two `insertq` that cross 16 bytes
/// (`0x43D440E`, `0x43D491B`) are calls; the `native:` line counts every
/// one of them as patched at load.
#[test]
fn eager_the_title_loaded_by_the_layer_keeps_no_amd_site() {
    if chain::child() {
        return;
    }
    if !chain::host_lacks_them() {
        println!("eager chain: SKIPPED (this processor runs the title's console instructions) [skipped=1]");
        return;
    }
    let Some(loaded) = chain::load_in_a_child(
        "console_insn::eager::tests::eager_the_title_loaded_by_the_layer_keeps_no_amd_site",
        None,
    ) else {
        println!("eager chain: SKIPPED (JLVI_NATIF_EXE or JLVI_NATIF_INVENTAIRE missing) [skipped=1]");
        return;
    };
    let mut left = Vec::new();
    for (rva, was, now) in &loaded.sites {
        let still = now == was || chain::amd(now).is_some();
        println!(
            "eager chain: {rva:#9x} {} -> {}{}",
            was.iter().map(|b| format!("{b:02x}")).collect::<String>(),
            now.iter().map(|b| format!("{b:02x}")).collect::<String>(),
            if still { "  STILL AMD" } else { "" }
        );
        if still {
            left.push(*rva);
        }
    }
    assert!(left.is_empty(), "sites left with their AMD bytes: {left:x?}");
    for rva in [0x43D_440E, 0x43D_491B] {
        let (_, _, now) = loaded.sites.iter().find(|(r, ..)| *r == rva).expect("in the inventory");
        assert_eq!(now[0], 0xE8, "{rva:#x}: a call to the insertq thunk");
    }
    assert_eq!(loaded.sites.len(), 33, "the inventory of 12/12");
    assert_eq!(loaded.at_load, 33, "the native: line's patched_at_load");
    println!(
        "eager chain: {} sites of the inventory, none left with its AMD bytes; patched_at_load={}",
        loaded.sites.len(),
        loaded.at_load
    );
}

/// (JLVI 0.6.) The same chain with `LARP_NATIVE_EAGER=0`: only the `clzero`
/// pass rewrites at load (the six 12-byte loops of `0x4E8AA10`); every other
/// site of the inventory keeps its AMD bytes, for its first execution.
#[test]
fn eager_off_leaves_the_title_sites_to_their_first_execution() {
    if chain::child() {
        return;
    }
    if !chain::host_lacks_them() {
        println!("eager chain off: SKIPPED (this processor runs the title's console instructions) [skipped=1]");
        return;
    }
    let Some(loaded) = chain::load_in_a_child(
        "console_insn::eager::tests::eager_off_leaves_the_title_sites_to_their_first_execution",
        Some("0"),
    ) else {
        println!("eager chain off: SKIPPED (JLVI_NATIF_EXE or JLVI_NATIF_INVENTAIRE missing) [skipped=1]");
        return;
    };
    let loops12 = [0x4E8_AA70, 0x4E8_AA90, 0x4E8_AAB0, 0x4E8_AAD0, 0x4E8_AAF0, 0x4E8_AB2D];
    for (rva, was, now) in &loaded.sites {
        if loops12.contains(rva) {
            assert_eq!(now[0], 0xE8, "{rva:#x}: the clzero pass's call");
        } else {
            assert_eq!(now, was, "{rva:#x}: left to its first execution");
        }
    }
    assert_eq!(loaded.at_load, 6, "the native: line's patched_at_load");
}

/// (JLVI 0.6.) Once the pass at load succeeded, a site that still faults is
/// only emulated, never rewritten while the title runs; with the pass off
/// (`LARP_NATIVE_EAGER=0`), or with `LARP_PATCH_AT_RUNTIME=1`, it is
/// rewritten at its first fault as before. In a process of its own each
/// (the switch is the process's): the hand-made title loaded by
/// `crate::load` (the pass at load, its list in a folder of the test's),
/// the layer's handler installed, and function C run, whose `insertq` lies
/// in its prologue (left to its first execution by the pass).
#[cfg(all(windows, target_arch = "x86_64"))]
#[test]
fn eager_a_site_that_faults_after_the_pass_is_only_emulated() {
    const CHILD: &str = "JLVI_EAGER_RUNTIME_CHILD";
    const NAME: &str =
        "console_insn::eager::tests::eager_a_site_that_faults_after_the_pass_is_only_emulated";
    if let Some(dir) = std::env::var_os(CHILD) {
        use std::arch::x86_64::__m128i;
        use windows_sys::Win32::System::Diagnostics::Debug::{
            AddVectoredExceptionHandler, RemoveVectoredExceptionHandler,
        };
        let dir = std::path::PathBuf::from(dir);
        let (file, _) = title_image();
        let prepared = crate::prepare(&file).expect("prepared");
        crate::console_insn::configure();
        // SAFETY: the layer's handler, as `crate::crash::report_crashes` installs it.
        let handler = unsafe { AddVectoredExceptionHandler(1, Some(crate::crash::handler)) };
        assert!(!handler.is_null());
        let loaded = crate::load(&prepared, &dir).expect("loaded as the layer loads it");
        let c = loaded.base() + 0x1060;
        let (d0, s1) = (0x0123_4567_89AB_CDEFu64, 0xFEDC_BA98_7654_3210u64);
        // SAFETY: plain data.
        let mut x0: __m128i = unsafe { std::mem::transmute([d0, 0x5555u64]) };
        // SAFETY: plain data.
        let x1: __m128i = unsafe { std::mem::transmute([s1, 0x7777u64]) };
        // SAFETY: function C of the mapped title: `insertq xmm0, xmm1, 8, 0;
        // ret`, its `insertq` emulated (or rewritten) by the handler.
        unsafe {
            std::arch::asm!("call {f}", f = in(reg) c, inout("xmm0") x0, in("xmm1") x1);
        }
        // SAFETY: plain data.
        let got: [u64; 2] = unsafe { std::mem::transmute(x0) };
        // SAFETY: the mapped image's code, the 6 bytes of the site.
        let now = unsafe { std::slice::from_raw_parts(c as *const u8, 6) };
        let hex: String = now.iter().map(|b| format!("{b:02x}")).collect();
        println!(
            "eager-runtime: runtime_patch={} site={hex} right={}",
            if crate::console_insn::patch_at_runtime() { "on" } else { "off" },
            got == [super::super::insertq(d0, s1, 8, 0), 0]
        );
        // SAFETY: the handler this child added.
        unsafe { RemoveVectoredExceptionHandler(handler) };
        return;
    }
    if !Missing::host().lacks(scan::Feature::Sse4a) {
        println!("eager runtime: SKIPPED (this processor runs insertq) [skipped=1]");
        return;
    }
    let run = |label: &str, env: &[(&str, &str)]| -> (String, String, String) {
        let dir = std::env::temp_dir().join(format!("jlvi-eager-runtime-{}-{label}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut command = std::process::Command::new(std::env::current_exe().unwrap());
        command
            .args(["--exact", NAME, "--nocapture", "--test-threads=1"])
            .env(CHILD, dir.join("image"))
            .env("LARP_CACHE_DIR", dir.join("cache"))
            .env_remove("LARP_NATIVE_EAGER")
            .env_remove("LARP_PATCH_AT_RUNTIME")
            .env_remove("LARP_PATCH_INSERTQ");
        for (k, v) in env {
            command.env(k, v);
        }
        let out = command.output().expect("the child runs");
        let _ = std::fs::remove_dir_all(&dir);
        let stdout = String::from_utf8_lossy(&out.stdout);
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{label}: {:?}\n{stdout}\n{stderr}", out.status);
        let said = stdout
            .lines()
            .find_map(|l| l.split_once("eager-runtime: ").map(|(_, s)| s.to_owned()))
            .unwrap_or_else(|| panic!("{label}: no result\n{stdout}\n{stderr}"));
        let field = |k: &str| {
            said.split(' ')
                .find_map(|kv| kv.strip_prefix(k)?.strip_prefix('='))
                .unwrap_or_else(|| panic!("{label}: no {k} in {said}"))
                .to_owned()
        };
        println!("eager runtime ({label}): {said}");
        (field("runtime_patch"), field("site"), field("right"))
    };
    let insertq: String = INSERTQ.iter().map(|b| format!("{b:02x}")).collect();
    // The pass at load succeeded: emulated, its bytes left as they are.
    let (runtime, site, right) = run("default", &[]);
    assert_eq!((runtime.as_str(), right.as_str()), ("off", "true"));
    assert_eq!(site, insertq, "not rewritten while the title runs");
    // The pass off: rewritten at its first fault, as before.
    let (runtime, site, right) = run("eager-off", &[("LARP_NATIVE_EAGER", "0")]);
    assert_eq!((runtime.as_str(), right.as_str()), ("on", "true"));
    assert!(site.starts_with("e8"), "a call at its first fault: {site}");
    // Asked for: rewritten at its first fault after the pass too.
    let (runtime, site, right) = run("at-runtime", &[("LARP_PATCH_AT_RUNTIME", "1")]);
    assert_eq!((runtime.as_str(), right.as_str()), ("on", "true"));
    assert!(site.starts_with("e8"), "a call at its first fault: {site}");
}
