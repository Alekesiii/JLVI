//! Title functions replaced whole by native versions (`larp_game::native`):
//! placed before the title runs, only with `LARP_NATIVE_FUNCS` on (off by
//! default: no measure in play has shown a gain yet), only for the build the
//! table names (`larp_game::hooks::NativeFuncs`), and only when the
//! function's bytes in the image hash to the build's. Otherwise nothing is
//! written and the log says why. (JLVI.)
//!
//! The order of the writes: the loader's two passes at load run as the image
//! is mapped (`larp_loader::load`: the `clzero` pass over the 12-byte loops,
//! then the pass at load, `LARP_NATIVE_EAGER`, over the 15-byte ones and the
//! other sites), before this placement (`run.rs`, before the title runs).
//! The function's bytes are therefore checked with what either wrote over
//! its loops put back ([`as_built`]), whether it ran or not; a loop that a
//! handler of the first fault rewrites can only be so after the title runs,
//! once the jump is placed.

use std::sync::atomic::Ordering;

/// The switch: off when unset (the words of `larp_core::switch`).
const SWITCH: &str = "LARP_NATIVE_FUNCS";

/// What the loader writes over a zeroing loop at load
/// (`larp_loader` `patch_clzero_loops`): a call, then a 7-byte no-op.
const LOOP_CALL_NOP: [u8; 7] = [0x0F, 0x1F, 0x80, 0x00, 0x00, 0x00, 0x00];

/// What the pass at load writes over a 15-byte zeroing loop from its
/// `clzero` (`larp_loader` `console_insn::eager`, natif-instructions'
/// `rewrite_in`): a call, then a 3-byte no-op. (JLVI 0.6.)
const LOOP15_CALL_NOP: [u8; 3] = [0x0F, 0x1F, 0x00];

/// Why a native version was not placed.
#[derive(Debug, PartialEq, Eq)]
enum Refused {
    /// No entry for this build (its BLAKE3).
    Build,
    /// The host lacks AVX, which the native version uses (as the title does).
    Avx,
    /// The function's bytes in the image are not the build's, the loops the
    /// loader rewrites put back (their BLAKE3, or None when a loop holds
    /// something else).
    Bytes {
        rva: usize,
        found: Option<String>,
        expected: &'static str,
    },
    /// The loader did not write the jump (`larp_loader::replace`); the
    /// function is as it was.
    Write(String),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Build => f.write_str("no entry for this build"),
            Self::Avx => f.write_str("this processor lacks AVX"),
            Self::Bytes {
                rva,
                found: Some(found),
                expected,
            } => {
                write!(
                    f,
                    "title+{rva:#x} hashes to {found}, not the build's {expected}"
                )
            }
            Self::Bytes {
                rva,
                found: None,
                expected: _,
            } => {
                write!(
                    f,
                    "a zeroing loop of title+{rva:#x} holds neither its bytes nor the loader's call"
                )
            }
            Self::Write(e) => f.write_str(e),
        }
    }
}

/// The function's bytes as the executable holds them, from the image's:
/// each zeroing loop the loader rewrote at load (a call to its thunk and a
/// 7-byte no-op over a 12-byte loop, a call and a 3-byte no-op from the
/// `clzero` of a 15-byte one) put back to the loop's own bytes. None when a
/// loop holds anything else.
fn as_built(found: &[u8], f: &larp_game::hooks::StateReset) -> Option<Vec<u8>> {
    let mut bytes = found.to_vec();
    let mut put_back = |at: usize, original: &[u8], nop: &[u8]| -> Option<()> {
        let site = bytes.get_mut(at..at + original.len())?;
        if *site != *original {
            if site[0] != 0xE8 || site[5..] != *nop {
                return None;
            }
            site.copy_from_slice(original);
        }
        Some(())
    };
    for &(at, original) in f.loops {
        put_back(at, &original, &LOOP_CALL_NOP)?;
    }
    for &(at, original) in f.loops15 {
        put_back(at, &original, &LOOP15_CALL_NOP)?;
    }
    Some(bytes)
}

/// Places the native state block reset over the title's (title+0x4E8_AA10
/// in the build) if the build is the table's, the host has AVX and the
/// function's bytes are the build's. On an error nothing is written.
///
/// # Safety
/// `base` is the title's image as mapped (the function readable), and no
/// thread runs it (no title code runs yet).
unsafe fn place_state_reset(blake3_hex: &str, base: usize) -> Result<usize, Refused> {
    let f = larp_game::hooks::hooks(blake3_hex)
        .and_then(|h| h.native_funcs.as_ref())
        .map(|n| &n.state_reset)
        .ok_or(Refused::Build)?;
    if !std::arch::is_x86_feature_detected!("avx") {
        return Err(Refused::Avx);
    }
    let rva = f.function.rva;
    // SAFETY: the image's code, by this function's contract.
    let found = unsafe { std::slice::from_raw_parts((base + rva) as *const u8, f.len) };
    let digest = as_built(found, f).map(|b| blake3::hash(&b).to_hex().to_string());
    if digest.as_deref() != Some(f.blake3) {
        return Err(Refused::Bytes {
            rva,
            found: digest,
            expected: f.blake3,
        });
    }
    // The title's own path for wrapping addresses, before the first call can
    // reach the native version.
    larp_game::native::STATE_RESET_SLOW.store(base + f.slow, Ordering::Release);
    let native = larp_game::native::state_reset as *const () as usize;
    // SAFETY: the function's first instructions, compared again by the
    // loader; the native version does all the function does (its proof:
    // `larp_game::native` tests) and lives as long as the process.
    unsafe { larp_loader::replace(base + rva, f.function.entry, native) }
        .map_err(|e| Refused::Write(e.to_string()))?;
    Ok(rva)
}

/// Replaces title functions whole by their native versions when
/// `LARP_NATIVE_FUNCS` is on (module docs). Call before the title runs.
pub fn native_funcs(blake3_hex: &str, base: usize) {
    if !larp_core::switch::on(SWITCH) {
        tracing::debug!("native functions: off ({SWITCH} unset or 0)");
        return;
    }
    // SAFETY: the title's image mapped at `base`, and no title code runs yet.
    match unsafe { place_state_reset(blake3_hex, base) } {
        Ok(rva) => tracing::info!(
            "native function: the state block reset (title+{rva:#x}) runs natively, its five zeroing loops in one ({SWITCH})"
        ),
        Err(e) => {
            tracing::warn!("native function: the state block reset left as the title has it: {e}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{LOOP_CALL_NOP, LOOP15_CALL_NOP, Refused, as_built, place_state_reset};

    const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

    fn entry() -> larp_game::hooks::StateReset {
        larp_game::hooks::hooks(BUILD)
            .and_then(|h| h.native_funcs)
            .expect("the build's entry")
            .state_reset
    }

    /// Bytes laid out as a function with the entry's loops, the rest
    /// arbitrary: what `as_built` puts back is checked, not the title's code.
    fn with_loops(f: &larp_game::hooks::StateReset) -> Vec<u8> {
        let mut bytes: Vec<u8> = (0..f.len).map(|i| (i * 7 + 3) as u8).collect();
        for &(at, original) in f.loops {
            bytes[at..at + 12].copy_from_slice(&original);
        }
        for &(at, original) in f.loops15 {
            bytes[at..at + 8].copy_from_slice(&original);
        }
        bytes
    }

    /// (JLVI 0.6.) The pass at load runs before the placement and rewrites
    /// the 15-byte loops from their `clzero` (a call, a 3-byte no-op): put
    /// back too, with the 12-byte loops' calls or without them; a 15-byte
    /// loop holding something else is refused.
    #[test]
    fn the_pass_at_loads_calls_over_the_15_byte_loops_are_put_back() {
        let f = entry();
        assert_eq!(f.loops15.len(), 4);
        let built = with_loops(&f);
        let mut loaded = built.clone();
        for (k, &(at, _)) in f.loops15.iter().enumerate() {
            loaded[at] = 0xE8;
            loaded[at + 1..at + 5].copy_from_slice(&(0x0765_4321 + k as u32).to_le_bytes());
            loaded[at + 5..at + 8].copy_from_slice(&LOOP15_CALL_NOP);
        }
        assert_eq!(
            as_built(&loaded, &f).as_deref(),
            Some(&built[..]),
            "the 15-byte loops' calls put back"
        );
        let mut both = loaded.clone();
        for &(at, _) in f.loops {
            both[at] = 0xE8;
            both[at + 5..at + 12].copy_from_slice(&LOOP_CALL_NOP);
        }
        assert_eq!(as_built(&both, &f).as_deref(), Some(&built[..]), "both passes' calls");
        let mut other = loaded;
        other[f.loops15[1].0 + 6] = 0x91;
        assert_eq!(as_built(&other, &f), None);
    }

    #[test]
    fn the_loaders_calls_over_the_loops_are_put_back_and_nothing_else_is() {
        let f = entry();
        let built = with_loops(&f);
        assert_eq!(
            as_built(&built, &f).as_deref(),
            Some(&built[..]),
            "untouched bytes are the build's"
        );
        let mut loaded = built.clone();
        for (k, &(at, _)) in f.loops.iter().enumerate() {
            loaded[at] = 0xE8;
            loaded[at + 1..at + 5].copy_from_slice(&(0x1234_5678 + k as u32).to_le_bytes());
            loaded[at + 5..at + 12].copy_from_slice(&LOOP_CALL_NOP);
        }
        assert_eq!(
            as_built(&loaded, &f).as_deref(),
            Some(&built[..]),
            "the loader's calls put back"
        );
        // A loop holding something else is refused; a byte changed elsewhere
        // is kept (and the hash then refuses it).
        let mut other = loaded.clone();
        other[f.loops[2].0 + 6] = 0x91;
        assert_eq!(as_built(&other, &f), None);
        let mut elsewhere = loaded;
        elsewhere[0x10] ^= 1;
        assert_ne!(as_built(&elsewhere, &f).as_deref(), Some(&built[..]));
    }

    #[test]
    fn another_build_or_other_bytes_are_refused_and_nothing_is_written() {
        let f = entry();
        let mut image = with_loops(&f);
        let base = (image.as_mut_ptr() as usize).wrapping_sub(f.function.rva);
        // SAFETY: `base + rva` is our buffer, f.len bytes; nothing is written
        // on these refusals (checked below).
        let other = unsafe { place_state_reset("00", base) };
        assert_eq!(other, Err(Refused::Build));
        let before = image.clone();
        // SAFETY: as above.
        let wrong = unsafe { place_state_reset(BUILD, base) };
        assert!(
            matches!(wrong, Err(Refused::Bytes { found: Some(_), .. })),
            "{wrong:?}"
        );
        assert_eq!(image, before, "nothing written");
    }

    /// With the title's executable (`LARP_TEST_TITLE_EXE`): the routine, its
    /// loops rewritten by the loader as at load, is accepted; the jump is
    /// written; a call through the title's entry then does what the routine
    /// does (the model of `larp_game::native`).
    #[test]
    fn the_native_state_reset_is_placed_over_the_builds_bytes() {
        let Some(path) = std::env::var_os("LARP_TEST_TITLE_EXE") else {
            eprintln!(
                "LARP_TEST_TITLE_EXE is not set: the placement over the title's bytes is not tried"
            );
            return;
        };
        let f = entry();
        let data = std::fs::read(path).expect("the title's executable");
        let info = larp_pe::ImageInfo::parse(&data).expect("a PE image");
        let offset = info
            .rva_to_file_offset(f.function.rva as u32)
            .expect("in the file") as usize;
        let page = test_pages::Pages::new(0x1000);
        // SAFETY: our page.
        let code = unsafe { std::slice::from_raw_parts_mut(page.at, f.len) };
        code.copy_from_slice(&data[offset..offset + f.len]);
        // SAFETY: our page, run by nobody.
        let loops =
            unsafe { larp_loader::patch_clzero_loops_in(code) }.expect("the loops rewritten");
        assert_eq!(loops, f.loops.len());
        let base = (page.at as usize).wrapping_sub(f.function.rva);
        // A byte changed outside the loops: refused, nothing written.
        code[0x30] ^= 0xFF;
        // SAFETY: the routine's copy at `base + rva`; no thread runs it.
        let refused = unsafe { place_state_reset(BUILD, base) };
        assert!(matches!(refused, Err(Refused::Bytes { .. })), "{refused:?}");
        code[0x30] ^= 0xFF;
        // SAFETY: as above.
        assert_eq!(
            unsafe { place_state_reset(BUILD, base) },
            Ok(f.function.rva)
        );
        assert_eq!(code[0], 0xE9, "the entry jumps to the native version");
        assert!(code[5..f.function.entry.len()].iter().all(|&b| b == 0xCC));
        // A call through the title's entry: the block as the model leaves it.
        let mut block = test_pages::Pages::new(0x1_0000);
        // SAFETY: our pages.
        let bytes = unsafe { std::slice::from_raw_parts_mut(block.at, 0x1_0000) };
        bytes.fill(0x5A);
        let mut model = bytes.to_vec();
        let at = 0x100;
        let rcx = block.at as u64 + at as u64;
        type Reset = unsafe extern "win64" fn(*mut u8);
        // SAFETY: the routine's entry, now a jump to the native version, with
        // a block of ours on 64 bytes and room for 0xDAE0 bytes.
        unsafe { std::mem::transmute::<usize, Reset>(page.at as usize)(rcx as *mut u8) };
        larp_game::native::state_reset_model(&mut model, rcx, at);
        assert!(bytes == &model[..], "the block as the routine leaves it");
        block.release();
        larp_game::native::STATE_RESET_SLOW.store(0, std::sync::atomic::Ordering::SeqCst);
    }

    /// (JLVI 0.6.) With the title's executable (`LARP_TEST_TITLE_EXE`): the
    /// routine as the layer leaves it at load, its 12-byte loops rewritten by
    /// the `clzero` pass and then its 15-byte loops by the pass at load
    /// (`larp_loader::patch_native_sites_in`: natif-instructions' forms, as
    /// `eager` writes them), is accepted and replaced; a call through its
    /// entry does what the routine does.
    #[test]
    fn the_native_state_reset_is_placed_after_the_pass_at_load() {
        let Some(path) = std::env::var_os("LARP_TEST_TITLE_EXE") else {
            eprintln!(
                "LARP_TEST_TITLE_EXE is not set: the placement after the pass at load is not tried"
            );
            return;
        };
        let f = entry();
        let data = std::fs::read(path).expect("the title's executable");
        let info = larp_pe::ImageInfo::parse(&data).expect("a PE image");
        let offset = info
            .rva_to_file_offset(f.function.rva as u32)
            .expect("in the file") as usize;
        let page = test_pages::Pages::new(0x1000);
        // SAFETY: our page.
        let code = unsafe { std::slice::from_raw_parts_mut(page.at, f.len) };
        code.copy_from_slice(&data[offset..offset + f.len]);
        // SAFETY: our page, run by nobody.
        let loops =
            unsafe { larp_loader::patch_clzero_loops_in(code) }.expect("the loops rewritten");
        assert_eq!(loops, f.loops.len());
        // SAFETY: as above.
        let loops15 =
            unsafe { larp_loader::patch_native_sites_in(code) }.expect("the 15-byte loops rewritten");
        assert_eq!(loops15, f.loops15.len());
        for &(at, original) in f.loops15 {
            assert_eq!(code[at], 0xE8, "{at:#x}: the pass at load's call");
            assert_ne!(code[at..at + 8], original);
        }
        let base = (page.at as usize).wrapping_sub(f.function.rva);
        // SAFETY: the routine's copy at `base + rva`; no thread runs it.
        assert_eq!(
            unsafe { place_state_reset(BUILD, base) },
            Ok(f.function.rva)
        );
        assert_eq!(code[0], 0xE9, "the entry jumps to the native version");
        let mut block = test_pages::Pages::new(0x1_0000);
        // SAFETY: our pages.
        let bytes = unsafe { std::slice::from_raw_parts_mut(block.at, 0x1_0000) };
        bytes.fill(0x5A);
        let mut model = bytes.to_vec();
        let at = 0x100;
        let rcx = block.at as u64 + at as u64;
        type Reset = unsafe extern "win64" fn(*mut u8);
        // SAFETY: the routine's entry, now a jump to the native version, with
        // a block of ours on 64 bytes and room for 0xDAE0 bytes.
        unsafe { std::mem::transmute::<usize, Reset>(page.at as usize)(rcx as *mut u8) };
        larp_game::native::state_reset_model(&mut model, rcx, at);
        assert!(bytes == &model[..], "the block as the routine leaves it");
        block.release();
        larp_game::native::STATE_RESET_SLOW.store(0, std::sync::atomic::Ordering::SeqCst);
    }

    mod test_pages {
        use windows_sys::Win32::System::Memory::{
            MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_EXECUTE_READWRITE, VirtualAlloc, VirtualFree,
        };

        pub struct Pages {
            pub at: *mut u8,
        }

        impl Pages {
            pub fn new(len: usize) -> Self {
                // SAFETY: a fresh allocation.
                let at = unsafe {
                    VirtualAlloc(
                        std::ptr::null(),
                        len,
                        MEM_COMMIT | MEM_RESERVE,
                        PAGE_EXECUTE_READWRITE,
                    )
                } as *mut u8;
                assert!(!at.is_null());
                Pages { at }
            }

            /// Freed now (a page the jump's relay or the title's copy may
            /// still name is kept for the process instead).
            pub fn release(&mut self) {
                // SAFETY: ours.
                unsafe { VirtualFree(self.at as _, 0, MEM_RELEASE) };
            }
        }
    }
}
