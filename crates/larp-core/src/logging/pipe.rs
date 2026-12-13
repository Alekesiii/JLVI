//! The log's queue and its writer thread (`larp-log`).
//!
//! A thread that logs only formats its line and pushes it here: it never
//! waits for the disk. The writer takes everything queued at once and
//! writes it in one go, in the order it was pushed. The queue is bounded
//! ([`Limits`]): past the bound a line is not taken but counted as lost,
//! and a notice line stands where the lost lines would have been.
//!
//! Whoever writes holds [`Shared::out`] while it writes: the writer, or a
//! thread that flushes ([`Pipe::flush`]) or writes a line of its own
//! ([`Pipe::write_now`]) and so first writes everything queued itself.
//! That lock keeps the order whoever writes, and lets the queue be written
//! when the writer is gone (ended by `end_other_threads` at the process's
//! exit). Waits for it are bounded: a thread that ended while holding it
//! never gives it back.
//!
//! Locks: `out` before `queue`, never the other way. A pushing thread
//! takes `queue` only, for the time of a `push_back`.

use std::cell::Cell;
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, TryLockError};
use std::time::{Duration, Instant};

/// Where the lines go: the process's stderr, or a test's disk.
pub(crate) trait Sink: Send + Sync + 'static {
    /// Writes `bytes`, whole lines, and returns when they are written.
    fn put(&self, bytes: &[u8]);
}

/// The bound of the queue: lines, and bytes of their text. Ordinary lines
/// stop at 15/16 of either; the last 1/16 is kept for warnings.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Limits {
    pub lines: usize,
    pub bytes: usize,
}

impl Limits {
    /// The room a line may take: `(lines, bytes)`.
    fn room(self, urgent: bool) -> (usize, usize) {
        if urgent {
            (self.lines, self.bytes)
        } else {
            (self.lines - self.lines / 16, self.bytes - self.bytes / 16)
        }
    }
}

/// What the queue holds: a line, or the place of lines not taken.
enum Entry {
    Line(Vec<u8>),
    Lost { here: u64, total: u64 },
}

struct Queue {
    entries: VecDeque<Entry>,
    /// Lines and their bytes in `entries` (not counting the notices).
    lines: usize,
    bytes: usize,
    /// Lines not taken since the last one taken, and since the start.
    lost_here: u64,
    lost_total: u64,
    /// Set when the pipe is dropped: the writer ends once the queue is empty.
    closed: bool,
}

impl Queue {
    /// Moves every entry to `into`, with a notice at the end for lines lost
    /// after the last one taken.
    fn take_into(&mut self, into: &mut VecDeque<Entry>) {
        std::mem::swap(&mut self.entries, into);
        if self.lost_here > 0 {
            let here = std::mem::take(&mut self.lost_here);
            into.push_back(Entry::Lost {
                here,
                total: self.lost_total,
            });
        }
        self.lines = 0;
        self.bytes = 0;
    }
}

/// What the one who writes keeps between writes.
struct Out {
    /// The entries being written; empty between writes, its room kept.
    batch: VecDeque<Entry>,
    /// Their text, written in one go.
    text: Vec<u8>,
}

/// The most of `Out::text`'s room kept after a write.
const KEPT_TEXT: usize = 1 << 20;

struct Shared {
    queue: Mutex<Queue>,
    /// Told when a line is pushed into an empty queue, or the pipe closes.
    pushed: Condvar,
    out: Mutex<Out>,
    sink: Arc<dyn Sink>,
    limits: Limits,
    /// The writer's thread id in the system, once it runs; 0 before.
    writer: AtomicU32,
}

thread_local! {
    /// Set on the writer thread: it never waits for itself.
    static WRITER: Cell<bool> = const { Cell::new(false) };
}

fn on_writer() -> bool {
    WRITER.try_with(Cell::get).unwrap_or(false)
}

/// `lock` without a poison: a thread that panicked while logging leaves
/// whole entries.
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// `lock` until `deadline`: `None` if `m` is still held then.
fn lock_until<T>(m: &Mutex<T>, deadline: Instant) -> Option<MutexGuard<'_, T>> {
    let mut tries = 0u32;
    loop {
        match m.try_lock() {
            Ok(guard) => return Some(guard),
            Err(TryLockError::Poisoned(p)) => return Some(p.into_inner()),
            Err(TryLockError::WouldBlock) => {}
        }
        if Instant::now() >= deadline {
            return None;
        }
        tries += 1;
        if tries < 64 {
            std::thread::yield_now();
        } else {
            std::thread::sleep(Duration::from_millis(1));
        }
    }
}

impl Shared {
    /// Writes what `out.batch` holds, then forgets it.
    fn write_batch(&self, out: &mut Out) {
        let Out { batch, text } = out;
        text.clear();
        for entry in batch.drain(..) {
            match entry {
                Entry::Line(line) => text.extend_from_slice(&line),
                Entry::Lost { here, total } => {
                    text.extend_from_slice(&notice(here, total, self.limits))
                }
            }
        }
        if !text.is_empty() {
            self.sink.put(text);
        }
        if text.capacity() > KEPT_TEXT {
            *text = Vec::new();
        }
    }

    /// With `out` held: takes every entry queued (waiting for the queue's
    /// lock until `deadline`, if any) and writes them. False if the queue's
    /// lock was not had.
    fn write_queued(&self, out: &mut Out, deadline: Option<Instant>) -> bool {
        let queue = match deadline {
            None => Some(lock(&self.queue)),
            Some(deadline) => lock_until(&self.queue, deadline),
        };
        let Some(mut queue) = queue else { return false };
        queue.take_into(&mut out.batch);
        drop(queue);
        self.write_batch(out);
        true
    }

    /// The writer thread: waits for lines, writes all those queued at once.
    fn run(&self) {
        WRITER.with(|w| w.set(true));
        self.writer.store(system_thread_id(), Ordering::Release);
        loop {
            {
                let mut queue = lock(&self.queue);
                while queue.entries.is_empty() && queue.lost_here == 0 {
                    if queue.closed {
                        return;
                    }
                    queue = self
                        .pushed
                        .wait(queue)
                        .unwrap_or_else(PoisonError::into_inner);
                }
            }
            let mut out = lock(&self.out);
            self.write_queued(&mut out, None);
        }
    }

    /// Takes `out` (until `deadline`) and writes everything queued: what a
    /// flush does. `None` if either lock was not had in time, or on the
    /// writer thread (which would wait for itself).
    fn drained(&self, deadline: Instant) -> Option<MutexGuard<'_, Out>> {
        if on_writer() {
            return None;
        }
        let mut out = lock_until(&self.out, deadline)?;
        self.write_queued(&mut out, Some(deadline)).then_some(out)
    }
}

/// The calling thread's id in the system.
#[cfg(windows)]
fn system_thread_id() -> u32 {
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
    }
    // SAFETY: a plain query of the calling thread.
    unsafe { GetCurrentThreadId() }
}

#[cfg(not(windows))]
fn system_thread_id() -> u32 {
    0
}

/// The notice that stands where `here` lines were not taken.
fn notice(here: u64, total: u64, limits: Limits) -> Vec<u8> {
    use tracing_subscriber::fmt::format::Writer;
    use tracing_subscriber::fmt::time::{FormatTime, SystemTime};
    let mut time = String::new();
    let _ = SystemTime.format_time(&mut Writer::new(&mut time));
    format!(
        "{time}  WARN larp_core::logging: log: {here} lines lost here, the queue was full ({} lines or {} KiB); \
         {total} lost since the start\n",
        limits.lines,
        limits.bytes / 1024
    )
    .into_bytes()
}

/// The queue and its writer.
pub(crate) struct Pipe {
    shared: Arc<Shared>,
}

impl Pipe {
    fn new(sink: Arc<dyn Sink>, limits: Limits) -> Self {
        assert!(
            limits.lines >= 16 && limits.bytes >= 16,
            "a queue of at least 16 lines and bytes"
        );
        let queue = Queue {
            entries: VecDeque::new(),
            lines: 0,
            bytes: 0,
            lost_here: 0,
            lost_total: 0,
            closed: false,
        };
        let out = Out {
            batch: VecDeque::new(),
            text: Vec::new(),
        };
        Self {
            shared: Arc::new(Shared {
                queue: Mutex::new(queue),
                pushed: Condvar::new(),
                out: Mutex::new(out),
                sink,
                limits,
                writer: AtomicU32::new(0),
            }),
        }
    }

    /// The queue with its writer thread, `larp-log`.
    pub(crate) fn start(sink: Arc<dyn Sink>, limits: Limits) -> std::io::Result<Self> {
        let pipe = Self::new(sink, limits);
        let shared = pipe.shared.clone();
        std::thread::Builder::new()
            .name("larp-log".into())
            .stack_size(256 << 10)
            .spawn(move || shared.run())?;
        Ok(pipe)
    }

    /// The queue without a writer: only flushes write it (tests: as after
    /// the writer was ended).
    #[cfg(test)]
    pub(crate) fn without_writer(sink: Arc<dyn Sink>, limits: Limits) -> Self {
        Self::new(sink, limits)
    }

    /// Queues `line` (whole, with its newline) and returns at once. Not
    /// taken, and counted as lost, when the queue is full: past 15/16 of
    /// [`Limits`] for an ordinary line, past all of it for an `urgent` one
    /// (a warning). A line alone in an empty queue is always taken.
    pub(crate) fn push(&self, line: Vec<u8>, urgent: bool) -> bool {
        let shared = &*self.shared;
        let (lines, bytes) = shared.limits.room(urgent);
        let mut queue = lock(&shared.queue);
        if queue.lines > 0 && (queue.lines >= lines || queue.bytes + line.len() > bytes) {
            queue.lost_here += 1;
            queue.lost_total += 1;
            return false;
        }
        let was_empty = queue.entries.is_empty();
        if queue.lost_here > 0 {
            let here = std::mem::take(&mut queue.lost_here);
            let total = queue.lost_total;
            queue.entries.push_back(Entry::Lost { here, total });
        }
        queue.lines += 1;
        queue.bytes += line.len();
        queue.entries.push_back(Entry::Line(line));
        drop(queue);
        if was_empty {
            shared.pushed.notify_one();
        }
        true
    }

    /// Writes `line` from this thread, after every line queued before it
    /// (written here too), and returns when it is written: for lines that
    /// may be the last before the process ends (`error`). If the queue
    /// cannot be had within `within`, `line` is written anyway.
    pub(crate) fn write_now(&self, line: &[u8], within: Duration) {
        let shared = &*self.shared;
        let out = shared.drained(Instant::now() + within);
        shared.sink.put(line);
        drop(out);
    }

    /// Writes every line queued so far, from this thread, and returns when
    /// they are written: false if the queue could not be had within
    /// `within` (or on the writer thread).
    pub(crate) fn flush(&self, within: Duration) -> bool {
        self.shared.drained(Instant::now() + within).is_some()
    }

    /// The writer's thread id in the system; 0 until it runs, and without one.
    pub(crate) fn writer_id(&self) -> u32 {
        self.shared.writer.load(Ordering::Acquire)
    }

    /// Lines not taken since the start.
    #[cfg(test)]
    pub(crate) fn lost(&self) -> u64 {
        lock(&self.shared.queue).lost_total
    }
}

impl Drop for Pipe {
    fn drop(&mut self) {
        lock(&self.shared.queue).closed = true;
        self.shared.pushed.notify_all();
    }
}
