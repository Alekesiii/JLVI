//! `LARP_RT_DIAG` (JLVI, branch `diag-dred`, 13/12/2026): what the card was doing when it was
//! lost, for the losses at the world's entry (0x887A0007, no TDR, seconds after the first
//! ray-tracing builds). Off by default; nothing here runs, and no list records anything more,
//! unless the variable is set (`1`: every ray-tracing pass and every title dispatch that traces
//! or walks structures; `2`: also each structure build on its own).
//!
//! With it on:
//!
//! - DRED is asked for before the device is made (auto-breadcrumbs, page-fault data, and the
//!   breadcrumb contexts: the texts of markers and events), as `LARP_D3D12_DRED=hw` does, without
//!   that variable's effect on the pipeline manifest; host lists, queues and the ray-tracing
//!   buffers are named (`SetName`), with their card addresses;
//! - each ray-tracing pass of the layer (decoding of packed indices with #2004's bounds, the
//!   quantised positions with #2004's NaN/Inf clean-up, the instance arrays, the position copies,
//!   the BLAS/TLAS builds, the compacted sizes, the structure copies and compactions, the pool
//!   copies, the empty top level) and each title draw or dispatch that binds a top level is
//!   bracketed by a `BeginEvent`/`EndEvent` (what DRED's history and contexts show) and by two
//!   crumbs of our own: `WriteBufferImmediate` of the record's number into memory of the process
//!   (`VirtualAlloc`, opened as a heap: it outlives the device), `MARKER_IN` before (written once
//!   the commands before have started) and `MARKER_OUT` after (once everything before has
//!   finished). The crumbs do not depend on the driver's DRED support: on this laptop's RTX 4060
//!   with 621.47, DRED's breadcrumbs came back empty (vodka #715);
//! - when the device is found removed ([`report_removal`], from `host::fail`): the records whose
//!   first crumb was written and not the second (the passes and dispatches the card stood in),
//!   with their list, the structures and buffers they used and, for a trace, the build of the top
//!   level it bound and whether that build had finished; DRED's device state, every list in its
//!   breadcrumbs (name, queue, last command done and the next, the events open there, the
//!   contexts around it); a page fault's address with the allocations there (alive and freed
//!   recently) and the ray-tracing buffers around it; the last tile mappings of the ray-tracing
//!   buffers (queue operations, which no breadcrumb sees).

use std::collections::{BTreeMap, HashMap};
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::core::Interface;

use crate::host::HostList;

/// The switch's value: 0 off, 1 passes and traces, 2 each build too.
fn level_of(value: Option<&str>) -> u8 {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        None | Some("" | "0" | "off" | "false" | "no" | "non") => 0,
        Some("2" | "fin" | "fine" | "builds") => 2,
        Some(_) => 1,
    }
}

/// `LARP_RT_DIAG`'s level, read once.
pub(crate) fn level() -> u8 {
    static LEVEL: OnceLock<u8> = OnceLock::new();
    *LEVEL.get_or_init(|| level_of(std::env::var("LARP_RT_DIAG").ok().as_deref()))
}

/// Whether the diagnostic is on.
pub(crate) fn on() -> bool {
    level() > 0
}

// ---- the crumbs ----

/// Records kept, and slots of the crumbs' memory (two dwords each: begun, ended).
const SLOTS: usize = 1 << 15;

/// The crumbs' memory: process memory opened as a heap (or, where that cannot be had, a
/// buffer in the PC's memory, mapped), with a buffer over it the lists write.
struct Crumbs {
    _heap: Option<ID3D12Heap>,
    _resource: ID3D12Resource,
    gpu: u64,
    cpu: usize,
    how: &'static str,
}

// SAFETY: D3D12 objects are free-threaded; `cpu` is memory of the process, only read.
unsafe impl Send for Crumbs {}
// SAFETY: as above.
unsafe impl Sync for Crumbs {}

static CRUMBS: OnceLock<Option<Crumbs>> = OnceLock::new();

/// What [`settings`] could ask of DRED before the device: (breadcrumbs and page faults, contexts).
static ASKED: Mutex<(bool, bool)> = Mutex::new((false, false));

/// Before the device is made (`host::create`): DRED's settings, with the breadcrumb contexts.
/// The breadcrumbs and page faults are set by the caller (as for `LARP_D3D12_DRED`).
pub(crate) fn settings(dred: &ID3D12DeviceRemovedExtendedDataSettings) {
    let contexts = dred.cast::<ID3D12DeviceRemovedExtendedDataSettings1>().is_ok_and(|d1| {
        // SAFETY: a plain setting, before the device is made.
        unsafe { d1.SetBreadcrumbContextEnablement(D3D12_DRED_ENABLEMENT_FORCED_ON) };
        true
    });
    *ASKED.lock().unwrap_or_else(|e| e.into_inner()) = (true, contexts);
}

fn buffer_desc(bytes: u64, flags: D3D12_RESOURCE_FLAGS) -> D3D12_RESOURCE_DESC {
    D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: bytes,
        Height: 1,
        DepthOrArraySize: 1,
        MipLevels: 1,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: flags,
        ..Default::default()
    }
}

fn make_crumbs(device: &ID3D12Device) -> Result<Crumbs, String> {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc, VirtualFree};
    let bytes = (SLOTS * 2 * 4) as u64;
    let mut why = String::new();
    // Process memory (zeroed by the system), opened as a heap: readable after the device is gone.
    if let Ok(d3) = device.cast::<ID3D12Device3>() {
        // SAFETY: a plain allocation of ours, on 64 KiB as every VirtualAlloc is.
        let base = unsafe { VirtualAlloc(std::ptr::null(), bytes as usize, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE) };
        if !base.is_null() {
            // SAFETY: memory of ours, committed, of a size the heap takes whole.
            match unsafe { d3.OpenExistingHeapFromAddress::<ID3D12Heap>(base) } {
                Ok(heap) => {
                    let desc = buffer_desc(bytes, D3D12_RESOURCE_FLAG_ALLOW_CROSS_ADAPTER);
                    let mut made: Option<ID3D12Resource> = None;
                    // SAFETY: a buffer over the whole heap.
                    let r = unsafe {
                        device.CreatePlacedResource(&heap, 0, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut made)
                    };
                    match (r, made) {
                        (Ok(()), Some(resource)) => {
                            // SAFETY: a live buffer.
                            let gpu = unsafe { resource.GetGPUVirtualAddress() };
                            return Ok(Crumbs {
                                _heap: Some(heap),
                                _resource: resource,
                                gpu,
                                cpu: base as usize,
                                how: "memoire du processus ouverte comme tas (lisible apres la perte)",
                            });
                        }
                        (r, _) => why = format!("tampon place refuse ({r:?})"),
                    }
                }
                Err(e) => why = format!("OpenExistingHeapFromAddress refuse ({e})"),
            }
            // SAFETY: our allocation, released whole (the heap, if any, is gone).
            unsafe { VirtualFree(base, 0, MEM_RELEASE) };
        } else {
            why = "VirtualAlloc refuse".into();
        }
    } else {
        why = "pas d'ID3D12Device3".into();
    }
    // A buffer in the PC's memory, mapped.
    let heap = D3D12_HEAP_PROPERTIES {
        Type: D3D12_HEAP_TYPE_CUSTOM,
        CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_WRITE_BACK,
        MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
        ..Default::default()
    };
    let desc = buffer_desc(bytes, D3D12_RESOURCE_FLAG_NONE);
    let mut made: Option<ID3D12Resource> = None;
    let mut data = std::ptr::null_mut();
    // SAFETY: plain creation and mapping of a CPU-visible buffer (committed: zeroed).
    let r = unsafe {
        device.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut made).and_then(
            |()| {
                let b = made.as_ref().ok_or_else(windows::core::Error::empty)?;
                b.Map(0, None, Some(&mut data))
            },
        )
    };
    match (r, made) {
        (Ok(()), Some(resource)) if !data.is_null() => {
            // SAFETY: a live buffer.
            let gpu = unsafe { resource.GetGPUVirtualAddress() };
            Ok(Crumbs {
                _heap: None,
                _resource: resource,
                gpu,
                cpu: data as usize,
                how: "tampon de la memoire du PC, mappe (repli)",
            })
        }
        (r, _) => Err(format!("{why} ; repli refuse ({r:?})")),
    }
}

fn crumbs() -> Option<&'static Crumbs> {
    CRUMBS.get().and_then(Option::as_ref)
}

/// Once the device is made (`host::create`): the crumbs' memory, and the line that says what
/// is on.
pub(crate) fn start(device: &ID3D12Device) {
    if !on() {
        return;
    }
    let made = CRUMBS.get_or_init(|| match make_crumbs(device) {
        Ok(c) => Some(c),
        Err(e) => {
            tracing::error!("diag-rt : pas de memoire pour les reperes ({e}) : seuls DRED et les noms restent");
            None
        }
    });
    let (asked, contexts) = *ASKED.lock().unwrap_or_else(|e| e.into_inner());
    // Before any removal, DRED answers "not currently available" when it records, and
    // "unsupported" when it does not.
    let crumbs_state = match device.cast::<ID3D12DeviceRemovedExtendedData>() {
        // SAFETY: a plain query.
        Ok(d) => match unsafe { d.GetAutoBreadcrumbsOutput() } {
            Ok(_) => "actifs".to_owned(),
            Err(e) if e.code().0 as u32 == 0x887A_0022 => "actifs (rien a lire avant une perte)".to_owned(),
            Err(e) if e.code().0 as u32 == 0x887A_0004 => "PAS actifs (0x887A0004)".to_owned(),
            Err(e) => format!("inconnu ({e})"),
        },
        Err(_) => "pas d'interface DRED".to_owned(),
    };
    tracing::info!(
        "diag-rt : LARP_RT_DIAG={} ; DRED demande avant le device : {} (contextes : {}) ; breadcrumbs DRED : {crumbs_state} ; \
         reperes : {} ; listes, files et tampons du lancer de rayons nommes",
        level(),
        if asked { "oui" } else { "NON" },
        if contexts { "oui" } else { "non" },
        made.as_ref().map_or_else(|| "AUCUN".to_owned(), |c| format!("{} a {:#x}, {} emplacements", c.how, c.gpu, SLOTS)),
    );
}

/// What a record brackets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Decode,
    Sanitize,
    Instances,
    PositionCopies,
    BlasBuild,
    TlasBuild,
    MixedBuild,
    OneBuild,
    PostBuildSizes,
    AsCopy,
    AsCompact,
    PoolCopy,
    EmptyTlas,
    Trace,
    Walk,
}

impl Kind {
    #[cfg(test)]
    const ALL: [Kind; 15] = [
        Kind::Decode,
        Kind::Sanitize,
        Kind::Instances,
        Kind::PositionCopies,
        Kind::BlasBuild,
        Kind::TlasBuild,
        Kind::MixedBuild,
        Kind::OneBuild,
        Kind::PostBuildSizes,
        Kind::AsCopy,
        Kind::AsCompact,
        Kind::PoolCopy,
        Kind::EmptyTlas,
        Kind::Trace,
        Kind::Walk,
    ];

    fn label(self) -> &'static str {
        match self {
            Kind::Decode => "decodage des indices compactes (bornes #2004)",
            Kind::Sanitize => "positions quantifiees (nettoyage NaN/Inf #2004)",
            Kind::Instances => "tableaux d'instances des TLAS",
            Kind::PositionCopies => "copies des positions dans la reserve",
            Kind::BlasBuild => "construction BLAS",
            Kind::TlasBuild => "construction TLAS",
            Kind::MixedBuild => "construction BLAS+TLAS",
            Kind::OneBuild => "une construction",
            Kind::PostBuildSizes => "tailles compactees vers le titre",
            Kind::AsCopy => "copie de structure (clone)",
            Kind::AsCompact => "compactage de structure",
            Kind::PoolCopy => "copie des positions (reserve)",
            Kind::EmptyTlas => "construction de la TLAS vide",
            Kind::Trace => "dispatch du jeu qui trace une TLAS",
            Kind::Walk => "dispatch du jeu qui parcourt les structures de la console",
        }
    }
}

/// A record: what was bracketed, where, when.
struct Record {
    seq: u64,
    kind: Kind,
    list: String,
    detail: String,
    at: Instant,
    thread: String,
    /// For a trace: the title top levels bound and the record that last wrote each.
    deps: Vec<(u64, Option<u64>)>,
}

static SEQ: AtomicU64 = AtomicU64::new(1);
static RING: Mutex<Vec<Option<Record>>> = Mutex::new(Vec::new());

/// The record that last wrote each title structure (a build, a copy), by its title address.
static WROTE: Mutex<BTreeMap<u64, u64>> = Mutex::new(BTreeMap::new());

/// A record's crumbs: its number and slot.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Crumb {
    seq: u64,
    slot: usize,
}

impl Crumb {
    pub(crate) fn seq(self) -> u64 {
        self.seq
    }
}

fn thread_name() -> String {
    let t = std::thread::current();
    t.name().map_or_else(|| format!("{:?}", t.id()), str::to_owned)
}

/// The record's text for a list's event (DRED's contexts), cut to a reasonable length.
fn event_text(seq: u64, kind: Kind, detail: &str) -> String {
    let mut text = format!("JLVI RT #{seq} {} : {detail}", kind.label());
    if text.len() > 480 {
        let mut cut = 480;
        while !text.is_char_boundary(cut) {
            cut -= 1;
        }
        text.truncate(cut);
        text.push_str("...");
    }
    text
}

/// # Safety
/// `l` is open.
unsafe fn write(l: &HostList, c: &Crumbs, word: usize, value: u32, mode: D3D12_WRITEBUFFERIMMEDIATE_MODE) {
    let param = D3D12_WRITEBUFFERIMMEDIATE_PARAMETER { Dest: c.gpu + 4 * word as u64, Value: value };
    // SAFETY: an open list; the buffer lives for the process.
    unsafe { l.list7.WriteBufferImmediate(1, &param, Some(std::ptr::from_ref(&mode))) };
}

/// # Safety
/// `l` is open.
unsafe fn begin_event(l: &HostList, text: &str) {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: an open list; the text is copied when recorded (metadata 0: a wide string).
    unsafe { l.list.BeginEvent(0, Some(wide.as_ptr().cast()), 2 * wide.len() as u32) };
}

/// Begins a record of `kind` on the open list `l`: an event and the first crumb. `None` with
/// the diagnostic off (and `detail` is not called).
pub(crate) fn begin(l: &HostList, kind: Kind, detail: impl FnOnce() -> String) -> Option<Crumb> {
    if !on() {
        return None;
    }
    // A title trace open on the list ends before anything else is bracketed.
    close_trace(l, true);
    begin_on(l, kind, detail(), Vec::new())
}

fn begin_on(l: &HostList, kind: Kind, detail: String, deps: Vec<(u64, Option<u64>)>) -> Option<Crumb> {
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    let slot = (seq % SLOTS as u64) as usize;
    let text = event_text(seq, kind, &detail);
    {
        let mut ring = RING.lock().unwrap_or_else(|e| e.into_inner());
        if ring.is_empty() {
            ring.resize_with(SLOTS, || None);
        }
        ring[slot] = Some(Record { seq, kind, list: l.diag_label(), detail, at: Instant::now(), thread: thread_name(), deps });
    }
    // SAFETY: an open list (the callers record on it).
    unsafe {
        if let Some(c) = crumbs() {
            write(l, c, 2 * slot, seq as u32, D3D12_WRITEBUFFERIMMEDIATE_MODE_MARKER_IN);
        }
        begin_event(l, &text);
    }
    Some(Crumb { seq, slot })
}

/// Ends the record begun by [`begin`]: the event's end and the second crumb.
pub(crate) fn end(l: &HostList, crumb: Option<Crumb>) {
    let Some(k) = crumb else { return };
    // SAFETY: an open list (the one the record was begun on).
    unsafe {
        l.list.EndEvent();
        if let Some(c) = crumbs() {
            write(l, c, 2 * k.slot + 1, k.seq as u32, D3D12_WRITEBUFFERIMMEDIATE_MODE_MARKER_OUT);
        }
    }
}

/// Adds `text` to a record's detail (what was known only after it began).
pub(crate) fn note(crumb: Option<Crumb>, text: impl FnOnce() -> String) {
    let Some(k) = crumb else { return };
    let mut ring = RING.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(Some(r)) = ring.get_mut(k.slot)
        && r.seq == k.seq
    {
        r.detail.push_str(&text());
    }
}

/// The record `crumb` wrote the title structures `dests` (a build, a copy).
pub(crate) fn wrote(crumb: Option<Crumb>, dests: impl IntoIterator<Item = u64>) {
    let Some(k) = crumb else { return };
    let mut w = WROTE.lock().unwrap_or_else(|e| e.into_inner());
    for d in dests {
        w.insert(d, k.seq);
    }
    // (bounded: the oldest addresses go first)
    while w.len() > 1 << 16 {
        w.pop_first();
    }
}

/// The record that last wrote the title structure at `dest`.
pub(crate) fn writer(dest: u64) -> Option<u64> {
    WROTE.lock().unwrap_or_else(|e| e.into_inner()).get(&dest).copied()
}

/// Names a ray-tracing buffer with its card range (with the diagnostic on), and keeps it for
/// the page fault's neighbours.
pub(crate) fn named(resource: &ID3D12Resource, what: &str) {
    if !on() {
        return;
    }
    // SAFETY: plain queries of a live buffer.
    let (gpu, width) = unsafe { (resource.GetGPUVirtualAddress(), resource.GetDesc().Width) };
    let name = format!("JLVI RT {what} {gpu:#x}+{width:#x}");
    // SAFETY: a plain call on a live object.
    let _ = unsafe { resource.SetName(&windows::core::HSTRING::from(name.as_str())) };
    let mut a = ALLOCATIONS.lock().unwrap_or_else(|e| e.into_inner());
    a.push(Allocation { gpu, width, name, made: Instant::now(), freed: None });
    if a.len() > 8192 {
        a.drain(..1024);
    }
}

/// The ray-tracing buffer at `gpu` was let go (a block the title freed, an emptied slab).
pub(crate) fn freed(gpu: u64) {
    if !on() {
        return;
    }
    let mut a = ALLOCATIONS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(e) = a.iter_mut().rev().find(|e| e.gpu == gpu && e.freed.is_none()) {
        e.freed = Some(Instant::now());
    }
}

struct Allocation {
    gpu: u64,
    width: u64,
    name: String,
    made: Instant,
    freed: Option<Instant>,
}

static ALLOCATIONS: Mutex<Vec<Allocation>> = Mutex::new(Vec::new());

/// A tile mapping (or unmapping) of a ray-tracing reserved buffer sent to the graphics queue
/// (`sparse::send`): a queue operation, outside every list.
pub(crate) fn tile_op(map: bool, class: &'static str, gpu: u64, tile: u32, tiles: u32) {
    // (defer-unmap) The submission whose lists follow the operation on the graphics queue:
    // `sparse::send` runs in `Host::submit` under the submission lock, after that submission is
    // counted started. The removal's lines name the submissions in flight by the same number.
    let before = crate::host::started();
    let mut t = TILES.lock().unwrap_or_else(|e| e.into_inner());
    t.push((Instant::now(), map, class, gpu, tile, tiles, before));
    if t.len() > 512 {
        t.drain(..128);
    }
}

#[allow(clippy::type_complexity)]
static TILES: Mutex<Vec<(Instant, bool, &'static str, u64, u32, u32, u64)>> = Mutex::new(Vec::new());

/// The empty top level's list has run (`rt::make_empty`): whether its two crumbs were written,
/// which says the crumbs work on this machine before anything is lost.
pub(crate) fn self_test(crumb: Option<Crumb>) {
    let Some(k) = crumb else { return };
    let state = crumbs().map(|c| state_of(c, k));
    tracing::info!(
        "diag-rt : auto-test des reperes (construction de la TLAS vide #{}) : {}",
        k.seq,
        match state {
            Some(State::Done) => "les deux reperes sont ecrits : ils marchent",
            Some(State::Running) => "seul le premier est ecrit (la liste tourne encore ?)",
            Some(State::NotStarted) => "AUCUN repere ecrit (liste pas encore executee, ou reperes inoperants)",
            None => "pas de memoire de reperes",
        }
    );
}

// ---- title traces ----

/// A title trace begun on a list (by its native list), waiting for its draw or dispatch, or
/// for the next command to end it.
struct Open {
    crumb: Crumb,
    hash: String,
    dispatched: bool,
}

static OPEN: Mutex<Vec<(usize, Open)>> = Mutex::new(Vec::new());
static OPEN_COUNT: AtomicUsize = AtomicUsize::new(0);

fn key(l: &HostList) -> usize {
    l.list.as_raw() as usize
}

/// At a title program's bind (`draw.rs`, through `rt::structure`, `rt::heap_structures` and
/// the walks): the next draw or dispatch on `l` traces (or walks) structures. A second view of
/// the same program before its command is added to the same record.
pub(crate) fn trace_bound(l: &HostList, kind: Kind, hash: &str, detail: String, deps: Vec<(u64, Option<u64>)>) {
    if !on() {
        return;
    }
    let same = {
        let open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
        open.iter().find(|(k, o)| *k == key(l) && !o.dispatched && o.hash == hash).map(|(_, o)| o.crumb)
    };
    if let Some(crumb) = same {
        let mut ring = RING.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(Some(r)) = ring.get_mut(crumb.slot)
            && r.seq == crumb.seq
        {
            let _ = write!(r.detail, " ; {detail}");
            r.deps.extend(deps);
        }
        return;
    }
    close_trace(l, true);
    if let Some(crumb) = begin_on(l, kind, detail, deps) {
        OPEN.lock().unwrap_or_else(|e| e.into_inner()).push((key(l), Open { crumb, hash: hash.to_owned(), dispatched: false }));
        OPEN_COUNT.fetch_add(1, Ordering::Relaxed);
    }
}

/// Whether [`command`] has anything to do on `l` (cheap when no trace is open anywhere).
pub(crate) fn wants_command(l: &HostList) -> bool {
    OPEN_COUNT.load(Ordering::Relaxed) > 0 && OPEN.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(k, _)| *k == key(l))
}

/// Before a title draw or dispatch is recorded on `l` (`HostList::note_program`): the trace
/// bound for it is its record from here; one already dispatched ends here, after its command.
pub(crate) fn command(l: &HostList, text: &str) {
    let crumb = {
        let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
        let Some((_, o)) = open.iter_mut().find(|(k, _)| *k == key(l)) else { return };
        if o.dispatched {
            None
        } else {
            o.dispatched = true;
            Some(o.crumb)
        }
    };
    match crumb {
        Some(c) => note(Some(c), || format!(" ; commande : {text}")),
        None => close_trace(l, true),
    }
}

/// After a title draw or dispatch is recorded on `l` (`draw.rs`): the trace bound for it ends
/// right behind its command.
pub(crate) fn after_command(l: &HostList) {
    if !on() || OPEN_COUNT.load(Ordering::Relaxed) == 0 {
        return;
    }
    let dispatched = OPEN.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|(k, o)| *k == key(l) && o.dispatched);
    if dispatched {
        close_trace(l, true);
    }
}

/// At the bind of a title program that walks the console's structures in title memory
/// (`draw.rs`: a listed program bound with its walks, or one whose walks read what nothing
/// builds).
pub(crate) fn walk_bound(l: &HostList, hash: &str, why: &str) {
    if on() {
        trace_bound(l, Kind::Walk, hash, format!("programme {hash} : {why}"), Vec::new());
    }
}

/// Ends the trace open on `l`, if any: recorded on the list when `record` (an open list), else
/// only forgotten (a list reset).
fn close_trace(l: &HostList, record: bool) {
    if OPEN_COUNT.load(Ordering::Relaxed) == 0 {
        return;
    }
    let taken = {
        let mut open = OPEN.lock().unwrap_or_else(|e| e.into_inner());
        open.iter().position(|(k, _)| *k == key(l)).map(|i| open.swap_remove(i).1)
    };
    let Some(o) = taken else { return };
    OPEN_COUNT.fetch_sub(1, Ordering::Relaxed);
    if !o.dispatched {
        note(Some(o.crumb), || " ; (aucune commande enregistree apres la liaison)".to_owned());
    }
    if record {
        end(l, Some(o.crumb));
    }
}

/// Before the native list `l` closes (`HostList::close_native`).
pub(crate) fn list_closing(l: &HostList) {
    close_trace(l, true);
}

/// When `l` is cleared for another recording (`HostList::clear`; closed by then).
pub(crate) fn list_cleared(l: &HostList) {
    close_trace(l, false);
}

// ---- the report ----

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    NotStarted,
    Running,
    Done,
}

/// A record's state from its two crumbs' dwords.
fn crumb_state(begun: u32, ended: u32, tag: u32) -> State {
    if ended == tag {
        State::Done
    } else if begun == tag {
        State::Running
    } else {
        State::NotStarted
    }
}

fn state_of(c: &Crumbs, k: Crumb) -> State {
    let words = c.cpu as *const u32;
    // SAFETY: memory of the process (or a live mapping) of `2 * SLOTS` dwords; the card writes
    // it, so it is read as volatile.
    let (begun, ended) = unsafe { (words.add(2 * k.slot).read_volatile(), words.add(2 * k.slot + 1).read_volatile()) };
    crumb_state(begun, ended, k.seq as u32)
}

fn state_word(s: State) -> &'static str {
    match s {
        State::NotStarted => "pas commencee",
        State::Running => "EN COURS",
        State::Done => "finie",
    }
}

/// The name of a DRED command kind.
fn op_name(op: i32) -> &'static str {
    match op {
        0 => "SetMarker",
        1 => "BeginEvent",
        2 => "EndEvent",
        3 => "DrawInstanced",
        4 => "DrawIndexedInstanced",
        5 => "ExecuteIndirect",
        6 => "Dispatch",
        7 => "CopyBufferRegion",
        8 => "CopyTextureRegion",
        9 => "CopyResource",
        10 => "CopyTiles",
        11 => "ResolveSubresource",
        12 => "ClearRenderTargetView",
        13 => "ClearUnorderedAccessView",
        14 => "ClearDepthStencilView",
        15 => "ResourceBarrier",
        16 => "ExecuteBundle",
        17 => "Present",
        18 => "ResolveQueryData",
        19 => "BeginSubmission",
        20 => "EndSubmission",
        23 => "AtomicCopyBufferUint",
        24 => "AtomicCopyBufferUint64",
        25 => "ResolveSubresourceRegion",
        26 => "WriteBufferImmediate",
        31 => "BuildRaytracingAccelerationStructure",
        32 => "EmitRaytracingAccelerationStructurePostbuildInfo",
        33 => "CopyRaytracingAccelerationStructure",
        34 => "DispatchRays",
        39 => "SetPipelineState1",
        42 => "DispatchMesh",
        45 => "Barrier",
        46 => "BeginCommandList",
        47 => "DispatchGraph",
        48 => "SetProgram",
        _ => "autre",
    }
}

/// The name of a DRED allocation type.
fn allocation_name(t: i32) -> &'static str {
    match t {
        19 => "file",
        20 => "allocateur",
        21 => "pipeline",
        22 => "liste",
        23 => "fence",
        24 => "tas de vues",
        25 => "tas",
        27 => "tas de requetes",
        28 => "signature de commande",
        29 => "bibliotheque de pipelines",
        34 => "ressource",
        42 => "objet d'etat",
        _ => "autre",
    }
}

/// The texts of the events open when the card stood at command `done` of `history` (the
/// commands before it done): `contexts` are the breadcrumb contexts (command index, text).
fn open_events(history: &[i32], contexts: &[(u32, String)], done: usize) -> Vec<String> {
    let mut stack: Vec<String> = Vec::new();
    for (i, &op) in history.iter().enumerate().take(done.min(history.len())) {
        match op {
            1 => stack.push(
                contexts.iter().find(|(at, _)| *at as usize == i).map_or_else(|| format!("(evenement n° {i}, sans texte)"), |(_, t)| t.clone()),
            ),
            2 => {
                stack.pop();
            }
            _ => {}
        }
    }
    stack
}

fn wide(p: windows::core::PCWSTR) -> String {
    if p.is_null() {
        return "(sans nom)".to_owned();
    }
    // SAFETY: a string of the runtime's, alive while the device is.
    unsafe { p.to_string() }.unwrap_or_else(|_| "(nom illisible)".to_owned())
}

/// Says in the log what the card was doing when the device was found removed: called once,
/// by `host::fail`.
pub(crate) fn report_removal(device: &ID3D12Device, reason: &windows::core::Error) {
    if !on() {
        return;
    }
    static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if SAID.swap(true, Ordering::Relaxed) {
        return;
    }
    let lost = Instant::now();
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        tracing::error!("diag-rt : PERTE DE LA CARTE ({reason}) ; rapport du diagnostic LARP_RT_DIAG={}", level());
        report_crumbs(lost);
        report_dred(device);
        report_tiles(lost);
        tracing::error!("diag-rt : fin du rapport");
    }));
    if r.is_err() {
        tracing::error!("diag-rt : le rapport s'est interrompu (panique) ; ce qui precede reste valable");
    }
}

fn ms_before(at: Instant, lost: Instant) -> f64 {
    lost.saturating_duration_since(at).as_secs_f64() * 1000.0
}

fn report_crumbs(lost: Instant) {
    let Some(c) = crumbs() else {
        tracing::error!("diag-rt : pas de memoire de reperes : seul DRED parle (plus bas)");
        return;
    };
    let ring = match RING.try_lock() {
        Ok(r) => r,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => {
            tracing::error!("diag-rt : les reperes sont tenus par un autre fil ; pas de lecture");
            return;
        }
    };
    let mut all: Vec<(&Record, State)> =
        ring.iter().flatten().map(|r| (r, state_of(c, Crumb { seq: r.seq, slot: (r.seq % SLOTS as u64) as usize }))).collect();
    all.sort_by_key(|(r, _)| r.seq);
    let count = |s: State| all.iter().filter(|(_, x)| *x == s).count();
    tracing::error!(
        "diag-rt : reperes ({}) : {} EN COURS, {} finis, {} pas commences, sur {} enregistrements (n° {} a {})",
        c.how,
        count(State::Running),
        count(State::Done),
        count(State::NotStarted),
        all.len(),
        all.first().map_or(0, |(r, _)| r.seq),
        all.last().map_or(0, |(r, _)| r.seq),
    );
    let by_seq: HashMap<u64, State> = all.iter().map(|(r, s)| (r.seq, *s)).collect();
    let deps_text = |r: &Record| -> String {
        if r.deps.is_empty() {
            return String::new();
        }
        let mut t = String::from(" ; TLAS liees :");
        for (title, seq) in r.deps.iter().take(12) {
            match seq {
                Some(s) => {
                    let st = by_seq.get(s).map_or("sortie de l'anneau (ancienne)", |x| state_word(*x));
                    let _ = write!(t, " [titre {title:#x} ecrite par #{s} : {st}]");
                }
                None => {
                    let _ = write!(t, " [titre {title:#x} : aucune construction connue]");
                }
            }
        }
        t
    };
    let line = |what: &str, r: &Record, first: bool| {
        tracing::error!(
            "diag-rt : {what} #{} {} sur {} ({:.1} ms avant la perte, fil {}){} : {}{}",
            r.seq,
            r.kind.label(),
            r.list,
            ms_before(r.at, lost),
            r.thread,
            if first { " <= LA PLUS ANCIENNE EN COURS SUR CETTE LISTE" } else { "" },
            r.detail,
            deps_text(r),
        );
    };
    let mut seen_lists: Vec<&str> = Vec::new();
    let running: Vec<&Record> = all.iter().filter(|(_, s)| *s == State::Running).map(|(r, _)| *r).collect();
    for &r in running.iter().take(60) {
        let first = !seen_lists.contains(&r.list.as_str());
        if first {
            seen_lists.push(&r.list);
        }
        line("EN COURS", r, first);
    }
    if running.len() > 60 {
        tracing::error!("diag-rt : ... et {} autres en cours", running.len() - 60);
    }
    let done: Vec<&Record> = all.iter().filter(|(_, s)| *s == State::Done).map(|(r, _)| *r).collect();
    for &r in done.iter().rev().take(12).rev() {
        line("fini", r, false);
    }
    let last_done = done.last().map_or(0, |r| r.seq);
    let from = running.first().map_or(last_done, |r| r.seq.min(last_done));
    for r in all.iter().filter(|(r, s)| *s == State::NotStarted && r.seq > from).map(|(r, _)| *r).take(12) {
        line("pas commence", r, false);
    }
}

fn report_dred(device: &ID3D12Device) {
    // DRED's device state (1.3): hung, fault or page fault.
    if let Ok(d2) = device.cast::<ID3D12DeviceRemovedExtendedData2>() {
        // SAFETY: a plain query.
        let s = unsafe { d2.GetDeviceState() };
        let word = match s.0 {
            3 => "BLOQUE (hung : une commande ne finissait pas)",
            6 => "FAUTE (fault)",
            7 => "FAUTE DE PAGE",
            _ => "inconnu",
        };
        tracing::error!("diag-dred : etat du device : {word} ({})", s.0);
    }
    let Ok(dred) = device.cast::<ID3D12DeviceRemovedExtendedData1>() else {
        tracing::error!("diag-dred : pas de donnees DRED sur ce D3D12");
        return;
    };
    // SAFETY: the outputs are the runtime's, valid while the device lives; nodes are walked as
    // linked, histories and contexts have their counts.
    unsafe {
        // The page fault, with its flags where DRED 1.3 gives them.
        let mut out2 = D3D12_DRED_PAGE_FAULT_OUTPUT2::default();
        let fault = match device.cast::<ID3D12DeviceRemovedExtendedData2>() {
            Ok(d2) if d2.GetPageFaultAllocationOutput2(&mut out2).is_ok() => {
                Some((out2.PageFaultVA, out2.pHeadExistingAllocationNode, out2.pHeadRecentFreedAllocationNode, out2.PageFaultFlags.0))
            }
            _ => dred
                .GetPageFaultAllocationOutput1()
                .ok()
                .map(|o| (o.PageFaultVA, o.pHeadExistingAllocationNode, o.pHeadRecentFreedAllocationNode, 0)),
        };
        match fault {
            Some((va, alive, freed, flags)) if va != 0 => {
                tracing::error!("diag-dred : FAUTE DE PAGE a {va:#x} (drapeaux {flags:#x})");
                for (what, head) in [("vivantes", alive), ("liberees recemment", freed)] {
                    let mut names = Vec::new();
                    let mut node = head;
                    while let Some(n) = node.as_ref()
                        && names.len() < 32
                    {
                        names.push(format!("{} ({})", wide(n.ObjectNameW), allocation_name(n.AllocationType.0)));
                        node = n.pNext;
                    }
                    tracing::error!("diag-dred : allocations a cette adresse, {what} : {names:?}");
                }
                report_neighbours(va);
            }
            Some(_) => tracing::error!("diag-dred : pas de faute de page"),
            None => tracing::error!("diag-dred : pas de donnees de faute de page"),
        }
        // The lists in the breadcrumbs: the extended output (names, contexts), else the plain one.
        let mut lists: Vec<(String, String, u32, u32, Vec<i32>, Vec<(u32, String)>)> = Vec::new();
        let mut source = "etendue (1.2)";
        match dred.GetAutoBreadcrumbsOutput1() {
            Ok(o) => {
                let mut node = o.pHeadAutoBreadcrumbNode;
                while let Some(n) = node.as_ref() {
                    let history = if n.pCommandHistory.is_null() {
                        Vec::new()
                    } else {
                        std::slice::from_raw_parts(n.pCommandHistory, n.BreadcrumbCount as usize).iter().map(|o| o.0).collect()
                    };
                    let contexts = if n.pBreadcrumbContexts.is_null() {
                        Vec::new()
                    } else {
                        std::slice::from_raw_parts(n.pBreadcrumbContexts, n.BreadcrumbContextsCount as usize)
                            .iter()
                            .map(|c| (c.BreadcrumbIndex, wide(c.pContextString)))
                            .collect()
                    };
                    let done = n.pLastBreadcrumbValue.as_ref().copied().unwrap_or(0);
                    lists.push((wide(n.pCommandListDebugNameW), wide(n.pCommandQueueDebugNameW), done, n.BreadcrumbCount, history, contexts));
                    node = n.pNext;
                }
            }
            Err(e) => {
                tracing::error!("diag-dred : pas de sortie etendue des breadcrumbs ({e})");
            }
        }
        if lists.is_empty() {
            source = "simple";
            if let Ok(o) = dred.GetAutoBreadcrumbsOutput() {
                let mut node = o.pHeadAutoBreadcrumbNode;
                while let Some(n) = node.as_ref() {
                    let history = if n.pCommandHistory.is_null() {
                        Vec::new()
                    } else {
                        std::slice::from_raw_parts(n.pCommandHistory, n.BreadcrumbCount as usize).iter().map(|o| o.0).collect()
                    };
                    let done = n.pLastBreadcrumbValue.as_ref().copied().unwrap_or(0);
                    lists.push((wide(n.pCommandListDebugNameW), wide(n.pCommandQueueDebugNameW), done, n.BreadcrumbCount, history, Vec::new()));
                    node = n.pNext;
                }
            }
        }
        let unfinished = lists.iter().filter(|l| l.2 < l.3).count();
        tracing::error!(
            "diag-dred : breadcrumbs (sortie {source}) : {} listes, dont {unfinished} pas finies{}",
            lists.len(),
            if lists.is_empty() {
                " : AUCUNE liste en vol, la perte ne vient d'aucune commande d'une liste (operation de file : mappage de tuiles, \
                 presentation ; ou travail hors de nos listes)"
            } else {
                ""
            }
        );
        let mut shown = 0;
        for (name, queue, done, count, history, contexts) in &lists {
            if done >= count {
                continue;
            }
            shown += 1;
            if shown > 24 {
                tracing::error!("diag-dred : ... et d'autres listes pas finies");
                break;
            }
            let d = *done as usize;
            let last = d.checked_sub(1).and_then(|i| history.get(i)).map_or("aucune", |&o| op_name(o));
            let next = history.get(d).map_or("aucune", |&o| op_name(o));
            let open = open_events(history, contexts, d);
            let near: Vec<String> = contexts
                .iter()
                .filter(|(at, _)| (*at as usize) + 8 >= d && (*at as usize) <= d + 8)
                .map(|(at, t)| format!("{at}: {t}"))
                .collect();
            tracing::error!(
                "diag-dred : liste \"{name}\" (file \"{queue}\") : {done} commandes finies sur {count} ; derniere finie : {last} (n° {}) ; \
                 suivante : {next} (n° {d}) ; evenements ouverts : {open:?} ; contextes proches : {near:?}",
                d.saturating_sub(1)
            );
        }
    }
}

fn report_neighbours(va: u64) {
    let a = match ALLOCATIONS.try_lock() {
        Ok(a) => a,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return,
    };
    let now = Instant::now();
    let mut near: Vec<(u64, &Allocation)> = a
        .iter()
        .map(|e| {
            let d = if va < e.gpu {
                e.gpu - va
            } else if va < e.gpu + e.width {
                0
            } else {
                va - (e.gpu + e.width) + 1
            };
            (d, e)
        })
        .filter(|(d, _)| *d < 16 << 20)
        .collect();
    near.sort_by_key(|(d, _)| *d);
    for (d, e) in near.iter().take(16) {
        tracing::error!(
            "diag-dred : tampon RT voisin : {} ({}) ; {} ; fait {:.0} ms avant",
            e.name,
            if *d == 0 { "CONTIENT l'adresse".to_owned() } else { format!("a {d:#x} octets") },
            e.freed.map_or_else(|| "vivant (pour nous)".to_owned(), |f| format!("LIBERE {:.0} ms avant", ms_before(f, now))),
            ms_before(e.made, now),
        );
    }
    if near.is_empty() {
        tracing::error!("diag-dred : aucun tampon RT a moins de 16 Mio de l'adresse");
    }
    drop(a);
    if let Some(text) = crate::sparse::describe(va) {
        tracing::error!("diag-dred : tampon reserve a cette adresse : {text}");
    }
}

fn report_tiles(lost: Instant) {
    let t = match TILES.try_lock() {
        Ok(t) => t,
        Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(),
        Err(std::sync::TryLockError::WouldBlock) => return,
    };
    // (defer-unmap) 64 rather than 24: a batch of unmappings hid the maps sent just before it.
    let recent: Vec<String> = t
        .iter()
        .rev()
        .take(64)
        .map(|(at, map, class, gpu, tile, tiles, before)| {
            format!(
                "{:.0} ms avant : {} {class} {:#x} tuiles {tile}+{tiles} (avant les listes de l'envoi n° {before})",
                ms_before(*at, lost),
                if *map { "mappe" } else { "demappe" },
                gpu + u64::from(*tile) * 65536
            )
        })
        .collect();
    tracing::error!(
        "diag-rt : derniers mappages de tuiles des tampons RT (operations de file, invisibles pour DRED), du plus recent : {recent:?}"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rtdiag_switch_is_off_unless_asked() {
        assert_eq!(level_of(None), 0);
        for off in ["", "0", "off", " OFF ", "false", "no", "non"] {
            assert_eq!(level_of(Some(off)), 0, "{off}");
        }
        for one in ["1", "on", "yes", "oui"] {
            assert_eq!(level_of(Some(one)), 1, "{one}");
        }
        for two in ["2", "fin", "builds"] {
            assert_eq!(level_of(Some(two)), 2, "{two}");
        }
    }

    #[test]
    fn rtdiag_crumbs_tell_running_from_done_and_not_started() {
        assert_eq!(crumb_state(0, 0, 7), State::NotStarted);
        assert_eq!(crumb_state(7, 0, 7), State::Running);
        assert_eq!(crumb_state(7, 7, 7), State::Done);
        // A slot still holding an older record's crumbs is not this record's.
        let newer = 7 + SLOTS as u32;
        assert_eq!(crumb_state(7, 7, newer), State::NotStarted);
        assert_eq!(crumb_state(newer, 7, newer), State::Running);
    }

    #[test]
    fn rtdiag_open_events_follow_begin_and_end() {
        // BeginEvent(A) Dispatch EndEvent BeginEvent(B) BeginEvent(C) Build ...
        let history = [1, 6, 2, 1, 1, 31, 2, 2];
        let contexts = vec![(0, "A".to_owned()), (3, "B".to_owned()), (4, "C".to_owned())];
        assert_eq!(open_events(&history, &contexts, 1), vec!["A".to_owned()]);
        assert!(open_events(&history, &contexts, 3).is_empty());
        assert_eq!(open_events(&history, &contexts, 5), vec!["B".to_owned(), "C".to_owned()]);
        assert_eq!(open_events(&history, &contexts, 7), vec!["B".to_owned()]);
        // An event with no context is still counted.
        assert_eq!(open_events(&history, &[], 2), vec!["(evenement n° 0, sans texte)".to_owned()]);
        // Past the end: the whole history.
        assert!(open_events(&history, &contexts, 99).is_empty());
    }

    #[test]
    fn rtdiag_names_the_ray_tracing_commands() {
        assert_eq!(op_name(D3D12_AUTO_BREADCRUMB_OP_BUILDRAYTRACINGACCELERATIONSTRUCTURE.0), "BuildRaytracingAccelerationStructure");
        assert_eq!(op_name(D3D12_AUTO_BREADCRUMB_OP_COPYRAYTRACINGACCELERATIONSTRUCTURE.0), "CopyRaytracingAccelerationStructure");
        assert_eq!(
            op_name(D3D12_AUTO_BREADCRUMB_OP_EMITRAYTRACINGACCELERATIONSTRUCTUREPOSTBUILDINFO.0),
            "EmitRaytracingAccelerationStructurePostbuildInfo"
        );
        assert_eq!(op_name(D3D12_AUTO_BREADCRUMB_OP_DISPATCH.0), "Dispatch");
        assert_eq!(op_name(D3D12_AUTO_BREADCRUMB_OP_DISPATCHMESH.0), "DispatchMesh");
        assert_eq!(op_name(D3D12_AUTO_BREADCRUMB_OP_EXECUTEINDIRECT.0), "ExecuteIndirect");
        assert_eq!(op_name(D3D12_AUTO_BREADCRUMB_OP_WRITEBUFFERIMMEDIATE.0), "WriteBufferImmediate");
        assert_eq!(op_name(D3D12_AUTO_BREADCRUMB_OP_BEGINEVENT.0), "BeginEvent");
        assert_eq!(op_name(D3D12_AUTO_BREADCRUMB_OP_ENDEVENT.0), "EndEvent");
        assert_eq!(op_name(D3D12_AUTO_BREADCRUMB_OP_BARRIER.0), "Barrier");
        assert_eq!(allocation_name(D3D12_DRED_ALLOCATION_TYPE_RESOURCE.0), "ressource");
        assert_eq!(allocation_name(D3D12_DRED_ALLOCATION_TYPE_HEAP.0), "tas");
    }

    #[test]
    fn rtdiag_labels_are_distinct_and_events_stay_short() {
        let mut seen = std::collections::HashSet::new();
        for k in Kind::ALL {
            assert!(seen.insert(k.label()), "{k:?}");
        }
        assert!(Kind::Decode.label().contains("#2004") && Kind::Sanitize.label().contains("#2004"));
        let long = "x".repeat(2000);
        let text = event_text(12, Kind::BlasBuild, &long);
        assert!(text.len() <= 483 && text.starts_with("JLVI RT #12 construction BLAS : ") && text.ends_with("..."));
        // A cut never splits a character.
        let accents = "é".repeat(400);
        assert!(event_text(1, Kind::Trace, &accents).ends_with("..."));
    }
}
