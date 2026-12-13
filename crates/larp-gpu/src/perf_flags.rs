//! Environment-variable feature flags for GPU CPU-overhead optimizations.
//! Every optimization defaults to ON; set `<FLAG>=0` or `<FLAG>=off` to
//! disable it for A/B testing without rebuilding.

use std::sync::OnceLock;

#[inline]
pub(crate) fn env_bool(cell: &OnceLock<bool>, var: &str, label: &str) -> bool {
    *cell.get_or_init(|| {
        let on = flag_on(std::env::var_os(var).as_deref());
        tracing::info!(on, "perf: {label} ({var})");
        on
    })
}

/// Whether a flag's value leaves its optimization on: unset, or anything but
/// `0` / `off`. The value is trimmed first: `set LARP_UPLOAD_ARENA_SHARED=0 ` in a
/// `.cmd` keeps the space, and the switch must still turn the path off.
fn flag_on(value: Option<&std::ffi::OsStr>) -> bool {
    value
        .and_then(|v| v.to_str())
        .map(str::trim)
        .is_none_or(|v| v != "0" && !v.eq_ignore_ascii_case("off"))
}

/// (JLVI.) A flag that is off unless asked: on only for `1`, `on`, `true`
/// or `yes` (trimmed, any case). For the ports of vodka's pull requests not
/// merged upstream, each kept off until a measurement in play shows a gain.
#[inline]
pub(crate) fn env_bool_asked(cell: &OnceLock<bool>, var: &str, label: &str) -> bool {
    *cell.get_or_init(|| {
        let on = flag_asked(std::env::var_os(var).as_deref());
        tracing::info!(on, "perf: {label} ({var})");
        on
    })
}

/// Whether an off-by-default flag's value turns it on.
fn flag_asked(value: Option<&std::ffi::OsStr>) -> bool {
    value.and_then(|v| v.to_str()).map(str::trim).is_some_and(|v| {
        ["1", "on", "true", "yes"].iter().any(|asked| v.eq_ignore_ascii_case(asked))
    })
}

/// (JLVI, vodka PR #678 by Altroo, not merged upstream.) The relay
/// (`host::relay_worker`) takes the landable front of the line without
/// copying every fence first, and reuses its batch and its list of the
/// writes in hand (`LARP_RELAY_REUSE`, default off: vodka 0.6.3's way).
#[inline]
pub(crate) fn relay_reuse() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool_asked(&ON, "LARP_RELAY_REUSE", "relay batches reused, stop at the first unfinished flight")
}

/// (JLVI, vodka PR #949 by MrHumanRebel, not merged upstream, from LarpCity
/// PR #5698's `f873512e`.) A texture drain's slots are made again on a
/// thread of their own (`larp-drain-mirrors`) while the submission's thread
/// sends the rest ahead of its lists, then by both until the last
/// (`host::mirror_aside`, `LARP_DRAIN_ASIDE`, default off: all on the
/// submission's thread, as vodka 0.6.3).
#[inline]
pub(crate) fn drain_aside() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool_asked(&ON, "LARP_DRAIN_ASIDE", "drained slots made again on a second thread too")
}

/// (JLVI, vodka PR #725 by Altroo, not merged upstream.) A pipeline key's
/// text takes its blend targets' part from the creating thread's last four
/// blend descriptions instead of formatting the eight targets again
/// (`pipeline::host::GraphicsState::write_blend`, the same bytes;
/// `LARP_BLEND_TEXT_REUSE`, default off: formatted each time, as vodka 0.6.3).
#[inline]
pub(crate) fn blend_text_reuse() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool_asked(&ON, "LARP_BLEND_TEXT_REUSE", "pipeline keys reuse recent blend texts")
}

/// (JLVI, vodka PR #701 by Altroo, not merged upstream.) Replay's reader of
/// the title's creations (`pipeline::created`) keeps one copy of each
/// byte-identical graphics stream of the file, and the pipelines queued from
/// it share its decoded state while it is in use
/// (`LARP_REPLAY_SHARED_STATES`, default off: each record its own, as
/// vodka 0.6.3). Keys, files and caches are the same either way.
#[inline]
pub(crate) fn replay_shared_states() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool_asked(&ON, "LARP_REPLAY_SHARED_STATES", "replay shares identical graphics states")
}

/// (JLVI, vodka PR #698 by Altroo, not merged upstream.) Replay reads each
/// stored shader container into a buffer of its own (not the whole file,
/// then a copy), keeps the hash from that reading, and resolves each
/// container once in the shared table, whatever the number of pipelines
/// naming it (`pipeline::created::containers`, `LARP_REPLAY_SHADERS_ONCE`,
/// default off: as vodka 0.6.3). The shaders and their hashes are the same.
#[inline]
pub(crate) fn replay_shaders_once() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool_asked(&ON, "LARP_REPLAY_SHADERS_ONCE", "replay resolves each stored shader once")
}

/// Texture events' upload arenas (`crate::texevents`): one thread makes the
/// next arena while the others wait for it, arenas made and not needed are
/// kept as spares, and the next is made in the background while the current
/// one is in use (`LARP_UPLOAD_ARENA_SHARED`, default on). Off: every
/// thread short of room makes an arena of its own and all but one are let go.
#[inline]
pub(crate) fn upload_arena_shared() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(&ON, "LARP_UPLOAD_ARENA_SHARED", "shared texture upload arenas")
}

/// Heaps of placed buffers (`crate::heaps`): one thread at a time makes a
/// heap of a kind and the others short of room wait for it; upload heaps are
/// made ahead in the background when their room runs low
/// (`LARP_HEAP_GROW_ONE`, default on).
#[inline]
pub(crate) fn heap_grow_one() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(
        &ON,
        "LARP_HEAP_GROW_ONE",
        "one heap creation per kind at a time, upload heaps ahead",
    )
}

/// Read-only title textures committed not resident and made resident by the
/// paging queue, the host queues waiting for it (`crate::residency`,
/// `LARP_ASYNC_RESIDENT`, default on).
#[inline]
pub(crate) fn async_resident() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(&ON, "LARP_ASYNC_RESIDENT", "asynchronous residency of new read-only textures")
}

/// Refill spares in the background once a quarter of the arena is used.
#[inline]
pub(crate) fn upload_arena_ahead() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(&ON, "LARP_UPLOAD_ARENA_AHEAD", "background texture upload arena refill")
}

/// Retain bounded upload capacity across bursts, subject to memory pressure.
#[inline]
pub(crate) fn upload_heap_retain() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(&ON, "LARP_UPLOAD_HEAP_RETAIN", "bounded upload heap reserve")
}

// ---- vodka's open pull requests on the card's memory (JLVI, 12/12) ----
//
// The changes of strategy ported from skuza-oss/vodka's open PRs #961, #971,
// #947, #945 and #944 (GPL-3.0-or-later) are each behind a switch that is OFF
// unless set to `1`, `on`, `true` or `yes`, until a measure on a long game
// says otherwise. Off, each path is the one before the port. Each switch is
// runtime-only (`crate::pipeline::manifest`'s `RUNTIME_ONLY`): none changes a
// translation, a root signature, a description or a static sampler.

/// Whether an opt-in switch's value turns it on: `1`, `on`, `true` or `yes`
/// (any case, spaces around); unset or anything else leaves it off.
fn opt_in(value: Option<&std::ffi::OsStr>) -> bool {
    value
        .and_then(|v| v.to_str())
        .map(|v| v.trim().to_ascii_lowercase())
        .is_some_and(|v| matches!(v.as_str(), "1" | "on" | "true" | "yes"))
}

/// An opt-in switch ([`opt_in`]), read once and said in the log.
pub(crate) fn env_opt_in(cell: &OnceLock<bool>, var: &str, label: &str) -> bool {
    *cell.get_or_init(|| {
        let on = opt_in(std::env::var_os(var).as_deref());
        tracing::info!(on, "card memory: {label} ({var}, off unless 1)");
        on
    })
}

/// vodka PR #961 (weedeater-png): the view heaps' slots that show a top level
/// the title ended let go of it at once (`crate::rt` `ended`), and show the
/// empty top level from the next dispatch that reads them until a build there
/// has run. Off: they keep the last one they showed until the title writes
/// them again or a build there has run, as before.
pub(crate) fn rt_slots_let_go() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_opt_in(&ON, "LARP_RT_SLOTS_LET_GO", "slots of an ended top level let go of it")
}

/// vodka PR #961 (weedeater-png): the textures made for views the title
/// placed in its own memory (`crate::resource` `PLACED_TEXTURES`, kept for the
/// run before) let go of their host copies when that memory is released, the
/// title's object there ends, or an alias-pool placement there is superseded
/// (`crate::resource::release_placed_in`). A view of the address used again
/// gets a new texture and copy. Off: they are kept for the run, as before.
pub(crate) fn placed_textures_let_go() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_opt_in(&ON, "LARP_PLACED_TEXTURES_LET_GO", "placed textures let go with their memory")
}

/// vodka PR #971 (weedeater-png), the texture heaps: on a card whose budget is
/// under 10 GiB the texture pools' blocks are 32 MiB (`crate::texheap`
/// `select_block_size`; 128 MiB before where the start had 4 GiB of room);
/// at or over the card's target their empty blocks are let go at once and
/// once a second (`d3d12ma` `g_LarpOverBudget`, `LarpTrimEmptyBlocks`); the
/// compaction looks pool by pool, moves sparse heaps into the fullest sparse
/// one, places a move in the fullest heap with room other than the one it
/// leaves (`LarpAllocateDenser`) and passes a heap over after two refusals
/// (16 a look); a texture is not made early while the card may not grow.
/// Off: as before.
pub(crate) fn texheap_tight() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_opt_in(&ON, "LARP_TEXHEAP_TIGHT", "texture heaps of 32 MiB under 10 GiB, compaction and trim (vodka #971)")
}

/// vodka PR #971 (weedeater-png), the fixed chunk heaps: the streamed
/// geometry's chunks of 4 MiB or less and the structures' slabs of 4 MiB or
/// less in the 4 MiB heaps of `crate::heaps` `Kind::CardTilesFixed`, apart
/// from the buffers a frame makes, and an idle spare of those heaps let go
/// under pressure as the card's buffer heaps' is. Off: as before (geometry
/// and slabs in the card's buffer heaps).
pub(crate) fn fixed_chunk_heaps() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_opt_in(&ON, "LARP_FIXED_CHUNK_HEAPS", "geometry chunks and structure slabs in 4 MiB heaps (vodka #971)")
}

/// vodka PR #947 (MrHumanRebel, from LarpCity PR #5698): the kept store's
/// trim and the texture heaps' compaction once a frame on a thread of their
/// own (`larp-mip-compaction`), the moved textures placed with no lock held
/// and the moves made where nothing changed meanwhile (`crate::mips`
/// `compact_look`). Off: on the submission's thread, under the handles' lock
/// tried (a look skipped while a storage worker holds it), as before.
pub(crate) fn compact_thread() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_opt_in(&ON, "LARP_COMPACT_THREAD", "texture compaction on a thread of its own (vodka #947)")
}

/// vodka PR #944 (MrHumanRebel, from LarpCity PR #5694): the title's two 4K
/// interface targets and its standalone 4K depth target made 1920x1080 on a
/// card under 10 GB whose display shows 1080 lines or fewer (`crate::ui_half`),
/// the draws into them halved. A display of more lines (2560x1440 among
/// them) is never halved, switch or not. Off: as before.
pub(crate) fn ui_half() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_opt_in(&ON, "LARP_UI_HALF", "4K interface targets at half size on a 1080p display (vodka #944)")
}

/// vodka PR #945 (MrHumanRebel, from LarpCity PR #5692): the streamed
/// geometry's reserved buffers in chunks of 1 MiB (`crate::pieces`, 4 MiB
/// before), a piece put first where its chunks have memory, the chunks in
/// heaps of 16 MiB of their own (`crate::heaps` `Kind::CardTiles`), moved out
/// of heaps at most three quarters taken into fuller ones (a copy and a tile
/// mapping on the graphics queue, `crate::sparse` `moves`), an idle chunk
/// unmapped after 250 ms instead of 2 s past the card's target. Off: as
/// before. With it, `LARP_FIXED_CHUNK_HEAPS` keeps only the structures' slabs
/// and chunks.
pub(crate) fn geometry_chunk_heaps() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_opt_in(&ON, "LARP_GEOMETRY_CHUNK_HEAPS", "geometry chunks of 1 MiB in heaps of their own, moved (vodka #945)")
}

// ---- stability (JLVI 0.5.3, jalon 234) ----
//
// Upstream fixes ported behind a switch that is OFF unless set to `1`, `on`,
// `true` or `yes` ([`opt_in`]): off, each path is JLVI 0.5.2's. Each switch is
// runtime-only (`crate::pipeline::manifest`'s `RUNTIME_ONLY`): none changes a
// translation, a root signature, a description or a static sampler.

/// A stability switch ([`opt_in`]), read once; its state is said in the log at
/// that first read, which comes at the start (the first descriptor heap, the
/// warm manifest's load).
pub(crate) fn env_stability(cell: &OnceLock<bool>, var: &str, label: &str) -> bool {
    *cell.get_or_init(|| {
        let on = opt_in(std::env::var_os(var).as_deref());
        tracing::info!(
            on,
            "stabilite : {label} : {} ({var}, eteint sauf 1, on, true ou yes)",
            if on { "ACTIVE" } else { "eteint" }
        );
        on
    })
}

/// (JLVI 0.5.3, vodka PR #1272, a port of larpcity #4133 by ZerefDragnee1l.)
/// A sampler heap's null fill covers the title's slots only and leaves the
/// linear fallback samplers its making wrote in `count..size`, and the fill's
/// staging block is no larger than the fill (`descriptor::host`
/// `null_fill_plan`; `LARP_KEEP_SAMPLER_FALLBACKS`). Off: every slot filled
/// with the point sampler through a block of 65,536 slots, as 0.5.2.
pub(crate) fn keep_sampler_fallbacks() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_stability(&ON, "LARP_KEEP_SAMPLER_FALLBACKS", "samplers de repli du tas des samplers gardes (vodka #1272)")
}

/// (JLVI 0.5.3, vodka PR #1314.) The warm manifest is kept one file per
/// identity beside the blobs (`warm-manifest-v1-<identity>.bin`): a run of
/// another identity sharing the folder no longer replaces this one's. The
/// legacy `warm-manifest-v1.bin` is read where it is of this run's identity,
/// and is never written again. The mappings are saved even in a run that makes
/// no new blob, and the start's blob results are said once
/// (`pipeline::manifest`, `pipeline::blobs`; `LARP_WARM_MANIFEST_SCOPED`). Off:
/// one file, replaced by a run of another identity, saved with new creations
/// or blobs and at the end, as 0.5.2. The blobs and their names never change.
pub(crate) fn warm_manifest_scoped() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_stability(&ON, "LARP_WARM_MANIFEST_SCOPED", "manifeste chaud : un fichier par identite (vodka #1314)")
}

// ---- JLVI 0.5.3, processor lot A (jalon 234): the layer's group ----
//
// Ports for CPU time per frame, each behind a switch that is OFF unless asked,
// so that JLVI 0.5.2's paths are the default. They come in two groups, each
// with one switch, for A/B series: `LARP_CPU_A_LAYER` (this crate, below) and
// `LARP_CPU_A_THREADS` (`larp_hle`: the title's threads). An item's own
// switch, when set to something (not empty), wins over its group's: with
// `LARP_CPU_A_LAYER=1 LARP_LIST7_BORROW=0` every item of the group is on but
// that one. Each switch is runtime-only (`crate::pipeline::manifest`'s
// `RUNTIME_ONLY`): none changes a translation, a root signature, a
// description, a static sampler or a pipeline blob's name or file.

/// `LARP_CPU_A_LAYER`: every item of the layer's group of lot A at once
/// (`LARP_LIST7_BORROW`, `LARP_BLOB_BORROW`, `LARP_PASS_NO_ECHO`,
/// `LARP_LATE_MOST`), each unless its own switch says otherwise. Off unless
/// `1`, `on`, `true` or `yes`.
pub(crate) fn cpu_a_layer() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool_asked(&ON, "LARP_CPU_A_LAYER", "CPU lot A, the layer's group (JLVI 0.5.3, jalon 234)")
}

/// Whether an item of a group is on: its own switch's value when it is set to
/// something ([`flag_asked`]: `1`, `on`, `true` or `yes`; anything else is
/// off), else its group's.
fn item_asked(own: Option<&std::ffi::OsStr>, group: bool) -> bool {
    match own.and_then(|v| v.to_str()).map(str::trim) {
        Some(v) if !v.is_empty() => flag_asked(own),
        _ => group,
    }
}

/// An item of a group ([`item_asked`]), read once and said in the log with
/// where its state came from.
fn env_item(cell: &OnceLock<bool>, var: &str, group: fn() -> bool, group_var: &str, label: &str) -> bool {
    *cell.get_or_init(|| {
        let own = std::env::var_os(var);
        let by_own = own.as_deref().and_then(|v| v.to_str()).is_some_and(|v| !v.trim().is_empty());
        let on = item_asked(own.as_deref(), group());
        let from = if by_own { var } else { group_var };
        tracing::info!(on, from, "perf: {label} ({var}, else {group_var})");
        on
    })
}

/// vodka PR #1329 (skuza-oss/vodka, open, 7ad07f1716): every host list already
/// holds its `ID3D12GraphicsCommandList7` (`crate::host::HostList::list7`,
/// queried once when the list is made, and required of the host device), so
/// recording borrows the methods it inherits from List1 and List2 from it
/// instead of a `QueryInterface` and `Release` each time: the zeroing of a
/// list's indirect budget in the card's memory (`WriteBufferImmediate`, once
/// a recording that clamps indirect work) and the check before that budget is
/// made (once a list), and a resolve of a larger source clipped to its
/// destination (`ResolveSubresourceRegion`). The same calls with the same
/// arguments on the same list. (The PR's three places in `crate::rt` are not
/// ported: JLVI 0.5.3 leaves that file as it is.) Off: asked again each time,
/// as JLVI 0.5.2.
pub(crate) fn list7_borrow() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_item(
        &ON,
        "LARP_LIST7_BORROW",
        cpu_a_layer,
        "LARP_CPU_A_LAYER",
        "recording borrows the list's ID3D12GraphicsCommandList7, no QueryInterface for List1/List2 (vodka #1329)",
    )
}

/// vodka PR #1321 (skuza-oss/vodka, open, b218d2253e): a pipeline blob read
/// from the disk cache and found valid (header, length and BLAKE3 checked as
/// before) is kept in the buffer it was read into, and the driver's creation
/// call borrows its payload (`crate::pipeline::blobs` `CachedBlob`), instead
/// of copying the whole payload into a new `Arc` first: one allocation and N
/// bytes of copying less per disk hit, and one buffer at a time. The entries'
/// names (the cache key), files, header and validation, the warm manifest and
/// what the driver is given are the same. Off: copied, as JLVI 0.5.2.
pub(crate) fn blob_borrow() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_item(
        &ON,
        "LARP_BLOB_BORROW",
        cpu_a_layer,
        "LARP_CPU_A_LAYER",
        "pipeline blobs read from disk lent to the driver, no copy of the payload (vodka #1321)",
    )
}

/// vodka PR #1249 (skuza-oss/vodka, open), larp-amd 4.7's `LARP_PASS_ECHO`
/// (5414ec2a3b, after larp-amd-refined d7f9d664, GPL-3.0): the heap pass over
/// the buffer views (`crate::draw`) no longer names the slots it makes itself
/// for the next pass (`crate::descriptor::host::HeapPassWalk`), which then
/// looked at them a second time and found them the same (larp-amd: about 450
/// of the 900 slots a pass looked at, 1.5 ms of 7 a frame on their profile).
/// A slot the title writes on another thread meanwhile is named as before.
/// larp-amd has it on and `LARP_PASS_ECHO=1` brings the echo back; here the
/// switch is the other way round, so that unset is JLVI 0.5.2's echo.
pub(crate) fn pass_no_echo() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_item(
        &ON,
        "LARP_PASS_NO_ECHO",
        cpu_a_layer,
        "LARP_CPU_A_LAYER",
        "the heap pass does not name the slots it makes itself for the next pass (vodka #1249, larp-amd PASS_ECHO)",
    )
}

/// Reads the layer's switches of lot A once, at the start, so that each says
/// its state in the log even if what it changes never runs.
pub(crate) fn say_cpu_a_layer() {
    let _ = cpu_a_layer();
    let _ = list7_borrow();
    let _ = blob_borrow();
    let _ = pass_no_echo();
}

#[cfg(test)]
mod cpu_a_tests {
    use super::item_asked;
    use std::ffi::OsStr;

    /// (JLVI 0.5.3, lot A.) An item follows its group unless its own switch
    /// is set: then its own value decides, off included.
    #[test]
    fn an_item_follows_its_group_unless_its_own_switch_is_set() {
        for group in [false, true] {
            assert_eq!(item_asked(None, group), group);
            for unset in ["", " ", "\t\r\n"] {
                assert_eq!(item_asked(Some(OsStr::new(unset)), group), group, "{unset:?}");
            }
            for on in ["1", " 1 ", "on", "TRUE", "yes"] {
                assert!(item_asked(Some(OsStr::new(on)), group), "{on:?}");
            }
            for off in ["0", "off", "no", "false", "2", "anything"] {
                assert!(!item_asked(Some(OsStr::new(off)), group), "{off:?}");
            }
        }
    }

    /// (JLVI 0.5.3, lot A.) Nothing asked, the layer's group and its items
    /// are off: JLVI 0.5.2's paths.
    #[test]
    fn the_layer_group_and_its_items_are_off_by_default() {
        let unset = |var: &str| std::env::var_os(var).is_none();
        if unset("LARP_CPU_A_LAYER") {
            assert!(!super::cpu_a_layer());
            if unset("LARP_LIST7_BORROW") {
                assert!(!super::list7_borrow());
            }
            if unset("LARP_BLOB_BORROW") {
                assert!(!super::blob_borrow());
            }
            if unset("LARP_PASS_NO_ECHO") {
                assert!(!super::pass_no_echo());
            }
        }
    }
}

#[cfg(test)]
mod opt_in_tests {
    use super::opt_in;
    use std::ffi::OsStr;

    #[test]
    fn a_vram_switch_is_off_unless_asked_for() {
        assert!(!opt_in(None));
        for off in ["", "0", "off", "no", "false", "2", "anything"] {
            assert!(!opt_in(Some(OsStr::new(off))), "{off:?}");
        }
        for on in ["1", " 1 ", "on", "ON", "true", "Yes", "\t1\r\n"] {
            assert!(opt_in(Some(OsStr::new(on))), "{on:?}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::flag_on;
    use std::ffi::OsStr;

    #[test]
    fn unset_or_other_values_leave_the_optimization_on() {
        assert!(flag_on(None));
        assert!(flag_on(Some(OsStr::new("1"))));
        assert!(flag_on(Some(OsStr::new("on"))));
        assert!(flag_on(Some(OsStr::new(""))));
    }

    /// (JLVI.) The ports of vodka's open pull requests stay off unless asked.
    #[test]
    fn asked_flags_are_off_unless_one_on_or_true() {
        use super::flag_asked;
        assert!(!flag_asked(None));
        for v in ["", "0", "off", "no", "2", "enabled", " "] {
            assert!(!flag_asked(Some(OsStr::new(v))), "{v:?} should leave the flag off");
        }
        for v in ["1", "on", "ON", "true", "True", "yes", " 1 ", "on\r\n"] {
            assert!(flag_asked(Some(OsStr::new(v))), "{v:?} should turn the flag on");
        }
    }

    #[test]
    fn zero_or_off_turn_it_off_even_with_spaces() {
        for v in ["0", "off", "OFF", "Off", "0 ", " 0", "off ", "\t0\r\n"] {
            assert!(!flag_on(Some(OsStr::new(v))), "{v:?} should turn the flag off");
        }
    }
}
