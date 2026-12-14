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

/// (JLVI 0.6, MiniXS v2.2.0-rc.5 by Androtim, GPL-3.0-or-later.) The geometry
/// chunks' moves (`host` `tiles_move`, only with `LARP_GEOMETRY_CHUNK_HEAPS=1`)
/// are made on graphics submissions only, so that the moves' small list and the
/// pieces the chunks left, held until the submission has finished, wait for the
/// graphics queue they are sent on; and the whole payload of the moves (the
/// moved buffers, the heaps the copies read and write, the scratch) is held
/// that long, not only the pieces left (`LARP_TILES_MOVE_GUARD`). Off: on every
/// submission, the pieces left only, as JLVI 0.6.0. Next to the tile code of
/// `LARP_RT_DEFER_UNMAP` (left as it is): off until a measurement says.
pub(crate) fn tiles_move_guard() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_stability(&ON, "LARP_TILES_MOVE_GUARD", "deplacements de morceaux de geometrie gardes (MiniXS v2.2.0-rc.5)")
}

/// (JLVI 0.6, larpcity/larp#6491 by ExzoTikStyle, 3384f9f0, GPL-3.0-or-later.)
/// When the title releases a resource, the kept views of its table entries
/// (`descriptor::stage`, each holding a clone of the host copy) are retired at
/// once, after the view table's lock is let go (`stage::retire_released`), and
/// `Resource`'s drop forgets its views before it takes its host copy
/// (`LARP_RETIRE_RELEASED_VIEWS`). Off: their keys are cleared only and the
/// sweep lets them go up to four sweeps later, as JLVI 0.6.0.
pub(crate) fn retire_released_views() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_stability(
        &ON,
        "LARP_RETIRE_RELEASED_VIEWS",
        "vues gardees d'une ressource liberee retirees a la liberation, hors du verrou des vues (larpcity #6491)",
    )
}

/// (JLVI 0.6, larpcity/larp#6555 by vanya890 with owsware, fad4e5d2,
/// GPL-3.0-or-later.) A level of a loaded handle not yet sent to the card is
/// read from its upload memory (`mips::level_image`, `tight_upload`) with
/// AVX2 streaming loads (MOVNTDQA) where every row is 32-byte aligned, instead
/// of plain reads of write-combined memory, which can block for tens of
/// milliseconds; the same bytes (`LARP_MIPS_UPLOAD_STREAM`). Off: plain reads,
/// as JLVI 0.6.0.
pub(crate) fn mips_upload_stream() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool_asked(
        &ON,
        "LARP_MIPS_UPLOAD_STREAM",
        "unsent mip levels read from upload memory with streaming loads (larpcity #6555)",
    )
}

/// (JLVI 0.6, maj-soir-larpcity.) Reads the switches of the evening's
/// larpcity ports once, at the device's making, so that each says its state in
/// the log even if what it changes never runs.
pub(crate) fn say_maj_soir_larpcity() {
    let _ = retire_released_views();
    let _ = mips_upload_stream();
}

/// (JLVI 0.6, larpcity/larp#1450 via MiniXS v2.2.0-rc.6 by Androtim,
/// GPL-3.0-or-later.) WDDM residency priorities by tier
/// (`crate::residency_tiers`): render targets, depth textures and twins,
/// frame-generation and sharpening surfaces and the card's heaps of placed
/// buffers at `HIGH`, unordered-access textures and buffers and card memory the
/// CPU maps above `NORMAL`, upload, read-back and shared memory at `LOW`
/// (`LARP_RESIDENCY_PRIORITY`). Off: no priority is set but the alias pool's
/// (`crate::poolheap`, `LARP_RESIDENCY_ALIAS_POOL`), as JLVI 0.6.0. Off until a
/// measurement on a long game says: it changes what WDDM moves out of the card
/// first, not only a bound.
pub(crate) fn residency_priority() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_stability(&ON, "LARP_RESIDENCY_PRIORITY", "priorites de residence WDDM par palier (larpcity #1450, MiniXS v2.2.0-rc.6)")
}

/// (JLVI 0.6, larpcity/larp#6324 by ZerefDragnee1l and lysergia25, via MiniXS
/// v2.2.0-rc.5, GPL-3.0-or-later.) What D3D12 leaves undefined is bound defined:
/// a root constant buffer view the title did not set, or whose memory has no
/// host copy, reads the 64 KiB of zeros (a root shader resource view already
/// did); the stride and shift tables of a shader that picks buffers by view
/// heap slot read a table-sized buffer of zeros when no view heap is set; a
/// vertex or index buffer view is cut to the bytes its host copy has (`draw`).
/// ON unless `0` or `off` (`LARP_SAFE_VIEWS`): the escape hatch, should a
/// constant buffer view that read what the draw before left show otherwise.
/// Off: as JLVI 0.6.0. (The `port-larpcity-1213` branch has the same port
/// with this name off by default.)
pub(crate) fn safe_views() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool(&ON, "LARP_SAFE_VIEWS", "stabilite : vues racines non posees lues comme des zeros, vues de sommets et d'index coupees a leur copie (larpcity #6324)")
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

// ---- vodka-rdna (VGLALALA/vodka-rdna, GPL-3.0-or-later; JLVI 0.6, 13/12) ----
//
// Ports of vodka-rdna's changes. A change for every card is behind a switch
// OFF unless asked ([`env_stability`]), but for a pure fix with a test; a
// change for AMD cards runs only when the host GPU is AMD's
// (`larp_shader::emit::host_is_amd`), so an NVIDIA card keeps JLVI 0.6.0's
// paths. Each switch is runtime-only (`crate::pipeline::manifest`'s
// `RUNTIME_ONLY`, the vodka-rdna section) unless said otherwise.

/// (JLVI 0.6, vodka-rdna.) A switch whose default follows the host GPU: unset
/// (or empty), ON on an AMD card (vodka-rdna's default there) and OFF on any
/// other (JLVI 0.6.0's path); `1`, `on`, `true` or `yes` turn it on and any
/// other value off, on every card. Read once, after the host device is made
/// (`larp_shader::emit::set_host_amd` comes before [`say_vodka_rdna`]); its
/// state is said in the log at that first read.
pub(crate) fn env_vendor(cell: &OnceLock<bool>, var: &str, label: &str) -> bool {
    *cell.get_or_init(|| {
        let amd = larp_shader::emit::host_is_amd();
        let on = vendor_default(std::env::var_os(var).as_deref(), amd);
        tracing::info!(
            on,
            amd,
            "stabilite : {label} : {} ({var}, allume sur AMD, eteint ailleurs sauf 1, on, true ou yes)",
            if on { "ACTIVE" } else { "eteint" }
        );
        on
    })
}

/// [`env_vendor`]'s reading of a value: unset or empty, `amd`; else on only
/// for `1`, `on`, `true` or `yes` (trimmed, any case).
pub(crate) fn vendor_default(value: Option<&std::ffi::OsStr>, amd: bool) -> bool {
    match value.and_then(|v| v.to_str()).map(str::trim) {
        None | Some("") => amd,
        Some(v) => ["1", "on", "true", "yes"].iter().any(|asked| v.eq_ignore_ascii_case(asked)),
    }
}

#[cfg(test)]
mod vodka_rdna_tests {
    use super::vendor_default;
    use std::ffi::OsStr;

    /// (JLVI 0.6, vodka-rdna.) Unset, a vendor switch is on for AMD and off for
    /// any other card (JLVI 0.6.0's path on NVIDIA); a value decides on every card.
    #[test]
    fn a_vendor_switch_is_off_on_nvidia_unless_asked() {
        assert!(!vendor_default(None, false));
        assert!(vendor_default(None, true));
        for unset in ["", " ", "\t\r\n"] {
            assert!(!vendor_default(Some(OsStr::new(unset)), false), "{unset:?}");
            assert!(vendor_default(Some(OsStr::new(unset)), true), "{unset:?}");
        }
        for amd in [false, true] {
            for on in ["1", " 1 ", "on", "TRUE", "yes"] {
                assert!(vendor_default(Some(OsStr::new(on)), amd), "{on:?}");
            }
            for off in ["0", "off", "no", "false", "2"] {
                assert!(!vendor_default(Some(OsStr::new(off)), amd), "{off:?}");
            }
        }
    }
}

// Lot M (memory, ray tracing):

/// (JLVI 0.6, vodka-rdna `9cd83d0` by VGLALALA, v1.4.1-pre.1, issues #69, #52,
/// #35, #32, #88.) Past the system's own card memory budget (Windows pages card
/// memory out: hitches of seconds, 5-7 fps on 8 GB cards), the streaming
/// pressure may rise to its top (`cardmem` `Pressure::step`), and every card
/// heap empty for a second is let go, on any card (`heaps`
/// `trim_idle_card_spare`). `LARP_VRAM_OVER_BUDGET`, [`env_vendor`]: on by
/// default on AMD, off elsewhere (JLVI 0.6.0: the pressure holds at 2 past the
/// target, and only a tight card's heaps go, one at a time after 5 s).
pub(crate) fn vram_over_budget() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_vendor(&ON, "LARP_VRAM_OVER_BUDGET", "memoire de la carte au-dela du budget du systeme : pression jusqu'a 4, tas vides lacher apres 1 s (vodka-rdna 9cd83d0)")
}

/// (JLVI 0.6, vodka-rdna `9cd83d0`, issue #84.) The ray tracing work's UAV
/// barriers on what the title wrote are global (`rt` `scoped_or_global`):
/// before the index and position decoders, before the instance pass that waits
/// for prior work, before builds no preparation pass ordered, and after builds
/// on the title's scratch. `LARP_RT_GLOBAL_BARRIERS`, [`env_vendor`]: on by
/// default on AMD, off elsewhere (JLVI 0.6.0's scoped barriers).
pub(crate) fn rt_global_barriers() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_vendor(&ON, "LARP_RT_GLOBAL_BARRIERS", "barrieres globales du lancer de rayons sur ce que le titre ecrit (vodka-rdna 9cd83d0)")
}

/// (JLVI 0.6, vodka-rdna `aa1e59c`, from port-gellhorn.) How many of the first
/// frames that trace are held back (`rt` `held`): `LARP_RT_HOLD_FRAMES`, a
/// number; unset (or unreadable), 60 on AMD and 0 elsewhere (nothing held:
/// JLVI 0.6.0's path). Read once, after the host device is made; said in the
/// log then.
pub(crate) fn rt_hold_frames() -> u64 {
    static FRAMES: OnceLock<u64> = OnceLock::new();
    *FRAMES.get_or_init(|| {
        let amd = larp_shader::emit::host_is_amd();
        let frames = hold_frames_of(std::env::var("LARP_RT_HOLD_FRAMES").ok().as_deref(), amd);
        tracing::info!(
            frames,
            amd,
            on = frames > 0,
            "stabilite : premieres images du lancer de rayons retenues (vodka-rdna aa1e59c) : {} \
             (LARP_RT_HOLD_FRAMES, 60 sur AMD, 0 ailleurs sauf un nombre)",
            if frames > 0 { "ACTIVE" } else { "eteint" }
        );
        frames
    })
}

/// [`rt_hold_frames`]' reading of a value.
pub(crate) fn hold_frames_of(asked: Option<&str>, amd: bool) -> u64 {
    asked.and_then(|v| v.trim().parse().ok()).unwrap_or(if amd { 60 } else { 0 })
}

// Lot B (frame generation, FSR, Anti-Lag 2, pacing):
//
// FSR frame generation's own presents (`dlssfg` `Presenting`: FSR only; with
// DLSS, Streamline shows the frames and none of this runs). Each follows the
// host GPU ([`env_vendor`]): vodka-rdna's path on an AMD card, JLVI 0.6.0's on
// any other unless asked.

/// (vodka-rdna c9f396f, adapted from larp-amd a4d98c2 / PR 622 and
/// port-gellhorn.) FSR frame generation draws into the back buffer's own size
/// (its description, each present) and a picture of another shape in the
/// largest centred part of its shape, bars cleared (`dlssfg::draw_plan`,
/// `planes::fit_viewport`; `LARP_FG_FIT`). Off: the size asked at the last
/// resize, the picture stretched, as JLVI 0.6.0.
pub(crate) fn fg_fit() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_vendor(&ON, "LARP_FG_FIT", "generation d'images FSR dessinee a la taille du tampon (vodka-rdna c9f396f)")
}

/// (vodka-rdna 00ca6b0, adapted from larp-nomesh-patch.) On another picture
/// size or generated count, a feature made for other inputs or a new swap
/// chain, FSR frame generation waits for our lists, lets go of the old
/// pictures or feature (and on a new swap chain of what waits to be shown)
/// before making the new ones, and starts anew; a frame with no feature yet
/// resets too (`LARP_FG_LET_GO`). Off: both sets live at once, as JLVI 0.6.0.
pub(crate) fn fg_let_go() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_vendor(&ON, "LARP_FG_LET_GO", "generation d'images FSR : anciennes images lachees a un changement (vodka-rdna 00ca6b0)")
}

/// (vodka-rdna 1007597, `crate::fgcadence` from larp-nomesh-patch.) FSR frame
/// generation's pace follows the title's present cadence: a step over 250 ms
/// or of nothing starts it again, a hitch (over twice the last step and 40 ms
/// more) is not generated to (presented as it is, counted), the pace is the
/// mean of the last two steps never longer than the last, and FidelityFX is
/// given the step clamped to 4..250 ms (`LARP_FG_CADENCE`). Off: the mean of
/// the last two steps clamped to 4..100 ms (`crate::pacing::smoothed`, with
/// `LARP_PACER_SMOOTH`), as JLVI 0.6.0.
pub(crate) fn fg_cadence() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_vendor(&ON, "LARP_FG_CADENCE", "generation d'images FSR : garde de cadence (vodka-rdna 1007597)")
}

/// (vodka-rdna 82f9bf4, from larp-nomesh-patch.) FSR frame generation starts
/// anew at a camera jump the title does not mark: an axis turned by more than
/// about a third of the field of view, moved more than 5 units or zoomed by
/// more than 15% (`dlssfg::camera_cut`; `LARP_FG_CAMERA_CUT`). Off: only the
/// title's resets, as JLVI 0.6.0.
pub(crate) fn fg_camera_cut() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_vendor(&ON, "LARP_FG_CAMERA_CUT", "generation d'images FSR : remise a zero sur un saut de camera (vodka-rdna 82f9bf4)")
}

/// (vodka-rdna feb5033, adapted from Project ReVIve.) FSR frame generation's
/// own presents at interval 0, tearing allowed where the system can, even with
/// `LARP_VSYNC=1` (`dlssfg::fg_present_params`; `LARP_FG_PRESENT_NOW`). Off:
/// the title's interval and flags, as JLVI 0.6.0 (the same without
/// `LARP_VSYNC=1`).
pub(crate) fn fg_present_now() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_vendor(&ON, "LARP_FG_PRESENT_NOW", "generation d'images FSR : presents sans attendre la synchro (vodka-rdna feb5033)")
}

/// (vodka-rdna 4bc17a6, adapted from Project ReVIve.) FSR frame generation's
/// pacer, woken past several deadlines, shows the newest due picture, never
/// skipping the title's own; the skipped ones are counted as let go
/// (`dlssfg::take_due`; `LARP_FG_TAKE_DUE`). Off: each in turn, as JLVI 0.6.0.
pub(crate) fn fg_take_due() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_vendor(&ON, "LARP_FG_TAKE_DUE", "generation d'images FSR : le rythmeur en retard montre la plus recente (vodka-rdna 4bc17a6)")
}

/// (vodka-rdna c4c4647 by lalatarkas, a port of LarpCity d61fde2856d0 / Zelbrad
/// VIda-LARP 6426a77 and of MiniXS v2.1.2's pace anchor; on by default since
/// vodka-rdna 72a4ee1.) The title's frame start after a missed tick is paced
/// from the last start plus the interval (a stall rebases), not to the clock's
/// next tick (`frame::wait`, `frame::paced_start`); with FSR 2x the title's own
/// picture is held until the first generated one is done on the card, 24 ms at
/// most (`dlssfg::anchor_shift`; `LARP_EVEN_PACING`). Unlike the others of this
/// lot it changes every card's frame waits when asked; off: JLVI 0.6.0's.
pub(crate) fn even_pacing() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_vendor(&ON, "LARP_EVEN_PACING", "images du titre commencees a intervalles reguliers (vodka-rdna c4c4647)")
}

// Lot C (memory and CPU performance, textures, tools):

/// Set by [`say_vodka_rdna`]: the host GPU's vendor is known from then on.
static LOT_C_VENDOR_KNOWN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// [`env_vendor`] for a switch that may be read before the host device is
/// made (the vendor is not known then): until [`say_vodka_rdna`], the
/// variable's value on a non-AMD card (JLVI 0.6.0's path unless asked), not
/// kept; from then on, [`env_vendor`]'s, kept.
fn env_vendor_late(cell: &OnceLock<bool>, var: &str, label: &str) -> bool {
    if let Some(on) = cell.get() {
        return *on;
    }
    if !LOT_C_VENDOR_KNOWN.load(std::sync::atomic::Ordering::Acquire) {
        return vendor_default(std::env::var_os(var).as_deref(), false);
    }
    env_vendor(cell, var, label)
}

/// (JLVI 0.6, vodka-rdna `5b8061e` by Sting Zhang, from VictoryX-dev/Revive
/// PR #106, LarpCity #5707.) The fed heap in card memory the CPU maps
/// (`heapfeed::direct`, `LARP_HEAP_DIRECT`): vodka-rdna asks for it unless set
/// to `0`; JLVI asks for it on an AMD card unless set otherwise, and on any
/// other card only when asked, as JLVI 0.6.0 ([`env_vendor`]).
pub(crate) fn heap_direct() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_vendor_late(&ON, "LARP_HEAP_DIRECT", "tas fed en memoire de la carte vue du processeur (vodka-rdna 5b8061e, Revive #106)")
}

/// (JLVI 0.6, vodka-rdna `ff63505` by Sting Zhang, from VictoryX-dev/Revive
/// PR #107.) The adaptive reads and uploads, as a group (`LARP_ADAPTIVE_IO`,
/// [`env_vendor`]: on an AMD card unless set otherwise, elsewhere only when
/// asked): DirectStorage's staging floor by the PC's memory and its default
/// worker cap (`larp_hle` `dstorage`), the spare upload arenas kept 60 s idle
/// instead of 5 (`staging`), and streamed textures' late reads on a pool of
/// threads sharded by texture (`texevents`). Each upstream variable
/// (`LARP_DSTORAGE_STAGING_MB`, `LARP_STAGING_IDLE_MS`, `LARP_TEXEVENT_THREADS`)
/// set to a value applies on every card, group or not.
pub(crate) fn adaptive_io() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_vendor_late(&ON, "LARP_ADAPTIVE_IO", "lectures et envois adaptatifs (vodka-rdna ff63505, Revive #107)")
}

/// (JLVI 0.6, vodka-rdna `9cd83d0`, v1.4.1-pre.1.) On a card under 10 GiB
/// (`cardmem::tight_budget`), the owned copies' slab heaps keep 16 MiB of
/// slack instead of 64, and no new one is made while the card's use is at its
/// target (`ownedslab`, `LARP_COPY_SLAB_TIGHT`, [`env_vendor`]).
pub(crate) fn copy_slab_tight() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_vendor_late(&ON, "LARP_COPY_SLAB_TIGHT", "tas des copies serres sur les cartes de moins de 10 Gio (vodka-rdna 9cd83d0)")
}

/// (JLVI 0.6, vodka-rdna `abd7f39`, from SousaTrashBin/larp 6827d49.) The
/// console sampler's secondary level bias (word 12), where the title puts its
/// upscaler's, is added to the host sampler's (`sampler::console`,
/// `LARP_SECONDARY_BIAS`, [`env_vendor`]): sharper textures under an upscaler.
/// Off on a non-AMD card unless asked: there word 11 is taken bit for bit and
/// JLVI's own bias policy (`LARP_MIP_BIAS`) stays as it was.
pub(crate) fn secondary_bias() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_vendor_late(&ON, "LARP_SECONDARY_BIAS", "biais de niveau secondaire du titre ajoute aux samplers (vodka-rdna abd7f39)")
}

/// (JLVI 0.6, vodka-rdna `35afbfb`, from SousaTrashBin/larp 908203b and
/// cuddlyblanket/larp-frontier 803d9a4.) A draw of the title's shadows whose
/// pipeline is still being made waits for it instead of being skipped
/// (`pipeline::make` `lasting`, `LARP_SHADOW_WAIT`, [`env_vendor`]): a far
/// cascade is drawn once and kept, so a skipped caster stayed missing.
pub(crate) fn shadow_wait() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_vendor_late(&ON, "LARP_SHADOW_WAIT", "les ombres attendent leur pipeline au lieu d'etre sautees (vodka-rdna 35afbfb)")
}

/// (JLVI 0.6, vodka-rdna `4a4dec9`.) `LARP_D3D12_DRED=hw` without the
/// auto-breadcrumbs: the faulting address and its allocations only (`host`
/// `create`, `LARP_DRED_HW_LIGHT`, OFF unless asked: it is read before the
/// device is made, when the vendor is not known). Off, `hw` forces them on, as
/// JLVI 0.6.0; never with `LARP_RT_DIAG`, which reads them.
pub(crate) fn dred_hw_light() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_stability(&ON, "LARP_DRED_HW_LIGHT", "LARP_D3D12_DRED=hw sans les breadcrumbs (vodka-rdna 4a4dec9)")
}

#[cfg(test)]
mod lot_c_tests {
    use super::{LOT_C_VENDOR_KNOWN, env_vendor_late, vendor_default};
    use std::ffi::OsStr;
    use std::sync::OnceLock;

    /// (JLVI 0.6, vodka-rdna lot C.) On a non-AMD card the lot's switches keep
    /// JLVI 0.6.0's path unless asked; `LARP_HEAP_DIRECT`'s values that asked
    /// for it before still do, and unset it is off there.
    #[test]
    fn lot_c_switches_keep_jlvis_path_on_nvidia() {
        assert!(!vendor_default(None, false));
        for on in ["1", "on", "true", " TRUE "] {
            assert!(vendor_default(Some(OsStr::new(on)), false), "{on:?}");
        }
        for off in ["0", "off", "no", "2"] {
            assert!(!vendor_default(Some(OsStr::new(off)), false), "{off:?}");
            assert!(!vendor_default(Some(OsStr::new(off)), true), "{off:?}");
        }
        // Before the vendor is known: a non-AMD card's reading, not kept.
        let cell = OnceLock::new();
        if !LOT_C_VENDOR_KNOWN.load(std::sync::atomic::Ordering::Acquire)
            && std::env::var_os("LARP_LOT_C_NEVER_SET").is_none()
        {
            assert!(!env_vendor_late(&cell, "LARP_LOT_C_NEVER_SET", "test"));
            assert!(cell.get().is_none(), "not kept before the vendor is known");
        }
    }
}

// Lot D (title features, settings, menus):

/// (JLVI 0.6, vodka-rdna `792daea` by VGLALALA.) A list of the title's creations a
/// release ships in `pipelines-list/` beside the program is taken by a cache with
/// none, and `prepare-shaders` stores the containers it names from the user's own
/// game files (`pipeline::created` `adopt_shipped`, `wanted_containers`;
/// `LARP_PIPELINE_LIST`). Off: neither, as JLVI 0.6.0.
pub(crate) fn pipeline_list() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_stability(&ON, "LARP_PIPELINE_LIST", "liste livree des pipelines du jeu prise par un cache neuf (vodka-rdna 792daea)")
}


/// Reads vodka-rdna's switches of this crate once, at the start (beside
/// [`say_cpu_a_layer`]), so that each says its state in the log even if what it
/// changes never runs.
pub(crate) fn say_vodka_rdna() {
    // Lot M:
    let _ = vram_over_budget();
    let _ = rt_global_barriers();
    let _ = rt_hold_frames();
    // Lot B:
    crate::antilag::say();
    let _ = fg_fit();
    let _ = fg_let_go();
    let _ = fg_cadence();
    let _ = fg_camera_cut();
    let _ = fg_present_now();
    let _ = fg_take_due();
    let _ = even_pacing();
    // Lot C:
    LOT_C_VENDOR_KNOWN.store(true, std::sync::atomic::Ordering::Release);
    let _ = heap_direct();
    let _ = adaptive_io();
    let _ = copy_slab_tight();
    let _ = secondary_bias();
    // (before the static samplers are primed: `LARP_ANISOTROPY`, not runtime-only)
    let _ = crate::sampler::anisotropy_floor();
    let _ = shadow_wait();
    let _ = dred_hw_light();
    crate::frametimes::say();
    // Lot D:
    let _ = pipeline_list();
}

// ---- end of vodka-rdna ----

// ---- larpcity's main of 11 to 13/12 (JLVI, branch port-larpcity-1213) ----
//
// Fixes and savings taken from larpcity (github.com/larpcity/larp, main),
// each behind a switch that is OFF unless set to `1`, `on`, `true` or `yes`
// ([`env_bool_asked`]): off, each path is JLVI 0.6.0's. (larpcity #5930, ported
// on that branch, is already in JLVI 0.6.0 through vodka v0.7.0, switchless.) Each is said in the
// log at the start (`perf: ...`, with `on=`), and each is runtime-only
// (`crate::pipeline::manifest`'s `RUNTIME_ONLY`, checked there against
// [`LARPCITY_1213`]): none changes a translation, a root signature, a
// description or a static sampler.

/// Every switch of this section, for the manifest's test.
#[cfg(test)]
pub(crate) const LARPCITY_1213: &[&str] = &["LARP_COMMITTED_RT_PLACED_TEST", "LARP_ALIAS_CHECK"];

/// larpcity #3285 (PR #4573, `512cfb7a63` and `d063ce6aae`, by Rudra; the
/// same variable as larpcity's): a render target (not ray tracing) of one
/// sample in R8G8B8A8_UNORM, _SRGB, B8G8R8A8_UNORM or R10G10B10A2_UNORM that
/// `crate::resource` `host_texture` would make committed is placed at offset 0
/// of a heap of its own, discarded and cleared to 0 on a queue of its own
/// (`crate::placedrt`). On the NVIDIA driver of #3285 (621.40) a committed one
/// takes three times its allocation size of the card's memory. A refused step
/// makes it committed as before. Off: committed, as JLVI 0.6.0.
pub(crate) fn committed_rt_placed() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool_asked(
        &ON,
        "LARP_COMMITTED_RT_PLACED_TEST",
        "render targets of one sample in 8-bit or 10-bit formats placed in a heap of their own, not committed (larpcity #3285)",
    )
}

/// larpcity #1998 (`5345a1c960`, by egemego): the copy plan of a view the
/// title placed in a texture's memory in another format (`crate::texture`
/// `alias`: a direct `CopyResource` with `LARP_ALIAS_DIRECT`, on by default,
/// or a copy through a buffer) is checked at each use against the source and
/// view textures as they are now, and made again where they changed (another
/// size, format, levels or layers). Off: a plan is kept by the view's object
/// until the title releases it, whatever texture lies under the view since,
/// as JLVI 0.6.0.
pub(crate) fn alias_check() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool_asked(
        &ON,
        "LARP_ALIAS_CHECK",
        "alias copy plans checked against the textures under the view, made again where they changed (larpcity #1998)",
    )
}

/// Reads the switches of this section once, at the start, so that each says
/// its state in the log even if what it changes never runs.
pub(crate) fn say_larpcity_1213() {
    let _ = committed_rt_placed();
    let _ = alias_check();
}

#[cfg(test)]
mod larpcity_1213_tests {
    /// (JLVI, port-larpcity-1213.) Nothing asked, every switch of the section
    /// is off: JLVI 0.6.0's paths.
    #[test]
    fn the_larpcity_1213_switches_are_off_by_default() {
        let unset = |var: &str| std::env::var_os(var).is_none();
        if unset("LARP_COMMITTED_RT_PLACED_TEST") {
            assert!(!super::committed_rt_placed());
        }
        if unset("LARP_ALIAS_CHECK") {
            assert!(!super::alias_check());
        }
    }

    /// (JLVI, port-larpcity-1213.) Each switch is a `LARP_` name, upper case,
    /// listed once.
    #[test]
    fn the_larpcity_1213_switches_are_listed_once() {
        let mut seen = std::collections::HashSet::new();
        for knob in super::LARPCITY_1213 {
            assert!(seen.insert(*knob), "{knob} is listed twice");
            assert!(knob.starts_with("LARP_") && *knob == knob.to_ascii_uppercase(), "{knob}");
        }
    }
}

/// (JLVI, port-minixs-amd-1213; larp-amd 4.7.3 `3b762b7915`, its issues 1140 and 1142.) The
/// title's holds for its pipelines (`pipeline::make` `progress`, `wait_until_all_made`) end
/// once none has been made for 180 s with some waiting, and the log says what the workers and
/// the queue were at (`LARP_PIPELINE_HOLD_STUCK`, default off: both waits without limit, as
/// JLVI 0.5.4).
pub(crate) fn pipeline_hold_stuck() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool_asked(
        &ON,
        "LARP_PIPELINE_HOLD_STUCK",
        "pipelines: the title's hold ends after 180 s with none made, the workers' state said (larp-amd 4.7.3)",
    )
}

/// (JLVI, port-minixs-amd-1213; larp-amd 4.7.3's launcher check, its issues 1116, 1149 and
/// 1151.) A line at the start on Windows' memory: RAM, commit limit and what is left, the page
/// files' sizes, and a warning when their size is set and RAM and page file together are under
/// 56 GB (`crate::memcheck`; `LARP_MEMORY_CHECK`, default off: nothing read, nothing said).
pub(crate) fn memory_check() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool_asked(
        &ON,
        "LARP_MEMORY_CHECK",
        "memory: Windows' RAM, commit and page file said at the start, short of 56 GB warned (larp-amd 4.7.3)",
    )
}

/// The switches of the port-minixs-amd-1213 branch, read once when the host is made, so that
/// each says its state at the start of every log (`perf: ... (VAR) on=false`); with
/// `LARP_MEMORY_CHECK`, Windows' memory then.
pub(crate) fn say_minixs_amd_1213() {
    let _ = pipeline_hold_stuck();
    if memory_check() {
        crate::memcheck::say();
    }
}

/// (JLVI 0.6.1, port-larpamd-061; larp-amd 4.7 / 4.7.3 `updates_drop_compaction`, 3b762b7915
/// by iceboerg00, GPL-3.0-or-later.) An in-place update of an acceleration structure keeps the
/// flags of the build it updates (ALLOW_COMPACTION among them) on every card but NVIDIA's,
/// Intel's included (`rt::updates_drop_compaction_for`); default off: as JLVI 0.6.0, only
/// AMD cards keep them. NVIDIA and AMD hosts do the same on or off.
pub(crate) fn rt_keep_update_flags() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    env_bool_asked(
        &ON,
        "LARP_RT_KEEP_UPDATE_FLAGS",
        "ray tracing: updates keep the build's flags on every card but NVIDIA's, Intel's included (larp-amd 4.7)",
    )
}

/// The switches of the port-larpamd-061 branch, read once when the host is made, so that
/// each says its state at the start of every log (`perf: ... (VAR) on=false`).
pub(crate) fn say_larpamd_061() {
    let _ = rt_keep_update_flags();
}

#[cfg(test)]
mod minixs_amd_1213_tests {
    /// (JLVI, port-minixs-amd-1213.) Nothing asked, every switch of the branch is off: JLVI
    /// 0.5.4's paths.
    #[test]
    fn the_branch_switches_are_off_by_default() {
        if std::env::var_os("LARP_PIPELINE_HOLD_STUCK").is_none() {
            assert!(!super::pipeline_hold_stuck());
        }
        if std::env::var_os("LARP_MEMORY_CHECK").is_none() {
            assert!(!super::memory_check());
        }
    }

    /// (JLVI, port-minixs-amd-1213.) Each is on only for the words that say on, as every
    /// switch kept off until a measurement says otherwise ([`super::env_bool_asked`]).
    #[test]
    fn the_branch_switches_take_only_the_words_that_say_on() {
        use std::ffi::OsStr;
        for v in ["", "0", "off", "no", "false", "180", "auto"] {
            assert!(!super::flag_asked(Some(OsStr::new(v))), "{v:?}");
        }
        for v in ["1", " on ", "TRUE", "yes"] {
            assert!(super::flag_asked(Some(OsStr::new(v))), "{v:?}");
        }
    }
}

#[cfg(test)]
mod maj_soir_tests {
    /// (JLVI 0.6, maj-soir-larpcity.) Nothing asked, each switch of the
    /// evening's larpcity ports is off: JLVI 0.6.0's paths.
    #[test]
    fn the_evening_larpcity_switches_are_off_by_default() {
        let unset = |var: &str| std::env::var_os(var).is_none();
        if unset("LARP_RETIRE_RELEASED_VIEWS") {
            assert!(!super::retire_released_views());
        }
        if unset("LARP_MIPS_UPLOAD_STREAM") {
            assert!(!super::mips_upload_stream());
        }
    }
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
