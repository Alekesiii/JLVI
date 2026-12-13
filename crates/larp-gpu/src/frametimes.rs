//! (JLVI 0.6, vodka-rdna `2ca7a69` by VGLALALA, from ReVictory-RDNA3,
//! GPL-3.0-or-later.) Every time between presents, for benchmarks:
//! `LARP_FRAMETIMES=<file>` appends one line per present, the microseconds
//! since the one before, flushed every second, so a run that is killed loses
//! at most its last second. Unset (the default, on every card), nothing is
//! written and a present costs one load.

use std::io::Write;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::time::Instant;

/// 0 not read yet, 1 off, 2 on.
static STATE: AtomicU8 = AtomicU8::new(0);
static OUT: Mutex<Option<(std::io::BufWriter<std::fs::File>, Instant)>> = Mutex::new(None);

/// Reads the variable once (opens the file when it names one) and says its
/// state in the log: from [`crate::perf_flags::say_vodka_rdna`], at the start.
pub(crate) fn say() {
    let _ = state();
}

fn state() -> u8 {
    match STATE.load(Relaxed) {
        0 => {
            let path = std::env::var_os("LARP_FRAMETIMES").filter(|v| !v.is_empty());
            let file = path
                .as_ref()
                .and_then(|path| std::fs::OpenOptions::new().create(true).append(true).open(path).ok());
            let on = file.is_some();
            if let Some(file) = file {
                *OUT.lock().unwrap_or_else(|e| e.into_inner()) = Some((std::io::BufWriter::new(file), Instant::now()));
            }
            let state = if on { 2 } else { 1 };
            if STATE.compare_exchange(0, state, Relaxed, Relaxed).is_ok() {
                tracing::info!(
                    on,
                    asked = path.is_some(),
                    "outil : temps entre presentations ecrits dans un fichier (vodka-rdna 2ca7a69) : {} (LARP_FRAMETIMES, \
                     eteint sauf un chemin de fichier)",
                    if on { "ACTIVE" } else { "eteint" }
                );
            }
            STATE.load(Relaxed)
        }
        s => s,
    }
}

/// Notes one time between presents, in microseconds.
pub(crate) fn note(us: u64) {
    if state() != 2 {
        return;
    }
    let mut out = OUT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((w, flushed)) = out.as_mut() {
        let _ = writeln!(w, "{us}");
        if flushed.elapsed().as_secs() >= 1 {
            let _ = w.flush();
            *flushed = Instant::now();
        }
    }
}

#[cfg(test)]
mod tests {
    // (JLVI 0.6, vodka-rdna 2ca7a69.) Unset, nothing is written: a note only
    // reads the state.
    #[test]
    fn frametimes_write_nothing_unless_a_file_is_named() {
        if std::env::var_os("LARP_FRAMETIMES").is_none() {
            super::note(16_667);
            assert_eq!(super::STATE.load(super::Relaxed), 1);
            assert!(super::OUT.lock().unwrap().is_none());
        }
    }
}
