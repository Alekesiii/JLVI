//! (JLVI natif-verif, 12/12) Vérification indépendante des instructions du
//! processeur de la console que la couche fait sur un processeur Intel.
//!
//! Chaque instruction a un modèle de référence écrit d'après le manuel AMD
//! (APM vol. 3 « General-Purpose and System Instructions » rév. 3.26, vol. 4
//! « 128-Bit and 256-Bit Media Instructions » rév. 3.22), bit à bit et sans
//! rien reprendre du code de la couche. Le code machine de la couche est
//! exécuté POUR DE VRAI : les thunks `insertq` tels que `layout` les produit,
//! les thunks de mise à zéro `clzero` tels que `emit_zero_thunks` les écrit,
//! les octets qui remplacent `monitorx`/`mwaitx`, et le chemin d'exception
//! (une vraie `#UD` de l'hôte, attrapée par le gestionnaire vectoriel de
//! production `crate::crash::handler`, qui appelle `emulate`). Un banc en
//! assembleur ([`run_machine`]) charge les 16 registres généraux (sauf RSP),
//! les 16 registres YMM entiers et RFLAGS, appelle le code, relit tout, et
//! contrôle la pile (RSP rendu, 64 octets au-dessus de RSP intacts) et MXCSR.
//!
//! Tirages : SplitMix64, graine [`SEED`] (notée dans le rapport). Les
//! versions longues (des millions d'entrées) sont ignorées par défaut :
//! `cargo test -p larp-loader -- --ignored --nocapture verif_long`.

use super::insertq_thunk::{layout, site_bytes};
use super::{Field, Op, classify};
use std::sync::{Mutex, Once, OnceLock};
use windows_sys::Win32::System::Diagnostics::Debug::{
    AddVectoredExceptionHandler, CONTEXT, FlushInstructionCache,
};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, PAGE_READWRITE, VirtualAlloc,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// La graine de tous les tirages ("JLVI", 2026-12-12) ; chaque test la
/// combine avec sa propre constante.
const SEED: u64 = 0x4A4C_5649_2026_1212;

/// Les six drapeaux arithmétiques de RFLAGS (CF, PF, AF, ZF, SF, OF).
const ARITH: u64 = 0x8D5;
/// DF, le drapeau de direction.
const DF: u64 = 1 << 10;
/// Le bit 1 de RFLAGS, toujours à 1, et IF, que `popfq` ne change pas en
/// mode utilisateur (il y vaut 1).
const RESERVED1: u64 = 1 << 1 | 1 << 9;

// ---------------------------------------------------------------------------
// Modèles de référence (APM)
// ---------------------------------------------------------------------------

/// Le champ d'`extrq`/`insertq`, APM vol. 4 : « The bit index and field
/// length are each six bits in length; other bits of the field are ignored. »
/// « A value of zero in the field length is defined as a length of 64. »
/// « If the sum of the bit index + length field is greater than 64, the
/// results are undefined. » (et longueur 0 avec index non nul : indéfini, ce
/// que la règle précédente couvre). None : résultat indéfini selon AMD.
fn ref_field(len: u8, index: u8) -> Option<(u32, u32)> {
    let l = u32::from(len & 0x3F);
    let i = u32::from(index & 0x3F);
    let len = if l == 0 { 64 } else { l };
    (i + len <= 64).then_some((len, i))
}

/// `extrq`, APM vol. 4 : « Bits [bit index + length field - 1]:[bit index]
/// are extracted », rangés en bas du quadruple mot bas, le reste du quadruple
/// mot bas à 0. Le quadruple mot haut : indéfini (non modélisé ici).
fn ref_extrq(value: u64, len: u8, index: u8) -> Option<u64> {
    let (len, i) = ref_field(len, index)?;
    let mut out = 0u64;
    for k in 0..len {
        if (value >> (i + k)) & 1 == 1 {
            out |= 1 << k;
        }
    }
    Some(out)
}

/// `insertq`, APM vol. 4 : « Bits (field length - 1):0 of the source
/// operand are inserted into bits (bit index + field length - 1):(bit index)
/// of the destination. » « No other bits in the lower 64 bits of the
/// destination are modified. » Le quadruple mot haut : indéfini.
fn ref_insertq(dst: u64, src: u64, len: u8, index: u8) -> Option<u64> {
    let (len, i) = ref_field(len, index)?;
    let mut out = dst;
    for k in 0..len {
        let bit = (src >> k) & 1;
        let at = i + k;
        out = (out & !(1u64 << at)) | (bit << at);
    }
    Some(out)
}

/// Ce que la couche fait des champs qu'AMD laisse indéfinis (index plus
/// longueur au-delà de 64) : les bits au-delà de 63 sont abandonnés (documenté dans
/// `console_insn::extrq`/`insertq`). Écrit bit à bit, lui aussi.
fn ext_extrq(value: u64, len: u8, index: u8) -> u64 {
    let l = u32::from(len & 0x3F);
    let i = u32::from(index & 0x3F);
    let len = if l == 0 { 64 } else { l };
    let mut out = 0u64;
    for k in 0..len {
        if i + k < 64 && (value >> (i + k)) & 1 == 1 {
            out |= 1 << k;
        }
    }
    out
}

fn ext_insertq(dst: u64, src: u64, len: u8, index: u8) -> u64 {
    let l = u32::from(len & 0x3F);
    let i = u32::from(index & 0x3F);
    let len = if l == 0 { 64 } else { l };
    let mut out = dst;
    for k in 0..len {
        let at = i + k;
        if at < 64 {
            out = (out & !(1u64 << at)) | (((src >> k) & 1) << at);
        }
    }
    out
}

/// `extrq` ou `insertq` : le quadruple mot bas attendu, et s'il est défini
/// par AMD (sinon : le choix documenté de la couche).
fn want_extrq(value: u64, len: u8, index: u8) -> (u64, bool) {
    match ref_extrq(value, len, index) {
        Some(v) => (v, true),
        None => (ext_extrq(value, len, index), false),
    }
}

fn want_insertq(dst: u64, src: u64, len: u8, index: u8) -> (u64, bool) {
    match ref_insertq(dst, src, len, index) {
        Some(v) => (v, true),
        None => (ext_insertq(dst, src, len, index), false),
    }
}

/// Les drapeaux arithmétiques de `cmp a, b`, lus sur le processeur lui-même.
fn native_cmp_flags(a: u64, b: u64) -> u64 {
    let flags: u64;
    // SAFETY: une comparaison et la lecture de RFLAGS par la pile.
    unsafe {
        std::arch::asm!(
            "cmp {a}, {b}",
            "pushfq",
            "pop {f}",
            a = in(reg) a,
            b = in(reg) b,
            f = out(reg) flags,
        );
    }
    flags & ARITH
}

// ---------------------------------------------------------------------------
// Tirages
// ---------------------------------------------------------------------------

/// SplitMix64.
struct Rng(u64);

/// Motifs particuliers : NaN calmes et signalants (64 et 32 bits), dénormaux,
/// infinis, -0, tout à 0 ou à 1, alternances.
const SPECIAL: [u64; 16] = [
    0,
    u64::MAX,
    0x8000_0000_0000_0000,
    0x7FF0_0000_0000_0000,
    0x7FF8_0000_0000_0001,
    0x7FF0_0000_0000_0001,
    0xFFF8_0000_0000_0000,
    0x0000_0000_0000_0001,
    0x800F_FFFF_FFFF_FFFF,
    0x7FC0_0001_7F80_0001,
    0x0000_0001_8000_0001,
    0xAAAA_AAAA_AAAA_AAAA,
    0x5555_5555_5555_5555,
    0x0123_4567_89AB_CDEF,
    0xFFFF_FFFF_0000_0000,
    0x0000_0000_FFFF_FFFF,
];

impl Rng {
    fn new(salt: u64) -> Rng {
        Rng(SEED ^ salt)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    /// Un mot : un quart de motifs particuliers, le reste au hasard.
    fn word(&mut self) -> u64 {
        if self.below(4) == 0 {
            SPECIAL[self.below(SPECIAL.len() as u64) as usize]
        } else {
            self.next()
        }
    }
}

// ---------------------------------------------------------------------------
// Le banc : un état complet de la machine, chargé, appelé, relu
// ---------------------------------------------------------------------------

/// Ce que [`run_machine`] charge avant l'appel et relit après.
#[repr(C, align(32))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Machine {
    /// YMM0 à YMM15, quatre quadruples mots chacun (le 0 est le bas).
    ymm: [[u64; 4]; 16],
    /// RAX à R15 dans l'ordre de l'encodage ; RSP (4) n'est ni chargé ni relu.
    gpr: [u64; 16],
    /// RFLAGS chargé (seuls les drapeaux arithmétiques et DF varient).
    flags: u64,
    /// Le code appelé.
    target: u64,
    /// RSP au moment de l'appel, et au retour.
    rsp_in: u64,
    rsp_out: u64,
    /// 0 ou 8 : RSP à l'appel aligné sur 16, ou pas.
    misalign: u64,
    /// Le OU des 8 quadruples mots au-dessus de RSP, xorés avec le témoin : 0
    /// s'ils sont intacts.
    damage: u64,
    mxcsr_in: u32,
    mxcsr_out: u32,
}

const CANARY: u64 = 0x5AFE_C0DE_0DD5_BEEF;

/// Charge `m`, appelle `m.target`, relit tout dans `m`.
///
/// Pile : sous les registres sauvegardés, une zone de 112 octets ; RSP à
/// l'appel (`R`) vaut son début plus `misalign`. `[R, R+64)` : le témoin,
/// `[R+64]` : `m`, `[R+72]` : la cible. Après le retour, RSP doit valoir `R`.
///
/// # Safety
/// `m.target` est du code qui se termine par un `ret` à la même hauteur de pile.
#[unsafe(naked)]
unsafe extern "win64" fn run_machine(m: *mut Machine) {
    core::arch::naked_asm!(
        "push rbx",
        "push rbp",
        "push rdi",
        "push rsi",
        "push r12",
        "push r13",
        "push r14",
        "push r15",
        "sub rsp, 168",
        "movdqu [rsp], xmm6",
        "movdqu [rsp + 16], xmm7",
        "movdqu [rsp + 32], xmm8",
        "movdqu [rsp + 48], xmm9",
        "movdqu [rsp + 64], xmm10",
        "movdqu [rsp + 80], xmm11",
        "movdqu [rsp + 96], xmm12",
        "movdqu [rsp + 112], xmm13",
        "movdqu [rsp + 128], xmm14",
        "movdqu [rsp + 144], xmm15",
        "sub rsp, 112",
        "add rsp, [rcx + {mis}]",
        "mov [rsp + 64], rcx",
        "mov rax, [rcx + {target}]",
        "mov [rsp + 72], rax",
        "mov rax, {canary}",
        "mov [rsp], rax",
        "mov [rsp + 8], rax",
        "mov [rsp + 16], rax",
        "mov [rsp + 24], rax",
        "mov [rsp + 32], rax",
        "mov [rsp + 40], rax",
        "mov [rsp + 48], rax",
        "mov [rsp + 56], rax",
        "stmxcsr dword ptr [rcx + {mxin}]",
        "mov [rcx + {rspin}], rsp",
        "vmovdqu ymm0, [rcx]",
        "vmovdqu ymm1, [rcx + 32]",
        "vmovdqu ymm2, [rcx + 64]",
        "vmovdqu ymm3, [rcx + 96]",
        "vmovdqu ymm4, [rcx + 128]",
        "vmovdqu ymm5, [rcx + 160]",
        "vmovdqu ymm6, [rcx + 192]",
        "vmovdqu ymm7, [rcx + 224]",
        "vmovdqu ymm8, [rcx + 256]",
        "vmovdqu ymm9, [rcx + 288]",
        "vmovdqu ymm10, [rcx + 320]",
        "vmovdqu ymm11, [rcx + 352]",
        "vmovdqu ymm12, [rcx + 384]",
        "vmovdqu ymm13, [rcx + 416]",
        "vmovdqu ymm14, [rcx + 448]",
        "vmovdqu ymm15, [rcx + 480]",
        "push qword ptr [rcx + {flags}]",
        "popfq",
        "mov rax, [rcx + {gpr}]",
        "mov rdx, [rcx + {gpr} + 16]",
        "mov rbx, [rcx + {gpr} + 24]",
        "mov rbp, [rcx + {gpr} + 40]",
        "mov rsi, [rcx + {gpr} + 48]",
        "mov rdi, [rcx + {gpr} + 56]",
        "mov r8, [rcx + {gpr} + 64]",
        "mov r9, [rcx + {gpr} + 72]",
        "mov r10, [rcx + {gpr} + 80]",
        "mov r11, [rcx + {gpr} + 88]",
        "mov r12, [rcx + {gpr} + 96]",
        "mov r13, [rcx + {gpr} + 104]",
        "mov r14, [rcx + {gpr} + 112]",
        "mov r15, [rcx + {gpr} + 120]",
        "mov rcx, [rcx + {gpr} + 8]",
        "call qword ptr [rsp + 72]",
        "pushfq",
        "push rax",
        "mov rax, [rsp + 80]",
        "mov [rax + {gpr} + 8], rcx",
        "mov [rax + {gpr} + 16], rdx",
        "mov [rax + {gpr} + 24], rbx",
        "mov [rax + {gpr} + 40], rbp",
        "mov [rax + {gpr} + 48], rsi",
        "mov [rax + {gpr} + 56], rdi",
        "mov [rax + {gpr} + 64], r8",
        "mov [rax + {gpr} + 72], r9",
        "mov [rax + {gpr} + 80], r10",
        "mov [rax + {gpr} + 88], r11",
        "mov [rax + {gpr} + 96], r12",
        "mov [rax + {gpr} + 104], r13",
        "mov [rax + {gpr} + 112], r14",
        "mov [rax + {gpr} + 120], r15",
        "pop rcx",
        "mov [rax + {gpr}], rcx",
        "pop rcx",
        "mov [rax + {flags}], rcx",
        "cld",
        "mov [rax + {rspout}], rsp",
        "stmxcsr dword ptr [rax + {mxout}]",
        "vmovdqu [rax], ymm0",
        "vmovdqu [rax + 32], ymm1",
        "vmovdqu [rax + 64], ymm2",
        "vmovdqu [rax + 96], ymm3",
        "vmovdqu [rax + 128], ymm4",
        "vmovdqu [rax + 160], ymm5",
        "vmovdqu [rax + 192], ymm6",
        "vmovdqu [rax + 224], ymm7",
        "vmovdqu [rax + 256], ymm8",
        "vmovdqu [rax + 288], ymm9",
        "vmovdqu [rax + 320], ymm10",
        "vmovdqu [rax + 352], ymm11",
        "vmovdqu [rax + 384], ymm12",
        "vmovdqu [rax + 416], ymm13",
        "vmovdqu [rax + 448], ymm14",
        "vmovdqu [rax + 480], ymm15",
        "mov rdx, {canary}",
        "mov rcx, [rsp]",
        "xor rcx, rdx",
        "mov r8, [rsp + 8]",
        "xor r8, rdx",
        "or rcx, r8",
        "mov r8, [rsp + 16]",
        "xor r8, rdx",
        "or rcx, r8",
        "mov r8, [rsp + 24]",
        "xor r8, rdx",
        "or rcx, r8",
        "mov r8, [rsp + 32]",
        "xor r8, rdx",
        "or rcx, r8",
        "mov r8, [rsp + 40]",
        "xor r8, rdx",
        "or rcx, r8",
        "mov r8, [rsp + 48]",
        "xor r8, rdx",
        "or rcx, r8",
        "mov r8, [rsp + 56]",
        "xor r8, rdx",
        "or rcx, r8",
        "mov [rax + {damage}], rcx",
        "sub rsp, [rax + {mis}]",
        "add rsp, 112",
        "vzeroupper",
        "movdqu xmm6, [rsp]",
        "movdqu xmm7, [rsp + 16]",
        "movdqu xmm8, [rsp + 32]",
        "movdqu xmm9, [rsp + 48]",
        "movdqu xmm10, [rsp + 64]",
        "movdqu xmm11, [rsp + 80]",
        "movdqu xmm12, [rsp + 96]",
        "movdqu xmm13, [rsp + 112]",
        "movdqu xmm14, [rsp + 128]",
        "movdqu xmm15, [rsp + 144]",
        "add rsp, 168",
        "pop r15",
        "pop r14",
        "pop r13",
        "pop r12",
        "pop rsi",
        "pop rdi",
        "pop rbp",
        "pop rbx",
        "ret",
        mis = const std::mem::offset_of!(Machine, misalign),
        target = const std::mem::offset_of!(Machine, target),
        canary = const CANARY,
        mxin = const std::mem::offset_of!(Machine, mxcsr_in),
        mxout = const std::mem::offset_of!(Machine, mxcsr_out),
        rspin = const std::mem::offset_of!(Machine, rsp_in),
        rspout = const std::mem::offset_of!(Machine, rsp_out),
        flags = const std::mem::offset_of!(Machine, flags),
        gpr = const std::mem::offset_of!(Machine, gpr),
        damage = const std::mem::offset_of!(Machine, damage),
    );
}

const _: () = assert!(std::mem::offset_of!(Machine, ymm) == 0);

/// Exécute `input` et rend l'état relu.
fn run(input: &Machine) -> Machine {
    let mut m = *input;
    // SAFETY: les cibles des tests sont du code qui finit par `ret`.
    unsafe { run_machine(&mut m) };
    m
}

/// Un état au hasard : registres, YMM entiers, drapeaux arithmétiques (et DF
/// si `with_df`), alignement de la pile.
fn random_machine(rng: &mut Rng, target: u64, with_df: bool) -> Machine {
    let mut m = Machine {
        ymm: [[0; 4]; 16],
        gpr: [0; 16],
        flags: RESERVED1,
        target,
        rsp_in: 0,
        rsp_out: 0,
        misalign: 0,
        damage: 0,
        mxcsr_in: 0,
        mxcsr_out: 0,
    };
    for r in m.ymm.iter_mut() {
        for q in r.iter_mut() {
            *q = rng.word();
        }
    }
    for (i, g) in m.gpr.iter_mut().enumerate() {
        *g = if i == 4 { 0 } else { rng.next() };
    }
    let mut flags = rng.next() & ARITH;
    if with_df && rng.below(4) == 0 {
        flags |= DF;
    }
    m.flags |= flags;
    m.misalign = 8 * rng.below(2);
    m
}

/// Ce qui ne dépend pas de l'instruction : pile rendue, témoin intact, MXCSR
/// inchangé.
fn check_frame(out: &Machine, what: &dyn Fn() -> String) {
    assert_eq!(out.rsp_out, out.rsp_in, "RSP rendu : {}", what());
    assert_eq!(out.damage, 0, "pile au-dessus de RSP modifiée : {}", what());
    assert_eq!(out.mxcsr_out, out.mxcsr_in, "MXCSR : {}", what());
    assert_eq!(out.rsp_in % 16, out.misalign, "banc : {}", what());
}

// ---------------------------------------------------------------------------
// Pages de code, gestionnaire d'exceptions
// ---------------------------------------------------------------------------

/// Une page lisible, inscriptible et exécutable, jamais libérée (ses adresses
/// restent dans les tables de sites de la couche).
struct ExecPage {
    at: usize,
    len: usize,
}

impl ExecPage {
    fn new(len: usize) -> ExecPage {
        // SAFETY: une allocation neuve.
        let at = unsafe {
            VirtualAlloc(
                std::ptr::null(),
                len,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_EXECUTE_READWRITE,
            )
        } as usize;
        assert_ne!(at, 0, "VirtualAlloc");
        ExecPage { at, len }
    }

    /// Écrit `bytes` à `offset` ; rend leur adresse.
    fn load(&self, offset: usize, bytes: &[u8]) -> u64 {
        assert!(offset + bytes.len() <= self.len);
        // SAFETY: dans la page, que personne d'autre n'exécute à cet instant.
        unsafe {
            std::ptr::copy_nonoverlapping(
                bytes.as_ptr(),
                (self.at + offset) as *mut u8,
                bytes.len(),
            );
            FlushInstructionCache(GetCurrentProcess(), (self.at + offset) as _, bytes.len());
        }
        (self.at + offset) as u64
    }
}

/// Le gestionnaire de production (`crash::handler` → `emulate`, puis
/// `emulate_amd_only`), et les réglages que `crash::report_crashes` lit
/// avant le titre (`LARP_PATCH_WAITS`, `LARP_PATCH_INSERTQ` : absents, donc
/// actifs, comme en jeu).
fn host() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        super::configure_waits();
        super::configure();
        // SAFETY: le gestionnaire de la couche, pour tout le processus de test.
        let h = unsafe { AddVectoredExceptionHandler(1, Some(crate::crash::handler)) };
        assert!(!h.is_null());
    });
}

/// La page où le chemin d'exception exécute ses instructions, une à la fois,
/// toujours à la même adresse (les tables de sites de la couche n'en gardent
/// qu'une entrée).
fn ud_page() -> std::sync::MutexGuard<'static, ExecPage> {
    static PAGE: OnceLock<Mutex<ExecPage>> = OnceLock::new();
    PAGE.get_or_init(|| Mutex::new(ExecPage::new(4096)))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

/// Exécute `insn` suivi de `ret` dans la page du chemin d'exception.
fn run_ud(page: &ExecPage, insn: &[u8], input: &Machine) -> Machine {
    let mut code = insn.to_vec();
    code.push(0xC3);
    let mut m = *input;
    m.target = page.load(0, &code);
    run(&m)
}

fn cpu_has_sse4a() -> bool {
    std::arch::x86_64::__cpuid(0x8000_0001).ecx & 1 << 6 != 0
}

fn cpu_has_avx() -> bool {
    std::arch::is_x86_feature_detected!("avx")
}

/// Le processeur de test, pour le rapport.
#[test]
fn verif_host_processor() {
    let (e1, e8, l7) = (
        std::arch::x86_64::__cpuid(0x8000_0001),
        std::arch::x86_64::__cpuid(0x8000_0008),
        std::arch::x86_64::__cpuid_count(7, 0),
    );
    let mut brand = Vec::new();
    for leaf in 0x8000_0002u32..=0x8000_0004 {
        let r = std::arch::x86_64::__cpuid(leaf);
        for v in [r.eax, r.ebx, r.ecx, r.edx] {
            brand.extend_from_slice(&v.to_le_bytes());
        }
    }
    eprintln!(
        "verif hote: {} | sse4a {} monitorx {} clzero {} rdpru {} rdpid {} clwb {} avx {}",
        String::from_utf8_lossy(&brand)
            .trim_matches(char::from(0))
            .trim(),
        e1.ecx & 1 << 6 != 0,
        e1.ecx & 1 << 29 != 0,
        e8.ebx & 1 != 0,
        e8.ebx & 1 << 4 != 0,
        l7.ecx & 1 << 22 != 0,
        l7.ebx & 1 << 24 != 0,
        cpu_has_avx(),
    );
}

// ---------------------------------------------------------------------------
// Les modèles eux-mêmes, contre les exemples du manuel
// ---------------------------------------------------------------------------

#[test]
fn verif_models_follow_the_manuals_examples() {
    // APM vol. 4, EXTRQ : « if the bit index is 32 (20h) and the field length
    // is 16 (10h), then the result [...] will be source [47:32] in bits 15:0,
    // with zeros in bits 63:16. »
    assert_eq!(ref_extrq(0x0123_4567_89AB_CDEF, 0x10, 0x20), Some(0x4567));
    // INSERTQ : « source operand[15:0] in bits 47:32. Bits 63:48 and bits 31:0
    // are not modified. »
    assert_eq!(
        ref_insertq(0x1111_2222_3333_4444, 0xAAAA_BBBB_CCCC_DDDD, 0x10, 0x20),
        Some(0x1111_DDDD_3333_4444)
    );
    // Longueur 0 et index 0 : les 64 bits.
    assert_eq!(
        ref_extrq(0xDEAD_BEEF_0BAD_F00D, 0, 0),
        Some(0xDEAD_BEEF_0BAD_F00D)
    );
    assert_eq!(
        ref_insertq(1, 0xDEAD_BEEF_0BAD_F00D, 0, 0),
        Some(0xDEAD_BEEF_0BAD_F00D)
    );
    // Longueur 0, index non nul ; index + longueur > 64 : indéfinis.
    assert_eq!(ref_extrq(1, 0, 1), None);
    assert_eq!(ref_insertq(1, 1, 16, 49), None);
    assert_eq!(ref_insertq(1, 1, 16, 48).map(|_| ()), Some(()));
    // Bits 7:6 des champs ignorés.
    assert_eq!(ref_extrq(0xFF00, 0xC8, 0x48), ref_extrq(0xFF00, 8, 8));
    // Les champs définis : 1 (longueur 64) + somme sur l de (65 - l).
    let defined = (0..64u8)
        .flat_map(|l| (0..64u8).map(move |i| (l, i)))
        .filter(|&(l, i)| ref_field(l, i).is_some())
        .count();
    assert_eq!(defined, 1 + (1..64).map(|l| 65 - l).sum::<usize>());
    // Le modèle étendu coïncide avec le modèle là où AMD définit le résultat.
    let mut rng = Rng::new(1);
    for _ in 0..10_000 {
        let (v, w) = (rng.word(), rng.word());
        let (l, i) = (rng.next() as u8, rng.next() as u8);
        if let Some(x) = ref_extrq(v, l, i) {
            assert_eq!(x, ext_extrq(v, l, i));
        }
        if let Some(x) = ref_insertq(v, w, l, i) {
            assert_eq!(x, ext_insertq(v, w, l, i));
        }
    }
}

/// Les fonctions de la couche (`console_insn::extrq`/`insertq`, celles de
/// l'émulateur) contre le modèle, sur tous les champs et 64 valeurs chacun.
#[test]
fn verif_layer_arithmetic_matches_the_model_on_every_field() {
    let mut rng = Rng::new(2);
    let mut n = 0u64;
    for l in 0..=255u8 {
        for i in 0..=255u8 {
            for _ in 0..4 {
                let (d, s) = (rng.word(), rng.word());
                assert_eq!(
                    super::extrq(d, l, i),
                    want_extrq(d, l, i).0,
                    "extrq {l} {i} {d:#x}"
                );
                assert_eq!(
                    super::insertq(d, s, l, i),
                    want_insertq(d, s, l, i).0,
                    "insertq {l} {i} {d:#x} {s:#x}"
                );
                n += 2;
            }
        }
    }
    eprintln!("verif arithmetique couche: {n} entrees, 0 ecart");
}

// ---------------------------------------------------------------------------
// insertq : les thunks de la couche, exécutés
// ---------------------------------------------------------------------------

/// Construit le thunk de `insertq xmm<dst>, xmm<src>, len, index` par
/// `layout`, l'exécute `runs` fois sur des états au hasard, compare au
/// modèle. Rend le nombre d'exécutions (0 quand le champ est indéfini : il
/// n'y a alors pas de thunk, ce qui est vérifié).
fn check_insertq_thunk(
    page: &ExecPage,
    rng: &mut Rng,
    dst: usize,
    src: usize,
    len: u8,
    index: u8,
    runs: usize,
) -> u64 {
    let slot = layout(dst, src, len, index);
    assert_eq!(
        slot.is_some(),
        ref_field(len, index).is_some(),
        "un thunk existe exactement pour les champs définis : insertq xmm{dst}, xmm{src}, {len:#x}, {index:#x}"
    );
    let Some(slot) = slot else { return 0 };
    let target = page.load(0, &slot.bytes);
    for _ in 0..runs {
        let input = random_machine(rng, target, true);
        let out = run(&input);
        let what =
            || format!("thunk insertq xmm{dst}, xmm{src}, {len:#x}, {index:#x}, entree {input:x?}");
        check_frame(&out, &what);
        let low = ref_insertq(input.ymm[dst][0], input.ymm[src][0], len, index).expect("défini");
        for r in 0..16 {
            let want = if r == dst {
                // Le quadruple mot haut, indéfini pour AMD, mis à 0 par la
                // couche ; YMM[255:128] gardé (instructions SSE héritées).
                [low, 0, input.ymm[r][2], input.ymm[r][3]]
            } else {
                input.ymm[r]
            };
            assert_eq!(out.ymm[r], want, "ymm{r} : {}", what());
        }
        assert_eq!(out.gpr, input.gpr, "registres généraux : {}", what());
        assert_eq!(out.flags, input.flags, "RFLAGS : {}", what());
    }
    runs as u64
}

/// Les champs de l'émulateur du titre (1.0.2.1) et les bords.
const TITLE_FIELDS: [(u8, u8); 10] = [
    (8, 0),
    (0x18, 0),
    (0x10, 0x10),
    (0x10, 0x30),
    (8, 8),
    (8, 0x10),
    (8, 0x18),
    (0, 0),
    (1, 63),
    (63, 1),
];

#[test]
fn verif_insertq_thunks_short() {
    if !cpu_has_avx() {
        eprintln!("verif: pas d'AVX, banc YMM indisponible");
        return;
    }
    let page = ExecPage::new(4096);
    let mut rng = Rng::new(3);
    let mut n = 0;
    for &(len, index) in &TITLE_FIELDS {
        for dst in 0..16 {
            for src in [0, 1, 2, 7, 8, 9, 15, dst] {
                n += check_insertq_thunk(&page, &mut rng, dst, src, len, index, 2);
            }
        }
    }
    for _ in 0..2_000 {
        let (dst, src) = (rng.below(16) as usize, rng.below(16) as usize);
        let (len, index) = (rng.next() as u8, rng.next() as u8);
        n += check_insertq_thunk(&page, &mut rng, dst, src, len, index, 1);
    }
    eprintln!("verif insertq thunks (court): {n} executions, 0 ecart");
}

/// Tous les champs (64 x 64 valeurs des 6 bits, puis les 65 536 octets
/// bruts), toutes les paires de registres, puis des millions de tirages.
#[test]
#[ignore = "verification longue : cargo test -p larp-loader -- --ignored --nocapture verif_long"]
fn verif_long_insertq_thunks() {
    assert!(cpu_has_avx(), "banc YMM");
    let page = ExecPage::new(4096);
    let mut rng = Rng::new(4);
    let mut n = 0u64;
    let mut thunks = 0u64;
    for len in 0..64u8 {
        for index in 0..64u8 {
            for dst in 0..16 {
                for src in 0..16 {
                    let k = check_insertq_thunk(&page, &mut rng, dst, src, len, index, 2);
                    thunks += u64::from(k > 0);
                    n += k;
                }
            }
        }
    }
    eprintln!("verif long insertq: champs 6 bits x 256 paires: {thunks} thunks, {n} executions");
    // Les bits 7:6 ignorés : le thunk d'un octet brut est celui de ses 6 bits.
    for len in 0..=255u8 {
        for index in 0..=255u8 {
            let (dst, src) = (rng.below(16) as usize, rng.below(16) as usize);
            assert_eq!(
                layout(dst, src, len, index).map(|s| s.bytes),
                layout(dst, src, len & 63, index & 63).map(|s| s.bytes),
                "octets bruts {len:#x} {index:#x}"
            );
            n += check_insertq_thunk(&page, &mut rng, dst, src, len, index, 1);
        }
    }
    eprintln!("verif long insertq: + octets bruts: {n} executions");
    for _ in 0..3_000_000 {
        let (dst, src) = (rng.below(16) as usize, rng.below(16) as usize);
        let (len, index) = (rng.next() as u8, rng.next() as u8);
        n += check_insertq_thunk(&page, &mut rng, dst, src, len, index, 3);
    }
    eprintln!("verif long insertq thunks: {n} executions au total, 0 ecart (graine {SEED:#x}^4)");
}

// ---------------------------------------------------------------------------
// extrq/insertq : le chemin d'exception (vraie #UD)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sse4a {
    ExtrqImm,
    ExtrqReg,
    InsertqImm,
    InsertqReg,
}

/// L'encodage, APM vol. 4 : EXTRQ xmm1, imm8, imm8 `66 0F 78 /0 ib ib` ;
/// EXTRQ xmm1, xmm2 `66 0F 79 /r` ; INSERTQ xmm1, xmm2, imm8, imm8
/// `F2 0F 78 /r ib ib` ; INSERTQ xmm1, xmm2 `F2 0F 79 /r` (xmm1 dans
/// ModRM.reg, xmm2 dans ModRM.rm ; la forme EXTRQ à immédiats a son
/// registre dans ModRM.rm). `rex` : 0 le préfixe REX seulement s'il faut,
/// 1 toujours, 2 avec REX.W (ignoré par ces instructions).
fn encode(kind: Sse4a, dst: u8, src: u8, len: u8, index: u8, rex: u8) -> Vec<u8> {
    let (prefix, op, reg, rm) = match kind {
        Sse4a::ExtrqImm => (0x66, 0x78, 0, dst),
        Sse4a::ExtrqReg => (0x66, 0x79, dst, src),
        Sse4a::InsertqImm => (0xF2, 0x78, dst, src),
        Sse4a::InsertqReg => (0xF2, 0x79, dst, src),
    };
    let mut b = vec![prefix];
    let bits = 0x40 | (reg >> 3) << 2 | rm >> 3 | if rex == 2 { 8 } else { 0 };
    if bits != 0x40 || rex != 0 {
        b.push(bits);
    }
    b.extend_from_slice(&[0x0F, op, 0xC0 | (reg & 7) << 3 | (rm & 7)]);
    if op == 0x78 {
        b.extend_from_slice(&[len, index]);
    }
    b
}

/// Exécute une `extrq`/`insertq` au hasard par une vraie `#UD` et compare.
/// Rend (défini par AMD ?, quadruple mot haut mis à 0 ?).
fn check_sse4a_ud(
    page: &ExecPage,
    rng: &mut Rng,
    kind: Sse4a,
    field: Option<(u8, u8)>,
) -> (bool, bool) {
    let dst = rng.below(16) as u8;
    let src = if kind == Sse4a::ExtrqImm {
        dst
    } else {
        rng.below(16) as u8
    };
    let (len, index) = field.unwrap_or((rng.next() as u8, rng.next() as u8));
    let rex = rng.below(3) as u8;
    let insn = encode(kind, dst, src, len, index, rex);
    let mut input = random_machine(rng, 0, false);
    let (d, s) = (usize::from(dst), usize::from(src));
    // Formes registre : le champ dans le registre source, ses autres bits au
    // hasard (ignorés) ; un champ choisi y est posé.
    let control_q = if kind == Sse4a::ExtrqReg { 0 } else { 1 };
    if matches!(kind, Sse4a::ExtrqReg | Sse4a::InsertqReg) && field.is_some() {
        let q = &mut input.ymm[s][control_q];
        *q = (*q & !0x3F3F) | u64::from(len & 63) | u64::from(index & 63) << 8;
    }
    let out = run_ud(page, &insn, &input);
    let what = || format!("{kind:?} {insn:02x?} (xmm{dst}, xmm{src}), entree {input:x?}");
    check_frame(&out, &what);
    let (len, index) = match kind {
        Sse4a::ExtrqImm | Sse4a::InsertqImm => (len, index),
        Sse4a::ExtrqReg | Sse4a::InsertqReg => {
            let c = input.ymm[s][control_q];
            (c as u8, (c >> 8) as u8)
        }
    };
    let (low, defined) = match kind {
        Sse4a::ExtrqImm | Sse4a::ExtrqReg => want_extrq(input.ymm[d][0], len, index),
        Sse4a::InsertqImm | Sse4a::InsertqReg => {
            want_insertq(input.ymm[d][0], input.ymm[s][0], len, index)
        }
    };
    let zeroed = out.ymm[d][1] == 0;
    for r in 0..16 {
        if r == d {
            assert_eq!(out.ymm[r][0], low, "bas de xmm{r} : {}", what());
            // AMD : indéfini. La couche : 0 (console_insn::emulate) ; un hôte
            // SSE4a donne ce que fait le processeur.
            if !cpu_has_sse4a() {
                assert!(zeroed, "haut de xmm{r} non nul : {}", what());
            }
            assert_eq!(
                out.ymm[r][2..],
                input.ymm[r][2..],
                "ymm{r}[255:128] : {}",
                what()
            );
        } else {
            assert_eq!(out.ymm[r], input.ymm[r], "ymm{r} : {}", what());
        }
    }
    assert_eq!(out.gpr, input.gpr, "registres généraux : {}", what());
    assert_eq!(out.flags, input.flags, "RFLAGS : {}", what());
    (defined, zeroed)
}

const SSE4A_KINDS: [Sse4a; 4] = [
    Sse4a::ExtrqImm,
    Sse4a::ExtrqReg,
    Sse4a::InsertqImm,
    Sse4a::InsertqReg,
];

#[test]
fn verif_sse4a_exceptions_short() {
    if !cpu_has_avx() {
        return;
    }
    host();
    let page = ud_page();
    let mut rng = Rng::new(5);
    let (mut n, mut defined) = (0u64, 0u64);
    for kind in SSE4A_KINDS {
        for &f in &TITLE_FIELDS {
            for _ in 0..8 {
                defined += u64::from(check_sse4a_ud(&page, &mut rng, kind, Some(f)).0);
                n += 1;
            }
        }
        for _ in 0..250 {
            defined += u64::from(check_sse4a_ud(&page, &mut rng, kind, None).0);
            n += 1;
        }
    }
    eprintln!(
        "verif extrq/insertq par #UD (court): {n} executions ({defined} definies par AMD), 0 ecart"
    );
}

#[test]
#[ignore = "verification longue : cargo test -p larp-loader -- --ignored --nocapture verif_long"]
fn verif_long_sse4a_exceptions() {
    assert!(cpu_has_avx(), "banc YMM");
    host();
    let page = ud_page();
    let mut rng = Rng::new(6);
    let (mut n, mut defined) = (0u64, 0u64);
    // Tous les champs de 6 bits, pour chaque forme.
    for kind in SSE4A_KINDS {
        for len in 0..64u8 {
            for index in 0..64u8 {
                for _ in 0..2 {
                    // Les bits 7:6 des immédiats au hasard (ignorés).
                    let hi = (rng.next() as u8 & 0xC0, rng.next() as u8 & 0xC0);
                    let f = (len | hi.0, index | hi.1);
                    defined += u64::from(check_sse4a_ud(&page, &mut rng, kind, Some(f)).0);
                    n += 1;
                }
            }
        }
    }
    eprintln!("verif long extrq/insertq #UD: tous les champs: {n} executions");
    for i in 0..3_000_000u64 {
        let kind = SSE4A_KINDS[(i % 4) as usize];
        // Une fois sur deux un champ défini, pour ne pas laisser la moitié
        // des tirages aux champs indéfinis.
        let field = (rng.below(2) == 0).then(|| {
            loop {
                let (l, x) = (rng.next() as u8, rng.next() as u8);
                if ref_field(l, x).is_some() {
                    break (l, x);
                }
            }
        });
        defined += u64::from(check_sse4a_ud(&page, &mut rng, kind, field).0);
        n += 1;
    }
    eprintln!(
        "verif long extrq/insertq par #UD: {n} executions ({defined} definies par AMD), 0 ecart (graine {SEED:#x}^6)"
    );
}

// ---------------------------------------------------------------------------
// Une lecture déchirée d'un site en cours de réécriture
// ---------------------------------------------------------------------------

/// Un fil qui a fait `#UD` sur l'`insertq` d'un site pendant qu'un autre le
/// remplace par l'appel de son thunk lit les octets du site sans atomicité
/// (`emulate` les copie) : s'il en lit une partie avant le compare-échange
/// et le reste après, le mélange se décode encore en `insertq`... avec
/// d'autres immédiats. `emulate` l'émulerait alors avec un autre champ : une
/// corruption silencieuse de xmm<dst>, sans trace. La correction : un site
/// marqué comme remplacé n'est jamais émulé, le fil le reprend (il exécute
/// l'appel).
#[test]
fn verif_torn_read_of_a_site_being_patched_is_resumed_not_emulated() {
    // insertq xmm1, xmm2, 8, 0x18 (le site du titre de `insertq_cost`).
    let old = [0xF2u8, 0x0F, 0x78, 0xCA, 0x08, 0x18];
    let new = site_bytes(0x1234_5678, 6).expect("6 octets");
    let mut wrong = Vec::new();
    for k in 1..6 {
        let mut mix = old;
        mix[k..].copy_from_slice(&new[k..6]);
        if let Some(Op::Insertq {
            dst: 1,
            src: 2,
            field: Field::Immediate { len, index },
        }) = classify(&mix, 0x1000).op
            && (len, index) != (8, 0x18)
        {
            wrong.push((k, len, index));
        }
    }
    // Coupé après 4 ou 5 octets : `F2 0F 78 CA 12 90` ou `F2 0F 78 CA 08 90`,
    // insertq xmm1, xmm2 avec un autre champ, quel que soit le rel32.
    assert!(wrong.contains(&(4, 0x12, 0x90)), "{wrong:x?}");
    assert!(wrong.contains(&(5, 0x08, 0x90)), "{wrong:x?}");

    // Le gestionnaire, sur le site tel qu'un fil le lirait (coupé après 4
    // octets), une fois le site marqué comme remplacé (ce que `replace_with`
    // fait juste avant son compare-échange) : il doit reprendre le fil au
    // même endroit, sans toucher aux registres.
    host();
    let page = ExecPage::new(4096);
    let mut mix = old;
    mix[4..].copy_from_slice(&new[4..6]);
    let at = page.load(0, &[&mix[..], &[0xC3]].concat());
    assert!(super::insertq_thunk::mark_patched(at));
    // SAFETY: un contexte nul, sauf RIP et deux registres XMM.
    let mut ctx: CONTEXT = unsafe { std::mem::zeroed() };
    ctx.Rip = at;
    // SAFETY: le contexte porte les registres XMM.
    unsafe {
        let xmm = &mut ctx.Anonymous.FltSave.XmmRegisters;
        xmm[1].Low = 0x0123_4567_89AB_CDEF;
        xmm[1].High = 0x5555;
        xmm[2].Low = 0xFEDC_BA98_7654_3210u64;
    }
    // SAFETY: `ctx` est un contexte complet ; RIP pointe sur nos octets.
    let r = unsafe { super::emulate(&mut ctx) };
    // SAFETY: comme au-dessus.
    let x1 = unsafe { ctx.Anonymous.FltSave.XmmRegisters[1] };
    assert_eq!(
        (r, ctx.Rip, x1.Low, x1.High as u64),
        (-1, at, 0x0123_4567_89AB_CDEF, 0x5555),
        "un site marqué comme remplacé est repris, jamais émulé avec des octets mélangés"
    );
}

// ---------------------------------------------------------------------------
// clzero : la boucle de mise à zéro, ses thunks, sa réécriture, son émulation
// ---------------------------------------------------------------------------

/// La boucle du titre, `clzero ; add rax, 40h ; cmp rax, r<limit> ; jb`,
/// dans chacun des encodages que `classify` reconnaît : `add` en `83 /0 ib`,
/// `05 id` ou `81 /0 id` ; `cmp` en `39 /r` ou `3B /r` ; `jb` en `72 cb` ou
/// `0F 82 cd` (de 12 à 21 octets). `form` 0 : celle du titre, en 12 octets.
fn zero_loop_bytes(limit: u8, form: u8) -> Vec<u8> {
    let mut b = vec![0x0F, 0x01, 0xFC];
    b.extend_from_slice(match form % 3 {
        0 => &[0x48, 0x83, 0xC0, 0x40][..],
        1 => &[0x48, 0x05, 0x40, 0, 0, 0],
        _ => &[0x48, 0x81, 0xC0, 0x40, 0, 0, 0],
    });
    if (form / 3).is_multiple_of(2) {
        b.extend_from_slice(&[0x48 | (limit >> 3) << 2, 0x39, 0xC0 | (limit & 7) << 3]);
    } else {
        b.extend_from_slice(&[0x48 | limit >> 3, 0x3B, 0xC0 | (limit & 7)]);
    }
    if form / 6 == 0 {
        let rel = -(b.len() as i8 + 2);
        b.extend_from_slice(&[0x72, rel as u8]);
    } else {
        let rel = -(b.len() as i32 + 6);
        b.extend_from_slice(&[0x0F, 0x82]);
        b.extend_from_slice(&rel.to_le_bytes());
    }
    b
}

/// APM vol. 3, CLZERO : « Clears the cache line specified by the logical
/// address in rAX by writing a zero to every byte in the line », la ligne
/// de 64 octets qui contient rAX ; aucun drapeau. La boucle exécutée pas à
/// pas sur une copie de la mémoire : rend RAX à la fin.
fn ref_zero_loop(shadow: &mut [u8], base: u64, rax: u64, limit: u64) -> u64 {
    let mut rax = rax;
    loop {
        let line = rax & !63;
        let off = (line - base) as usize;
        shadow[off..off + 64].fill(0);
        rax = rax.wrapping_add(64);
        if rax >= limit {
            return rax;
        }
    }
}

struct ZeroRig {
    /// Les thunks (page 0), leurs compteurs (page 1 si `stats`), le code (pages 2-3).
    block: ExecPage,
    buf: usize,
    buf_len: usize,
}

impl ZeroRig {
    fn new(stats: bool) -> ZeroRig {
        let block = ExecPage::new(4 * 4096);
        super::emit_zero_thunks(block.at as *mut u8, stats).expect("thunks");
        let buf_len = 1 << 20;
        // SAFETY: une allocation neuve.
        let buf = unsafe {
            VirtualAlloc(
                std::ptr::null(),
                buf_len,
                MEM_COMMIT | MEM_RESERVE,
                PAGE_READWRITE,
            )
        } as usize;
        assert_ne!(buf, 0);
        ZeroRig {
            block,
            buf,
            buf_len,
        }
    }

    fn thunk(&self, limit: u8) -> u64 {
        (self.block.at + usize::from(limit) * super::ZERO_THUNK_SIZE) as u64
    }
}

/// Trois façons d'exécuter la boucle, toutes comparées au modèle.
#[derive(Clone, Copy, Debug)]
enum ZeroWay {
    /// Le thunk appelé directement.
    Thunk,
    /// Le site tel que `patch_zero_loop_sites` le réécrit au chargement.
    PatchedSite,
    /// La boucle d'origine, par `#UD` et l'émulation de la boucle entière.
    Emulated,
}

fn check_zero_loop(rig: &ZeroRig, rng: &mut Rng, way: ZeroWay, limit_reg: u8) {
    let form = if rng.below(2) == 0 {
        0
    } else {
        rng.below(12) as u8
    };
    // Le départ : aligné sur 64 une fois sur deux (chemin rapide du thunk),
    // sinon n'importe où (chemin froid : vraie `clzero`, donc `#UD`).
    let mut start = rig.buf as u64 + 8192 + rng.below((rig.buf_len - 65536) as u64);
    if rng.below(2) == 0 {
        start &= !63;
    }
    let span = match rng.below(4) {
        0 => rng.below(64) as i64 - 32,
        1 => rng.below(64 * 4) as i64,
        _ => rng.below(64 * 48) as i64,
    };
    let limit = (start as i64 + span) as u64;
    let lo = (start & !63) - 256;
    let hi = start.max(limit) + 320;
    let fill = rng.next() as u8 | 1;
    let region = (lo - rig.buf as u64) as usize..(hi - rig.buf as u64) as usize;
    // SAFETY: dans le tampon.
    let mem = unsafe { std::slice::from_raw_parts_mut(rig.buf as *mut u8, rig.buf_len) };
    mem[region.clone()].fill(fill);
    let mut shadow = mem[region.clone()].to_vec();
    let rax_end = ref_zero_loop(&mut shadow, lo, start, limit);

    let target = match way {
        ZeroWay::Thunk => rig.thunk(limit_reg),
        ZeroWay::PatchedSite => {
            let mut code = zero_loop_bytes(limit_reg, form);
            let len = code.len();
            code.push(0xC3);
            let at = rig.block.at + 2 * 4096;
            let sites = super::find_zero_loops(&code, at);
            assert_eq!(sites, vec![(0, len, limit_reg)], "forme {form}");
            super::patch_zero_loop_sites(&mut code, at, rig.block.at, &sites).expect("réécrit");
            assert_eq!(code[0], 0xE8);
            rig.block.load(2 * 4096, &code)
        }
        ZeroWay::Emulated => {
            let mut code = zero_loop_bytes(limit_reg, form);
            code.push(0xC3);
            rig.block.load(3 * 4096, &code)
        }
    };
    let mut input = random_machine(rng, target, false);
    input.gpr[0] = start;
    input.gpr[usize::from(limit_reg)] = limit;
    let out = run(&input);
    // SAFETY: le tampon, relu après l'exécution.
    let mem = unsafe { std::slice::from_raw_parts(rig.buf as *const u8, rig.buf_len) };
    let what = || format!("{way:?} forme {form} r{limit_reg} rax {start:#x} limite {limit:#x}");
    check_frame(&out, &what);
    let mut want = input.gpr;
    want[0] = rax_end;
    assert_eq!(out.gpr, want, "registres généraux : {}", what());
    // Les drapeaux : ceux du dernier `cmp rax, limite`, le reste inchangé.
    assert_eq!(
        out.flags,
        (input.flags & !ARITH) | native_cmp_flags(rax_end, limit),
        "RFLAGS : {}",
        what()
    );
    assert_eq!(out.ymm, input.ymm, "YMM : {}", what());
    if mem[region.clone()] != shadow[..] {
        let first = mem[region.clone()]
            .iter()
            .zip(&shadow)
            .position(|(a, b)| a != b);
        panic!(
            "mémoire : {} (premier écart à +{first:?} de {lo:#x})",
            what()
        );
    }
}

fn zero_limit_regs() -> impl Iterator<Item = u8> {
    (1..16u8).filter(|&r| r != 4)
}

#[test]
fn verif_clzero_loops_short() {
    if !cpu_has_avx() {
        return;
    }
    host();
    let mut rng = Rng::new(7);
    let mut n = 0u64;
    for stats in [false, true] {
        let rig = ZeroRig::new(stats);
        for way in [ZeroWay::Thunk, ZeroWay::PatchedSite, ZeroWay::Emulated] {
            for r in zero_limit_regs() {
                for _ in 0..6 {
                    check_zero_loop(&rig, &mut rng, way, r);
                    n += 1;
                }
            }
        }
    }
    eprintln!("verif boucles clzero (court): {n} executions, 0 ecart");
}

#[test]
#[ignore = "verification longue : cargo test -p larp-loader -- --ignored --nocapture verif_long"]
fn verif_long_clzero_loops() {
    assert!(cpu_has_avx(), "banc YMM");
    host();
    let mut rng = Rng::new(8);
    let mut n = 0u64;
    for stats in [false, true] {
        let rig = ZeroRig::new(stats);
        for way in [ZeroWay::Thunk, ZeroWay::PatchedSite, ZeroWay::Emulated] {
            for r in zero_limit_regs() {
                for _ in 0..15_000 {
                    check_zero_loop(&rig, &mut rng, way, r);
                    n += 1;
                }
            }
        }
    }
    eprintln!("verif long boucles clzero: {n} executions, 0 ecart (graine {SEED:#x}^8)");
}

/// `clzero` seule (pas dans la boucle), par `#UD`, et sa forme à adresse de
/// 32 bits (`67`, l'adresse est EAX) quand une page sous 4 Gio se trouve.
fn check_single_clzero(page: &ExecPage, rng: &mut Rng, buf: usize, buf_len: usize, addr32: bool) {
    let rax_addr = buf as u64 + 64 + rng.below((buf_len - 128) as u64);
    // SAFETY: le tampon alloué par l'appelant.
    let mem = unsafe { std::slice::from_raw_parts_mut(buf as *mut u8, buf_len) };
    let fill = rng.next() as u8 | 1;
    mem.fill(fill);
    let mut shadow = mem.to_vec();
    let line = ((rax_addr & !63) - buf as u64) as usize;
    shadow[line..line + 64].fill(0);
    let mut input = random_machine(rng, 0, false);
    input.gpr[0] = if addr32 {
        rax_addr | (rng.next() << 32)
    } else {
        rax_addr
    };
    let insn: &[u8] = if addr32 {
        &[0x67, 0x0F, 0x01, 0xFC]
    } else {
        &[0x0F, 0x01, 0xFC]
    };
    let out = run_ud(page, insn, &input);
    // SAFETY: le tampon, relu après l'exécution.
    let mem = unsafe { std::slice::from_raw_parts(buf as *const u8, buf_len) };
    let what = || {
        format!(
            "clzero{} rax {:#x}",
            if addr32 { "d" } else { "" },
            input.gpr[0]
        )
    };
    check_frame(&out, &what);
    assert_eq!(out.gpr, input.gpr, "registres : {}", what());
    assert_eq!(out.flags, input.flags, "RFLAGS : {}", what());
    assert_eq!(out.ymm, input.ymm, "YMM : {}", what());
    assert!(mem[..] == shadow[..], "mémoire : {}", what());
}

#[test]
fn verif_single_clzero_by_exception() {
    if !cpu_has_avx() {
        return;
    }
    host();
    let page = ud_page();
    let mut rng = Rng::new(9);
    let len = 64 * 1024;
    // SAFETY: allocation neuve.
    let buf = unsafe {
        VirtualAlloc(
            std::ptr::null(),
            len,
            MEM_COMMIT | MEM_RESERVE,
            PAGE_READWRITE,
        )
    } as usize;
    assert_ne!(buf, 0);
    for _ in 0..300 {
        check_single_clzero(&page, &mut rng, buf, len, false);
    }
    // Une page sous 4 Gio pour la forme `67` (EAX).
    let low = [
        0x3000_0000usize,
        0x5000_0000,
        0x7000_0000,
        0x1_0000_0000 - 0x10_0000,
    ]
    .into_iter()
    .find_map(|hint| {
        // SAFETY: allocation neuve à une adresse demandée, ou nulle.
        let p = unsafe { VirtualAlloc(hint as _, len, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) }
            as usize;
        (p != 0 && p + len <= 1 << 32).then_some(p)
    });
    match low {
        Some(low) => {
            for _ in 0..300 {
                check_single_clzero(&page, &mut rng, low, len, true);
            }
            eprintln!("verif clzero seule par #UD: 600 executions (dont 300 clzerod), 0 ecart");
        }
        None => eprintln!(
            "verif clzero seule par #UD: 300 executions ; clzerod non testee (pas de page sous 4 Gio)"
        ),
    }
}

// ---------------------------------------------------------------------------
// monitorx / mwaitx (et rdpru) : la réécriture et l'émulation
// ---------------------------------------------------------------------------

/// APM vol. 3 : MONITORX arme la surveillance d'une plage (RAX, ECX
/// extensions = 0, EDX indices ignorés), « rFLAGS Affected: None » ; MWAITX
/// « has the same effect on architectural state as the NOP instruction ».
/// Le modèle architectural des deux : rien ne change, sauf RIP. Les octets
/// qui les remplacent (`nop dword [rax]`, `pause ; nop`) et leur émulation
/// doivent tout garder ; `nop [rax]` ne lit pas la mémoire (RAX invalide).
fn check_wait(page: &ExecPage, rng: &mut Rng, insn: &[u8], by_exception: bool) {
    let mut input = random_machine(rng, 0, !by_exception);
    match rng.below(3) {
        0 => input.gpr[0] = 0,
        1 => input.gpr[0] = 0xDEAD_0000_0000_0000,
        _ => {}
    }
    if insn == [0x0F, 0x01, 0xFA] {
        input.gpr[1] &= 0xFFFF_FFFF_0000_0000;
    }
    if insn == [0x0F, 0x01, 0xFB] {
        input.gpr[1] = (input.gpr[1] & 0xFFFF_FFFF_0000_0000) | rng.below(4);
    }
    let out = if by_exception {
        run_ud(page, insn, &input)
    } else {
        let mut code = insn.to_vec();
        code.push(0xC3);
        let mut m = input;
        m.target = page.load(0, &code);
        run(&m)
    };
    let what = || format!("{insn:02x?} entree {input:x?}");
    check_frame(&out, &what);
    assert_eq!(out.gpr, input.gpr, "registres : {}", what());
    assert_eq!(out.flags, input.flags, "RFLAGS : {}", what());
    assert_eq!(out.ymm, input.ymm, "YMM : {}", what());
}

#[test]
fn verif_waits_patched_and_emulated() {
    if !cpu_has_avx() {
        return;
    }
    host();
    let mut rng = Rng::new(10);
    let native = ExecPage::new(4096);
    let mut n = 0u64;
    for _ in 0..5_000 {
        check_wait(
            &native,
            &mut rng,
            &super::wait_patch::MONITORX_PATCHED,
            false,
        );
        check_wait(&native, &mut rng, &super::wait_patch::MWAITX_PATCHED, false);
        n += 2;
    }
    let page = ud_page();
    for _ in 0..1_000 {
        check_wait(&page, &mut rng, &super::wait_patch::MONITORX, true);
        check_wait(&page, &mut rng, &super::wait_patch::MWAITX, true);
        n += 2;
    }
    eprintln!("verif monitorx/mwaitx (reecrits et par #UD): {n} executions, 0 ecart");
}

/// Toutes les lectures possibles d'un site d'attente pendant sa réécriture
/// (chaque octet ancien ou nouveau) : aucune ne se décode en une
/// instruction de la couche qui agirait sur les données.
#[test]
fn verif_torn_reads_of_wait_sites_decode_to_nothing_that_acts() {
    use super::wait_patch::{MONITORX, MONITORX_PATCHED, MWAITX, MWAITX_PATCHED};
    for (old, new) in [(MONITORX, MONITORX_PATCHED), (MWAITX, MWAITX_PATCHED)] {
        for mask in 0..8u8 {
            let mut b = [0u8; 16];
            for i in 0..3 {
                b[i] = if mask & 1 << i != 0 { new[i] } else { old[i] };
            }
            b[3] = 0xC3;
            let op = classify(&b, 0x1000).op;
            assert!(
                matches!(
                    op,
                    None | Some(Op::Monitorx | Op::Mwaitx | Op::Patched { .. })
                ),
                "{b:02x?} -> {op:?}"
            );
        }
    }
}

/// `rdpru` par `#UD` (ECX 0 MPERF, 1 APERF : le compteur de performance de
/// Windows ; autre : 0) : EDX:EAX, les moitiés hautes de RAX et RDX à 0
/// (écriture de 32 bits), le reste inchangé.
#[test]
fn verif_rdpru_by_exception() {
    if !cpu_has_avx() {
        return;
    }
    host();
    let page = ud_page();
    let mut rng = Rng::new(11);
    for i in 0..500 {
        let mut input = random_machine(&mut rng, 0, false);
        input.gpr[1] = (input.gpr[1] & 0xFFFF_FFFF_0000_0000) | (i % 4);
        let out = run_ud(&page, &[0x0F, 0x01, 0xFD], &input);
        let what = || format!("rdpru ecx {}", i % 4);
        check_frame(&out, &what);
        let value = out.gpr[2] << 32 | out.gpr[0];
        assert!(out.gpr[0] >> 32 == 0 && out.gpr[2] >> 32 == 0, "{}", what());
        if i % 4 >= 2 {
            assert_eq!(value, 0, "{}", what());
        } else {
            assert_ne!(value, 0, "{}", what());
        }
        let mut want = input.gpr;
        want[0] = out.gpr[0];
        want[2] = out.gpr[2];
        assert_eq!(out.gpr, want, "{}", what());
        assert_eq!(out.flags, input.flags, "{}", what());
        assert_eq!(out.ymm, input.ymm, "{}", what());
    }
    eprintln!("verif rdpru par #UD: 500 executions, 0 ecart");
}

// ---------------------------------------------------------------------------
// movntss / movntsd
// ---------------------------------------------------------------------------

/// APM vol. 4 : MOVNTSS mem32, xmm `F3 0F 2B /r` et MOVNTSD mem64, xmm
/// `F2 0F 2B /r` copient les 32 ou 64 bits bas du registre en mémoire (un
/// magasin non temporel, « rFLAGS Affected: None ») : une copie de bits, NaN
/// et dénormaux compris. Rend ce que la couche en fait : `None` tant qu'elle
/// ne les reconnaît pas (une `#UD` dans le titre serait alors fatale).
#[test]
fn verif_movnt_scalars() {
    let ss = classify(&[0xF3, 0x0F, 0x2B, 0x02, 0xC3], 0x1000).op;
    let sd = classify(&[0xF2, 0x0F, 0x2B, 0x02, 0xC3], 0x1000).op;
    eprintln!(
        "verif movntss/movntsd: reconnues par la couche: {:?} {:?}",
        ss, sd
    );
    if ss.is_none() || sd.is_none() {
        // Pas encore gérées (jlvi-v0.1) : rien à exécuter.
        return;
    }
    if !cpu_has_avx() {
        return;
    }
    host();
    let page = ud_page();
    let mut rng = Rng::new(12);
    for i in 0..2_000 {
        let reg = rng.below(16) as u8;
        let sd = i % 2 == 1;
        let rex = 0x40 | (reg >> 3) << 2;
        let mut insn = vec![if sd { 0xF2 } else { 0xF3 }];
        if rex != 0x40 {
            insn.push(rex);
        }
        // movnts[sd] [rdx], xmm<reg>
        insn.extend_from_slice(&[0x0F, 0x2B, (reg & 7) << 3 | 2]);
        let fill = rng.next();
        let mut cell = [fill; 4];
        let mut input = random_machine(&mut rng, 0, false);
        input.gpr[2] = cell.as_mut_ptr() as u64 + 8;
        let out = run_ud(&page, &insn, &input);
        let what = || format!("{insn:02x?}");
        check_frame(&out, &what);
        let v = input.ymm[usize::from(reg)][0];
        let want = if sd {
            v
        } else {
            (fill & !0xFFFF_FFFF) | (v & 0xFFFF_FFFF)
        };
        assert_eq!(cell, [fill, want, fill, fill], "mémoire : {}", what());
        assert_eq!(out.gpr, input.gpr, "{}", what());
        assert_eq!(out.flags, input.flags, "{}", what());
        assert_eq!(out.ymm, input.ymm, "{}", what());
    }
    eprintln!("verif movntss/movntsd par #UD: 2000 executions, 0 ecart");
}

// ---------------------------------------------------------------------------
// La réécriture en place, pour de vrai : des sites dans le code d'une image
// ---------------------------------------------------------------------------

/// Des sites `insertq ; ret` dans le code de l'exécutable de test (une image,
/// `MEM_IMAGE` en `PAGE_EXECUTE_READ`, comme le titre), à divers alignements :
/// le premier fil qui fait `#UD` sur l'un le remplace par l'appel de son
/// thunk (`insertq_thunk::patch`) pendant que d'autres l'exécutent.
macro_rules! image_sites {
    ($($name:ident = $pad:literal : [$($b:literal),*];)*) => {
        core::arch::global_asm!($(
            ".p2align 4",
            concat!(".skip ", $pad, ", 0xcc"),
            concat!(".globl ", stringify!($name)),
            concat!(stringify!($name), ":"),
            concat!(".byte ", $(stringify!($b), ", ",)* "0xc3"),
        )*);
        unsafe extern "C" {
            $(fn $name();)*
        }
    };
}

image_sites! {
    jlvi_verif_a0 = 0: [0xF2, 0x0F, 0x78, 0xCA, 0x08, 0x18];
    jlvi_verif_a1 = 2: [0xF2, 0x0F, 0x78, 0xC9, 0x10, 0x10];
    jlvi_verif_a2 = 5: [0xF2, 0x0F, 0x78, 0xD3, 0x18, 0x00];
    jlvi_verif_a3 = 9: [0xF2, 0x45, 0x0F, 0x78, 0xC1, 0x10, 0x30];
    jlvi_verif_a4 = 10: [0xF2, 0x41, 0x0F, 0x78, 0xFF, 0x08, 0x08];
    jlvi_verif_a5 = 1: [0xF2, 0x44, 0x0F, 0x78, 0xF0, 0x00, 0x00];
    jlvi_verif_a6 = 8: [0xF2, 0x0F, 0x78, 0xE5, 0x01, 0x3F];
    jlvi_verif_a7 = 12: [0xF2, 0x0F, 0x78, 0xC2, 0x3F, 0x01];
    jlvi_verif_a8 = 4: [0xF2, 0x0F, 0x78, 0xCA, 0x20, 0x30];
    jlvi_verif_a9 = 3: [0xF2, 0x0F, 0x78, 0xCA, 0xC8, 0xD8];
    jlvi_verif_a10 = 7: [0xF2, 0x4D, 0x0F, 0x78, 0xFE, 0x18, 0x28];
    jlvi_verif_a11 = 0: [0xF2, 0x0F, 0x78, 0xC0, 0x08, 0x00];
    jlvi_verif_a12 = 6: [0xF2, 0x0F, 0x78, 0xCA, 0x10, 0x00];
    jlvi_verif_a13 = 11: [0xF2, 0x0F, 0x78, 0xDC, 0x08, 0x10];
    jlvi_verif_a14 = 2: [0xF2, 0x45, 0x0F, 0x78, 0xD3, 0x08, 0x08];
    jlvi_verif_a15 = 1: [0xF2, 0x0F, 0x78, 0xCA, 0x40, 0x40];
    jlvi_verif_b0 = 0: [0xF2, 0x0F, 0x78, 0xCA, 0x08, 0x00];
    jlvi_verif_b1 = 1: [0xF2, 0x0F, 0x78, 0xCA, 0x18, 0x00];
    jlvi_verif_b2 = 2: [0xF2, 0x0F, 0x78, 0xCA, 0x10, 0x10];
    jlvi_verif_b3 = 3: [0xF2, 0x0F, 0x78, 0xCA, 0x10, 0x30];
    jlvi_verif_b4 = 4: [0xF2, 0x0F, 0x78, 0xCA, 0x08, 0x08];
    jlvi_verif_b5 = 5: [0xF2, 0x0F, 0x78, 0xCA, 0x08, 0x10];
    jlvi_verif_b6 = 6: [0xF2, 0x0F, 0x78, 0xC9, 0x08, 0x18];
    jlvi_verif_b7 = 7: [0xF2, 0x44, 0x0F, 0x78, 0xC2, 0x20, 0x20];
    jlvi_verif_b8 = 8: [0xF2, 0x41, 0x0F, 0x78, 0xCF, 0x30, 0x00];
    jlvi_verif_b9 = 9: [0xF2, 0x45, 0x0F, 0x78, 0xFF, 0x01, 0x00];
    jlvi_verif_b10 = 0: [0xF2, 0x0F, 0x78, 0xD1, 0x02, 0x3E];
    jlvi_verif_b11 = 3: [0xF2, 0x44, 0x0F, 0x78, 0xEB, 0x00, 0x00];
    jlvi_verif_b12 = 6: [0xF2, 0x0F, 0x78, 0xFE, 0x07, 0x39];
    jlvi_verif_b13 = 9: [0xF2, 0x41, 0x0F, 0x78, 0xC8, 0x18, 0x08];
    jlvi_verif_b14 = 10: [0xF2, 0x0F, 0x78, 0xCA, 0x08, 0x18];
    jlvi_verif_b15 = 13: [0xF2, 0x0F, 0x78, 0xCA, 0x08, 0x18];
}

/// L'adresse d'un site (au travers d'un éventuel saut d'une table de liens
/// incrémentiels).
fn site_address(f: unsafe extern "C" fn()) -> u64 {
    let mut at = f as usize as u64;
    // SAFETY: le code de l'exécutable de test.
    if unsafe { *(at as *const u8) } == 0xE9 {
        let rel = unsafe { (at as *const u8).add(1).cast::<i32>().read_unaligned() };
        at = (at as i64 + 5 + i64::from(rel)) as u64;
    }
    at
}

/// Ce que dit le décodeur de la couche du site d'origine : registres, champ,
/// longueur ; et si `insertq_thunk::patch` peut le remplacer (6 ou 7 octets
/// dans 8 ou 16 octets alignés, champ défini).
fn describe(bytes: &[u8], at: u64) -> (usize, usize, u8, u8, usize, bool) {
    let d = classify(bytes, at);
    let Some(Op::Insertq {
        dst,
        src,
        field: Field::Immediate { len, index },
    }) = d.op
    else {
        panic!(
            "{bytes:02x?} : pas une insertq à immédiats pour la couche ({:?})",
            d.op
        );
    };
    let n = (d.next - at) as usize;
    let fits = [8u64, 16]
        .iter()
        .any(|&w| at + n as u64 <= (at & !(w - 1)) + w);
    (
        dst,
        src,
        len,
        index,
        n,
        fits && matches!(n, 6 | 7) && ref_field(len, index).is_some(),
    )
}

/// Le déroulage (`RtlVirtualUnwind`) depuis chaque instruction du thunk
/// placé à `thunk` retrouve l'appelant : RIP = l'adresse de retour, RSP = sa
/// valeur avant l'appel.
fn check_unwind(thunk: u64, code_len: usize) {
    use windows_sys::Win32::System::Diagnostics::Debug::{
        RtlLookupFunctionEntry, RtlVirtualUnwind,
    };
    // SAFETY: le thunk placé, lisible.
    let code = unsafe { std::slice::from_raw_parts(thunk as *const u8, code_len) };
    let mut decoder = iced_x86::Decoder::with_ip(64, code, thunk, iced_x86::DecoderOptions::NONE);
    let ret = thunk + code_len as u64 - 1;
    let mut stack = vec![0u64; 64];
    let caller_rsp = stack.as_mut_ptr() as u64 + 8 * 32;
    let back = 0x7FF0_1234_5678u64;
    while decoder.can_decode() {
        let pc = decoder.ip();
        let _ = decoder.decode();
        // Avant le prologue et au `ret`, RSP est juste sous l'adresse de
        // retour ; entre les deux, 16 octets plus bas. Elle est toujours en
        // [RSP de l'appelant - 8].
        let rsp = if pc == thunk || pc == ret {
            caller_rsp - 8
        } else {
            caller_rsp - 24
        };
        stack.fill(0);
        stack[31] = back;
        let mut base = 0u64;
        // SAFETY: une recherche dans les tables enregistrées.
        let entry = unsafe { RtlLookupFunctionEntry(pc, &mut base, std::ptr::null_mut()) };
        assert!(!entry.is_null(), "pas de données de déroulage pour {pc:#x}");
        // SAFETY: un contexte nul, sauf RIP et RSP.
        let mut ctx: CONTEXT = unsafe { std::mem::zeroed() };
        ctx.Rip = pc;
        ctx.Rsp = rsp;
        let mut data = std::ptr::null_mut();
        let mut frame = 0u64;
        // SAFETY: l'entrée trouvée, une pile qui vit le temps de l'appel.
        unsafe {
            RtlVirtualUnwind(
                0,
                base,
                pc,
                entry,
                &mut ctx,
                &mut data,
                &mut frame,
                std::ptr::null_mut(),
            );
        }
        assert_eq!(
            (ctx.Rip, ctx.Rsp),
            (back, caller_rsp),
            "déroulage depuis +{:#x} du thunk",
            pc - thunk
        );
    }
}

/// Lance `threads` fils sur chaque site, ensemble (barrière), chacun
/// l'exécutant `iters` fois sur des états au hasard ; puis vérifie ce qui est
/// écrit au site et au thunk, et le déroulage. Rend (exécutions, sites
/// remplacés).
fn race_image_sites(
    sites: &[unsafe extern "C" fn()],
    threads: usize,
    iters: usize,
    salt: u64,
) -> (u64, u64) {
    host();
    assert!(!cpu_has_sse4a(), "un hôte SSE4a ne fait pas de #UD");
    let mut runs = 0u64;
    let mut patched = 0u64;
    for (k, &f) in sites.iter().enumerate() {
        let at = site_address(f);
        // SAFETY: le code de l'exécutable de test.
        let before: [u8; 8] = unsafe { (at as *const [u8; 8]).read_unaligned() };
        let (dst, src, len, index, n, patchable) = describe(&before, at);
        let barrier = std::sync::Arc::new(std::sync::Barrier::new(threads));
        let workers: Vec<_> = (0..threads)
            .map(|t| {
                let barrier = barrier.clone();
                std::thread::spawn(move || {
                    let mut rng = Rng::new(salt ^ (k as u64) << 16 ^ t as u64);
                    barrier.wait();
                    for _ in 0..iters {
                        let input = random_machine(&mut rng, at, false);
                        let out = run(&input);
                        let what = || format!("site {k} {before:02x?} fil {t}");
                        check_frame(&out, &what);
                        let (low, _) =
                            want_insertq(input.ymm[dst][0], input.ymm[src][0], len, index);
                        for r in 0..16 {
                            let want = if r == dst {
                                [low, 0, input.ymm[r][2], input.ymm[r][3]]
                            } else {
                                input.ymm[r]
                            };
                            assert_eq!(out.ymm[r], want, "ymm{r} : {}", what());
                        }
                        assert_eq!(out.gpr, input.gpr, "registres : {}", what());
                        assert_eq!(out.flags, input.flags, "RFLAGS : {}", what());
                    }
                })
            })
            .collect();
        for w in workers {
            w.join().expect("un fil a trouvé un écart");
        }
        runs += (threads * iters) as u64;
        // SAFETY: comme au-dessus.
        let after: [u8; 8] = unsafe { (at as *const [u8; 8]).read_unaligned() };
        if patchable {
            assert_eq!(
                after[0], 0xE8,
                "site {k} {before:02x?} non remplacé : {after:02x?}"
            );
            let rel = i32::from_le_bytes([after[1], after[2], after[3], after[4]]);
            let nop: &[u8] = if n == 6 { &[0x90] } else { &[0x66, 0x90] };
            assert_eq!(&after[5..n], nop, "site {k}");
            assert_eq!(after[n..], before[n..], "après le site {k}");
            let thunk = (at as i64 + 5 + i64::from(rel)) as u64;
            let slot = layout(dst, src, len, index).expect("un thunk");
            // SAFETY: le thunk placé.
            let placed =
                unsafe { std::slice::from_raw_parts(thunk as *const u8, slot.bytes.len()) };
            assert_eq!(
                placed,
                &slot.bytes[..],
                "le thunk placé est celui que `layout` construit (site {k})"
            );
            check_unwind(thunk, slot.ret + 1);
            patched += 1;
        } else {
            assert_eq!(after, before, "site {k} non remplaçable modifié");
        }
    }
    (runs, patched)
}

const SITES_A: [unsafe extern "C" fn(); 16] = [
    jlvi_verif_a0,
    jlvi_verif_a1,
    jlvi_verif_a2,
    jlvi_verif_a3,
    jlvi_verif_a4,
    jlvi_verif_a5,
    jlvi_verif_a6,
    jlvi_verif_a7,
    jlvi_verif_a8,
    jlvi_verif_a9,
    jlvi_verif_a10,
    jlvi_verif_a11,
    jlvi_verif_a12,
    jlvi_verif_a13,
    jlvi_verif_a14,
    jlvi_verif_a15,
];

const SITES_B: [unsafe extern "C" fn(); 16] = [
    jlvi_verif_b0,
    jlvi_verif_b1,
    jlvi_verif_b2,
    jlvi_verif_b3,
    jlvi_verif_b4,
    jlvi_verif_b5,
    jlvi_verif_b6,
    jlvi_verif_b7,
    jlvi_verif_b8,
    jlvi_verif_b9,
    jlvi_verif_b10,
    jlvi_verif_b11,
    jlvi_verif_b12,
    jlvi_verif_b13,
    jlvi_verif_b14,
    jlvi_verif_b15,
];

#[test]
fn verif_insertq_sites_patched_in_an_image_under_concurrent_execution() {
    if !cpu_has_avx() || cpu_has_sse4a() {
        return;
    }
    let (runs, patched) = race_image_sites(&SITES_A, 8, 300, 13);
    eprintln!(
        "verif reecriture en place (image, 8 fils): {} sites, {patched} remplaces, {runs} executions, 0 ecart",
        SITES_A.len()
    );
}

#[test]
#[ignore = "verification longue : cargo test -p larp-loader -- --ignored --nocapture verif_long"]
fn verif_long_insertq_sites_patched_in_an_image_under_concurrent_execution() {
    assert!(cpu_has_avx() && !cpu_has_sse4a());
    let threads = std::thread::available_parallelism().map_or(8, |n| n.get());
    let (runs, patched) = race_image_sites(&SITES_B, threads, 60_000, 14);
    eprintln!(
        "verif long reecriture en place (image, {threads} fils): {} sites, {patched} remplaces, {runs} executions, 0 ecart",
        SITES_B.len()
    );
}

// ---------------------------------------------------------------------------
// Une instruction à cheval sur deux pages (lecture courte de `emulate`)
// ---------------------------------------------------------------------------

/// `emulate` ne lit d'abord que ce qui reste de la page de RIP, puis la page
/// suivante si elle est lisible : chaque instruction, posée à chaque coupure
/// possible sur la frontière de deux pages.
#[test]
fn verif_instructions_across_a_page_boundary() {
    if !cpu_has_avx() {
        return;
    }
    host();
    static PAGES: OnceLock<Mutex<ExecPage>> = OnceLock::new();
    let pages = PAGES
        .get_or_init(|| Mutex::new(ExecPage::new(2 * 4096)))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let mut rng = Rng::new(15);
    let mut n = 0u64;
    let zero = ZeroRig::new(false);
    let kinds: Vec<(&str, Vec<u8>)> = vec![
        ("insertq imm", encode(Sse4a::InsertqImm, 1, 2, 8, 0x18, 0)),
        (
            "insertq imm rex",
            encode(Sse4a::InsertqImm, 9, 14, 0x10, 0x30, 0),
        ),
        ("insertq reg", encode(Sse4a::InsertqReg, 3, 12, 0, 0, 0)),
        ("extrq imm", encode(Sse4a::ExtrqImm, 10, 10, 0x18, 0x08, 0)),
        ("extrq reg", encode(Sse4a::ExtrqReg, 5, 6, 0, 0, 1)),
        ("monitorx", super::wait_patch::MONITORX.to_vec()),
        ("mwaitx", super::wait_patch::MWAITX.to_vec()),
        ("clzero", vec![0x0F, 0x01, 0xFC]),
        ("boucle clzero", zero_loop_bytes(2, 0)),
        ("boucle clzero rel32", zero_loop_bytes(13, 11)),
    ];
    for (name, insn) in &kinds {
        for cut in 1..=insn.len() {
            let offset = 4096 - cut;
            for _ in 0..20 {
                let mut code = insn.clone();
                code.push(0xC3);
                let mut input = random_machine(&mut rng, pages.load(offset, &code), false);
                let mut shadow = None;
                if name.starts_with("boucle") || *name == "clzero" {
                    let reg = if *name == "boucle clzero" { 2 } else { 13 };
                    let start = zero.buf as u64 + 8192 + rng.below(4096);
                    let limit = start + rng.below(64 * 20);
                    // SAFETY: le tampon du banc.
                    let mem = unsafe {
                        std::slice::from_raw_parts_mut(zero.buf as *mut u8, zero.buf_len)
                    };
                    mem[4096..16384].fill(0x77);
                    let mut sh = mem[4096..16384].to_vec();
                    let end = if *name == "clzero" {
                        let line = ((start & !63) - zero.buf as u64 - 4096) as usize;
                        sh[line..line + 64].fill(0);
                        start
                    } else {
                        ref_zero_loop(&mut sh, zero.buf as u64 + 4096, start, limit)
                    };
                    input.gpr[0] = start;
                    if *name != "clzero" {
                        input.gpr[reg] = limit;
                    }
                    shadow = Some((sh, end, limit));
                }
                if name.ends_with("reg") {
                    // Un champ défini dans le registre qui le porte.
                    let (s, q) = if name.starts_with("extrq") {
                        (6, 0)
                    } else {
                        (12, 1)
                    };
                    input.ymm[s][q] = (input.ymm[s][q] & !0x3F3F) | 0x10 | 0x20 << 8;
                }
                if *name == "monitorx" {
                    input.gpr[1] &= !0xFFFF_FFFF;
                }
                let out = run(&input);
                let what = || format!("{name} coupée après {cut} octets");
                check_frame(&out, &what);
                let mut want = input;
                match *name {
                    "insertq imm" => want.ymm[1][..2].copy_from_slice(&[
                        want_insertq(input.ymm[1][0], input.ymm[2][0], 8, 0x18).0,
                        0,
                    ]),
                    "insertq imm rex" => want.ymm[9][..2].copy_from_slice(&[
                        want_insertq(input.ymm[9][0], input.ymm[14][0], 0x10, 0x30).0,
                        0,
                    ]),
                    "insertq reg" => want.ymm[3][..2].copy_from_slice(&[
                        want_insertq(input.ymm[3][0], input.ymm[12][0], 0x10, 0x20).0,
                        0,
                    ]),
                    "extrq imm" => want.ymm[10][..2]
                        .copy_from_slice(&[want_extrq(input.ymm[10][0], 0x18, 0x08).0, 0]),
                    "extrq reg" => want.ymm[5][..2]
                        .copy_from_slice(&[want_extrq(input.ymm[5][0], 0x10, 0x20).0, 0]),
                    _ => {}
                }
                if let Some((sh, end, limit)) = &shadow {
                    // SAFETY: le tampon du banc, relu.
                    let mem =
                        unsafe { std::slice::from_raw_parts(zero.buf as *const u8, zero.buf_len) };
                    assert!(mem[4096..16384] == sh[..], "mémoire : {}", what());
                    if *name != "clzero" {
                        want.gpr[0] = *end;
                        want.flags = (input.flags & !ARITH) | native_cmp_flags(*end, *limit);
                    }
                }
                assert_eq!(out.ymm, want.ymm, "YMM : {}", what());
                assert_eq!(out.gpr, want.gpr, "registres : {}", what());
                assert_eq!(out.flags, want.flags, "RFLAGS : {}", what());
                n += 1;
            }
        }
    }
    eprintln!("verif instructions a cheval sur deux pages: {n} executions, 0 ecart");
}

// ---------------------------------------------------------------------------
// Modification de code croisée : ce que voit un cœur qui exécute des octets
// qu'un autre change
// ---------------------------------------------------------------------------

/// Où une exécution déchirée est détournée : `mov eax, 0xDEAD ; ret`.
static TORN_STUB: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Les sites (8 octets alignés chacun, de `TORN_SITE` à `TORN_END`), le
/// nombre de fautes, d'`int3` rencontrés.
static TORN_SITE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static TORN_END: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static TORN_FAULTS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static TORN_TRAPS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Une écriture du protocole à `int3` du test est en cours.
static TORN_WRITING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// Le protocole à `int3` est celui du test (sinon celui de la couche, dont
/// le gestionnaire de production reprend les fils).
static TORN_OWN_TRAPS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// L'ancienne instruction des sites fait `#UD` (un vrai `insertq`) ; le site
/// en cours de réécriture, marqué avant (comme `replace_with` le fait).
static TORN_FAULTING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static TORN_MARKED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
/// Un fil qui fait `#UD` sur un site marqué est repris au site (il refait
/// l'instruction) ; sinon l'instruction d'origine est émulée.
static TORN_RETRY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// Les premières fautes vues : code, RIP et adresse de retour relatifs aux
/// sites, octets du site.
static TORN_SEEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Premier de la chaîne : une faute dans un site (ou au bout d'un `call`
/// déchiré, dont l'adresse de retour est un site + 5) va au détour ; un
/// `int3` du protocole du test attend la fin de l'écriture et reprend au
/// début du site ; celui de la couche va au gestionnaire de production.
unsafe extern "system" fn torn_handler(
    info: *mut windows_sys::Win32::System::Diagnostics::Debug::EXCEPTION_POINTERS,
) -> i32 {
    use std::sync::atomic::Ordering::{Acquire, Relaxed};
    const BREAKPOINT: i32 = 0x8000_0003u32 as i32;
    // SAFETY: le système passe l'exception en cours.
    let (code, ctx) = unsafe {
        (
            (*(*info).ExceptionRecord).ExceptionCode,
            &mut *(*info).ContextRecord,
        )
    };
    let (lo, hi) = (TORN_SITE.load(Relaxed), TORN_END.load(Relaxed));
    if lo == 0 {
        return 0;
    }
    let in_sites = (lo..hi).contains(&ctx.Rip);
    const ILLEGAL: i32 = 0xC000_001Du32 as i32;
    if code == ILLEGAL && in_sites && TORN_FAULTING.load(Relaxed) && ctx.Rip % 8 == 0 {
        // L'ancienne instruction, comme la couche la traite : un site marqué
        // est repris (le fil refait l'instruction, qui sera bientôt l'appel),
        // sinon elle est « émulée » (EAX = 0x11111111, puis le `ret`).
        if TORN_RETRY.load(Relaxed) && TORN_MARKED.load(Acquire) == ctx.Rip {
            return -1;
        }
        ctx.Rax = 0x1111_1111;
        ctx.Rip += 7;
        return -1;
    }
    if code == BREAKPOINT && in_sites {
        TORN_TRAPS.fetch_add(1, Relaxed);
        if !TORN_OWN_TRAPS.load(Relaxed) {
            // Au gestionnaire de production (`console_insn::resume_rewritten`).
            return 0;
        }
        while TORN_WRITING.load(Acquire) {
            std::hint::spin_loop();
        }
        ctx.Rip = (ctx.Rip - lo) / 8 * 8 + lo;
        if ctx.Rip != ctx.Rip & !7 {
            ctx.Rip &= !7;
        }
        return -1;
    }
    // SAFETY: le haut de la pile du fil, lisible.
    let back = if ctx.Rsp != 0 {
        unsafe { std::ptr::read_volatile(ctx.Rsp as *const u64) }
    } else {
        0
    };
    let torn_call = code != BREAKPOINT && (lo..hi).contains(&back) && (back - lo) % 8 == 5;
    if !in_sites && !torn_call {
        return 0;
    }
    if TORN_FAULTS.fetch_add(1, Relaxed) < 4 {
        let site = if in_sites {
            (ctx.Rip - lo) / 8 * 8 + lo
        } else {
            back - 5
        };
        // SAFETY: les 8 octets du site, lisibles.
        let bytes = unsafe { (site as *const [u8; 8]).read_volatile() };
        let line = format!(
            "code {code:#x} rip site+{:#x} retour {:#x} (site+{:#x}) octets {bytes:02x?} marque {} reecriture {:#x}",
            ctx.Rip.wrapping_sub(site),
            back,
            back.wrapping_sub(site),
            TORN_MARKED.load(Relaxed) == site,
            super::REWRITING.load(Relaxed).wrapping_sub(site),
        );
        eprintln!("verif modification croisee: faute {line}");
        if let Ok(mut seen) = TORN_SEEN.try_lock() {
            seen.push(line);
        }
    }
    ctx.Rip = TORN_STUB.load(Relaxed);
    -1
}

/// Comment l'écrivain change un site.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Xmc {
    /// Un compare-échange de 8 octets puis `FlushInstructionCache`, comme
    /// `insertq_thunk::exchange` et `wait_patch::exchange` le faisaient.
    OneExchange,
    /// Le protocole à `int3` du test : `CC` sur le premier octet,
    /// sérialisation de tous les cœurs (`FlushProcessWriteBuffers`), la
    /// suite, sérialisation, le premier octet, sérialisation.
    Int3,
    /// Celui de la couche (`console_insn::write_live`), les fils arrêtés sur
    /// son `int3` repris par le gestionnaire de production.
    Layer,
}

/// Comme la couche réécrit un site : `sites` sites neufs de 8 octets, chacun
/// une seule instruction de 7 octets (`mov rax, 0x11111111`, `48 C7 C0 11 11
/// 11 11`) puis `ret`, réécrite une seule fois en `call` d'une fonction qui
/// met 0x22 dans EAX puis `66 90` (`E8 rel32 66 90`, d'autres frontières
/// d'instruction), pendant que `threads` fils l'appellent sans cesse. Un
/// EAX qui n'est ni 0x11111111 ni 0x22, une faute dans un site ou au bout
/// d'un `call` déchiré, est une instruction exécutée à moitié ancienne.
/// Rend (appels, déchirées, fautes, int3).
fn torn_executions(threads: usize, sites: usize, how: Xmc) -> (u64, u64, u64, u64) {
    torn_executions_from(threads, sites, how, false)
}

/// [`torn_executions`], l'ancienne instruction des sites étant, si
/// `faulting`, un vrai `insertq xmm1, xmm15, 0x30, 0` (`F2 41 0F 78 CF 30
/// 00`, le site du plantage) qui fait `#UD` sur cet hôte : les fils qui la
/// rencontrent pendant la réécriture sont repris et la refont en boucle,
/// comme dans la couche.
fn torn_executions_from(
    threads: usize,
    sites: usize,
    how: Xmc,
    faulting: bool,
) -> (u64, u64, u64, u64) {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use windows_sys::Win32::System::Threading::FlushProcessWriteBuffers;
    host();
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // SAFETY: un gestionnaire pour tout le processus de test.
        let h = unsafe { AddVectoredExceptionHandler(1, Some(torn_handler)) };
        assert!(!h.is_null());
    });
    static LOCK: Mutex<()> = Mutex::new(());
    let _one = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    TORN_OWN_TRAPS.store(how == Xmc::Int3, Ordering::SeqCst);
    let page = ExecPage::new(4096 + 8 * sites);
    TORN_STUB.store(
        page.load(256, &[0xB8, 0xAD, 0xDE, 0, 0, 0xC3]),
        Ordering::Relaxed,
    );
    let helper = page.load(512, &[0xB8, 0x22, 0, 0, 0, 0xC3]);
    let old: [u8; 8] = if faulting {
        [0xF2, 0x41, 0x0F, 0x78, 0xCF, 0x30, 0x00, 0xC3]
    } else {
        [0x48, 0xC7, 0xC0, 0x11, 0x11, 0x11, 0x11, 0xC3]
    };
    TORN_FAULTING.store(faulting, Ordering::SeqCst);
    let first = page.at + 4096;
    for k in 0..sites {
        page.load(4096 + 8 * k, &old);
    }
    let new_of = |at: usize| -> [u8; 8] {
        let mut b = [0xE8, 0, 0, 0, 0, 0x66, 0x90, 0xC3];
        b[1..5].copy_from_slice(&((helper as i64 - (at as i64 + 5)) as i32).to_le_bytes());
        b
    };
    TORN_SITE.store(first as u64, Ordering::Relaxed);
    TORN_END.store((first + 8 * sites) as u64, Ordering::Relaxed);
    TORN_FAULTS.store(0, Ordering::Relaxed);
    TORN_TRAPS.store(0, Ordering::Relaxed);
    let current = Arc::new(AtomicU64::new(first as u64));
    let stop = Arc::new(AtomicBool::new(false));
    let calls = Arc::new(AtomicU64::new(0));
    let torn = Arc::new(AtomicU64::new(0));
    // Le dernier site que chaque fil a fini d'appeler.
    let done: Arc<Vec<AtomicU64>> = Arc::new((0..threads).map(|_| AtomicU64::new(0)).collect());
    let workers: Vec<_> = (0..threads)
        .map(|t| {
            let (current, stop, calls, torn, done) = (
                current.clone(),
                stop.clone(),
                calls.clone(),
                torn.clone(),
                done.clone(),
            );
            std::thread::spawn(move || {
                let mut n = 0u64;
                while !stop.load(Ordering::Relaxed) {
                    let at = current.load(Ordering::Relaxed);
                    let eax: u32;
                    // SAFETY: l'ancien code, le nouveau, ou le détour ; tous finissent par `ret`.
                    unsafe { std::arch::asm!("call {f}", f = in(reg) at, out("eax") eax) };
                    if eax != 0x1111_1111 && eax != 0x22 && torn.fetch_add(1, Ordering::Relaxed) < 2
                    {
                        eprintln!("verif modification croisee: eax {eax:#x}");
                    }
                    n += 1;
                    calls.fetch_add(1, Ordering::Relaxed);
                    done[t].store(at, Ordering::Release);
                }
                let _ = n;
            })
        })
        .collect();
    let wait_calls = |k: u64| {
        let from = calls.load(Ordering::Relaxed);
        while calls.load(Ordering::Relaxed) < from + k {
            std::hint::spin_loop();
        }
    };
    for k in 0..sites {
        let at = first + 8 * k;
        current.store(at as u64, Ordering::Relaxed);
        // Que les fils exécutent l'ancienne instruction de ce site.
        wait_calls(threads as u64);
        let (from, to) = (old, new_of(at));
        TORN_MARKED.store(at as u64, Ordering::SeqCst);
        // SAFETY: la page est à nous, alignée, inscriptible.
        let cell = unsafe { AtomicU64::from_ptr(at as *mut u64) };
        let byte0 = unsafe { std::sync::atomic::AtomicU8::from_ptr(at as *mut u8) };
        match how {
            Xmc::OneExchange => {
                let _ = cell.compare_exchange(
                    u64::from_le_bytes(from),
                    u64::from_le_bytes(to),
                    Ordering::SeqCst,
                    Ordering::SeqCst,
                );
            }
            Xmc::Int3 => {
                TORN_WRITING.store(true, Ordering::SeqCst);
                byte0.store(0xCC, Ordering::SeqCst);
                // SAFETY: sans argument.
                unsafe { FlushProcessWriteBuffers() };
                let mut tail = to;
                tail[0] = 0xCC;
                cell.store(u64::from_le_bytes(tail), Ordering::SeqCst);
                // SAFETY: sans argument.
                unsafe { FlushProcessWriteBuffers() };
                byte0.store(to[0], Ordering::SeqCst);
                // SAFETY: sans argument.
                unsafe { FlushProcessWriteBuffers() };
                TORN_WRITING.store(false, Ordering::SeqCst);
            }
            Xmc::Layer => {
                // Un seul réécrivain à la fois, comme dans la couche.
                while super::REPLACING.swap(true, Ordering::Acquire) {
                    std::thread::yield_now();
                }
                // SAFETY: les 8 octets alignés du site, à nous ; `REPLACING` est tenu.
                let ok = unsafe {
                    super::write_live(
                        at as *mut u8,
                        8,
                        0,
                        u128::from(u64::from_le_bytes(from)),
                        u128::from(u64::from_le_bytes(to)),
                    )
                };
                super::REPLACING.store(false, Ordering::Release);
                assert!(ok, "octets changés par un autre");
            }
        }
        // SAFETY: vide le cache d'instructions des octets changés.
        unsafe { FlushInstructionCache(GetCurrentProcess(), at as _, 8) };
        TORN_MARKED.store(0, Ordering::SeqCst);
        // Que chaque fil ait fini un appel de ce site après sa réécriture
        // (aucun ne reste arrêté sur un site déjà quitté).
        let marker = calls.load(Ordering::Relaxed);
        for d in done.iter() {
            d.store(0, Ordering::Release);
        }
        let since = std::time::Instant::now();
        while done.iter().any(|d| d.load(Ordering::Acquire) != at as u64) {
            std::hint::spin_loop();
            if since.elapsed() > std::time::Duration::from_secs(5) {
                // SAFETY: les 8 octets du site.
                let bytes = unsafe { (at as *const [u8; 8]).read_volatile() };
                let late: Vec<_> = done
                    .iter()
                    .enumerate()
                    .filter(|(_, d)| d.load(Ordering::Acquire) != at as u64)
                    .map(|(i, d)| {
                        (
                            i,
                            d.load(Ordering::Acquire).wrapping_sub(first as u64) as i64 / 8,
                        )
                    })
                    .collect();
                eprintln!(
                    "verif modification croisee: BLOQUE au site {k} ({bytes:02x?}), fils en retard (fil, dernier site fini) {late:?}"
                );
                stop.store(true, Ordering::Relaxed);
                break;
            }
        }
        if stop.load(Ordering::Relaxed) {
            break;
        }
        let _ = marker;
    }
    let aborted = stop.swap(true, Ordering::Relaxed);
    if aborted {
        // Un fil bloqué : ne pas l'attendre (le relevé est fait).
        TORN_FAULTS.fetch_add(1_000_000, Ordering::Relaxed);
    } else {
        for w in workers {
            w.join().expect("fil");
        }
    }
    TORN_SITE.store(0, Ordering::Relaxed);
    (
        calls.load(Ordering::Relaxed),
        torn.load(Ordering::Relaxed),
        TORN_FAULTS.load(Ordering::Relaxed),
        TORN_TRAPS.load(Ordering::Relaxed),
    )
}

/// La réécriture en place de la couche (`write_live`), pendant que des fils
/// exécutent les octets réécrits : aucune exécution déchirée.
#[test]
fn verif_live_rewrites_never_run_torn() {
    let threads = (std::thread::available_parallelism().map_or(4, |n| n.get()) / 2).max(2);
    let (calls, torn, faults, traps) = torn_executions(threads, 4_000, Xmc::Layer);
    eprintln!(
        "verif reecriture vivante (couche): {threads} fils, 4000 sites reecrits, {calls} appels, {torn} dechirees, {faults} fautes, {traps} int3"
    );
    assert_eq!((torn, faults), (0, 0));
}

/// L'expérience, comme la couche réécrit un site d'`insertq` : l'ancienne
/// instruction fait `#UD` ; le fil qui la rencontre est repris au site si
/// le site est marqué (`JLVI_VERIF_XMC_RETRY`, 1 par défaut, comme
/// `emulate` depuis la correction des lectures déchirées) ou voit
/// l'instruction émulée (0, comme avant). D'abord l'écriture de la couche
/// (`write_live`), puis l'ancienne (un compare-échange). Mesuré sur
/// l'i5-12450H (12/12) : un compare-échange, 63 exécutions déchirées sur
/// 40 000 sites (reprise) et 91 sur 60 000 (émulation), toutes des fautes
/// d'instruction privilégiée au début du site (`F2 41` anciens, puis un
/// octet nouveau : `out`, `sti`, `cli`) ; `write_live`, 0 sur 40 000 et 1
/// sur 60 000. `JLVI_VERIF_XMC=all` ajoute les codes non fautifs et le
/// protocole du test seul ; `JLVI_VERIF_XMC_SITES` le nombre de sites.
#[test]
#[ignore = "expérience : cargo test -p larp-loader -- --ignored --nocapture verif_long_cross"]
fn verif_long_cross_modifying_code_on_this_host() {
    let threads = std::thread::available_parallelism().map_or(8, |n| n.get()) - 1;
    let runs: Vec<(Xmc, bool)> = match std::env::var("JLVI_VERIF_XMC").ok().as_deref() {
        Some("all") => vec![
            (Xmc::Layer, true),
            (Xmc::OneExchange, true),
            (Xmc::Int3, false),
            (Xmc::Layer, false),
            (Xmc::OneExchange, false),
        ],
        _ => vec![(Xmc::Layer, true), (Xmc::OneExchange, true)],
    };
    TORN_RETRY.store(
        std::env::var("JLVI_VERIF_XMC_RETRY").map_or(true, |v| v != "0"),
        std::sync::atomic::Ordering::SeqCst,
    );
    let sites: usize = std::env::var("JLVI_VERIF_XMC_SITES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(40_000);
    let mut torn_of = std::collections::BTreeMap::new();
    for (how, faulting) in runs {
        TORN_SEEN.lock().unwrap_or_else(|e| e.into_inner()).clear();
        let (calls, torn, faults, traps) = torn_executions_from(threads, sites, how, faulting);
        eprintln!(
            "verif modification croisee {how:?} (ancienne instruction {}): {threads} fils, {sites} sites reecrits, {calls} appels, {torn} executions dechirees (dont {faults} fautes), {traps} int3",
            if faulting { "insertq, #UD" } else { "mov" }
        );
        if faulting {
            torn_of.insert(format!("{how:?}"), torn.max(faults));
        }
    }
    if let (Some(&layer), Some(&one)) = (torn_of.get("Layer"), torn_of.get("OneExchange")) {
        assert!(
            layer <= one,
            "write_live {layer} contre un compare-échange {one}"
        );
    }
}

// ---------------------------------------------------------------------------
// Intégration (natif-instructions, natif-chargement) : formes natives et
// réécriture au chargement
// ---------------------------------------------------------------------------

/// Le thunk `extrq` de la réécriture au chargement (`eager::rewrite`),
/// exécuté sur des états au hasard, contre le modèle (champ indéfini : le
/// choix de la couche). Rend le nombre d'exécutions.
fn check_eager_extrq(
    page: &ExecPage,
    rng: &mut Rng,
    dst: u8,
    len: u8,
    index: u8,
    runs: usize,
) -> u64 {
    let code = super::eager::rewrite::extrq_code(dst, len, index);
    let target = page.load(0, &code);
    let d = usize::from(dst);
    for _ in 0..runs {
        let input = random_machine(rng, target, true);
        let out = run(&input);
        let what = || format!("thunk extrq xmm{dst}, {len:#x}, {index:#x} ({code:02x?})");
        check_frame(&out, &what);
        let mut want = input.ymm;
        want[d][0] = want_extrq(input.ymm[d][0], len, index).0;
        want[d][1] = 0;
        assert_eq!(out.ymm, want, "YMM : {}", what());
        assert_eq!(out.gpr, input.gpr, "registres : {}", what());
        assert_eq!(out.flags, input.flags, "RFLAGS : {}", what());
    }
    runs as u64
}

#[test]
fn verif_eager_extrq_thunks_short() {
    if !cpu_has_avx() {
        return;
    }
    let page = ExecPage::new(4096);
    let mut rng = Rng::new(16);
    let mut n = 0;
    for dst in 0..16u8 {
        for &(len, index) in &TITLE_FIELDS {
            n += check_eager_extrq(&page, &mut rng, dst, len, index, 4);
        }
        for _ in 0..40 {
            let (len, index) = (rng.next() as u8, rng.next() as u8);
            n += check_eager_extrq(&page, &mut rng, dst, len, index, 1);
        }
    }
    eprintln!("verif eager extrq thunks (court): {n} executions, 0 ecart");
}

#[test]
#[ignore = "verification longue : cargo test -p larp-loader -- --ignored --nocapture verif_long"]
fn verif_long_eager_extrq_thunks() {
    assert!(cpu_has_avx());
    let page = ExecPage::new(4096);
    let mut rng = Rng::new(17);
    let mut n = 0u64;
    for dst in 0..16u8 {
        for len in 0..=255u8 {
            for index in 0..=255u8 {
                n += check_eager_extrq(&page, &mut rng, dst, len, index, 1);
            }
        }
    }
    for _ in 0..1_000_000 {
        let dst = rng.below(16) as u8;
        let (len, index) = (rng.next() as u8, rng.next() as u8);
        n += check_eager_extrq(&page, &mut rng, dst, len, index, 2);
    }
    eprintln!("verif long eager extrq thunks: {n} executions, 0 ecart (graine {SEED:#x}^17)");
}

/// La boucle de 15 octets du titre, `head: mov rax, cur ; add cur, 40h ;
/// clzero ; cmp cur, end ; jb head`, encodée ici (`mov` en `89`/`8B`, `add`
/// en `83`/`81`, `cmp` en `39`/`3B`, `jb` court/long selon `form`) ; rend
/// les octets et la position du `clzero`.
fn loop15_encode(cur: u8, end: u8, form: u8) -> (Vec<u8>, usize) {
    let mut b = Vec::new();
    if form & 1 == 0 {
        b.extend_from_slice(&[0x48 | (cur >> 3) << 2, 0x89, 0xC0 | (cur & 7) << 3]);
    } else {
        b.extend_from_slice(&[0x48 | cur >> 3, 0x8B, 0xC0 | (cur & 7)]);
    }
    if form & 2 == 0 {
        b.extend_from_slice(&[0x48 | cur >> 3, 0x83, 0xC0 | (cur & 7), 0x40]);
    } else {
        b.extend_from_slice(&[0x48 | cur >> 3, 0x81, 0xC0 | (cur & 7), 0x40, 0, 0, 0]);
    }
    let clzero = b.len();
    b.extend_from_slice(&[0x0F, 0x01, 0xFC]);
    if form & 4 == 0 {
        b.extend_from_slice(&[
            0x48 | (end >> 3) << 2 | cur >> 3,
            0x39,
            0xC0 | (end & 7) << 3 | (cur & 7),
        ]);
    } else {
        b.extend_from_slice(&[
            0x48 | (cur >> 3) << 2 | end >> 3,
            0x3B,
            0xC0 | (cur & 7) << 3 | (end & 7),
        ]);
    }
    if form & 8 == 0 {
        let rel = -(b.len() as i8 + 2);
        b.extend_from_slice(&[0x72, rel as u8]);
    } else {
        let rel = -(b.len() as i32 + 6);
        b.extend_from_slice(&[0x0F, 0x82]);
        b.extend_from_slice(&rel.to_le_bytes());
    }
    (b, clzero)
}

/// APM (CLZERO) appliqué à la boucle de 15 octets, pas à pas : rend (RAX,
/// cur) à la fin.
fn ref_loop15(shadow: &mut [u8], base: u64, cur: u64, end: u64) -> (u64, u64) {
    let mut cur = cur;
    loop {
        let rax = cur;
        cur = cur.wrapping_add(64);
        let line = ((rax & !63) - base) as usize;
        shadow[line..line + 64].fill(0);
        if cur >= end {
            return (rax, cur);
        }
    }
}

/// La boucle de 15 octets exécutée depuis sa tête, son `clzero`... remplacé
/// par la forme native de `native::thunk_for` (appel d'un thunk), ou laissé
/// (vraie `#UD`, `emulate` fait la boucle entière), contre le modèle.
fn check_loop15(
    rig: &ZeroRig,
    code_page: &ExecPage,
    thunk_page: &ExecPage,
    rng: &mut Rng,
    native: bool,
) {
    let regs: Vec<u8> = zero_limit_regs().collect();
    let cur = regs[rng.below(regs.len() as u64) as usize];
    let end = loop {
        let e = regs[rng.below(regs.len() as u64) as usize];
        if e != cur {
            break e;
        }
    };
    let form = rng.below(16) as u8;
    let (mut code, clzero) = loop15_encode(cur, end, form);
    let len = code.len();
    let at = code_page.at as u64;
    if native {
        let n = super::native::thunk_for(&code, clzero, at + clzero as u64).expect("forme native");
        let thunk = match &n.fix {
            super::native::Fix::Call(t) => thunk_page.load(0, t.code()),
            other => panic!("{other:?}"),
        };
        let site = n.site_bytes(Some(thunk)).expect("à portée");
        code[clzero..clzero + site.len()].copy_from_slice(&site);
    }
    code.push(0xC3);
    let target = code_page.load(0, &code);
    let mut start = rig.buf as u64 + 8192 + rng.below((rig.buf_len - 65536) as u64);
    if rng.below(2) == 0 {
        start &= !63;
    }
    let span = rng.below(64 * 40) as i64 - 16;
    let limit = (start as i64 + span) as u64;
    let lo = (start & !63) - 256;
    let hi = start.max(limit) + 320;
    let region = (lo - rig.buf as u64) as usize..(hi - rig.buf as u64) as usize;
    // SAFETY: dans le tampon.
    let mem = unsafe { std::slice::from_raw_parts_mut(rig.buf as *mut u8, rig.buf_len) };
    mem[region.clone()].fill(rng.next() as u8 | 1);
    let mut shadow = mem[region.clone()].to_vec();
    let (rax, cur_end) = ref_loop15(&mut shadow, lo, start, limit);
    let mut input = random_machine(rng, target, false);
    input.gpr[usize::from(cur)] = start;
    input.gpr[usize::from(end)] = limit;
    let out = run(&input);
    // SAFETY: le tampon, relu.
    let mem = unsafe { std::slice::from_raw_parts(rig.buf as *const u8, rig.buf_len) };
    let what = || {
        format!(
            "boucle 15 {} forme {form} cur r{cur} end r{end} ({len} o) depart {start:#x} limite {limit:#x}",
            if native { "native" } else { "emulee" }
        )
    };
    check_frame(&out, &what);
    let mut want = input.gpr;
    want[0] = rax;
    want[usize::from(cur)] = cur_end;
    assert_eq!(out.gpr, want, "registres : {}", what());
    assert_eq!(
        out.flags,
        (input.flags & !ARITH) | native_cmp_flags(cur_end, limit),
        "RFLAGS : {}",
        what()
    );
    assert_eq!(out.ymm, input.ymm, "YMM : {}", what());
    assert!(mem[region.clone()] == shadow[..], "mémoire : {}", what());
}

#[test]
fn verif_loop15_native_and_emulated_short() {
    if !cpu_has_avx() {
        return;
    }
    host();
    let rig = ZeroRig::new(false);
    let (code, thunks) = (ExecPage::new(4096), ExecPage::new(4096));
    let mut rng = Rng::new(21);
    for _ in 0..300 {
        check_loop15(&rig, &code, &thunks, &mut rng, true);
    }
    let page = ud_page();
    for _ in 0..300 {
        check_loop15(&rig, &page, &thunks, &mut rng, false);
    }
    eprintln!(
        "verif boucle clzero de 15 octets (court): 600 executions (300 natives, 300 emulees), 0 ecart"
    );
}

#[test]
#[ignore = "verification longue : cargo test -p larp-loader -- --ignored --nocapture verif_long"]
fn verif_long_loop15_native_and_emulated() {
    assert!(cpu_has_avx());
    host();
    let rig = ZeroRig::new(false);
    let (code, thunks) = (ExecPage::new(4096), ExecPage::new(4096));
    let mut rng = Rng::new(22);
    for _ in 0..200_000 {
        check_loop15(&rig, &code, &thunks, &mut rng, true);
    }
    let page = ud_page();
    for _ in 0..200_000 {
        check_loop15(&rig, &page, &thunks, &mut rng, false);
    }
    eprintln!(
        "verif long boucle clzero de 15 octets: 400000 executions (200000 natives, 200000 emulees), 0 ecart (graine {SEED:#x}^22)"
    );
}

/// `native::thunk_for` sur des `insertq` et des attentes au hasard : le
/// site qu'il réécrit, exécuté, fait ce que dit le modèle.
#[test]
fn verif_native_insertq_and_waits_run_as_the_model() {
    if !cpu_has_avx() {
        return;
    }
    let (code_page, thunk_page) = (ExecPage::new(4096), ExecPage::new(4096));
    let mut rng = Rng::new(23);
    let mut n = 0u64;
    for i in 0..4_000 {
        let (insn, kind) = if i % 4 == 3 {
            let w = [
                super::wait_patch::MONITORX.to_vec(),
                super::wait_patch::MWAITX.to_vec(),
            ];
            (w[rng.below(2) as usize].clone(), None)
        } else {
            let (dst, src) = (rng.below(16) as u8, rng.below(16) as u8);
            let (len, index) = (rng.next() as u8, rng.next() as u8);
            (
                encode(Sse4a::InsertqImm, dst, src, len, index, rng.below(3) as u8),
                Some((dst, src, len, index)),
            )
        };
        let at = code_page.at as u64 + 16;
        let Some(native) = super::native::thunk_for(&insn, 0, at) else {
            let (_, _, len, index) = kind.expect("une attente a sa forme native");
            assert!(
                ref_field(len, index).is_none(),
                "insertq défini sans forme native : {insn:02x?}"
            );
            continue;
        };
        // Le thunk entier (son code, puis la constante de son `pand`) : celui
        // d'`insertq_thunk::layout`, que `native` place avec le même pool.
        let thunk = match &native.fix {
            super::native::Fix::Call(t) => {
                let (dst, src, len, index) = kind.expect("un appel pour un insertq");
                let slot = layout(dst.into(), src.into(), len, index).expect("champ défini");
                assert_eq!(
                    t.code(),
                    &slot.bytes[..slot.ret + 1],
                    "thunk de {insn:02x?}"
                );
                Some(thunk_page.load(0, &slot.bytes))
            }
            super::native::Fix::InPlace(_) => None,
        };
        let mut code = native.site_bytes(thunk).expect("à portée");
        assert_eq!(code.len(), insn.len());
        code.push(0xC3);
        let target = code_page.load(16, &code);
        let mut input = random_machine(&mut rng, target, true);
        if kind.is_none() {
            input.gpr[0] = 0xDEAD_0000_0000_0000;
        }
        let out = run(&input);
        let what = || format!("forme native de {insn:02x?} : {code:02x?}");
        check_frame(&out, &what);
        let mut want = input.ymm;
        if let Some((dst, src, len, index)) = kind {
            let (d, s) = (usize::from(dst), usize::from(src));
            want[d][0] = want_insertq(input.ymm[d][0], input.ymm[s][0], len, index).0;
            want[d][1] = 0;
        }
        assert_eq!(out.ymm, want, "YMM : {}", what());
        assert_eq!(out.gpr, input.gpr, "{}", what());
        assert_eq!(out.flags, input.flags, "{}", what());
        n += 1;
    }
    eprintln!("verif formes natives (insertq, attentes): {n} executions, 0 ecart");
}
