//! One tracing setup for every binary.
//!
//! Filter with `LARP_LOG` (falls back to `RUST_LOG`), e.g.
//! `LARP_LOG=larp_loader=trace,info`. A plain release build logs info
//! and above whatever the filter asks for; a build with the `diagnostics`
//! feature can log every level and by default logs the layer's own debug
//! lines too.
//!
//! # Levels
//!
//! - `error`: something failed and has consequences the layer cannot
//!   cover (the device is removed, a call with no fallback fails).
//! - `warn`: something went wrong or is not supported and the layer fell
//!   back in a way that may show (a feature refused, a file missing, a view
//!   left null). Once per kind, with a count if it repeats; never for an
//!   expected event.
//! - `info`, what a release build shows: what is running (build, console,
//!   title, device, the settings and switches in effect, the upscaler),
//!   milestones (the world is running, the title exited), and the periodic
//!   frame line with the presents' timing. A few dozen lines at the start,
//!   then a few lines each report.
//! - `debug`, what a diagnostics build shows: the periodic reports of
//!   counters, once-per-kind notes, the debugging switches' states, and
//!   events that come at most a few hundred times a run.
//! - `trace`: one line per object, call or frame beyond that; shown only
//!   when `LARP_LOG` asks for it.
//!
//! # Form
//!
//! - A message starts with its subject and a colon (`copy queue: ...`,
//!   `pipelines: ...`): the thing it is about, in plain words, not the
//!   module, which the target already names.
//! - Then what happened, in plain words. A report says what it counts and
//!   over what (`per frame`, `since the last line`).
//! - Every number has a label and a unit (`sent 12.3 MB/frame`,
//!   `waited 0.4 ms`); identifiers are fields (`hash=...`).
//! - No history and no commentary: no "as before", run names, or why the
//!   code is as it is. That is for comments.
//! - A count that shows a wrong premise when it is not 0 says `expected 0`.
//! - A long report continues on lines indented two spaces; no line much
//!   past 200 characters.
//!
//! # Writing
//!
//! The launcher sends stderr to a file, on whatever disk it keeps its logs
//! (a hard disk here), and a write there can wait for the disk: a frame's
//! thread writing its periodic line would wait with it. So the log is
//! written by a thread of its own, `larp-log` (after an idea of larp-amd
//! #1020, TheDragonClaw-dev, not merged):
//!
//! - a thread that logs formats its line (its time is the event's) and
//!   queues it, in order, without waiting for anything but the queue's
//!   lock; the writer writes everything queued at once;
//! - the queue holds at most [`LIMITS`]. Past 15/16 of it an `info` or
//!   lower line is not taken but counted as lost; a `warn` line may use the
//!   last 1/16. A line `log: N lines lost here` stands where lines were
//!   lost, with the total so far;
//! - an `error` line may be the last before the process ends (`abort`
//!   follows several): it is written by its own thread, after it has
//!   written every line queued before it (waiting at most [`DRAIN`] for the
//!   writer to finish a write);
//! - [`flush`] does the same for the lines queued so far, before an end
//!   that says nothing (`TerminateProcess`) or a report written to stderr
//!   directly (a crash). A panic and the C runtime's `exit` (the title's
//!   end, `main`'s return) flush on their own.
//!
//! `LARP_LOG_ASYNC=0` (or `off`, `false`, `no`) writes each line where it is
//! made, as before, and [`flush`] does nothing. Read once, at [`init`].

use std::ffi::OsStr;
use std::io::Write;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use tracing::{Level, Metadata};
use tracing_subscriber::EnvFilter;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;

mod pipe;
#[cfg(test)]
mod tests;

use pipe::{Limits, Pipe, Sink};

/// The most verbose level this build can log.
const CAP: LevelFilter = if cfg!(feature = "diagnostics") {
    LevelFilter::TRACE
} else {
    LevelFilter::INFO
};

/// The filter without `LARP_LOG`: info, and in a diagnostics build the
/// debug lines of the layer's own crates (every target starting `larp`).
const DEFAULT: &str = if cfg!(feature = "diagnostics") {
    "info,larp=debug"
} else {
    "info"
};

/// The switch of the writer thread: on unless an off word.
const ASYNC_SWITCH: &str = "LARP_LOG_ASYNC";

/// The queue's bound. A release build logs a few lines a second; this is
/// minutes of them, and a second or more of a diagnostics build's.
const LIMITS: Limits = Limits {
    lines: 16_384,
    bytes: 8 << 20,
};

/// The most an `error` line or [`flush`] waits for the writer to finish a
/// write (a thread that ended while writing never does).
const DRAIN: Duration = Duration::from_secs(2);

/// The queue and its writer, once [`init`] started them.
static PIPE: OnceLock<Pipe> = OnceLock::new();

pub fn init() {
    let filter = std::env::var("LARP_LOG")
        .or_else(|_| std::env::var("RUST_LOG"))
        .ok()
        .and_then(|v| EnvFilter::try_new(v).ok())
        .unwrap_or_else(|| EnvFilter::new(DEFAULT));
    let said = std::env::var_os(ASYNC_SWITCH);
    let pipe = if async_asked(said.as_deref()) {
        start()
    } else {
        None
    };
    let registry = tracing_subscriber::registry().with(CAP).with(filter);
    let fmt = tracing_subscriber::fmt::layer().with_target(true);
    let installed = match pipe {
        // Off (or no thread could start): each line where it is made.
        None => registry.with(fmt.with_writer(std::io::stderr)).try_init(),
        Some(pipe) => registry.with(fmt.with_writer(Lines(pipe))).try_init(),
    }
    .is_ok();
    if pipe.is_some() && installed {
        flush_at_ends();
        if said.is_some() {
            // Warns of a value that is no switch word, now that it can.
            let _ = crate::switch::on(ASYNC_SWITCH);
        }
        tracing::info!(
            "log: written by its own thread (larp-log), at most {} lines or {} MiB queued; error lines at once, after the queue",
            LIMITS.lines,
            LIMITS.bytes >> 20
        );
    }
}

/// Whether the log has its writer thread: unless `LARP_LOG_ASYNC` is an off
/// word (`crate::switch`).
pub(crate) fn async_asked(value: Option<&OsStr>) -> bool {
    value.is_none() || crate::switch::value_on(ASYNC_SWITCH, value)
}

/// Starts the queue and its writer; `None` if the thread did not start.
fn start() -> Option<&'static Pipe> {
    if let Some(pipe) = PIPE.get() {
        return Some(pipe);
    }
    let pipe = Pipe::start(Arc::new(Stderr), LIMITS).ok()?;
    Some(PIPE.get_or_init(|| pipe))
}

/// Writes every log line queued so far, from the calling thread, and
/// returns when they are written: before the process ends without a word
/// (`TerminateProcess`), and before a report written to stderr directly
/// (a crash). Waits at most [`DRAIN`] for the writer to finish a write; false
/// if it did not. Does nothing with `LARP_LOG_ASYNC=0`.
pub fn flush() -> bool {
    PIPE.get().is_none_or(|pipe| pipe.flush(DRAIN))
}

/// The writer thread's id in the system, once it runs: the process's exit
/// keeps it while it ends the other threads (`larp_loader` `threads`), so
/// that the lines of the end are written. `None` with `LARP_LOG_ASYNC=0`.
pub fn writer_thread_id() -> Option<u32> {
    PIPE.get().map(Pipe::writer_id).filter(|&id| id != 0)
}

/// Flushes before the panic message, and at the C runtime's `exit`, which
/// ends the title and follows `main`'s return. Registered first, its exit
/// function runs last: after `larp_loader`'s, which ends every other
/// thread but the writer ([`writer_thread_id`]); were the writer ended, the
/// exiting thread would write the queue itself.
fn flush_at_ends() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            flush();
            previous(info);
        }));
        unsafe extern "C" {
            fn atexit(f: extern "C" fn()) -> i32;
        }
        extern "C" fn at_exit() {
            flush();
        }
        // SAFETY: registers a function with the C runtime's exit table.
        unsafe { atexit(at_exit) };
    });
}

/// The process's stderr, where the launcher's file is.
struct Stderr;

impl Sink for Stderr {
    fn put(&self, bytes: &[u8]) {
        let mut err = std::io::stderr().lock();
        let _ = err.write_all(bytes);
        let _ = err.flush();
    }
}

/// The log's writer with its own thread: each event's text goes to a
/// [`Line`], which hands it on when the formatting is done.
#[derive(Clone, Copy)]
struct Lines(&'static Pipe);

impl<'a> MakeWriter<'a> for Lines {
    type Writer = Line;

    fn make_writer(&'a self) -> Line {
        Line {
            pipe: self.0,
            level: Level::INFO,
            text: Vec::new(),
        }
    }

    fn make_writer_for(&'a self, meta: &Metadata<'_>) -> Line {
        Line {
            pipe: self.0,
            level: *meta.level(),
            text: Vec::new(),
        }
    }
}

/// One event's text, gathered while it is formatted.
struct Line {
    pipe: &'static Pipe,
    level: Level,
    text: Vec<u8>,
}

impl Write for Line {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.text.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for Line {
    fn drop(&mut self) {
        if self.text.is_empty() {
            return;
        }
        if self.level == Level::ERROR {
            self.pipe.write_now(&self.text, DRAIN);
        } else {
            self.pipe
                .push(std::mem::take(&mut self.text), self.level == Level::WARN);
        }
    }
}
