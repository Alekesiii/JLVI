//! Host buffers cut from heaps of ours, for the buffers a frame makes and
//! lets go.
//!
//! A committed buffer is an allocation of the graphics kernel's on
//! Microsoft's runtime (`crate::made`): made and freed every frame by the
//! hundred, they keep the card at paging work. A placed buffer is a piece of
//! a heap that stays: making one maps nothing, and letting it go gives its
//! piece back for the next. vkd3d-proton cuts its buffers so by itself.
//!
//! A piece is whole multiples of 64 KiB, the alignment D3D12 places a
//! buffer on; it is given back when the host destroys the buffer, by a
//! private-data object of the buffer's that the host releases then (as
//! `crate::host`'s `Gone`). The layer lets a buffer go only once the
//! submissions that name it have finished (`crate::host::retire`, a list's
//! reset), so a piece is never taken again while the card may use it.
//!
//! What a piece holds when it is taken again is what the buffer before it
//! held: a committed buffer starts zeroed, a placed one does not. So only
//! buffers whose taker writes every byte it reads later are cut here: upload
//! memory the CPU fills, read-back buffers a copy fills, ray tracing's
//! structures, scratch, decoded inputs, instance arrays and compacted sizes
//! (zeroed by their maker), and a list's indirect arguments. Host copies of
//! title memory, which are read where nothing was written, stay committed
//! (the fed graphics heap's is placed over a heap of its own, new and
//! zeroed: `Host::uav_buffer_in_heap`).
//!
//! A piece may also be taken with no buffer in it ([`Tiles`]): the memory
//! that tiles of a reserved buffer are mapped to, ray tracing's structure
//! memory and positions' pool (`crate::sparse`), whose takers write every
//! byte before it is read too. Those two never move and lie in small card
//! heaps of their own ([`Kind::CardTilesFixed`], [`FIXED_TILE_HEAP`]).
//!
//! **Heaps go back.** A piece is taken from the fullest heap that has room
//! for it, so that pieces gather in few heaps and the others empty. A heap
//! with every piece free is released, but for one spare of each kind kept
//! empty for the next buffers (uploads keep a bounded burst reserve): made and let go every frame, they would
//! otherwise make and release a heap at the boundary. When memory use
//! reaches the target on a tight-budget card, the sweep can release each
//! idle card spare. Past the budget, it shortens the wait on any card.
//! A heap's number stays
//! its own while it lives (pieces name it); a released
//! one's number is taken by the next heap made. Releasing is safe once every
//! piece is free: a buffer's piece is given back when the host destroys the
//! buffer, and a [`Tiles`] only once no tile is mapped to it and no
//! submission may use it.
//!
//! **Locks.** Each kind in `POOLS` protects its own heaps and free pieces.
//! The driver call that makes a heap is made outside the pool lock; the heap is
//! installed under the lock afterwards, its number looked for again there
//! ([`take`]). A heap is released after the lock is let go ([`put_back`]).

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::core::{GUID, HRESULT, IUnknown, Interface};

/// A heap's size ([`heap_size_of`]), and the largest buffer cut from one
/// (larger ones are committed, as before).
///
/// A heap of the card's memory is [`HEAP_TIGHT`] on a budget under
/// [`HEAP_TIGHT_UNDER`] (an 8 GB card): the size of the largest buffer, so
/// less memory lies free and unused in heaps that are partly taken, and an
/// empty spare holds less. (JLVI : porté de MiniXS 8aec7e9 puis 429399a.)
/// Every other heap is [`heap_size`]: [`HEAP_LARGE`], or [`SMALL_CARD_HEAP`]
/// on a card under [`SMALL_CARD`] (vodka 0.6.0, LarpCity PR #5691); the
/// card's takes the smaller of the two rules.
const HEAP_LARGE: u64 = 128 << 20;
const HEAP_TIGHT: u64 = 32 << 20;
const HEAP_TIGHT_UNDER: u64 = 9 << 30;
const MOST: u64 = 32 << 20;

/// The size of a heap of `kind` on a card with this budget (`None`: no
/// figures, or a budget of 0).
fn choose_heap_size(kind: Kind, budget: Option<u64>) -> u64 {
    match budget {
        Some(b) if kind == Kind::Card && b > 0 && b < HEAP_TIGHT_UNDER => HEAP_TIGHT,
        _ => HEAP_LARGE,
    }
}

/// The size [`choose_heap_size`] gives the card's buffer heaps (JLVI L6).
/// It is chosen at the first figures there are (`crate::cardmem::figures`),
/// said once in the log and kept for the run; until there are figures it is
/// [`HEAP_LARGE`], not kept. Each heap keeps its own size ([`Heap::size`]),
/// so heaps made before the choice live on as they are. [`heap_size_of`]
/// takes the smaller of this and [`heap_size`].
fn card_heap_size() -> u64 {
    static CARD: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    if let Some(&size) = CARD.get() {
        return size;
    }
    let Some(f) = crate::cardmem::figures() else { return HEAP_LARGE };
    *CARD.get_or_init(|| {
        let size = choose_heap_size(Kind::Card, Some(f.budget));
        tracing::info!(
            heap_mb = size >> 20,
            budget_mb = f.budget >> 20,
            "placed buffers: card heap block size selected"
        );
        size
    })
}
/// What a buffer is placed on (`D3D12_DEFAULT_RESOURCE_PLACEMENT_ALIGNMENT`).
const STEP: u64 = 64 << 10;
/// Let buffers made every frame keep reusing the spare under pressure.
const SPARE_IDLE_MS: u64 = 5_000;
/// VGLALALA's vodka-rdna 9cd83d07: one sweep interval past the budget.
const OVER_BUDGET_IDLE_MS: u64 = 1_000;

/// A heap's size for [`Kind::CardTilesFixed`]. Port of the standalone
/// fixed-heap sizing of LarpCity PR #5692 (commit `15e0c686`), without the
/// PR's chunk moves. Its chunks are the ray tracing structures' single
/// tiles (`crate::rt` `BLOCK_CHUNK`, 64 KiB) and the positions' pool's
/// 1 MiB (`crate::rt` `POOL_CHUNK`), let go in no order and never moved, so
/// a heap goes back only once its last chunk does. Among the frame's
/// buffers in the card's [`HEAP_LARGE`]s they kept those from emptying; in heaps
/// of 16 MiB of their own a 6 GB card still kept 13 of them with 125-145 MB
/// free after the world loaded. In 4 MiB heaps: 39 heaps holding 15-38 MB
/// free, about 90 MB back to the texture streamer, fps unchanged (#5692).
pub(crate) const FIXED_TILE_HEAP: u64 = 4 << 20;

/// Where a buffer's memory is and how it is reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub(crate) enum Kind {
    /// The card's memory; shaders may write it.
    Card = 0,
    /// Upload memory, mapped for writing.
    Upload = 1,
    /// Read-back memory.
    ReadBack = 2,
    /// System memory the CPU maps (write-back) and shaders read and write
    /// (`Host::shared_buffer`'s).
    Shared = 3,
    /// The card's memory for [`Tiles`] of chunks that never move: ray
    /// tracing's structures and positions' pool (`crate::sparse`), in heaps
    /// of [`FIXED_TILE_HEAP`] apart from the buffers a frame makes (LarpCity
    /// #5692). Chosen by [`tiles`] only; callers ask for [`Kind::Card`].
    CardTilesFixed = 4,
    /// The card's memory for [`Tiles`] of the streamed geometry's reserved
    /// buffers (`crate::pieces` chunks), in heaps of [`TILE_HEAP`] apart
    /// from the buffers a frame makes and lets go. In the card's heaps with
    /// them, a 6 GB card's chunks given back sat among frame buffers that
    /// kept every heap in use: 500-700 MB free in the layer's heaps with the
    /// card past its budget. Chunks of one size in heaps of their own fill
    /// the fullest first and empty the rest (LarpCity #5692, `9f0a1e6f`).
    /// Chosen by [`tiles`] only; callers ask for [`Kind::Card`].
    CardTiles = 5,
}

/// How many [`Kind`]s there are.
const KINDS: usize = 6;

/// A heap's size for [`Kind::CardTiles`]: sixteen of the geometry's 1 MiB
/// chunks. Chunks are let go in no order a heap can follow and none moves,
/// so a heap goes back only once its last chunk does; at 64 MiB a 6 GB card
/// held 17 such heaps with 360-540 MB of them free.
const TILE_HEAP: u64 = 16 << 20;
const CARD_KINDS: [Kind; 2] = [Kind::Card, Kind::CardTilesFixed];

/// A heap's size on a card with under [`SMALL_CARD`] of its own memory. A
/// heap goes back only when every piece of it is free, and the buffers a
/// frame makes come and go a few megabytes at a time: half the size lets a
/// heap empty sooner, and the spare kept empty is half as large.
/// (LarpCity PR #5691.)
const SMALL_CARD_HEAP: u64 = 64 << 20;
const SMALL_CARD: u64 = 10 << 30;

/// The heap size for a card of `dedicated` bytes of its own memory (0:
/// unknown).
/// (LarpCity PR #5691.)
fn heap_size_for(dedicated: u64) -> u64 {
    if dedicated != 0 && dedicated < SMALL_CARD { SMALL_CARD_HEAP } else { HEAP_LARGE }
}

/// The heaps' size for the run, by the adapter's memory at the first heap.
/// (LarpCity PR #5691.)
fn heap_size() -> u64 {
    static SIZE: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    if let Some(&size) = SIZE.get() {
        return size;
    }
    // Before the host is made the default, not kept: each heap keeps its own size.
    let Some(host) = crate::host::host() else { return HEAP_LARGE };
    *SIZE.get_or_init(|| heap_size_for(host.adapter_memory()))
}

// Isolate the buffer part of iguessrob's LarpCity #4574, following Fr4nzz's
// #5100. Preserve MOST even with a 32 MiB heap so the same buffers stay
// placed in both runs. Smaller heaps could not fit the largest piece.
fn card_heap_override(raw: &str) -> Option<u64> {
    match raw.trim() {
        "32" => Some(32 << 20),
        "64" => Some(64 << 20),
        "128" => Some(128 << 20),
        _ => None,
    }
}

/// The size of a new heap of `kind`: [`FIXED_TILE_HEAP`] for tiles that
/// never move (#5692); [`TILE_HEAP`] for the geometry's chunk heaps (vodka PR
/// #945, `LARP_GEOMETRY_CHUNK_HEAPS`); for the card's buffers `card` (vodka
/// v0.7.1's `LARP_CARD_HEAP_MB`) if given, else `automatic()`; else
/// `automatic()`.
fn selected_heap_size(kind: Kind, automatic: impl FnOnce() -> u64, card: Option<u64>) -> u64 {
    match kind {
        Kind::CardTilesFixed => FIXED_TILE_HEAP,
        Kind::CardTiles => TILE_HEAP,
        Kind::Card => card.unwrap_or_else(automatic),
        Kind::Upload | Kind::ReadBack | Kind::Shared => automatic(),
    }
}

/// The size of a new heap of `kind` ([`selected_heap_size`]): without
/// `LARP_CARD_HEAP_MB`, the card's buffers take the smaller of JLVI L6's
/// ([`card_heap_size`]: [`HEAP_TIGHT`] on a budget under
/// [`HEAP_TIGHT_UNDER`]) and [`heap_size`]; every other kind but the tiles'
/// takes [`heap_size`] (smaller on a card under [`SMALL_CARD`], #5691).
fn heap_size_of(kind: Kind) -> u64 {
    static CARD: std::sync::OnceLock<Option<u64>> = std::sync::OnceLock::new();
    let card = if kind == Kind::Card {
        *CARD.get_or_init(|| {
            let raw = std::env::var("LARP_CARD_HEAP_MB").ok()?;
            let size = card_heap_override(&raw);
            if let Some(bytes) = size {
                tracing::info!("card buffer heap override: {} MiB", bytes >> 20);
            } else {
                tracing::warn!("LARP_CARD_HEAP_MB expects 32, 64 or 128, using automatic sizing");
            }
            size
        })
    } else {
        None
    };
    let automatic = || if kind == Kind::Card { card_heap_size().min(heap_size()) } else { heap_size() };
    selected_heap_size(kind, automatic, card)
}

/// The residency tier of a new heap of `kind` (`crate::residency_tiers`, on unless
/// `LARP_RESIDENCY_PRIORITY=0` (JLVI 0.6.2); larpcity #1450 via MiniXS v2.2.0-rc.6):
/// the card's buffers and the tiles that never move (ray tracing's structures
/// and positions) at HIGH; the streamed geometry's chunks left at NORMAL, as
/// streamed textures are (MiniXS puts every card heap but [`Kind::Card`] at LOW);
/// upload, read-back and shared memory at LOW.
fn residency_tier(kind: Kind) -> Option<crate::residency_tiers::Priority> {
    use crate::residency_tiers::Priority;
    match kind {
        Kind::Card | Kind::CardTilesFixed => Some(Priority::Critical),
        Kind::CardTiles => None,
        Kind::Upload | Kind::ReadBack | Kind::Shared => Some(Priority::Low),
    }
}

impl Kind {
    /// Where its heaps lie, for `crate::hostmem`.
    fn place(self) -> crate::hostmem::Place {
        if self.on_card() { crate::hostmem::Place::Card } else { crate::hostmem::Place::Pc }
    }

    /// Whether its heaps are in the card's own memory.
    fn on_card(self) -> bool {
        matches!(self, Kind::Card | Kind::CardTilesFixed | Kind::CardTiles)
    }
}

struct Heap<H = ID3D12Heap> {
    heap: H,
    /// Its size ([`heap_size_of`] its kind).
    size: u64,
    /// Free pieces: offset to length, none touching another.
    free: BTreeMap<u64, u64>,
    /// Their bytes.
    free_bytes: u64,
    /// When a DEFAULT or upload heap became completely free, cleared on reuse.
    empty_since: Option<u64>,
}

impl<H> Heap<H> {
    fn first_fit(&self, len: u64) -> Option<(u64, u64)> {
        if self.free_bytes < len {
            return None;
        }
        self.free.iter().find(|&(_, &n)| n >= len).map(|(&at, &n)| (at, n))
    }

    fn cut(&mut self, at: u64, n: u64, len: u64) {
        self.free.remove(&at);
        if n > len {
            self.free.insert(at + len, n - len);
        }
        self.free_bytes -= len;
        self.empty_since = None;
    }

    fn give_back(&mut self, mut at: u64, mut len: u64) {
        self.free_bytes += len;
        if let Some((&before, &n)) = self.free.range(..at).next_back()
            && before + n == at
        {
            self.free.remove(&before);
            at = before;
            len += n;
        }
        if let Some(&n) = self.free.get(&(at + len)) {
            self.free.remove(&(at + len));
            len += n;
        }
        self.free.insert(at, len);
    }

    fn empty(&self) -> bool {
        self.free_bytes == self.size
    }
}

struct Pool<T = ID3D12Heap> {
    /// By number; `None`: released, the number free for the next heap made.
    heaps: Vec<Option<Heap<T>>>,
    /// Whether heaps of this kind may be made ([`Growth`], vodka 0.6.1). It
    /// replaces JLVI's port of larpcity f6c29944 (#4620, `HeapCreation`), to
    /// the same effect: out of memory pauses the kind, any other failure
    /// refuses it for good; one creation at a time per kind (`GROWTH`).
    growth: Growth,
}

/// How long growth of a kind pauses after out of memory, in milliseconds.
const HEAP_RETRY_MS: u64 = 1_000;

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
enum Growth {
    #[default]
    Ready,
    RetryAfter(u64),
    Unsupported,
}

impl Growth {
    fn allowed(self, now: u64) -> bool {
        match self {
            Self::Ready => true,
            Self::RetryAfter(deadline) => now >= deadline,
            Self::Unsupported => false,
        }
    }

    fn failed(self, error: Option<HRESULT>, now: u64) -> Self {
        if self != Self::Unsupported && error == Some(HRESULT(crate::object::E_OUTOFMEMORY)) {
            Self::RetryAfter(now.saturating_add(HEAP_RETRY_MS))
        } else {
            Self::Unsupported
        }
    }

    /// A heap of the kind made for a buffer: a pause after out of memory is
    /// over; a kind refused for good stays refused.
    fn succeeded(self) -> Self {
        match self {
            Self::RetryAfter(_) => Self::Ready,
            other => other,
        }
    }
}

// SAFETY: D3D12 heaps are free-threaded.
unsafe impl Send for Pool {}

impl<T: Clone> Pool<T> {
    /// A piece of `len` bytes of a heap there is: the heap, its number and the
    /// offset, from the fullest heap with a free piece that long, first fit
    /// within it. Looked for before growth is asked, so a piece given back is
    /// taken even while growth of the kind pauses.
    fn fit(&mut self, len: u64) -> Option<(T, usize, u64)> {
        let (_, i, at, n) = self
            .heaps
            .iter()
            .enumerate()
            .filter_map(|(i, h)| {
                let h = h.as_ref()?;
                let (at, n) = h.first_fit(len)?;
                Some((h.free_bytes, i, at, n))
            })
            .min_by_key(|&(free, ..)| free)?;
        let h = self.heaps[i].as_mut()?;
        h.cut(at, n, len);
        Some((h.heap.clone(), i, at))
    }
}
static POOLS: [Mutex<Pool>; KINDS] =
    [const { Mutex::new(Pool { heaps: Vec::new(), growth: Growth::Ready }) }; KINDS];

/// Buffers placed, buffers given back, pieces lost (a buffer that took no
/// private data), heaps released.
static COUNT: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

fn pool(kind: Kind) -> std::sync::MutexGuard<'static, Pool> {
    POOLS[kind as usize].lock().unwrap_or_else(|e| e.into_inner())
}

// Adapted from iPixzl/larp's upload burst handling. Keep VODKA's
// five independent heap kinds, variable sizes and card pressure policy.
static GROWTH: [Mutex<()>; KINDS] = [const { Mutex::new(()) }; KINDS];
// Foreground uploads and the speculative worker share one bounded gate.
// It is independent of the texture arena, which itself needs upload heaps.
// (vodka 0.7.0, #677; JLVI 0.5.3, lot B: only with `LARP_UPLOAD_GROWTH_GATE`,
// `crate::perf_ports::upload_growth_gate`, in place of `GROWTH`'s upload lock.)
static UPLOAD_GROWTH: crate::refill::Refill = crate::refill::Refill::new();
const UPLOAD_WAIT: std::time::Duration = std::time::Duration::from_secs(2);
const UPLOAD_LIMIT: usize = 8;
const UPLOAD_IDLE_MS: u64 = 10_000;
// Publish the entire reserve policy at once to growth and return paths.
static UPLOAD_SPARES: AtomicUsize = AtomicUsize::new(UPLOAD_LIMIT);
static LOW_RAM: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn low_ram() -> bool {
    LOW_RAM.load(Ordering::Relaxed)
}

// Adapted from JamesCicada's #1675. The arena and upload reserve share
// one sample and stay lean until both commit and physical RAM recover.
fn ram_pressure(previous: bool, headroom: Option<(u64, u64)>) -> bool {
    let Some((commit, physical)) = headroom else { return previous };
    commit.min(physical) < if previous { 3 << 30 } else { 2 << 30 }
}

fn upload_spares(ram: bool, headroom: Option<(u64, u64)>, video: Option<[u64; 4]>, previous: usize) -> usize {
    if video.is_some_and(|[_, _, budget, used]| budget > 0 && used > budget / 4 * 3) {
        return 0; // Preserve the shared video memory budget guard.
    }
    if !ram {
        return UPLOAD_LIMIT;
    }
    // Match the pipeline workers' critical floor. A failed sample must
    // not relax an existing critical limit.
    headroom.map_or(previous.min(1), |(commit, physical)| usize::from(commit.min(physical) >= 1 << 30))
}

fn upload_growth_allowed() -> bool {
    UPLOAD_SPARES.load(Ordering::Relaxed) == UPLOAD_LIMIT
}

fn needs_room(pool: &Pool) -> bool {
    if pool.growth != Growth::Ready || !upload_growth_allowed() {
        return false;
    }
    let mut chunks = 0u64;
    for h in pool.heaps.iter().flatten() {
        if h.free_bytes < MOST {
            continue;
        }
        for &n in h.free.values() {
            chunks += n / MOST;
            if chunks >= 2 {
                return false;
            }
        }
    }
    true
}

fn should_prefill_upload(one: bool, kind: Kind, pool: &Pool) -> bool {
    one && kind == Kind::Upload && needs_room(pool)
}

fn request_growth(device: &ID3D12Device) {
    use std::sync::{OnceLock, mpsc};
    static WORKER: OnceLock<Option<mpsc::SyncSender<()>>> = OnceLock::new();
    let worker = WORKER.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel(1);
        let device = device.clone();
        let work = move || {
            while rx.recv().is_ok() {
                // (JLVI 0.5.3, lot B) With the gate (vodka 0.7.0, #677), a creation that
                // holds it past `UPLOAD_WAIT` skips this speculative one; else `GROWTH`'s lock.
                let gated = crate::perf_ports::upload_growth_gate();
                let _gate = if gated {
                    let Some(permit) = UPLOAD_GROWTH.begin(UPLOAD_WAIT) else { continue };
                    Some(permit)
                } else {
                    None
                };
                let _growth = (!gated).then(|| GROWTH[Kind::Upload as usize].lock().unwrap_or_else(|e| e.into_inner()));
                let needed = needs_room(&pool(Kind::Upload));
                if needed {
                    let _ = grow(&device, Kind::Upload, 0);
                }
            }
        };
        std::thread::Builder::new().name("larp-upload-heaps".into()).spawn(work).ok().map(|_| tx)
    });
    if let Some(tx) = worker {
        let _ = tx.try_send(());
    }
}

fn trim_upload(empty: usize, since: Option<u64>, now: u64, limit: usize, newest: bool) -> bool {
    match limit {
        0 => true,
        1 => !newest || since.is_none_or(|t| now.saturating_sub(t) >= UPLOAD_IDLE_MS),
        _ => empty > 2 && since.is_some_and(|t| now.saturating_sub(t) >= UPLOAD_IDLE_MS),
    }
}

/// Trim one cold spare per tick. Under moderate RAM pressure only the
/// newest warm spare survives, and under critical pressure none do.
/// Freeing a heap can enter the driver, so release after unlocking the table.
pub(crate) fn second() {
    let headroom = crate::pipeline::avail_memory_headroom();
    let ram = ram_pressure(low_ram(), headroom);
    LOW_RAM.store(ram, Ordering::Relaxed);
    if ram {
        crate::pager::reclaim_kept();
    }
    let video = crate::host::host().and_then(|h| h.video_memory());
    let limit = upload_spares(ram, headroom, video, UPLOAD_SPARES.load(Ordering::Relaxed));
    UPLOAD_SPARES.store(limit, Ordering::Relaxed);
    crate::detile_gpu::trim_idle();
    let pressure = limit < UPLOAD_LIMIT;
    if !pressure && !crate::perf_flags::upload_heap_retain() {
        return;
    }
    let now = crate::host::now_ms();
    let mut retired = Vec::new();
    {
        let mut pool = pool(Kind::Upload);
        let empties = pool.heaps.iter().enumerate().filter_map(|(i, h)| {
            h.as_ref().filter(|h| h.empty()).map(|h| (i, h.empty_since))
        });
        let empty = empties.clone().count();
        let newest = empties.max_by_key(|&(_, since)| since).map(|(i, _)| i);
        for (i, slot) in pool.heaps.iter_mut().enumerate() {
            if slot.as_ref().is_some_and(|h| h.empty() && trim_upload(empty, h.empty_since, now, limit, newest == Some(i))) {
                if let Some(heap) = slot.take() {
                    retired.push((Kind::Upload, heap));
                }
                if !pressure {
                    break;
                }
            }
        }
    }
    if !retired.is_empty() {
        retire_heaps(retired);
    }
}

// Charge the entire batch, including the one in the driver, until destruction
// finishes. A queue slot alone can hold several 128 MiB heaps.
const MAX_DEFERRED_BYTES: u64 = 256 << 20;

struct DeferredBytes<'a> {
    pending: &'a AtomicU64,
    bytes: u64,
}

fn reserve_release(
    pending: &AtomicU64,
    bytes: u64,
    upload_limit: usize,
    card: Option<crate::cardmem::Figures>,
) -> Option<DeferredBytes<'_>> {
    if upload_limit < UPLOAD_LIMIT || card.is_some_and(|f| f.budget != 0 && f.used >= f.target()) {
        return None;
    }
    pending.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |used| {
        used.checked_add(bytes).filter(|&total| total <= MAX_DEFERRED_BYTES)
    }).ok()?;
    Some(DeferredBytes { pending, bytes })
}

impl Drop for DeferredBytes<'_> {
    fn drop(&mut self) {
        self.pending.fetch_sub(self.bytes, Ordering::Relaxed);
    }
}

struct ReleaseBatch {
    heaps: Vec<(Kind, Heap)>,
    reservation: Option<DeferredBytes<'static>>,
}

impl Drop for ReleaseBatch {
    fn drop(&mut self) {
        for (kind, heap) in self.heaps.drain(..) {
            release(kind, Some(heap));
        }
        // The reservation drops after every driver release, including on
        // worker startup failure, queue overflow or disconnection.
    }
}

/// WDDM destruction can block a translator for tens of milliseconds. Defer
/// only while there is headroom. Every fallback drops the batch off-lock.
fn retire_heaps(heaps: Vec<(Kind, Heap)>) {
    use std::sync::{OnceLock, mpsc};
    const REAPER_QUEUE: usize = 8;
    static REAPER: OnceLock<Option<mpsc::SyncSender<ReleaseBatch>>> = OnceLock::new();
    static PENDING: AtomicU64 = AtomicU64::new(0);
    let bytes = heaps.iter().map(|(_, heap)| heap.size).sum();
    let reservation = reserve_release(&PENDING, bytes, UPLOAD_SPARES.load(Ordering::Relaxed), crate::cardmem::figures());
    let batch = ReleaseBatch { heaps, reservation };
    if batch.reservation.is_none() {
        return;
    }
    let worker = REAPER.get_or_init(|| {
        let (tx, rx) = mpsc::sync_channel(REAPER_QUEUE);
        std::thread::Builder::new().name("larp-heap-release".into()).spawn(move || {
            // SAFETY: lowers only this background reaper thread's priority so
            // WDDM teardown never preempts title or list-translator threads.
            unsafe {
                use windows::Win32::System::Threading::{
                    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL,
                };
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL);
            }
            rx.into_iter().for_each(drop);
        }).ok().map(|_| tx)
    });
    if let Some(tx) = worker {
        let _ = tx.try_send(batch);
    }
}

/// A piece of `len` bytes of a heap of `kind`: the heap, its number and the
/// offset. Taken from the fullest heap with a free piece that long (module
/// comment, "Heaps go back"), first fit within it; a heap is made when none
/// has room.
///
/// `POOLS` protects the table only: the heap is made outside the pool lock, so
/// that a creation (a driver call of 32 or 128 MiB) never holds up the buffers the
/// host gives back ([`put_back`]) or another take that finds room. The made
/// heap is then installed under the lock, in a free number looked for again
/// (one may have been released meanwhile), with its first piece cut from it.
/// A heap is in `POOLS` only once installed, so nothing cuts from it or
/// releases it before. Only misses serialize, and only within the same kind.
/// Out of memory pauses growth of that kind ([`Growth`]); a piece given back
/// meanwhile is still taken ([`Pool::fit`]).
#[track_caller]
fn take(device: &ID3D12Device, kind: Kind, len: u64) -> Option<(ID3D12Heap, usize, u64)> {
    let one = crate::perf_flags::heap_grow_one();
    // (JLVI 0.5.3, lot B) vodka 0.7.0's take, through the upload gate (#677).
    if crate::perf_ports::upload_growth_gate() {
        return take_gated(device, kind, len, one);
    }
    let mut growth = None;
    loop {
        let mut pool = pool(kind);
        if let Some(result) = pool.fit(len) {
            let ahead = one && kind == Kind::Upload && len >= MOST / 2 && needs_room(&pool);
            drop(pool);
            if ahead {
                request_growth(device);
            }
            return Some(result);
        }
        if pool.growth != Growth::Ready && !pool.growth.allowed(crate::host::now_ms()) {
            return None;
        }
        if !one || growth.is_some() {
            break;
        }
        // Recheck after waiting. Another allocator may have installed a
        // heap or the GPU may have finished using a piece in the meantime.
        drop(pool);
        growth = Some(GROWTH[kind as usize].lock().unwrap_or_else(|e| e.into_inner()));
    }
    let made = grow(device, kind, len)?;
    drop(growth);
    if one && kind == Kind::Upload && len >= MOST / 2 && heap_size_of(kind) - len < 2 * MOST {
        request_growth(device);
    }
    Some(made)
}

/// [`take`] as vodka 0.7.0 has it (otormund's #677, `a25f70de7d`; JLVI 0.5.3, lot B, with
/// `LARP_UPLOAD_GROWTH_GATE`): the same look for room ([`Pool::fit`], the same refusal while
/// growth of the kind pauses) and the same heap made, but a miss of an upload heap waits for
/// [`UPLOAD_GROWTH`] at most [`UPLOAD_WAIT`], shared with [`request_growth`]'s worker, and
/// looks again after; past that, or asked by the thread that holds the gate, the caller
/// falls back to a committed buffer. The other kinds keep `GROWTH`'s lock.
fn take_gated(device: &ID3D12Device, kind: Kind, len: u64, one: bool) -> Option<(ID3D12Heap, usize, u64)> {
    // Some(None) is a refusal, not a request for more space.
    let available = || {
        let mut pool = pool(kind);
        if let Some(result) = pool.fit(len) {
            // Trigger background upload refill for any allocation size so small
            // command-list scratch chunks cannot drain the pool to zero and hit
            // a synchronous 128 MiB CreateHeap stall on a translator thread.
            let ahead = should_prefill_upload(one, kind, &pool);
            return Some(Some((result, ahead)));
        }
        (pool.growth != Growth::Ready && !pool.growth.allowed(crate::host::now_ms())).then_some(None)
    };
    let make = || {
        let made = grow(device, kind, len)?;
        let ahead = one && kind == Kind::Upload && heap_size_of(kind) - len < 2 * MOST;
        Some((made, ahead))
    };
    let (piece, ahead) = take_or_grow(kind, one, available, make)?;
    if ahead && upload_growth_allowed() {
        request_growth(device);
    }
    Some(piece)
}

/// vodka 0.7.0's (#677): without `LARP_HEAP_GROW_ONE`, every miss makes a heap; an upload
/// heap's miss goes through [`UPLOAD_GROWTH`]; another kind's waits for its `GROWTH` lock
/// and looks again before it makes one.
fn take_or_grow<T>(
    kind: Kind,
    one: bool,
    available: impl Fn() -> Option<Option<T>>,
    make: impl FnOnce() -> Option<T>,
) -> Option<T> {
    if !one {
        available().unwrap_or_else(make)
    } else if kind == Kind::Upload {
        UPLOAD_GROWTH.get_or_grow(UPLOAD_WAIT, available, make)
    } else {
        available().unwrap_or_else(|| {
            let _growth = GROWTH[kind as usize].lock().unwrap_or_else(|e| e.into_inner());
            available().unwrap_or_else(make)
        })
    }
}

// DRED can report released heaps alongside live ones. Pool slots are reused,
// so give each named heap a generation shared across all kinds and devices.
fn heap_name(kind: Kind, size: u64) -> String {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    let generation = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("placed buffer heap {kind:?} gen={generation} bytes={size}")
}

// A zero reservation installs a whole spare. Failure to make a speculative
// heap must never blacklist normal allocations.
fn grow(device: &ID3D12Device, kind: Kind, len: u64) -> Option<(ID3D12Heap, usize, u64)> {
    // Each kind's heap size ([`heap_size_of`]): 4 MiB for fixed tiles (#5692); the card's
    // 32 MiB under a 9 GiB budget (JLVI L6); 64 MiB on a card under 10 GiB (#5691); else 128 MiB.
    let size = heap_size_of(kind);
    let free_bytes = size.checked_sub(len)?;
    let desc = D3D12_HEAP_DESC {
        SizeInBytes: size,
        Properties: match kind {
            Kind::Card | Kind::CardTilesFixed | Kind::CardTiles => {
                D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() }
            }
            Kind::Upload => D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_UPLOAD, ..Default::default() },
            Kind::ReadBack => D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_READBACK, ..Default::default() },
            Kind::Shared => D3D12_HEAP_PROPERTIES {
                Type: D3D12_HEAP_TYPE_CUSTOM,
                CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_WRITE_BACK,
                MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
                ..Default::default()
            },
        },
        Alignment: 0,
        Flags: D3D12_HEAP_FLAG_ALLOW_ONLY_BUFFERS,
    };
    let mut heap: Option<ID3D12Heap> = None;
    // SAFETY: plain creation.
    let made = unsafe { device.CreateHeap(&desc, &mut heap) };
    let error = made.as_ref().err().map(|e| e.code());
    let Some(heap) = made.ok().and(heap) else {
        if len == 0 {
            return None;
        }
        let mut pool = pool(kind);
        let previous = pool.growth;
        pool.growth = previous.failed(error, crate::host::now_ms());
        let state = pool.growth;
        drop(pool);
        if previous == Growth::Ready || (previous != state && state == Growth::Unsupported) {
            tracing::warn!(kind = kind as usize, ?error, ?state, "heap growth failed, falling back to committed buffers");
        }
        return None;
    };
    crate::made::at("heap of placed buffers", size);
    crate::hostmem::heap_of_pieces(kind.place(), size);
    if let Some(priority) = residency_tier(kind) {
        crate::residency_tiers::set_heap(device, &heap, priority);
    }
    crate::host::name(&heap, || heap_name(kind, size));
    let mut free = BTreeMap::new();
    if free_bytes > 0 {
        free.insert(len, free_bytes);
    }
    let made = Heap { heap: heap.clone(), size, free, free_bytes, empty_since: (len == 0).then(crate::host::now_ms) };
    let mut pool = pool(kind);
    // A sweep may have run while a speculative CreateHeap was in the driver.
    if len == 0 && kind == Kind::Upload && !upload_growth_allowed() {
        drop(pool);
        release(kind, Some(made));
        return None;
    }
    if len != 0 {
        pool.growth = pool.growth.succeeded();
    }
    let number = match pool.heaps.iter().position(Option::is_none) {
        Some(i) => {
            pool.heaps[i] = Some(made);
            i
        }
        None => {
            pool.heaps.push(Some(made));
            pool.heaps.len() - 1
        }
    };
    Some((heap, number, 0))
}

/// Gives a placed buffer's piece back ([`put_back`]), counted.
fn give(kind: Kind, heap: usize, at: u64, len: u64) {
    put_back(kind, heap, at, len);
    COUNT[1].fetch_add(1, Ordering::Relaxed);
}

// At moderate pressure keep the newly emptied heap in preference to a
// colder spare. A burst ending just before the sweep still gets reused.
fn retire_on_return(limit: usize, returned: usize, mut others: impl Iterator<Item = usize>) -> Option<usize> {
    match limit {
        0 => Some(returned),
        1 => others.next(),
        _ => others.nth(limit - 1).map(|_| returned),
    }
}

/// A piece free again: joined with the free pieces beside it. A heap it
/// leaves empty is released unless it is its kind's spare (module comment,
/// "Heaps go back").
fn put_back(kind: Kind, heap: usize, at: u64, len: u64) {
    let retain = kind == Kind::Upload && crate::perf_flags::upload_heap_retain();
    let released = {
        let mut pool = pool(kind);
        let Some(Some(h)) = pool.heaps.get_mut(heap) else { return };
        h.give_back(at, len);
        if !h.empty() {
            return;
        }
        if kind.on_card() || kind == Kind::Upload {
            h.empty_since = Some(crate::host::now_ms());
        }
        let mut others = pool.heaps.iter().enumerate().filter_map(|(i, h)| {
            (i != heap && h.as_ref().is_some_and(Heap::empty)).then_some(i)
        });
        let limit = UPLOAD_SPARES.load(Ordering::Relaxed);
        let retire = if kind == Kind::Upload && (retain || limit < UPLOAD_LIMIT) {
            retire_on_return(limit, heap, others)
        } else {
            others.next().map(|_| heap)
        };
        retire.and_then(|i| pool.heaps[i].take())
    };
    // The pool lock is gone before either deferred or immediate destruction.
    if let Some(heap) = released {
        retire_heaps(vec![(kind, heap)]);
    }
}

fn release(kind: Kind, released: Option<Heap>) {
    if let Some(h) = released {
        crate::hostmem::heap_of_pieces_gone(kind.place(), h.size);
        COUNT[3].fetch_add(1, Ordering::Relaxed);
        drop(h);
    }
}

fn card_spare_idle_ms(f: crate::cardmem::Figures, tight: bool) -> Option<u64> {
    if f.over_budget() {
        Some(OVER_BUDGET_IDLE_MS)
    } else if tight && f.budget != 0 && f.used >= f.target() {
        Some(SPARE_IDLE_MS)
    } else {
        None
    }
}

// Adapted from hodenbaer's VODKA #1541. A pool that cannot grow may
// still be able to serve the next allocation from its spare.
fn trim_card_spare(growth: Growth, empty: bool, empty_since: Option<u64>, now: u64, idle_ms: u64) -> bool {
    empty && growth.allowed(now) && empty_since.is_some_and(|since| now.saturating_sub(since) >= idle_ms)
}

/// Releases cold, fully empty DEFAULT heaps under local memory pressure.
/// The pool lock covers the age check and removal, so a racing allocation
/// either gets the heap and clears its age or searches for another one.
/// (JLVI 0.6.2: vodka v0.7.2 does on every card what `LARP_VRAM_OVER_BUDGET`,
/// vodka-rdna 9cd83d0, did on demand: past the system's budget, a heap empty
/// for a second goes.)
pub(crate) fn trim_idle_card_spare() {
    let Some(f) = crate::cardmem::figures() else { return };
    let Some(idle_ms) = card_spare_idle_ms(f, crate::cardmem::tight_budget()) else { return };
    let now = crate::host::now_ms();
    let released = CARD_KINDS.map(|kind| {
        let mut pool = pool(kind);
        let growth = pool.growth;
        let spare = pool.heaps.iter_mut()
            .find(|h| h.as_ref().is_some_and(|h| trim_card_spare(growth, h.empty(), h.empty_since, now, idle_ms)))
            .and_then(Option::take);
        (kind, spare)
    });
    // This sweep only runs at or above target. Reclaim before returning,
    // even if the next memory sample would allow deferral again.
    for (kind, spare) in released {
        release(kind, spare);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // (JLVI 0.5) The four tests of JLVI's port of larpcity f6c29944 (#4620), kept by name and
    // rewritten on vodka 0.6.1's `Growth`, which replaces the port (`HeapCreation`) to the same
    // effect. One creation at a time per kind is `GROWTH`'s lock (`take`), not the state's.
    const OOM: Option<HRESULT> = Some(HRESULT(crate::object::E_OUTOFMEMORY));

    /// (JLVI 0.6, larpcity #1450 via MiniXS v2.2.0-rc.6.) With
    /// `LARP_RESIDENCY_PRIORITY=1`, the card's heaps that a frame reads stay at
    /// HIGH, the streamed geometry's chunks at NORMAL, system memory at LOW.
    #[test]
    fn heap_kinds_take_their_residency_tier() {
        use crate::residency_tiers::Priority;
        assert_eq!(residency_tier(Kind::Card), Some(Priority::Critical));
        assert_eq!(residency_tier(Kind::CardTilesFixed), Some(Priority::Critical));
        assert_eq!(residency_tier(Kind::CardTiles), None);
        for kind in [Kind::Upload, Kind::ReadBack, Kind::Shared] {
            assert_eq!(residency_tier(kind), Some(Priority::Low), "{kind:?}");
        }
    }

    #[test]
    fn out_of_memory_allows_one_retry_per_cooldown_until_recovered() {
        let mut growth = Growth::Ready;
        assert!(growth.allowed(0));
        // Out of memory: the kind pauses for `HEAP_RETRY_MS`, then a creation is allowed again.
        growth = growth.failed(OOM, 100);
        assert_eq!(growth, Growth::RetryAfter(100 + HEAP_RETRY_MS));
        assert!(!growth.allowed(100 + HEAP_RETRY_MS - 1));
        assert!(growth.allowed(100 + HEAP_RETRY_MS));
        // The retry is out of memory too: a new pause from then.
        let failed_at = 100 + HEAP_RETRY_MS;
        growth = growth.failed(OOM, failed_at);
        assert!(!growth.allowed(failed_at + HEAP_RETRY_MS - 1));
        assert!(growth.allowed(failed_at + HEAP_RETRY_MS));
        // A retry that makes its heap ends the pause; a later out of memory pauses again.
        growth = growth.succeeded();
        assert_eq!(growth, Growth::Ready);
        assert!(growth.allowed(0));
        assert_eq!(growth.succeeded(), Growth::Ready);
        assert_eq!(growth.failed(OOM, 5_000), Growth::RetryAfter(5_000 + HEAP_RETRY_MS));
    }

    #[test]
    fn outstanding_creations_cannot_change_a_newer_retry_epoch() {
        // A creation begun before a pause and out of memory after it never shortens the pause:
        // the deadline is always its own failure's time plus the pause.
        let paused = Growth::Ready.failed(OOM, 100);
        let later = paused.failed(OOM, 600);
        assert_eq!(later, Growth::RetryAfter(600 + HEAP_RETRY_MS));
        assert!(!later.allowed(100 + HEAP_RETRY_MS));
        // One that ends after the kind was refused for good neither reopens nor pauses it.
        let refused = later.failed(None, 700);
        assert_eq!(refused, Growth::Unsupported);
        assert_eq!(refused.succeeded(), Growth::Unsupported);
        assert_eq!(refused.failed(OOM, 800), Growth::Unsupported);
        assert!(!refused.succeeded().allowed(u64::MAX));
    }

    #[test]
    fn a_freed_range_bypasses_growth_during_cooldown_and_retry() {
        // A heap with every byte taken (larpcity: `Free::first_taken(HEAP, HEAP)`).
        let mut pool = Pool {
            heaps: vec![Some(Heap { heap: 17u8, size: 0, free: BTreeMap::new(), free_bytes: 0, empty_since: None })],
            growth: Growth::Ready,
        };
        assert_eq!(pool.fit(STEP), None);
        pool.growth = pool.growth.failed(OOM, 100);
        // During the pause no heap is made (`take` gives up: the buffer is committed) ...
        assert!(!pool.growth.allowed(100 + HEAP_RETRY_MS - 1));
        // ... but a piece given back is taken first (larpcity: `free.give_back(STEP, STEP)`).
        let give_back = |pool: &mut Pool<u8>| {
            let h = pool.heaps[0].as_mut().unwrap();
            h.free.insert(STEP, STEP);
            h.free_bytes += STEP;
            h.empty_since = Some(1);
        };
        give_back(&mut pool);
        assert_eq!(pool.fit(STEP), Some((17, 0, STEP)));
        assert_eq!(pool.heaps[0].as_ref().unwrap().empty_since, None);
        assert_eq!(pool.fit(STEP), None);
        // The same while a retry is allowed, and the pause is left as it is.
        assert!(pool.growth.allowed(100 + HEAP_RETRY_MS));
        give_back(&mut pool);
        assert_eq!(pool.fit(STEP), Some((17, 0, STEP)));
        assert_eq!(pool.growth, Growth::RetryAfter(100 + HEAP_RETRY_MS));
        // A larger piece than any free one is not cut from a smaller one.
        give_back(&mut pool);
        assert_eq!(pool.fit(2 * STEP), None);
        assert_eq!(pool.fit(STEP), Some((17, 0, STEP)));
    }

    #[test]
    fn a_permanent_failure_wins_over_an_outstanding_retry_for_its_kind() {
        let invalid = Some(HRESULT(crate::object::E_INVALIDARG));
        for failure in [invalid, None] {
            let [mut growth, other_kind] = [Growth::Ready, Growth::Ready];
            growth = growth.failed(OOM, 100);
            assert!(growth.allowed(100 + HEAP_RETRY_MS));
            // A failure other than out of memory refuses the kind for good, even mid-pause ...
            growth = growth.failed(failure, 100 + HEAP_RETRY_MS);
            assert_eq!(growth, Growth::Unsupported);
            // ... and the retry that was outstanding cannot reopen it, whatever it ends with.
            assert_eq!(growth.succeeded(), Growth::Unsupported);
            assert_eq!(growth.failed(OOM, 2_000), Growth::Unsupported);
            assert!(!growth.allowed(u64::MAX));
            // Each kind has its own state.
            assert!(other_kind.allowed(0));
        }
    }

    /// (JLVI 0.5.3, lot B.) vodka 0.7.0's test of #677, as it is there.
    #[test]
    fn kinds_lock_independently_and_pieces_coalesce_on_return() {
        let kinds = [Kind::Card, Kind::Upload, Kind::ReadBack, Kind::Shared, Kind::CardTilesFixed];
        let mut guards = Vec::new();
        for kind in kinds {
            guards.push(POOLS[kind as usize].try_lock().expect("independent pool"));
        }
        drop(guards);

        for kind in kinds {
            let mut heap = Heap {
                heap: kind, size: 64, free: BTreeMap::from([(0, 64)]), free_bytes: 64, empty_since: Some(0),
            };
            for len in [16, 32] {
                let (at, n) = heap.first_fit(len).unwrap();
                heap.cut(at, n, len);
            }
            assert_eq!(heap.first_fit(17), None);
            assert_eq!(heap.empty_since, None);
            heap.give_back(0, 16);
            assert_eq!(heap.free_bytes, 32);
            assert_eq!(heap.first_fit(32), None); // Two separate pieces.
            heap.give_back(16, 32);
            assert!(heap.empty());
            assert_eq!(heap.first_fit(64), Some((0, 64)));
        }
    }

    #[test]
    fn deferred_release_charges_batches_through_destruction_and_never_exceeds_256_mib() {
        let pending = AtomicU64::new(0);
        let reserve = |bytes| reserve_release(&pending, bytes, UPLOAD_LIMIT, None);
        let in_driver = reserve(HEAP_LARGE).unwrap();
        let queued = reserve(2 * SMALL_CARD_HEAP).unwrap();
        assert_eq!(pending.load(Ordering::Relaxed), 256 << 20);
        assert!(reserve(FIXED_TILE_HEAP).is_none());
        assert!(reserve(u64::MAX).is_none());
        drop(in_driver);
        assert_eq!(pending.load(Ordering::Relaxed), HEAP_LARGE);
        drop(queued);
        assert!(reserve(3 * HEAP_LARGE).is_none());
        assert_eq!(pending.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn deferred_release_bypasses_card_and_system_memory_pressure() {
        use crate::cardmem::Figures;
        let pending = AtomicU64::new(0);
        let f = Figures { budget: 8 << 30, system: 12 << 30, used: 0 };
        let reserve = |limit, used| reserve_release(&pending, HEAP_LARGE, limit, Some(Figures { used, ..f }));
        assert!(reserve(UPLOAD_LIMIT, f.target() - 1).is_some());
        for used in [f.target(), f.budget, f.budget + 1] {
            assert!(reserve(UPLOAD_LIMIT, used).is_none());
        }
        for limit in [0, 1] {
            assert!(reserve(limit, 0).is_none());
        }
        assert_eq!(pending.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn heap_names_distinguish_kinds_and_reused_slots() {
        let mut generations = std::collections::HashSet::new();
        for (kind, label, size) in [
            (Kind::Card, "Card", HEAP_LARGE),
            (Kind::Upload, "Upload", HEAP_LARGE),
            (Kind::ReadBack, "ReadBack", HEAP_LARGE),
            (Kind::Shared, "Shared", HEAP_LARGE),
            (Kind::CardTilesFixed, "CardTilesFixed", FIXED_TILE_HEAP),
            // (JLVI) The geometry's chunk heaps.
            (Kind::CardTiles, "CardTiles", TILE_HEAP),
            (Kind::Card, "Card", HEAP_LARGE), // A replacement in the same slot.
        ] {
            let name = heap_name(kind, size);
            let (prefix, rest) = name.split_once(" gen=").unwrap();
            assert_eq!(prefix, format!("placed buffer heap {label}"));
            let (generation, bytes) = rest.split_once(" bytes=").unwrap();
            assert_eq!(bytes.parse::<u64>().unwrap(), size);
            assert!(generations.insert(generation.parse::<u64>().unwrap()));
        }
    }

    #[test]
    fn upload_growth_does_not_gate_other_heap_kinds_or_uncoordinated_requests() {
        let result = take_or_grow(Kind::Upload, true, || None, || {
            // Simulate a driver callback while the upload heap is being created.
            assert_eq!(take_or_grow(Kind::Upload, true, || None, || Some(0)), None);
            assert_eq!(take_or_grow(Kind::Upload, false, || None, || Some(1)), Some(1));
            for kind in [Kind::ReadBack, Kind::Card, Kind::Shared, Kind::CardTilesFixed] {
                assert_eq!(take_or_grow(kind, true, || None, || Some(2)), Some(2));
            }
            Some(3)
        });
        assert_eq!(result, Some(3));
    }

    /// (JLVI 0.5.3, lot B.) Through the gate, a piece there is is taken and a refusal stays one:
    /// neither makes a heap, as `take`'s loop before it.
    #[test]
    fn the_upload_gate_takes_room_first_and_keeps_a_refusal() {
        assert_eq!(take_or_grow(Kind::Upload, true, || Some(Some(4)), || panic!("made with room")), Some(4));
        assert_eq!(take_or_grow(Kind::Upload, true, || Some(None), || -> Option<u8> { panic!("made while refused") }), None);
        assert_eq!(take_or_grow(Kind::Card, true, || Some(None), || -> Option<u8> { panic!("made while refused") }), None);
    }

    #[test]
    fn transient_memory_pressure_does_not_disable_a_pool_for_the_session() {
        let oom = Some(HRESULT(crate::object::E_OUTOFMEMORY));
        let cooling = Growth::Ready.failed(oom, 100);
        assert!(!cooling.allowed(1099));
        assert!(cooling.allowed(1100));
        let unsupported = cooling.failed(None, 1100);
        assert!(!unsupported.allowed(u64::MAX));
        assert_eq!(unsupported.failed(oom, 1200), Growth::Unsupported);
    }

    #[test]
    fn upload_bursts_hold_spares_only_while_useful() {
        assert!(!trim_upload(3, Some(20), UPLOAD_IDLE_MS + 19, UPLOAD_LIMIT, false));
        assert!(trim_upload(3, Some(20), UPLOAD_IDLE_MS + 20, UPLOAD_LIMIT, false));
        assert!(!trim_upload(2, Some(20), UPLOAD_IDLE_MS + 20, UPLOAD_LIMIT, false));
        assert!(trim_upload(1, Some(20), 20, 0, true));
        assert!(trim_upload(2, Some(20), 20, 1, false));
        assert!(!trim_upload(2, Some(20), 20, 1, true));
        assert!(trim_upload(1, Some(20), UPLOAD_IDLE_MS + 20, 1, true));
        assert_eq!(retire_on_return(1, 4, [2].into_iter()), Some(2));
        assert_eq!(retire_on_return(UPLOAD_LIMIT, 8, 0..8), Some(8));
        assert_eq!(retire_on_return(UPLOAD_LIMIT, 7, 0..7), None);
    }

    #[test]
    fn repeated_upload_bursts_reuse_one_spare_unless_ram_is_critical() {
        let gib = 1 << 30;
        let allocations = |sample| {
            let ram = ram_pressure(false, Some(sample));
            let limit = upload_spares(ram, Some(sample), None, UPLOAD_LIMIT);
            let mut made = 0;
            let mut spare = None;
            for burst in 0..20 {
                let now = burst * 1000;
                let heap = take_or_grow(Kind::Upload, false, || spare.map(Some), || {
                    made += 1;
                    Some(made)
                }).unwrap();
                // Each burst returns its last piece, then crosses a sweep
                // before the next allocation. No two bursts overlap.
                spare = retire_on_return(limit, heap, std::iter::empty()).is_none().then_some(heap);
                if spare.is_some() && trim_upload(1, Some(now), now + 999, limit, true) {
                    spare = None;
                }
            }
            made
        };
        for (free, expected) in [(gib, 1), (gib - 1, 20)] {
            assert_eq!(allocations((free, 8 * gib)), expected);
            assert_eq!(allocations((8 * gib, free)), expected);
        }
    }

    #[test]
    fn ram_pressure_requires_both_headrooms_to_recover() {
        let gib = 1 << 30;
        for sample in [(gib, 8 * gib), (8 * gib, gib)] {
            assert!(ram_pressure(false, Some(sample)));
        }
        assert!(!ram_pressure(false, Some((2 * gib, 2 * gib))));
        assert!(ram_pressure(true, Some((3 * gib, 3 * gib - 1))));
        assert!(!ram_pressure(true, Some((3 * gib, 3 * gib))));
        for previous in [true, false] {
            assert_eq!(ram_pressure(previous, None), previous);
        }
        assert_eq!(upload_spares(true, None, None, 0), 0);
        assert_eq!(upload_spares(true, None, None, 1), 1);
        assert_eq!(upload_spares(false, None, Some([0, 0, 100, 76]), 1), 0);
        assert_eq!(upload_spares(false, None, Some([0, 0, 100, 75]), 1), UPLOAD_LIMIT);
        assert_eq!(upload_spares(false, None, Some([0, 0, 0, 76]), 1), UPLOAD_LIMIT);
    }

    #[test]
    fn only_over_budget_cards_use_the_short_spare_timeout() {
        use crate::cardmem::Figures;
        for (budget, tight) in [(7_u64 << 30, true), (16 << 30, false)] {
            let f = Figures { budget, system: budget, used: 0 };
            let normal = tight.then_some(SPARE_IDLE_MS);
            assert_eq!(card_spare_idle_ms(Figures { used: f.target() - 1, ..f }, tight), None);
            assert_eq!(card_spare_idle_ms(Figures { used: f.target(), ..f }, tight), normal);
            assert_eq!(card_spare_idle_ms(Figures { used: budget, ..f }, tight), normal);
            assert_eq!(card_spare_idle_ms(Figures { used: budget + 1, ..f }, tight), Some(OVER_BUDGET_IDLE_MS));
        }
        assert_eq!(card_spare_idle_ms(Figures { budget: 0, system: 0, used: 1 }, true), None);
    }

    #[test]
    fn trim_requires_a_continuously_empty_spare_and_a_pool_that_can_grow() {
        for kind in [Kind::Card, Kind::Upload, Kind::ReadBack, Kind::Shared, Kind::CardTilesFixed] {
            assert_eq!(CARD_KINDS.contains(&kind), kind.on_card());
        }
        for idle in [SPARE_IDLE_MS, OVER_BUDGET_IDLE_MS] {
            let cold = 1_000 + idle;
            let trim = |growth, empty, since, now| trim_card_spare(growth, empty, since, now, idle);
            assert!(!trim(Growth::Ready, true, None, 20_000));
            assert!(!trim(Growth::Ready, true, Some(1_000), 999));
            assert!(!trim(Growth::Ready, true, Some(1_000), cold - 1));
            assert!(trim(Growth::Ready, true, Some(1_000), cold));
            assert!(!trim(Growth::Ready, false, Some(1_000), cold));
            assert!(!trim(Growth::Ready, true, Some(cold), cold));
            assert!(!trim(Growth::Unsupported, true, Some(1_000), cold));
            assert!(!trim(Growth::RetryAfter(cold + 1), true, Some(1_000), cold));
            assert!(trim(Growth::RetryAfter(cold), true, Some(1_000), cold));
        }
    }

    #[test]
    fn card_heaps_are_tight_under_nine_gib() {
        const GIB: u64 = 1 << 30;
        // An 8 GB card's budget: card heaps the size of the largest buffer.
        assert_eq!(choose_heap_size(Kind::Card, Some(7 * GIB)), HEAP_TIGHT);
        assert_eq!(choose_heap_size(Kind::Card, Some(HEAP_TIGHT_UNDER - 1)), HEAP_TIGHT);
        assert_eq!(HEAP_TIGHT, MOST);
        // At and above 9 GiB, with no figures or a budget of 0: as before.
        assert_eq!(choose_heap_size(Kind::Card, Some(HEAP_TIGHT_UNDER)), HEAP_LARGE);
        assert_eq!(choose_heap_size(Kind::Card, Some(12 * GIB)), HEAP_LARGE);
        assert_eq!(choose_heap_size(Kind::Card, None), HEAP_LARGE);
        assert_eq!(choose_heap_size(Kind::Card, Some(0)), HEAP_LARGE);
        // Other kinds never change.
        for kind in [Kind::Upload, Kind::ReadBack, Kind::Shared] {
            assert_eq!(choose_heap_size(kind, Some(7 * GIB)), HEAP_LARGE);
        }
    }

    #[test]
    fn fixed_chunks_have_small_card_heaps_of_their_own() {
        assert!(Kind::CardTilesFixed.on_card() && Kind::Card.on_card());
        assert!(!Kind::Upload.on_card() && !Kind::ReadBack.on_card() && !Kind::Shared.on_card());
        assert!(matches!(Kind::CardTilesFixed.place(), crate::hostmem::Place::Card));
        assert_eq!(Kind::CardTiles as usize, KINDS - 1);
        assert_eq!(heap_size_of(Kind::CardTilesFixed), FIXED_TILE_HEAP);
        // (JLVI: the card's buffer heaps take the smaller of L6's size and #5691's.)
        assert!(heap_size_of(Kind::Card) <= heap_size() && heap_size_of(Kind::Card) >= MOST);
        assert_eq!(selected_heap_size(Kind::Card, heap_size, None), heap_size());
        // (LarpCity PR #5691: HEAP on a large card, SMALL_CARD_HEAP under 10 GiB.)
        assert!(heap_size() == HEAP_LARGE || heap_size() == SMALL_CARD_HEAP);
        // The fixed chunks (a structure's 64 KiB tile, the positions' pool's 1 MiB) fit,
        // several of the largest to a heap.
        assert!(FIXED_TILE_HEAP < HEAP_TIGHT && FIXED_TILE_HEAP.is_multiple_of(STEP));
        assert!(FIXED_TILE_HEAP >= 4 * (1 << 20));
        use crate::hostmem::Pool::{Geometry, RayTracing};
        // (fixed geometry: `LARP_FIXED_CHUNK_HEAPS`, vodka PR #971; chunk heaps:
        // `LARP_GEOMETRY_CHUNK_HEAPS`, vodka PR #945.)
        for (fixed, chunk_heaps) in [(false, false), (true, false), (false, true), (true, true)] {
            let of = |kind, pool, len| fixed_kind(kind, pool, len, fixed, chunk_heaps);
            assert_eq!(of(Kind::Card, RayTracing, 1 << 20), Kind::CardTilesFixed);
            assert_eq!(of(Kind::Card, RayTracing, 64 << 10), Kind::CardTilesFixed);
            assert_eq!(of(Kind::Card, RayTracing, 8 << 20), Kind::Card);
            assert_eq!(of(Kind::Upload, RayTracing, 1 << 20), Kind::Upload);
            // Anything larger than a chunk heap stays in Kind::Card.
            assert_eq!(of(Kind::Card, Geometry, 32 << 20), Kind::Card);
        }
        // Geometry's chunks keep the card's buffer heaps (they are not fixed upstream either)...
        assert_eq!(fixed_kind(Kind::Card, Geometry, 4 << 20, false, false), Kind::Card);
        // ... unless `LARP_FIXED_CHUNK_HEAPS=1` (vodka PR #971): its 4 MiB chunks then get fixed
        // 4 MiB heaps, so long-lived streamed geometry never pins the frame's card heaps.
        assert_eq!(fixed_kind(Kind::Card, Geometry, 4 << 20, true, false), Kind::CardTilesFixed);
        assert_eq!(fixed_kind(Kind::Card, Geometry, 8 << 20, true, false), Kind::Card);
        // With `LARP_GEOMETRY_CHUNK_HEAPS=1` they get heaps of their own of 16 MiB, first
        // (LarpCity #5692 by vodka PR #945).
        for fixed in [false, true] {
            assert_eq!(fixed_kind(Kind::Card, Geometry, 1 << 20, fixed, true), Kind::CardTiles);
            assert_eq!(fixed_kind(Kind::Card, Geometry, 4 << 20, fixed, true), Kind::CardTiles);
            assert_eq!(fixed_kind(Kind::Card, Geometry, 16 << 20, fixed, true), Kind::CardTiles);
        }
        assert_eq!(heap_size_of(Kind::CardTiles), TILE_HEAP);
        assert!(Kind::CardTiles.on_card() && matches!(Kind::CardTiles.place(), crate::hostmem::Place::Card));
    }

    #[test]
    fn buffer_heap_override_preserves_placement_and_other_pools() {
        for automatic in [heap_size_for(0), heap_size_for(6 << 30), heap_size_for(12 << 30)] {
            for (raw, mb) in [(" 32 ", 32), ("64", 64), ("128", 128)] {
                let card = card_heap_override(raw);
                assert_eq!(card, Some(mb << 20));
                let size = selected_heap_size(Kind::Card, || panic!("no adapter query needed"), card);
                assert_eq!(size, mb << 20);
                assert!(size >= MOST && size.is_multiple_of(STEP));
                assert_eq!(selected_heap_size(Kind::CardTilesFixed, || unreachable!(), card), FIXED_TILE_HEAP);
                for kind in [Kind::Upload, Kind::ReadBack, Kind::Shared] {
                    assert_eq!(selected_heap_size(kind, || automatic, card), automatic);
                }
            }
        }
        assert_eq!(card_heap_override("32"), Some(MOST));
    }

    #[test]
    #[ignore = "requires a D3D12 device and a fresh process for the global heap pool"]
    fn card_heap_places_largest_buffer_and_reuses_its_space() {
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
        let mut device: Option<ID3D12Device> = None;
        // SAFETY: create the default device with a live output slot.
        unsafe { D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device) }.expect("D3D12 device");
        let device = device.expect("device");
        let place = |bytes| {
            buffer(
                &device, Kind::Card, crate::hostmem::Pool::Geometry, bytes,
                D3D12_RESOURCE_STATE_COMMON, D3D12_RESOURCE_FLAG_NONE,
            )
        };
        let snapshot = || {
            let card = pool(Kind::Card);
            let mut heaps = card.heaps.iter().flatten();
            let h = heaps.next().expect("one card heap");
            assert!(heaps.next().is_none());
            (h.heap.clone(), h.size, h.free_bytes, h.free.clone())
        };
        let size = heap_size_of(Kind::Card);
        eprintln!("card heap {} MiB, placement {} MiB", size >> 20, MOST >> 20);
        assert!(place(MOST + 1).is_none());
        let first = place(MOST).expect("largest placed buffer");
        let occupied = snapshot();
        assert_eq!((occupied.1, occupied.2), (size, size - MOST));
        if size == MOST {
            assert!(occupied.3.is_empty());
        }
        drop(first);
        let free = snapshot();
        assert_eq!(free.2, size);
        assert_eq!(free.3, BTreeMap::from([(0, size)]));
        let second = place(MOST).expect("reuse");
        assert_eq!(snapshot(), occupied);
        drop(second);
        assert_eq!(snapshot(), free);
    }

    #[test]
    fn unsafe_or_invalid_buffer_heap_sizes_keep_automatic_sizing() {
        for raw in ["", "0", "16", "31", "33", "129", "-32", "32MB", "18446744073709551616"] {
            let card = card_heap_override(raw);
            assert_eq!(card, None);
            for dedicated in [0, 6 << 30, 12 << 30] {
                let auto = heap_size_for(dedicated);
                assert_eq!(selected_heap_size(Kind::Card, || auto, card), auto);
            }
        }
    }

    #[test]
    fn small_upload_allocations_still_trigger_proactive_refill_when_room_is_low() {
        let empty = Pool { heaps: Vec::new(), growth: Growth::Ready };
        assert!(should_prefill_upload(true, Kind::Upload, &empty));
        assert!(!should_prefill_upload(false, Kind::Upload, &empty));
        assert!(!should_prefill_upload(true, Kind::Card, &empty));
        let cooling = Pool { heaps: Vec::new(), growth: Growth::RetryAfter(100) };
        assert!(!should_prefill_upload(true, Kind::Upload, &cooling));
    }

    #[test]
    fn small_cards_get_smaller_buffer_heaps_that_still_hold_the_largest_buffer() {
        // (LarpCity PR #5691.)
        assert_eq!(heap_size_for(6 << 30), SMALL_CARD_HEAP);
        assert_eq!(heap_size_for(12 << 30), HEAP_LARGE);
        assert_eq!(heap_size_for(0), HEAP_LARGE);
        assert!(SMALL_CARD_HEAP >= 2 * MOST);
        assert_eq!(SMALL_CARD_HEAP % STEP, 0);
    }
}

/// The piece a placed buffer lies in, given back when the host destroys the
/// buffer: private data of the buffer, a minimal COM object (its first
/// field the table of `IUnknown`'s three methods). Its bytes are counted in
/// `pool` (`crate::hostmem`) while it is taken.
#[repr(C)]
struct Piece {
    methods: &'static Methods,
    refs: AtomicU32,
    pool: crate::hostmem::Pool,
    kind: Kind,
    heap: usize,
    at: u64,
    len: u64,
}

#[repr(C)]
struct Methods {
    query: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

static METHODS: Methods = Methods { query: Piece::query, add_ref: Piece::add_ref, release: Piece::release };

/// The key of a [`Piece`] in a buffer's private data.
const KEY: GUID = GUID::from_u128(0x8f3a_2c51_6d0b_4e7a_9c14_5b2e_71d8_a6f3);

impl Piece {
    unsafe extern "system" fn query(this: *mut c_void, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
        if out.is_null() {
            return windows::Win32::Foundation::E_POINTER;
        }
        // SAFETY: the caller's pointers; `this` is a live `Piece`.
        unsafe {
            if !iid.is_null() && *iid == IUnknown::IID {
                Piece::add_ref(this);
                *out = this;
                return windows::Win32::Foundation::S_OK;
            }
            *out = std::ptr::null_mut();
        }
        windows::Win32::Foundation::E_NOINTERFACE
    }

    unsafe extern "system" fn add_ref(this: *mut c_void) -> u32 {
        // SAFETY: a live `Piece`.
        unsafe { &*this.cast::<Piece>() }.refs.fetch_add(1, Ordering::Relaxed) + 1
    }

    unsafe extern "system" fn release(this: *mut c_void) -> u32 {
        // SAFETY: a live `Piece`.
        let left = unsafe { &*this.cast::<Piece>() }.refs.fetch_sub(1, Ordering::AcqRel) - 1;
        if left == 0 {
            // SAFETY: the last reference: made by `Box::into_raw` in `buffer`.
            let piece = unsafe { Box::from_raw(this.cast::<Piece>()) };
            crate::hostmem::piece_back(piece.pool, piece.kind.place(), piece.len);
            give(piece.kind, piece.heap, piece.at, piece.len);
        }
        left
    }
}

/// A buffer of `size` bytes of `kind` for `pool`, placed in a heap of ours,
/// starting in `state` with `flags`; `None` where it is too large for one
/// or no heap can be made (the caller makes a committed one, as before).
/// Its bytes are not zeroed.
#[track_caller]
pub(crate) fn buffer(
    device: &ID3D12Device,
    kind: Kind,
    pool: crate::hostmem::Pool,
    size: u64,
    state: D3D12_RESOURCE_STATES,
    flags: D3D12_RESOURCE_FLAGS,
) -> Option<ID3D12Resource> {
    let len = size.max(1).next_multiple_of(STEP);
    if len > MOST || len > heap_size_of(kind) {
        return None;
    }
    let (heap, number, at) = take(device, kind, len)?;
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: size.max(1),
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: flags,
        ..Default::default()
    };
    let mut made: Option<ID3D12Resource> = None;
    // SAFETY: a heap of ours and a piece of it nothing else lies in.
    let placed = unsafe { device.CreatePlacedResource(&heap, at, &desc, state, None, &mut made) };
    let Some(buffer) = placed.as_ref().ok().and(made) else {
        give(kind, number, at, len);
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| {
            tracing::warn!(
                error = ?placed.err(),
                size,
                kind = kind as usize,
                "a buffer could not be placed in a heap of ours: committed instead (said once)"
            );
        });
        return None;
    };
    let piece = Box::into_raw(Box::new(Piece {
        methods: &METHODS,
        refs: AtomicU32::new(1),
        pool,
        kind,
        heap: number,
        at,
        len,
    }));
    // SAFETY: a COM object of ours, its first field its method table; the
    // `IUnknown` made here owns the reference it was made with.
    let unknown = unsafe { IUnknown::from_raw(piece.cast()) };
    // SAFETY: a plain call on a live buffer; the host takes a reference of
    // its own, and releases it when it destroys the buffer.
    if unsafe { buffer.SetPrivateDataInterface(&KEY, &unknown) }.is_err() {
        // The piece is given back when `unknown` goes, right here: keep it
        // out of the heap instead, so that nothing else is placed in it
        // while this buffer lives.
        std::mem::forget(unknown);
        COUNT[2].fetch_add(1, Ordering::Relaxed);
    }
    // Counted while taken; a lost piece stays counted, as it stays taken.
    crate::hostmem::piece(pool, kind.place(), len);
    COUNT[0].fetch_add(1, Ordering::Relaxed);
    Some(buffer)
}

/// A piece of a heap of ours with no buffer placed in it: memory that tiles of a reserved
/// resource are mapped to (`crate::sparse`). Counted in its pool (`crate::hostmem`) while it is
/// held, and given back when it is dropped: its holder drops it only once no tile is mapped to
/// it and no submission that may use it is running, so a piece is never another buffer's while
/// the card may reach it through a mapping.
/// A piece that was one buffer's is another's only in a later submission: D3D12 needs no
/// aliasing barrier there ("the synchronization definition of ExecuteCommandLists is equivalent
/// to an aliasing barrier", `CreatePlacedResource`), and a buffer needs no initialization.
pub(crate) struct Tiles {
    heap: ID3D12Heap,
    number: usize,
    at: u64,
    len: u64,
    kind: Kind,
    pool: crate::hostmem::Pool,
}

// SAFETY: D3D12 heaps are free-threaded.
unsafe impl Send for Tiles {}
// SAFETY: as above.
unsafe impl Sync for Tiles {}

impl Tiles {
    /// The heap it lies in.
    pub(crate) fn heap(&self) -> &ID3D12Heap {
        &self.heap
    }

    /// Its offset in the heap, in bytes (on 64 KiB, a tile's size).
    pub(crate) fn at(&self) -> u64 {
        self.at
    }

    /// The number of its heap among its kind's.
    pub(crate) fn number(&self) -> usize {
        self.number
    }
}

/// The geometry's chunk heaps ([`Kind::CardTiles`]): each one's number,
/// free bytes and size, for the chunk moves (`crate::sparse` `moves`).
pub(crate) fn tile_heaps() -> Vec<(usize, u64, u64)> {
    pool(Kind::CardTiles)
        .heaps
        .iter()
        .enumerate()
        .filter_map(|(i, h)| h.as_ref().map(|h| (i, h.free_bytes, h.size)))
        .collect()
}

/// A piece of `len` bytes for a moved chunk of `pool`, in the fullest chunk
/// heap ([`Kind::CardTiles`]) with less than `than_free` free that has room;
/// `None` where none has. Never a new heap: a move is to empty heaps, not
/// to make them.
pub(crate) fn tiles_fuller(pool: crate::hostmem::Pool, len: u64, than_free: u64) -> Option<Tiles> {
    if len == 0 || !len.is_multiple_of(STEP) {
        return None;
    }
    let kind = Kind::CardTiles;
    let (heap, number, at) = {
        let mut p = self::pool(kind);
        let (_, i, at, n) = p
            .heaps
            .iter()
            .enumerate()
            .filter_map(|(i, h)| {
                let h = h.as_ref().filter(|h| h.free_bytes < than_free)?;
                let (&at, &n) = h.free.iter().find(|&(_, &n)| n >= len)?;
                Some((h.free_bytes, i, at, n))
            })
            .min_by_key(|&(free, ..)| free)?;
        let h = p.heaps[i].as_mut()?;
        h.free.remove(&at);
        if n > len {
            h.free.insert(at + len, n - len);
        }
        h.free_bytes -= len;
        h.empty_since = None;
        (h.heap.clone(), i, at)
    };
    crate::hostmem::piece(pool, kind.place(), len);
    Some(Tiles { heap, number, at, len, kind, pool })
}

impl Drop for Tiles {
    fn drop(&mut self) {
        crate::hostmem::piece_back(self.pool, self.kind.place(), self.len);
        put_back(self.kind, self.number, self.at, self.len);
    }
}

/// A piece of `len` bytes (whole 64 KiB tiles, at most the largest piece a buffer is cut from)
/// of a heap of `kind` for `pool`, with no buffer in it; `None` where it is larger or no heap
/// has room and none can be made.
pub(crate) fn tiles(device: &ID3D12Device, kind: Kind, pool: crate::hostmem::Pool, len: u64) -> Option<Tiles> {
    if len == 0 || !len.is_multiple_of(STEP) || len > MOST {
        return None;
    }
    let kind = fixed_kind(
        kind,
        pool,
        len,
        crate::perf_flags::fixed_chunk_heaps(),
        crate::perf_flags::geometry_chunk_heaps(),
    );
    let (heap, number, at) = take(device, kind, len)?;
    crate::hostmem::piece(pool, kind.place(), len);
    Some(Tiles { heap, number, at, len, kind, pool })
}

/// The kind a chunk of `len` bytes for `pool` asked of `kind` is taken from: the card's
/// chunks of ray tracing (the structures' and positions' pool's, `crate::sparse`, which never
/// move) go to heaps of their own of [`FIXED_TILE_HEAP`] (LarpCity #5692, `15e0c686`); with
/// `chunk_heaps` (`LARP_GEOMETRY_CHUNK_HEAPS=1`, vodka PR #945, MrHumanRebel) the streamed
/// geometry's chunks of [`TILE_HEAP`] or less go to heaps of their own of that size
/// ([`Kind::CardTiles`], whose chunks move into fuller ones, `crate::sparse` `moves`); else, with
/// `fixed` (`LARP_FIXED_CHUNK_HEAPS=1`, vodka PR #971, weedeater-png) those of
/// [`FIXED_TILE_HEAP`] or less go to the fixed heaps, long-lived chunks which otherwise each
/// kept a heap of the card's buffers from emptying (32 MiB on an 8 GB card with JLVI's L6, 64 or
/// 128 MiB on vodka); the rest as asked.
fn fixed_kind(kind: Kind, pool: crate::hostmem::Pool, len: u64, fixed: bool, chunk_heaps: bool) -> Kind {
    use crate::hostmem::Pool::{Geometry, RayTracing};
    match kind {
        Kind::Card if chunk_heaps && matches!(pool, Geometry) && len <= TILE_HEAP => Kind::CardTiles,
        Kind::Card
            if (matches!(pool, RayTracing) || fixed && matches!(pool, Geometry)) && len <= FIXED_TILE_HEAP =>
        {
            Kind::CardTilesFixed
        }
        kind => kind,
    }
}

/// For the line of `crate::made`: buffers placed and given back since the
/// start, pieces lost, heaps held, heaps released since the start.
pub(crate) fn counts() -> [u64; 5] {
    let heaps = POOLS.iter().map(|p| {
        p.lock().unwrap_or_else(|e| e.into_inner()).heaps.iter().flatten().count() as u64
    }).sum();
    [
        COUNT[0].load(Ordering::Relaxed),
        COUNT[1].load(Ordering::Relaxed),
        COUNT[2].load(Ordering::Relaxed),
        heaps,
        COUNT[3].load(Ordering::Relaxed),
    ]
}
