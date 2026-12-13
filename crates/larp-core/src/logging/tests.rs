//! The log's queue and writer ([`super::pipe`]) with sinks that stand for a
//! disk: a slow one, and one that does not answer until told to.

use super::pipe::{Limits, Pipe, Sink};
use std::ffi::OsStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::time::{Duration, Instant};

/// A disk: keeps what is written, after `delay` per write, and while
/// `stalled`, does not answer at all.
#[derive(Default)]
struct Disk {
    bytes: Mutex<Vec<u8>>,
    delay: Duration,
    stalled: Mutex<bool>,
    unstalled: Condvar,
    /// Writes begun, stalled or not.
    entered: Mutex<usize>,
}

impl Disk {
    fn slow(delay: Duration) -> Arc<Self> {
        Arc::new(Self {
            delay,
            ..Self::default()
        })
    }

    fn stalled() -> Arc<Self> {
        Arc::new(Self {
            stalled: Mutex::new(true),
            ..Self::default()
        })
    }

    fn unstall(&self) {
        *self.stalled.lock().unwrap() = false;
        self.unstalled.notify_all();
    }

    fn text(&self) -> String {
        String::from_utf8(self.bytes.lock().unwrap().clone()).unwrap()
    }
}

impl Sink for Disk {
    fn put(&self, bytes: &[u8]) {
        *self.entered.lock().unwrap() += 1;
        let mut stalled = self.stalled.lock().unwrap();
        while *stalled {
            stalled = self.unstalled.wait(stalled).unwrap();
        }
        drop(stalled);
        std::thread::sleep(self.delay);
        self.bytes.lock().unwrap().extend_from_slice(bytes);
    }
}

const ROOMY: Limits = Limits {
    lines: 1 << 20,
    bytes: 1 << 30,
};
const WAIT: Duration = Duration::from_secs(20);

fn line(text: impl std::fmt::Display) -> Vec<u8> {
    format!("{text}\n").into_bytes()
}

/// The numbers of the lines of `text` that are numbers.
fn numbers(text: &str) -> Vec<u64> {
    text.lines().filter_map(|l| l.parse().ok()).collect()
}

/// The losses the notices of `text` report: `(where, lost here, lost in all)`,
/// `where` being the number of numbered lines before the notice.
fn notices(text: &str) -> Vec<(usize, u64, u64)> {
    let mut before = 0;
    let mut found = Vec::new();
    for l in text.lines() {
        if l.parse::<u64>().is_ok() {
            before += 1;
        } else if let Some(at) = l.find("log: ") {
            let rest = &l[at + "log: ".len()..];
            let here = rest.split(' ').next().unwrap().parse().unwrap();
            let all = rest
                .split("; ")
                .nth(1)
                .unwrap()
                .split(' ')
                .next()
                .unwrap()
                .parse()
                .unwrap();
            found.push((before, here, all));
        }
    }
    found
}

#[test]
fn log_async_keeps_the_order_of_pushes_across_batches_and_flushes() {
    // Pushes numbered under one lock, so their order is known; a slow disk
    // makes batches, and flushes from another thread write some of them.
    const THREADS: u64 = 4;
    const EACH: u64 = 5000;
    let disk = Disk::slow(Duration::from_micros(300));
    let pipe = Arc::new(Pipe::start(disk.clone(), ROOMY).unwrap());
    let next = Arc::new(Mutex::new(0u64));
    let done = Arc::new(AtomicBool::new(false));
    let flusher = {
        let (pipe, done) = (pipe.clone(), done.clone());
        std::thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                assert!(pipe.flush(WAIT));
                std::thread::sleep(Duration::from_micros(200));
            }
        })
    };
    let pushers: Vec<_> = (0..THREADS)
        .map(|_| {
            let (pipe, next) = (pipe.clone(), next.clone());
            std::thread::spawn(move || {
                for _ in 0..EACH {
                    let mut n = next.lock().unwrap();
                    assert!(pipe.push(line(*n), false), "a roomy queue takes every line");
                    *n += 1;
                }
            })
        })
        .collect();
    for p in pushers {
        p.join().unwrap();
    }
    done.store(true, Ordering::Relaxed);
    flusher.join().unwrap();
    assert!(pipe.flush(WAIT));
    assert_eq!(
        numbers(&disk.text()),
        (0..THREADS * EACH).collect::<Vec<_>>(),
        "every line, in the order pushed"
    );
    assert_eq!(pipe.lost(), 0);
}

#[test]
fn log_async_keeps_each_threads_order_under_load() {
    const THREADS: u64 = 8;
    const EACH: u64 = 4000;
    let disk = Disk::slow(Duration::from_micros(100));
    let pipe = Arc::new(Pipe::start(disk.clone(), ROOMY).unwrap());
    let done = Arc::new(AtomicBool::new(false));
    // Error lines and flushes from another thread write some of the queue.
    let flusher = {
        let (pipe, done) = (pipe.clone(), done.clone());
        std::thread::spawn(move || {
            while !done.load(Ordering::Relaxed) {
                pipe.write_now(b"an error\n", WAIT);
                assert!(pipe.flush(WAIT));
            }
        })
    };
    let pushers: Vec<_> = (0..THREADS)
        .map(|t| {
            let pipe = pipe.clone();
            std::thread::spawn(move || {
                for n in 0..EACH {
                    assert!(pipe.push(line(t * 1_000_000 + n), n % 7 == 0));
                }
            })
        })
        .collect();
    for p in pushers {
        p.join().unwrap();
    }
    done.store(true, Ordering::Relaxed);
    flusher.join().unwrap();
    assert!(pipe.flush(WAIT));
    let mut seen = vec![Vec::new(); THREADS as usize];
    for n in numbers(&disk.text()) {
        seen[(n / 1_000_000) as usize].push(n % 1_000_000);
    }
    for (t, numbers) in seen.iter().enumerate() {
        assert_eq!(
            numbers,
            &(0..EACH).collect::<Vec<_>>(),
            "thread {t}: every line, in its order"
        );
    }
}

#[test]
fn log_async_never_blocks_a_pusher_on_a_stalled_disk() {
    // The disk does not answer until the end: the writer is stuck in a
    // write, and the queue fills. A push must still return at once.
    const THREADS: u64 = 4;
    const EACH: u64 = 2500;
    let disk = Disk::stalled();
    let pipe = Arc::new(
        Pipe::start(
            disk.clone(),
            Limits {
                lines: 64,
                bytes: 1 << 20,
            },
        )
        .unwrap(),
    );
    let (said, heard) = mpsc::channel();
    for t in 0..THREADS {
        let (pipe, said) = (pipe.clone(), said.clone());
        std::thread::spawn(move || {
            let mut longest = Duration::ZERO;
            let mut taken = 0u64;
            for n in 0..EACH {
                let began = Instant::now();
                taken += u64::from(pipe.push(line(t * 1_000_000 + n), false));
                longest = longest.max(began.elapsed());
            }
            let _ = said.send((longest, taken));
        });
    }
    let mut taken = 0;
    for _ in 0..THREADS {
        match heard.recv_timeout(Duration::from_secs(5)) {
            Ok((longest, n)) => {
                // The disk never answers before the end: a push that waited for it
                // would wait the 5 s below; 250 ms leaves room for a busy PC.
                assert!(
                    longest < Duration::from_millis(250),
                    "a push waited {longest:?} for the disk"
                );
                taken += n;
            }
            Err(_) => {
                disk.unstall();
                panic!("pushes still waiting for a stalled disk after 5 s");
            }
        }
    }
    let total = THREADS * EACH;
    assert!(
        taken < total,
        "a queue of 64 lines cannot hold {total} lines while the disk is stalled"
    );
    assert_eq!(
        pipe.lost(),
        total - taken,
        "each line not taken is counted as lost"
    );
    disk.unstall();
    assert!(pipe.flush(WAIT));
    let text = disk.text();
    assert_eq!(
        numbers(&text).len() as u64,
        taken,
        "every line taken is written"
    );
}

#[test]
fn log_async_counts_lost_lines_and_says_where() {
    // One thread pushes much faster than the disk writes: lines are lost,
    // and a notice stands where they would have been.
    const TOTAL: u64 = 3000;
    let disk = Disk::slow(Duration::from_millis(2));
    let pipe = Pipe::start(
        disk.clone(),
        Limits {
            lines: 16,
            bytes: 1 << 20,
        },
    )
    .unwrap();
    let mut taken = 0;
    for n in 0..TOTAL {
        taken += u64::from(pipe.push(line(n), false));
    }
    assert!(pipe.flush(WAIT));
    let lost = pipe.lost();
    assert!(
        lost > 0,
        "a queue of 16 lines in front of a slow disk loses lines"
    );
    assert_eq!(lost, TOTAL - taken);
    let text = disk.text();
    let written = numbers(&text);
    assert_eq!(written.len() as u64, taken);
    assert!(
        written.windows(2).all(|w| w[0] < w[1]),
        "the lines written keep their order"
    );
    let notices = notices(&text);
    assert!(
        !notices.is_empty(),
        "the losses are said in the log:\n{text}"
    );
    assert_eq!(
        notices.iter().map(|n| n.1).sum::<u64>(),
        lost,
        "the notices add up to the lines lost"
    );
    assert_eq!(
        notices.last().unwrap().2,
        lost,
        "the last notice gives the total"
    );
    for &(at, here, _) in &notices {
        // The gap in the numbers where the notice stands is the lines it
        // says were lost there.
        let before = if at == 0 { None } else { Some(written[at - 1]) };
        let after = written.get(at).copied();
        let gap = match (before, after) {
            (Some(b), Some(a)) => a - b - 1,
            (None, Some(a)) => a,
            (Some(b), None) => TOTAL - 1 - b,
            (None, None) => TOTAL,
        };
        assert_eq!(
            gap, here,
            "the notice after line {before:?} stands where {here} lines were lost"
        );
    }
}

#[test]
fn log_async_keeps_room_for_warnings() {
    // The disk does not answer: the writer takes the first line, then the
    // queue fills. Ordinary lines stop short of the end; warnings fill it.
    let disk = Disk::stalled();
    let (done, finished) = mpsc::channel();
    let worker_disk = disk.clone();
    std::thread::spawn(move || {
        let disk = worker_disk;
        let pipe = Pipe::start(
            disk.clone(),
            Limits {
                lines: 32,
                bytes: 1 << 20,
            },
        )
        .unwrap();
        assert!(pipe.push(line(0), false));
        let began = Instant::now();
        // Until the writer is stuck in its write of that line: the queue is empty.
        while *disk.entered.lock().unwrap() == 0 {
            assert!(
                began.elapsed() < Duration::from_secs(5),
                "the writer never wrote"
            );
            std::thread::yield_now();
        }
        let mut ordinary = 0;
        while pipe.push(line(2), false) {
            ordinary += 1;
            assert!(ordinary < 64, "the queue is bounded");
        }
        assert_eq!(ordinary, 30, "ordinary lines stop at 15/16 of the queue");
        assert!(pipe.push(line(3), true), "a warning still finds room");
        let mut urgent = 1;
        while pipe.push(line(3), true) {
            urgent += 1;
            assert!(urgent < 64, "the queue is bounded for warnings too");
        }
        assert_eq!(urgent, 2, "the last 1/16 of the queue is kept for warnings");
        disk.unstall();
        assert!(pipe.flush(WAIT));
        let _ = done.send(());
    });
    match finished.recv_timeout(Duration::from_secs(10)) {
        Ok(()) => {}
        Err(mpsc::RecvTimeoutError::Timeout) => {
            disk.unstall();
            panic!("pushes waited for a stalled disk");
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
            disk.unstall();
            panic!("the test's thread failed (its panic is above)");
        }
    }
}

#[test]
fn log_async_error_line_follows_the_queued_lines() {
    let disk = Disk::slow(Duration::from_millis(2));
    let pipe = Pipe::start(disk.clone(), ROOMY).unwrap();
    for n in 0..200 {
        assert!(pipe.push(line(n), false));
    }
    pipe.write_now(b"the error\n", WAIT);
    let text = disk.text();
    assert_eq!(
        numbers(&text),
        (0..200).collect::<Vec<_>>(),
        "the lines before it, written before it returns"
    );
    assert!(
        text.ends_with("the error\n"),
        "the error line last:\n{text}"
    );
}

#[test]
fn log_async_flush_writes_the_queue_without_its_writer() {
    // As at the process's exit, after `end_other_threads` ended the writer:
    // the thread that flushes writes the queue itself.
    let disk = Disk::slow(Duration::ZERO);
    let pipe = Pipe::without_writer(disk.clone(), ROOMY);
    for n in 0..1000 {
        assert!(pipe.push(line(n), n % 3 == 0));
    }
    assert!(pipe.flush(Duration::from_secs(2)));
    assert_eq!(numbers(&disk.text()), (0..1000).collect::<Vec<_>>());
}

#[test]
fn log_async_switch_is_on_unless_an_off_word() {
    let asked = |value: Option<&str>| super::async_asked(value.map(OsStr::new));
    assert!(asked(None), "unset: on (the default)");
    for off in ["0", "off", "OFF", " 0 ", "false", "no", ""] {
        assert!(!asked(Some(off)), "{off:?} turns it off");
    }
    for on in ["1", "on", "yes", "true"] {
        assert!(asked(Some(on)), "{on:?} keeps it on");
    }
}
