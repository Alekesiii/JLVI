//! Every pipeline the title creates, kept on disk as the title described
//! it with the containers of its shaders, so that the next start can make
//! the host pipeline of each before the title creates it (`make::listed`).
//!
//! The title creates its whole set while it loads, the same in every run:
//! some 60,000 in its first seconds, before its menu (54,474 vertex and
//! pixel pipelines, its 2,682 compute, 2,829 with a mesh stage), and some
//! 23,500 after the start is pressed, about 23 s before its world's first
//! frame (21,984 of them with a mesh stage: the world's materials); tens
//! more in minutes of play. It never says which of
//! them a place in the world draws with: its own are precompiled, so it
//! creates every permutation and binds what it needs. Compiled anew the
//! second batch takes minutes (3.5 of them on 32 threads) and
//! the title gives it 23 seconds; with this list they are compiled while
//! the menu shows.
//!
//! A record is one creation: its shaders by stage and container hash, then
//! the subobjects of its stream that the graphics state reads
//! (`GraphicsState::read`), as the title passed them, with an input
//! layout's elements and names written out in place of its pointers. A
//! record replayed goes through the same reading as the title's call, so
//! the list outlives a change to how those subobjects are read, and a
//! change to the translator. A subobject type the reading newly takes is
//! not in the records written before: the runs after such a change list
//! those creations again, and the files are then to be deleted for a run
//! to write anew.
//!
//! Three files beside the pipelines' blobs. [`FILE`]: [`TAG`], then each record
//! behind its length. [`SHADERS_FILE`]: the containers the records name.
//! [`QUADS_FILE`]: the keys of the pipelines a draw asked a quad mask
//! variant of, which the title says only at the draw ([`note_quad`]). A
//! run appends what the files lack; creations are told apart by the key a
//! title pipeline has across runs (`make::key_of`: the title's bytes can
//! differ in their padding). The creating thread only puts its record
//! aside ([`note`]); the files are read and written by whoever saves
//! ([`save`]: the blobs' writer, and the end). The first save indexes the
//! files a record at a time, keeping only their keys. A file's
//! reading ends at the first record that does not read (one a kill cut
//! short), and the next append writes over it.

use std::borrow::Cow;
use std::cell::{Cell, OnceCell};
use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::io::{self, BufRead, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::rc::Rc;
use std::sync::{Arc, Mutex, Weak};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
use windows::core::PCSTR;

use super::Shader;
use super::host::GraphicsState;

const FILE: &str = "created-pipelines.bin";
const TAG: &[u8; 8] = b"VICPSOS1";
/// The containers of the listed creations' shaders, each behind its length.
const SHADERS_FILE: &str = "created-shaders.bin";
const SHADERS_TAG: &[u8; 8] = b"VICPSHD1";
/// The keys of the pipelines a draw asked a quad mask variant of, a line each.
const QUADS_FILE: &str = "quad-pipelines.txt";
/// The keys of the pipelines actually drawn in earlier runs, a line each, so
/// the next launch preloads them into RAM during startup (`make::listed`).
const DRAWN_FILE: &str = "drawn-pipelines.txt";

/// The stages a record names, by their number in it.
const STAGES: [&str; 8] = ["vertex", "pixel", "domain", "hull", "geometry", "compute", "amplification", "mesh"];

/// The input layout's subobject type: the one whose data is pointers.
const INPUT_LAYOUT: u32 = 12;

/// One creation, taken down while the title's description is read.
pub(crate) struct Record {
    /// Per shader: its stage's number, then its container hash.
    shaders: Vec<u8>,
    count: u8,
    /// The subobjects of a stream, each as its type, its length and its
    /// data; `None` for a description that is no stream.
    state: Option<Vec<u8>>,
}

impl Record {
    pub(crate) fn new(stream: bool) -> Record {
        Record { shaders: Vec::new(), count: 0, state: stream.then(Vec::new) }
    }

    pub(crate) fn shader(&mut self, s: &Shader) {
        let (Some(stage), Ok(hash)) = (STAGES.iter().position(|&n| n == s.stage), u64::from_str_radix(&s.hash, 16))
        else {
            return;
        };
        self.shaders.push(stage as u8);
        self.shaders.extend_from_slice(&hash.to_le_bytes());
        self.count += 1;
    }

    /// Takes down a subobject the graphics state read.
    ///
    /// # Safety
    /// `at` points at a whole subobject of type `kind`, `size` bytes long.
    pub(crate) unsafe fn subobject(&mut self, kind: u32, at: *const u8, size: usize) {
        let Some(state) = &mut self.state else { return };
        let mut data = Vec::new();
        if kind == INPUT_LAYOUT {
            // SAFETY: an input layout's description lies at +8; its
            // elements and their names are the title's, alive for the call.
            unsafe {
                let layout = at.add(8).cast::<D3D12_INPUT_LAYOUT_DESC>().read_unaligned();
                if layout.pInputElementDescs.is_null() {
                    return;
                }
                let elements = std::slice::from_raw_parts(layout.pInputElementDescs, layout.NumElements as usize);
                data.extend_from_slice(&layout.NumElements.to_le_bytes());
                for e in elements {
                    let name = CStr::from_ptr(e.SemanticName.0.cast()).to_bytes();
                    data.extend_from_slice(&(name.len() as u32).to_le_bytes());
                    data.extend_from_slice(name);
                    for field in [
                        e.SemanticIndex,
                        e.Format.0 as u32,
                        e.InputSlot,
                        e.AlignedByteOffset,
                        e.InputSlotClass.0 as u32,
                        e.InstanceDataStepRate,
                    ] {
                        data.extend_from_slice(&field.to_le_bytes());
                    }
                }
            }
        } else {
            // SAFETY: the caller's subobject; its data begins at +4.
            data.extend_from_slice(unsafe { std::slice::from_raw_parts(at.add(4), size.saturating_sub(4)) });
        }
        state.extend_from_slice(&kind.to_le_bytes());
        state.extend_from_slice(&(data.len() as u32).to_le_bytes());
        state.extend_from_slice(&data);
    }

    fn body(&self) -> Vec<u8> {
        let mut body = vec![self.count];
        body.extend_from_slice(&self.shaders);
        body.push(u8::from(self.state.is_some()));
        body.extend_from_slice(self.state.as_deref().unwrap_or_default());
        body
    }
}

/// This run's creations: their keys and their shaders' hashes, and what
/// of them is not looked up in the files yet (records by key, containers
/// by hash); and the pipelines a draw asked a quad mask variant of.
#[derive(Default)]
struct Noted {
    keys: HashSet<String>,
    fresh: Vec<(String, Vec<u8>)>,
    shaders: HashSet<String>,
    // The shared shader already owns its immutable container until the end of the run.
    fresh_shaders: Vec<Arc<Shader>>,
    quads: HashSet<String>,
    fresh_quads: Vec<String>,
    drawn: HashSet<String>,
    fresh_drawn: Vec<String>,
}

static NOTED: Mutex<Option<Noted>> = Mutex::new(None);

/// The title created the pipeline with `key`, described by `record`, of
/// `shaders`: put aside for the next save, with the containers of its
/// shaders, if this run has not seen the key. Nothing is kept without a
/// cache folder.
pub(crate) fn note(key: &str, record: &Record, shaders: &[Arc<Shader>]) {
    if super::blobs::dir().is_none() {
        return;
    }
    let mut noted = NOTED.lock().unwrap_or_else(|e| e.into_inner());
    let noted = noted.get_or_insert_with(Noted::default);
    if noted.keys.insert(key.to_owned()) {
        noted.fresh.push((key.to_owned(), record.body()));
        for s in shaders {
            if noted.shaders.insert(s.hash.clone()) {
                noted.fresh_shaders.push(Arc::clone(s));
            }
        }
    }
}

/// A draw asked for the quad mask variant of the pipeline with `key`.
pub(crate) fn note_quad(key: &str) {
    if super::blobs::dir().is_none() {
        return;
    }
    let mut noted = NOTED.lock().unwrap_or_else(|e| e.into_inner());
    let noted = noted.get_or_insert_with(Noted::default);
    if noted.quads.insert(key.to_owned()) {
        noted.fresh_quads.push(key.to_owned());
    }
}

/// A draw actually bound the graphics pipeline with `key`, so future runs
/// preload its host PSO into RAM during startup.
pub(crate) fn note_drawn(key: &str) {
    if super::blobs::dir().is_none() {
        return;
    }
    let mut noted = NOTED.lock().unwrap_or_else(|e| e.into_inner());
    let noted = noted.get_or_insert_with(Noted::default);
    if noted.drawn.insert(key.to_owned()) {
        noted.fresh_drawn.push(key.to_owned());
    }
}

/// Whether anything waits for a save.
pub(crate) fn waiting() -> bool {
    NOTED
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some_and(|n| {
            !n.fresh.is_empty()
                || !n.fresh_shaders.is_empty()
                || !n.fresh_quads.is_empty()
                || !n.fresh_drawn.is_empty()
        })
}

/// The files as the saves of this run know them: the keys of the list's
/// records, the hashes of the stored containers, each file's length up to
/// its last whole record, and the pipelines with a quad mask variant.
struct Disk {
    keys: HashSet<String>,
    whole: u64,
    shaders: HashSet<String>,
    shaders_whole: u64,
    quads: HashSet<String>,
    drawn: HashSet<String>,
}

static DISK: Mutex<Option<Disk>> = Mutex::new(None);

const IO_BUFFER: usize = 1024 * 1024;

/// A missing file has no entries. Propagate other errors so a subsequent
/// save retries the scan before truncating either file.
fn index_file(path: &Path, tag: &[u8; 8], key: fn(&[u8]) -> Option<String>) -> io::Result<(HashSet<String>, u64)> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok((HashSet::new(), 0)),
        Err(e) => return Err(e),
    };
    index_records(BufReader::with_capacity(IO_BUFFER, file), tag, key)
}

/// The first save only needs keys and can reuse the buffer for every record.
fn index_records(
    input: impl Read,
    tag: &[u8; 8],
    key: fn(&[u8]) -> Option<String>,
) -> io::Result<(HashSet<String>, u64)> {
    let mut keys = HashSet::new();
    let whole = read_records(input, tag, |body| {
        let Some(key) = key(body) else { return false };
        keys.insert(key);
        true
    })?;
    Ok((keys, whole))
}

/// Stop at the first incomplete or rejected record. Replay takes ownership
/// of each accepted buffer, while indexing leaves it for the next read.
fn read_records(
    mut input: impl Read,
    tag: &[u8; 8],
    mut accept: impl FnMut(&mut Vec<u8>) -> bool,
) -> io::Result<u64> {
    let mut header = Vec::new();
    input.by_ref().take(tag.len() as u64).read_to_end(&mut header)?;
    if header != tag {
        return Ok(0);
    }
    let mut whole = tag.len() as u64;
    let mut body = Vec::new();
    loop {
        let mut len = [0; 4];
        match input.read_exact(&mut len) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e),
        }
        let len = u32::from_le_bytes(len) as usize;
        body.clear();
        // Never reserve an unbounded length from a partially written header.
        if body.capacity() == 0 && len <= IO_BUFFER {
            body.reserve_exact(len);
        }
        if input.by_ref().take(len as u64).read_to_end(&mut body)? != len || !accept(&mut body) {
            break;
        }
        whole += 4 + len as u64;
    }
    Ok(whole)
}

fn load_disk(dir: &Path) -> io::Result<Disk> {
    let (keys, whole) = index_file(&dir.join(FILE), TAG, indexed_key)?;
    let (shaders, shaders_whole) = index_file(&dir.join(SHADERS_FILE), SHADERS_TAG, |body| {
        Some(blake3::hash(body).to_hex()[..16].to_owned())
    })?;
    Ok(Disk {
        keys,
        whole,
        shaders,
        shaders_whole,
        quads: read_keys(&dir.join(QUADS_FILE)),
        drawn: read_keys(&dir.join(DRAWN_FILE)),
    })
}

/// Writes `bodies`, each behind its length, at `whole` of the file at
/// `path` (behind `tag` in a new file); the file's length then.
fn append<'a>(path: &Path, whole: u64, tag: &[u8; 8], bodies: impl Iterator<Item = &'a [u8]>) -> std::io::Result<u64> {
    let mut file = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(path)?;
    file.set_len(whole)?;
    file.seek(SeekFrom::End(0))?;
    let mut out = BufWriter::with_capacity(IO_BUFFER, file);
    if whole == 0 {
        out.write_all(tag)?;
    }
    for body in bodies {
        let len = u32::try_from(body.len()).map_err(|_| std::io::ErrorKind::InvalidInput)?;
        out.write_all(&len.to_le_bytes())?;
        out.write_all(body)?;
    }
    out.flush()?;
    out.get_ref().sync_data()?;
    out.stream_position()
}

/// Keep the text lists streaming too. Repeated lines after a failed
/// append are harmless because the reader collects them into a set.
fn append_keys(path: &Path, keys: &[String]) -> io::Result<()> {
    let file = std::fs::OpenOptions::new().create(true).append(true).open(path)?;
    let mut out = BufWriter::new(file);
    for key in keys {
        writeln!(out, "{key}")?;
    }
    out.flush()
}

fn read_keys(path: &Path) -> HashSet<String> {
    let Ok(file) = std::fs::File::open(path) else { return HashSet::new() };
    BufReader::new(file).lines().map_while(Result::ok).filter(|line| !line.is_empty()).collect()
}

/// Appends what was put aside and the files lack: the containers first,
/// so that the list names no shader the store has not. How many creations
/// it wrote and how many the list holds then; `None` with no cache folder
/// or nothing put aside. What a failed write leaves unwritten is put aside
/// again.
pub(crate) fn save() -> Option<std::io::Result<(usize, usize)>> {
    let dir = super::blobs::dir()?;
    // Held over the writes: one save at a time.
    let mut disk = DISK.lock().unwrap_or_else(|e| e.into_inner());
    let disk = match disk.as_mut() {
        Some(disk) => disk,
        None if !waiting() => return None,
        None => match load_disk(dir) {
            Ok(index) => disk.insert(index),
            Err(e) => return Some(Err(e)),
        },
    };
    let (fresh, fresh_shaders, fresh_quads, fresh_drawn) = {
        let mut noted = NOTED.lock().unwrap_or_else(|e| e.into_inner());
        let noted = noted.as_mut()?;
        (
            std::mem::take(&mut noted.fresh),
            std::mem::take(&mut noted.fresh_shaders),
            std::mem::take(&mut noted.fresh_quads),
            std::mem::take(&mut noted.fresh_drawn),
        )
    };
    if fresh.is_empty() && fresh_shaders.is_empty() && fresh_quads.is_empty() && fresh_drawn.is_empty() {
        return None;
    }
    let new_shaders: Vec<_> = fresh_shaders.into_iter().filter(|s| !disk.shaders.contains(&s.hash)).collect();
    let new: Vec<_> = fresh.into_iter().filter(|(key, _)| !disk.keys.contains(key)).collect();
    let new_quads: Vec<_> = fresh_quads.into_iter().filter(|key| !disk.quads.contains(key)).collect();
    let new_drawn: Vec<_> = fresh_drawn.into_iter().filter(|key| !disk.drawn.contains(key)).collect();
    let put_back = |new_shaders, new, new_quads: Vec<String>, new_drawn: Vec<String>| {
        if let Some(noted) = NOTED.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            noted.fresh_shaders.extend::<Vec<_>>(new_shaders);
            noted.fresh.extend::<Vec<_>>(new);
            noted.fresh_quads.extend(new_quads);
            noted.fresh_drawn.extend(new_drawn);
        }
    };
    if !new_shaders.is_empty() {
        let bodies = new_shaders.iter().map(|s| s.container.as_slice());
        match append(&dir.join(SHADERS_FILE), disk.shaders_whole, SHADERS_TAG, bodies) {
            Ok(whole) => {
                disk.shaders_whole = whole;
                disk.shaders.extend(new_shaders.into_iter().map(|s| s.hash.clone()));
            }
            Err(e) => {
                put_back(new_shaders, new, new_quads, new_drawn);
                return Some(Err(e));
            }
        }
    }
    if !new.is_empty() {
        match append(&dir.join(FILE), disk.whole, TAG, new.iter().map(|(_, body)| body.as_slice())) {
            Ok(whole) => disk.whole = whole,
            Err(e) => {
                put_back(Vec::new(), new, new_quads, new_drawn);
                return Some(Err(e));
            }
        }
    }
    let count = new.len();
    disk.keys.extend(new.into_iter().map(|(key, _)| key));
    if !new_quads.is_empty() {
        match append_keys(&dir.join(QUADS_FILE), &new_quads) {
            Ok(()) => disk.quads.extend(new_quads),
            Err(e) => {
                put_back(Vec::new(), Vec::new(), new_quads, new_drawn);
                return Some(Err(e));
            }
        }
    }
    if !new_drawn.is_empty() {
        match append_keys(&dir.join(DRAWN_FILE), &new_drawn) {
            Ok(()) => disk.drawn.extend(new_drawn),
            Err(e) => {
                put_back(Vec::new(), Vec::new(), Vec::new(), new_drawn);
                return Some(Err(e));
            }
        }
    }
    Some(Ok((count, disk.keys.len())))
}

/// (vodka 0.6.3's reading, `LARP_REPLAY_SHADERS_ONCE` unset.) The stored
/// containers of a file's bytes by their hash as logged, and
/// the length up to the last whole one. Parallelizes blake3 hashing across
/// up to 8 threads for large shader stores (`larpcity/larp#4038`).
fn parse_shaders_copied(bytes: &[u8]) -> (HashMap<String, Vec<u8>>, u64) {
    if !bytes.starts_with(SHADERS_TAG) {
        return (HashMap::new(), 0);
    }
    let mut at = Reader(&bytes[SHADERS_TAG.len()..]);
    let mut whole = SHADERS_TAG.len();
    let mut slices: Vec<&[u8]> = Vec::new();
    while let Some(container) = at.u32().and_then(|len| at.bytes(len as usize)) {
        whole += 4 + container.len();
        slices.push(container);
    }
    if slices.is_empty() {
        return (HashMap::new(), whole as u64);
    }
    let max_threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    let threads = max_threads.min(slices.len() / 64).max(1);
    let mut stored = HashMap::with_capacity(slices.len());
    if threads <= 1 || bytes.len() < 256 * 1024 {
        for container in slices {
            stored.insert(blake3::hash(container).to_hex()[..16].to_owned(), container.to_vec());
        }
        return (stored, whole as u64);
    }
    let chunk_size = (slices.len() / (threads * 4)).clamp(16, 256);
    let chunks: Vec<&[&[u8]]> = slices.chunks(chunk_size).collect();
    let next_chunk = std::sync::atomic::AtomicUsize::new(0);
    let results: Vec<Mutex<Option<Vec<String>>>> = (0..chunks.len()).map(|_| Mutex::new(None)).collect();
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let idx = next_chunk.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let Some(&chunk) = chunks.get(idx) else { break };
                let mut hashes = Vec::with_capacity(chunk.len());
                for &container in chunk {
                    hashes.push(blake3::hash(container).to_hex()[..16].to_owned());
                }
                *results[idx].lock().unwrap_or_else(|e| e.into_inner()) = Some(hashes);
            });
        }
    });
    for (chunk, slot) in chunks.into_iter().zip(results) {
        let hashes = slot.into_inner().unwrap_or_else(|e| e.into_inner()).expect("all chunks hashed");
        for (&container, hash) in chunk.iter().zip(hashes) {
            stored.insert(hash, container.to_vec());
        }
    }
    (stored, whole as u64)
}

/// (JLVI, `LARP_REPLAY_SHADERS_ONCE=1`; vodka PR #698 by Altroo, not merged
/// upstream.) Read complete records directly into the buffers replay will hand to the
/// shared shader table. A torn tail stops at the same offset as the save index.
fn parse_shaders(input: impl Read) -> io::Result<(HashMap<String, StoredShader>, u64)> {
    let mut containers = Vec::new();
    let whole = read_records(input, SHADERS_TAG, |body| {
        // A zero-filled tail encodes a run of identical empty records.
        // Count every length field without allocating an entry for each one.
        if body.is_empty() && containers.last().is_some_and(Vec::is_empty) {
            return true;
        }
        // Oversized records grew incrementally. Do not pin their spare
        // capacity in the shared table for the rest of the run.
        body.shrink_to_fit();
        containers.push(std::mem::take(body));
        true
    })?;
    let mut stored = HashMap::with_capacity(containers.len());
    if containers.is_empty() {
        return Ok((stored, whole));
    }
    let max_threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(8);
    let threads = max_threads.min(containers.len() / 64).max(1);
    if threads <= 1 || whole < 256 * 1024 {
        for container in containers {
            let shader = StoredShader::new(container);
            stored.insert(shader.full.to_hex()[..16].to_owned(), shader);
        }
        return Ok((stored, whole));
    }

    // Hash independent batches in parallel. Insert in file order so a repeated
    // short key still selects the last complete record.
    let chunk_size = (containers.len() / (threads * 4)).clamp(16, 256);
    let count = containers.len().div_ceil(chunk_size);
    let mut results: Vec<Vec<StoredShader>> = (0..count).map(|_| Vec::new()).collect();
    let work = Mutex::new(containers.chunks_mut(chunk_size).zip(&mut results));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| loop {
                let Some((chunk, output)) = work.lock().unwrap_or_else(|e| e.into_inner()).next() else {
                    break;
                };
                output.extend(chunk.iter_mut().map(|bytes| StoredShader::new(std::mem::take(bytes))));
            });
        }
    });
    for shader in results.into_iter().flatten() {
        stored.insert(shader.full.to_hex()[..16].to_owned(), shader);
    }
    Ok((stored, whole))
}

/// A listed shader may be used by thousands of pipelines. The listing thread
/// hands over its bytes once and caches the shared shader for this replay.
/// The short key identifies a record in this file. The shared table still
/// compares full content hashes with shaders supplied by the title.
pub(crate) struct StoredShader {
    full: blake3::Hash,
    bytes: Cell<Vec<u8>>,
    shader: OnceCell<Arc<Shader>>,
}

impl StoredShader {
    fn new(bytes: Vec<u8>) -> Self {
        Self { full: blake3::hash(&bytes), bytes: Cell::new(bytes), shader: OnceCell::new() }
    }

    pub(crate) fn resolve(&self, stage: &'static str) -> Arc<Shader> {
        self.shader
            .get_or_init(|| super::hashed_shader(stage, Cow::Owned(self.bytes.take()), self.full))
            .clone()
    }
}

/// The containers replay resolves the listed creations' shaders from, by
/// their hash as logged.
pub(crate) enum Containers {
    /// vodka 0.6.3's (`LARP_REPLAY_SHADERS_ONCE` unset, the default): the
    /// whole file read at once, each container copied out of it, and each
    /// reference to one hashed and looked up in the shared table again.
    Copied(HashMap<String, Vec<u8>>),
    /// vodka PR #698's (`LARP_REPLAY_SHADERS_ONCE=1`): each container read
    /// into its own buffer, handed to the shared table once, resolved once.
    Stored(HashMap<String, StoredShader>),
}

impl Containers {
    /// The shared shader of the container `hash` names (the first stage
    /// that made it keeps its stage, as before); `None` if the store has none.
    pub(crate) fn resolve(&self, hash: &str, stage: &'static str) -> Option<Arc<Shader>> {
        match self {
            Self::Copied(copied) => copied.get(hash).map(|container| super::shader(stage, Cow::Borrowed(container))),
            Self::Stored(stored) => stored.get(hash).map(|shader| shader.resolve(stage)),
        }
    }

    #[cfg(test)]
    fn len(&self) -> usize {
        match self {
            Self::Copied(copied) => copied.len(),
            Self::Stored(stored) => stored.len(),
        }
    }
}

/// The container of every shader a listed creation names, by its hash as
/// logged; empty with no cache folder or no file. An unreadable store
/// leaves the title to supply its shaders.
pub(crate) fn containers() -> Containers {
    let once = crate::perf_flags::replay_shaders_once();
    let empty = || if once { Containers::Stored(HashMap::new()) } else { Containers::Copied(HashMap::new()) };
    let Some(dir) = super::blobs::dir() else { return empty() };
    if !once {
        return Containers::Copied(parse_shaders_copied(&std::fs::read(dir.join(SHADERS_FILE)).unwrap_or_default()).0);
    }
    let Ok(file) = std::fs::File::open(dir.join(SHADERS_FILE)) else { return empty() };
    let capacity = file.metadata().map_or(IO_BUFFER, |m| m.len().min(IO_BUFFER as u64) as usize);
    Containers::Stored(parse_shaders(BufReader::with_capacity(capacity, file)).unwrap_or_default().0)
}

#[cfg(test)]
mod replay_tests {
    use super::*;

    #[test]
    fn replay_stops_at_each_torn_length_or_body_without_losing_the_previous_record() {
        let mut file = SHADERS_TAG.to_vec();
        let mut ends = vec![file.len()];
        for bytes in [b"first".as_slice(), b"", b"second", b"first"] {
            file.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            file.extend_from_slice(bytes);
            ends.push(file.len());
        }
        for end in 0..=file.len() {
            let (shaders, whole) = parse_shaders(&file[..end]).unwrap();
            let complete = ends.partition_point(|&size| size <= end);
            assert_eq!(whole, ends[..complete].last().copied().unwrap_or(0) as u64);
            assert_eq!(shaders.len(), complete.saturating_sub(1).min(3));
            if complete >= 2 {
                let key = blake3::hash(b"first").to_hex();
                assert_eq!(shaders[&key[..16]].bytes.take(), b"first");
            }
        }
        file[0] ^= 1;
        let (shaders, whole) = parse_shaders(file.as_slice()).unwrap();
        assert!(shaders.is_empty());
        assert_eq!(whole, 0);
    }

    #[test]
    fn replay_keeps_one_empty_shader_across_a_zero_filled_run() {
        let mut file = SHADERS_TAG.to_vec();
        file.resize(file.len() + 4 * 65536, 0);
        file.extend_from_slice(&3u32.to_le_bytes());
        file.extend_from_slice(b"end");

        let (shaders, whole) = parse_shaders(file.as_slice()).unwrap();
        assert_eq!(whole, file.len() as u64);
        assert_eq!(shaders.len(), 2);
        assert!(shaders.capacity() < 64);
        for bytes in [b"".as_slice(), b"end"] {
            let key = blake3::hash(bytes).to_hex();
            assert_eq!(shaders[&key[..16]].bytes.take(), bytes);
        }
    }

    #[test]
    fn replay_reads_large_containers_across_buffers_and_propagates_io_errors() {
        struct Failed;
        impl Read for Failed {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::ErrorKind::PermissionDenied.into())
            }
        }

        let mut file = SHADERS_TAG.to_vec();
        let bytes = vec![42; IO_BUFFER + 3];
        file.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        file.extend_from_slice(&bytes);
        let (replay, whole) = parse_shaders(BufReader::with_capacity(31, file.as_slice())).unwrap();
        assert_eq!(whole, file.len() as u64);
        let hash = blake3::hash(&bytes).to_hex();
        let stored = &replay[&hash[..16]];
        assert_eq!(stored.bytes.take(), bytes);
        for end in [3, SHADERS_TAG.len() + 1, file.len() - 1, file.len()] {
            let error = parse_shaders(file[..end].chain(Failed)).err().unwrap();
            assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        }
    }

    #[test]
    fn replay_hands_off_the_container_once_and_shares_the_result() {
        let bytes = b"stored vertex shader for replay".to_vec();
        let ptr = bytes.as_ptr();
        let stored = StoredShader::new(bytes);
        assert!(stored.shader.get().is_none());

        let first = stored.resolve("vertex");
        assert_eq!(first.container.as_ptr(), ptr);
        assert!(stored.bytes.take().is_empty());
        assert!(Arc::ptr_eq(stored.shader.get().unwrap(), &first));
        let again = stored.resolve("pixel");
        assert!(Arc::ptr_eq(&again, &first));
        assert_eq!(again.stage, "vertex");

        let live = super::super::shader("vertex", Cow::Borrowed(b"stored vertex shader for replay"));
        assert!(Arc::ptr_eq(&live, &first));
    }

    #[test]
    fn replay_reuses_a_title_shader_and_discards_the_duplicate_bytes() {
        let mut bytes = b"shader already supplied by title".to_vec();
        let live = super::super::shader("pixel", Cow::Borrowed(&bytes));
        let stored = StoredShader::new(bytes.clone());
        bytes.fill(0);

        let replayed = stored.resolve("compute");
        assert_eq!(replayed.stage, "pixel");
        assert!(Arc::ptr_eq(&live, &replayed));
        assert_eq!(replayed.container, b"shader already supplied by title");
        assert!(stored.bytes.take().is_empty());
    }

    /// (JLVI, `LARP_REPLAY_SHADERS_ONCE`.) vodka 0.6.3's reading (the
    /// default) and PR #698's read the same containers under the same
    /// hashes and stop at the same length, at every length of a file with
    /// a repeated and an empty container, and of a bigger one.
    #[test]
    fn copied_and_stored_replays_read_the_same_containers() {
        let mut small = SHADERS_TAG.to_vec();
        for bytes in [b"first".as_slice(), b"", b"second", b"first", b"", b"third!"] {
            small.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            small.extend_from_slice(bytes);
        }
        let mut big = SHADERS_TAG.to_vec();
        for i in 0..300u32 {
            let len = (i as usize * 37) % 3000;
            big.extend_from_slice(&(len as u32).to_le_bytes());
            big.extend((0..len).map(|j| (j as u32 ^ i) as u8));
        }
        let ends = (0..=small.len()).map(|end| (&small, end)).chain([(&big, big.len()), (&big, big.len() - 7)]);
        for (file, end) in ends {
            let (copied, copied_whole) = parse_shaders_copied(&file[..end]);
            let (stored, stored_whole) = parse_shaders(&file[..end]).unwrap();
            assert_eq!(copied_whole, stored_whole, "end {end}");
            assert_eq!(copied.len(), stored.len(), "end {end}");
            for (hash, bytes) in &copied {
                let shader = &stored[hash];
                assert_eq!(&shader.full.to_hex()[..16], hash.as_str());
                assert_eq!(&shader.bytes.take(), bytes, "end {end}, {hash}");
            }
        }
    }

    /// (JLVI.) Both kinds of containers resolve a hash to the one shared
    /// shader of those bytes, whoever made it first.
    #[test]
    fn copied_and_stored_containers_resolve_to_the_shared_shader() {
        let bytes = b"one container, resolved both ways".to_vec();
        let hash = blake3::hash(&bytes).to_hex()[..16].to_owned();
        let copied = Containers::Copied(HashMap::from([(hash.clone(), bytes.clone())]));
        let stored = Containers::Stored(HashMap::from([(hash.clone(), StoredShader::new(bytes.clone()))]));
        assert_eq!((copied.len(), stored.len()), (1, 1));
        let first = copied.resolve(&hash, "vertex").unwrap();
        let again = copied.resolve(&hash, "pixel").unwrap();
        let other = stored.resolve(&hash, "pixel").unwrap();
        assert!(Arc::ptr_eq(&first, &again) && Arc::ptr_eq(&first, &other));
        assert_eq!(first.stage, "vertex");
        assert_eq!(first.container, bytes);
        assert!(copied.resolve("0000000000000000", "vertex").is_none());
        assert!(stored.resolve("0000000000000000", "vertex").is_none());
    }

    /// (JLVI.) Off unless asked: vodka 0.6.3's reading of the store.
    #[test]
    fn replay_shaders_once_is_off_by_default() {
        if std::env::var_os("LARP_REPLAY_SHADERS_ONCE").is_none() {
            assert!(!crate::perf_flags::replay_shaders_once());
            assert!(matches!(containers(), Containers::Copied(_)));
        }
    }
}

/// The keys of the pipelines a draw of some run asked a quad mask variant
/// of.
pub(crate) fn quads() -> HashSet<String> {
    let Some(dir) = super::blobs::dir() else { return HashSet::new() };
    read_keys(&dir.join(QUADS_FILE))
}

/// The keys of the graphics pipelines actually drawn in earlier runs.
pub(crate) fn drawn() -> HashSet<String> {
    let Some(dir) = super::blobs::dir() else { return HashSet::new() };
    read_keys(&dir.join(DRAWN_FILE))
}

type Shaders = Vec<(&'static str, String)>;

/// One creation read back from the file.
pub(crate) struct Listed {
    /// Stage and container hash, as `Shader` has them.
    pub(crate) shaders: Shaders,
    /// Validated subobjects in file order. An empty stream is distinct from no stream.
    state: Option<Rc<Stream>>,
}

/// The reader shares byte-identical streams within one file. A pending
/// pipeline keeps the decoded state alive. The index only needs a weak
/// reference so a key lookup alone never pins a full description.
///
/// (JLVI, vodka PR #701 by Altroo, not merged upstream.) Shared only with
/// `LARP_REPLAY_SHARED_STATES=1` ([`parse_with`]); by default each record
/// has its stream of its own, decoded again at each ask, as vodka 0.6.3's
/// records were. Either way a stream is decoded as vodka 0.6.3 decoded it:
/// the same graphics state, the same key.
struct Stream {
    bytes: Box<[u8]>,
    decoded: std::cell::RefCell<Weak<GraphicsState>>,
}

impl Stream {
    fn new(bytes: &[u8]) -> Rc<Self> {
        Rc::new(Self { bytes: Box::from(bytes), decoded: Default::default() })
    }

    fn decode(bytes: &[u8]) -> Option<GraphicsState> {
        let mut at = Reader(bytes);
        let mut graphics = GraphicsState::default();
        while !at.0.is_empty() {
            let (kind, data) = at.subobject()?;
            if kind == INPUT_LAYOUT {
                let Some((names, elements)) = input_layout(data) else { continue };
                let layout =
                    D3D12_INPUT_LAYOUT_DESC { pInputElementDescs: elements.as_ptr(), NumElements: elements.len() as u32 };
                let mut subobject = [0u64; 3];
                subobject[0] = u64::from(kind);
                // SAFETY: the layout fits at +8 of the 24 bytes; the state
                // copies the elements and their names (`names` and
                // `elements` live until after the call).
                unsafe {
                    subobject.as_mut_ptr().cast::<u8>().add(8).cast::<D3D12_INPUT_LAYOUT_DESC>().write_unaligned(layout);
                    graphics.read(kind, subobject.as_ptr().cast());
                }
                drop(names);
            } else {
                // The type, then the data as the title had it at +4; the
                // room of the largest subobject, so a short record reads
                // zeros.
                let mut subobject = [0u8; 4 + 336];
                subobject[..4].copy_from_slice(&kind.to_le_bytes());
                let len = data.len().min(336);
                subobject[4..4 + len].copy_from_slice(&data[..len]);
                // SAFETY: a whole subobject of any type the state reads.
                unsafe { graphics.read(kind, subobject.as_ptr()) };
            }
        }
        Some(graphics)
    }
}

impl Listed {
    pub(crate) fn graphics(&self) -> Option<Arc<GraphicsState>> {
        let stream = self.state.as_ref()?;
        if let Some(state) = stream.decoded.borrow().upgrade() {
            return Some(state);
        }
        let state = Arc::new(Stream::decode(&stream.bytes)?);
        if Rc::strong_count(stream) > 1 {
            stream.decoded.replace(Arc::downgrade(&state));
        }
        Some(state)
    }

    /// The key the title pipeline has across runs (`make::key_of`).
    pub(crate) fn key(&self) -> String {
        // Decode by value so key-only scans leave no Arc allocations behind.
        let graphics = self.state.as_ref().and_then(|stream| Stream::decode(&stream.bytes));
        record_key(&self.shaders, graphics.as_ref())
    }
}

/// An input layout's names and elements from a record's data.
fn input_layout(data: &[u8]) -> Option<(Vec<CString>, Vec<D3D12_INPUT_ELEMENT_DESC>)> {
    let mut at = Reader(data);
    let count = at.u32()?;
    let mut names = Vec::new();
    let mut fields = Vec::new();
    for _ in 0..count {
        let len = at.u32()? as usize;
        names.push(CString::new(at.bytes(len)?).ok()?);
        fields.push([at.u32()?, at.u32()?, at.u32()?, at.u32()?, at.u32()?, at.u32()?]);
    }
    let elements = names
        .iter()
        .zip(fields)
        .map(|(name, f)| D3D12_INPUT_ELEMENT_DESC {
            SemanticName: PCSTR(name.as_ptr().cast()),
            SemanticIndex: f[0],
            Format: DXGI_FORMAT(f[1] as i32),
            InputSlot: f[2],
            AlignedByteOffset: f[3],
            InputSlotClass: D3D12_INPUT_CLASSIFICATION(f[4] as i32),
            InstanceDataStepRate: f[5],
        })
        .collect();
    Some((names, elements))
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        Some(taken)
    }

    fn subobject(&mut self) -> Option<(u32, &'a [u8])> {
        let kind = self.u32()?;
        let len = self.u32()?;
        Some((kind, self.bytes(len as usize)?))
    }

    fn u8(&mut self) -> Option<u8> {
        self.bytes(1).map(|b| b[0])
    }

    fn u32(&mut self) -> Option<u32> {
        self.bytes(4).and_then(|b| b.try_into().ok()).map(u32::from_le_bytes)
    }

    fn u64(&mut self) -> Option<u64> {
        self.bytes(8).and_then(|b| b.try_into().ok()).map(u64::from_le_bytes)
    }
}

/// Both readers use the same header. The remaining bytes belong to the stream.
fn header(body: &[u8]) -> Option<(Shaders, Option<&[u8]>)> {
    let mut at = Reader(body);
    let count = at.u8()?;
    let mut shaders = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        let stage = *STAGES.get(usize::from(at.u8()?))?;
        shaders.push((stage, format!("{:016x}", at.u64()?)));
    }
    Some((shaders, (at.u8()? != 0).then_some(at.0)))
}

fn record_key(shaders: &[(&str, String)], graphics: Option<&GraphicsState>) -> String {
    super::make::key_of(shaders.iter().map(|(stage, hash)| (*stage, hash.as_str())), graphics)
}

/// The save index reuses the record buffer. Decode directly from that borrow.
fn indexed_key(body: &[u8]) -> Option<String> {
    let (shaders, bytes) = header(body)?;
    let graphics = match bytes {
        Some(bytes) => Some(Stream::decode(bytes)?),
        None => None,
    };
    Some(record_key(&shaders, graphics.as_ref()))
}

/// One record's body; `streams`: the file's streams so far, to share an
/// identical one (`LARP_REPLAY_SHARED_STATES`), or `None`.
fn listed<'a>(body: &'a [u8], streams: Option<&mut HashMap<&'a [u8], Rc<Stream>>>) -> Option<Listed> {
    let (shaders, bytes) = header(body)?;
    let state = if let Some(bytes) = bytes {
        // Validate before interning so replay stops at the same record as the save index.
        let mut at = Reader(bytes);
        while !at.0.is_empty() {
            at.subobject()?;
        }
        Some(match streams {
            Some(streams) => Rc::clone(streams.entry(bytes).or_insert_with(|| Stream::new(bytes))),
            None => Stream::new(bytes),
        })
    } else {
        None
    };
    Some(Listed { shaders, state })
}

/// The records of a file's bytes, and the length up to the last whole one
/// (0 for a file of another tag, or none).
fn parse(bytes: &[u8]) -> (Vec<Listed>, u64) {
    parse_with(bytes, crate::perf_flags::replay_shared_states())
}

/// [`parse`]; `share`: identical streams shared (`LARP_REPLAY_SHARED_STATES`).
fn parse_with(bytes: &[u8], share: bool) -> (Vec<Listed>, u64) {
    // Borrow the keys from the input. Only complete stream bytes survive parsing.
    let mut streams = HashMap::new();
    let mut records = Vec::new();
    if !bytes.starts_with(TAG) {
        return (records, 0);
    }
    let mut at = Reader(&bytes[TAG.len()..]);
    let mut whole = TAG.len();
    while let Some(record) = at.u32().and_then(|len| Some((len, at.bytes(len as usize)?))).and_then(|(len, body)| {
        listed(body, share.then_some(&mut streams)).map(|l| (len, l))
    }) {
        whole += 4 + record.0 as usize;
        records.push(record.1);
    }
    (records, whole as u64)
}

#[cfg(test)]
mod stream_tests {
    use super::*;

    fn push(file: &mut Vec<u8>, shader: u64, state: Option<&[u8]>) {
        let mut record = Record::new(state.is_some());
        record.count = 1;
        record.shaders.push(0);
        record.shaders.extend_from_slice(&shader.to_le_bytes());
        record.state = state.map(<[u8]>::to_vec);
        let body = record.body();
        file.extend_from_slice(&(body.len() as u32).to_le_bytes());
        file.extend_from_slice(&body);
    }

    fn subobject(kind: u32, data: &[u8]) -> Vec<u8> {
        let mut out = kind.to_le_bytes().to_vec();
        out.extend_from_slice(&(data.len() as u32).to_le_bytes());
        out.extend_from_slice(data);
        out
    }

    #[test]
    fn only_identical_streams_share_live_graphics_across_shaders() {
        let mut file = TAG.to_vec();
        let mut layout = 1u32.to_le_bytes().to_vec();
        layout.extend_from_slice(&8u32.to_le_bytes());
        layout.extend_from_slice(b"POSITION");
        for field in [0u32, 28, 0, 0, 0, 0] {
            layout.extend_from_slice(&field.to_le_bytes());
        }
        let mut stream = subobject(INPUT_LAYOUT, &layout);
        stream.extend(subobject(9, &42u32.to_le_bytes()));
        push(&mut file, 1, Some(&stream));
        push(&mut file, 2, Some(&stream));
        stream.extend(subobject(9, &73u32.to_le_bytes()));
        push(&mut file, 1, Some(&stream));

        let (records, whole) = parse_with(&file, true);
        assert_eq!(whole, file.len() as u64);
        let (keys, saved) = index_records(file.as_slice(), TAG, indexed_key).unwrap();
        assert_eq!(saved, whole);
        assert_eq!(keys, records.iter().map(Listed::key).collect());
        drop(file);
        let key = records[0].key();
        let stream = records[0].state.as_ref().unwrap();
        assert!(stream.decoded.borrow().ptr_eq(&Weak::new()));
        let first = records[0].graphics().unwrap();
        assert!(first.describe().contains("POSITION"));
        assert!(Arc::ptr_eq(&first, &records[1].graphics().unwrap()));
        assert_ne!(records[0].key(), records[1].key());
        assert_ne!(records[0].key(), records[2].key());
        let weak = Arc::downgrade(&first);
        drop(first);
        assert!(weak.upgrade().is_none());
        let rebuilt = records[0].graphics().unwrap();
        let shaders = records[0].shaders.iter().map(|(stage, hash)| (*stage, hash.as_str()));
        assert_eq!(super::super::make::key_of(shaders, Some(&rebuilt)), key);
    }

    #[test]
    fn empty_stream_and_absent_stream_stay_distinct() {
        let mut file = TAG.to_vec();
        push(&mut file, 1, None);
        push(&mut file, 1, Some(&[]));
        let (records, _) = parse_with(&file, true);
        assert!(records[0].graphics().is_none());
        assert_eq!(records[1].graphics().unwrap().describe(), GraphicsState::default().describe());
        assert_ne!(records[0].key(), records[1].key());
        let (keys, saved) = index_records(file.as_slice(), TAG, indexed_key).unwrap();
        assert_eq!(saved, file.len() as u64);
        assert_eq!(keys, HashSet::from([records[0].key(), records[1].key()]));
    }

    #[test]
    fn incomplete_subobject_stops_the_file_at_the_last_whole_record() {
        let mask = subobject(9, &42u32.to_le_bytes());
        for len in 1..mask.len() {
            let mut file = TAG.to_vec();
            push(&mut file, 1, Some(&mask));
            let valid = file.len();
            push(&mut file, 2, Some(&mask[..len]));
            push(&mut file, 3, Some(&mask));
            let (records, whole) = parse_with(&file, true);
            assert_eq!((records.len(), whole), (1, valid as u64));
            let (unshared, unshared_whole) = parse_with(&file, false);
            assert_eq!((unshared.len(), unshared_whole), (1, valid as u64));
            let (keys, saved) = index_records(file.as_slice(), TAG, indexed_key).unwrap();
            assert_eq!(saved, whole);
            assert_eq!(keys, HashSet::from([records[0].key()]));
        }
    }

    /// vodka 0.6.3's reading of a record (before PR #701), kept here to
    /// check that no key changes.
    fn legacy_key(body: &[u8]) -> Option<String> {
        let mut at = Reader(body);
        let mut shaders = Vec::new();
        for _ in 0..at.u8()? {
            let stage = *STAGES.get(usize::from(at.u8()?))?;
            shaders.push((stage, format!("{:016x}", at.u64()?)));
        }
        let state = match at.u8()? {
            0 => None,
            _ => {
                let mut state = Vec::new();
                while !at.0.is_empty() {
                    let kind = at.u32()?;
                    let len = at.u32()? as usize;
                    state.push((kind, at.bytes(len)?.to_vec()));
                }
                Some(state)
            }
        };
        let graphics = state.map(|state| {
            let mut graphics = Box::new(GraphicsState::default());
            for (kind, data) in &state {
                if *kind == INPUT_LAYOUT {
                    let Some((names, elements)) = input_layout(data) else { continue };
                    let layout = D3D12_INPUT_LAYOUT_DESC {
                        pInputElementDescs: elements.as_ptr(),
                        NumElements: elements.len() as u32,
                    };
                    let mut subobject = [0u64; 3];
                    subobject[0] = u64::from(*kind);
                    // SAFETY: as vodka 0.6.3's `Listed::graphics`.
                    unsafe {
                        subobject.as_mut_ptr().cast::<u8>().add(8).cast::<D3D12_INPUT_LAYOUT_DESC>().write_unaligned(layout);
                        graphics.read(*kind, subobject.as_ptr().cast());
                    }
                    drop(names);
                } else {
                    let mut subobject = [0u8; 4 + 336];
                    subobject[..4].copy_from_slice(&kind.to_le_bytes());
                    let len = data.len().min(336);
                    subobject[4..4 + len].copy_from_slice(&data[..len]);
                    // SAFETY: as vodka 0.6.3's `Listed::graphics`.
                    unsafe { graphics.read(*kind, subobject.as_ptr()) };
                }
            }
            graphics
        });
        Some(super::super::make::key_of(shaders.iter().map(|(stage, hash)| (*stage, hash.as_str())), graphics.as_deref()))
    }

    /// A record's body of random shaders and subobjects (`seed` moves on).
    fn random_body(seed: &mut u64) -> Vec<u8> {
        let mut next = |n: u64| {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 7;
            *seed ^= *seed << 17;
            *seed % n
        };
        let mut body = Vec::new();
        let count = next(4) as u8;
        body.push(count);
        for _ in 0..count {
            // Now and then a stage that does not exist: the record does not read.
            let stage = if next(50) == 0 { 200 } else { next(STAGES.len() as u64) as u8 };
            body.push(stage);
            body.extend_from_slice(&next(u64::MAX).to_le_bytes());
        }
        body.push([0, 1, 7][next(3) as usize]);
        for _ in 0..next(7) {
            let kind = [8u32, 9, 10, 11, 12, 12, 13, 14, 15, 16, 17, 21, 99][next(13) as usize];
            let data: Vec<u8> = if kind == INPUT_LAYOUT && next(4) != 0 {
                let mut layout = Vec::new();
                let elements = next(4) as u32;
                layout.extend_from_slice(&elements.to_le_bytes());
                for e in 0..elements {
                    let name: &[u8] = [b"POSITION".as_slice(), b"TEXCOORD", b"NOR\0MAL", b""][next(4) as usize];
                    layout.extend_from_slice(&(name.len() as u32).to_le_bytes());
                    layout.extend_from_slice(name);
                    for field in [e, next(100) as u32, next(4) as u32, 4 * e, next(2) as u32, 0] {
                        layout.extend_from_slice(&field.to_le_bytes());
                    }
                }
                layout
            } else {
                // Short, whole or longer than the largest subobject (336).
                let len = [0, 3, 4, 16, 100, 336, 400][next(7) as usize];
                (0..len).map(|_| next(256) as u8).collect()
            };
            body.extend_from_slice(&kind.to_le_bytes());
            body.extend_from_slice(&(data.len() as u32).to_le_bytes());
            body.extend_from_slice(&data);
        }
        // Now and then a torn subobject: the record does not read.
        if next(40) == 0 {
            body.truncate(body.len().saturating_sub(1 + next(6) as usize));
        }
        body
    }

    /// (JLVI, PR #701, `LARP_REPLAY_SHARED_STATES`.) The keys of 3,000
    /// random records, read the way vodka 0.6.3 read them, by the save
    /// index (`indexed_key`) and by replay, shared or not: the same, and
    /// the same records left unread. A changed key would miss every blob.
    #[test]
    fn replay_keys_are_vodka_0_6_3_keys_shared_or_not() {
        let mut seed = 0x2545_F491_4F6C_DD1D_u64;
        let mut file = TAG.to_vec();
        let mut kept = Vec::new();
        let (mut read, mut unread) = (0, 0);
        for _ in 0..3000 {
            let body = random_body(&mut seed);
            let legacy = legacy_key(&body);
            assert_eq!(indexed_key(&body), legacy, "{body:?}");
            if let Some(key) = legacy {
                read += 1;
                file.extend_from_slice(&(body.len() as u32).to_le_bytes());
                file.extend_from_slice(&body);
                kept.push(key);
            } else {
                unread += 1;
            }
        }
        assert!(read > 2000 && unread > 50, "{read} records read, {unread} not");
        for share in [true, false] {
            let (records, whole) = parse_with(&file, share);
            assert_eq!(whole, file.len() as u64);
            assert_eq!(records.iter().map(Listed::key).collect::<Vec<_>>(), kept);
            for (record, key) in records.iter().zip(&kept) {
                let shaders = record.shaders.iter().map(|(stage, hash)| (*stage, hash.as_str()));
                assert_eq!(&super::super::make::key_of(shaders, record.graphics().as_deref()), key);
            }
        }
    }

    /// (JLVI.) Unshared, no two records hold the same stream or state.
    #[test]
    fn unshared_replay_keeps_each_record_its_own_state() {
        let mut file = TAG.to_vec();
        let stream = subobject(9, &42u32.to_le_bytes());
        push(&mut file, 1, Some(&stream));
        push(&mut file, 2, Some(&stream));
        let (records, _) = parse_with(&file, false);
        let (a, b) = (records[0].state.as_ref().unwrap(), records[1].state.as_ref().unwrap());
        assert!(!Rc::ptr_eq(a, b));
        assert!(!Arc::ptr_eq(&records[0].graphics().unwrap(), &records[1].graphics().unwrap()));
        assert!(a.decoded.borrow().upgrade().is_none());
        let (shared, _) = parse_with(&file, true);
        assert!(Rc::ptr_eq(shared[0].state.as_ref().unwrap(), shared[1].state.as_ref().unwrap()));
    }

    /// (JLVI.) Off unless asked: each record its own state, as vodka 0.6.3.
    #[test]
    fn replay_shared_states_is_off_by_default() {
        if std::env::var_os("LARP_REPLAY_SHARED_STATES").is_none() {
            assert!(!crate::perf_flags::replay_shared_states());
        }
    }
}

/// Every creation the file holds; empty with no cache
/// folder or no file.
pub(crate) fn list() -> Vec<Listed> {
    let Some(dir) = super::blobs::dir() else { return Vec::new() };
    parse(&std::fs::read(dir.join(FILE)).unwrap_or_default()).0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_indexes_the_same_complete_shaders_as_replay() {
        for (count, len) in [(2, 8), (256, 2048)] {
            let mut bytes = SHADERS_TAG.to_vec();
            for i in 0..count {
                bytes.extend_from_slice(&(len as u32).to_le_bytes());
                bytes.extend_from_slice(&vec![i as u8; len]);
            }
            let whole = bytes.len() as u64;
            bytes.extend_from_slice(&[255, 255, 255, 255, 1, 2]);
            let (keys, saved) = index_records(bytes.as_slice(), SHADERS_TAG, |body| {
                Some(blake3::hash(body).to_hex()[..16].to_owned())
            }).unwrap();
            let (replay, read) = parse_shaders(bytes.as_slice()).unwrap();
            assert_eq!((saved, read), (whole, whole));
            assert_eq!((keys.len(), replay.len()), (count, count));
            // (JLVI) vodka 0.6.3's reading, the default, too.
            let (copied, copied_read) = parse_shaders_copied(&bytes);
            assert_eq!((copied_read, copied.len()), (whole, count));
            assert!(copied.keys().all(|hash| keys.contains(hash)));
            for i in 0..count {
                let body = vec![i as u8; len];
                let hash = blake3::hash(&body).to_hex();
                assert!(keys.contains(&hash[..16]));
                let stored = &replay[&hash[..16]];
                assert_eq!(stored.full, blake3::hash(&body));
                assert_eq!(stored.bytes.take(), body);
            }
        }
    }

    #[test]
    fn saving_stops_at_the_same_invalid_pipeline_as_replay() {
        let mut bytes = TAG.to_vec();
        for body in [Record::new(false).body(), vec![1, 255], Record::new(true).body()] {
            bytes.extend_from_slice(&(body.len() as u32).to_le_bytes());
            bytes.extend_from_slice(&body);
        }
        let (records, whole) = parse(&bytes);
        let (keys, saved) = index_records(bytes.as_slice(), TAG, indexed_key).unwrap();
        assert_eq!(records.len(), 1);
        assert_eq!(keys, HashSet::from([records[0].key()]));
        assert_eq!(saved, whole);
    }

    #[test]
    fn text_keys_append_once_per_line_and_read_as_a_set() -> io::Result<()> {
        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("larp-keys-{}-{nonce}", std::process::id()));
        append_keys(&path, &["one".to_owned(), "two".to_owned()])?;
        append_keys(&path, &["one".to_owned()])?;
        assert_eq!(std::fs::read(&path)?, b"one\ntwo\none\n");
        assert_eq!(read_keys(&path), HashSet::from(["one".to_owned(), "two".to_owned()]));
        std::fs::remove_file(path)
    }

    #[cfg(windows)]
    #[test]
    fn an_unreadable_cache_is_not_treated_as_empty() -> std::io::Result<()> {
        use std::os::windows::fs::OpenOptionsExt;

        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("larp-locked-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&dir)?;
        assert_eq!(load_disk(&dir)?.shaders_whole, 0);
        let shader = dir.join(SHADERS_FILE);
        let pipeline = dir.join(FILE);
        let shaders_whole = append(&shader, 0, SHADERS_TAG, [b"first".as_slice()].into_iter())?;
        let body = Record::new(false).body();
        let whole = append(&pipeline, 0, TAG, [body.as_slice()].into_iter())?;
        for path in [&pipeline, &shader] {
            let lock = std::fs::OpenOptions::new().read(true).share_mode(0).open(path)?;
            assert!(load_disk(&dir).is_err());
            drop(lock);
            let disk = load_disk(&dir)?;
            assert_eq!((disk.whole, disk.shaders_whole), (whole, shaders_whole));
            assert_eq!((disk.keys.len(), disk.shaders.len()), (1, 1));
        }
        std::fs::remove_file(shader)?;
        std::fs::remove_file(pipeline)?;
        std::fs::remove_dir(dir)
    }

    #[test]
    fn append_replaces_an_incomplete_tail_and_writes_the_tag_once() -> std::io::Result<()> {
        let nonce = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
        let dir = std::env::temp_dir().join(format!("larp-created-{}-{nonce}", std::process::id()));
        std::fs::create_dir(&dir)?;
        let path = dir.join(SHADERS_FILE);
        let large = vec![3; 2 * 1024 * 1024];
        let whole = append(&path, 0, SHADERS_TAG, [large.as_slice()].into_iter())?;
        let mut expected = SHADERS_TAG.to_vec();
        expected.extend_from_slice(&(large.len() as u32).to_le_bytes());
        expected.extend_from_slice(&large);
        assert_eq!(whole, expected.len() as u64);
        std::fs::OpenOptions::new().append(true).open(&path)?.write_all(&[20, 0, 0, 0, 1, 2, 3, 4])?;
        let indexed = load_disk(&dir)?;
        assert_eq!(indexed.shaders_whole, whole);
        assert_eq!(indexed.shaders.len(), 1);
        let end = append(&path, indexed.shaders_whole, SHADERS_TAG, [b"ok".as_slice()].into_iter())?;
        expected.extend_from_slice(&[2, 0, 0, 0, b'o', b'k']);
        assert_eq!(end, expected.len() as u64);
        assert_eq!(std::fs::read(&path)?, expected);
        std::fs::remove_file(path)?;
        std::fs::remove_dir(dir)
    }
}
