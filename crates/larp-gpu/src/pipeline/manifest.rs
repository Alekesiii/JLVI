//! The warm manifest: for each title pipeline made in an earlier run of the
//! same build, the name of its blob on disk (`super::blobs::name`), so that a
//! start after the first passes over a pipeline made only for its blob
//! (`super::make`, `Pending::make`) without translating its shaders or
//! describing its host pipeline (`HostPipeline::new`) to learn that name.
//!
//! Ported from LarpCity (`gamingwithhomie69/larpcity` `pipeline/manifest.rs`,
//! GPL-3.0-or-later) and adapted to VODKA's shader-cache identity and runtime
//! switches. Per-identity storage adapted from wh0am-i
//! (skuza-oss/vodka#1314).
//!
//! A blob's name is a hash of the host description, which follows from the
//! title pipeline's key only for one build of everything between them: the
//! executable (translator, root signatures, the host's description of the
//! state), the translation's settings ([`translation_settings`]), the
//! screen effects the translations leave out (`crate::screen_effects`, by
//! their value, whether the environment or the settings file asked for them),
//! the shader replacements, the static samplers' places (`super::samplers`), the
//! host's D3D12 runtime and the environment's switches. The file holds a hash
//! of all of them ([`Parts`]); each identity has its own file and its header
//! must still match. A name with this run's own sampler places is never
//! kept ([`note`]). A pipeline passed over by the manifest still has its blob
//! checked on disk (`super::blobs::on_disk`), so a missing or deleted blob is
//! made as before.
//!
//! Each `warm-manifest-v2-<identity>.bin` beside the blobs holds [`MAGIC`], the
//! identity (32 bytes), then records in strictly increasing key order. Each
//! record pairs a 16-byte title pipeline key with a 16-byte blob name. The
//! final 32 bytes are the BLAKE3 digest of the header and all records. A
//! damaged manifest is discarded in full because even an incorrect name can
//! refer to a usable blob for a different pipeline. When entries change,
//! `super::blobs::save_created` publishes the whole file by atomic rename.
//!
//! (JLVI 0.6.1) JLVI 0.5.3 had ported vodka PR #1314 behind
//! `LARP_WARM_MANIFEST_SCOPED` (off unless 1), with `v1` files of their own per
//! identity and the legacy `warm-manifest-v1.bin` read where this identity had
//! none. vodka v0.7.1 merged #1314 itself as above, always on, with a checked
//! `v2` format that never imports a `v1` file (unchecked): its code is the one
//! kept. The switch is still read and said at the start
//! (`crate::perf_flags::warm_manifest_scoped`), and chooses nothing now.
//!
//! `LARP_WARM_MANIFEST` (read as `larp_core::switch::word_in` reads a word):
//! unset, empty, `1`, `on`, `true` or `yes` on; `0`, `off`, `false` or `no`
//! off; `verify` makes each pipeline the manifest would pass over anyway and
//! warns of an entry whose name differs. Any other value warns and is on.

use std::collections::HashMap;
use std::ffi::{OsStr, OsString};
use std::fs::File;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, Once, OnceLock};

use larp_shader::emit::Strips;

const FILE_PREFIX: &str = "warm-manifest-v2-";
/// Keep a few configurations across upgrades without accumulating a file per executable forever.
const KEEP_MANIFESTS: usize = 8;
const MAGIC: &[u8; 8] = b"VICMAN02";
/// The first of the identity's parts: a change of the format or of what a
/// name follows from changes it.
const VERSION: &[u8] = b"warm-manifest-v2";
const IDENTITY: usize = 32;
const HEADER: usize = MAGIC.len() + IDENTITY;
const RECORD: usize = 32;

/// Variables of these names change nothing a blob's name follows from:
/// runtime knobs, logging, UI/presentation toggles, stall and crash
/// diagnostics, thread placement, and this switch itself.
///
/// (JLVI, jalon 208, after larpcity 443a1fa7 #5011, f882d559 #5003 and
/// ec83def5 #5890.) A blob's name follows from the title pipeline's key (its
/// shaders' containers and its graphics state) and from the layer's own
/// translation, root signatures, description and static samplers. A variable
/// that changes only the title's code or behaviour, where and at what
/// priority threads run, the input, the sound, the storage, the presentation
/// or the workers changes which pipelines are asked for and when, never the
/// name of one. Each of those after `LARP_MOUSE_RAW_THREAD` was followed
/// from where it is read and reaches none of these (larpcity's two input
/// names are read nowhere here); left in the identity, every
/// settings A/B that flipped one threw the manifest away and measured a
/// start that translated again. Left in on purpose: `LARP_MIP_BIAS`
/// (samplers), `LARP_DENORMALS` (the float mode of title threads, which may
/// translate) and the output size, upscaler and HDR family (not traced
/// through). The screen effects' own variables are in by their value too
/// ([`BY_VALUE`]). `LARP_DATA_DIR` was left in too until the fusion of vodka
/// 0.7.0, which lists it: the screen effects of its `settings.ini` are in by
/// their value ([`Parts::effects`]).
///
/// vodka 0.6.0's own runtime switches (thread priorities and cores, the
/// hitch line, direct heap and object writes, merged barriers, shed DXIL,
/// texture compaction and GPU detiling, DLSS SR kept with RR, the alias
/// pool's tiles, Frame Warp's library and `LARP_FRAME_WARP*`) are in the
/// list too: each was followed to where it is read, and none reaches a
/// translation, a root signature, a description or a static sampler.
/// vodka 0.6.1 to 0.6.3's switches (upload arenas and heaps, residency, the
/// mips' read pool, the texture allocator's answers and search, and those
/// after them below) were followed the same way (JLVI 0.5).
///
/// The game features ported from MiniXS v2.1.2 (JLVI, 12/12) are in it too:
/// the keyboard layout and the scope zoom (input), the field of view (the
/// viewport made from the camera's frame), Reflex's sleep, the pad's hidden
/// cursor, F12 screenshots and the launcher sync (files of the layer's).
///
/// A slice, not an array: its length is no longer kept by hand.
const RUNTIME_ONLY: &[&str] = &[
    // (vodka 0.7.0, at the fusion.) Profile storage is independent of
    // pipeline descriptions: the screen effects of its `settings.ini` are in by
    // their value ([`Parts::effects`], JLVI jalon 212), and the folder's path
    // never told its content (the same folder with another `settings.ini` had
    // the same identity already). Every launcher profile has its own folder.
    "LARP_DATA_DIR",
    // vodka 0.7.0's own runtime switches, followed there: the host's RAM floor,
    // the command list translators' priority, order and trace, the pipeline
    // bind trace and prebind, and Ray Reconstruction's fresh frames.
    "LARP_HOST_RAM_FLOOR_MB",
    "LARP_THIN_EARLY_PRIORITY",
    "LARP_THIN_LARGEST_FIRST",
    "LARP_THIN_TRACE_MS",
    "LARP_PSO_BIND_TRACE_US",
    "LARP_PSO_PREBIND",
    "LARP_RR_FRESH_FRAMES",
    "LARP_PRELOAD",
    "LARP_KEEP_GRAPHICS_PIPELINES",
    "LARP_KEEP_MIN_FREE_MB",
    "LARP_TILES_AFTER_COPIES", "LARP_COMPILER_GUARD",
    // Resource placement and which thread records the same command lists.
    // (JLVI 0.6.1: `LARP_SHADOW_SLABS` and `LARP_COPY_SLAB`, which vodka v0.7.1 names here, are
    // already in this list below, with JLVI's notes.)
    "LARP_DEFER_LISTS",
    "LARP_KEEP_DRAWN_PIPELINES",
    "LARP_KEEP_WORLD_LOAD",
    "LARP_KEPT_MIPS_MB",
    "LARP_QUAD_PREWARM",
    "LARP_QUAD_VARIANT_WAIT",
    "LARP_PIPELINE_WAIT_MS",
    "LARP_PIPELINE_HOLD_PRIORITY",
    "LARP_PIPELINE_BLOBS_MEMORY_MB",
    "LARP_WORKER_STACK_MB",
    "LARP_LOG",
    "LARP_LOG_FILE",
    "LARP_CARD_TIMES",
    // Private recording paths, sample position and pacing have no effect
    // on translated title shaders or the pipeline descriptions they use.
    // (JLVI 0.6.1: vodka v0.7.1 also names `LARP_CAPTURE_FULLRES`, `_WORLD`, `_WORLD_EVERY` and
    // `_FRAMES` here; they are already in this list below, with MiniXS #626's frame captures.)
    "LARP_CAPTURE",
    "LARP_REPLAY_CAPTURE",
    "LARP_REPLAY_AFTER",
    "LARP_REPLAY_LIVE",
    "LARP_REPLAY_UNPACED",
    "LARP_TABLE_REPLAY_CAPTURE",
    "LARP_TABLE_REPLAY_AFTER",
    "LARP_TRACY_FINE",
    "LARP_TRACY_WAIT",
    "LARP_WARM_MANIFEST",
    "LARP_STALL_S",
    "LARP_STACKS",
    "LARP_STACKS_AT_KILL",
    "LARP_TITLE_WATCHDOG",
    "LARP_SUBMIT_AHEAD",
    "LARP_HIDE_PIPELINE_BANNER",
    "LARP_GAME_LANGUAGE",
    "LARP_WEATHER_FIX",
    "LARP_RAIN_FIX",
    "LARP_VSYNC",
    // (vodka 0.7.0) The overlay panel's scale (presentation), and the
    // DirectStorage inflate arenas kept (storage).
    "LARP_PANEL_SCALE",
    "LARP_ARENA_KEEP",
    "LARP_MOUSE_RAW_THREAD",
    // Where threads run and at what priority.
    // `larp_hle` `placement`: the cores title and frame threads are bound to.
    "LARP_CORES",
    // `placement`: whether the layer's background threads (pipeline workers
    // and blob writers, storage) move onto the host's E-cores in play
    // (jalon 209, MiniXS #608).
    "LARP_CORES_BG",
    // `placement`: whether the title may turn the process's wake boosts off.
    "LARP_PRIORITY_BOOST",
    // `placement`: the cap on the priorities the title gives its threads.
    "LARP_TITLE_PRIORITY_MAX",
    // `host`: the relay threads' priority (`boost_mmcss_games`).
    "LARP_RELAY_PRIORITY",
    // `host`: whether that priority is MMCSS's "Games" task.
    "LARP_MMCSS_RELAY",
    // `make`: how many pipeline workers, as `LARP_PRELOAD_THREADS` says.
    "LARP_PIPELINE_WORKERS",
    // `make`: how many of the workers may run in play.
    "LARP_IN_WORLD_PIPELINE_WORKERS",
    // `make`: the driver compiler threads' priority in play.
    "LARP_NV_COMPILER_PRIO",
    // `make`: whether that priority is changed at all.
    "LARP_THROTTLE_NV_COMPILER",
    // `make`: whether a draw waits for every graphics pipeline.
    "LARP_WAIT_PIPELINES",
    // `make`: no preload of the listed pipelines (the manifest is not read).
    "LARP_LAZY_PIPELINES",
    // `list::thin`: how many threads translate the title's command lists.
    "LARP_THIN_THREADS",
    // The title's CPU code and settings (`larp_loader`, `apps/larp`,
    // `larp_hle`): what the title runs, never a shader a key names.
    // `insertq` made a call to a thunk where it faults, or emulated.
    "LARP_PATCH_INSERTQ",
    // `monitorx` and `mwaitx` patched where they fault, or emulated.
    "LARP_PATCH_WAITS",
    // The `clzero` loops patched at load, or emulated.
    "LARP_PATCH_CLZERO",
    // The sites of the instructions the host lacks rewritten at load, or
    // where they first fault (JLVI, natif-chargement).
    "LARP_NATIVE_EAGER",
    // A count of the emulated `clzero`, for the log.
    "LARP_CLZERO_STATS",
    // The `native:` line, the emulated instructions by kind and site (JLVI,
    // natif-compteur): the log only.
    "LARP_NATIVE_STATS",
    // The 15-byte `clzero` loop patched where it first faults, or emulated
    // (JLVI, natif-instructions): title code only.
    "LARP_PATCH_NATIVE",
    // Sites still rewritten where they fault once the pass at load
    // succeeded, or only emulated (JLVI 0.6): title code only.
    "LARP_PATCH_AT_RUNTIME",
    // The title's fence wait detoured to `WaitOnAddress` (`hooks.rs`).
    "LARP_OPT_FENCE_WAIT",
    // The title's limit on the camera's turn between frames (`hooks.rs`).
    "LARP_TURN_LIMIT",
    // A jump in the title's exposure meter (`hooks.rs`), not a translation.
    "LARP_AIM_VIGNETTE",
    // The title's tint lookup leaving on a missing key (`hooks.rs`).
    "LARP_TINT_EXIT",
    // Title functions replaced whole by native versions (`native_funcs.rs`,
    // `larp_game::native`): title code, no pipeline.
    "LARP_NATIVE_FUNCS",
    // The title's recording threads: its arrays and counts (`subrender.rs`).
    "LARP_SUBRENDER_WORKERS",
    // The title's denoiser filters patched out (`run.rs`).
    "LARP_TITLE_DENOISERS",
    // Draw distances in the title's settings block (`larp_hle::settings`).
    "LARP_DRAW_SCALE",
    // The title's crowd multiplier (`larp_hle::population`).
    "LARP_CROWD_DENSITY",
    // The title's traffic multiplier (`larp_hle::population`).
    "LARP_TRAFFIC_DENSITY",
    // The title's view mode (`larp_hle::firstperson`).
    "LARP_FIRST_PERSON",
    // The title's frame interval and the frame clock (`frame::apply_live_fps`).
    "LARP_FRAME_RATE",
    // The add-ons the store says are owned: what the title loads has its keys.
    "LARP_OWNED",
    // The handle of the process a relaunch replaces, taken out at the start.
    "LARP_RELAUNCHED_FROM",
    // Native mods (`apps/larp` `mods.rs`): which libraries are loaded before
    // the title runs, by `LoadLibraryW` alone; what is in them never was a
    // part of the identity.
    // Loads the mods folder.
    "LARP_MODS",
    // Loads none.
    "LARP_NO_MODS",
    // A folder of mods read first.
    "LARP_MODS_DIR",
    // Input (`larp_hle` `gameinput`, which gives larp-gpu only window
    // messages and the overlay's keys).
    // The title's button prompts, by a hook of its code (`run.rs`).
    "LARP_PROMPTS",
    // A scripted pad (a path a test harness gives each run).
    "LARP_INPUT_SCRIPT",
    // Mouse and keyboard on or off.
    "LARP_MNK",
    // The mouse and keyboard bindings' file.
    "LARP_MNK_BINDINGS",
    // Which reader takes the PlayStation pads (HID or none).
    "LARP_DUALSENSE",
    // The PlayStation pad's haptics.
    "LARP_DS_HAPTICS",
    // The PlayStation pad's light bar.
    "LARP_DS_LIGHTBAR",
    // The PlayStation pads read through SDL instead.
    "LARP_DS_SDL",
    // The PlayStation pad's touchpad.
    "LARP_DS_TOUCHPAD",
    // The PlayStation pad's adaptive triggers.
    "LARP_DS_TRIGGERS",
    // The triggers' rumble.
    "LARP_DS_TRIGGER_RUMBLE",
    // The triggers' strength.
    "LARP_DS_TRIGGER_STRENGTH",
    // The haptics' gain.
    "LARP_HAPTICS_GAIN_DB",
    // The haptics' log.
    "LARP_HAPTICS_LOG",
    // The pad effects' log.
    "LARP_PAD_EFFECTS_LOG",
    // How long the pad test (an ignored test) prints.
    "LARP_PAD_SECONDS",
    // Where SDL's library is.
    "LARP_SDL_PATH",
    // larpcity's input mapping, which no code of JLVI reads.
    "LARP_CONTROLS",
    // larpcity's controls file, which no code of JLVI reads.
    "LARP_CONTROLS_INI",
    // Sound (`larp_hle` `audio` and `apu`).
    // Opus decoding and the reverb on threads of their own.
    "LARP_AUDIO_ASYNC",
    // The audio output's lead.
    "LARP_AUDIO_BUFFER_MS",
    // The audio threads' priority.
    "LARP_AUDIO_PRIORITY",
    // Which Opus decoder (both decode the same packets).
    "LARP_OPUS",
    // The XMA decoder's hold time.
    "LARP_XMA_HOLD_MS",
    // The XMA decoder's refill (on unless 0).
    "LARP_XMA_REFILL",
    // Storage (`larp_hle` `dstorage`): where and how the same bytes are read.
    // The storage workers.
    "LARP_DSTORAGE_WORKERS",
    // The decoded results' cache size.
    "LARP_DSTORAGE_CACHE_GB",
    // A check of that cache's entries.
    "LARP_DSTORAGE_CACHE_CHECK",
    // Which zlib inflater (both give the same bytes).
    "LARP_INFLATE",
    // Which BCPack decoder (JLVI, larp-amd PR #855): the same bytes for every
    // stream both take; the decoded results' store has one identity per
    // decoder.
    "LARP_FAST_BCPACK",
    // Where derived data are kept: the blobs' folder that follows from it is
    // itself in the identity ([`Parts::dir`]).
    "LARP_CACHE_DIR",
    // Presentation and the layer's own passes after the title's.
    // Borderless or windowed (`host`, a window message).
    "LARP_DISPLAY_MODE",
    // The borderless window's composition.
    "LARP_BORDERLESS_COMPOSED",
    // The borderless window at the exact monitor size.
    "LARP_BORDERLESS_EXACT",
    // The borderless window stretched to the monitor.
    "LARP_BORDERLESS_STRETCH",
    // The swap chain's tearing flag.
    "LARP_NO_TEARING",
    // Frames generated, taken at the next present (`dlssfg::ask`).
    "LARP_FRAME_GENERATION",
    // Which generator, taken at the next present or for the swap chain.
    "LARP_FRAME_GENERATOR",
    // The driver's latency mode (`reflex::set`).
    "LARP_REFLEX",
    // FSR frame generation's pacer (`pacing`): its timer, its smoothing and
    // its thread's priority.
    "LARP_PACER_HIRES",
    "LARP_PACER_SMOOTH",
    "LARP_PACER_PRIORITY",
    // The layer's sharpening strength after the upscaler.
    "LARP_SHARPENING",
    // The layer's sharpening filter.
    "LARP_SHARPENER",
    // The performance panel at the start (F9 flips it live).
    "LARP_PERF_OVERLAY",
    // The overlay's colours.
    "LARP_OVERLAY_THEME",
    // Streamed textures' levels below the title's choice (`cardmem`).
    "LARP_TEXTURE_DETAIL",
    // Watchdogs and reports.
    // The watchdog on waits for the card (`host::cardwait`).
    "LARP_CARD_WAIT",
    // That watchdog's bound.
    "LARP_CARD_WAIT_BOUND_S",
    // Lists timed one by one, and how submissions settle.
    "LARP_GPU_TIMING",
    // The memory account's line in the log.
    "LARP_MEM_LOG",
    // Views of the driver's shader cache taken out of memory.
    "LARP_DRIVER_CACHE_TRIM",
    // vodka 0.6.0 (union with jalon 208's list; `LARP_MMCSS_RELAY`,
    // `LARP_IN_WORLD_PIPELINE_WORKERS` and `LARP_SUBMIT_AHEAD` are above).
    // `list::thin`: the translators' priority and their cores.
    "LARP_THIN_PRIORITY",
    "LARP_THIN_CORES",
    // `placement`: vodka's name for `LARP_CORES_BG`, read where ours is unset.
    "LARP_BG_ECORES",
    // `make`: the pipeline banner's form.
    "LARP_PIPELINE_BANNER",
    // `host`: the long frames' line.
    "LARP_HITCH_MS",
    // `dlss`: Super Resolution warmed with Ray Reconstruction, and kept with it.
    "LARP_RR_PREWARM_SR",
    "LARP_DLSS_KEEP_SR",
    // `heapfeed::direct` and `bufobj`: the title's writes straight to the card.
    "LARP_HEAP_DIRECT",
    "LARP_OBJECT_DIRECT",
    // `barriers`: barriers merged.
    "LARP_BARRIER_MERGE",
    // `pipeline`: translated DXIL let go after the warm-up, read back from
    // the shader cache when needed (the bytes are the same).
    // vodka v0.7.2 / v0.7.3 (runtime only there too).
    "LARP_TRANSITION_RUNS",
    "LARP_COALESCE_LIST_BARRIERS",
    "LARP_STRIPED_SWEEP",
    "LARP_UPLOAD_TAILS",
    "LARP_SHED_DXIL",
    // `mips`: streamed textures' heaps compacted.
    "LARP_COMPACT_TEXTURES",
    // `detile_gpu`: textures detiled by the card.
    "LARP_GPU_DETILE",
    // `poolheap`: the alias pool's tiled resources.
    "LARP_ALIAS_TILED",
    // `dlss`, `framewarp`: where Frame Warp's library is.
    "LARP_LATEWARP_PATH",
    // Memory of the layer's own (JLVI, ports of 12/12).
    // Which routine copies title memory into ours (`safecopy`): the same
    // bytes either way.
    "LARP_SAFECOPY_SMALL",
    // Where a texture is placed in the heaps (`texheap`): the heap offset
    // and alignment of its piece, never a view or a pipeline.
    "LARP_TIGHT_ALIGNMENT",
    // The automatic stream target fitted to the output and ray tracing
    // (`pager`, MiniXS v2.2.0-rc.2 PR #637): the title's streaming category
    // budgets at the pager's init, never a description.
    "LARP_AUTO_STREAM_FIT",
    // vodka 0.6.1 (`perf_flags`, all on by default): the texture events'
    // upload arenas shared and made ahead (`texevents`), one heap creation
    // per kind and upload heaps made ahead and kept (`heaps`), new read-only
    // textures made resident by the paging queue (`residency`), the mips'
    // read buffers pooled (`mips`), the allocator's answers kept and its
    // search narrowed (`texheap`, `d3d12ma/shim.cpp`, by description: never
    // a view, a root signature or a pipeline).
    "LARP_UPLOAD_ARENA_SHARED",
    "LARP_UPLOAD_ARENA_AHEAD",
    "LARP_HEAP_GROW_ONE",
    "LARP_UPLOAD_HEAP_RETAIN",
    "LARP_ASYNC_RESIDENT",
    "LARP_MIPS_READ_POOL",
    "LARP_TEXTURE_ALLOC_INFO_CACHE",
    "LARP_TEXHEAP_FAST_SEARCH",
    // vodka 0.6.2 and 0.6.3. Required by vodka's own test
    // (`runtime_changes_reuse_entries_but_description_inputs_do_not`): the
    // DLSS model preset (`dlss`, at the feature's creation), XeSS frame
    // generation (`xefg`, at the present) and the true compute queue
    // (`queues::async_compute`: which queue a list runs on and its barriers,
    // never a pipeline).
    "LARP_DLSS_PRESET",
    "LARP_XESS_FG",
    "LARP_ASYNC_COMPUTE",
    // Followed to where they are read: the decompressed blocks' cache and
    // its log (`larp_hle` `dstorage::inflate_cache`: the same bytes), small
    // shadow buffers in shared slabs (`ownedslab`: where a buffer lies),
    // the alias pool's placements let go (`poolheap`: views of a resource
    // that ended), the cursor hidden while a pad is used (`larp_hle`
    // `gameinput::mnk`).
    "LARP_INFLATE_CACHE_MB",
    "LARP_INFLATE_STATS",
    "LARP_SHADOW_SLABS",
    "LARP_ALIAS_LET_GO",
    "LARP_HIDE_PAD_CURSOR",
    // Game features from MiniXS v2.1.2 (JLVI, 12/12).
    // `gameinput::layout`: which key a letter of `bindings.ini` names.
    "LARP_KEYBOARD_LAYOUT",
    // `gameinput::scopezoom`: the wheel as a scope's zoom (D-pad presses).
    "LARP_SCROLL_SCOPE_ZOOM",
    // `larp_hle::fov`: the hook of the viewport made from the camera's
    // frame, and the four views' widths (larpcity #3929).
    "LARP_FOV",
    "LARP_FOV_THIRD_ON_FOOT",
    "LARP_FOV_THIRD_VEHICLE",
    "LARP_FOV_FIRST_ON_FOOT",
    "LARP_FOV_FIRST_VEHICLE",
    // `reflex`: the driver's sleep before a game tick.
    "LARP_REFLEX_SLEEP",
    // `gameinput::mnk`: MiniXS's name for `LARP_HIDE_PAD_CURSOR`, read where it is unset.
    "LARP_GAMEPAD_HIDE_CURSOR",
    // `screenshot`: where F12 writes its pictures.
    "LARP_SCREENSHOT_DIR",
    // `larp_hle::settings::sync`: F10's changes written for the launcher.
    "LARP_LAUNCHER_SYNC",
    "LARP_F10_SYNC_PATH",
    // larpcity ports of 12/12 (JLVI 0.5), each followed to where it is read.
    // `watch`: how long a block the title writes again rests unguarded (page
    // protections and copies at a refresh; `adaptive` follows the presents).
    "LARP_GUARD_HOT",
    // `host::sendprep`: where a submission may be cut into groups (#3326).
    "LARP_SENDPREP_STRICT",
    // `larp_loader` `console_insn`: how the end of writable memory is asked
    // of the system for an emulated `clzero` (#4991).
    "LARP_RESIDENT_QUERY",
    // `draw::stand`: whether a table's list is built whole when the list
    // before has words or places of another size (fe21e45c); the same
    // descriptors at a bind, never a root signature or a pipeline.
    "LARP_TABLE_SIZE_CHECK",
    // (JLVI 0.6.1, port-larpamd-061, larp-amd 4.7 / 4.7.3) `rt` `updates_drop_compaction_for`:
    // the flags of an acceleration structure's update, built at run time, never a translation,
    // a root signature, a description or a static sampler.
    "LARP_RT_KEEP_UPDATE_FLAGS",
    // (JLVI 0.6.1, larp-amd 4.7.3) `larp_hle::mouselook`: when the mouse's motion switches the
    // button prompts; input only.
    "LARP_PROMPT_MOTION",
    // MiniXS v2.2.0-rc.1 #626 (PEVsufferer) and JLVI's reading of larpcity's
    // changes (12/12): a list of their own (`RUNTIME_ONLY_MORE`) in the
    // minixs220 branch, so that branches adding names merged without a
    // conflict on a count; one list since JLVI 0.5 (a slice has no count).
    // Where the upscalers' and frame generators' libraries are found
    // (MiniXS v2.2.0-rc.1 #626, PEVsufferer): folders a library is looked
    // for in, never what a title pipeline is made of (the launcher sets the
    // first two in every profile).
    // `dlss` (NGX's search folders), `streamline` (its second plugin
    // folder), `framewarp` (where Reflex 2's library is looked for).
    "LARP_DLSS_PATH",
    // `ffx`: the FidelityFX runtime's folder.
    "LARP_FSR_PATH",
    // `xess`, `xefg`: XeSS's and XeSS frame generation's libraries.
    "LARP_XESS_PATH",
    // `streamline`, `dlss`, `framewarp`: Streamline's folder.
    "LARP_STREAMLINE_DIR",
    // `streamline::load_mfg_unlocker`: a library loaded by its path before
    // the host device, for DLSS-G's generated-frame count.
    "LARP_MFG_UNLOCKER",
    // Frame captures (`capture`; MiniXS #626 leaves out `LARP_CAPTURE_`):
    // which presented frames are read back and written as pictures, at what
    // size, and whether the scene plane is read in place of the back buffer.
    "LARP_CAPTURE_FRAMES",
    "LARP_CAPTURE_FULLRES",
    "LARP_CAPTURE_SCENE",
    "LARP_CAPTURE_WORLD",
    "LARP_CAPTURE_WORLD_EVERY",
    // Found by the analysis of larpcity's changes (12/12), ahead of an A/B
    // (`LARP_GUARD_HOT`, found the same way, is above).
    // `host::sendprep`: whether a submission is split into groups sent as
    // each is prepared, into how many, and from what weight.
    "LARP_SEND_AS_PREPARED",
    "LARP_SEND_AS_PREPARED_PARTS",
    "LARP_SEND_AS_PREPARED_MIN_WEIGHT",
    // Which thread writes the log's lines (`larp_core::logging`; also under
    // the `LARP_LOG_` prefix, named here for the A/B).
    "LARP_LOG_ASYNC",
    // vodka's open pull requests ported off by default (JLVI, 12/12), each
    // followed to where it is read.
    // `host::relay_worker`: how the relay takes the landable front of the
    // line and whether it reuses its buffers (PR #678).
    "LARP_RELAY_REUSE",
    // `host::texture_drain`: which threads make a drain's slots again (the
    // same slots from the same records, PR #949).
    "LARP_DRAIN_ASIDE",
    // `pipeline::host::GraphicsState::write_blend`: how a key's text is
    // made, never what it says (the same bytes, PR #725).
    "LARP_BLEND_TEXT_REUSE",
    // `pipeline::created::parse`: whether replay shares identical graphics
    // streams and their decoded state (the same keys, PR #701).
    "LARP_REPLAY_SHARED_STATES",
    // `pipeline::created::containers`: how replay reads the stored shaders
    // and resolves them (the same shaders, hashes and keys, PR #698).
    "LARP_REPLAY_SHADERS_ONCE",
    // larpcity ports of 12/12 (b), followed to where they are read:
    // `texevents`: the upload bytes a released read gives back.
    "LARP_UPLOAD_UNRESERVE",
    // `host`: the sizes of the lists' scratch chunks.
    "LARP_SCRATCH_MIDDLE",
    // vodka's open PRs on the card's memory (JLVI, 12/12; `perf_flags`, each
    // off unless 1), each followed to where it is read: what the card's
    // memory keeps and where, never a translation, a root signature, a
    // description or a static sampler.
    // `rt` `ended`: the heap slots of an ended top level let go of it (#961).
    "LARP_RT_SLOTS_LET_GO",
    // `poolheap` `ResetViews`: a frame reset also clears the slots that keep
    // host copies of a superseded placement (#961).
    "LARP_ALIAS_RESET_PLACED",
    // `resource` `release_placed_in`: the textures made for placed views let
    // go of their host copies with their memory (#961).
    "LARP_PLACED_TEXTURES_LET_GO",
    // `texheap`, `d3d12ma/shim.cpp`, `mips`: the texture pools' block size,
    // their empty blocks' release and the compaction's moves (#971).
    "LARP_TEXHEAP_TIGHT",
    // `heaps` `fixed_kind`, `rt`: geometry chunks and structure slabs in the
    // fixed 4 MiB heaps (#971).
    "LARP_FIXED_CHUNK_HEAPS",
    // `mips` `submission`: the store's trim and the compaction on a thread
    // of their own (#947).
    "LARP_COMPACT_THREAD",
    // `ui_half`: the interface targets' host copies at half size on a 1080p
    // display (#944): the same formats and views, the draws' viewports and
    // scissors (dynamic state) halved, never a pipeline's description.
    "LARP_UI_HALF",
    // `pieces`, `sparse`, `heaps`: the geometry's chunks' size, heaps and
    // moves (#945): where the same bytes lie on the card.
    "LARP_GEOMETRY_CHUNK_HEAPS",
    // (JLVI 0.5.3, lot B) `perf_ports`: the CPU ports' two groups and their ports, each off
    // unless asked: how the host does its work, never a translation, a root signature, a
    // description or a static sampler (`perf_ports::SWITCHES`, checked below).
    // The groups: the submission side (vodka) and the draws' side (MiniXS v2.2.0-rc.3).
    "LARP_SEND_GATES",
    "LARP_DRAW_MEMOS",
    // `heaps` `take`, `request_growth`: who makes an upload heap and how long a miss
    // waits for it (vodka 0.7.0, #677).
    "LARP_UPLOAD_GROWTH_GATE",
    // `host` `behind_copies`, `signal_copies`: how the CPU remembers a queue's wait for the
    // copy queue; the same waits on the same queues (vodka PR #1119).
    "LARP_COPY_ORDER_LOCKFREE",
    // `draw` `readable`, `looked`: whether a list remembers what a view without a staged slot
    // needs; the same views and uses (MiniXS v2.2.0-rc.3, #635).
    "LARP_LOOKED_MEMO",
    // `tablefill` `entries`: whether a table layout's entries are read again or taken from the
    // thread's cache; the same entries (MiniXS v2.2.0-rc.3, 53be13e).
    "LARP_TABLEFILL_CACHE",
    // (JLVI diag-dred, 13/12) `rtdiag`: DRED, names, events and crumbs
    // around the ray-tracing passes and the title's traces, and the report
    // at a removal; never a translation, a root signature or a description.
    "LARP_RT_DIAG",
    // (JLVI defer-unmap, 13/12) `sparse`: when the chunks of ray tracing's reserved buffers are
    // mapped to NULL (behind the host's fence and frames, or never while the buffer lives):
    // queue operations on the same bytes, never a translation, a root signature or a description.
    "LARP_RT_DEFER_UNMAP",
    // `sparse` `tier`: the same buffers made whole in place of reserved ones; read nowhere else.
    // Out of this list, a run with it read none of the warm manifest's entries, so an A/B against
    // the reserved buffers also compared a cold start (JLVI defer-unmap, 13/12).
    "LARP_RT_WHOLE",
    // (JLVI 0.5.2, A7; after MiniXS v2.2.0-rc.3 f24d23b) `host` `dred_on`, `dred_hw_on`: DRED's
    // breadcrumbs, page faults and names, and with `1` (not `hw`) the markers, no folded barriers
    // (`fold_barriers`) and no parked lists (`can_park`): what the lists record and how they are
    // sent, never a translation, a root signature, a description or a static sampler. Out of this
    // list, a run with DRED read none of the warm manifest's entries (a cold start).
    "LARP_D3D12_DRED",
    // (JLVI 0.5.2, A7) `rt` `drop_unbuilt` on the `drop-unbuilt` branch (vodka 0.7.0): whether a
    // dispatch that traces a top level not built yet is dropped; read nowhere on this branch, listed
    // so that a profile that sets it keeps the warm manifest whichever executable reads it.
    "LARP_DROP_UNBUILT_RT",
    // Stability ports of JLVI 0.5.3 (jalon 234; `perf_flags`, each off unless 1), each followed
    // to where it is read.
    // `descriptor::host` `null_fill_plan` (vodka PR #1272): which slots of a new descriptor heap
    // are made null at its making, a sampler heap's fallbacks past the title's slots kept: the
    // heap's contents, never a root signature, a description or a static sampler.
    "LARP_KEEP_SAMPLER_FALLBACKS",
    // This module's `load`, `blobs::save_soon` and `make` (vodka PR #1314): which file of the
    // manifest is read and written, when it is saved, a line of the log. Out of this list, a run
    // with it would be of another identity, and would never take the legacy file of its own.
    "LARP_WARM_MANIFEST_SCOPED",
    // (JLVI, jalon 232: vodka 0ea51a8, larp #5609) `texevents` `view_age_mode`, read in
    // `texevents` and `descriptor::host`: whether a streamed texture's view is made ahead in a
    // scratch heap no list reads and its slot waits for the submissions older than the view;
    // when a slot is written and with what, never a translation, a root signature, a
    // description or a static sampler.
    "LARP_VIEW_AGE",
    // (JLVI 0.5.3, processor lot A, jalon 234; `perf_flags`, each off unless asked) Followed to
    // where each is read: how recording, submission and the threads do the same work, never a
    // translation, a root signature, a description, a static sampler or a blob's name.
    // `perf_flags`: the layer's group, every item below of this crate at once.
    "LARP_CPU_A_LAYER",
    // `host` `zero_card_budget`, `make_card_budget`; `list` `resolve`: the list's List7 borrowed
    // for methods of List1 and List2 (vodka PR #1329): the same calls on the same list.
    "LARP_LIST7_BORROW",
    // `pipeline::blobs` `read`: a valid disk entry's payload lent to the driver, not copied
    // (vodka PR #1321): the same names, files, header, validation and bytes given.
    "LARP_BLOB_BORROW",
    // `draw` heap pass, `descriptor::host` `note_buffer`: which buffer slots the next pass looks
    // at again (vodka PR #1249, larp-amd `LARP_PASS_ECHO`): the same slots made from the same
    // records.
    "LARP_PASS_NO_ECHO",
    // `host` `late_most`: how many host lists may be in the air before the submitting thread
    // waits for fewer (larp-amd 4.7): when the same lists go to the card.
    "LARP_LATE_MOST",
    // `larp_hle` `placement` `cpu_a_threads`: the title's threads' group, every item below at once.
    "LARP_CPU_A_THREADS",
    // `larp_hle` `placement` `raise`: the title's recording threads and the layer's frame threads
    // raised to highest (larp-amd 4.7): at what priority threads run.
    "LARP_RECORD_PRIORITY",
    // `larp_hle` `joinwake`: hooks of the title's task-graph join that wake its sleeping job
    // workers, and the mark of its counters (larp-amd 4.7): title code, no pipeline.
    "LARP_JOIN_WAKE",
    "LARP_JOIN_WAKE_MS",
    // (JLVI 0.6, larpcity #6324 via MiniXS v2.2.0-rc.5) `draw` `input_buffers`, `bind`: whether
    // root views the title left unset read zeros and vertex and index views are cut to their
    // copy: what a list binds, never a translation, a root signature, a description or a static
    // sampler.
    "LARP_SAFE_VIEWS",
    // (JLVI 0.6, MiniXS v2.2.0-rc.5) `host` `submit`, `tiles_move`: on which submissions the
    // geometry chunks move and how long their payload is held: queue work on the same bytes,
    // never a translation, a root signature, a description or a static sampler.
    "LARP_TILES_MOVE_GUARD",
    // ---- vodka-rdna (VGLALALA/vodka-rdna, GPL-3.0-or-later; JLVI 0.6, 13/12) ----
    // Each port's switches below its lot's line, each followed to where it is read.
    // Lot M (memory, ray tracing, DirectStorage):
    // `larp_hle` `dstorage` `read_exact_at`: whether a read Windows refused for want of a
    // resource is made again after a wait (add5f88): the same bytes read, later.
    "LARP_DSTORAGE_RETRY",
    // `cardmem` `pressure_tick`, `heaps` `trim_idle_card_spare`: how far the streaming
    // pressure rises and how soon empty card heaps go past the system's budget (9cd83d0):
    // which mips are streamed and when memory is let go, never a description.
    "LARP_VRAM_OVER_BUDGET",
    // `larp_hle` `xmem` `reserve_low_4gb`, `XMemVirtualAlloc`: whether low-4GiB address space
    // is held from launch for the title's 32-bit pools (9cd83d0; JLVI 0.6.1: otherwise from
    // device creation, vodka v0.7.1's `reserve_low4g_cushion`): where memory is, never a
    // description.
    "LARP_LOW_VA_GUARD",
    // `rt` `record_jobs`: whether the ray tracing work's UAV barriers on title writes are
    // global or scoped (9cd83d0): queue order of the same work, never a description.
    "LARP_RT_GLOBAL_BARRIERS",
    // `rt` `held`: for how many first tracing frames the dispatches that trace are dropped
    // (aa1e59c): which dispatches run, never a description.
    "LARP_RT_HOLD_FRAMES",
    // Lot A (shader translation on AMD hosts):
    // `pipeline::make` `Traced`: the file a line is written to as each pipeline's making
    // begins and ends (c469a5f): a trace, never a description, a translation or a blob's name.
    "LARP_PIPELINE_TRACE",

    // Lot B (frame generation, FSR, Anti-Lag 2, pacing):
    // `antilag` (3844904): whether the AMD driver delays the game tick and is given the frame
    // markers (an AMD card alone): when the title's thread runs, never what a pipeline is.
    "LARP_ANTI_LAG",
    // `antilag::with_fg` (1d23ea2): whether Anti-Lag 2 stays on while frame generation runs.
    "LARP_ANTILAG_WITH_FG",
    // `dlssfg` `Presenting::show` (c9f396f): the size FSR frame generation's pictures are drawn
    // to and the part of the back buffer: the same pictures shown, never a pipeline of the title.
    "LARP_FG_FIT",
    // `dlssfg` `pictures_for`, `present` (00ca6b0): when FSR frame generation lets go of its old
    // pictures and feature: the same generation, never a pipeline of the title.
    "LARP_FG_LET_GO",
    // `dlssfg` `present` (1007597): FSR frame generation's pace and which of the title's frames
    // it generates to: the same generation, never a pipeline of the title.
    "LARP_FG_CADENCE",
    // `dlssfg` `present` (82f9bf4): whether a camera jump resets FSR frame generation.
    "LARP_FG_CAMERA_CUT",
    // `dlssfg` `Presenting::present` (feb5033): the interval and flags of FSR frame generation's
    // own presents: when a picture is shown, never what it is.
    "LARP_FG_PRESENT_NOW",
    // `dlssfg` `pacer` (4bc17a6): which waiting picture a late pacer shows.
    "LARP_FG_TAKE_DUE",
    // `fsrfg` `Context::make` (afcc18f, lalatarkas): which FidelityFX provider interpolates (a
    // version asked of AMD's runtime; unset or `default`, the SDK's): never a pipeline of the title.
    "LARP_FSR_FG_VERSION",
    // `frame::wait`, `dlssfg` `pace_anchor` (c4c4647, lalatarkas): when the title's frames start
    // and when FSR 2x shows the title's picture: time, never a pipeline of the title.
    "LARP_EVEN_PACING",
    // `host` `own_buffers` (e501110): how many buffers the layer's own swap chain has (3 on AMD
    // unless set): the same pictures, never a pipeline of the title.
    "LARP_SWAP_BUFFERS",

    // Lot C (memory and CPU performance, textures, tools):
    // (`LARP_HEAP_DIRECT`, whose default follows the card since 5b8061e, is above.)
    // `larp_hle` `waits`: whether the title's non-alertable single-object waits poll for a
    // few microseconds before blocking (5b8061e, Revive #106): when a thread wakes, never
    // what a pipeline is made of.
    "LARP_WAIT_SPIN_US",
    // The adaptive reads and uploads (ff63505, Revive #107): `larp_hle` `dstorage`'s staging
    // size and default workers, `staging`'s spare arenas' idle time, `texevents`' late-read
    // threads: when and where bytes are read and put up, never which.
    "LARP_ADAPTIVE_IO",
    "LARP_DSTORAGE_STAGING_MB",
    "LARP_STAGING_IDLE_MS",
    "LARP_TEXEVENT_THREADS",
    // `ownedslab` `place`: whether owned copies are placed in shared heaps at all (72a4ee1's
    // escape hatch, on), and how those heaps may grow on a card under 10 GiB (9cd83d0): where a
    // copy's bytes live, never what a pipeline is made of.
    "LARP_COPY_SLAB",
    "LARP_COPY_SLAB_TIGHT",
    // `sampler::console`: whether the title's secondary level bias is added to the samplers it
    // makes in its heaps (abd7f39): descriptors written at run time, never a static sampler, a
    // root signature or a description. (`LARP_ANISOTROPY`, which raises static samplers too, is
    // not runtime-only: a blob it changes is named apart.)
    "LARP_SECONDARY_BIAS",
    // `pipeline::make` `lasting`: whether a shadow program's draw waits for its pipeline instead
    // of being skipped while it is made (35afbfb): when a pipeline is used, never what it is.
    "LARP_SHADOW_WAIT",
    // `host` `create`: whether `LARP_D3D12_DRED=hw` leaves the auto-breadcrumbs off (4a4dec9):
    // what the runtime records for a crash report, never a pipeline.
    "LARP_DRED_HW_LIGHT",
    // `frametimes`: a file every time between presents is written to (2ca7a69), a tool.
    "LARP_FRAMETIMES",

    // Lot D (title features, settings, menus):
    // `larp_hle` `bink` `SkipMovies` (9b0b63d, MiniXS): which of the title's Bink exports are
    // bound to the movie skipper: title code that plays movies, never a pipeline.
    "LARP_SKIP_BINK",
    "LARP_SKIP_INTRO",
    // `larp_hle` `settings` `upscaler_when` (3c38fcc, lalatarkas): whether an F10 change of the
    // upscaler waits for the next start: when the title resets its frame, never a pipeline.
    "LARP_DEFER_UPSCALER_RESET",
    // `pipeline` `use_pipeline_cache`, `listed_containers_wanted` (792daea): whether a shipped
    // list of the title's creations is taken and its containers stored from the game files:
    // which pipelines are made early, from the same descriptions, never what one is made of.
    "LARP_PIPELINE_LIST",

    // (JLVI 0.6.3) vodka-rdna v1.4.1-pre.1/pre.2 (9cd83d0, 20b03d5), each followed to where it
    // is read (`VODKA_RDNA_063`, checked below):
    // `xess` `extras`, `dlss` `dispatch`, `sharpen` `status`: XeSS's responsive mask, its preset
    // and the sharpening after it: the upscaler's own work, never a pipeline of the title.
    "LARP_XESS_EXTRAS",
    // `larp_core::logging` `init`, `larp_loader` `crash`, `apps/larp` `main` (20b03d5): the
    // diagnostic mode's log lines and crash reports, the early crash log and where minidumps
    // go: what is written about a run, never a translation, a root signature or a description.
    // (vodka-rdna also lists `LARP_D3D12_DEBUG` and `LARP_D3D12_GBV` here; JLVI keeps
    // `LARP_D3D12_DEBUG` in the identity on purpose, `KEPT` below, and reads no `_GBV`.)
    "LARP_DIAGNOSTIC",
    "LARP_CRASH_LOG",
    "LARP_CRASH_DUMP_DIR",
    // `apps/larp` `mods` `load_script_hooks` (20b03d5): which listed DLLs are loaded beside the
    // title, as `LARP_MODS` above: title-side code, never a pipeline's description.
    "LARP_SCRIPT_HOOKS",
    // `fsr` `create` (20b03d5): which FidelityFX upscaler provider a context is made with, as
    // `LARP_FSR_FG_VERSION` above: never a pipeline of the title.
    "LARP_FSR_VERSION",
    // `barriers` `side`, `bracket_in_list`, `texture` `alias`, `passrec` (098203d, opt-in since
    // 20b03d5; vodka-rdna lists it here too): the host layout a texture the title's shaders read
    // rests in, and the brackets of the layer's copies: barriers, never a translation, a root
    // signature, a description or a static sampler.
    "LARP_KEEP_SRV_LAYOUT",

    // ---- end of vodka-rdna ----

    // (JLVI, port-larpcity-1213; `perf_flags`, each off unless asked, `LARPCITY_1213` checked
    // below) Followed to where each is read.
    // `resource` `host_texture`, `placedrt`: where some render targets' memory comes from
    // (larpcity #3285, the same name as larpcity's): a texture made with the same description,
    // layout, clear value and formats either way, so no pipeline's description or translation.
    "LARP_COMMITTED_RT_PLACED_TEST",
    // `texture` `alias`: whether a cached alias copy plan is checked against the textures under
    // the view (larpcity #1998): which copies a list records, never a pipeline.
    "LARP_ALIAS_CHECK",
    // (JLVI, port-minixs-amd-1213; `perf_flags`, each off unless asked) Followed to where each
    // is read.
    // `pipeline::make` `progress`, `wait_until_all_made`: whether the title's holds for its
    // pipelines end after 180 s with none made (larp-amd 4.7.3): when the title goes on and a
    // line of the log, never a translation, a root signature, a description or a blob's name.
    "LARP_PIPELINE_HOLD_STUCK",
    // `memcheck`: Windows' memory and page file said in the log at the start (larp-amd 4.7.3's
    // launcher check): a read of the registry and of the memory status, nothing the host does.
    "LARP_MEMORY_CHECK",
    // (JLVI 0.6, maj-soir-larpcity, larpcity #6491) `descriptor` `forget`, `descriptor::stage`
    // `retire_released`, `resource`'s drop: when a released resource's kept views are retired:
    // the lifetime of views and host copies, never a translation, a root signature, a
    // description or a static sampler.
    "LARP_RETIRE_RELEASED_VIEWS",
    // (JLVI 0.6, maj-soir-larpcity, larpcity #6555) `mips` `level_image`, `tight_upload`: how
    // the CPU reads an unsent level from upload memory; the same bytes, never a translation, a
    // root signature, a description or a static sampler.
    "LARP_MIPS_UPLOAD_STREAM",
    // (JLVI 0.6, maj-soir-larpcity, larpcity #6482 by mihalij) `pipeline` `LARP_SHADER_SAVE=<dir>`:
    // where each shader is dumped as the title gave it and as translated; the dumped files are no
    // input of any pipeline. Out of this list, a run that dumps read none of the warm manifest.
    "LARP_SHADER_SAVE",
    // (JLVI 0.6, larpcity #1450 / #4650 via MiniXS v2.2.0-rc.6) `residency_tiers`, `poolheap`:
    // the WDDM residency priority of heaps and committed resources: where the memory stays,
    // never a translation, a root signature, a description or a static sampler.
    "LARP_RESIDENCY_PRIORITY",
    "LARP_RESIDENCY_ALIAS_POOL",
    // (JLVI 0.6.1) vodka v0.7.1's new runtime switches, listed and followed by vodka
    // (`runtime_changes_reuse_entries_but_description_inputs_do_not`), the others of its list
    // being above already: texture lookups cached per worker (`LARP_TEXTURE_AT_CACHE`), the card
    // heaps' and texture blocks' sizes, the audio's logical cap, timing and mixer cadence, the
    // pipeline workers' recovery, the lazy replay of drawn pipelines (hodenbaer #1201), the
    // compaction's timing, DLSS's bias mask and the alias pool's sharing: where memory lies, when
    // work runs and what the sound does, never a translation, a root signature, a description
    // or a static sampler.
    "LARP_TEXTURE_AT_CACHE",
    "LARP_CARD_HEAP_MB",
    "LARP_TEX_BLOCK_MB",
    "LARP_AUDIO_LOGICAL_CAP",
    "LARP_AUDIO_TIMING",
    "LARP_MIXER_CADENCE",
    "LARP_PIPELINE_RECOVERY",
    "LARP_LAZY_DRAWN_REPLAY",
    "LARP_COMPACT_TIMING",
    "LARP_DLSS_BIAS_MASK",
    "LARP_ALIAS_SHARE",
    "LARP_ALIAS_OWN",
    "LARP_ALIAS_WHOLE",
    "LARP_ALIAS_SHARE_MIN",
    // vodka v0.7.2 (runtime only there too): the storage workers' priority, the texture
    // job limits, cutscene and sibling pipeline preloading.
    "LARP_DSTORAGE_PRIORITY",
    "LARP_ADAPTIVE_MIP_LIMITS",
    "LARP_CUT_PSO_PRELOAD",
    "LARP_WARM_SIBLINGS",
    // SDK discovery paths do not change the title's pipeline descriptions. (JLVI 0.6.3: vodka
    // v0.7.5 names `LARP_DLSS_PATH`, `_FSR_PATH`, `_XESS_PATH` and `_LATEWARP_PATH` here; they
    // are listed above already, and `runtime_only_names_each_knob_once` wants each once.)
    // CPU scheduling, audio, streaming and promoted-stage cache knobs. (`LARP_TEXEVENT_THREADS`,
    // which vodka v0.7.5 names here too, is in the vodka-rdna section above.)
    "LARP_DISABLE_ECOQOS",
    "LARP_PROMOTED_STAGE_CACHE",
    "LARP_XMA_SIMD",
    "LARP_SUBRENDER_LPT",
    "LARP_SUBRENDER_FAST_POP",
    "LARP_SUBRENDER_A2_FIRST",
    "LARP_SUBRENDER_BOOST_PRIORITY",
    "LARP_LPT_HOIST_DEP",
    "LARP_LPT_DYNAMIC_POP",
    "LARP_LIGHTING_SPLIT",
    "LARP_LIGHTING_SPLIT_3WAY",
    "LARP_LIGHTING_SPLIT_4WAY",
    "LARP_LIGHTING_3WAY_SYNC",
    "LARP_LIGHTING_BOOST",
    "LARP_LIGHTING_PROF",
    "LARP_P11_SPLIT",
    "LARP_RT_PHASE_BOOST",
];
/// Nor do those with these prefixes.
const RUNTIME_ONLY_PREFIXES: [&str; 3] = ["LARP_PRELOAD_", "LARP_LOG_", "LARP_FRAME_WARP"];

/// The screen effects' variables: in the identity by the value the
/// translations take ([`Parts::effects`]), not by their text. The settings
/// file's row asks for the same effect when the variable is unset
/// (`larp_hle::settings`), and a value the variable does not take asks for
/// nothing: the text alone told neither (JLVI, jalon 212).
const BY_VALUE: [&str; 4] = ["LARP_DEPTH_OF_FIELD", "LARP_VIGNETTE", "LARP_DARK_EDGES", "LARP_HEAT_HAZE"];

/// `LARP_WARM_MANIFEST`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Off,
    On,
    Verify,
}

/// The words `LARP_WARM_MANIFEST` takes.
const WORDS: [&str; 9] = ["0", "off", "false", "no", "1", "on", "true", "yes", "verify"];

/// `LARP_WARM_MANIFEST`'s mode: on unless an off word or `verify`; a value
/// that is none of [`WORDS`] warns and is on.
fn parse_mode(value: Option<&OsStr>) -> Mode {
    let Some(raw) = value else { return Mode::On };
    let lossy = raw.to_string_lossy();
    let said = lossy.trim();
    if said.is_empty() {
        return Mode::On;
    }
    match WORDS.iter().copied().find(|w| w.eq_ignore_ascii_case(said)) {
        Some("0" | "off" | "false" | "no") => Mode::Off,
        Some("verify") => Mode::Verify,
        Some(_) => Mode::On,
        None => {
            tracing::warn!(
                "LARP_WARM_MANIFEST: {raw:?} is none of {}; ignored",
                WORDS.join(", ")
            );
            Mode::On
        }
    }
}

/// What `Pending::make` does with a pipeline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Warm {
    /// Describes and makes it as without a manifest (`blobs::unless_on_disk`).
    Normal,
    /// Passes it over: its blob is on disk under the name the manifest has.
    Skip,
    /// Describes it as without a manifest and checks the name against it.
    Verify,
}

/// What `Pending::make` does with a pipeline made only for its blob
/// (`warming`), given whether the manifest has a name for it (`listed`) and
/// whether a blob of that name is on disk.
pub(crate) fn warm_decision(mode: Mode, warming: bool, listed: bool, on_disk: bool) -> Warm {
    if !warming || !listed || !on_disk {
        return Warm::Normal;
    }
    match mode {
        Mode::Off => Warm::Normal,
        Mode::On => Warm::Skip,
        Mode::Verify => Warm::Verify,
    }
}

/// Pipelines passed over by the manifest, and entries `verify` found wrong.
pub(crate) static SKIPPED: AtomicU64 = AtomicU64::new(0);
pub(crate) static MISMATCHED: AtomicU64 = AtomicU64::new(0);

type Entries = HashMap<[u8; 16], [u8; 16]>;

struct Loaded {
    mode: Mode,
    path: PathBuf,
    identity: [u8; IDENTITY],
    state: Mutex<State>,
    trimmed: Once,
}

struct State {
    entries: Entries,
    /// Changed since the file was read or written.
    dirty: bool,
}

static MANIFEST: OnceLock<Loaded> = OnceLock::new();
/// One save at a time, in the order their contents were taken.
static FLUSHING: Mutex<()> = Mutex::new(());

fn state(loaded: &Loaded) -> std::sync::MutexGuard<'_, State> {
    loaded.state.lock().unwrap_or_else(|e| e.into_inner())
}

/// Reads the manifest of this build, if it is on (`make::listed`, before
/// the listed pipelines are queued; until then every pipeline is made as
/// without one). Hashes the executable, on the calling thread.
pub(crate) fn load() {
    if MANIFEST.get().is_some() {
        return;
    }
    // (JLVI 0.5.3, vodka PR #1314) read once and said here, at the start,
    // whatever the mode. (JLVI 0.6.1) vodka v0.7.1 keeps one file per identity
    // always ([`load_from`]): the switch chooses nothing, its line stays.
    let _scoped = crate::perf_flags::warm_manifest_scoped();
    let mode = parse_mode(std::env::var_os("LARP_WARM_MANIFEST").as_deref());
    if mode == Mode::Off {
        tracing::info!("pipeline warm manifest: off (LARP_WARM_MANIFEST)");
        return;
    }
    let Some(dir) = super::blobs::entries_dir() else {
        tracing::debug!("pipeline warm manifest: off, the pipelines' blobs are not kept on disk");
        return;
    };
    let began = std::time::Instant::now();
    let Some(identity) = identity_now(dir) else { return };
    let (loaded, found) = load_from(dir, identity, mode);
    let count = state(&loaded).entries.len();
    if MANIFEST.set(loaded).is_err() {
        return;
    }
    let ms = began.elapsed().as_millis() as u64;
    if count > 0 {
        tracing::info!(
            entries = count,
            file = found,
            ?mode,
            ms,
            "pipeline warm manifest: loaded, pipelines with a blob on disk are passed over undescribed"
        );
    } else {
        tracing::info!(file = found, ?mode, ms, "pipeline warm manifest: no entries");
    }
}

fn manifest_path(dir: &Path, identity: &[u8; IDENTITY]) -> PathBuf {
    let hex = blake3::Hash::from_bytes(*identity).to_hex();
    dir.join(format!("{FILE_PREFIX}{hex}.bin"))
}

/// Rebuild missing or invalid manifests from the usual pipeline descriptions.
/// Leave both forms of unchecked v1 manifest untouched for downgrades.
fn load_from(dir: &Path, identity: [u8; IDENTITY], mode: Mode) -> (Loaded, &'static str) {
    let path = manifest_path(dir, &identity);
    let read = match std::fs::read(&path) {
        Ok(bytes) => decode(&bytes, &identity).ok_or("invalid manifest"),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Err("none"),
        Err(e) => {
            tracing::warn!(error = %e, path = %path.display(), "pipeline warm manifest: not read, written anew");
            Err("unreadable")
        }
    };
    let (entries, found) = match read {
        Ok(entries) => {
            // A fully warm configuration can run for months without a
            // checkpoint. Count a successful load for retention too, once
            // per process. Read-only caches remain usable.
            if path.symlink_metadata().is_ok_and(|m| m.is_file())
                && let Ok(file) = File::options().write(true).open(&path)
            {
                let _ = file.set_modified(std::time::SystemTime::now());
            }
            (entries, "current")
        }
        Err(reason) => (Entries::new(), reason),
    };
    let state = Mutex::new(State { entries, dirty: false });
    (Loaded { mode, path, identity, state, trimmed: Once::new() }, found)
}

/// The mode of a loaded manifest; [`Mode::Off`] without one.
pub(crate) fn mode() -> Mode {
    MANIFEST.get().map_or(Mode::Off, |loaded| loaded.mode)
}

/// The blob's name the manifest has for the title pipeline with `key`.
pub(crate) fn expected(key: &str) -> Option<String> {
    let loaded = MANIFEST.get()?;
    let key = hex16(key)?;
    let name = *state(loaded).entries.get(&key)?;
    Some(to_hex(&name))
}

/// The title pipeline with `key` was made, loaded or passed over under the
/// blob's name `name` (`blobs::take_last_name`). A key or name that is not
/// 32 lower-case hex digits is not kept. A name that holds this run's own
/// static sampler places (`run_own`, `super::samplers::take_run_own`) is not
/// kept either, and drops the key's entry: a later run never reads that blob,
/// and would pass the pipeline over for an older one of another name.
pub(crate) fn note(key: &str, name: Option<String>, run_own: bool) {
    let Some(loaded) = MANIFEST.get() else { return };
    let mut state = state(loaded);
    if described_into(&mut state.entries, key, name.as_deref(), run_own) {
        state.dirty = true;
    }
}

/// [`note`] in `entries`; whether that changed them.
fn described_into(entries: &mut Entries, key: &str, name: Option<&str>, run_own: bool) -> bool {
    if run_own {
        return hex16(key).is_some_and(|key| entries.remove(&key).is_some());
    }
    name.is_some_and(|name| note_into(entries, key, name))
}

/// Puts `key`'s `name` in `entries`; whether that changed them.
fn note_into(entries: &mut Entries, key: &str, name: &str) -> bool {
    let (Some(key), Some(name)) = (hex16(key), hex16(name)) else { return false };
    entries.insert(key, name) != Some(name)
}

/// Drops the entry of the title pipeline with `key`.
pub(crate) fn forget(key: &str) {
    let (Some(loaded), Some(key)) = (MANIFEST.get(), hex16(key)) else { return };
    let mut state = state(loaded);
    if state.entries.remove(&key).is_some() {
        state.dirty = true;
    }
}

/// `verify`: whether the name the pipeline with `key` was described under
/// (`actual`) is the one the manifest has; a mismatch is counted and said.
pub(crate) fn verified(key: &str, expected: &str, actual: Option<&str>) -> bool {
    if actual == Some(expected) {
        return true;
    }
    let n = MISMATCHED.fetch_add(1, Ordering::Relaxed);
    if n < 16 {
        tracing::warn!(
            pipeline = key,
            expected,
            actual = actual.unwrap_or("none"),
            "pipeline warm manifest: an entry names another blob than the pipeline's (LARP_WARM_MANIFEST=verify), it is replaced"
        );
    }
    false
}

/// An executable change can rebuild the manifest entirely from existing
/// blobs. Neither new blob writes nor new title creations are required.
pub(super) fn waiting() -> bool {
    MANIFEST.get().is_some_and(|loaded| state(loaded).dirty)
}

/// Writes the manifest if it changed (`blobs::save_created`): the number of
/// entries written, `None` without a manifest or a change. A failed write
/// is tried again at the next save.
pub(crate) fn flush() -> Option<io::Result<usize>> {
    flush_loaded(MANIFEST.get()?)
}

fn flush_loaded(loaded: &Loaded) -> Option<io::Result<usize>> {
    let _one = FLUSHING.lock().unwrap_or_else(|e| e.into_inner());
    let (count, mut bytes) = {
        let mut state = state(loaded);
        if !state.dirty {
            return None;
        }
        state.dirty = false;
        let entries = state.entries.iter().map(|(k, v)| (*k, *v));
        (entries.len(), snapshot(&loaded.identity, entries))
    };
    finish_snapshot(&mut bytes);
    match write_whole(&loaded.path, &bytes) {
        Ok(()) => {
            loaded.trimmed.call_once(|| trim_manifests(&loaded.path));
            tracing::debug!(
                entries = count,
                skipped = SKIPPED.load(Ordering::Relaxed),
                mismatched = MISMATCHED.load(Ordering::Relaxed),
                "pipeline warm manifest: written"
            );
            Some(Ok(count))
        }
        Err(e) => {
            state(loaded).dirty = true;
            Some(Err(e))
        }
    }
}

/// Retention only needs to recognize our own files. Reuse also requires the digest.
fn matches_header(header: &[u8; HEADER], identity: &[u8; IDENTITY]) -> bool {
    header.starts_with(MAGIC) && header[MAGIC.len()..] == identity[..]
}

/// Verify the entire snapshot before trusting any mapping.
fn decode(bytes: &[u8], identity: &[u8; IDENTITY]) -> Option<Entries> {
    let (body, digest) = bytes.split_last_chunk::<{ blake3::OUT_LEN }>()?;
    let (header, payload) = body.split_first_chunk::<HEADER>()?;
    let (records, tail) = payload.as_chunks::<RECORD>();
    if !matches_header(header, identity) || !tail.is_empty() || blake3::hash(body).as_bytes() != digest {
        return None;
    }
    let mut entries = Entries::with_capacity(records.len());
    let mut previous = None;
    for record in records {
        let (key, name) = record.split_first_chunk::<16>()?;
        if previous.is_some_and(|last| last >= key) {
            return None;
        }
        previous = Some(key);
        entries.insert(*key, name.try_into().ok()?);
    }
    Some(entries)
}

/// Copy the records directly into the file buffer while holding the state lock.
/// Allocate the digest space now so we can finish the snapshot in place.
fn snapshot(
    identity: &[u8; IDENTITY],
    entries: impl ExactSizeIterator<Item = ([u8; 16], [u8; 16])>,
) -> Vec<u8> {
    let end = HEADER + entries.len() * RECORD;
    let mut bytes = vec![0; end + blake3::OUT_LEN];
    bytes[..MAGIC.len()].copy_from_slice(MAGIC);
    bytes[MAGIC.len()..HEADER].copy_from_slice(identity);
    let (records, _) = bytes[HEADER..end].as_chunks_mut::<RECORD>();
    for (record, (key, name)) in records.iter_mut().zip(entries) {
        record[..16].copy_from_slice(&key);
        record[16..].copy_from_slice(&name);
    }
    bytes
}

/// Sort and hash after releasing the state lock. Reading each unique key
/// as big-endian preserves the v2 byte order without comparing blob names.
fn finish_snapshot(bytes: &mut [u8]) {
    let (body, digest) = bytes.split_at_mut(bytes.len() - blake3::OUT_LEN);
    let (records, tail) = body[HEADER..].as_chunks_mut::<RECORD>();
    debug_assert!(tail.is_empty());
    records.sort_unstable_by_key(|record| u128::from_be_bytes(*record.first_chunk().unwrap()));
    digest.copy_from_slice(blake3::hash(body).as_bytes());
}

/// Writes `bytes` to a temporary name beside `path`, renamed over it when
/// whole: the file under `path` is always a whole one.
fn write_whole(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let written = File::create(&tmp)
        .and_then(|mut file| {
            file.write_all(bytes)?;
            file.sync_data()
        })
        .and_then(|()| std::fs::rename(&tmp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

/// Best effort after the first successful publication. Keep this file and
/// the most recently used others. Never walk blob buckets or touch the
/// older formats, temporary files, links or a file whose header doesn't match.
fn trim_manifests(current: &Path) {
    let Some(dir) = current.parent() else { return };
    let Ok(files) = std::fs::read_dir(dir) else { return };
    let mut others: Vec<_> = files.flatten().filter_map(|file| {
        let name = file.file_name();
        let hex = name.to_str()?.strip_prefix(FILE_PREFIX)?.strip_suffix(".bin")?;
        let identity = *blake3::Hash::from_hex(hex).ok()?.as_bytes();
        let path = file.path();
        if path == current || path != manifest_path(dir, &identity) || !file.file_type().ok()?.is_file() {
            return None;
        }
        Some((file.metadata().ok()?.modified().ok()?, path, identity))
    }).collect();
    if others.len() < KEEP_MANIFESTS {
        return;
    }
    others.sort_unstable();
    let mut kept = 1;
    for (modified, path, identity) in others.into_iter().rev() {
        let mut header = [0; HEADER];
        if File::open(&path).and_then(|mut f| f.read_exact(&mut header)).is_err()
            || !matches_header(&header, &identity)
        {
            continue;
        }
        if kept < KEEP_MANIFESTS {
            kept += 1;
            continue;
        }
        // Another process may have replaced this manifest during the scan.
        if std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_file() && m.modified().ok() == Some(modified)) {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// 32 lower-case hex digits as 16 bytes; `None` for anything else.
fn hex16(text: &str) -> Option<[u8; 16]> {
    let digits = text.as_bytes();
    if digits.len() != 32 {
        return None;
    }
    let nibble = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    let mut bytes = [0u8; 16];
    for (byte, pair) in bytes.iter_mut().zip(digits.chunks_exact(2)) {
        *byte = (nibble(pair[0])? << 4) | nibble(pair[1])?;
    }
    Some(bytes)
}

fn to_hex(bytes: &[u8; 16]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::with_capacity(32), |mut text, b| {
        let _ = write!(text, "{b:02x}");
        text
    })
}

/// What a blob's name follows from, beyond the title pipeline's key.
#[derive(Clone)]
struct Parts {
    /// The blobs' folder (adapter, driver and PIX mode, or vkd3d-proton's host).
    dir: Vec<u8>,
    /// The executable's hash: the translator, the host's description of a
    /// pipeline and every other compiled part.
    exe: [u8; 32],
    /// The translation's settings ([`translation_settings`]); its sources
    /// are in [`Parts::exe`].
    translation: [u8; 32],
    /// The screen effects the translations leave out
    /// (`crate::screen_effects::left_out`): a program they change is
    /// translated otherwise, so its pipelines have other names. By their
    /// value, whether the environment or the settings file asked for them
    /// ([`BY_VALUE`]; JLVI, jalon 212).
    effects: Strips,
    diagnostics: bool,
    /// The shader replacements (`crate::shader_replace::identity`).
    replacements: [u8; 32],
    /// What the static samplers' places in a name are this run
    /// (`super::samplers::identity`): the list's, none, or this run's own.
    samplers: &'static [u8],
    /// The loaded D3D12 runtime's modules: path and bytes.
    modules: [Vec<u8>; 2],
    /// The `LARP_` and `VKD3D_` variables that may change a description.
    env: Vec<(Vec<u8>, Vec<u8>)>,
}

impl Parts {
    fn identity(&self) -> [u8; IDENTITY] {
        let mut hash = blake3::Hasher::new();
        let mut part = |bytes: &[u8]| {
            hash.update(&(bytes.len() as u64).to_le_bytes());
            hash.update(bytes);
        };
        part(VERSION);
        part(&self.dir);
        part(&self.exe);
        part(&self.translation);
        let Strips { vignette, gradient, dof, heat_haze } = self.effects;
        part(&[dof, vignette, gradient, heat_haze].map(u8::from));
        part(&[u8::from(self.diagnostics)]);
        part(&self.replacements);
        part(self.samplers);
        for module in &self.modules {
            part(module);
        }
        part(&(self.env.len() as u64).to_le_bytes());
        for (key, value) in &self.env {
            part(key);
            part(value);
        }
        *hash.finalize().as_bytes()
    }
}

/// This run's identity, `None` (no manifest) if the executable cannot be read.
fn identity_now(dir: &Path) -> Option<[u8; IDENTITY]> {
    let exe = match exe_hash() {
        Ok(exe) => exe,
        Err(e) => {
            tracing::warn!(error = %e, "pipeline warm manifest: off, the executable cannot be read");
            return None;
        }
    };
    // Key the same active shadow variant as the pipeline workers. Without a
    // selected adapter there is no reliable replacement identity to reuse.
    crate::host::host()?;
    let parts = Parts {
        dir: dir.as_os_str().as_encoded_bytes().to_vec(),
        exe,
        translation: translation_settings(),
        // Asked when the settings were loaded, before the title made its
        // first pipeline, which loads this manifest.
        effects: crate::screen_effects::left_out(),
        diagnostics: cfg!(feature = "diagnostics"),
        replacements: crate::shader_replace::identity(),
        // After the host is made: its device primes the samplers.
        samplers: super::samplers::identity(),
        modules: [module("d3d12.dll"), module("D3D12Core.dll")],
        env: blob_env(std::env::vars_os()),
    };
    Some(parts.identity())
}

/// The identity of a manifest that differs from this run's in nothing but
/// the run's settings: [`Parts`] with this run's settings in it and the rest
/// left empty, so that nothing of the host is made for it. For
/// `larp_hle::settings`' test of its settings file (JLVI, jalon 212).
pub(crate) fn settings_identity() -> [u8; IDENTITY] {
    Parts {
        dir: Vec::new(),
        exe: [0; 32],
        translation: [0; 32],
        effects: crate::screen_effects::left_out(),
        diagnostics: false,
        replacements: [0; 32],
        samplers: b"",
        modules: [Vec::new(), Vec::new()],
        env: blob_env(std::env::vars_os()),
    }
    .identity()
}

/// The settings a translation runs with, matching `crate::shader_cache::build`.
fn translation_settings() -> [u8; 32] {
    translation_settings_for(larp_shader::emit::host_float_bits())
}

fn translation_settings_for(float_bits: u32) -> [u8; 32] {
    let mut hash = blake3::Hasher::new();
    hash.update(&larp_shader::emit::loop_limit().to_le_bytes());
    crate::descriptor::host::probe_view_limit();
    hash.update(&larp_shader::emit::view_heap_limit().to_le_bytes());
    hash.update(&larp_shader::emit::view_title_limit().to_le_bytes());
    hash.update(&[u8::from(larp_shader::emit::host_uses_wave32())]);
    hash.update(&larp_shader::emit::host_max_wave().to_le_bytes());
    hash.update(&float_bits.to_le_bytes());
    crate::shader_cache::hash_amd_settings(&mut hash);
    hash.update(&[u8::from(larp_shader::emit::host_nvidia())]);
    hash.update(&larp_shader::emit::shader_opt().to_le_bytes());
    hash.update(&(larp_shader::SWITCHES.len() as u64).to_le_bytes());
    for name in larp_shader::SWITCHES {
        hash.update(&(name.len() as u64).to_le_bytes());
        hash.update(name.as_bytes());
        match std::env::var_os(name) {
            Some(value) => {
                let value = value.as_encoded_bytes();
                hash.update(&[1]);
                hash.update(&(value.len() as u64).to_le_bytes());
                hash.update(value);
            }
            None => {
                hash.update(&[0]);
            }
        }
    }
    *hash.finalize().as_bytes()
}

fn exe_hash() -> io::Result<[u8; 32]> {
    let file = File::open(std::env::current_exe()?)?;
    let mut hash = blake3::Hasher::new();
    hash.update_reader(file)?;
    Ok(*hash.finalize().as_bytes())
}

/// The loaded module `name`: its path and the bytes of its file, or that it
/// is not loaded.
fn module(name: &str) -> Vec<u8> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetModuleHandleW};
    const ROOM: usize = 32_768;
    let mut out = name.as_bytes().to_vec();
    let wide: Vec<u16> = name.encode_utf16().chain(Some(0)).collect();
    // SAFETY: a terminated name; no reference is taken.
    let handle = unsafe { GetModuleHandleW(wide.as_ptr()) };
    if handle.is_null() {
        out.extend_from_slice(b": not loaded");
        return out;
    }
    let mut path = vec![0u16; ROOM];
    // SAFETY: a module's handle and a buffer of the length given.
    let length = unsafe { GetModuleFileNameW(handle, path.as_mut_ptr(), ROOM as u32) } as usize;
    let Some(path) = path.get(..length).filter(|p| !p.is_empty() && p.len() < ROOM) else {
        out.extend_from_slice(b": no path");
        return out;
    };
    let path = PathBuf::from(OsString::from_wide(path));
    out.extend_from_slice(b": ");
    out.extend_from_slice(path.as_os_str().as_encoded_bytes());
    match module_bytes(&path) {
        Ok(identity) => {
            out.push(1);
            out.extend_from_slice(&identity);
        }
        Err(e) => {
            out.push(0);
            out.extend_from_slice(format!(" unreadable {:?}", e.kind()).as_bytes());
        }
    }
    out
}

/// The bytes of the file at `path`, hashed: a replaced module changes this
/// even when its size and modification time are put back.
fn module_bytes(path: &Path) -> std::io::Result<[u8; 32]> {
    let mut file = File::open(path)?;
    let mut hash = blake3::Hasher::new();
    hash.update_reader(&mut file)?;
    Ok(*hash.finalize().as_bytes())
}

/// Whether the variable `key` may change what a pipeline is described as, and
/// is in the identity by its text (not [`BY_VALUE`]).
fn affects_blobs(key: &OsStr) -> bool {
    let key = key.to_string_lossy().to_ascii_uppercase();
    (key.starts_with("LARP_") || key.starts_with("VKD3D_"))
        // translation_settings_for already hashes the selected pass mask.
        // For example, RX 9070 auto and an explicit "on" emit the same DXIL.
        && key != "LARP_AMD_FAST_FP"
        && !RUNTIME_ONLY.contains(&key.as_str())
        && !RUNTIME_ONLY_PREFIXES.iter().any(|prefix| key.starts_with(prefix))
        && !BY_VALUE.contains(&key.as_str())
}

/// Those of `vars` that [`affects_blobs`], sorted by name and value.
fn blob_env(vars: impl Iterator<Item = (OsString, OsString)>) -> Vec<(Vec<u8>, Vec<u8>)> {
    let mut env: Vec<_> = vars
        .filter(|(key, _)| affects_blobs(key))
        .map(|(key, value)| (key.as_encoded_bytes().to_vec(), value.as_encoded_bytes().to_vec()))
        .collect();
    env.sort();
    env
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode(identity: &[u8; IDENTITY], entries: Vec<([u8; 16], [u8; 16])>) -> Vec<u8> {
        let mut bytes = snapshot(identity, entries.into_iter());
        finish_snapshot(&mut bytes);
        bytes
    }

    #[test]
    fn checkpoint_sorts_by_the_full_key_and_preserves_key_name_pairs() {
        let identity = [7; IDENTITY];
        let entries = (0..513u32).rev().map(|n| {
            let key = u128::from(n);
            (key.to_be_bytes(), (!key).to_be_bytes())
        });
        let mut bytes = snapshot(&identity, entries);
        finish_snapshot(&mut bytes);
        let decoded = decode(&bytes, &identity).unwrap();
        assert_eq!(decoded.len(), 513);
        for key in 0..513u128 {
            assert_eq!(decoded[&key.to_be_bytes()], (!key).to_be_bytes());
        }
    }

    fn parts() -> Parts {
        Parts {
            dir: b"F:/cache/pipelines/blobs".to_vec(),
            exe: [1; 32],
            translation: [2; 32],
            effects: Strips::default(),
            diagnostics: false,
            replacements: [3; 32],
            samplers: b"title places",
            modules: [b"d3d12.dll: C:/w/d3d12.dll".to_vec(), b"D3D12Core.dll: not loaded".to_vec()],
            env: vec![(b"LARP_X".to_vec(), b"1".to_vec())],
        }
    }

    #[test]
    fn a_host_float_mode_changes_the_translation_identity() {
        assert_ne!(translation_settings_for(0), translation_settings_for(1));
        assert_ne!(translation_settings_for(1), translation_settings_for(0b111));
        assert_eq!(translation_settings_for(0b101), translation_settings_for(0b101));
    }

    #[test]
    fn every_part_changes_the_identity() {
        type Flip = fn(&mut Parts);
        let flips: [(&str, Flip); 16] = [
            ("dir", |p| p.dir.push(b'2')),
            ("exe", |p| p.exe[31] ^= 1),
            ("translation settings", |p| p.translation[0] ^= 1),
            ("depth of field left out", |p| p.effects.dof = true),
            ("vignette left out", |p| p.effects.vignette = true),
            ("dark edges left out", |p| p.effects.gradient = true),
            ("heat haze left out", |p| p.effects.heat_haze = true),
            ("diagnostics", |p| p.diagnostics = true),
            ("replacements", |p| p.replacements[5] ^= 1),
            ("samplers refused", |p| p.samplers = b"this run's places"),
            ("samplers unordered", |p| p.samplers = b"unordered"),
            ("d3d12", |p| p.modules[0].push(b'!')),
            ("d3d12core", |p| p.modules[1] = b"D3D12Core.dll: C:/w/D3D12Core.dll".to_vec()),
            ("env value", |p| p.env[0].1 = b"2".to_vec()),
            ("env added", |p| p.env.push((b"VKD3D_CONFIG".to_vec(), b"fault".to_vec()))),
            ("env split", |p| p.env[0] = (b"LARP_X1".to_vec(), Vec::new())),
        ];
        let base = parts().identity();
        assert_eq!(base, parts().identity(), "deterministic");
        let mut seen = std::collections::HashSet::from([base]);
        for (name, flip) in flips {
            let mut p = parts();
            flip(&mut p);
            assert!(seen.insert(p.identity()), "{name} did not change the identity");
        }
    }

    #[test]
    fn the_environment_leaves_out_runtime_knobs() {
        let vars = [
            "LARP_UPLOAD_ARENA_SHARED", "LARP_UPLOAD_ARENA_AHEAD", "LARP_HEAP_GROW_ONE", "LARP_UPLOAD_HEAP_RETAIN",
            "LARP_ASYNC_RESIDENT", "LARP_MIPS_READ_POOL", "LARP_TEXTURE_ALLOC_INFO_CACHE", "LARP_TEXHEAP_FAST_SEARCH",
            "LARP_CARD_HEAP_MB", "LARP_TEX_BLOCK_MB", "LARP_COMPACT_TIMING", "LARP_COMPACT_TEXTURES",
            "LARP_PRELOAD", "LARP_PRELOAD_FLUSH_S", "LARP_KEEP_GRAPHICS_PIPELINES", "LARP_KEEP_DRAWN_PIPELINES",
            "LARP_KEEP_WORLD_LOAD", "LARP_QUAD_PREWARM", "LARP_QUAD_VARIANT_WAIT", "LARP_PIPELINE_BLOBS_MEMORY_MB",
            "LARP_PIPELINE_WAIT_MS", "LARP_PIPELINE_HOLD_PRIORITY", "LARP_WORKER_STACK_MB", "LARP_LOG",
            "LARP_LOG_FILE", "LARP_CARD_TIMES", "LARP_WARM_MANIFEST", "LARP_HIDE_PIPELINE_BANNER",
            "LARP_GAME_LANGUAGE", "LARP_WEATHER_FIX", "LARP_RAIN_FIX", "LARP_VSYNC", "LARP_NO_TEARING", "larp_log", "PATH", "LARPX",
            "LARP_SHADER_REPLACE", "VKD3D_CONFIG", "LARP_PRELOADX", "Larp_Pipeline_Blobs", "LARP_SHADER_SAVE",
        ];
        let env = blob_env(vars.iter().rev().map(|k| (OsString::from(k), OsString::from("v"))));
        let names: Vec<&[u8]> = env.iter().map(|(k, _)| k.as_slice()).collect();
        assert_eq!(names, [&b"LARP_PRELOADX"[..], b"LARP_SHADER_REPLACE", b"Larp_Pipeline_Blobs", b"VKD3D_CONFIG"]);
    }

    #[test]
    fn thread_placement_switches_keep_the_identity() {
        // A run with `LARP_CORES_BG=0` beside one without reads the same
        // manifest (MiniXS #608, from larpcity/larp #5011).
        // (`LARP_BG_ECORES`: vodka 0.6.0's name for `LARP_CORES_BG`.)
        for knob in ["LARP_CORES", "LARP_CORES_BG", "LARP_BG_ECORES"] {
            assert!(!affects_blobs(OsStr::new(knob)), "{knob}");
        }
    }

    #[test]
    fn frame_pacer_switches_keep_the_identity() {
        // An A/B of the pacer's switches reads the same manifest (`crate::pacing`).
        for knob in ["LARP_PACER_HIRES", "LARP_PACER_SMOOTH", "LARP_PACER_PRIORITY"] {
            assert!(!affects_blobs(OsStr::new(knob)), "{knob}");
        }
    }

    /// (JLVI, the log on a thread of its own, after larp-amd #1020.) An A/B
    /// of `LARP_LOG_ASYNC` reads the same manifest: it only changes which
    /// thread writes the log's lines (`larp_core::logging`).
    #[test]
    fn log_async_switch_keeps_the_identity() {
        assert!(RUNTIME_ONLY.contains(&"LARP_LOG_ASYNC"), "listed by name, not only through its prefix");
        assert!(!affects_blobs(OsStr::new("LARP_LOG_ASYNC")));
    }

    /// (JLVI, ports of 12/12.) The copies of title memory (`safecopy`) and
    /// the textures' placement (`texheap`): an A/B of either reads the same
    /// manifest; no description follows from them.
    #[test]
    fn copy_and_placement_switches_keep_the_identity() {
        for knob in ["LARP_SAFECOPY_SMALL", "LARP_TIGHT_ALIGNMENT"] {
            assert!(!affects_blobs(OsStr::new(knob)), "{knob}");
        }
    }

    /// (JLVI, MiniXS v2.2.0-rc.2 PR #637.) The automatic stream target's fit
    /// (`pager`) moves the title's streaming category budgets at the pager's
    /// init, never a description: an A/B of it reads the same manifest.
    #[test]
    fn the_auto_stream_fit_switch_keeps_the_identity() {
        assert!(!affects_blobs(OsStr::new("LARP_AUTO_STREAM_FIT")));
    }

    /// (JLVI, larp-amd PR #855.) Which BCPack decoder unpacks the title's
    /// textures: the same bytes either way, and no pipeline follows from
    /// it; an A/B reads the same manifest.
    #[test]
    fn the_bcpack_decoder_switch_keeps_the_identity() {
        assert!(!affects_blobs(OsStr::new("LARP_FAST_BCPACK")));
    }

    /// (JLVI, MiniXS v2.1.2 game features.) The keyboard layout, the scope
    /// zoom, the field of view and its hook, Reflex's sleep, the pad's hidden
    /// cursor, F12 screenshots and the launcher sync change the input, the
    /// camera's viewport, a sleep, the cursor or files of the layer's: an
    /// A/B of any reads the same manifest.
    #[test]
    fn minixs_game_features_keep_the_identity() {
        for knob in [
            "LARP_KEYBOARD_LAYOUT",
            "LARP_SCROLL_SCOPE_ZOOM",
            "LARP_FOV",
            "LARP_FOV_THIRD_ON_FOOT",
            "LARP_FOV_THIRD_VEHICLE",
            "LARP_FOV_FIRST_ON_FOOT",
            "LARP_FOV_FIRST_VEHICLE",
            "LARP_REFLEX_SLEEP",
            "LARP_GAMEPAD_HIDE_CURSOR",
            "LARP_SCREENSHOT_DIR",
            "LARP_LAUNCHER_SYNC",
            "LARP_F10_SYNC_PATH",
        ] {
            assert!(!affects_blobs(OsStr::new(knob)), "{knob}");
        }
    }

    /// (JLVI diag-dred.) The card-loss diagnostic reads the same manifest
    /// as a run without it, at any level.
    #[test]
    fn rtdiag_switch_keeps_the_warm_manifest() {
        assert!(RUNTIME_ONLY.contains(&"LARP_RT_DIAG"));
        assert!(!affects_blobs(OsStr::new("LARP_RT_DIAG")));
        let with = |value: Option<&str>| {
            let mut p = parts();
            let vars = [("LARP_SHADER_REPLACE", "1")].into_iter().chain(value.map(|v| ("LARP_RT_DIAG", v)));
            p.env = blob_env(vars.map(|(k, v)| (OsString::from(k), OsString::from(v))));
            p.identity()
        };
        assert_eq!(with(Some("1")), with(None));
        assert_eq!(with(Some("2")), with(None));
    }

    /// (JLVI defer-unmap.) The deferred unmapping of ray tracing's chunks reads the same
    /// manifest as a run without it, whatever its value.
    #[test]
    fn rt_defer_unmap_switch_keeps_the_warm_manifest() {
        for knob in [
            "LARP_RT_DEFER_UNMAP",
            "LARP_RT_WHOLE",
            "LARP_SAFE_VIEWS",
            "LARP_TILES_MOVE_GUARD",
            "LARP_RETIRE_RELEASED_VIEWS",
            "LARP_MIPS_UPLOAD_STREAM",
            "LARP_RESIDENCY_PRIORITY",
            "LARP_RESIDENCY_ALIAS_POOL",
        ] {
            assert!(RUNTIME_ONLY.contains(&knob), "{knob}");
            assert!(!affects_blobs(OsStr::new(knob)), "{knob}");
        }
    }

    /// (JLVI 0.5.2, A7.) The switches of the hunt for the card's losses, each listed by name:
    /// a run with any of them, at any value, alone or all together, reads the same manifest as
    /// a run without.
    #[test]
    fn card_loss_hunt_switches_keep_the_warm_manifest() {
        let switches = [
            ("LARP_D3D12_DRED", ["1", "hw"]),
            ("LARP_RT_WHOLE", ["1", "0"]),
            ("LARP_RT_DEFER_UNMAP", ["jamais", "1"]),
            ("LARP_DROP_UNBUILT_RT", ["1", "0"]),
            ("LARP_RT_DIAG", ["1", "2"]),
            // (Jalon 232.) The views' age, held or counted.
            ("LARP_VIEW_AGE", ["1", "0"]),
        ];
        let with = |extra: &[(&str, &str)]| {
            let mut p = parts();
            let vars = [("LARP_SHADER_REPLACE", "1")].into_iter().chain(extra.iter().copied());
            p.env = blob_env(vars.map(|(k, v)| (OsString::from(k), OsString::from(v))));
            p.identity()
        };
        let base = with(&[]);
        let bytes = encode(&base, vec![(name(1), name(2))]);
        for (key, values) in switches {
            assert!(RUNTIME_ONLY.contains(&key), "{key} is not listed as runtime-only");
            assert!(!affects_blobs(OsStr::new(key)), "{key}");
            for value in values {
                assert_eq!(with(&[(key, value)]), base, "{key}={value} changed the identity");
            }
        }
        let all: Vec<(&str, &str)> = switches.iter().map(|&(k, v)| (k, v[0])).collect();
        let identity = with(&all);
        assert_eq!(identity, base, "the switches together changed the identity");
        let entries = decode(&bytes, &identity).expect("the switches together invalidated the manifest");
        assert_eq!(entries.get(&name(1)), Some(&name(2)));
    }

    /// (JLVI 0.5.3, processor lot A.) Its switches, groups and items, each listed by name: a run
    /// with any of them, at any value, alone or all together, reads the same manifest as a run
    /// without.
    #[test]
    fn cpu_lot_a_switches_keep_the_warm_manifest() {
        let switches = [
            ("LARP_CPU_A_LAYER", ["1", "0"]),
            ("LARP_LIST7_BORROW", ["1", "0"]),
            ("LARP_BLOB_BORROW", ["1", "0"]),
            ("LARP_PASS_NO_ECHO", ["1", "0"]),
            ("LARP_LATE_MOST", ["512", "1"]),
            ("LARP_CPU_A_THREADS", ["1", "0"]),
            ("LARP_RECORD_PRIORITY", ["1", "all"]),
            ("LARP_JOIN_WAKE", ["1", "report"]),
            ("LARP_JOIN_WAKE_MS", ["12", "30"]),
        ];
        let with = |extra: &[(&str, &str)]| {
            let mut p = parts();
            let vars = [("LARP_SHADER_REPLACE", "1")].into_iter().chain(extra.iter().copied());
            p.env = blob_env(vars.map(|(k, v)| (OsString::from(k), OsString::from(v))));
            p.identity()
        };
        let base = with(&[]);
        let bytes = encode(&base, vec![(name(1), name(2))]);
        for (key, values) in switches {
            assert!(RUNTIME_ONLY.contains(&key), "{key} is not listed as runtime-only");
            assert!(!affects_blobs(OsStr::new(key)), "{key}");
            for value in values {
                assert_eq!(with(&[(key, value)]), base, "{key}={value} changed the identity");
            }
        }
        let all: Vec<(&str, &str)> = switches.iter().map(|&(k, v)| (k, v[0])).collect();
        let identity = with(&all);
        assert_eq!(identity, base, "the switches together changed the identity");
        let entries = decode(&bytes, &identity).expect("the switches together invalidated the manifest");
        assert_eq!(entries.get(&name(1)), Some(&name(2)));
    }

    /// (JLVI 0.5.) One list, each name once: the branches merged into it
    /// (vodka 0.6.1 to 0.6.3, MiniXS's features and #626, larpcity's ports,
    /// the log's thread) each added names, some the same.
    #[test]
    fn runtime_only_names_each_knob_once() {
        let mut seen = std::collections::HashSet::new();
        for knob in RUNTIME_ONLY {
            assert!(seen.insert(*knob), "{knob} is listed twice");
            assert!(knob.starts_with("LARP_"), "{knob}");
            assert_eq!(*knob, knob.to_ascii_uppercase(), "{knob} is matched upper case");
        }
    }

    /// (JLVI 0.5.3, lot B.) The CPU ports' switches (`crate::perf_ports`), each listed by
    /// name: a run with any of them on or off, alone or all together, reads the same manifest
    /// as a run without.
    #[test]
    fn cpu_lot_b_switches_keep_the_warm_manifest() {
        let with = |extra: &[(&str, &str)]| {
            let mut p = parts();
            let vars = [("LARP_SHADER_REPLACE", "1")].into_iter().chain(extra.iter().copied());
            p.env = blob_env(vars.map(|(k, v)| (OsString::from(k), OsString::from(v))));
            p.identity()
        };
        let base = with(&[]);
        let bytes = encode(&base, vec![(name(1), name(2))]);
        for &key in crate::perf_ports::SWITCHES {
            assert!(RUNTIME_ONLY.contains(&key), "{key} is not listed as runtime-only");
            assert!(!affects_blobs(OsStr::new(key)), "{key}");
            for value in ["1", "0"] {
                assert_eq!(with(&[(key, value)]), base, "{key}={value} changed the identity");
            }
        }
        let all: Vec<(&str, &str)> = crate::perf_ports::SWITCHES.iter().map(|&k| (k, "1")).collect();
        let identity = with(&all);
        assert_eq!(identity, base, "the switches together changed the identity");
        let entries = decode(&bytes, &identity).expect("the switches together invalidated the manifest");
        assert_eq!(entries.get(&name(1)), Some(&name(2)));
    }

    /// (JLVI, port-larpcity-1213.) The switches of larpcity's main of 11 to
    /// 13/12 (`crate::perf_flags::LARPCITY_1213`), each listed by name: a run
    /// with any of them on or off, alone or all together, reads the same
    /// manifest as a run without.
    #[test]
    fn larpcity_1213_switches_keep_the_warm_manifest() {
        let with = |extra: &[(&str, &str)]| {
            let mut p = parts();
            let vars = [("LARP_SHADER_REPLACE", "1")].into_iter().chain(extra.iter().copied());
            p.env = blob_env(vars.map(|(k, v)| (OsString::from(k), OsString::from(v))));
            p.identity()
        };
        let base = with(&[]);
        let bytes = encode(&base, vec![(name(1), name(2))]);
        for &key in crate::perf_flags::LARPCITY_1213 {
            assert!(RUNTIME_ONLY.contains(&key), "{key} is not listed as runtime-only");
            assert!(!affects_blobs(OsStr::new(key)), "{key}");
            for value in ["1", "0"] {
                assert_eq!(with(&[(key, value)]), base, "{key}={value} changed the identity");
            }
        }
        let all: Vec<(&str, &str)> = crate::perf_flags::LARPCITY_1213.iter().map(|&k| (k, "1")).collect();
        let identity = with(&all);
        assert_eq!(identity, base, "the switches together changed the identity");
        let entries = decode(&bytes, &identity).expect("the switches together invalidated the manifest");
        assert_eq!(entries.get(&name(1)), Some(&name(2)));
    }

    /// (JLVI 0.6.3) The variables of vodka-rdna v1.4.1-pre.1/pre.2's ports, each
    /// listed by name: a run with any of them set, alone or all together, reads
    /// the same manifest as a run without (the diagnostic mode's, the script
    /// hooks' list and the upscalers' choices among them).
    const VODKA_RDNA_063: &[(&str, &str)] = &[
        ("LARP_XESS_EXTRAS", "1"),
        ("LARP_DIAGNOSTIC", "1"),
        ("LARP_CRASH_LOG", "D:/JLVI/data/7952987A/crashes.log"),
        ("LARP_CRASH_DUMP_DIR", "D:/JLVI/logs"),
        ("LARP_SCRIPT_HOOKS", r"D:\JLVI\hooks\a\ScriptHookVI.dll;D:\JLVI\hooks\b\menu.asi"),
        ("LARP_FSR_VERSION", "3.1"),
        ("LARP_KEEP_SRV_LAYOUT", "1"),
    ];

    #[test]
    fn vodka_rdna_063_variables_keep_the_warm_manifest() {
        let with = |extra: &[(&str, &str)]| {
            let mut p = parts();
            let vars = [("LARP_SHADER_REPLACE", "1")].into_iter().chain(extra.iter().copied());
            p.env = blob_env(vars.map(|(k, v)| (OsString::from(k), OsString::from(v))));
            p.identity()
        };
        let base = with(&[]);
        let bytes = encode(&base, vec![(name(1), name(2))]);
        for &(key, value) in VODKA_RDNA_063 {
            assert!(RUNTIME_ONLY.contains(&key), "{key} is not listed as runtime-only");
            assert!(!affects_blobs(OsStr::new(key)), "{key}");
            for value in [value, "0", ""] {
                assert_eq!(with(&[(key, value)]), base, "{key}={value} changed the identity");
            }
        }
        let identity = with(VODKA_RDNA_063);
        assert_eq!(identity, base, "the variables together changed the identity");
        let entries = decode(&bytes, &identity).expect("the variables together invalidated the manifest");
        assert_eq!(entries.get(&name(1)), Some(&name(2)));
    }

    /// (JLVI 0.5, larpcity ports of 12/12.) Hot guarded blocks, the cuts of
    /// a submission, the loader's memory queries and the size check of a
    /// table's list: an A/B of any reads the same manifest.
    #[test]
    fn larpcity_switches_of_12_12_keep_the_identity() {
        for knob in ["LARP_GUARD_HOT", "LARP_SENDPREP_STRICT", "LARP_RESIDENT_QUERY", "LARP_TABLE_SIZE_CHECK"] {
            assert!(!affects_blobs(OsStr::new(knob)), "{knob}");
        }
    }

    /// (JLVI, 12/12.) The switches of vodka's open pull requests ported off
    /// by default: an A/B of any, alone or all together, reads the same
    /// manifest.
    #[test]
    fn vodka_open_pull_request_switches_keep_the_warm_manifest() {
        let switches = ["LARP_RELAY_REUSE", "LARP_DRAIN_ASIDE", "LARP_BLEND_TEXT_REUSE", "LARP_REPLAY_SHARED_STATES",
            "LARP_REPLAY_SHADERS_ONCE"];
        let with = |extra: &[&str]| {
            let mut p = parts();
            let vars = [("LARP_SHADER_REPLACE", "1")].into_iter().chain(extra.iter().map(|&k| (k, "1")));
            p.env = blob_env(vars.map(|(k, v)| (OsString::from(k), OsString::from(v))));
            p.identity()
        };
        let base = with(&[]);
        let bytes = encode(&base, vec![(name(1), name(2))]);
        for key in switches {
            assert!(RUNTIME_ONLY.contains(&key), "{key} is not listed as runtime-only");
            assert!(!affects_blobs(OsStr::new(key)), "{key}");
            assert_eq!(with(&[key]), base, "{key}=1 changed the identity");
        }
        let all = with(&switches);
        assert_eq!(all, base);
        let entries = decode(&bytes, &all).expect("the switches together invalidated the manifest");
        assert_eq!(entries.get(&name(1)), Some(&name(2)));
    }

    /// (JLVI, port-minixs-amd-1213.) The branch's switches, each listed by name: an A/B of
    /// any, on or off, alone or all together, reads the same manifest as a run without.
    #[test]
    fn minixs_amd_1213_switches_keep_the_warm_manifest() {
        let switches = ["LARP_PIPELINE_HOLD_STUCK", "LARP_MEMORY_CHECK"];
        let with = |extra: &[(&str, &str)]| {
            let mut p = parts();
            let vars = [("LARP_SHADER_REPLACE", "1")].into_iter().chain(extra.iter().copied());
            p.env = blob_env(vars.map(|(k, v)| (OsString::from(k), OsString::from(v))));
            p.identity()
        };
        let base = with(&[]);
        let bytes = encode(&base, vec![(name(1), name(2))]);
        for key in switches {
            assert!(RUNTIME_ONLY.contains(&key), "{key} is not listed as runtime-only");
            assert!(!affects_blobs(OsStr::new(key)), "{key}");
            for value in ["1", "0"] {
                assert_eq!(with(&[(key, value)]), base, "{key}={value} changed the identity");
            }
        }
        let all: Vec<(&str, &str)> = switches.iter().map(|&k| (k, "1")).collect();
        let identity = with(&all);
        assert_eq!(identity, base, "the switches together changed the identity");
        let entries = decode(&bytes, &identity).expect("the switches together invalidated the manifest");
        assert_eq!(entries.get(&name(1)), Some(&name(2)));
    }

    /// (JLVI 0.5.3, jalon 234.) The stability ports' switches, each listed by
    /// name: an A/B of any, alone or all together, reads the same manifest as a
    /// run without.
    #[test]
    fn stability_switches_of_0_5_3_keep_the_warm_manifest() {
        let switches = ["LARP_KEEP_SAMPLER_FALLBACKS", "LARP_WARM_MANIFEST_SCOPED"];
        let with = |extra: &[&str]| {
            let mut p = parts();
            let vars = [("LARP_SHADER_REPLACE", "1")].into_iter().chain(extra.iter().map(|&k| (k, "1")));
            p.env = blob_env(vars.map(|(k, v)| (OsString::from(k), OsString::from(v))));
            p.identity()
        };
        let base = with(&[]);
        let bytes = encode(&base, vec![(name(1), name(2))]);
        for key in switches {
            assert!(RUNTIME_ONLY.contains(&key), "{key} is not listed as runtime-only");
            assert!(!affects_blobs(OsStr::new(key)), "{key}");
            assert_eq!(with(&[key]), base, "{key}=1 changed the identity");
        }
        let all = with(&switches);
        assert_eq!(all, base);
        let entries = decode(&bytes, &all).expect("the switches together invalidated the manifest");
        assert_eq!(entries.get(&name(1)), Some(&name(2)));
    }

    /// (JLVI, vodka's open PRs on the card's memory, 12/12.) An A/B of any of
    /// their switches reads the same manifest.
    #[test]
    fn vram_pr_switches_keep_the_identity() {
        for knob in [
            "LARP_RT_SLOTS_LET_GO",
            "LARP_ALIAS_RESET_PLACED",
            "LARP_PLACED_TEXTURES_LET_GO",
            "LARP_TEXHEAP_TIGHT",
            "LARP_FIXED_CHUNK_HEAPS",
            "LARP_COMPACT_THREAD",
            "LARP_UI_HALF",
            "LARP_GEOMETRY_CHUNK_HEAPS",
        ] {
            assert!(!affects_blobs(OsStr::new(knob)), "{knob}");
        }
    }

    #[test]
    fn runtime_changes_reuse_entries_but_description_inputs_do_not() {
        let base = parts();
        let bytes = encode(&base.identity(), vec![(name(1), name(2))]);
        let with = |key: &str| {
            let mut changed = base.clone();
            changed.env.extend(blob_env([(OsString::from(key), OsString::from("1"))].into_iter()));
            decode(&bytes, &changed.identity())
        };
        for key in [
            "LARP_NO_TEARING", "LARP_PERF_OVERLAY", "LARP_PANEL_SCALE", "LARP_OVERLAY_THEME", "LARP_DLSS_PRESET",
            "LARP_XESS_FG", "Larp_Input_Script", "LARP_PROMPTS", "LARP_MNK_BINDINGS", "LARP_DS_TRIGGERS",
            "LARP_DS_TRIGGER_STRENGTH", "LARP_DS_TRIGGER_RUMBLE", "LARP_DS_HAPTICS", "LARP_DS_LIGHTBAR",
            "LARP_DS_TOUCHPAD", "LARP_DS_SDL", "LARP_OWNED", "LARP_DSTORAGE_CACHE_GB", "LARP_DSTORAGE_PRIORITY",
            "LARP_SUBRENDER_WORKERS", "LARP_ADAPTIVE_MIP_LIMITS",
            "LARP_ASYNC_COMPUTE", "LARP_HOST_RAM_FLOOR_MB", "LARP_RECORD_PRIORITY", "LARP_TEXTURE_AT_CACHE",
            "LARP_TITLE_PRIORITY_MAX", "LARP_AUDIO_LOGICAL_CAP", "LARP_AUDIO_TIMING",
            "LARP_MIXER_CADENCE", "LARP_PIPELINE_RECOVERY", "LARP_RAIN_FIX",
            "LARP_PIPELINE_WORKERS", "LARP_IN_WORLD_PIPELINE_WORKERS", "LARP_PRELOAD_THREADS", "LARP_PRELOAD_CPU",
            "LARP_CONTROLS", "LARP_NV_COMPILER_PRIO", "LARP_LAZY_PIPELINES", "LARP_LAZY_DRAWN_REPLAY",
            "LARP_CUT_PSO_PRELOAD", "LARP_WARM_SIBLINGS",
            "LARP_DATA_DIR", "LARP_TILES_AFTER_COPIES", "LARP_COMPILER_GUARD", "LARP_AMD_FAST_FP",
            "LARP_SHADOW_SLABS", "LARP_COPY_SLAB", "LARP_DEFER_LISTS",
            "LARP_DLSS_BIAS_MASK", "LARP_ALIAS_SHARE", "LARP_ALIAS_OWN", "LARP_ALIAS_WHOLE", "LARP_ALIAS_SHARE_MIN",
            "LARP_THIN_THREADS", "LARP_THIN_EARLY_PRIORITY", "LARP_THIN_LARGEST_FIRST", "LARP_THIN_TRACE_MS",
            "LARP_DRIVER_CACHE_TRIM", "LARP_KEEP_MIN_FREE_MB", "LARP_INFLATE_CACHE_MB", "LARP_INFLATE_STATS", "LARP_ARENA_KEEP",
            "LARP_CAPTURE", "LARP_CAPTURE_FULLRES", "LARP_CAPTURE_WORLD", "LARP_CAPTURE_WORLD_EVERY",
            "LARP_CAPTURE_FRAMES",
            "LARP_REPLAY_CAPTURE", "LARP_REPLAY_AFTER", "LARP_REPLAY_LIVE", "LARP_REPLAY_UNPACED",
            "LARP_TABLE_REPLAY_CAPTURE", "LARP_TABLE_REPLAY_AFTER",
            "LARP_RR_FRESH_FRAMES", "LARP_PSO_BIND_TRACE_US", "LARP_PSO_PREBIND",
            // (JLVI 0.5.) vodka 0.6.2 kept `LARP_MFG_UNLOCKER` in the identity
            // (in the list below); MiniXS v2.2.0-rc.1 #626 followed it to
            // `streamline::load_mfg_unlocker` (a library loaded by its path
            // before the host device) and made it runtime-only.
            "LARP_MFG_UNLOCKER",
            "LARP_FRAME_RATE", "LARP_MEM_LOG", "LARP_LOG_FILE",
            "LARP_TRANSITION_RUNS", "LARP_COALESCE_LIST_BARRIERS",
            "LARP_DLSS_PATH", "LARP_FSR_PATH", "LARP_XESS_PATH",
            "LARP_STRIPED_SWEEP", "LARP_UPLOAD_TAILS",
            "LARP_DISABLE_ECOQOS", "LARP_PROMOTED_STAGE_CACHE",
            "LARP_TEXEVENT_THREADS", "LARP_XMA_SIMD",
            "LARP_SUBRENDER_LPT", "LARP_SUBRENDER_FAST_POP", "LARP_SUBRENDER_A2_FIRST",
            "LARP_SUBRENDER_BOOST_PRIORITY",
            "LARP_LPT_HOIST_DEP", "LARP_LPT_DYNAMIC_POP",
            "LARP_LIGHTING_SPLIT", "LARP_LIGHTING_SPLIT_3WAY", "LARP_LIGHTING_SPLIT_4WAY",
            "LARP_LIGHTING_3WAY_SYNC", "LARP_LIGHTING_BOOST", "LARP_LIGHTING_PROF",
            "LARP_P11_SPLIT", "LARP_RT_PHASE_BOOST",
        ] {
            let entries = with(key).unwrap_or_else(|| panic!("{key} invalidated the manifest"));
            assert_eq!(entries.get(&name(1)), Some(&name(2)));
        }
        for key in [
            "LARP_INPUT_SCRIPT_2", "LARP_DS_UNKNOWN", "LARP_MIP_BIAS", "LARP_SHADER_REPLACE", "LARP_DLSS_INT8",
            // (JLVI 0.6.1) vodka v0.7.1 keeps `LARP_MODS_DIR`, `LARP_NO_MODS` and `LARP_MNK` in
            // the identity here; JLVI followed them (jalon 208, mods and input) and lists them
            // above, as it does `LARP_MFG_UNLOCKER`.
            "LARP_CAPTURE_UNKNOWN", "LARP_CAPTURE_WORLD_UNKNOWN", "LARP_CAPTUREX",
            "LARP_REPLAY_UNKNOWN", "LARP_TABLE_REPLAY_UNKNOWN",
            "LARP_FSR_PATH_EXTRA",
            "LARP_MIXER_CADENCE_UNKNOWN", "LARP_PIPELINE_RECOVERY_UNKNOWN",
            "LARP_FRAME_RATE_UNKNOWN", "LARP_MEM_LOG_UNKNOWN",
            "LARP_RT", "LARP_AMD_GLASS_PREPASS", "VKD3D_CONFIG",
        ] {
            assert!(with(key).is_none(), "{key} must stay in the identity");
        }
    }

    /// (JLVI, natif-compteur.) The `native:` line's switch: an A/B with the
    /// line off reads the same manifest.
    #[test]
    fn native_stats_switch_keeps_the_identity() {
        assert!(!affects_blobs(OsStr::new("LARP_NATIVE_STATS")));
        assert!(RUNTIME_ONLY.contains(&"LARP_NATIVE_STATS"));
    }

    /// (JLVI, natif-*.) The switches of the native work change which title
    /// code runs natively and what the log says, never a translation: an
    /// A/B of any reads the same manifest. Each is listed by name.
    #[test]
    fn native_switches_keep_the_identity() {
        for knob in [
            "LARP_NATIVE_STATS",
            "LARP_PATCH_NATIVE",
            "LARP_NATIVE_EAGER",
            "LARP_NATIVE_FUNCS",
            "LARP_PATCH_AT_RUNTIME",
        ] {
            assert!(!affects_blobs(OsStr::new(knob)), "{knob}");
            assert!(RUNTIME_ONLY.contains(&knob), "{knob} is listed by name");
        }
    }

    /// The loop budget changes translations (`larp_shader::emit::loop_budget`), so a blob's
    /// name: it is no runtime knob, though it is keyed apart from `larp_shader::SWITCHES`.
    #[test]
    fn the_loop_budget_names_a_description_input() {
        let budget = larp_shader::emit::loop_budget::SWITCH;
        assert!(affects_blobs(OsStr::new(budget)), "{budget} is left out of the identity");
        assert!(!RUNTIME_ONLY.contains(&budget), "{budget} is listed as runtime-only");
    }

    #[test]
    fn runtime_knobs_never_name_a_description_input() {
        let inputs = larp_shader::SWITCHES.iter().copied().chain(["LARP_SHADER_REPLACE", "LARP_PIPELINE_BLOBS"]);
        for input in inputs {
            assert!(affects_blobs(OsStr::new(input)), "{input} is left out of the identity");
            assert!(!RUNTIME_ONLY.contains(&input), "{input} is listed as runtime-only");
        }
        for knob in RUNTIME_ONLY {
            assert!(!affects_blobs(OsStr::new(knob)), "{knob}");
        }
        for kept in KEPT {
            assert!(
                affects_blobs(OsStr::new(kept)),
                "{kept} is left out of the identity"
            );
        }
        // The screen effects are in by their value (`Parts::effects`), never
        // runtime-only (JLVI, jalon 212).
        for effect in BY_VALUE {
            assert!(!affects_blobs(OsStr::new(effect)), "{effect} is in the identity by its text");
            assert!(!RUNTIME_ONLY.contains(&effect), "{effect} is listed as runtime-only");
        }
    }

    /// Variables a description is made from, or not shown to reach none:
    /// never runtime-only (JLVI, jalon 208). The screen effects' are in by
    /// their value ([`BY_VALUE`], jalon 212).
    const KEPT: [&str; 16] = [
        // Translation as on another host (`apps/larp` `translate`, `emit`).
        "LARP_VIEW_LIMIT",
        "LARP_HOST_FLOAT",
        "LARP_HOST_NVIDIA",
        "LARP_HOST_MAX_WAVE",
        "LARP_WARP",
        "LARP_D3D12_DEBUG",
        // The samplers the title makes.
        "LARP_MIP_BIAS",
        // The float mode of title threads, which may translate.
        "LARP_DENORMALS",
        // The title (not traced through). (The data folder is runtime-only
        // since the fusion of vodka 0.7.0: the screen effects of its
        // `settings.ini` are in by their value.)
        "LARP_GAME_DIR",
        // Output size, upscaling, ray reconstruction and HDR: not traced.
        "LARP_RESOLUTION",
        "LARP_ULTRAWIDE",
        "LARP_UPSCALER",
        "LARP_UPSCALER_SCALE",
        "LARP_RR",
        "LARP_HDR",
        "LARP_RT",
    ];

    /// A settings A/B flips the threads' placement and priorities, the
    /// title's patches, the mods, the input, the presentation or the
    /// workers: each such flip keeps the warm manifest, alone or all
    /// together (JLVI, jalon 208). A description input still changes the
    /// identity, and the manifest is not read.
    #[test]
    fn runtime_settings_keep_the_warm_manifest() {
        // The run's variables, and the screen effects the settings asked for
        // (`crate::screen_effects`: the variable's value, else the file's).
        let with_effects = |extra: &[(&str, &str)], effects: Strips| {
            let mut p = parts();
            let vars = [("LARP_SHADER_REPLACE", "1")].iter().chain(extra);
            p.env = blob_env(vars.map(|&(k, v)| (OsString::from(k), OsString::from(v))));
            p.effects = effects;
            p.identity()
        };
        let with = |extra: &[(&str, &str)]| with_effects(extra, Strips::default());
        let base = with(&[]);
        let bytes = encode(&base, vec![(name(1), name(2))]);
        let runtime = [
            ("LARP_PRIORITY_BOOST", "keep"),
            ("LARP_RELAY_PRIORITY", "normal"),
            ("LARP_PATCH_INSERTQ", "0"),
            ("LARP_PATCH_WAITS", "0"),
            ("LARP_CORES", "free"),
            ("LARP_NO_MODS", "1"),
            ("LARP_MODS", "1"),
            ("LARP_SUBRENDER_WORKERS", "6"),
            ("LARP_CARD_WAIT", "report"),
            ("LARP_PROMPTS", "keys"),
            ("LARP_CONTROLS_INI", "C:/runs/a/controls.ini"),
            ("LARP_DISPLAY_MODE", "windowed"),
            ("LARP_FRAME_GENERATION", "2x"),
            ("LARP_PIPELINE_WORKERS", "4"),
            ("LARP_AUTO_STREAM_FIT", "0"),
            // (vodka 0.7.0, at the fusion.) Another launcher profile's folder.
            ("LARP_DATA_DIR", "C:/runs/b/data"),
        ];
        for &(key, value) in &runtime {
            let identity = with(&[(key, value)]);
            assert_eq!(identity, base, "{key}={value} changed the identity");
            let entries = decode(&bytes, &identity)
                .unwrap_or_else(|| panic!("{key}={value} invalidated the manifest"));
            assert_eq!(entries.get(&name(1)), Some(&name(2)));
        }
        assert_eq!(
            with(&runtime),
            base,
            "all of them at once changed the identity"
        );
        for (key, value) in [
            ("LARP_SHADER_OPT", "0"),
            ("LARP_MIP_BIAS", "auto"),
            ("LARP_DENORMALS", "keep"),
            ("LARP_RESOLUTION", "3840x2160"),
        ] {
            let identity = with(&[(key, value)]);
            assert_ne!(identity, base, "{key}={value} left the identity as it was");
            assert!(
                decode(&bytes, &identity).is_none(),
                "{key}={value} kept the manifest"
            );
        }
        // A screen effect left out changes it by its value, whatever asked
        // for it (JLVI, jalon 212): `LARP_DEPTH_OF_FIELD=0` and the settings
        // file's `depth_of_field = off` ask for one translation.
        let no_depth_of_field = Strips { dof: true, ..Strips::default() };
        let by_variable = with_effects(&[("LARP_DEPTH_OF_FIELD", "0")], no_depth_of_field);
        let by_file = with_effects(&[], no_depth_of_field);
        assert_ne!(by_file, base, "depth_of_field = off left the identity as it was");
        assert!(decode(&bytes, &by_file).is_none(), "depth_of_field = off kept the manifest");
        assert_eq!(by_variable, by_file, "the variable and the settings file asked for one translation");
        // A value the variable does not take asks for nothing.
        assert_eq!(with(&[("LARP_DEPTH_OF_FIELD", "maybe")]), base, "a value not taken changed the identity");
    }

    /// (JLVI, after MiniXS v2.2.0-rc.1 #626 by PEVsufferer, and larpcity's
    /// changes read on 12/12.) Another folder for a library of the upscalers
    /// or frame generators, a capture, the guards' hot blocks or the split
    /// of submissions: each keeps the warm manifest, alone or all together.
    #[test]
    fn library_folders_captures_guards_and_split_submissions_keep_the_warm_manifest() {
        let with = |extra: &[(&str, &str)]| {
            let mut p = parts();
            let vars = [("LARP_SHADER_REPLACE", "1")].iter().chain(extra);
            p.env = blob_env(vars.map(|&(k, v)| (OsString::from(k), OsString::from(v))));
            p.identity()
        };
        let base = with(&[]);
        let bytes = encode(&base, vec![(name(1), name(2))]);
        let runtime = [
            ("LARP_DLSS_PATH", "D:/JLVI/dlss/310.4"),
            ("LARP_FSR_PATH", "D:/JLVI/fsr"),
            ("LARP_XESS_PATH", "D:/JLVI/xess"),
            ("LARP_STREAMLINE_DIR", "D:/JLVI/streamline"),
            ("LARP_MFG_UNLOCKER", "D:/JLVI/mfg/unlocker.dll"),
            ("LARP_CAPTURE_FRAMES", "100,200"),
            ("LARP_CAPTURE_FULLRES", "1"),
            ("LARP_CAPTURE_SCENE", "1"),
            ("LARP_CAPTURE_WORLD", "1"),
            ("LARP_CAPTURE_WORLD_EVERY", "4"),
            ("LARP_GUARD_HOT", "20"),
            ("LARP_SEND_AS_PREPARED", "0"),
            ("LARP_SEND_AS_PREPARED_PARTS", "3"),
            ("LARP_SEND_AS_PREPARED_MIN_WEIGHT", "96"),
        ];
        // Each is listed by name (not left to a prefix), in the one list.
        for &(key, _) in &runtime {
            assert!(RUNTIME_ONLY.contains(&key), "{key} is not listed as runtime-only");
        }
        for &(key, value) in &runtime {
            let identity = with(&[(key, value)]);
            assert_eq!(identity, base, "{key}={value} changed the identity");
            let entries = decode(&bytes, &identity)
                .unwrap_or_else(|| panic!("{key}={value} invalidated the manifest"));
            assert_eq!(entries.get(&name(1)), Some(&name(2)));
        }
        assert_eq!(with(&runtime), base, "all of them at once changed the identity");
    }

    fn name(n: u8) -> [u8; 16] {
        [n; 16]
    }

    fn fixture(label: &str) -> io::Result<PathBuf> {
        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("larp-manifest-{label}-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&dir)?;
        Ok(dir)
    }

    #[test]
    fn shared_blob_directory_keeps_both_identities_across_a_b_a() -> io::Result<()> {
        let dir = fixture("shared")?;
        // (JLVI 0.6.1: vodka's test told two identities by `LARP_MODS_DIR`, which JLVI keeps
        // out of the identity; `LARP_MIP_BIAS` stays in it for both.)
        let identity = |bias: &str| {
            let mut p = parts();
            p.env = blob_env([(OsString::from("LARP_MIP_BIAS"), OsString::from(bias))].into_iter());
            p.identity()
        };
        let a = identity("-1");
        let b = identity("-2");
        assert_ne!(a, b);
        for (id, blob) in [(a, name(2)), (b, name(3))] {
            let (loaded, _) = load_from(&dir, id, Mode::On);
            assert!(state(&loaded).entries.is_empty());
            assert!(flush_loaded(&loaded).is_none());
            *state(&loaded) = State { entries: Entries::from([(name(1), blob)]), dirty: true };
            assert_eq!(flush_loaded(&loaded).unwrap()?, 1);
        }
        for (id, blob) in [(a, name(2)), (b, name(3))] {
            let (loaded, _) = load_from(&dir, id, Mode::On);
            let listed = state(&loaded).entries.get(&name(1)).copied();
            assert_eq!(listed, Some(blob));
            assert_eq!(warm_decision(loaded.mode, true, listed.is_some(), false), Warm::Normal);
            assert_eq!(warm_decision(loaded.mode, true, listed.is_some(), true), Warm::Skip);
            assert!(flush_loaded(&loaded).is_none());
        }
        assert_eq!(std::fs::read_dir(&dir)?.count(), 2);
        std::fs::remove_dir_all(dir)
    }

    #[test]
    fn v1_is_never_imported_or_overwritten_even_when_publication_retries() -> io::Result<()> {
        let dir = fixture("rollback")?;
        let identity = parts().identity();
        let hex = blake3::Hash::from_bytes(identity).to_hex();
        let v1_paths = [dir.join("warm-manifest-v1.bin"), dir.join(format!("warm-manifest-v1-{hex}.bin"))];
        let mut v1 = b"VICMAN01".to_vec();
        v1.extend_from_slice(&identity);
        v1.extend_from_slice(&name(1));
        v1.extend_from_slice(&name(2));
        for path in &v1_paths {
            std::fs::write(path, &v1)?;
        }

        let (loaded, found) = load_from(&dir, identity, Mode::Verify);
        assert_eq!(found, "none");
        assert_eq!(loaded.path, dir.join(format!("warm-manifest-v2-{hex}.bin")));
        assert!(state(&loaded).entries.is_empty());
        assert!(flush_loaded(&loaded).is_none());
        *state(&loaded) = State { entries: Entries::from([(name(1), name(3))]), dirty: true };
        // Block the final rename after the temporary file was written.
        std::fs::create_dir(&loaded.path)?;
        assert!(flush_loaded(&loaded).unwrap().is_err());
        assert!(state(&loaded).dirty);
        assert_eq!(std::fs::read_dir(&dir)?.count(), 3);
        std::fs::remove_dir(&loaded.path)?;
        assert_eq!(flush_loaded(&loaded).unwrap()?, 1);
        let bytes = encode(&identity, vec![(name(1), name(3))]);
        for _ in 0..2 {
            let (again, found) = load_from(&dir, identity, Mode::On);
            assert_eq!(found, "current");
            assert_eq!(state(&again).entries.get(&name(1)), Some(&name(3)));
            assert!(flush_loaded(&again).is_none());
            assert_eq!(std::fs::read(&loaded.path)?, bytes);
        }
        for path in v1_paths {
            assert_eq!(std::fs::read(path)?, v1);
        }
        std::fs::remove_dir_all(dir)
    }

    #[test]
    fn damaged_manifest_rebuilds_from_new_descriptions_only() -> io::Result<()> {
        let dir = fixture("recovery")?;
        let id = parts().identity();
        let path = manifest_path(&dir, &id);
        std::fs::create_dir(&path)?;
        let (unreadable, _) = load_from(&dir, id, Mode::On);
        assert!(state(&unreadable).entries.is_empty());
        assert!(flush_loaded(&unreadable).is_none());
        std::fs::remove_dir(&path)?;
        let mut damaged = encode(&id, vec![(name(1), name(2)), (name(5), name(6))]);
        let mut truncated = damaged.clone();
        truncated.drain(HEADER + RECORD..HEADER + 2 * RECORD);
        damaged[HEADER + RECORD + 16] ^= 1;
        for bytes in [damaged, truncated, vec![0; HEADER - 1], encode(&[8; IDENTITY], vec![(name(1), name(3))])] {
            std::fs::write(&path, bytes)?;
            let (loaded, found) = load_from(&dir, id, Mode::On);
            assert_eq!(found, "invalid manifest");
            assert!(state(&loaded).entries.is_empty());
            let listed = state(&loaded).entries.contains_key(&name(1));
            assert_eq!(warm_decision(loaded.mode, true, listed, true), Warm::Normal);
            assert!(flush_loaded(&loaded).is_none());
            *state(&loaded) = State { entries: Entries::from([(name(1), name(4))]), dirty: true };
            assert_eq!(flush_loaded(&loaded).unwrap()?, 1);
            let (recovered, _) = load_from(&dir, id, Mode::On);
            assert_eq!(state(&recovered).entries, Entries::from([(name(1), name(4))]));
            assert!(flush_loaded(&recovered).is_none());
        }
        std::fs::remove_dir_all(dir)
    }

    #[test]
    fn publication_bounds_only_recognized_manifests() -> io::Result<()> {
        use std::time::{Duration, UNIX_EPOCH};
        let dir = fixture("retention")?;
        let old = |i: usize| manifest_path(&dir, &[i as u8; IDENTITY]);
        for i in 1..=KEEP_MANIFESTS + 1 {
            std::fs::write(old(i), encode(&[i as u8; IDENTITY], vec![]))?;
            let time = UNIX_EPOCH + Duration::from_secs(1_700_000_000 + i as u64 * 60);
            File::options().write(true).open(old(i))?.set_modified(time)?;
        }
        let hex = blake3::Hash::from_bytes([92; IDENTITY]).to_hex();
        let untouched = [
            dir.join("warm-manifest-v1.bin"),
            dir.join(format!("warm-manifest-v1-{hex}.bin")),
            old(90),
            old(91).with_extension("123.tmp"),
        ];
        for path in &untouched {
            std::fs::write(path, encode(&[92; IDENTITY], vec![]))?;
            File::options().write(true).open(path)?.set_modified(UNIX_EPOCH + Duration::from_secs(1_600_000_000))?;
        }
        std::fs::create_dir(old(93))?;
        // The oldest file is still in use, without any new entries to save.
        let (warm, found) = load_from(&dir, [1; IDENTITY], Mode::On);
        assert_eq!(found, "current");
        assert!(flush_loaded(&warm).is_none());
        let (loaded, _) = load_from(&dir, [99; IDENTITY], Mode::On);
        state(&loaded).dirty = true;
        assert_eq!(flush_loaded(&loaded).unwrap()?, 0);
        assert!(loaded.path.is_file());
        for i in 1..=KEEP_MANIFESTS + 1 {
            assert_eq!(old(i).is_file(), i == 1 || i > 3, "file {i}");
        }
        assert!(old(93).is_dir());
        assert!(untouched.iter().all(|path| path.is_file()));
        std::fs::remove_dir_all(dir)
    }

    #[test]
    fn manifest_only_checkpoint_retries_after_a_write_error() -> io::Result<()> {
        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("larp-checkpoint-{}-{nonce}", std::process::id()));
        let entries = Entries::from([(name(1), name(2))]);
        let (loaded, _) = load_from(&dir, [7; IDENTITY], Mode::On);
        *state(&loaded) = State { entries: entries.clone(), dirty: true };
        // A file in the directory's place forces a real failed write.
        std::fs::write(&dir, b"occupied")?;
        assert!(flush_loaded(&loaded).unwrap().is_err());
        assert!(state(&loaded).dirty);
        std::fs::remove_file(&dir)?;
        assert_eq!(flush_loaded(&loaded).unwrap()?, 1);
        assert_eq!(decode(&std::fs::read(&loaded.path)?, &loaded.identity), Some(entries));
        assert!(!state(&loaded).dirty);
        assert!(flush_loaded(&loaded).is_none());
        std::fs::remove_file(&loaded.path)?;
        std::fs::remove_dir(dir)
    }

    #[test]
    fn v2_round_trips_deterministically_and_replaces_the_whole_file() -> io::Result<()> {
        let identity = [7u8; IDENTITY];
        let entries = vec![(name(1), name(2)), (name(3), name(4)), (name(5), name(6))];
        let bytes = encode(&identity, entries.clone());
        assert_eq!(bytes.len(), HEADER + 3 * RECORD + blake3::OUT_LEN);
        let (body, digest) = bytes.split_at(HEADER + 3 * RECORD);
        assert_eq!(&body[..MAGIC.len()], b"VICMAN02");
        assert_eq!(digest, blake3::hash(body).as_bytes());
        let expected: Entries = entries.iter().copied().collect();
        assert_eq!(decode(&bytes, &identity), Some(expected));
        assert_eq!(bytes, encode(&identity, entries.iter().rev().copied().collect()));
        assert_eq!(decode(&bytes, &[8u8; IDENTITY]), None);
        let empty = encode(&identity, vec![]);
        assert_eq!(decode(&empty, &identity), Some(Entries::new()));

        let dir = fixture("replace")?;
        let path = manifest_path(&dir, &identity);
        write_whole(&path, &bytes)?;
        write_whole(&path, &empty)?;
        assert_eq!(std::fs::read(&path)?, empty);
        assert_eq!(std::fs::read_dir(&dir)?.count(), 1, "no temporary file left");
        std::fs::remove_dir_all(dir)
    }

    #[test]
    fn any_damaged_byte_truncation_or_suffix_rejects_the_whole_snapshot() {
        let id = parts().identity();
        let mut bytes = encode(&id, vec![(name(1), name(2)), (name(3), name(4))]);
        for i in 0..bytes.len() {
            assert!(decode(&bytes[..i], &id).is_none(), "truncated to {i} bytes");
            bytes[i] ^= 1;
            assert!(decode(&bytes, &id).is_none(), "flipped byte {i}");
            bytes[i] ^= 1;
        }
        for n in 1..=RECORD {
            bytes.push(9);
            assert!(decode(&bytes, &id).is_none(), "{n} extra bytes");
        }
    }

    #[test]
    fn even_a_matching_digest_requires_a_v2_header_and_whole_sorted_unique_records() {
        let id = parts().identity();
        let check_invalid = |mut body: Vec<u8>| {
            let digest = blake3::hash(&body);
            body.extend_from_slice(digest.as_bytes());
            assert!(decode(&body, &id).is_none());
        };
        let mut body = encode(&id, vec![(name(1), name(2)), (name(3), name(4))]);
        body.truncate(HEADER + 2 * RECORD);
        let mut v1 = body.clone();
        v1[..MAGIC.len()].copy_from_slice(b"VICMAN01");
        check_invalid(v1);
        let mut torn = body.clone();
        torn.pop();
        check_invalid(torn);
        body[HEADER..HEADER + 16].copy_from_slice(&name(3));
        check_invalid(body.clone());
        body[HEADER..HEADER + 16].copy_from_slice(&name(5));
        check_invalid(body);
    }

    /// (JLVI 0.5.3, vodka PR #1314; JLVI 0.6.1: vodka v0.7.1's `v2` name.) The name of an
    /// identity's own file: `warm-manifest-v2-` and the identity's 32 bytes in lower-case hex,
    /// never the legacy `v1` names.
    #[test]
    fn a_scoped_manifest_is_named_by_its_identity() {
        let dir = Path::new("F:/cache/pipelines/blobs");
        let mut identity = [0xABu8; IDENTITY];
        identity[0] = 0x01;
        let expected = format!("warm-manifest-v2-01{}.bin", "ab".repeat(IDENTITY - 1));
        assert_eq!(manifest_path(dir, &identity), dir.join(expected));
        assert_ne!(manifest_path(dir, &identity), dir.join("warm-manifest-v1.bin"));
        assert_ne!(manifest_path(dir, &identity), manifest_path(dir, &[0xAB; IDENTITY]));
    }

    // (JLVI 0.6.1) JLVI 0.5.3's `scoped_manifests_keep_one_file_per_identity_and_take_the_legacy_one`
    // tested the legacy `v1` file read where an identity had none: vodka v0.7.1 never imports a
    // `v1` file (`v1_is_never_imported_or_overwritten_even_when_publication_retries`) and keeps one
    // file per identity (`shared_blob_directory_keeps_both_identities_across_a_b_a`).

    #[test]
    fn only_32_hex_digit_keys_and_names_are_kept() {
        let key = "0123456789abcdef0123456789abcdef";
        let name = "fedcba9876543210fedcba9876543210";
        assert_eq!(hex16(key).map(|b| to_hex(&b)).as_deref(), Some(key));
        let mut entries = Entries::new();
        assert!(note_into(&mut entries, key, name));
        assert!(!note_into(&mut entries, key, name), "the same entry is no change");
        for bad in [
            "",
            "abc",
            "0123456789abcdef0123456789abcde",
            "0123456789abcdef0123456789abcdef0",
            "0123456789ABCDEF0123456789abcdef",
            "0123456789abcdef0123456789abcdeg",
        ] {
            assert_eq!(hex16(bad), None, "{bad:?}");
            assert!(!note_into(&mut entries, bad, name));
            assert!(!note_into(&mut entries, key, bad));
        }
        assert_eq!(entries.len(), 1);
    }

    #[test]
    fn a_name_of_this_runs_own_is_never_kept_and_drops_the_entry() {
        let key = "0123456789abcdef0123456789abcdef";
        let name = "fedcba9876543210fedcba9876543210";
        let later = "00112233445566778899aabbccddeeff";
        let mut entries = Entries::new();
        assert!(!described_into(&mut entries, key, Some(name), true));
        assert!(described_into(&mut entries, key, Some(name), false));
        assert!(!described_into(&mut entries, key, None, false));
        assert!(described_into(&mut entries, key, Some(later), true));
        assert!(entries.is_empty());
    }

    #[test]
    fn the_decision_passes_over_only_a_listed_blob_only_pipeline_on_disk() {
        for mode in [Mode::Off, Mode::On, Mode::Verify] {
            for warming in [false, true] {
                for listed in [false, true] {
                    for on_disk in [false, true] {
                        let expected = match (mode, warming && listed && on_disk) {
                            (Mode::On, true) => Warm::Skip,
                            (Mode::Verify, true) => Warm::Verify,
                            _ => Warm::Normal,
                        };
                        assert_eq!(warm_decision(mode, warming, listed, on_disk), expected);
                    }
                }
            }
        }
    }

    #[test]
    fn the_switch_reads_off_verify_and_on() {
        let mode = |value: Option<&str>| parse_mode(value.map(OsStr::new));
        for off in ["0", "off", "OFF", " false ", "no", "No", "0\r"] {
            assert_eq!(mode(Some(off)), Mode::Off, "{off:?}");
        }
        assert_eq!(mode(Some("verify")), Mode::Verify);
        assert_eq!(mode(Some(" Verify")), Mode::Verify);
        for on in [None, Some("1"), Some(""), Some(" "), Some("on"), Some("TRUE"), Some("yes")] {
            assert_eq!(mode(on), Mode::On, "{on:?}");
        }
        for bogus in ["2", "disabled", "verify-all", "\"0\""] {
            assert_eq!(mode(Some(bogus)), Mode::On, "{bogus:?}");
        }
    }
}
