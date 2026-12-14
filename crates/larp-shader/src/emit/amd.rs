//! (JLVI 0.6, vodka-rdna.) The translator's code for AMD hosts only, ported from vodka-rdna
//! (VGLALALA/vodka-rdna, GPL-3.0-or-later) and the AMD builds it cites (iceboerg00/larp-amd,
//! larpcity/larp's AMD builds, ReVIve, SousaTrashBin/larp).
//!
//! Cache: none of it is part of the translator's identity. This file ([`own_files`]; JLVI
//! 0.6.0's `bitcode/opt/amd_folds.rs` went in 0.6.1: vodka v0.7.1's `amd_branches` makes its
//! two passes, see `bitcode/opt.rs`) is not among `crate::sources()`, and a line of
//! those sources that belongs to this code ends with [`MARK`]; a run of them stands between
//! [`BEGIN`] and [`END`] lines. `larp-gpu`'s `shader_cache` leaves such lines out of the identity
//! it hashes on every host ([`identity_source`]), and adds their text, this code's files and the
//! AMD switches' values ([`hash_key`]) only on an AMD host (its `hash_amd_settings`). So an
//! NVIDIA or Intel card keeps the keys of its kept translations, and an AMD card makes its
//! translations again once. Marked code must change nothing on a host that is not AMD's: each
//! piece asks [`on_amd`] (or takes the host as an argument, for its tests).

use std::borrow::Cow;

/// The end of a line of the translator's sources that belongs to the AMD code.
pub const MARK: &str = "// @amd";
/// A line that opens a run of such lines (itself one of them).
pub const BEGIN: &str = "// @amd {";
/// The line that closes it (itself one of them).
pub const END: &str = "// @amd }";

/// Each line of `source` (`\n`-separated, kept whole) and whether it belongs to the AMD code.
fn lines(source: &str) -> impl Iterator<Item = (&str, bool)> {
    let mut run = false;
    source.split_inclusive('\n').map(move |line| {
        let text = line.trim();
        if text == BEGIN {
            run = true;
            return (line, true);
        }
        if run {
            run = text != END;
            return (line, true);
        }
        (line, text.ends_with(MARK))
    })
}

/// `source` without the AMD code's lines: what the translator's identity is made of on every
/// host.
pub fn identity_source(source: &str) -> Cow<'_, str> {
    if !source.contains(MARK) {
        return Cow::Borrowed(source);
    }
    Cow::Owned(lines(source).filter(|l| !l.1).map(|l| l.0).collect())
}

/// The AMD code's lines of `source`.
pub fn marked_source(source: &str) -> String {
    lines(source).filter(|l| l.1).map(|l| l.0).collect()
}

/// The AMD code's own files: `crate::sources` leaves them out, their text is in
/// [`code_digest`] (the crate's `tests/sources.rs` checks it).
pub fn own_files() -> [&'static str; 1] {
    [include_str!("amd.rs")]
}

/// The AMD code in this crate: its own files ([`own_files`]) and the marked lines of the
/// translator's sources, carriage returns left out (a checkout's line ends change nothing).
pub fn code_digest() -> &'static [u8; 32] {
    static DIGEST: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    DIGEST.get_or_init(|| {
        let mut hash = blake3::Hasher::new();
        let mut part = |text: &str| {
            let text = text.replace('\r', "");
            hash.update(&(text.len() as u64).to_le_bytes());
            hash.update(text.as_bytes());
        };
        for file in own_files() {
            part(file);
        }
        for source in crate::sources() {
            part(&marked_source(source));
        }
        *hash.finalize().as_bytes()
    })
}

/// The switches the AMD code reads while translating: in the key of an AMD host's
/// translations only ([`hash_key`]), never in `crate::SWITCHES` (whose names are hashed on
/// every host, set or not).
pub const SWITCHES: &[&str] = &["LARP_AMD_FAST_FP"];

/// What an AMD host's translation key takes of this code: [`code_digest`], the marked lines of
/// `caller` (`larp-gpu`'s `shader_cache.rs`, whose own marked lines are left out of its
/// identity), the host's RDNA 4 flag and [`SWITCHES`]' values. Called on an AMD host only.
pub fn hash_key(hash: &mut blake3::Hasher, caller: &str) {
    hash.update(b"jlvi-amd");
    hash.update(code_digest());
    let own = marked_source(caller).replace('\r', "");
    hash.update(&(own.len() as u64).to_le_bytes());
    hash.update(own.as_bytes());
    hash.update(&[u8::from(host_is_rdna4())]);
    for name in SWITCHES {
        hash.update(name.as_bytes());
        hash.update(b"=");
        if let Some(value) = std::env::var_os(name) {
            hash.update(value.as_encoded_bytes());
        }
        hash.update(&[0]);
    }
}

/// Whether the host GPU is AMD's (`super::set_host_amd`).
pub fn on_amd() -> bool {
    super::lower::host_is_amd()
}

// ---- RDNA 4 (vodka-rdna c9d5ed1) ----

static HOST_RDNA4: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Tells the translator whether the host GPU is an RX 9000 card (RDNA 4, [`rdna4_device`]):
/// fast float math stays on there by default ([`amd_strict_fp`]).
pub fn set_host_rdna4(on: bool) {
    HOST_RDNA4.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether [`set_host_rdna4`] said the host GPU is an RDNA 4 card.
pub fn host_is_rdna4() -> bool {
    HOST_RDNA4.load(std::sync::atomic::Ordering::Relaxed)
}

/// Whether the PCI device id `device` of an AMD (`0x1002`) adapter is an RDNA 4 card (RX 9000,
/// discrete): Navi 48 (RX 9070 XT, 9070, 9070 GRE: `0x7550`-`0x755F`) and Navi 44 (RX 9060 XT,
/// 9060: `0x7590`-`0x759F`), as Linux's `amdgpu` lists them.
pub fn rdna4_device(device: u32) -> bool {
    matches!(device, 0x7550..=0x755F | 0x7590..=0x759F)
}

// ---- NaN/Inf-safe fast float math (vodka-rdna 91aa79c, c9d5ed1, 72a4ee1) ----

/// Whether an AMD host uses NaN/Inf-safe fast float math (`FAST_FP` with flags `0x19` instead
/// of `0x1f`, and `FAST_MUL_LEGACY` off): with `nnan`/`ninf` (`0x02 | 0x04`) and
/// `FAST_MUL_LEGACY`, lighting programs came out as solid black patches in shaded areas on
/// RX 6000 and RX 7000 cards (vodka-rdna issues #22, #23, #38), where NaN/Inf spreads through
/// indirect light.
///
/// RX 9000 cards (RDNA 4) keep full fast float math by default: there the strict form hung the
/// device on the first world frame in `Gather_Classified_0` (`c7feccae4e01e454`, #65) and left
/// dark squares on edges against the sky (#58). `LARP_AMD_FAST_FP=1` keeps full fast math on
/// any AMD card, `=0` forces the safe form on any, RDNA 4 included. Never on another host.
pub fn amd_strict_fp() -> bool {
    static ASKED: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();
    let asked = *ASKED.get_or_init(|| read_amd_fast_fp(std::env::var("LARP_AMD_FAST_FP").ok().as_deref()));
    strict_fp_for(on_amd(), host_is_rdna4(), asked)
}

/// `LARP_AMD_FAST_FP` as read: `Some(true)` for `1`, `Some(false)` for `0`, `None` unset or
/// anything else (the host's default).
fn read_amd_fast_fp(value: Option<&str>) -> Option<bool> {
    match value.map(str::trim) {
        Some("1") => Some(true),
        Some("0") => Some(false),
        _ => None,
    }
}

/// [`amd_strict_fp`] of a host (`is_amd`, `rdna4`: an RX 9000 card) and `LARP_AMD_FAST_FP` as
/// read (`keep_fast`): safe on AMD cards but RDNA 4 unless the switch says.
fn strict_fp_for(is_amd: bool, rdna4: bool, keep_fast: Option<bool>) -> bool {
    is_amd && !keep_fast.unwrap_or(rdna4)
}

/// The fast-math flags of a float operation under `FAST_FP`: `0x19` (`UnsafeAlgebra | nsz |
/// arcp`, without `nnan`/`ninf`) when `strict` ([`amd_strict_fp`]), else the `0x1f` every
/// other host has always had.
pub(crate) fn fast_math_flags(strict: bool) -> u64 {
    if strict { 0x19 } else { 0x1f }
}

/// `super::shader_opt` on an AMD host: `LARP_SHADER_OPT`'s passes, `FAST_MUL_LEGACY` left out
/// when it is unset and the host takes the safe form ([`amd_strict_fp`]); `None` on any other
/// host (whose value is computed as before). Read at each call, after the host device says
/// its vendor, so the cache key and the translation agree.
pub(crate) fn shader_opt() -> Option<u32> {
    if !on_amd() {
        return None;
    }
    static PASSES: std::sync::OnceLock<(u32, bool)> = std::sync::OnceLock::new();
    let (passes, asked) = *PASSES.get_or_init(|| {
        let value = std::env::var("LARP_SHADER_OPT").ok();
        let asked = value.as_deref().is_some_and(|v| !v.trim().is_empty());
        (super::parse_shader_opt(value.as_deref()), asked)
    });
    Some(shader_opt_for(passes, asked, amd_strict_fp()))
}

/// [`shader_opt`] of `passes`, whether `LARP_SHADER_OPT` was set (`asked`) and the safe form.
fn shader_opt_for(passes: u32, asked: bool, strict: bool) -> u32 {
    if !asked && strict { passes & !super::FAST_MUL_LEGACY } else { passes }
}

// ---- Pixel programs whose killed lanes must leave at the kill (vodka-rdna e48536b) ----

/// Pixel programs known to cause `0x887A0006` device removals on AMD Windows drivers
/// (`amdxc64.dll`) unless killed lanes exit immediately (`without_live_quads`): larp #353,
/// larp-amd #119, #476, #479, #493, #526, and RX 9070 XT reports on vodka-rdna v1.3.0-v1.3.2
/// (`b37565055f2f7d3b`). Sorted.
pub(crate) const UNSAFE_KILLS_GO_ON: [u64; 5] = [
    0x35df_f737_5942_8365,
    0x43fc_2af1_f709_20f1,
    0x59b1_ba49_4f18_c894,
    0xb375_6505_5f2f_7d3b,
    0xc10e_7d95_d826_6d2a,
];

/// Whether the pixel program `hash` is left out of `LARP_KILLS_GO_ON`'s host default
/// (`by_host`: the switch unset) on an AMD host (`amd`): its killed lanes leave at the kill.
/// A list or `all` the switch names still decides; another host never takes the form.
pub(crate) fn kills_go_on_unsafe(by_host: bool, amd: bool, hash: u64) -> bool {
    amd && by_host && UNSAFE_KILLS_GO_ON.binary_search(&hash).is_ok()
}

// ---- The classifiers' packed tile flags (vodka-rdna 6b35050) ----

/// `by_hash`'s `classifier_uint` on an AMD host: `LARP_CLASSIFIER_UINT` `0` or `off` turns it
/// off, any other value on, and unset it is on there (the AMD builds that draw shaded areas and
/// tiles right run with it: larpcity/larp's AMD build, iceboerg00/larp-amd 526e909, MiniXS).
/// `None` on any other host, which reads the switch as before (any value on, unset off: with
/// it on the tiled shadows broke on an RTX 5060).
pub(crate) fn classifier_uint() -> Option<bool> {
    static ASKED: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();
    let asked = *ASKED.get_or_init(|| read_classifier_uint(std::env::var("LARP_CLASSIFIER_UINT").ok().as_deref()));
    classifier_uint_for(on_amd(), asked)
}

fn read_classifier_uint(value: Option<&str>) -> Option<bool> {
    value.map(|v| !matches!(v.trim(), "0" | "off"))
}

fn classifier_uint_for(amd: bool, asked: Option<bool>) -> Option<bool> {
    amd.then(|| asked.unwrap_or(true))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The marked lines leave the identity whole as it was: a marked line, a run, and the
    /// lines around them.
    #[test]
    fn marked_lines_leave_the_identity() {
        let before = "fn a() {\n    let x = 1;\n    x\n}\n";
        let after = "fn a() {\n    if on_amd() { return 2; } // @amd\n    let x = 1;\n    // @amd {\n    let y = 3;\n    // @amd }\n    x\n}\n";
        assert_eq!(identity_source(after), before);
        assert_eq!(
            marked_source(after),
            "    if on_amd() { return 2; } // @amd\n    // @amd {\n    let y = 3;\n    // @amd }\n"
        );
        assert!(matches!(identity_source(before), Cow::Borrowed(_)));
    }

    /// RX 9000 cards by their device ids, and the cards beside them that are not.
    #[test]
    fn rdna4_cards_are_told_by_device_id() {
        for rdna4 in [0x7550, 0x7551, 0x7590, 0x755F, 0x759F] {
            assert!(rdna4_device(rdna4), "{rdna4:#06x}");
        }
        for other in [0x73BF, 0x73FF, 0x744C, 0x7480, 0x164E, 0x754F, 0x7560, 0x758F, 0x75A0, 0x2860] {
            assert!(!rdna4_device(other), "{other:#06x}");
        }
    }

    /// The safe form is the AMD default but on RDNA 4, `LARP_AMD_FAST_FP` overrides either way,
    /// and another vendor never takes it: its flags stay `0x1f` and its passes as they were.
    #[test]
    fn safe_fast_math_is_amd_only() {
        assert!(strict_fp_for(true, false, None));
        assert!(!strict_fp_for(true, true, None));
        assert!(!strict_fp_for(true, false, Some(true)));
        assert!(strict_fp_for(true, true, Some(false)));
        for asked in [None, Some(false), Some(true)] {
            for rdna4 in [false, true] {
                assert!(!strict_fp_for(false, rdna4, asked), "{rdna4} {asked:?}");
            }
        }
        assert_eq!(read_amd_fast_fp(Some(" 1 ")), Some(true));
        assert_eq!(read_amd_fast_fp(Some("0")), Some(false));
        assert_eq!(read_amd_fast_fp(Some("yes")), None);
        assert_eq!(read_amd_fast_fp(None), None);
        assert_eq!(fast_math_flags(false), 0x1f);
        assert_eq!(fast_math_flags(true), 0x19);
        let all = super::super::parse_shader_opt(None);
        assert_eq!(shader_opt_for(all, false, false), all);
        assert_eq!(shader_opt_for(all, true, true), all);
        assert_eq!(shader_opt_for(all, false, true), all & !super::super::FAST_MUL_LEGACY);
    }

    /// The five programs leave at their kills on an AMD host when the switch is unset; a list
    /// or `all` still decides, and another host is never asked.
    #[test]
    fn unsafe_kills_go_on_programs_are_left_out_on_amd_only() {
        assert!(UNSAFE_KILLS_GO_ON.windows(2).all(|w| w[0] < w[1]), "sorted");
        for &h in &UNSAFE_KILLS_GO_ON {
            assert!(kills_go_on_unsafe(true, true, h), "{h:016x}");
            assert!(!kills_go_on_unsafe(false, true, h), "{h:016x}");
            assert!(!kills_go_on_unsafe(true, false, h), "{h:016x}");
            assert!(!kills_go_on_unsafe(false, false, h), "{h:016x}");
        }
        assert!(!kills_go_on_unsafe(true, true, 0x1111_2222_3333_4444));
    }

    /// Unset, the classifiers' R32_UINT form is on for AMD; `0`/`off` turn it off there; any
    /// other host keeps its own reading (`None`).
    #[test]
    fn classifier_uint_is_an_amd_default_only() {
        assert_eq!(classifier_uint_for(true, read_classifier_uint(None)), Some(true));
        assert_eq!(classifier_uint_for(true, read_classifier_uint(Some(" 0 "))), Some(false));
        assert_eq!(classifier_uint_for(true, read_classifier_uint(Some("off"))), Some(false));
        assert_eq!(classifier_uint_for(true, read_classifier_uint(Some("1"))), Some(true));
        for value in [None, Some("0"), Some("1"), Some("off")] {
            assert_eq!(classifier_uint_for(false, read_classifier_uint(value)), None, "{value:?}");
        }
    }
}
