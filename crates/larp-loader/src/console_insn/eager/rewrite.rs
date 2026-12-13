//! What a site becomes, the block of thunks of this module, and the writing
//! of the new bytes over the old ones, each site's checked first.
//!
//! * The four forms the title holds take the native form of
//!   [`crate::console_insn::native`] (natif-instructions), the one
//!   implementation of their thunks, which the handler of the first fault
//!   uses too: `insertq xmm, xmm, imm8, imm8` becomes a `call rel32` to
//!   `insertq_thunk`'s SSE2 thunk then NOPs to the instruction's end;
//!   `monitorx` and `mwaitx` (their plain 3-byte encodings) become, in place,
//!   what `wait_patch` writes where they fault (`nop dword [rax]`, `pause;
//!   nop`); the 15-byte `clzero` loop (`mov rax, cur; add cur, 40h; clzero;
//!   cmp cur, end; jb` to the `mov`) becomes, from its `clzero` to its `jb`'s
//!   end, a `call` to a thunk that runs the loop to its end, the `mov` and the
//!   `add` kept. [`native::rewrite_in`] writes them, each thunk placed with
//!   its unwind data within reach of its site.
//! * `extrq xmm, imm8, imm8` (6 or 7 bytes; none in the title) becomes a
//!   `call rel32` to a thunk of SSE2 code of this module's block, which
//!   touches neither the stack nor the flags: a leaf, which needs no unwind
//!   data.
//! * `clwb` (on a host without it) becomes NOPs of its length: a write-back
//!   hint, which the handler of the first execution jumps over.
//!
//! Every other form has no native form here: [`thunk_for`] says why.
//! (JLVI: natif-chargement's own 15-byte loop thunk and its `insertq` block
//! slots were dropped when it was merged with natif-instructions, whose
//! [`native::thunk_for`] and [`native::rewrite_in`] it now uses.)

use iced_x86::{Code, Decoder, DecoderOptions};

use super::scan::{Kind, Reason, Site};
use crate::console_insn::insertq_thunk;
use crate::console_insn::native::{self, Native};

/// The length of a `call rel32`.
const CALL: usize = 5;
/// Bytes a thunk of `extrq` takes in the block.
const EXTRQ_SLOT: usize = 32;

/// A thunk of this module's block: the instruction it does, with its
/// operands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Thunk {
    Extrq { dst: u8, len: u8, index: u8 },
}

/// What a site becomes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Rewrite {
    /// natif-instructions' native form ([`native::thunk_for`]): `insertq`,
    /// `monitorx`, `mwaitx` and the 15-byte `clzero` loop.
    Native(Native),
    /// A `call` to this thunk of the block, then NOPs to the instruction's end.
    Call(Thunk),
    /// These bytes, as many as the instruction's.
    InPlace(Vec<u8>),
}

impl Rewrite {
    /// The form of the site it rewrites.
    pub(crate) fn kind(&self) -> Kind {
        match self {
            Rewrite::Native(n) => match n.kind {
                native::Kind::Insertq => Kind::Insertq,
                native::Kind::Monitorx => Kind::Monitorx,
                native::Kind::Mwaitx => Kind::Mwaitx,
                native::Kind::ClzeroLoop15 { .. } => Kind::ClzeroLoop15,
            },
            Rewrite::Call(Thunk::Extrq { .. }) => Kind::Extrq,
            Rewrite::InPlace(_) => Kind::Clwb,
        }
    }
}

/// The native form of the instruction at `code[at]`, decoded at `ip`, and how
/// many bytes from `at` it rewrites; or why it has none. `code` is the code
/// around it: up to [`native::BEFORE`] bytes before `at` are read (the head
/// of the 15-byte loop), and what follows it (the loop's `cmp` and `jb`).
/// The four forms the title holds are [`native::thunk_for`]'s; a native
/// form's [`Native::inner`] must then be checked against the jump targets.
pub(crate) fn thunk_for(code: &[u8], at: usize, ip: u64) -> Result<(Rewrite, usize), Reason> {
    let after = code.get(at..).ok_or(Reason::Bytes)?;
    let ins = Decoder::with_ip(64, after, ip, DecoderOptions::NONE).decode();
    if ins.is_invalid() {
        return Err(Reason::Bytes);
    }
    let n = ins.len();
    let kind = Kind::of(&ins).ok_or(Reason::Bytes)?;
    let xmm = |i: u32| {
        let r = ins.op_register(i);
        (r.is_xmm() && r.number() < 16).then(|| r.number() as u8)
    };
    match ins.code() {
        Code::Clzeroq | Code::Insertq_xmm_xmm_imm8_imm8 | Code::Monitorxq | Code::Mwaitx => {
            if let Some(native) = native::thunk_for(code, at, ip) {
                let len = native.len();
                return Ok((Rewrite::Native(native), len));
            }
            // Why natif-instructions has no form for it.
            match ins.code() {
                Code::Insertq_xmm_xmm_imm8_imm8 => {
                    let (dst, src) = xmm(0).zip(xmm(1)).ok_or(Reason::Encoding)?;
                    match insertq_thunk::layout(
                        dst.into(),
                        src.into(),
                        ins.immediate8(),
                        ins.immediate8_2nd(),
                    ) {
                        None => Err(Reason::Field),
                        Some(_) => Err(Reason::Encoding),
                    }
                }
                // A `clzero` in no 15-byte loop (the 12-byte one is the
                // `clzero` pass's): shorter than a call, no native form.
                Code::Clzeroq => Err(Reason::TooShort),
                // A prefixed wait.
                _ => Err(Reason::Encoding),
            }
        }
        // The other encodings of the waits and of `clzero` (an address-size
        // prefix): no native form takes them.
        Code::Monitorxw | Code::Monitorxd => Err(Reason::Encoding),
        Code::Extrq_xmm_imm8_imm8 => {
            let dst = xmm(0).ok_or(Reason::Encoding)?;
            Ok((
                Rewrite::Call(Thunk::Extrq {
                    dst,
                    len: ins.immediate8(),
                    index: ins.immediate8_2nd(),
                }),
                n,
            ))
        }
        _ if kind == Kind::Clwb => Ok((Rewrite::InPlace(nops(n)), n)),
        _ if n < CALL => Err(Reason::TooShort),
        _ => Err(Reason::NoThunk),
    }
}

/// NOPs filling `n` bytes, the longest first.
pub(crate) fn nops(n: usize) -> Vec<u8> {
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
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        let k = (n - out.len()).min(NOPS.len());
        out.extend_from_slice(NOPS[k - 1]);
    }
    out
}

/// The thunk of `extrq xmm<dst>, len, index`: called in place of it, it
/// leaves `dst` as [`super::super::extrq`] and the emulator do (the field
/// moved down to bit 0, the high quadword zeroed) and every other register,
/// the flags and the stack as they were:
/// `psrlq xmm, index; psllq xmm, 64 - len; psrlq xmm, 64 - len; movq xmm, xmm; ret`.
pub(crate) fn extrq_code(dst: u8, len: u8, index: u8) -> Vec<u8> {
    let len = match len & 63 {
        0 => 64u8,
        n => n,
    };
    let index = index & 63;
    let rex = (dst >> 3) & 1;
    let mut code = Vec::with_capacity(EXTRQ_SLOT);
    // 66 [REX.B] 0F 73 /ext ib
    let shift = |code: &mut Vec<u8>, ext: u8, by: u8| {
        code.push(0x66);
        if rex != 0 {
            code.push(0x41);
        }
        code.extend_from_slice(&[0x0F, 0x73, 0xC0 | ext << 3 | (dst & 7), by]);
    };
    shift(&mut code, 2, index);
    shift(&mut code, 6, 64 - len);
    shift(&mut code, 2, 64 - len);
    // F3 [REX.RB] 0F 7E /r: movq xmm, xmm
    code.push(0xF3);
    if rex != 0 {
        code.push(0x45);
    }
    code.extend_from_slice(&[0x0F, 0x7E, 0xC0 | (dst & 7) << 3 | (dst & 7)]);
    code.push(0xC3);
    code
}

/// The block of this module's thunks: their bytes and where each is. They
/// are leaves (no unwind data).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Block {
    pub(crate) bytes: Vec<u8>,
    pub(crate) thunks: Vec<(Thunk, usize)>,
}

impl Block {
    /// One thunk of each of `thunks` (sorted, unique).
    pub(crate) fn new(thunks: &[Thunk]) -> Block {
        let mut bytes = Vec::new();
        let mut placed = Vec::with_capacity(thunks.len());
        for &thunk in thunks {
            bytes.resize(bytes.len().next_multiple_of(16), 0xCC);
            let at = bytes.len();
            match thunk {
                Thunk::Extrq { dst, len, index } => {
                    bytes.extend_from_slice(&extrq_code(dst, len, index));
                    bytes.resize(at + EXTRQ_SLOT, 0xCC);
                }
            }
            placed.push((thunk, at));
        }
        Block {
            bytes,
            thunks: placed,
        }
    }

    pub(crate) fn offset_of(&self, thunk: Thunk) -> Option<usize> {
        self.thunks
            .binary_search_by_key(&thunk, |&(t, _)| t)
            .ok()
            .map(|i| self.thunks[i].1)
    }
}

/// The distinct thunks of the block the forms call, sorted.
pub(crate) fn thunks_of<'f>(forms: impl IntoIterator<Item = &'f Rewrite>) -> Vec<Thunk> {
    let mut thunks: Vec<Thunk> = forms
        .into_iter()
        .filter_map(|f| match f {
            Rewrite::Call(t) => Some(*t),
            _ => None,
        })
        .collect();
    thunks.sort_unstable();
    thunks.dedup();
    thunks
}

/// What is written at a site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Write {
    /// natif-instructions' rewrite ([`native::rewrite_in`]): its thunk placed
    /// as it is written.
    Native { rva: u32, native: Native },
    /// These bytes over those.
    Bytes {
        rva: u32,
        kind: Kind,
        old: Vec<u8>,
        new: Vec<u8>,
    },
}

impl Write {
    pub(crate) fn rva(&self) -> u32 {
        match self {
            Write::Native { rva, .. } | Write::Bytes { rva, .. } => *rva,
        }
    }

    /// The bytes it covers.
    pub(crate) fn len(&self) -> usize {
        match self {
            Write::Native { native, .. } => native.len(),
            Write::Bytes { old, .. } => old.len(),
        }
    }

    pub(crate) fn kind(&self) -> Kind {
        match self {
            Write::Native { native, .. } => Rewrite::Native(native.clone()).kind(),
            Write::Bytes { kind, .. } => *kind,
        }
    }
}

/// The write of `site`, whose form in the image mapped at `base` is `form`,
/// the block's thunks at `block_base`.
pub(crate) fn write_for(
    site: &Site,
    form: Rewrite,
    base: u64,
    block: &Block,
    block_base: u64,
) -> Result<Write, Reason> {
    let new = match form {
        Rewrite::Native(native) => {
            return Ok(Write::Native {
                rva: site.rva,
                native,
            });
        }
        Rewrite::InPlace(new) => new,
        Rewrite::Call(thunk) => {
            let offset = block.offset_of(thunk).ok_or(Reason::NoThunk)?;
            if block_base == 0 {
                return Err(Reason::Reach);
            }
            let target = block_base + offset as u64;
            let next = base + u64::from(site.rva) + CALL as u64;
            let rel = i32::try_from(target as i64 - next as i64).map_err(|_| Reason::Reach)?;
            let mut new = vec![0xE8];
            new.extend_from_slice(&rel.to_le_bytes());
            new.extend_from_slice(&nops(site.bytes.len() - CALL));
            new
        }
    };
    debug_assert_eq!(new.len(), site.bytes.len());
    Ok(Write::Bytes {
        rva: site.rva,
        kind: site.kind,
        old: site.bytes.clone(),
        new,
    })
}

/// What writing gave.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Applied {
    pub(crate) patched: Vec<(u32, Kind)>,
    /// Sites whose bytes were not the old ones (already rewritten, or
    /// another code): left as they are.
    pub(crate) refused: Vec<(u32, Kind)>,
    /// Sites whose thunk could not be placed within reach: left as they are.
    pub(crate) unreached: Vec<(u32, Kind)>,
}

/// Writes each of `writes` whose old bytes are in `code` (the image's bytes
/// from offset `code_rva` on, mapped at `base`), once: a site whose bytes are
/// not the old ones (another write's, or ones never found) is refused.
///
/// # Safety
/// `code` is writable code that runs at `base + code_rva`, which no thread
/// runs while it is rewritten (a native write places its thunk:
/// [`native::rewrite_in`]).
#[cfg(windows)]
pub(crate) unsafe fn apply(
    code: &mut [u8],
    code_rva: u32,
    writes: &[Write],
    applied: &mut Applied,
) {
    for w in writes {
        let Some(from) = w.rva().checked_sub(code_rva).map(|o| o as usize) else {
            continue;
        };
        if code.get(from..from + w.len()).is_none() {
            continue;
        }
        let site = (w.rva(), w.kind());
        match w {
            Write::Native { native, .. } => {
                // SAFETY: forwarded from the caller: `code[from]` runs at `native.at`.
                match unsafe { native::rewrite_in(code, from, native) } {
                    Ok(()) => applied.patched.push(site),
                    Err(native::NOT_THE_INSTRUCTION) => applied.refused.push(site),
                    Err(_) => applied.unreached.push(site),
                }
            }
            Write::Bytes { old, new, .. } => {
                let here = &mut code[from..from + old.len()];
                if *here == **old {
                    here.copy_from_slice(new);
                    applied.patched.push(site);
                } else {
                    applied.refused.push(site);
                }
            }
        }
    }
}
