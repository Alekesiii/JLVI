//! The crash log's panic hook (`larp_loader::log_crashes_to`) and the log
//! written by a thread of its own (`larp_core::logging`, `LARP_LOG_ASYNC`).
//!
//! `logging::init` installs a hook that writes the queued lines before a
//! panic's message; `log_crashes_to`, called later by the program, replaces
//! every hook before it without calling it (larpcity 08ecc819, #6110: the
//! report goes to the crash log first, then to the standard error). The
//! hook of the crash log must therefore write the queue itself, or the lines
//! said before a panic come after its report. (JLVI 0.5: the merge of
//! larpcity1212 and journal-async.)
//!
//! As in larp-core's `tests/logging_async.rs`, the test runs itself again as
//! a child whose stderr is the log, read only after a while (a busy disk).

use std::process::Command;

/// Set in the child to the name of the test it runs.
const CHILD: &str = "LARP_LOADER_CRASH_FLUSH_CHILD";
const THREADS: usize = 4;
const LINES: usize = 3000;
/// How long the child's stderr is not read: well under the 2 s a flush
/// waits for the writer.
const STALL: std::time::Duration = std::time::Duration::from_millis(300);

#[test]
fn the_crash_logs_panic_hook_writes_the_queued_lines_before_the_report() {
    const NAME: &str = "the_crash_logs_panic_hook_writes_the_queued_lines_before_the_report";
    if std::env::var(CHILD).as_deref() == Ok(NAME) {
        larp_core::logging::init();
        let crashes = std::env::temp_dir().join(format!("jlvi-crash-flush-{}.log", std::process::id()));
        larp_loader::log_crashes_to(crashes.clone());
        let threads: Vec<_> = (0..THREADS)
            .map(|t| {
                std::thread::spawn(move || {
                    for n in 0..LINES {
                        tracing::info!("load t={t} n={n}");
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        let _ = std::fs::remove_file(&crashes);
        panic!("the planned panic");
    }
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", NAME, "--nocapture", "--test-threads=1"])
        .env(CHILD, NAME)
        .env("LARP_LOG", "info")
        .env("NO_COLOR", "1")
        .env_remove("RUST_LOG")
        .env_remove("LARP_LOG_ASYNC")
        .env_remove("RUST_BACKTRACE");
    let running = command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(STALL);
    let out = running.wait_with_output().unwrap();
    let text = String::from_utf8_lossy(&out.stderr);
    let mut seen = vec![0usize; THREADS];
    let mut last = 0;
    for (i, line) in text.lines().enumerate() {
        let Some(at) = line.find("load t=") else { continue };
        let Some((t, n)) = line[at + "load t=".len()..].split_once(" n=") else { continue };
        let (Ok(t), Ok(n)) = (t.trim().parse::<usize>(), n.trim().parse::<usize>()) else { continue };
        assert_eq!(n, seen[t], "thread {t}: its lines out of order");
        seen[t] += 1;
        last = i;
    }
    assert_eq!(seen, [LINES; THREADS], "every line logged before the panic reached the log");
    let report = text
        .lines()
        .position(|l| l.contains("the planned panic"))
        .expect("the panic's report reached the standard error");
    assert!(report > last, "the panic's report after every line logged before it");
}
