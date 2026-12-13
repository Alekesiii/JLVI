//! The instructions of the console's processor this host lacks, rewritten
//! at load, before any title code runs: so that none of them raises an
//! illegal-instruction exception, not even the first time.
//! (JLVI, natif-chargement: recommendation 2 of the native work.)
//!
//! Until now a site was rewritten where it first faulted (`insertq`,
//! `monitorx`, `mwaitx`, the 15-byte `clzero` loop) or emulated at every
//! execution (`extrq` and the rest); only the 12-byte `clzero` zeroing loops
//! were rewritten at load, found by their bytes
//! ([`super::patch_clzero_loops`]). Here the image's code is followed from
//! the functions it declares ([`scan`]), and every site found that nothing
//! makes doubtful, and that has a native form of its length
//! ([`rewrite::thunk_for`]: for the four forms the title holds,
//! natif-instructions' [`super::native`], the same thunks the handler of the
//! first fault places), is rewritten as the image is loaded. What is left (an
//! ambiguous site, one only a doubtful path reaches, a form with no native
//! form yet) stays with the handler of the first execution
//! ([`super::emulate`]), as before. The sites rewritten here are counted on
//! the `native:` line's `patched_at_load` ([`crate::native_stats`]).
//!
//! The scan reads the whole image (about two seconds for the title, in
//! release): its result is kept in the layer's cache, one list per
//! executable named by its SHA-256 ([`list`]), and the next starts rewrite
//! the sites it lists without scanning (a key file named by the
//! executable's BLAKE3, which the loader computes anyway, spares them the
//! SHA-256: a fraction of a millisecond in all). Each site's bytes are compared with the image's before
//! it is written, from a scan or from a list. One line of the log says what
//! was done: `native: patched_at_load=N from=scan|list in X ms skipped=S
//! reasons=...`.
//!
//! Once the pass succeeded (from a scan or the list), no site is rewritten
//! where it faults any more (`super::patch_at_runtime`): one that still
//! faults is emulated, never rewritten while the title runs;
//! `LARP_PATCH_AT_RUNTIME=1` keeps rewriting at the first fault (JLVI 0.6).
//!
//! `LARP_NATIVE_EAGER=0` turns the pass off: each site is then handled where
//! it first faults, as before. The other switches keep their meaning:
//! `LARP_PATCH_INSERTQ=0` leaves every `insertq` emulated, `LARP_PATCH_WAITS=0`
//! every wait, `LARP_PATCH_CLZERO=0` every `clzero` loop, `LARP_PATCH_NATIVE=0`
//! the 15-byte one.

pub(crate) mod list;
pub(crate) mod rewrite;
pub(crate) mod scan;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::path::Path;

use scan::{Kind, Missing, Reason, Scan, Site};

/// The switch that turns the pass off.
pub(crate) const SWITCH: &str = "LARP_NATIVE_EAGER";

/// What the other switches allow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Switches {
    /// `LARP_PATCH_INSERTQ`.
    pub(crate) insertq: bool,
    /// `LARP_PATCH_WAITS`.
    pub(crate) waits: bool,
    /// `LARP_PATCH_CLZERO` (the `clzero` pass, which does the 12-byte
    /// loops; here, the 15-byte ones).
    pub(crate) clzero: bool,
    /// `LARP_PATCH_NATIVE` (natif-instructions: the 15-byte loop patched
    /// where it first faults, or left to emulation; here, at load too).
    pub(crate) native: bool,
}

impl Switches {
    #[cfg(test)]
    pub(crate) const ALL: Switches = Switches {
        insertq: true,
        waits: true,
        clzero: true,
        native: true,
    };

    /// Each on unless it says off, as their own readers read them.
    pub(crate) fn from_env() -> Switches {
        let on = |name: &str| std::env::var_os(name).is_none() || larp_core::switch::on(name);
        Switches {
            insertq: on("LARP_PATCH_INSERTQ"),
            waits: on("LARP_PATCH_WAITS"),
            clzero: on("LARP_PATCH_CLZERO"),
            native: on("LARP_PATCH_NATIVE"),
        }
    }

    fn allow(self, kind: Kind) -> bool {
        match kind {
            Kind::Insertq => self.insertq,
            Kind::Monitorx | Kind::Mwaitx => self.waits,
            Kind::ClzeroLoop15 => self.clzero && self.native,
            _ => true,
        }
    }
}

/// Whether the pass runs: on unless [`SWITCH`] says off.
pub(crate) fn enabled() -> bool {
    std::env::var_os(SWITCH).is_none() || larp_core::switch::on(SWITCH)
}

/// The sites this host rewrites, and the reasons of those it leaves.
pub(crate) struct Chosen<'s> {
    pub(crate) sites: Vec<&'s Site>,
    pub(crate) skipped: BTreeMap<Reason, usize>,
}

/// The sites of `scan` whose instruction this host lacks, those the
/// switches allow to rewrite and the reasons of the others.
pub(crate) fn choose(scan: &Scan, missing: Missing, switches: Switches) -> Chosen<'_> {
    let mut chosen = Chosen {
        sites: Vec::new(),
        skipped: BTreeMap::new(),
    };
    for site in scan
        .sites
        .iter()
        .filter(|s| missing.lacks(s.kind.feature()))
    {
        if switches.allow(site.kind) {
            chosen.sites.push(site);
        } else {
            *chosen.skipped.entry(Reason::Switch).or_default() += 1;
        }
    }
    for skip in scan
        .skipped
        .iter()
        .filter(|s| missing.lacks(s.kind.feature()))
    {
        let reason = if skip.reason == Reason::ClzeroPass && !switches.clzero {
            Reason::Switch
        } else {
            skip.reason
        };
        *chosen.skipped.entry(reason).or_default() += 1;
    }
    chosen
}

/// Where the sites came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Source {
    /// A scan, the list refused for this reason (and saved again, if `true`).
    Scan(list::Refusal, bool),
    /// The saved list.
    List,
}

/// The saved list of the executable `exe`, if it is whole and this layer's.
fn read_list(dir: &Path, exe: &list::ExeId, layer: &[u8; 32]) -> Result<Scan, list::Refusal> {
    match std::fs::read_to_string(dir.join(list::file_name(&exe.sha256))) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Err(list::Refusal::Missing),
        Err(_) => Err(list::Refusal::Corrupt),
        Ok(text) => list::parse(&text, exe, layer),
    }
}

/// Writes `text` to `path` whole or not at all.
fn write_whole(path: &Path, text: &str) -> bool {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text).is_ok() && std::fs::rename(&tmp, path).is_ok()
}

/// The sites of the image whose file bytes are `file`, whose BLAKE3 is
/// `blake3` and whose SHA-256 `sha256` computes: from the list saved in
/// `dir` for this executable and layer, else from a scan, then saved there
/// (a list that cannot be written only costs the next start a scan).
///
/// The list is named by the executable's SHA-256 and holds both hashes. The
/// SHA-256 of the title's executable takes a tenth of a second, the BLAKE3
/// none ([`crate::prepare`] has it): a key file named by the BLAKE3 says
/// which list is this executable's, and the SHA-256 is computed only when
/// that key does not lead to a list that holds this BLAKE3.
pub(crate) fn sites(
    file: &[u8],
    info: &larp_pe::ImageInfo,
    blake3: &[u8; 32],
    sha256: impl FnOnce() -> [u8; 32],
    layer: &[u8; 32],
    dir: Option<&Path>,
) -> (Scan, Source, list::ExeId) {
    let key = dir.map(|d| d.join(list::key_name(blake3)));
    let keyed = key
        .as_ref()
        .and_then(|k| std::fs::read_to_string(k).ok())
        .and_then(|text| list::parse_key(&text));
    if let (Some(dir), Some(sha256)) = (dir, keyed) {
        let exe = list::ExeId {
            sha256,
            blake3: *blake3,
        };
        if let Ok(scan) = read_list(dir, &exe, layer) {
            return (scan, Source::List, exe);
        }
    }
    let exe = list::ExeId {
        sha256: sha256(),
        blake3: *blake3,
    };
    let refusal = match dir.map(|d| read_list(d, &exe, layer)) {
        None => list::Refusal::Missing,
        Some(Ok(scan)) => {
            if let Some(key) = &key {
                write_whole(key, &list::key_text(&exe.sha256));
            }
            return (scan, Source::List, exe);
        }
        Some(Err(refusal)) => refusal,
    };
    let scan = scan::scan(&scan::Image::new(file, info));
    let saved = dir.is_some_and(|d| {
        write_whole(
            &d.join(list::file_name(&exe.sha256)),
            &list::to_text(&scan, &exe, layer),
        )
    }) && key.is_some_and(|k| write_whole(&k, &list::key_text(&exe.sha256)));
    (scan, Source::Scan(refusal, saved), exe)
}

/// The layer's identity in a saved list: the scan's rules, the crate's
/// version, and the layer's executable (its size and time of writing, which
/// a new build changes; its bytes would cost a read of it at every start).
pub(crate) fn layer_identity() -> [u8; 32] {
    let mut hash = blake3::Hasher::new();
    hash.update(b"jlvi-native-eager");
    hash.update(&scan::SCAN_VERSION.to_le_bytes());
    hash.update(env!("CARGO_PKG_VERSION").as_bytes());
    if let Some(meta) = std::env::current_exe()
        .ok()
        .and_then(|exe| std::fs::metadata(exe).ok())
    {
        hash.update(&meta.len().to_le_bytes());
        if let Some(nanos) = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        {
            hash.update(&nanos.as_nanos().to_le_bytes());
        }
    }
    *hash.finalize().as_bytes()
}

/// `name:count,...`, or `none`.
pub(crate) fn counts<K: Copy>(
    map: &BTreeMap<K, usize>,
    name: impl Fn(K) -> &'static str,
) -> String {
    if map.is_empty() {
        return "none".into();
    }
    map.iter()
        .map(|(&k, n)| format!("{}:{n}", name(k)))
        .collect::<Vec<_>>()
        .join(",")
}

/// What the pass did at one load.
#[derive(Debug, Clone, Default)]
pub(crate) struct Outcome {
    pub(crate) patched: BTreeMap<Kind, usize>,
    pub(crate) skipped: BTreeMap<Reason, usize>,
}

impl Outcome {
    pub(crate) fn patched_count(&self) -> usize {
        self.patched.values().sum()
    }

    pub(crate) fn skipped_count(&self) -> usize {
        self.skipped.values().sum()
    }
}

#[cfg(windows)]
pub(crate) use host::rewrite_at_load;
#[cfg(all(windows, test))]
pub(crate) use host::{rewrite_at_load_in, write_sites};

#[cfg(windows)]
mod host {
    use super::rewrite::{self, Applied, Block, Rewrite, Write};
    use super::scan::{self, Missing, Reason, Site};
    use super::{Outcome, Source, Switches};
    use crate::console_insn::native;
    use crate::prepare::PreparedImage;
    use std::path::Path;
    use windows_sys::Win32::System::Diagnostics::Debug::FlushInstructionCache;
    use windows_sys::Win32::System::Memory::{
        MEM_RELEASE, PAGE_EXECUTE_READ, PAGE_EXECUTE_READWRITE, VirtualFree, VirtualProtect,
    };
    use windows_sys::Win32::System::Threading::GetCurrentProcess;

    const PAGE: usize = 0x1000;

    /// Rewrites, in the image `prepared` mapped at `base`, the sites of the
    /// instructions this host lacks, and logs what it did; the list of sites
    /// is kept in the cache's `native` folder. Never fails the load: what is
    /// not rewritten stays with the first execution.
    ///
    /// # Safety
    /// `base` is `prepared` just mapped, and no title code runs yet.
    pub(crate) unsafe fn rewrite_at_load(base: usize, prepared: &PreparedImage) {
        if !super::enabled() {
            tracing::info!(
                "native: rewriting at load off ({}=0); each site waits for its first execution",
                super::SWITCH
            );
            return;
        }
        let dir = larp_core::Config::load()
            .and_then(|c| c.cache_subdir("native"))
            .ok();
        // SAFETY: forwarded from the caller.
        if unsafe { rewrite_at_load_in(base, prepared, dir.as_deref()) }.is_some() {
            // The pass succeeded (from a scan or the list): no site is
            // rewritten where it faults from now on, for the whole process,
            // unless LARP_PATCH_AT_RUNTIME=1 (JLVI 0.6, after natif-verif).
            // Here and not in `rewrite_at_load_in`, which tests call in the
            // process the other tests share.
            let runtime = super::super::pass_at_load_succeeded();
            tracing::info!(
                "native: runtime_patch={} (a site that faults is {}; {}=1 rewrites at the first fault)",
                if runtime { "on" } else { "off" },
                if runtime { "rewritten at its first fault" } else { "only emulated, never rewritten while the title runs" },
                "LARP_PATCH_AT_RUNTIME"
            );
        }
    }

    /// What [`rewrite_at_load_in`] did (the log says it; the tests read it).
    #[derive(Debug, Clone)]
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) struct AtLoad {
        pub(crate) outcome: Outcome,
        pub(crate) source: Source,
    }

    /// [`rewrite_at_load`]'s work, the list kept in `dir`; None when this
    /// host lacks none of the instructions.
    ///
    /// # Safety
    /// As [`rewrite_at_load`].
    pub(crate) unsafe fn rewrite_at_load_in(
        base: usize,
        prepared: &PreparedImage,
        dir: Option<&Path>,
    ) -> Option<AtLoad> {
        let missing = Missing::host();
        if !missing.any() {
            tracing::debug!(
                "native: the processor has every instruction of the console's; nothing to rewrite"
            );
            return None;
        }
        let started = std::time::Instant::now();
        let layer = super::layer_identity();
        let (scan, source, exe) = super::sites(
            &prepared.bytes,
            &prepared.info,
            prepared.original_hash.as_bytes(),
            || prepared.original_sha256(),
            &layer,
            dir,
        );
        let switches = Switches::from_env();
        let chosen = super::choose(&scan, missing, switches);
        let mut outcome = Outcome {
            skipped: chosen.skipped.clone(),
            ..Outcome::default()
        };
        // SAFETY: forwarded from the caller.
        unsafe {
            write_sites(
                base,
                prepared.info.size_of_image as usize,
                &scan::code_sections(&prepared.info),
                &chosen.sites,
                &mut outcome,
            )
        };
        // The `native:` line counts them with the `clzero` pass's
        // (natif-compteur).
        crate::native_stats::patched_at_load(outcome.patched_count());
        let ms = started.elapsed().as_secs_f64() * 1e3;
        let from = match source {
            Source::List => "list",
            Source::Scan(..) => "scan",
        };
        let list = match source {
            Source::List => "used".to_owned(),
            Source::Scan(refusal, saved) => format!(
                "{}{}",
                refusal.name(),
                if saved { ",saved" } else { ",not_saved" }
            ),
        };
        tracing::info!(
            "native: patched_at_load={} from={from} in {ms:.1} ms skipped={} reasons={} kinds={} missing={} list={list} functions={} sha256={}",
            outcome.patched_count(),
            outcome.skipped_count(),
            super::counts(&outcome.skipped, Reason::name),
            super::counts(&outcome.patched, super::scan::Kind::name),
            missing.names(),
            scan.stats.functions,
            &super::list::file_name(&exe.sha256)[..16],
        );
        Some(AtLoad { outcome, source })
    }

    /// The form of `site` in the image mapped at `base`, its code sections
    /// `code` (offset, length): read again from the image as it is mapped,
    /// natif-instructions' native forms at the address they run from, and
    /// refused ([`Reason::Bytes`]) unless the bytes there are the ones the
    /// scan found and decode as its form.
    ///
    /// # Safety
    /// `base` and `code` describe a mapped image whose code is readable.
    unsafe fn form_at(base: usize, code: &[(u32, u32)], site: &Site) -> Result<Rewrite, Reason> {
        let &(rva, len) = code
            .iter()
            .find(|&&(rva, len)| site.rva >= rva && site.rva - rva < len)
            .ok_or(Reason::Bytes)?;
        let lo = site.rva.saturating_sub(native::BEFORE as u32).max(rva);
        let hi = (u64::from(site.rva) + super::super::WINDOW as u64)
            .min(u64::from(rva) + u64::from(len)) as u32;
        // SAFETY: bytes of a code section of the mapped image, read before
        // any of them is written (the slice ends with this function).
        let view =
            unsafe { std::slice::from_raw_parts((base + lo as usize) as *const u8, (hi - lo) as usize) };
        let at = (site.rva - lo) as usize;
        let ip = base as u64 + u64::from(site.rva);
        let (form, n) = rewrite::thunk_for(view, at, ip).map_err(|_| Reason::Bytes)?;
        if view.get(at..at + n) != Some(&site.bytes[..]) || form.kind() != site.kind {
            return Err(Reason::Bytes);
        }
        Ok(form)
    }

    /// Writes the sites, each whose bytes are still the ones found: the
    /// native forms with natif-instructions' [`native::rewrite_in`] (each
    /// thunk placed near its site, with its unwind data), the others with
    /// this module's block of thunks placed near the image. A site whose
    /// bytes differ is counted [`Reason::Bytes`], one whose thunk cannot be
    /// placed within reach [`Reason::Reach`]; neither is written.
    ///
    /// # Safety
    /// As [`rewrite_at_load`]; `size` is the image's, `code` its code
    /// sections (offset, length).
    pub(crate) unsafe fn write_sites(
        base: usize,
        size: usize,
        code: &[(u32, u32)],
        sites: &[&Site],
        outcome: &mut Outcome,
    ) {
        if sites.is_empty() {
            return;
        }
        let mut forms: Vec<(&Site, Rewrite)> = Vec::with_capacity(sites.len());
        for &site in sites {
            // SAFETY: forwarded from the caller.
            match unsafe { form_at(base, code, site) } {
                Ok(form) => forms.push((site, form)),
                Err(reason) => *outcome.skipped.entry(reason).or_default() += 1,
            }
        }
        let thunks = rewrite::thunks_of(forms.iter().map(|(_, f)| f));
        let block = Block::new(&thunks);
        let block_base = if thunks.is_empty() {
            0
        } else {
            // SAFETY: forwarded from the caller.
            match unsafe { place(base, size, &block) } {
                Ok(at) => at as u64,
                Err(why) => {
                    tracing::warn!(
                        "native: the block of thunks cannot be placed ({why}); its sites wait for their first execution"
                    );
                    0
                }
            }
        };
        let mut writes: Vec<Write> = Vec::with_capacity(forms.len());
        for (site, form) in forms {
            match rewrite::write_for(site, form, base as u64, &block, block_base) {
                Ok(w) => writes.push(w),
                Err(reason) => *outcome.skipped.entry(reason).or_default() += 1,
            }
        }
        writes.sort_by_key(Write::rva);
        let mut applied = Applied::default();
        // Runs of the pages that hold sites, each made writable once. Only
        // pages a site touches: a page between two sites may be another
        // section's, with another protection.
        let mut i = 0;
        while i < writes.len() {
            let first = writes[i].rva() as usize & !(PAGE - 1);
            let mut last = (writes[i].rva() as usize + writes[i].len()).next_multiple_of(PAGE);
            let mut j = i + 1;
            while j < writes.len() && (writes[j].rva() as usize) < last {
                last = last.max((writes[j].rva() as usize + writes[j].len()).next_multiple_of(PAGE));
                j += 1;
            }
            let (at, len) = (base + first, last - first);
            let mut was = 0;
            // SAFETY: pages of the image's code, made writable while the
            // sites in them change, then given their protection back; no
            // title code runs yet.
            unsafe {
                if VirtualProtect(at as _, len, PAGE_EXECUTE_READWRITE, &mut was) == 0 {
                    *outcome.skipped.entry(Reason::Bytes).or_default() += j - i;
                    i = j;
                    continue;
                }
                let code = std::slice::from_raw_parts_mut(at as *mut u8, len);
                rewrite::apply(code, first as u32, &writes[i..j], &mut applied);
                VirtualProtect(at as _, len, was, &mut was);
                FlushInstructionCache(GetCurrentProcess(), at as _, len);
            }
            i = j;
        }
        for &(_, kind) in &applied.patched {
            *outcome.patched.entry(kind).or_default() += 1;
        }
        if !applied.refused.is_empty() {
            *outcome.skipped.entry(Reason::Bytes).or_default() += applied.refused.len();
        }
        if !applied.unreached.is_empty() {
            *outcome.skipped.entry(Reason::Reach).or_default() += applied.unreached.len();
        }
    }

    /// Writes `block` into memory of ours within `rel32` reach of the image,
    /// executable. Its address. (Its thunks are leaves: no unwind data.)
    ///
    /// # Safety
    /// `base` and `size` describe a mapped image.
    unsafe fn place(base: usize, size: usize, block: &Block) -> Result<usize, String> {
        let len = block.bytes.len().next_multiple_of(PAGE);
        let at = crate::tls::near_block(base, size, len).map_err(|e| e.to_string())?;
        // SAFETY: a fresh writable block of `len` bytes, which holds them.
        unsafe {
            std::ptr::copy_nonoverlapping(block.bytes.as_ptr(), at, block.bytes.len());
            let mut was = 0;
            if VirtualProtect(at as _, len, PAGE_EXECUTE_READ, &mut was) == 0 {
                VirtualFree(at as _, 0, MEM_RELEASE);
                return Err("the thunk block cannot be made executable".into());
            }
            FlushInstructionCache(GetCurrentProcess(), at as _, len);
        }
        Ok(at as usize)
    }
}
