//! The log written by a thread of its own (`larp_core::logging`, on unless
//! `LARP_LOG_ASYNC=0`), seen from outside: each test runs itself again as a
//! child process whose stderr is the log, ends it the way the layer ends
//! (the C runtime's `exit`, a panic, an `error` line then `TerminateProcess`,
//! `flush` then `TerminateProcess`), and reads what reached the file.
//!
//! After an idea of larp-amd #1020 (TheDragonClaw-dev, not merged).

use std::process::Command;

/// Set in a child to the name of the test it runs.
const CHILD: &str = "LARP_CORE_LOG_ASYNC_CHILD";
/// Threads, and lines per thread, of the loads below.
const THREADS: usize = 4;
const LINES: usize = 3000;

/// Whether this process is the child of `test`.
fn in_child(test: &str) -> bool {
    std::env::var(CHILD).as_deref() == Ok(test)
}

/// Runs `test` as a child with `envs` (on top of an info filter, no colours
/// and no `LARP_LOG_ASYNC`), and returns its stderr. Its stderr is a pipe
/// read only after [`STALL`]: until then a write that fills the pipe's few
/// KiB waits, as on a busy hard disk, and the lines after it stay queued
/// until the child ends.
fn child(test: &str, envs: &[(&str, &str)]) -> String {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args(["--exact", test, "--nocapture", "--test-threads=1"])
        .env(CHILD, test)
        .env("LARP_LOG", "info")
        .env("NO_COLOR", "1")
        .env_remove("RUST_LOG")
        .env_remove("LARP_LOG_ASYNC");
    for (key, value) in envs {
        command.env(key, value);
    }
    let running = command
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    std::thread::sleep(STALL);
    let out = running.wait_with_output().unwrap();
    String::from_utf8_lossy(&out.stderr).into_owned()
}

/// How long a child's stderr is not read: well under the 2 s a flush waits
/// for the writer.
const STALL: std::time::Duration = std::time::Duration::from_millis(300);

/// `THREADS` threads each log `LINES` numbered lines.
fn load() {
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
}

/// The thread and number of a `load` line.
fn parse(line: &str) -> Option<(usize, usize)> {
    let rest = &line[line.find("load t=")? + "load t=".len()..];
    let (t, n) = rest.split_once(" n=")?;
    Some((t.trim().parse().ok()?, n.trim().parse().ok()?))
}

/// Checks that every `load` line is in `text`, each thread's in order, and
/// returns the index (in lines) of the last one.
fn every_load_line_in_order(text: &str) -> usize {
    let mut seen = vec![Vec::new(); THREADS];
    let mut last = 0;
    for (i, line) in text.lines().enumerate() {
        if let Some((t, n)) = parse(line) {
            seen[t].push(n);
            last = i;
        }
    }
    for (t, numbers) in seen.iter().enumerate() {
        assert_eq!(
            numbers.len(),
            LINES,
            "thread {t}: {} lines of {LINES} reached the log",
            numbers.len()
        );
        assert!(
            numbers.iter().enumerate().all(|(i, &n)| i == n),
            "thread {t}: its lines out of order"
        );
    }
    last
}

/// The index (in lines) of the first line of `text` that contains `what`.
fn line_of(text: &str, what: &str) -> Option<usize> {
    text.lines().position(|l| l.contains(what))
}

/// Ends this process at once, as `lifecycle::end` and the title's
/// `TerminateProcess` do: nothing else runs.
fn terminate(code: u32) -> ! {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn TerminateProcess(process: *mut c_void, code: u32) -> i32;
    }
    // SAFETY: ends our own process.
    unsafe { TerminateProcess(GetCurrentProcess(), code) };
    unreachable!("TerminateProcess returned")
}

/// The C runtime's `exit`, through which the title ends (and `main`'s
/// return): its exit functions run, then `ExitProcess`.
fn crt_exit(code: i32) -> ! {
    unsafe extern "C" {
        fn exit(code: i32) -> !;
    }
    // SAFETY: the C runtime's exit, called once.
    unsafe { exit(code) }
}

#[test]
fn log_async_flushes_at_the_crt_exit_every_threads_lines_in_order() {
    const NAME: &str = "log_async_flushes_at_the_crt_exit_every_threads_lines_in_order";
    if in_child(NAME) {
        larp_core::logging::init();
        load();
        tracing::info!("the last line");
        crt_exit(0);
    }
    let text = child(NAME, &[]);
    let last = every_load_line_in_order(&text);
    let end = line_of(&text, "the last line").expect("the last line reached the log");
    assert!(end > last, "the last line after every load line");
}

#[test]
fn log_async_flushes_before_the_panic_message() {
    const NAME: &str = "log_async_flushes_before_the_panic_message";
    if in_child(NAME) {
        larp_core::logging::init();
        load();
        panic!("the planned panic");
    }
    let text = child(NAME, &[]);
    let last = every_load_line_in_order(&text);
    let panic = line_of(&text, "the planned panic").expect("the panic message reached the log");
    assert!(
        panic > last,
        "the panic message after every line logged before it"
    );
}

#[test]
fn log_async_writes_an_error_line_before_a_terminate() {
    const NAME: &str = "log_async_writes_an_error_line_before_a_terminate";
    if in_child(NAME) {
        larp_core::logging::init();
        load();
        tracing::error!("the fatal line");
        // As `tracing::error!` then `abort()` (copies back, mips, submit
        // ahead): no flush in between.
        terminate(3);
    }
    let text = child(NAME, &[]);
    let last = every_load_line_in_order(&text);
    let fatal = line_of(&text, "the fatal line").expect("the error line reached the log");
    assert!(
        fatal > last,
        "the error line after every line logged before it"
    );
}

#[test]
fn log_async_flush_then_terminate_loses_nothing() {
    const NAME: &str = "log_async_flush_then_terminate_loses_nothing";
    if in_child(NAME) {
        larp_core::logging::init();
        load();
        tracing::warn!("the warning");
        // As `lifecycle::end` and the title's `TerminateProcess`.
        larp_core::logging::flush();
        terminate(0);
    }
    let text = child(NAME, &[]);
    let last = every_load_line_in_order(&text);
    let warning = line_of(&text, "the warning").expect("the warning reached the log");
    assert!(
        warning > last,
        "the warning after every line logged before it"
    );
}

#[test]
fn log_async_off_writes_each_line_where_it_is_made() {
    const NAME: &str = "log_async_off_writes_each_line_where_it_is_made";
    if in_child(NAME) {
        larp_core::logging::init();
        tracing::info!(x = 1, "the same line");
        tracing::warn!("the same warning");
        let on = std::env::var_os("LARP_LOG_ASYNC").is_none();
        // The writer's id, which the process's exit keeps (once it runs).
        let began = std::time::Instant::now();
        let mut id = larp_core::logging::writer_thread_id();
        while on && id.is_none() && began.elapsed() < std::time::Duration::from_secs(5) {
            std::thread::sleep(std::time::Duration::from_millis(1));
            id = larp_core::logging::writer_thread_id();
        }
        tracing::info!(
            "writer thread: {}",
            id.map_or("none".to_owned(), |id| id.to_string())
        );
        if on {
            larp_core::logging::flush();
        }
        // Off, nothing is queued: what was logged is in the file before
        // the process ends without a word.
        terminate(0);
    }
    // The text of the lines, without their time.
    let same = |text: &str| -> Vec<String> {
        text.lines()
            .filter(|l| l.contains("the same"))
            .map(|l| l.split_once(' ').map_or(l, |(_, rest)| rest).to_owned())
            .collect()
    };
    let off = child(NAME, &[("LARP_LOG_ASYNC", "0")]);
    let on = child(NAME, &[]);
    assert_eq!(
        same(&off).len(),
        2,
        "off: both lines written where they were made:\n{off}"
    );
    assert_eq!(
        same(&off),
        same(&on),
        "the same lines, written the same way, in either mode"
    );
    assert!(
        !off.contains("larp-log"),
        "off: no writer thread, and no line about it:\n{off}"
    );
    assert!(
        on.contains("larp-log"),
        "on (the default): the log says it has its own thread:\n{on}"
    );
    assert!(
        off.contains("writer thread: none"),
        "off: no writer thread to keep at the exit"
    );
    let id = on
        .lines()
        .find_map(|l| l.split_once("writer thread: "))
        .map(|(_, id)| id.trim().to_owned());
    assert!(
        id.as_deref()
            .and_then(|id| id.parse::<u32>().ok())
            .is_some_and(|id| id != 0),
        "on: the writer's id ({id:?})"
    );
    for word in ["off", "OFF", "false", "no"] {
        let text = child(NAME, &[("LARP_LOG_ASYNC", word)]);
        assert!(
            !text.contains("larp-log"),
            "LARP_LOG_ASYNC={word} turns it off"
        );
    }
}
