//! The instructions of the console's processor in a title image, found in
//! its file bytes by following its code from the starts of the functions it
//! declares.
//!
//! The seeds are the image's own word on where code starts: the
//! RUNTIME_FUNCTION entries of its exception directory (`.pdata`, every
//! function that is not a leaf, and each fragment of one), its entry point,
//! its exports and its TLS callbacks; then, once all the code those reach
//! is decoded, the absolute pointers its relocations name that point at
//! code shaped as a function's start (16-byte aligned, after an `int3` or a
//! `ret`): the leaf functions the title calls only through a pointer (a
//! table of methods), which neither `.pdata` nor a direct call names. From
//! each, instructions are decoded
//! one after the other and branches followed: a conditional branch's target
//! and the instruction after it, an unconditional jump's target, a call's
//! target (a leaf function, which `.pdata` does not list, is found this way)
//! and the instruction after it. A run of instructions ends at a return, a
//! jump, an indirect jump (its targets are not guessed: what lies behind it
//! is reached only from elsewhere), an `int3` or a `ud2`. Nothing else is
//! decoded: bytes no path reaches, data between functions among them, are
//! never read as instructions.
//!
//! What is found is trusted only where nothing contradicts it:
//!
//! * two instructions decoded over the same bytes (one path jumps into the
//!   middle of what another decoded), or a known jump target (a function's
//!   start, a branch's target) inside an instruction: every instruction
//!   involved is ambiguous;
//! * a run that ends in bytes that are no instruction, or that leaves the
//!   code sections, read something that is not code somewhere after its
//!   last call (a call to a function that does not return is followed by
//!   whatever the compiler put there): what it decoded after that call is
//!   uncertain, and is neither kept nor followed. The same bytes reached by
//!   a clean path are kept.
//!
//! A site found is then rewritable only if [`super::rewrite::thunk_for`]
//! has a native form for it, outside its function's prologue (the unwind
//! data describes the prologue instruction by instruction), and if no jump
//! target lies in the bytes that form rewrites past the instruction's start
//! (natif-instructions' [`Native::inner`](crate::console_insn::native::Native):
//! the `cmp` and the `jb` of the 15-byte loop).
//!
//! Everything here reads bytes and nothing else, so it is tested on any
//! host, against hand-made images and against the title's own file.

use iced_x86::{Code, Decoder, DecoderOptions, FlowControl, Instruction, OpKind};
use larp_pe::ImageInfo;
use larp_pe::layout::{self, dir};

use super::rewrite::{self, Rewrite};
use crate::console_insn::native;

/// The scan's rules: part of the identity of a saved list (`super::list`),
/// so that a list made by other rules is made again. Bump on any change of
/// what is found or kept. (3: the native forms are natif-instructions'.)
pub(crate) const SCAN_VERSION: u32 = 3;

/// The longest x86-64 instruction.
const MAX_INSN: usize = 15;
/// `IMAGE_SCN_MEM_EXECUTE`.
const EXECUTE: u32 = 0x2000_0000;

/// The instructions of the console's processor this module knows, by form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Kind {
    /// `insertq xmm, xmm, imm8, imm8`.
    Insertq,
    /// `insertq xmm, xmm`.
    InsertqReg,
    /// `extrq xmm, imm8, imm8`.
    Extrq,
    /// `extrq xmm, xmm`.
    ExtrqReg,
    /// `movntss m32, xmm` and `movntsd m64, xmm` (SSE4a's non-temporal
    /// scalar stores; the native form is `natif-instructions`').
    Movntss,
    Movntsd,
    /// A `clzero` on its own.
    Clzero,
    /// The `clzero` of the title's zeroing loop, which the loader's `clzero`
    /// pass rewrites at load (`super::super::patch_clzero_loops`).
    ClzeroLoop,
    /// The `clzero` of the title's other zeroing loop, 15 bytes: `mov rax,
    /// cur; add cur, 40h; clzero; cmp cur, end; jb` back to the `mov`
    /// (`crate::console_insn::native::loop15`): rewritten here from its
    /// `clzero` to its `jb`'s end.
    ClzeroLoop15,
    Monitorx,
    Mwaitx,
    Rdpru,
    Rdpid,
    Clwb,
}

impl Kind {
    pub(crate) const ALL: [Kind; 14] = [
        Kind::Insertq,
        Kind::InsertqReg,
        Kind::Extrq,
        Kind::ExtrqReg,
        Kind::Movntss,
        Kind::Movntsd,
        Kind::Clzero,
        Kind::ClzeroLoop,
        Kind::ClzeroLoop15,
        Kind::Monitorx,
        Kind::Mwaitx,
        Kind::Rdpru,
        Kind::Rdpid,
        Kind::Clwb,
    ];

    /// The name in the log and in a saved list.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Kind::Insertq => "insertq",
            Kind::InsertqReg => "insertq_reg",
            Kind::Extrq => "extrq",
            Kind::ExtrqReg => "extrq_reg",
            Kind::Movntss => "movntss",
            Kind::Movntsd => "movntsd",
            Kind::Clzero => "clzero",
            Kind::ClzeroLoop => "clzero_loop",
            Kind::ClzeroLoop15 => "clzero_loop15",
            Kind::Monitorx => "monitorx",
            Kind::Mwaitx => "mwaitx",
            Kind::Rdpru => "rdpru",
            Kind::Rdpid => "rdpid",
            Kind::Clwb => "clwb",
        }
    }

    pub(crate) fn from_name(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|k| k.name() == name)
    }

    /// The processor feature it needs.
    pub(crate) fn feature(self) -> Feature {
        match self {
            Kind::Insertq
            | Kind::InsertqReg
            | Kind::Extrq
            | Kind::ExtrqReg
            | Kind::Movntss
            | Kind::Movntsd => Feature::Sse4a,
            Kind::Clzero | Kind::ClzeroLoop | Kind::ClzeroLoop15 => Feature::Clzero,
            Kind::Monitorx | Kind::Mwaitx => Feature::Monitorx,
            Kind::Rdpru => Feature::Rdpru,
            Kind::Rdpid => Feature::Rdpid,
            Kind::Clwb => Feature::Clwb,
        }
    }

    /// The form of a decoded instruction, if it is one of these.
    pub(crate) fn of(ins: &Instruction) -> Option<Kind> {
        Some(match ins.code() {
            Code::Insertq_xmm_xmm_imm8_imm8 => Kind::Insertq,
            Code::Insertq_xmm_xmm => Kind::InsertqReg,
            Code::Extrq_xmm_imm8_imm8 => Kind::Extrq,
            Code::Extrq_xmm_xmm => Kind::ExtrqReg,
            Code::Movntss_m32_xmm => Kind::Movntss,
            Code::Movntsd_m64_xmm => Kind::Movntsd,
            Code::Clzerow | Code::Clzerod | Code::Clzeroq => Kind::Clzero,
            Code::Monitorxw | Code::Monitorxd | Code::Monitorxq => Kind::Monitorx,
            Code::Mwaitx => Kind::Mwaitx,
            Code::Rdpru => Kind::Rdpru,
            Code::Rdpid_r32 | Code::Rdpid_r64 => Kind::Rdpid,
            Code::Clwb_m8 if ins.op0_kind() == OpKind::Memory => Kind::Clwb,
            _ => return None,
        })
    }
}

/// A processor feature the console has and a host may lack.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Feature {
    Sse4a,
    Clzero,
    Monitorx,
    Rdpru,
    Rdpid,
    Clwb,
}

/// The features a host lacks, one bit each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Missing(u8);

impl Missing {
    #[cfg(test)]
    pub(crate) const ALL: Missing = Missing(0x3f);
    pub(crate) const NONE: Missing = Missing(0);

    fn bit(feature: Feature) -> u8 {
        1 << feature as u8
    }

    pub(crate) fn with(self, feature: Feature) -> Missing {
        Missing(self.0 | Missing::bit(feature))
    }

    pub(crate) fn lacks(self, feature: Feature) -> bool {
        self.0 & Missing::bit(feature) != 0
    }

    pub(crate) fn any(self) -> bool {
        self.0 != 0
    }

    /// What this processor lacks, from CPUID.
    #[cfg(target_arch = "x86_64")]
    pub(crate) fn host() -> Missing {
        use std::arch::x86_64::{__cpuid, __cpuid_count};
        let max = __cpuid(0).eax;
        let max_ext = __cpuid(0x8000_0000).eax;
        let ext1 = (max_ext >= 0x8000_0001).then(|| __cpuid(0x8000_0001));
        let ext8 = (max_ext >= 0x8000_0008).then(|| __cpuid(0x8000_0008));
        let leaf7 = (max >= 7).then(|| __cpuid_count(7, 0));
        let has = [
            // CPUID 8000_0001h ECX bit 6: SSE4a; bit 29: MONITORX.
            (Feature::Sse4a, ext1.is_some_and(|r| r.ecx & 1 << 6 != 0)),
            (
                Feature::Monitorx,
                ext1.is_some_and(|r| r.ecx & 1 << 29 != 0),
            ),
            // CPUID 8000_0008h EBX bit 0: CLZERO; bit 4: RDPRU.
            (Feature::Clzero, ext8.is_some_and(|r| r.ebx & 1 != 0)),
            (Feature::Rdpru, ext8.is_some_and(|r| r.ebx & 1 << 4 != 0)),
            // CPUID 7.0 ECX bit 22: RDPID; EBX bit 24: CLWB.
            (Feature::Rdpid, leaf7.is_some_and(|r| r.ecx & 1 << 22 != 0)),
            (Feature::Clwb, leaf7.is_some_and(|r| r.ebx & 1 << 24 != 0)),
        ];
        has.into_iter()
            .filter(|&(_, has)| !has)
            .fold(Missing::NONE, |m, (f, _)| m.with(f))
    }

    /// The features' names, for the log.
    pub(crate) fn names(self) -> String {
        let all = [
            (Feature::Sse4a, "sse4a"),
            (Feature::Clzero, "clzero"),
            (Feature::Monitorx, "monitorx"),
            (Feature::Rdpru, "rdpru"),
            (Feature::Rdpid, "rdpid"),
            (Feature::Clwb, "clwb"),
        ];
        let names: Vec<&str> = all
            .iter()
            .filter(|(f, _)| self.lacks(*f))
            .map(|&(_, n)| n)
            .collect();
        if names.is_empty() {
            "none".into()
        } else {
            names.join(",")
        }
    }
}

/// Why a site found is not rewritten at load (it stays with the handler of
/// the first execution, `super::super::emulate`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Reason {
    /// Its bytes are decoded as two different instructions, or a known jump
    /// target lies inside it.
    Ambiguous,
    /// Only a path that went on into bytes that are no code reached it.
    Uncertain,
    /// In its function's prologue.
    Prologue,
    /// The `clzero` of a zeroing loop: the loader's `clzero` pass rewrites
    /// those at load.
    ClzeroPass,
    /// Shorter than a `call rel32`, and no native form of its length.
    TooShort,
    /// No native form yet (the register forms of `insertq` and `extrq`).
    NoThunk,
    /// An `insertq` whose field runs past bit 63.
    Field,
    /// An encoding the native form does not take (a prefixed wait).
    Encoding,
    /// At load: its switch is off (`LARP_PATCH_INSERTQ`, `LARP_PATCH_WAITS`,
    /// `LARP_PATCH_CLZERO`).
    Switch,
    /// At load: the image's bytes there are not the ones found.
    Bytes,
    /// At load: the thunk block out of a `call rel32`'s reach.
    Reach,
}

impl Reason {
    pub(crate) const ALL: [Reason; 11] = [
        Reason::Ambiguous,
        Reason::Uncertain,
        Reason::Prologue,
        Reason::ClzeroPass,
        Reason::TooShort,
        Reason::NoThunk,
        Reason::Field,
        Reason::Encoding,
        Reason::Switch,
        Reason::Bytes,
        Reason::Reach,
    ];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Reason::Ambiguous => "ambiguous",
            Reason::Uncertain => "uncertain",
            Reason::Prologue => "prologue",
            Reason::ClzeroPass => "clzero_pass",
            Reason::TooShort => "too_short",
            Reason::NoThunk => "no_thunk",
            Reason::Field => "field",
            Reason::Encoding => "encoding",
            Reason::Switch => "switch",
            Reason::Bytes => "bytes",
            Reason::Reach => "reach",
        }
    }

    pub(crate) fn from_name(name: &str) -> Option<Reason> {
        Reason::ALL.into_iter().find(|r| r.name() == name)
    }
}

/// A site that can be rewritten: its offset in the image, its form, and its
/// instruction's bytes as found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Site {
    pub(crate) rva: u32,
    pub(crate) kind: Kind,
    pub(crate) bytes: Vec<u8>,
}

/// A site found and left to the first execution, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Skip {
    pub(crate) rva: u32,
    pub(crate) kind: Kind,
    pub(crate) reason: Reason,
}

/// What a scan saw, for the log and the tests.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Stats {
    /// RUNTIME_FUNCTION entries, other seeds (entry point, exports, TLS
    /// callbacks) and the relocations' pointers to function-shaped code.
    pub(crate) functions: u32,
    pub(crate) seeds: u32,
    pub(crate) pointers: u32,
    /// Instructions kept, and their bytes.
    pub(crate) instructions: u64,
    pub(crate) bytes: u64,
    /// Runs that ended in bytes that are no code.
    pub(crate) bad_runs: u32,
    /// Places where two decodings overlap.
    pub(crate) conflicts: u32,
}

/// A scan's result: sites to rewrite and sites left, each once, by offset.
#[derive(Debug, Clone, Default)]
pub(crate) struct Scan {
    pub(crate) sites: Vec<Site>,
    pub(crate) skipped: Vec<Skip>,
    pub(crate) stats: Stats,
}

/// A function the exception directory declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Function {
    pub(crate) begin: u32,
    pub(crate) end: u32,
    /// The prologue's length (`UNWIND_INFO.SizeOfProlog`).
    pub(crate) prolog: u8,
}

/// An executable section, as file bytes.
#[derive(Debug, Clone, Copy)]
struct Section {
    rva: u32,
    /// Bytes backed by the file (its virtual size, or less).
    len: u32,
    file: usize,
}

/// A title image read from its file bytes.
pub(crate) struct Image<'a> {
    file: &'a [u8],
    code: Vec<Section>,
    pub(crate) functions: Vec<Function>,
    /// Entry point, exports and TLS callbacks.
    others: Vec<u32>,
    /// Code the relocations' pointers name, shaped as a function's start.
    pointers: Vec<u32>,
}

/// The image's executable sections: offset, and bytes backed by the file
/// (its virtual size, or less), with their offset in the file.
fn executable(info: &ImageInfo) -> impl Iterator<Item = (u32, u32, usize)> + '_ {
    info.sections
        .iter()
        .filter(|s| s.characteristics & EXECUTE != 0)
        .filter_map(|s| {
            let len = match s.virtual_size {
                0 => s.file_size,
                v => v.min(s.file_size),
            };
            (len > 0).then_some((s.rva, len, s.file_offset as usize))
        })
}

/// The image's code, as mapped: each executable section's offset and the
/// length the scan reads of it (where its sites are).
pub(crate) fn code_sections(info: &ImageInfo) -> Vec<(u32, u32)> {
    executable(info).map(|(rva, len, _)| (rva, len)).collect()
}

impl<'a> Image<'a> {
    /// The image whose file bytes are `file` (the original's, or a copy
    /// whose code is the original's) and whose headers `info` describes.
    pub(crate) fn new(file: &'a [u8], info: &ImageInfo) -> Image<'a> {
        let code = executable(info)
            .filter_map(|(rva, len, file_at)| {
                (file_at.checked_add(len as usize)? <= file.len()).then_some(Section {
                    rva,
                    len,
                    file: file_at,
                })
            })
            .collect();
        let mut image = Image {
            file,
            code,
            functions: Vec::new(),
            others: Vec::new(),
            pointers: Vec::new(),
        };
        image.functions = image.read_functions(info);
        image.others = std::iter::once(info.entry_rva)
            .chain(info.exports.iter().filter_map(|e| e.rva))
            .chain(
                info.tls
                    .iter()
                    .flat_map(|t| t.callback_rvas.iter().copied()),
            )
            .filter(|&rva| rva != 0 && image.code_at(rva).is_some())
            .collect();
        image.pointers = image.read_pointers(info);
        image
    }

    /// The targets of the image's absolute pointers (its `DIR64` base
    /// relocations) that are code shaped as a function's start: on 16 bytes,
    /// at a section's start or after an `int3` (the linker's padding) or a
    /// `ret`. Sorted, each once.
    fn read_pointers(&self, info: &ImageInfo) -> Vec<u32> {
        const DIR64: u16 = 10;
        let file = self.file;
        let Some(at) = layout::data_directory_offset(file, dir::BASERELOC) else {
            return Vec::new();
        };
        let (Some(rva), Some(size)) = (layout::read_u32(file, at), layout::read_u32(file, at + 4))
        else {
            return Vec::new();
        };
        let Some(start) = info.rva_to_file_offset(rva).filter(|_| size != 0) else {
            return Vec::new();
        };
        let (mut at, end) = (
            start as usize,
            (start as usize)
                .saturating_add(size as usize)
                .min(file.len()),
        );
        let mut pointers = Vec::new();
        while at + 8 <= end {
            let (Some(page), Some(block)) =
                (layout::read_u32(file, at), layout::read_u32(file, at + 4))
            else {
                break;
            };
            let block = block as usize;
            if block < 8 || at + block > end {
                break;
            }
            for e in (at + 8..at + block).step_by(2) {
                let Some(entry) = file.get(e..e + 2).map(|b| u16::from_le_bytes([b[0], b[1]]))
                else {
                    break;
                };
                if entry >> 12 != DIR64 {
                    continue;
                }
                let field = page.wrapping_add(u32::from(entry & 0xFFF));
                let Some(value) = info
                    .rva_to_file_offset(field)
                    .and_then(|o| layout::read_u64(file, o as usize))
                else {
                    continue;
                };
                let Ok(target) = u32::try_from(value.wrapping_sub(info.image_base)) else {
                    continue;
                };
                if target % 16 == 0
                    && self.code_at(target).is_some()
                    && self.starts_a_function(target)
                {
                    pointers.push(target);
                }
            }
            at += block;
        }
        pointers.sort_unstable();
        pointers.dedup();
        pointers
    }

    /// Whether the code before `rva` ends as code before a function does:
    /// the section's start, an `int3` or a `ret`.
    fn starts_a_function(&self, rva: u32) -> bool {
        if self.code.iter().any(|s| s.rva == rva) {
            return true;
        }
        rva.checked_sub(1)
            .and_then(|before| self.code_at(before))
            .is_some_and(|b| matches!(b.first(), Some(0xCC | 0xC3)))
    }

    /// The exception directory's entries whose start is code, sorted.
    fn read_functions(&self, info: &ImageInfo) -> Vec<Function> {
        let file = self.file;
        let Some(at) = layout::data_directory_offset(file, dir::EXCEPTION) else {
            return Vec::new();
        };
        let (Some(rva), Some(size)) = (layout::read_u32(file, at), layout::read_u32(file, at + 4))
        else {
            return Vec::new();
        };
        let Some(table) = info.rva_to_file_offset(rva).filter(|_| size != 0) else {
            return Vec::new();
        };
        let table = table as usize;
        let mut functions: Vec<Function> = (0..size as usize / 12)
            .filter_map(|i| {
                let entry = table + 12 * i;
                let begin = layout::read_u32(file, entry)?;
                let end = layout::read_u32(file, entry + 4)?;
                let unwind = layout::read_u32(file, entry + 8)?;
                // An odd UnwindData names another entry (a chained fragment):
                // no prologue of its own.
                let prolog = if unwind & 1 == 0 {
                    info.rva_to_file_offset(unwind)
                        .and_then(|o| file.get(o as usize + 1).copied())
                        .unwrap_or(0)
                } else {
                    0
                };
                (begin < end && self.code_at(begin).is_some()).then_some(Function {
                    begin,
                    end,
                    prolog,
                })
            })
            .collect();
        functions.sort_unstable();
        functions.dedup_by_key(|f| f.begin);
        functions
    }

    /// The code from `rva` to the end of its executable section.
    pub(crate) fn code_at(&self, rva: u32) -> Option<&'a [u8]> {
        let s = self
            .code
            .iter()
            .find(|s| rva >= s.rva && rva - s.rva < s.len)?;
        let from = s.file + (rva - s.rva) as usize;
        self.file.get(from..s.file + s.len as usize)
    }

    /// The code around `rva`, in its section: from up to `before` bytes
    /// before it to the section's end, and where `rva` is in it.
    pub(crate) fn code_around(&self, rva: u32, before: usize) -> Option<(&'a [u8], usize)> {
        let s = self
            .code
            .iter()
            .find(|s| rva >= s.rva && rva - s.rva < s.len)?;
        let off = (rva - s.rva) as usize;
        let back = off.min(before);
        let code = self.file.get(s.file + off - back..s.file + s.len as usize)?;
        Some((code, back))
    }

    /// The span of offsets the executable sections cover.
    fn span(&self) -> Option<(u32, u32)> {
        let lo = self.code.iter().map(|s| s.rva).min()?;
        let hi = self.code.iter().map(|s| s.rva + s.len).max()?;
        Some((lo, hi))
    }

    /// The function of the exception directory that holds `rva`.
    pub(crate) fn function_at(&self, rva: u32) -> Option<Function> {
        let i = self.functions.partition_point(|f| f.begin <= rva);
        let f = *self.functions.get(i.checked_sub(1)?)?;
        (rva < f.end).then_some(f)
    }
}

/// A set of offsets in `[lo, hi)`, one bit each.
struct Bits {
    lo: u32,
    hi: u32,
    words: Vec<u64>,
}

impl Bits {
    fn new(lo: u32, hi: u32) -> Bits {
        Bits {
            lo,
            hi,
            words: vec![0; ((hi - lo) as usize).div_ceil(64)],
        }
    }

    fn get(&self, at: u32) -> bool {
        if at < self.lo || at >= self.hi {
            return false;
        }
        let i = (at - self.lo) as usize;
        self.words[i / 64] & 1 << (i % 64) != 0
    }

    fn set(&mut self, at: u32) {
        if at < self.lo || at >= self.hi {
            return;
        }
        let i = (at - self.lo) as usize;
        self.words[i / 64] |= 1 << (i % 64);
    }
}

/// One instruction of a run, before the run is judged.
#[derive(Debug, Clone, Copy)]
struct Step {
    at: u32,
    len: u32,
    call: bool,
    target: Option<u32>,
    kind: Option<Kind>,
}

/// How a run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    /// At an instruction that does not fall through, or where code already
    /// kept goes on.
    Clean,
    /// In bytes that are no instruction, outside the code, or over code
    /// decoded otherwise.
    Bad,
}

/// A candidate: a site of one of the [`Kind`]s, as decoded.
#[derive(Debug, Clone, Copy)]
struct Candidate {
    at: u32,
    len: u32,
    kind: Kind,
}

struct Walk<'i, 'a> {
    image: &'i Image<'a>,
    starts: Bits,
    inside: Bits,
    targets: Bits,
    work: Vec<u32>,
    /// Byte ranges two decodings disagree on.
    conflicts: Vec<(u32, u32)>,
    found: Vec<Candidate>,
    /// Candidates decoded on a run judged bad, past its last call.
    uncertain: Vec<Candidate>,
    stats: Stats,
}

impl Walk<'_, '_> {
    fn push(&mut self, target: u32) {
        self.targets.set(target);
        self.work.push(target);
    }

    /// The instruction kept at `at` (a start), decoded again.
    fn kept_len(&self, at: u32) -> u32 {
        self.image.code_at(at).map_or(1, |bytes| {
            let bytes = &bytes[..bytes.len().min(MAX_INSN)];
            Decoder::with_ip(64, bytes, u64::from(at), DecoderOptions::NONE)
                .decode()
                .len() as u32
        })
    }

    /// `at` lies inside an instruction kept: both are ambiguous.
    fn conflict_inside(&mut self, at: u32) {
        self.stats.conflicts += 1;
        let outer = (1..MAX_INSN as u32)
            .filter_map(|back| at.checked_sub(back))
            .find(|&s| self.starts.get(s));
        if let Some(s) = outer {
            let end = s + self.kept_len(s);
            self.conflicts.push((s, end.max(at + 1)));
        }
        self.conflicts.push((at, at + 1));
    }

    /// Decodes and judges the run from `start`.
    fn run(&mut self, start: u32, steps: &mut Vec<Step>) {
        steps.clear();
        let mut at = start;
        let end = loop {
            let Some(bytes) = self.image.code_at(at) else {
                break End::Bad;
            };
            if self.starts.get(at) {
                break End::Clean;
            }
            if self.inside.get(at) {
                self.conflict_inside(at);
                break End::Bad;
            }
            let bytes = &bytes[..bytes.len().min(MAX_INSN)];
            let mut decoder = Decoder::with_ip(64, bytes, u64::from(at), DecoderOptions::NONE);
            let ins = decoder.decode();
            if ins.is_invalid() {
                break End::Bad;
            }
            let len = ins.len() as u32;
            let kind = Kind::of(&ins);
            // A start kept inside this one: the two disagree.
            let overlapped: Vec<u32> = (at + 1..at + len).filter(|&b| self.starts.get(b)).collect();
            if !overlapped.is_empty() {
                self.stats.conflicts += 1;
                self.conflicts.push((at, at + len));
                for b in overlapped {
                    let other = self.kept_len(b);
                    self.conflicts.push((b, b + other));
                }
                // Not kept, but seen: an ambiguous site is reported as one.
                if let Some(kind) = kind {
                    self.found.push(Candidate { at, len, kind });
                }
                break End::Bad;
            }
            let near = matches!(
                ins.op0_kind(),
                OpKind::NearBranch16 | OpKind::NearBranch32 | OpKind::NearBranch64
            );
            let target = near
                .then(|| ins.near_branch_target())
                .and_then(|t| u32::try_from(t).ok());
            let flow = ins.flow_control();
            steps.push(Step {
                at,
                len,
                call: matches!(flow, FlowControl::Call | FlowControl::IndirectCall),
                target,
                kind,
            });
            match flow {
                FlowControl::Next
                | FlowControl::ConditionalBranch
                | FlowControl::Call
                | FlowControl::IndirectCall
                | FlowControl::XbeginXabortXend => at += len,
                // Return, jumps, interrupts (`int3`), exceptions (`ud2`).
                _ => break End::Clean,
            }
        };
        let cut = match end {
            End::Clean => steps.len(),
            End::Bad => {
                self.stats.bad_runs += 1;
                steps.iter().rposition(|s| s.call).map_or(0, |i| i + 1)
            }
        };
        for (i, step) in steps.iter().enumerate() {
            if i >= cut {
                if let Some(kind) = step.kind {
                    self.uncertain.push(Candidate {
                        at: step.at,
                        len: step.len,
                        kind,
                    });
                }
                continue;
            }
            self.starts.set(step.at);
            for b in step.at + 1..step.at + step.len {
                self.inside.set(b);
            }
            self.stats.instructions += 1;
            self.stats.bytes += u64::from(step.len);
            if let Some(target) = step.target {
                self.push(target);
            }
            if let Some(kind) = step.kind {
                self.found.push(Candidate {
                    at: step.at,
                    len: step.len,
                    kind,
                });
            }
        }
    }
}

/// The instruction starts of the 15-byte `clzero` loop `l` whose `clzero` is
/// `code[at]` at `ip`: its `mov`, `add`, `clzero`, `cmp` and `jb`, decoded
/// from its head (the `jb`'s target, which natif-instructions' recogniser
/// [`native::loop15`] proved to decode as the `mov` and the `add` ending at
/// the `clzero`).
fn loop15_starts(code: &[u8], at: usize, ip: u64, l: &native::Loop15) -> Option<[u64; 5]> {
    let back = usize::try_from(ip.checked_sub(l.head)?).ok()?;
    let head = code.get(at.checked_sub(back)?..at)?;
    let mov = Decoder::with_ip(64, head, l.head, DecoderOptions::NONE).decode();
    (!mov.is_invalid()).then_some([l.head, mov.next_ip(), ip, l.cmp, l.jb])
}

/// Scans `image` (see the module's documentation).
pub(crate) fn scan(image: &Image<'_>) -> Scan {
    let Some((lo, hi)) = image.span() else {
        return Scan::default();
    };
    let mut walk = Walk {
        image,
        starts: Bits::new(lo, hi),
        inside: Bits::new(lo, hi),
        targets: Bits::new(lo, hi),
        work: Vec::new(),
        conflicts: Vec::new(),
        found: Vec::new(),
        uncertain: Vec::new(),
        stats: Stats {
            functions: image.functions.len() as u32,
            seeds: image.others.len() as u32,
            pointers: image.pointers.len() as u32,
            ..Stats::default()
        },
    };
    // Last pushed, first decoded: the functions in order, then the other
    // seeds, and last the pointers, once all the code the image declares is
    // decoded (most of them join it).
    for &rva in image.pointers.iter().rev() {
        walk.push(rva);
    }
    for &rva in image.others.iter().rev() {
        walk.push(rva);
    }
    for f in image.functions.iter().rev() {
        walk.push(f.begin);
    }
    let mut steps = Vec::new();
    while let Some(at) = walk.work.pop() {
        walk.run(at, &mut steps);
    }
    judge(image, walk)
}

/// Each candidate once, with its verdict.
fn judge(image: &Image<'_>, walk: Walk<'_, '_>) -> Scan {
    let Walk {
        starts,
        targets,
        mut conflicts,
        mut found,
        mut uncertain,
        stats,
        ..
    } = walk;
    conflicts.sort_unstable();
    // The longest range that begins at or before each point, so that one
    // binary search answers whether a range overlaps a site.
    let mut reach = Vec::with_capacity(conflicts.len());
    let mut far = 0u32;
    for &(_, end) in &conflicts {
        far = far.max(end);
        reach.push(far);
    }
    let overlaps = |at: u32, end: u32| {
        // Ranges that begin before `end`: the last of them reaches furthest.
        let n = conflicts.partition_point(|&(begin, _)| begin < end);
        n > 0 && reach[n - 1] > at
    };
    found.sort_by_key(|c| c.at);
    found.dedup_by_key(|c| c.at);
    uncertain.sort_by_key(|c| c.at);
    uncertain.dedup_by_key(|c| c.at);
    // Uncertain only where no clean path kept the same instruction.
    uncertain.retain(|c| !starts.get(c.at) && found.binary_search_by_key(&c.at, |f| f.at).is_err());
    let mut scan = Scan {
        stats,
        ..Scan::default()
    };
    let mut verdicts: Vec<(Candidate, Result<(), Reason>)> = Vec::new();
    for c in found {
        let end = c.at + c.len;
        let verdict = if overlaps(c.at, end)
            || !starts.get(c.at)
            || (c.at + 1..end).any(|b| targets.get(b))
        {
            Err(Reason::Ambiguous)
        } else if image
            .function_at(c.at)
            .is_some_and(|f| c.at < f.begin + u32::from(f.prolog))
        {
            Err(Reason::Prologue)
        } else {
            Ok(())
        };
        verdicts.push((c, verdict));
    }
    for c in uncertain {
        verdicts.push((c, Err(Reason::Uncertain)));
    }
    verdicts.sort_by_key(|(c, _)| c.at);
    for (c, verdict) in verdicts {
        let Some((code, at)) = image.code_around(c.at, native::BEFORE) else {
            continue;
        };
        let window = &code[at..];
        let ip = u64::from(c.at);
        // The zeroing loop's `clzero` is the `clzero` pass's, whatever else.
        let mut kind = c.kind;
        let mut verdict = verdict;
        if kind == Kind::Clzero {
            let loop_window = &window[..window.len().min(super::super::WINDOW)];
            if matches!(
                super::super::classify(loop_window, ip).op,
                Some(super::super::Op::ZeroLoop { .. })
            ) {
                kind = Kind::ClzeroLoop;
            } else if let Some(l) = native::loop15(&code[..at], window, ip) {
                // Rewritten from the `clzero` to the `jb`'s end: each of the
                // loop's five instructions decoded on a clean path, nothing
                // decoded otherwise over them, and no jump into the bytes
                // rewritten (the `jb` jumps to the `mov`, before them).
                kind = Kind::ClzeroLoop15;
                let end = u32::try_from(l.next).unwrap_or(u32::MAX);
                let clean = loop15_starts(code, at, ip, &l).is_some_and(|starts_of| {
                    starts_of
                        .iter()
                        .all(|&s| u32::try_from(s).is_ok_and(|s| starts.get(s)))
                }) && u32::try_from(l.head).is_ok_and(|head| !overlaps(head, end))
                    && !(c.at + 1..end).any(|b| targets.get(b));
                if verdict.is_ok() && !clean {
                    verdict = Err(Reason::Ambiguous);
                }
            }
        }
        let verdict = if kind == Kind::ClzeroLoop {
            Err(Reason::ClzeroPass)
        } else {
            verdict.and_then(|()| {
                let (form, len) = rewrite::thunk_for(code, at, ip)?;
                // natif-instructions' form rewrites the instructions it names
                // in `inner` too: a jump to one would land inside the rewrite.
                if let Rewrite::Native(n) = &form
                    && n
                        .inner
                        .iter()
                        .any(|&a| u32::try_from(a).map_or(true, |a| targets.get(a)))
                {
                    return Err(Reason::Ambiguous);
                }
                Ok(len)
            })
        };
        match verdict {
            Ok(len) => scan.sites.push(Site {
                rva: c.at,
                kind,
                bytes: window[..len].to_vec(),
            }),
            Err(reason) => scan.skipped.push(Skip {
                rva: c.at,
                kind,
                reason,
            }),
        }
    }
    scan
}
