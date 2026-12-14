//! Buffers whose card memory follows their use: ray tracing's structure memory and positions'
//! pool (`crate::rt`) and the buffers of streamed geometry's pieces (`crate::pieces`), named by
//! addresses that must not change but used in a part of their size.
//!
//! A [`Sparse`] is a D3D12 reserved buffer (`CreateReservedResource`): its address range is its
//! whole size, and card memory is mapped into it chunk by chunk, a chunk a whole number of
//! 64 KiB tiles (`ID3D12CommandQueue::UpdateTileMappings`, whose ranges count "in tiles (not
//! bytes)"; a reserved resource may "have tiles from multiple heaps"). The memory of a chunk is
//! a piece of a heap of `crate::heaps` (kind `Card`, [`crate::heaps::Tiles`]), counted in the
//! memory account (`crate::hostmem`, the pool of the buffer's [`Class`]) while the chunk holds
//! it and back in the heaps when it does not. A buffer's layout is row-major, reserved or not, so its bytes
//! are where a whole buffer's are.
//!
//! Reserved resources need tiled resources tier 1 (`D3D12_FEATURE_D3D12_OPTIONS`); below it
//! they "cannot be used, not even for buffers". There, or where the creation fails,
//! [`Sparse::new`] makes nothing and the caller makes the buffer whole.
//!
//! "Mappings start off all NULL when a resource is initially created", and on tier 1 "GPU
//! reads or writes to NULL mappings are undefined": nothing may touch a chunk that is not
//! mapped. So what uses bytes of a buffer holds a [`Span`] of them ([`Sparse::span`]): each
//! chunk it touches counts one more user, and a chunk with no memory takes its piece then, at
//! the call, so that a want of heap memory is known where the work can still be refused. The
//! span's drop counts the users down. A chunk is unmapped (no memory), taken (its piece, the
//! mapping not yet on a queue) or mapped. A taken chunk whose users go to none gives its piece
//! back at once: nothing on a queue maps it. A mapped chunk with no user for [`IDLE_US`] is
//! unmapped: a structure freed and another built in its place a frame later costs no queue
//! operation.
//!
//! Acceleration structures (the ray-tracing specification, "Acceleration structure memory
//! restrictions"): "if a tile is ever mapped into an ASB and a non-ASB simultaneously ... this
//! is an error", so a piece is in one buffer at a time: it goes back to the heaps only after
//! its mapping to NULL has run ([`send`]), and a buffer that ends maps its chunks to NULL
//! before its pieces go. "Mapping a tile into or out of an acceleration structure invalidates
//! that tile's contents": a chunk is mapped before the first build into it, and unmapped only
//! with no user, so with no structure that lies in it.
//!
//! The queue operations ([`send`], from `Host::submit` beside the layer's other sends, ahead of
//! the submission's lists and under the submission lock): every taken chunk is mapped, on the
//! graphics queue, the send marked so that every compute submission from here on goes behind
//! it; every chunk to be unmapped is mapped to NULL there, behind every compute flight in the
//! air, and its piece goes back once the submission has finished (`crate::host::retire`). All
//! of a buffer's mappings go to the one queue, so they run in the order they were decided. A
//! span taken while a list is recorded has its chunks mapped at the start of the next
//! submission, whichever it is, ahead of that submission's lists; the list is submitted then or
//! later, behind the mapping in the graphics queue's order or by the compute queue's wait for
//! the sends.
//!
//! `LARP_RT_DEFER_UNMAP` (JLVI, 13/12/2026, [`Defer`]; `jamais` unless the variable says
//! otherwise since JLVI 0.5.2, [`DEFER_DEFAULT`], `0` for the behaviour above): the chunks of ray
//! tracing's buffers (the structure memory and the positions' pool) stay reserved and mapped
//! where they are used, and are mapped to NULL later than above. With `1`, a chunk idle for
//! [`IDLE_US`] also waits until the host has finished every submission started when its last
//! user went ([`crate::host::finished`], the queues' fences as the relay lands them) and
//! [`DEFER_FRAMES`] frames after that; a buffer that ended waits the same before its chunks go;
//! and the graphics queue goes behind every copy sent so far, besides every compute flight,
//! before such an unmapping. With `jamais`, an idle chunk of theirs is never mapped to NULL
//! while its buffer lives (a buffer that ended goes as with `1`): no queue operation takes a
//! tile out of a structure while the title plays, which tells an unmapping from the rest when a
//! loss of the card is chased (the capture of 13/12, 02:15: 20 chunks of the structure memory
//! mapped to NULL 25 ms before the device was found removed, no marked pass running).
//!
//! The pieces' buffers ([`Class::Geometry`]) are written from the copy queue (a piece's bytes
//! going up, `Host::pieces_send`), which nothing above orders against the graphics queue. So
//! every send that maps a chunk of theirs is followed by a signal of a fence of its own on the
//! graphics queue (`Host::geometry_tiles_sent`), and the copy queue waits for it before the
//! copies of that submission or any later one (`Host::copies_behind_tiles`): a copy into a
//! piece runs with the piece's chunks mapped. (JLVI 0.5.2, from vodka 0.7.0) A send that maps
//! chunks of theirs to NULL because they stood idle is followed by that signal too (with
//! `LARP_TILES_AFTER_COPIES` on): D3D12 orders tile mappings by resource, and a later copy can
//! write another chunk of the same live buffer. An ended buffer gets no new copy. Before any
//! unmapping, of whatever buffer, the graphics queue goes behind the copies already sent
//! ([`send`]; vodka 0.7.0 does it in `Host::tiles_send` too, a second wait that finds the
//! queue behind already). A copy queued for a piece released since
//! may run with its chunk unmapped, and is dropped there: such a buffer is reserved only from
//! tier 2, where "writes to NULL mappings are discarded" and reads of them give zeros (a read
//! rounded up past a piece's end may reach a chunk with no memory).
//!
//! Lock order: [`SPARSE`] is taken under any of `crate::rt`'s locks (a span dropped with a
//! structure's record, a range of the positions' pool, what a top level holds or what a heap
//! slot shows, under the lock of what held it) and under `crate::pieces`' state (a piece's
//! span taken and dropped), never before one; under it only the heaps'
//! lock is taken (a chunk's piece taken or given back), and under that the list of what was
//! made (`crate::made`, a new heap). The submission lock is held around
//! [`send`] and never taken under [`SPARSE`]; nothing is retired under it.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::core::Interface;

/// D3D12's tile.
const TILE: u64 = D3D12_TILED_RESOURCE_TILE_SIZE_IN_BYTES as u64;

/// How long a mapped chunk stands with no user before it is unmapped, in microseconds.
const IDLE_US: u64 = 2_000_000;
/// The same while the card's use is past its target (`crate::cardmem`): an empty chunk's
/// memory is what the card lacks then, and a quarter of a second still spares the chunks a
/// structure freed and built again a frame later. (LarpCity PR #5692, `9f0a1e6f`.) Since JLVI
/// 0.5.2 (A3) for the pieces' buffers only ([`idle_us`]): with `LARP_GEOMETRY_CHUNK_HEAPS=1` and
/// the card past its target, ray tracing's chunks went to NULL after a quarter second instead of
/// 2 s, and the mapping to NULL is what the card was lost behind (13/12/2026).
const IDLE_TIGHT_US: u64 = 250_000;

/// Whether the card's use is past its target, as the frame's pressure step last saw it
/// ([`set_tight`]).
static TIGHT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The card's use is (or is no longer) past its target: called once a frame
/// (`crate::cardmem::pressure_tick`).
pub(crate) fn set_tight(tight: bool) {
    TIGHT.store(tight, Ordering::Relaxed);
}

/// How long a chunk of `class` with no user stands mapped, by whether the card's use is past
/// its target: [`IDLE_TIGHT_US`] then only for the pieces' buffers (JLVI 0.5.2, A3: until 0.5.1
/// for every class, ray tracing's structure memory and positions' pool included); ray tracing's
/// chunks always wait [`IDLE_US`].
fn idle_us(class: Class, tight: bool) -> u64 {
    if tight && class == Class::Geometry { IDLE_TIGHT_US } else { IDLE_US }
}

/// [`idle_us`] now; past the target only with `LARP_GEOMETRY_CHUNK_HEAPS=1` (vodka PR #945),
/// else [`IDLE_US`] as before.
fn idle_now(class: Class) -> u64 {
    idle_us(class, crate::perf_flags::geometry_chunk_heaps() && TIGHT.load(Ordering::Relaxed))
}

/// (JLVI 0.5.2, A3) The idle chunks wait in two queues, each in the order their last users
/// went: ray tracing's ([`Class::Positions`], [`Class::Structures`]) and the pieces'
/// ([`Class::Geometry`]). Within one queue every chunk waits as long ([`idle_now`]), so the
/// first not due ends the look at it; a ray-tracing chunk that waits (its 2 s, or
/// `LARP_RT_DEFER_UNMAP`'s fence and frames) no longer holds back the pieces' chunks behind it.
const IDLE_QUEUES: usize = 2;

/// The idle queue of `class`'s chunks ([`IDLE_QUEUES`]).
fn idle_queue(class: Class) -> usize {
    usize::from(class == Class::Geometry)
}

/// A class of each idle queue, for its wait ([`idle_now`]).
const IDLE_CLASSES: [Class; IDLE_QUEUES] = [Class::Structures, Class::Geometry];

/// The earliest time a chunk of `idle` is due ([`NEXT_IDLE_US`]); `u64::MAX` with none.
fn next_idle(idle: &[VecDeque<(u64, u64, u32)>; IDLE_QUEUES]) -> u64 {
    idle.iter()
        .zip(IDLE_CLASSES)
        .filter_map(|(queue, class)| queue.front().map(|&(at, _, _)| at.saturating_add(idle_now(class))))
        .min()
        .unwrap_or(u64::MAX)
}

/// What a buffer is for, for the counts.
#[derive(Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Class {
    /// The positions' pool.
    Positions = 0,
    /// The title's structure memory.
    Structures = 1,
    /// The buffers of streamed geometry's pieces.
    Geometry = 2,
}

/// How many [`Class`]es there are.
const CLASSES: usize = 3;

impl Class {
    /// The pool of the memory account its chunks' memory is counted in.
    fn pool(self) -> crate::hostmem::Pool {
        match self {
            Class::Positions | Class::Structures => crate::hostmem::Pool::RayTracing,
            Class::Geometry => crate::hostmem::Pool::Geometry,
        }
    }

    /// The least tiled resources tier a buffer of it is reserved at: where nothing touches a
    /// chunk that is not mapped, the first; where a read or a late write may (module comment,
    /// the pieces' buffers), the second.
    fn tier(self) -> i32 {
        match self {
            Class::Positions | Class::Structures => D3D12_TILED_RESOURCES_TIER_1.0,
            Class::Geometry => D3D12_TILED_RESOURCES_TIER_2.0,
        }
    }

    /// Ray tracing's: what `LARP_RT_DEFER_UNMAP` holds ([`Defer`]).
    fn rt(self) -> bool {
        matches!(self, Class::Positions | Class::Structures)
    }
}

/// `LARP_RT_DEFER_UNMAP` (JLVI, 13/12/2026; module comment): when a chunk of ray tracing's
/// buffers is mapped to NULL. Unset (or empty): [`DEFER_DEFAULT`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Defer {
    /// `0` (or `off`): as before (idle for [`IDLE_US`]; an ended buffer's at the next [`send`]).
    Off,
    /// `1` (or a number of frames from 2): besides that, once every submission started when the
    /// chunk's last user went (or its buffer ended) has finished, `frames` frames after it, and
    /// behind every copy sent so far.
    After { frames: u64 },
    /// `jamais` (or `never`): an idle chunk stays mapped while its buffer lives; an ended
    /// buffer's chunks go as with `1`.
    Never,
}

/// The frames a chunk of ray tracing's buffers waits besides the fence, with `1`.
const DEFER_FRAMES: u64 = 4;

// ---------------------------------------------------------------------------------------------
// DÉFAUT DE `LARP_RT_DEFER_UNMAP` (JLVI 0.5.2, 13/12/2026) : LE SEUL ENDROIT OÙ IL SE CHOISIT.
//
// Il ne sert que si la variable est absente (ou vide). La variable l'emporte toujours
// ([`defer_of`]) : `0` (ou `off`) redonne l'ancien comportement, `1` le retrait différé,
// `jamais` aucun retrait des morceaux inactifs tant que leur tampon vit (un tampon fini part
// encore, une fois ses envois finis et `DEFER_FRAMES` images plus tard).
//
// - `Defer::Never` (`jamais`), RETENU : essais à 60 images/s du 13/12, 5 démarrages sur 5 sans
//   perte de la carte, avec une mémoire vidéo au niveau d'avant. Sans lui (ancien comportement,
//   `0`), la carte se perd dès le premier démarrage, à l'entrée dans le monde.
// - `Defer::After { .. }` (`1`), ESSAYÉ ET REJETÉ le 13/12 (RTX 4060) : la carte s'est perdue au
//   premier démarrage, juste après son premier lot de 110 démappages, avec la même signature que
//   la première capture. C'est donc le retrait lui-même (le mappage vers NULL des tuiles du
//   lancer de rayons) qui fait tomber la carte, pas son moment. `1` reste disponible pour
//   d'autres cartes.
// - `Defer::Off` (`0`) : l'ancien comportement de vodka, pour comparer.
//
// `LARP_RT_WHOLE=1` (tampons entiers, aucun mappage de tuiles) tient aussi 5 démarrages sur 5 ;
// avec lui ce réglage ne joue plus. Rapports : `opti\recherche\chasse-pertes-20261212\`.
// ---------------------------------------------------------------------------------------------
const DEFER_DEFAULT: Defer = Defer::Never;

/// [`Defer`] of the switch's value; `None` where the variable chooses nothing (unset or empty):
/// [`DEFER_DEFAULT`] then.
fn defer_of(value: Option<&str>) -> Option<Defer> {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        None | Some("") => None,
        Some("0" | "off" | "false" | "no" | "non") => Some(Defer::Off),
        Some("jamais" | "never") => Some(Defer::Never),
        Some(v) => Some(match v.parse::<u64>() {
            Ok(frames) if frames >= 2 => Defer::After { frames },
            _ => Defer::After { frames: DEFER_FRAMES },
        }),
    }
}

/// `LARP_RT_DEFER_UNMAP`, read once: the mode, and the variable's value where it chose it
/// (`None`: [`DEFER_DEFAULT`]). Said by [`say_defer`].
fn defer_read() -> &'static (Defer, Option<String>) {
    static MODE: std::sync::OnceLock<(Defer, Option<String>)> = std::sync::OnceLock::new();
    MODE.get_or_init(|| {
        let value = std::env::var("LARP_RT_DEFER_UNMAP").ok();
        match defer_of(value.as_deref()) {
            Some(mode) => (mode, value),
            None => (DEFER_DEFAULT, None),
        }
    })
}

/// [`defer_read`]'s mode.
fn defer() -> Defer {
    defer_read().0
}

/// (JLVI 0.5.2) The line that says `LARP_RT_DEFER_UNMAP`'s mode and whether it came from the
/// default ([`DEFER_DEFAULT`]) or from the variable: once, at the first buffer of ray tracing's
/// asked for ([`Sparse::new`], the structure memory or the positions' pool), where ray tracing's
/// memory starts; `tier` is the device's tiled resources tier as [`tier`] gives it (0 with
/// `LARP_RT_WHOLE`).
fn say_defer(tier: i32) {
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        let (mode, value) = defer_read();
        let from = match value {
            None => "par defaut (variable absente ; defaut de JLVI 0.5.2 : jamais)".to_owned(),
            Some(v) => format!("par la variable (LARP_RT_DEFER_UNMAP={})", v.trim()),
        };
        let idle_ms = IDLE_US / 1000;
        let (name, what) = match *mode {
            Defer::Off => (
                "0".to_owned(),
                format!(
                    "ancien comportement : un morceau de la memoire des structures ou de la reserve des positions est \
                     demappe apres {idle_ms} ms sans utilisateur"
                ),
            ),
            Defer::After { frames } => (
                if frames == DEFER_FRAMES { "1".to_owned() } else { frames.to_string() },
                format!(
                    "retrait differe : un morceau est demappe apres {idle_ms} ms sans utilisateur ET une fois finis tous \
                     les envois commences quand son dernier utilisateur est parti, {frames} images plus tard, derriere \
                     les vols de calcul et les copies ; un tampon fini attend de meme"
                ),
            ),
            Defer::Never => (
                "jamais".to_owned(),
                format!(
                    "les morceaux de la memoire des structures et de la reserve des positions restent mappes tant que \
                     leur tampon vit (aucun retrait de tuiles du lancer de rayons en jeu) ; un tampon fini est demappe \
                     une fois ses envois finis et {DEFER_FRAMES} images plus tard"
                ),
            ),
        };
        let whole = if tier < D3D12_TILED_RESOURCES_TIER_1.0 {
            " ; SANS EFFET dans cette partie : les tampons du lancer de rayons sont entiers (LARP_RT_WHOLE, ou pas de \
             ressources en tuiles)"
        } else {
            ""
        };
        tracing::info!("lancer de rayons : LARP_RT_DEFER_UNMAP={name}, {from} : {what}{whole}");
    });
}

impl Defer {
    /// Whether a ray-tracing chunk whose last user went (or whose buffer ended) when `started`
    /// submissions had started, at frame `frame`, may be mapped to NULL now that `finished`
    /// have finished, at frame `now`.
    fn ready(self, (started, frame): (u64, u64), finished: u64, now: u64) -> bool {
        let frames = match self {
            Defer::Off => return true,
            Defer::After { frames } => frames,
            Defer::Never => DEFER_FRAMES,
        };
        finished >= started && now >= frame.saturating_add(frames)
    }
}

/// Unmappings of ray tracing's chunks `LARP_RT_DEFER_UNMAP` held back at a [`send`], since the
/// start.
static DEFERRED: AtomicU64 = AtomicU64::new(0);

/// A reserved buffer, mapped where it is used. Its memory is let go when the last holder drops
/// it: the owner and every [`Span`] of it.
pub(crate) struct Sparse {
    id: u64,
    resource: ID3D12Resource,
    width: u64,
    /// A chunk's bytes: whole tiles.
    chunk: u64,
    class: Class,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Sparse {}
// SAFETY: as above.
unsafe impl Sync for Sparse {}

/// Chunks `first` to `last` of a [`Sparse`] in use: mapped from the next submission on, and not
/// unmapped while the span is held.
pub(crate) struct Span {
    sparse: Arc<Sparse>,
    first: u32,
    last: u32,
}

/// A chunk with memory: its users, its piece, whether its mapping was sent, and since when it
/// has had no user (the time its last user went, in [`crate::host::now_us`]'s microseconds).
struct Chunk {
    users: u32,
    tiles: crate::heaps::Tiles,
    mapped: bool,
    idle_at: Option<u64>,
    /// (JLVI, `LARP_RT_DEFER_UNMAP`) When its last user went: the submissions started then
    /// ([`crate::host::started`]) and the frame ([`crate::frame::current`]).
    released: (u64, u64),
}

/// A buffer alive, by its id: its chunks with memory, by index. `dead`: its owner and spans are
/// gone; its mapped chunks are mapped to NULL at the next [`send`], then it goes.
struct Entry {
    resource: ID3D12Resource,
    chunk: u64,
    width: u64,
    class: Class,
    chunks: BTreeMap<u32, Chunk>,
    dead: bool,
    /// (JLVI, `LARP_RT_DEFER_UNMAP`) When it ended, as [`Chunk::released`].
    dead_at: (u64, u64),
}

/// The buffers alive and the work for the next [`send`]: chunks taken (to be mapped), chunks
/// whose last user went (by that time, oldest first, in their class's queue, [`IDLE_QUEUES`];
/// one used again since is passed over), and buffers ended with chunks mapped.
struct Registry {
    buffers: BTreeMap<u64, Entry>,
    next: u64,
    to_map: BTreeSet<(u64, u32)>,
    idle: [VecDeque<(u64, u64, u32)>; IDLE_QUEUES],
    dead: Vec<u64>,
}

// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Registry {}

static SPARSE: Mutex<Registry> = Mutex::new(Registry {
    buffers: BTreeMap::new(),
    next: 0,
    to_map: BTreeSet::new(),
    idle: [VecDeque::new(), VecDeque::new()],
    dead: Vec::new(),
});

fn registry() -> std::sync::MutexGuard<'static, Registry> {
    SPARSE.lock().unwrap_or_else(|e| e.into_inner())
}

/// Whether [`send`] has immediate work (`to_map` or `dead` non-empty):
/// set under [`SPARSE`]'s lock, read without it.
static URGENT: AtomicBool = AtomicBool::new(false);

/// Earliest `crate::host::now_us()` timestamp at which the oldest entry of
/// either `idle` queue becomes eligible to unmap ([`next_idle`]; `u64::MAX`:
/// both are empty). Avoids
/// locking [`SPARSE`] on every submission during the 2 s idle grace period.
static NEXT_IDLE_US: AtomicU64 = AtomicU64::new(u64::MAX);

/// The device's tiled resources tier, asked once (-1: not yet).
static TIER: AtomicI32 = AtomicI32::new(-1);

/// Per [`Class`]: reserved buffers alive, their bytes, bytes of chunks with memory, chunks
/// mapped; buffers made whole in place of reserved ones and spans refused for want of heap
/// memory, since the start; chunks mapped and unmapped since the last report.
static BUFFERS: [AtomicU64; CLASSES] = [const { AtomicU64::new(0) }; CLASSES];
static RESERVED: [AtomicU64; CLASSES] = [const { AtomicU64::new(0) }; CLASSES];
static HELD: [AtomicU64; CLASSES] = [const { AtomicU64::new(0) }; CLASSES];
static MAPPED: [AtomicU64; CLASSES] = [const { AtomicU64::new(0) }; CLASSES];
static WHOLE: [AtomicU64; CLASSES] = [const { AtomicU64::new(0) }; CLASSES];
static REFUSED: [AtomicU64; CLASSES] = [const { AtomicU64::new(0) }; CLASSES];
static MAPS: [AtomicU64; CLASSES] = [const { AtomicU64::new(0) }; CLASSES];
static UNMAPS: [AtomicU64; CLASSES] = [const { AtomicU64::new(0) }; CLASSES];

/// The device's tiled resources tier (0 where it is not known).
fn tier(device: &ID3D12Device) -> i32 {
    let known = TIER.load(Ordering::Relaxed);
    if known >= 0 {
        return known;
    }
    let mut options = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
    // SAFETY: a plain query into a struct of its size.
    let asked = unsafe {
        device.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS, (&raw mut options).cast(), size_of_val(&options) as u32)
    };
    let mut tier = if asked.is_ok() { options.TiledResourcesTier.0 } else { 0 };
    // NVIDIA's driver can exhaust GPU address mappings under vkd3d
    // (PR #204). Leave Radeon and native Windows on their existing path.
    let whole = std::env::var("LARP_WINE_NO_SPARSE").map_or_else(
        |_| crate::host::on_wine() && larp_shader::emit::host_nvidia(),
        |v| v.trim() != "0",
    );
    if whole && tier >= D3D12_TILED_RESOURCES_TIER_1.0 {
        tracing::info!(tier, "LARP_WINE_NO_SPARSE: using whole buffers");
        TIER.store(0, Ordering::Relaxed);
        return 0;
    }
    // `LARP_RT_WHOLE`: the buffers are made whole whatever the device has, for a frame
    // capture: a replay builds the structures again in buffers it maps itself, and one of a
    // capture with reserved buffers stopped the card in a structure build (NVIDIA Nsight
    // Graphics 2026.4 under Proton; whether the mappings are why is not shown).
    if tier >= D3D12_TILED_RESOURCES_TIER_1.0 && std::env::var_os("LARP_RT_WHOLE").is_some() {
        tracing::info!(
            tier,
            "LARP_RT_WHOLE: ray tracing's structure memory and positions' pool are made whole although the host \
             device has tiled resources"
        );
        tier = 0;
        TIER.store(tier, Ordering::Relaxed);
        return tier;
    }
    TIER.store(tier, Ordering::Relaxed);
    if tier < D3D12_TILED_RESOURCES_TIER_1.0 {
        tracing::warn!(
            tier,
            "no tiled resources on the host device: ray tracing's structure memory and positions' pool and the buffers of \
             streamed geometry are made whole"
        );
    } else {
        tracing::info!(
            tier,
            "tiled resources on the host device: ray tracing's structure memory and positions' pool are reserved buffers, \
             mapped where they are used; the buffers of streamed geometry too from tier 2"
        );
    }
    tier
}

/// A buffer of `class` was made whole where a reserved one was asked for (counted).
pub(crate) fn whole(class: Class) {
    WHOLE[class as usize].fetch_add(1, Ordering::Relaxed);
}

impl Sparse {
    /// A reserved buffer of `size` bytes (on `chunk`, whole tiles) starting in `state`, with
    /// unordered access, nothing mapped. `None` below the tiled resources tier its class needs
    /// ([`Class::tier`]) or where it cannot be made (said once): the caller makes the buffer
    /// whole.
    pub(crate) fn new(size: u64, chunk: u64, state: D3D12_RESOURCE_STATES, class: Class) -> Option<Arc<Sparse>> {
        let host = crate::host::host()?;
        let tier = tier(&host.device);
        // (JLVI 0.5.2) `LARP_RT_DEFER_UNMAP`'s mode and its source, said with ray tracing's
        // first buffer, reserved or not.
        if class.rt() {
            say_defer(tier);
        }
        if tier < class.tier() || chunk == 0 || !chunk.is_multiple_of(TILE) {
            return None;
        }
        let width = size.max(1).next_multiple_of(chunk);
        if width / chunk > u64::from(u32::MAX) {
            return None;
        }
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: width,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let mut made: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a buffer.
        let r = unsafe { host.device.CreateReservedResource(&desc, state, None, &mut made) };
        let Some(resource) = r.as_ref().ok().and(made) else {
            static SAID: std::sync::Once = std::sync::Once::new();
            SAID.call_once(|| {
                tracing::warn!(error = ?r.err(), size, "a reserved buffer could not be made: made whole instead (said once)");
            });
            return None;
        };
        let id = {
            let mut r = registry();
            let id = r.next;
            r.next += 1;
            r.buffers.insert(
                id,
                Entry {
                    resource: resource.clone(),
                    chunk,
                    width,
                    class,
                    chunks: BTreeMap::new(),
                    dead: false,
                    dead_at: (0, 0),
                },
            );
            id
        };
        BUFFERS[class as usize].fetch_add(1, Ordering::Relaxed);
        RESERVED[class as usize].fetch_add(width, Ordering::Relaxed);
        Some(Arc::new(Sparse { id, resource, width, chunk, class }))
    }

    /// The buffer (its width the size asked for, on its chunk).
    /// The first of `ranges` (bytes at, length) whose every chunk has memory now (taken or
    /// mapped): a span of it maps nothing new. One look under the lock for all of them.
    /// (LarpCity PR #5692, `9f0a1e6f`.)
    pub(crate) fn first_held(&self, ranges: &[(u64, u64)]) -> Option<usize> {
        let r = registry();
        let entry = r.buffers.get(&self.id)?;
        ranges.iter().position(|&(at, len)| {
            span_chunks(self.width, self.chunk, at, len)
                .is_some_and(|(first, last)| (first..=last).all(|c| entry.chunks.contains_key(&c)))
        })
    }

    pub(crate) fn resource(&self) -> &ID3D12Resource {
        &self.resource
    }

    /// A span of the `len` bytes at `at` (from its start): every chunk they touch counts a user
    /// more, and one with no memory takes a piece of a heap now. `None` (counted, said once)
    /// where a piece cannot be had: nothing is taken. `None` too for bytes past its end (not
    /// reached: its users' ranges lie in it).
    pub(crate) fn span(self: &Arc<Self>, at: u64, len: u64) -> Option<Span> {
        if at >= self.width {
            return None;
        }
        let (first, last) = span_chunks(self.width, self.chunk, at, len)?;
        let host = crate::host::host()?;
        let mut r = registry();
        let Registry { buffers, to_map, .. } = &mut *r;
        let entry = buffers.get_mut(&self.id)?;
        for c in first..=last {
            if let Some(k) = entry.chunks.get_mut(&c) {
                k.users += 1;
                k.idle_at = None;
                continue;
            }
            match crate::heaps::tiles(&host.device, crate::heaps::Kind::Card, self.class.pool(), self.chunk) {
                Some(tiles) => {
                    entry.chunks.insert(c, Chunk { users: 1, tiles, mapped: false, idle_at: None, released: (0, 0) });
                    to_map.insert((self.id, c));
                    HELD[self.class as usize].fetch_add(self.chunk, Ordering::Relaxed);
                }
                None => {
                    if c > first {
                        release(&mut r, self.id, first, c - 1);
                    }
                    REFUSED[self.class as usize].fetch_add(1, Ordering::Relaxed);
                    static SAID: std::sync::Once = std::sync::Once::new();
                    SAID.call_once(|| {
                        tracing::warn!(
                            bytes = self.chunk,
                            "no heap memory for a chunk of a reserved buffer: what would use it is refused (said once, \
                             counted)"
                        );
                    });
                    return None;
                }
            }
        }
        if !r.to_map.is_empty() {
            URGENT.store(true, Ordering::Release);
        }
        Some(Span { sparse: self.clone(), first, last })
    }
}

impl Drop for Sparse {
    /// Its chunks that are not mapped give their pieces back now; those mapped are mapped to
    /// NULL at the next [`send`], and the buffer goes then. (No span of it is left: each holds
    /// it.)
    fn drop(&mut self) {
        let ended = {
            let mut r = registry();
            let Some(entry) = r.buffers.get_mut(&self.id) else { return };
            let before = entry.chunks.len() as u64;
            entry.chunks.retain(|_, k| k.mapped);
            let freed = before - entry.chunks.len() as u64;
            HELD[self.class as usize].fetch_sub(freed * self.chunk, Ordering::Relaxed);
            if entry.chunks.is_empty() {
                RESERVED[self.class as usize].fetch_sub(self.width, Ordering::Relaxed);
                BUFFERS[self.class as usize].fetch_sub(1, Ordering::Relaxed);
                r.buffers.remove(&self.id).map(|e| e.resource)
            } else {
                entry.dead = true;
                entry.dead_at = (crate::host::started(), crate::frame::current());
                r.dead.push(self.id);
                URGENT.store(true, Ordering::Release);
                None
            }
        };
        // (a submission running now may have used it)
        if let Some(resource) = ended {
            crate::host::retire(resource);
        }
    }
}

impl Span {
    /// Its chunks: the buffer's id, the first and the last.
    pub(crate) fn chunks(&self) -> (u64, u32, u32) {
        (self.sparse.id, self.first, self.last)
    }
}

impl Drop for Span {
    fn drop(&mut self) {
        release(&mut registry(), self.sparse.id, self.first, self.last);
    }
}

/// Chunks `first` to `last` of buffer `id` count a user less (under [`SPARSE`]'s lock). One
/// left with none gives its piece back if it is not mapped (nothing on a queue maps it), else
/// stands idle from now.
fn release(r: &mut Registry, id: u64, first: u32, last: u32) {
    let Registry { buffers, to_map, idle, .. } = r;
    let Some(entry) = buffers.get_mut(&id) else { return };
    let now = crate::host::now_us();
    // (JLVI) `LARP_RT_DEFER_UNMAP=jamais`: a ray-tracing chunk with no user stays mapped.
    let keep_mapped = entry.class.rt() && defer() == Defer::Never;
    // (JLVI 0.5.2, A3) Its class's idle queue.
    let queue = idle_queue(entry.class);
    let mut pushed = false;
    for c in first..=last {
        let Some(k) = entry.chunks.get_mut(&c) else { continue };
        k.users = k.users.saturating_sub(1);
        if k.users > 0 {
            continue;
        }
        if k.mapped {
            k.idle_at = Some(now);
            if keep_mapped {
                static SAID: std::sync::Once = std::sync::Once::new();
                SAID.call_once(|| {
                    tracing::info!(
                        "LARP_RT_DEFER_UNMAP=jamais : premier morceau du lancer de rayons laisse mappe sans utilisateur \
                         (tampon {id}, morceau {c}) : il ne sera pas demappe tant que son tampon vit"
                    );
                });
                continue;
            }
            k.released = (crate::host::started(), crate::frame::current());
            idle[queue].push_back((now, id, c));
            pushed = true;
        } else {
            entry.chunks.remove(&c);
            to_map.remove(&(id, c));
            HELD[entry.class as usize].fetch_sub(entry.chunk, Ordering::Relaxed);
        }
    }
    if pushed {
        NEXT_IDLE_US.store(next_idle(idle), Ordering::Release);
    }
}

/// A mapping to send: tiles of `resource` from `tile`, `tiles` of them, to a heap's tiles from
/// the second of `heap`, or to NULL.
struct Op {
    resource: ID3D12Resource,
    tile: u32,
    tiles: u32,
    heap: Option<(ID3D12Heap, u32)>,
}

/// The chunks the `len` bytes at `at` touch in a buffer of `width` bytes cut in chunks of
/// `chunk`: the first and the last; `None` for bytes past its end.
fn span_chunks(width: u64, chunk: u64, at: u64, len: u64) -> Option<(u32, u32)> {
    if at >= width {
        return None;
    }
    let end = (at + len.max(1)).min(width);
    Some(((at / chunk) as u32, ((end - 1) / chunk) as u32))
}

/// The buffers' queue operations, ahead of the lists of the submission being prepared
/// (`Host::submit`, under the submission lock): every taken chunk mapped; every chunk idle for
/// [`IDLE_US`], and every mapped chunk of a buffer that ended, mapped to NULL, its piece going
/// back once this submission has finished (and an ended buffer with it).
pub(crate) fn send(host: &crate::host::Host) {
    let urgent = URGENT.load(Ordering::Acquire);
    let now = if urgent {
        crate::host::now_us()
    } else {
        let next = NEXT_IDLE_US.load(Ordering::Acquire);
        if next == u64::MAX {
            return;
        }
        let now = crate::host::now_us();
        #[cfg(all(test, windows))]
        let now = idle_test::NOW.take().unwrap_or(now);
        if now < next {
            return;
        }
        now
    };
    let (mut maps, mut unmaps) = (Vec::new(), Vec::new());
    // Whether a chunk of the pieces' buffers is among those mapped (module comment).
    let mut geometry = false;
    // Whether any mapping or unmapping is of the pieces' buffers, which the copy queue writes.
    let mut geometry_any = false;
    // (JLVI 0.5.2, A2; vodka 0.7.0) Whether a chunk of theirs is among those mapped to NULL
    // because it stood idle (an ended buffer's are not: no copy comes for it any more).
    let mut idle_geometry = false;
    let mut back: Vec<crate::heaps::Tiles> = Vec::new();
    let mut ended: Vec<ID3D12Resource> = Vec::new();
    // (JLVI) `LARP_RT_DEFER_UNMAP`: the mode, the host's fence and frame now, the ray-tracing
    // chunks mapped to NULL here and the unmappings held back.
    let mode = defer();
    let (fenced, frame) = (crate::host::finished(), crate::frame::current());
    let (mut rt_unmaps, mut held_back) = (0u64, 0u64);
    {
        let mut r = registry();
        let Registry { buffers, to_map, idle, dead, .. } = &mut *r;
        for (id, c) in std::mem::take(to_map) {
            let Some(e) = buffers.get_mut(&id) else { continue };
            let Some(k) = e.chunks.get_mut(&c) else { continue };
            if k.mapped {
                continue;
            }
            k.mapped = true;
            geometry |= e.class == Class::Geometry;
            geometry_any |= e.class == Class::Geometry;
            let tiles = (e.chunk / TILE) as u32;
            maps.push(Op {
                resource: e.resource.clone(),
                tile: c * tiles,
                tiles,
                heap: Some((k.tiles.heap().clone(), (k.tiles.at() / TILE) as u32)),
            });
            diag_tile_op(true, e, c * tiles, tiles);
            MAPPED[e.class as usize].fetch_add(1, Ordering::Relaxed);
            MAPS[e.class as usize].fetch_add(1, Ordering::Relaxed);
        }
        // (JLVI 0.5.2, A3) Each class's idle queue in turn, with its own wait.
        for (queue, queue_class) in idle.iter_mut().zip(IDLE_CLASSES) {
            let idle_for = idle_now(queue_class);
            while let Some(&(at, id, c)) = queue.front() {
                if at + idle_for > now {
                    break;
                }
                // (JLVI) `LARP_RT_DEFER_UNMAP`: a ray-tracing chunk due waits for the host's
                // fence and its frames. Those behind it in its queue went idle later (a later
                // submission started, a later frame): none of theirs is due before it.
                if mode != Defer::Off
                    && let Some(e) = buffers.get(&id).filter(|e| !e.dead && e.class.rt())
                    && let Some(k) = e.chunks.get(&c).filter(|k| k.mapped && k.users == 0 && k.idle_at == Some(at))
                    && !mode.ready(k.released, fenced, frame)
                {
                    held_back += 1;
                    break;
                }
                queue.pop_front();
                let Some(e) = buffers.get_mut(&id).filter(|e| !e.dead) else { continue };
                if !e.chunks.get(&c).is_some_and(|k| k.mapped && k.users == 0 && k.idle_at == Some(at)) {
                    continue;
                }
                let Some(k) = e.chunks.remove(&c) else { continue };
                geometry_any |= e.class == Class::Geometry;
                idle_geometry |= e.class == Class::Geometry;
                if e.class.rt() {
                    rt_unmaps += 1;
                }
                let tiles = (e.chunk / TILE) as u32;
                diag_tile_op(false, e, c * tiles, tiles);
                unmaps.push(Op { resource: e.resource.clone(), tile: c * tiles, tiles, heap: None });
                back.push(k.tiles);
                let class = e.class as usize;
                MAPPED[class].fetch_sub(1, Ordering::Relaxed);
                UNMAPS[class].fetch_add(1, Ordering::Relaxed);
                HELD[class].fetch_sub(e.chunk, Ordering::Relaxed);
            }
        }
        // (JLVI) `LARP_RT_DEFER_UNMAP`: an ended ray-tracing buffer waits as an idle chunk does.
        let mut later: Vec<u64> = Vec::new();
        for id in std::mem::take(dead) {
            if mode != Defer::Off
                && let Some(e) = buffers.get(&id)
                && e.class.rt()
                && !mode.ready(e.dead_at, fenced, frame)
            {
                later.push(id);
                held_back += 1;
                continue;
            }
            let Some(e) = buffers.remove(&id) else { continue };
            geometry_any |= e.class == Class::Geometry;
            if e.class.rt() {
                rt_unmaps += e.chunks.len() as u64;
            }
            let (tiles, class) = ((e.chunk / TILE) as u32, e.class as usize);
            for (c, k) in e.chunks {
                if crate::rtdiag::on() && e.class != Class::Geometry {
                    // SAFETY: a plain query of a live buffer.
                    let gpu = unsafe { e.resource.GetGPUVirtualAddress() };
                    crate::rtdiag::tile_op(false, "fin de tampon", gpu, c * tiles, tiles);
                }
                unmaps.push(Op { resource: e.resource.clone(), tile: c * tiles, tiles, heap: None });
                back.push(k.tiles);
                MAPPED[class].fetch_sub(1, Ordering::Relaxed);
                UNMAPS[class].fetch_add(1, Ordering::Relaxed);
                HELD[class].fetch_sub(e.chunk, Ordering::Relaxed);
            }
            RESERVED[class].fetch_sub(e.width, Ordering::Relaxed);
            BUFFERS[class].fetch_sub(1, Ordering::Relaxed);
            ended.push(e.resource);
        }
        dead.extend(later);
        URGENT.store(!to_map.is_empty() || !dead.is_empty(), Ordering::Release);
        NEXT_IDLE_US.store(next_idle(idle), Ordering::Release);
    }
    // The copy queue writes other chunks of the pieces' buffers while the graphics queue maps
    // or unmaps theirs. D3D12's debug layer calls a mapping of a resource while another queue
    // has writes to it in the air a race (message 1047; larp-amd issue 698 saw 41 of them
    // before a page fault on an RX 9070 XT): the graphics queue goes behind the copies sent so
    // far first. The copy queue only waits for mappings signalled before this, so neither
    // waits for the other. `LARP_TILES_AFTER_COPIES=0` leaves it out.
    // (JLVI : porté de larp-amd be97eb5)
    // (JLVI, `LARP_RT_DEFER_UNMAP`) A ray-tracing chunk mapped to NULL goes behind the copies
    // too, as no other queue may then have work in the air that was sent before it.
    // (JLVI 0.5.2, A2: vodka 0.7.0 `Host::tiles_send`) Every unmapping goes behind the copies
    // sent so far, whatever buffer it is of (vodka: "even a new mapping can race a copy to
    // another chunk of the same resource", D3D12 message 1047), not only one of a batch that
    // touches the pieces' buffers; new mappings still only with those. `LARP_TILES_AFTER_COPIES=0`
    // leaves both out, as before ([`behind_copies_first`]).
    let after_copies = tiles_after_copies();
    if behind_copies_first(after_copies, !unmaps.is_empty(), !maps.is_empty(), geometry_any)
        || (rt_unmaps > 0 && mode != Defer::Off)
    {
        host.tiles_behind_copies();
    }
    if held_back > 0 {
        DEFERRED.fetch_add(held_back, Ordering::Relaxed);
    }
    if rt_unmaps > 0 && mode != Defer::Off {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| {
            tracing::info!(
                "LARP_RT_DEFER_UNMAP : premier retrait retarde de tuiles du lancer de rayons : {rt_unmaps} morceaux \
                 demappes vers NULL sur la file graphique, derriere les vols de calcul et les copies, une fois finis les \
                 envois commences a leur liberation (envois finis : {fenced}, commences : {}, image {frame}) ; {} \
                 retraits retenus jusqu'ici",
                crate::host::started(),
                DEFERRED.load(Ordering::Relaxed)
            );
        });
    }
    if !unmaps.is_empty() {
        host.tiles_send(true, |queue| update(queue, &mut unmaps));
    }
    if !maps.is_empty() {
        host.tiles_send(false, |queue| update(queue, &mut maps));
    }
    // (JLVI 0.5.2, A2: vodka 0.7.0 `sparse::send`) Also after idle chunks of the pieces' buffers
    // mapped to NULL: the copy queue's next copies into the same live buffer wait for it
    // ([`tiles_fence_after`]). (Fusion 0.7.0: vodka writes `geometry || (idle_geometry &&
    // host.tiles_after_copies())`, the same test, but its `Host::tiles_after_copies` is on by
    // default on AMD only; JLVI keeps its own reading of `LARP_TILES_AFTER_COPIES`, on by
    // default everywhere, as validated since 0.5.2.)
    if tiles_fence_after(after_copies, geometry, idle_geometry) {
        host.geometry_tiles_sent();
    }
    // The buffers before their pieces: no buffer left maps a piece given back.
    if !back.is_empty() || !ended.is_empty() {
        crate::host::retire((ended, back));
    }
}

/// Whether the pieces' mappings go behind the copy queue's writes ([`send`]): on unless
/// `LARP_TILES_AFTER_COPIES=0`. (JLVI : porté de larp-amd be97eb5) Since JLVI 0.5.2 (A2) it
/// also orders every unmapping, and the tiles' fence after idle unmappings of the pieces'
/// buffers.
fn tiles_after_copies() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_TILES_AFTER_COPIES").map_or(true, |v| v.trim() != "0"))
}

/// (JLVI 0.5.2, A2; vodka 0.7.0 `Host::tiles_send`) Whether a [`send`] puts the graphics queue
/// behind the copies already sent before its tile operations, `LARP_TILES_AFTER_COPIES` being
/// `after_copies`: before any unmapping (until 0.5.1, only in a batch that touched the pieces'
/// buffers), and before new mappings in a batch that touches the pieces' buffers (larp-amd
/// be97eb5). (`LARP_RT_DEFER_UNMAP`'s own wait is apart, in [`send`].)
fn behind_copies_first(after_copies: bool, unmaps: bool, maps: bool, geometry_any: bool) -> bool {
    after_copies && (unmaps || (geometry_any && maps))
}

/// (JLVI 0.5.2, A2; vodka 0.7.0 `sparse::send`) Whether a [`send`] signals the tiles' fence the
/// copy queue waits for (`Host::geometry_tiles_sent`): after mappings of the pieces' buffers
/// (`geometry`), as before, and after their idle chunks mapped to NULL (`idle_geometry`) with
/// `LARP_TILES_AFTER_COPIES` on (`after_copies`).
fn tiles_fence_after(after_copies: bool, geometry: bool, idle_geometry: bool) -> bool {
    geometry || (idle_geometry && after_copies)
}

/// A coalesced tile run within one `(resource, heap)` `UpdateTileMappings` batch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TileRun {
    tile: u32,
    tiles: u32,
    heap_tile: Option<u32>,
}

/// Coalesces adjacent contiguous tile runs sorted by `tile` within one `(resource, heap)` group.
fn coalesce_runs(sorted: impl IntoIterator<Item = TileRun>) -> Vec<TileRun> {
    let mut out: Vec<TileRun> = Vec::new();
    for run in sorted {
        if let Some(prev) = out.last_mut()
            && prev.tile.checked_add(prev.tiles) == Some(run.tile)
            && let Some(merged_tiles) = prev.tiles.checked_add(run.tiles)
        {
            let heap_contiguous = match (prev.heap_tile, run.heap_tile) {
                (None, None) => true,
                (Some(a), Some(b)) => a.checked_add(prev.tiles) == Some(b),
                _ => false,
            };
            if heap_contiguous {
                prev.tiles = merged_tiles;
                continue;
            }
        }
        out.push(run);
    }
    out
}

// Moving chunks (the pieces' buffers only; LarpCity PR #5692, `9f0a1e6f`,
// `02a1cad0`, `d07fc42f`). A chunk heap goes back only once its last chunk
// does (`crate::heaps` `TILE_HEAP`), and chunks are let go in no order a heap
// can follow: a 6 GB card held 360-540 MB free in its chunk heaps, none
// empty. A chunk of the pieces' buffers can move, as nothing holds its
// memory but its mapping: its bytes are copied to a piece of a fuller heap
// and the chunk mapped there, on the graphics queue behind every copy-queue
// write and compute flight sent so far, as an unmapping goes
// (`Host::tiles_send`): a write sent before the move is in the bytes
// copied, one sent after it lands in the new piece (the copy queue goes
// behind the move's fence, `Host::geometry_tiles_sent`). The copy goes into
// a scratch reserved buffer mapped to the new pieces for it, and unmapped
// behind it. The old piece goes back once the submission has finished.
// Structures' chunks do not move ("mapping a tile into or out of an
// acceleration structure invalidates that tile's contents"); the
// positions' pool is left as it is.

/// The most chunk bytes moved for one submission: the scratch buffer's size.
const MOVE_MOST: u64 = 16 << 20;
/// Chunks move while the chunk heaps hold at least this much free and a
/// quarter of their bytes is free; out of heaps at most three quarters taken
/// (at half, a run kept 240-290 MB free in some 55 heaps).
const MOVE_SLACK: u64 = 48 << 20;
const MOVE_SPARSE_MILLI: u64 = 750;
/// Submissions between two looks for chunks to move.
const MOVE_EVERY: u64 = 2;
/// Chunks with no room in a fuller heap a look passes over before it ends.
const MOVE_MOST_REFUSED: u32 = 16;

/// Chunks moved since the start, and their bytes.
static MOVED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// For the card memory summary: [`MOVED`].
pub(crate) fn moved() -> [u64; 2] {
    [MOVED[0].load(Ordering::Relaxed), MOVED[1].load(Ordering::Relaxed)]
}

/// Whether the chunk heaps (each: number, free bytes, size) are worth moving
/// chunks in ([`MOVE_SLACK`]), and if so the heaps to empty: their numbers,
/// each with its free bytes. Near the card's target (`card_over`) the
/// quarter free is not waited for.
fn move_from(heaps: &[(usize, u64, u64)], card_over: bool) -> Option<Vec<(usize, u64)>> {
    let (free, size) = heaps.iter().fold((0, 0), |(f, s), &(_, free, size)| (f + free, s + size));
    if free < MOVE_SLACK || (!card_over && free * 4 < size) {
        return None;
    }
    let from: Vec<(usize, u64)> = heaps
        .iter()
        .filter(|&&(_, free, size)| free < size && (size - free) * 1000 <= size * MOVE_SPARSE_MILLI)
        .map(|&(i, free, _)| (i, free))
        .collect();
    (!from.is_empty()).then_some(from)
}

/// The scratch buffer moves copy through: reserved, [`MOVE_MOST`] bytes,
/// made once (`None` where it cannot be).
struct Scratch(Option<ID3D12Resource>);
// SAFETY: D3D12 objects are free-threaded.
unsafe impl Send for Scratch {}
// SAFETY: as above.
unsafe impl Sync for Scratch {}

fn scratch() -> Option<ID3D12Resource> {
    static SCRATCH: std::sync::OnceLock<Scratch> = std::sync::OnceLock::new();
    SCRATCH
        .get_or_init(|| {
            let made = (|| {
                let host = crate::host::host()?;
                let desc = D3D12_RESOURCE_DESC {
                    Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                    Width: MOVE_MOST,
                    Height: 1,
                    DepthOrArraySize: 1,
                    MipLevels: 1,
                    SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                    Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                    ..Default::default()
                };
                let mut made: Option<ID3D12Resource> = None;
                // SAFETY: plain creation of a buffer.
                unsafe { host.device.CreateReservedResource(&desc, D3D12_RESOURCE_STATE_COMMON, None, &mut made) }.ok()?;
                made
            })();
            Scratch(made)
        })
        .0
        .clone()
}

/// Chunks to move for one submission ([`moves`]): each chunk's buffer, first
/// tile and tiles, and the heap and its first tile it goes to; the pieces
/// they leave (to go back once the submission has finished); the scratch
/// buffer.
pub(crate) struct Moves {
    moves: Vec<Op>,
    pub(crate) old: Vec<crate::heaps::Tiles>,
    scratch: ID3D12Resource,
}

impl Moves {
    /// The copies into the scratch buffer, recorded on `list`: each chunk
    /// in turn from the scratch's start.
    ///
    /// # Safety
    /// `list` is open; the buffers are live.
    pub(crate) unsafe fn record(&self, list: &ID3D12GraphicsCommandList) {
        let mut at = 0;
        for m in &self.moves {
            let bytes = u64::from(m.tiles) * TILE;
            // SAFETY: the caller's; both ranges lie in their buffers.
            unsafe { list.CopyBufferRegion(&self.scratch, at, &m.resource, u64::from(m.tile) * TILE, bytes) };
            at += bytes;
        }
    }

    /// On `queue`, in order: the scratch mapped to the new pieces, `list`
    /// (the copies, [`Moves::record`]), the chunks mapped to the new
    /// pieces, the scratch mapped to NULL.
    pub(crate) fn send(&self, queue: &ID3D12CommandQueue, list: &ID3D12CommandList) {
        let mut scratch_maps = Vec::with_capacity(self.moves.len());
        let mut at = 0;
        for m in &self.moves {
            scratch_maps.push(Op { resource: self.scratch.clone(), tile: at, tiles: m.tiles, heap: m.heap.clone() });
            at += m.tiles;
        }
        update(queue, &mut scratch_maps);
        // SAFETY: a closed list of ours.
        unsafe { queue.ExecuteCommandLists(&[Some(list.clone())]) };
        let mut chunks: Vec<Op> = self
            .moves
            .iter()
            .map(|m| Op { resource: m.resource.clone(), tile: m.tile, tiles: m.tiles, heap: m.heap.clone() })
            .collect();
        update(queue, &mut chunks);
        update(queue, &mut [Op { resource: self.scratch.clone(), tile: 0, tiles: at, heap: None }]);
    }
}

/// Chunks of the pieces' buffers to move out of the emptiest chunk heaps
/// into fuller ones (comment above), [`MOVE_MOST`] bytes at most, each
/// already counted as lying where it goes; `None` with nothing to move.
/// Under the submission lock, after [`send`], every [`MOVE_EVERY`]
/// submissions.
pub(crate) fn moves() -> Option<Moves> {
    // Only with `LARP_GEOMETRY_CHUNK_HEAPS=1` (vodka PR #945): off, no chunk heap is made.
    if !crate::perf_flags::geometry_chunk_heaps() {
        return None;
    }
    static LOOKS: AtomicU64 = AtomicU64::new(0);
    if !LOOKS.fetch_add(1, Ordering::Relaxed).is_multiple_of(MOVE_EVERY) {
        return None;
    }
    // Near the card's target the quarter is not waited for (as the texture
    // heaps' compaction): 32 heaps held 97 MB free (19%) with the card at
    // its target and no chunk moving.
    let card_over = crate::cardmem::figures().is_some_and(|f| f.used + f.reserve() / 2 > f.target());
    let from = move_from(&crate::heaps::tile_heaps(), card_over)?;
    let scratch = scratch()?;
    let mut r = registry();
    let (mut moves, mut old, mut bytes, mut refused) = (Vec::new(), Vec::new(), 0, 0);
    'buffers: for e in r.buffers.values_mut().filter(|e| e.class == Class::Geometry && !e.dead) {
        let tiles = (e.chunk / TILE) as u32;
        for (&c, k) in &mut e.chunks {
            if bytes + e.chunk > MOVE_MOST {
                break 'buffers;
            }
            // Mapped and held: a chunk waiting for its mapping is mapped
            // where it is, an idle one goes by itself.
            if !k.mapped || k.users == 0 {
                continue;
            }
            let Some(&(_, free)) = from.iter().find(|&&(i, _)| i == k.tiles.number()) else { continue };
            // No fuller heap with room for this chunk: others may still
            // have one. Ending the look here had the same first chunk end
            // every look, and the moves stopped with 311 MB free in 48
            // chunk heaps.
            let Some(new) = crate::heaps::tiles_fuller(e.class.pool(), e.chunk, free) else {
                refused += 1;
                if refused >= MOVE_MOST_REFUSED {
                    break 'buffers;
                }
                continue;
            };
            moves.push(Op {
                resource: e.resource.clone(),
                tile: c * tiles,
                tiles,
                heap: Some((new.heap().clone(), (new.at() / TILE) as u32)),
            });
            old.push(std::mem::replace(&mut k.tiles, new));
            bytes += e.chunk;
        }
    }
    drop(r);
    if moves.is_empty() {
        return None;
    }
    MOVED[0].fetch_add(moves.len() as u64, Ordering::Relaxed);
    MOVED[1].fetch_add(bytes, Ordering::Relaxed);
    Some(Moves { moves, old, scratch })
}

/// (JLVI diag-dred) A mapping of a ray-tracing buffer's tiles, for `crate::rtdiag`'s report.
fn diag_tile_op(map: bool, e: &Entry, tile: u32, tiles: u32) {
    if !crate::rtdiag::on() || e.class == Class::Geometry {
        return;
    }
    // SAFETY: a plain query of a live buffer.
    let gpu = unsafe { e.resource.GetGPUVirtualAddress() };
    let class = if e.class == Class::Positions { "reserve des positions" } else { "memoire des structures" };
    crate::rtdiag::tile_op(map, class, gpu, tile, tiles);
}

/// (JLVI diag-dred) The reserved buffer the card address `va` lies in, and whether its chunk
/// there has memory and is mapped: for the report of a page fault. Not waited for if another
/// thread holds the buffers' lock.
pub(crate) fn describe(va: u64) -> Option<String> {
    let r = SPARSE.try_lock().ok()?;
    for e in r.buffers.values() {
        // SAFETY: a plain query of a live buffer.
        let gpu = unsafe { e.resource.GetGPUVirtualAddress() };
        if va < gpu || va >= gpu + e.width {
            continue;
        }
        let c = ((va - gpu) / e.chunk) as u32;
        let state = match e.chunks.get(&c) {
            None => "SANS MEMOIRE (non mappe)".to_owned(),
            Some(k) if k.mapped => format!("mappe, {} utilisateurs{}", k.users, if k.idle_at.is_some() { ", inactif" } else { "" }),
            Some(k) => format!("memoire prise, mappage PAS ENCORE ENVOYE, {} utilisateurs", k.users),
        };
        return Some(format!(
            "classe {:?}, tampon {gpu:#x}+{:#x}{}, morceau {c} ({:#x}+{:#x}) : {state}",
            e.class as u8,
            e.width,
            if e.dead { " (fini)" } else { "" },
            gpu + u64::from(c) * e.chunk,
            e.chunk
        ));
    }
    None
}

/// `ops` on `queue`: one `UpdateTileMappings` a buffer and heap (to NULL: a buffer),
/// with contiguous tile runs coalesced into fewer regions/ranges.
fn update(queue: &ID3D12CommandQueue, ops: &mut [Op]) {
    let group_key = |o: &Op| (o.resource.as_raw() as usize, o.heap.as_ref().map_or(0, |h| h.0.as_raw() as usize));
    ops.sort_by_key(|o| (group_key(o), o.tile));
    for group in ops.chunk_by(|a, b| group_key(a) == group_key(b)) {
        let runs = coalesce_runs(group.iter().map(|o| TileRun {
            tile: o.tile,
            tiles: o.tiles,
            heap_tile: o.heap.as_ref().map(|h| h.1),
        }));
        let coords: Vec<D3D12_TILED_RESOURCE_COORDINATE> =
            runs.iter().map(|r| D3D12_TILED_RESOURCE_COORDINATE { X: r.tile, Y: 0, Z: 0, Subresource: 0 }).collect();
        let sizes: Vec<D3D12_TILE_REGION_SIZE> =
            runs.iter().map(|r| D3D12_TILE_REGION_SIZE { NumTiles: r.tiles, UseBox: false.into(), ..Default::default() }).collect();
        let flag = if group[0].heap.is_some() { D3D12_TILE_RANGE_FLAG_NONE } else { D3D12_TILE_RANGE_FLAG_NULL };
        let flags: Vec<D3D12_TILE_RANGE_FLAGS> = vec![flag; runs.len()];
        let offsets: Vec<u32> = runs.iter().map(|r| r.heap_tile.unwrap_or(0)).collect();
        let counts: Vec<u32> = runs.iter().map(|r| r.tiles).collect();
        let n = runs.len() as u32;
        // SAFETY: our queue, a live reserved buffer and heap; arrays of `n` each; the regions lie
        // in the buffer and the heap ranges in the heap (pieces of it).
        unsafe {
            queue.UpdateTileMappings(
                &group[0].resource,
                n,
                Some(coords.as_ptr()),
                Some(sizes.as_ptr()),
                group[0].heap.as_ref().map(|h| &h.0),
                n,
                Some(flags.as_ptr()),
                Some(offsets.as_ptr()),
                Some(counts.as_ptr()),
                D3D12_TILE_MAPPING_FLAG_NONE,
            );
        }
    }
}

/// A class's counts for the ray-tracing report.
#[cfg(feature = "diagnostics")]
pub(crate) struct Counts {
    /// The device's tiled resources tier (0: none, or not asked yet).
    pub(crate) tier: i32,
    /// Reserved buffers alive, their bytes, bytes with memory (chunks taken or mapped), chunks
    /// mapped.
    pub(crate) buffers: u64,
    pub(crate) reserved: u64,
    pub(crate) held: u64,
    pub(crate) mapped: u64,
    /// Since the start: buffers made whole in place of reserved ones, spans refused for want
    /// of heap memory.
    pub(crate) whole: u64,
    pub(crate) refused: u64,
    /// Since the last report: chunks mapped, unmapped.
    pub(crate) maps: u64,
    pub(crate) unmaps: u64,
}

/// [`Counts`] of `class` (the report takes those since the last).
#[cfg(feature = "diagnostics")]
pub(crate) fn counts(class: Class) -> Counts {
    let i = class as usize;
    let get = |a: &[AtomicU64; CLASSES]| a[i].load(Ordering::Relaxed);
    Counts {
        tier: TIER.load(Ordering::Relaxed).max(0),
        buffers: get(&BUFFERS),
        reserved: get(&RESERVED),
        held: get(&HELD),
        mapped: get(&MAPPED),
        whole: get(&WHOLE),
        refused: get(&REFUSED),
        maps: MAPS[i].swap(0, Ordering::Relaxed),
        unmaps: UNMAPS[i].swap(0, Ordering::Relaxed),
    }
}

#[cfg(all(test, windows))]
pub(crate) mod idle_test {
    use super::*;
    use crate::host::Host;

    thread_local! {
        pub(super) static NOW: std::cell::Cell<Option<u64>> = const { std::cell::Cell::new(None) };
    }

    pub(crate) fn two_tiles(host: &Host) -> (Arc<Sparse>, Span, Span) {
        assert!(registry().buffers.is_empty(), "run the hardware test in isolation");
        let buffer = Sparse::new(2 * TILE, TILE, D3D12_RESOURCE_STATE_COMMON, Class::Geometry)
            .expect("reserved geometry needs tiled resources tier 2");
        // Seed the two pending chunks from a 4 MiB heap instead of opening
        // the normal 64/128 MiB geometry pool for this tiny fixture.
        {
            let mut r = registry();
            for c in 0..2 {
                let tiles = crate::heaps::tiles(
                    &host.device,
                    crate::heaps::Kind::CardTilesFixed,
                    Class::Geometry.pool(),
                    TILE,
                )
                .expect("back one geometry tile");
                r.buffers.get_mut(&buffer.id).unwrap().chunks.insert(
                    c,
                    Chunk { users: 0, tiles, mapped: false, idle_at: None, released: (0, 0) },
                );
                r.to_map.insert((buffer.id, c));
                HELD[Class::Geometry as usize].fetch_add(TILE, Ordering::Relaxed);
            }
        }
        let first = buffer.span(0, TILE).unwrap();
        let second = buffer.span(TILE, TILE).unwrap();
        send(host);
        (buffer, first, second)
    }

    pub(crate) fn unmap_first(host: &Host, buffer: &Sparse, first: Span) {
        drop(first);
        let deadline = NEXT_IDLE_US.load(Ordering::Acquire);
        {
            let r = registry();
            assert!(!URGENT.load(Ordering::Acquire));
            assert!(r.to_map.is_empty() && r.dead.is_empty());
            // (JLVI 0.5.2, A3) The pieces' chunks wait in their own queue ([`idle_queue`]); the
            // ray-tracing queue, whose unmapping `LARP_RT_DEFER_UNMAP` governs, stays empty.
            let queue = idle_queue(Class::Geometry);
            assert!(r.idle.iter().enumerate().all(|(q, idle)| q == queue || idle.is_empty()));
            assert_eq!(r.idle[queue].len(), 1);
            let (at, id, chunk) = r.idle[queue][0];
            assert_eq!((id, chunk), (buffer.id, 0));
            assert_eq!(deadline, at + idle_now(Class::Geometry));
        }
        // Inject only the next non-urgent send's clock sample on this thread.
        NOW.set(Some(deadline));
        send(host);
        assert_eq!(NOW.take(), None, "missed the idle-only path");
        let r = registry();
        let entry = &r.buffers[&buffer.id];
        assert!(!entry.dead && r.idle.iter().all(VecDeque::is_empty));
        assert_eq!(entry.chunks.len(), 1);
        assert!(entry.chunks[&1].mapped && entry.chunks[&1].users == 1);
    }
}

#[cfg(test)]
mod tests {
    use super::{TileRun, coalesce_runs};

    #[test]
    fn coalesce_contiguous_mapped_and_null_runs() {
        let null_runs = coalesce_runs([
            TileRun { tile: 0, tiles: 16, heap_tile: None },
            TileRun { tile: 16, tiles: 16, heap_tile: None },
            TileRun { tile: 48, tiles: 16, heap_tile: None },
            TileRun { tile: 64, tiles: 16, heap_tile: None },
        ]);
        assert_eq!(
            null_runs,
            vec![
                TileRun { tile: 0, tiles: 32, heap_tile: None },
                TileRun { tile: 48, tiles: 32, heap_tile: None },
            ]
        );

        let mapped_runs = coalesce_runs([
            TileRun { tile: 0, tiles: 16, heap_tile: Some(100) },
            TileRun { tile: 16, tiles: 16, heap_tile: Some(116) },
            // Resource contiguous, heap NOT contiguous -> must NOT merge
            TileRun { tile: 32, tiles: 16, heap_tile: Some(200) },
            TileRun { tile: 48, tiles: 16, heap_tile: Some(216) },
        ]);
        assert_eq!(
            mapped_runs,
            vec![
                TileRun { tile: 0, tiles: 32, heap_tile: Some(100) },
                TileRun { tile: 32, tiles: 32, heap_tile: Some(200) },
            ]
        );
    }
}

#[cfg(test)]
mod move_tests {
    use super::{Class, IDLE_TIGHT_US, IDLE_US, idle_us, move_from, span_chunks};

    #[test]
    fn chunks_move_only_out_of_emptier_heaps_while_the_chunk_heaps_hold_much_free() {
        const M: u64 = 1 << 20;
        // Too little free in all: nothing moves.
        assert_eq!(move_from(&[(0, 8 * M, 16 * M), (1, 2 * M, 16 * M)], false), None);
        // Enough free: the heaps at most three quarters taken, not an empty one.
        let heaps = [(0, 14 * M, 16 * M), (1, 2 * M, 16 * M), (2, 16 * M, 16 * M), (3, 8 * M, 16 * M), (4, 12 * M, 16 * M)];
        assert_eq!(move_from(&heaps, false), Some(vec![(0, 14 * M), (3, 8 * M), (4, 12 * M)]));
        // A quarter free at least, whatever the bytes.
        let full: Vec<_> = (0..40).map(|i| (i, M, 16 * M)).chain([(40, 12 * M, 16 * M)]).collect();
        assert_eq!(move_from(&full, false), None);
        // Near the card's target the slack alone decides: 32 heaps, 97 MB free.
        let near: Vec<_> = (0..32).map(|i| (i, if i < 8 { 9 * M } else { M + M / 32 }, 16 * M)).collect();
        assert_eq!(move_from(&near, false), None);
        assert_eq!(move_from(&near, true).map(|from| from.len()), Some(8));
    }

    /// The pieces' empty chunks go sooner while the card is past its target; (JLVI 0.5.2, A3)
    /// ray tracing's always wait their 2 s.
    #[test]
    fn empty_chunks_go_sooner_while_the_card_is_past_its_target() {
        assert_eq!(idle_us(Class::Geometry, false), IDLE_US);
        assert_eq!(idle_us(Class::Geometry, true), IDLE_TIGHT_US);
        for rt in [Class::Structures, Class::Positions] {
            assert_eq!(idle_us(rt, false), IDLE_US);
            assert_eq!(idle_us(rt, true), IDLE_US, "ray tracing's chunks wait their 2 s past the target too");
        }
        assert!(IDLE_TIGHT_US < IDLE_US && IDLE_TIGHT_US >= 100_000);
    }

    /// (JLVI.) `LARP_GEOMETRY_CHUNK_HEAPS` off (the default): no chunk moves, and an empty
    /// chunk waits its 2 s past the card's target too, as before.
    #[test]
    fn nothing_moves_and_chunks_idle_as_before_unless_asked_for() {
        assert!(!crate::perf_flags::geometry_chunk_heaps());
        super::set_tight(true);
        for class in [Class::Geometry, Class::Structures, Class::Positions] {
            assert_eq!(super::idle_now(class), IDLE_US);
        }
        super::set_tight(false);
        assert!(super::moves().is_none());
    }

    /// (JLVI 0.5.2, A3.) Ray tracing's idle chunks and the pieces' wait in queues of their own:
    /// the earliest due of either is when the next send looks.
    #[test]
    fn the_idle_queues_are_one_a_class_and_the_earliest_due_leads() {
        use super::{IDLE_QUEUES, idle_queue, next_idle};
        use std::collections::VecDeque;
        assert_eq!(idle_queue(Class::Structures), idle_queue(Class::Positions));
        assert_ne!(idle_queue(Class::Structures), idle_queue(Class::Geometry));
        assert!(idle_queue(Class::Geometry) < IDLE_QUEUES && idle_queue(Class::Structures) < IDLE_QUEUES);
        let mut idle: [VecDeque<(u64, u64, u32)>; IDLE_QUEUES] = [VecDeque::new(), VecDeque::new()];
        assert_eq!(next_idle(&idle), u64::MAX);
        idle[idle_queue(Class::Structures)].push_back((1_000, 7, 0));
        assert_eq!(next_idle(&idle), 1_000 + IDLE_US);
        // A piece's chunk due earlier leads, though queued after ray tracing's.
        idle[idle_queue(Class::Geometry)].push_back((500, 9, 3));
        assert_eq!(next_idle(&idle), 500 + IDLE_US);
        idle[idle_queue(Class::Geometry)].clear();
        idle[idle_queue(Class::Geometry)].push_back((5_000, 9, 3));
        assert_eq!(next_idle(&idle), 1_000 + IDLE_US);
    }

    /// (JLVI, `LARP_RT_DEFER_UNMAP`.) Unset or empty: the default ([`super::DEFER_DEFAULT`],
    /// `jamais` since JLVI 0.5.2); `0` gives the old behaviour back; `1` waits for the fence and
    /// [`super::DEFER_FRAMES`] frames, a number from 2 for that many; `jamais` keeps the chunks.
    #[test]
    fn the_deferred_unmapping_follows_the_variable_else_the_default() {
        use super::{DEFER_DEFAULT, DEFER_FRAMES, Defer, defer_of};
        // The variable chooses nothing: the default.
        assert_eq!(defer_of(None), None);
        assert_eq!(defer_of(Some("")), None);
        assert_eq!(defer_of(Some("  ")), None);
        for off in ["0", " off ", "OFF", "non", "false", "no"] {
            assert_eq!(defer_of(Some(off)), Some(Defer::Off), "{off}");
        }
        for on in ["1", "oui", "on", " 1 "] {
            assert_eq!(defer_of(Some(on)), Some(Defer::After { frames: DEFER_FRAMES }), "{on}");
        }
        assert_eq!(defer_of(Some("8")), Some(Defer::After { frames: 8 }));
        assert_eq!(defer_of(Some("jamais")), Some(Defer::Never));
        assert_eq!(defer_of(Some(" Jamais ")), Some(Defer::Never));
        assert_eq!(defer_of(Some("NEVER")), Some(Defer::Never));
        // (JLVI 0.5.2, 13/12/2026) `jamais` by default: `1` was tried and lost the card.
        assert_eq!(DEFER_DEFAULT, Defer::Never);
    }

    /// (JLVI 0.5.2.) Without the variable this run reads the default; with it, the variable
    /// (the test runs inherit no `LARP_RT_DEFER_UNMAP` unless one is set by hand).
    #[test]
    fn the_mode_read_is_the_default_without_the_variable() {
        let (mode, value) = super::defer_read();
        match std::env::var("LARP_RT_DEFER_UNMAP").ok().as_deref().and_then(|v| super::defer_of(Some(v))) {
            None => {
                assert_eq!(*mode, super::DEFER_DEFAULT);
                assert!(value.is_none());
            }
            Some(asked) => {
                assert_eq!(*mode, asked);
                assert!(value.is_some());
            }
        }
        assert_eq!(super::defer(), *mode);
    }

    /// (JLVI, `LARP_RT_DEFER_UNMAP`.) A ray-tracing chunk goes once every submission started at
    /// its release has finished and its frames have passed; off, at once (as before).
    #[test]
    fn a_ray_tracing_chunk_waits_for_the_fence_and_its_frames() {
        use super::{DEFER_FRAMES, Defer};
        let on = Defer::After { frames: 4 };
        assert!(Defer::Off.ready((10, 100), 0, 0));
        assert!(!on.ready((10, 100), 9, 1000));
        assert!(!on.ready((10, 100), 10, 103));
        assert!(on.ready((10, 100), 10, 104));
        assert!(on.ready((10, 100), 12, 200));
        assert!(!Defer::Never.ready((10, 100), 9, 1000));
        assert!(Defer::Never.ready((10, 100), 10, 100 + DEFER_FRAMES));
        assert!(super::Class::Structures.rt() && super::Class::Positions.rt() && !super::Class::Geometry.rt());
    }

    /// (JLVI 0.5.2, A2, vodka 0.7.0.) Every unmapping goes behind the copies already sent, of
    /// whatever buffer; new mappings only in a batch touching the pieces' buffers (larp-amd
    /// be97eb5); `LARP_TILES_AFTER_COPIES=0` leaves both out.
    #[test]
    fn every_unmapping_goes_behind_the_copies_sent() {
        use super::behind_copies_first;
        // (after_copies, unmaps, maps, geometry_any)
        assert!(behind_copies_first(true, true, false, false), "ray tracing's unmappings alone");
        assert!(behind_copies_first(true, true, true, false));
        assert!(behind_copies_first(true, true, false, true));
        assert!(behind_copies_first(true, false, true, true), "the pieces' new mappings, as before");
        assert!(!behind_copies_first(true, false, true, false), "ray tracing's new mappings alone");
        assert!(!behind_copies_first(true, false, false, true));
        for unmaps in [false, true] {
            for maps in [false, true] {
                for geometry_any in [false, true] {
                    assert!(!behind_copies_first(false, unmaps, maps, geometry_any));
                }
            }
        }
    }

    /// (JLVI 0.5.2, A2, vodka 0.7.0.) The tiles' fence the copy queue waits for is signalled
    /// after the pieces' mappings, as before, and after their idle chunks mapped to NULL with
    /// `LARP_TILES_AFTER_COPIES` on.
    #[test]
    fn the_tiles_fence_follows_idle_unmappings_of_the_pieces_too() {
        use super::tiles_fence_after;
        // (after_copies, geometry mapped, idle geometry unmapped)
        assert!(tiles_fence_after(true, true, false));
        assert!(tiles_fence_after(false, true, false));
        assert!(tiles_fence_after(true, false, true));
        assert!(!tiles_fence_after(false, false, true));
        assert!(!tiles_fence_after(true, false, false));
    }

    #[test]
    fn a_span_names_the_chunks_its_bytes_touch() {
        assert_eq!(span_chunks(16, 4, 3, 0), Some((0, 0)));
        assert_eq!(span_chunks(16, 4, 3, 2), Some((0, 1)));
        assert_eq!(span_chunks(16, 4, 12, 100), Some((3, 3)));
        assert_eq!(span_chunks(16, 4, 16, 1), None);
    }
}
