//! The times between the layer's presents, summed up in one line of the
//! log every five seconds or so ([`line`]), and the switches of the frame
//! generation pacer (FSR's: [`crate::dlssfg`]'s `pacer`).
//!
//! # The line
//!
//! Every `Present` the layer calls on its swap chain is stamped where the
//! call returned ([`presented`]). With the frame line, every five seconds or
//! so (`host`'s `Meter`), the intervals between two of them since the last
//! line are summed up in one line, in every build (info):
//!
//! ```text
//! pacing: v=1 src=present_calls fg=dlss2x n=142 lost=0 mean_ms=35.21 min_ms=28.10 p50_ms=34.02 p95_ms=44.80 p99_ms=61.30 max_ms=70.12 jump15=0.021 ac1=-0.080
//! ```
//!
//! A fixed prefix, then `key=value` pairs, always the same keys in the same
//! order (`v` changes if they ever do):
//!
//! - `src=present_calls`: what was timed, the layer's `Present` calls.
//!   With FSR's frame generation that is every picture the layer shows,
//!   generated or the title's own (the pacer's presents, and the generated
//!   picture the title's present shows at once). With DLSS's, Streamline
//!   shows the generated frames itself on a thread of its own, and with
//!   XeSS's Intel's swap chain does: each call timed is then one frame of the
//!   title handed to them. Without frame generation, one frame of the title.
//! - `fg`: the frame generation running when the line is made: `off`,
//!   `dlss2x`, `fsr2x`, `xess2x`, ... (the rate, the title's frames times
//!   what is shown of each).
//! - `n`: the intervals summed up; `lost`: those past [`ROOM`], counted only.
//! - `mean_ms`, `min_ms`, `p50_ms`, `p95_ms`, `p99_ms`, `max_ms`: in
//!   milliseconds. A percentile is the nearest rank (index `round((n - 1) *
//!   q)` of the sorted intervals), as the frame line's "times between
//!   presents" takes it.
//! - `jump15`: the share of two intervals in a row where the longer is more
//!   than 1.5 times the shorter (`n - 1` pairs).
//! - `ac1`: the correlation of each interval with the next (lag-1
//!   autocorrelation), -1 to 1: near -1 where short and long intervals take
//!   turns (even under the 1.5 of `jump15`), near 0 for noise or a hitch
//!   now and then, above 0 for slow drifts. 0 for fewer than two intervals
//!   or all equal.
//!
//! The times are the CPU's, where the call returned, not when the picture
//! reached the screen. With FSR, the generated picture is presented as soon
//! as the list that puts it in the swap chain's buffer is sent, whatever
//! the card then takes to generate it: a picture the card finishes late is
//! seen on the screen, not here.
//!
//! A present's cost: a lock the presenting threads (the title's, the
//! pacer) take in turn, and one `u32` stored. Nothing is allocated; the room
//! is static.
//!
//! # The pacer's switches
//!
//! FSR's frame generation only: with DLSS's, Streamline shows and paces the
//! frames, and the layer's pacer does not run. Read once from the
//! environment, all off by default (the pacer as it was). `1`, `on` or
//! `true` turns one on; any other value, or none, leaves it off.
//!
//! - `LARP_PACER_HIRES`: the pacer waits for a picture's time on a
//!   high-resolution waitable timer (`CREATE_WAITABLE_TIMER_HIGH_RESOLUTION`)
//!   and turns out what is left of it ([`TURN`] at most), instead of the
//!   condition variable's timed wait, which wakes on the system's timer
//!   ticks. A picture given to the pacer still wakes it at once (an event set
//!   beside the condition variable, [`wake`]). Where the timer cannot be
//!   made, the pacer waits as without the switch.
//! - `LARP_PACER_SMOOTH`: the pacer's interval (the title's frame time the
//!   generated pictures are spread over) takes seven eighths of itself and
//!   one of the last step, instead of half and half, and takes the step at
//!   once where it is more than a quarter away ([`smoothed`]).
//! - `LARP_PACER_PRIORITY`: the pacer thread at `THREAD_PRIORITY_HIGHEST`.
//!   No MMCSS, no time-critical priority, no binding of its own (the
//!   pacer is bound where the title's threads run, as every frame thread).
//!
//! The three are runtime-only for the warm pipeline manifest
//! (`pipeline::manifest`'s `RUNTIME_ONLY`).
//!
//! The switches are taken from Frame Pacing Lab (`Dimi42FR/frame-pacing-lab`,
//! GPL-3.0-or-later; its `crates/larp-gpu/src/dlssfg.rs`, branch
//! `release-2026.12.11-nvidia-3060`, `20f6f30`): its `WaitTimer` and
//! `sleep_until`, the smoothing of its `present`, and the priority of its
//! `pacer` (HIGHEST only). It gates the generated picture on the card's
//! fence instead, which is not taken here.

use std::fmt;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateEventW, CreateWaitableTimerExW, GetCurrentThread, INFINITE,
    SetEvent, SetThreadPriority, SetWaitableTimer, THREAD_PRIORITY_HIGHEST, TIMER_ALL_ACCESS, WaitForMultipleObjects,
};

/// The intervals one line can sum up: about 27 s of presents at 300 a
/// second, where a line comes every five.
const ROOM: usize = 8192;

/// The intervals since the last line, in microseconds.
struct Recorder {
    /// Where the last present returned.
    last: Option<Instant>,
    len: usize,
    /// Intervals past the room since the last line.
    lost: u32,
    us: [u32; ROOM],
}

impl Recorder {
    const fn new() -> Recorder {
        Recorder { last: None, len: 0, lost: 0, us: [0; ROOM] }
    }

    /// A present returned at `now`: the interval from the one before, if any.
    fn push(&mut self, now: Instant) {
        let Some(before) = self.last.replace(now) else { return };
        let us = now.saturating_duration_since(before).as_micros().min(u128::from(u32::MAX)) as u32;
        if self.len < ROOM {
            self.us[self.len] = us;
            self.len += 1;
        } else {
            self.lost = self.lost.saturating_add(1);
        }
    }

    /// The intervals since the last line, into `out`, and the room made
    /// empty: how many, and how many were lost. The last present stays the
    /// start of the next interval.
    fn take(&mut self, out: &mut [u32; ROOM]) -> (usize, u32) {
        let n = std::mem::take(&mut self.len);
        out[..n].copy_from_slice(&self.us[..n]);
        (n, std::mem::take(&mut self.lost))
    }
}

/// The layer's presents since the last line.
static PRESENTS: Mutex<Recorder> = Mutex::new(Recorder::new());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

/// A `Present` of the layer's has just returned (`host::presented`, after
/// each of them).
pub(crate) fn presented() {
    let now = Instant::now();
    lock(&PRESENTS).push(now);
}

/// The line (the module's text), if there was a present since the last
/// one; with the frame line, on the thread that presents the title's frames.
pub(crate) fn line() {
    static SCRATCH: Mutex<[u32; ROOM]> = Mutex::new([0; ROOM]);
    let mut scratch = lock(&SCRATCH);
    let (n, lost) = lock(&PRESENTS).take(&mut scratch);
    let Some(summary) = summarize(&mut scratch[..n]) else { return };
    let fg = generation();
    tracing::info!("{}", Line { fg: &fg, lost, summary });
}

/// The frame generation running, for the line's `fg`.
fn generation() -> String {
    if let Some((_, shown)) = crate::xefg::status() {
        return format!("xess{shown}x");
    }
    match (crate::dlssfg::running(), crate::dlssfg::generated_each()) {
        (Some(generator), each) if each != 0 => format!("{}{}x", generator.name().to_ascii_lowercase(), each + 1),
        _ => "off".to_owned(),
    }
}

/// What a line says of its intervals.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Summary {
    n: usize,
    mean_ms: f64,
    min_ms: f64,
    p50_ms: f64,
    p95_ms: f64,
    p99_ms: f64,
    max_ms: f64,
    jump15: f64,
    ac1: f64,
}

/// The intervals `us` (microseconds, in the order they came) summed up;
/// sorted on return. `None` for none.
fn summarize(us: &mut [u32]) -> Option<Summary> {
    let n = us.len();
    if n == 0 {
        return None;
    }
    let mean = us.iter().map(|&v| u64::from(v)).sum::<u64>() as f64 / n as f64;
    let pairs = n - 1;
    // The longer more than 1.5 times the shorter, in integers.
    let jumps = us.windows(2).filter(|w| u64::from(w[0].max(w[1])) * 2 > u64::from(w[0].min(w[1])) * 3).count();
    let jump15 = if pairs == 0 { 0.0 } else { jumps as f64 / pairs as f64 };
    let off = |v: u32| f64::from(v) - mean;
    let spread: f64 = us.iter().map(|&v| off(v) * off(v)).sum();
    let together: f64 = us.windows(2).map(|w| off(w[0]) * off(w[1])).sum();
    let ac1 = if spread > 0.0 { together / spread } else { 0.0 };
    us.sort_unstable();
    let at = |q: f64| f64::from(us[((n - 1) as f64 * q).round() as usize]) / 1e3;
    Some(Summary {
        n,
        mean_ms: mean / 1e3,
        min_ms: at(0.0),
        p50_ms: at(0.5),
        p95_ms: at(0.95),
        p99_ms: at(0.99),
        max_ms: at(1.0),
        jump15,
        ac1,
    })
}

/// The line's text (the module's).
struct Line<'a> {
    fg: &'a str,
    lost: u32,
    summary: Summary,
}

impl fmt::Display for Line<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let s = &self.summary;
        write!(
            f,
            "pacing: v=1 src=present_calls fg={} n={} lost={} mean_ms={:.2} min_ms={:.2} p50_ms={:.2} p95_ms={:.2} \
             p99_ms={:.2} max_ms={:.2} jump15={:.3} ac1={:.3}",
            self.fg, s.n, self.lost, s.mean_ms, s.min_ms, s.p50_ms, s.p95_ms, s.p99_ms, s.max_ms, s.jump15, s.ac1
        )
    }
}

const HIRES: &str = "LARP_PACER_HIRES";
const SMOOTH: &str = "LARP_PACER_SMOOTH";
const PRIORITY: &str = "LARP_PACER_PRIORITY";

/// The pacer's switches (the module's text).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Switches {
    pub(crate) hires: bool,
    pub(crate) smooth: bool,
    pub(crate) priority: bool,
}

/// Whether a switch's value turns it on.
fn on(value: Option<&str>) -> bool {
    value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true"))
}

/// The switches as `get` gives the variables.
fn switches_from(get: impl Fn(&str) -> Option<String>) -> Switches {
    Switches {
        hires: on(get(HIRES).as_deref()),
        smooth: on(get(SMOOTH).as_deref()),
        priority: on(get(PRIORITY).as_deref()),
    }
}

/// The switches, read from the environment once.
pub(crate) fn switches() -> Switches {
    static READ: OnceLock<Switches> = OnceLock::new();
    *READ.get_or_init(|| switches_from(|name| std::env::var(name).ok()))
}

/// The pacer's interval after a frame of the title's `step` after the one
/// before: half of `interval` and half of the step, the step held to 4 to
/// 100 ms, so that one long frame does not double the next frame's steps.
/// With `seven_eighths` (`LARP_PACER_SMOOTH`): seven eighths and one, so
/// that one long frame moves the steps after it less, but a step more than
/// a quarter away from the interval (a change of pace: 30 to 60 frames a
/// second, a menu) is taken at once (Frame Pacing Lab's).
pub(crate) fn smoothed(interval: Duration, step: Duration, seven_eighths: bool) -> Duration {
    let step = step.clamp(Duration::from_millis(4), Duration::from_millis(100));
    if !seven_eighths {
        return (interval + step) / 2;
    }
    if interval.abs_diff(step) * 4 > interval { step } else { (interval * 7 + step) / 8 }
}

/// At most this of a wait on the high-resolution timer is turned out
/// after it fires: the timer and the clock a picture's time is taken on
/// tick apart, by far less.
const TURN: Duration = Duration::from_micros(500);

/// The pacer's high-resolution timer (`LARP_PACER_HIRES`) and the event that
/// wakes it early. Made once by the pacer, which never ends, and never
/// closed: [`wake`] may set the event from another thread at any time.
pub(crate) struct HiresWait {
    timer: HANDLE,
    wake: HANDLE,
}

/// [`HiresWait`]'s event, once made (0 before).
static WAKE: AtomicUsize = AtomicUsize::new(0);

impl HiresWait {
    fn new() -> Option<HiresWait> {
        // SAFETY: plain object creation, unnamed, with default security; an
        // auto-reset event, not set.
        unsafe {
            let timer = CreateWaitableTimerExW(
                std::ptr::null(),
                std::ptr::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            );
            if timer.is_null() {
                return None;
            }
            let wake = CreateEventW(std::ptr::null(), 0, 0, std::ptr::null());
            if wake.is_null() {
                CloseHandle(timer);
                return None;
            }
            WAKE.store(wake as usize, Ordering::Release);
            Some(HiresWait { timer, wake })
        }
    }

    /// Waits until `at`, or until the pacer is given a picture ([`wake`]).
    /// Where the timer cannot be set or waited on, sleeps until `at`.
    pub(crate) fn until(&self, at: Instant) {
        let Some(left) = at.checked_duration_since(Instant::now()).filter(|left| !left.is_zero()) else {
            return;
        };
        // Relative, in units of 100 ns.
        let due = -i64::try_from((left.as_nanos() / 100).max(1)).unwrap_or(i64::MAX);
        let handles = [self.timer, self.wake];
        // SAFETY: our timer and event, never closed; `due` and `handles`
        // outlive the calls. Setting the timer again makes it unsignalled.
        let woken = unsafe {
            if SetWaitableTimer(self.timer, &due, 0, None, std::ptr::null(), 0) == 0 {
                None
            } else {
                Some(WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE))
            }
        };
        match woken {
            Some(WAIT_OBJECT_0) => {
                // The timer fired: what is left, if little is, turned out.
                while let Some(rest) = at.checked_duration_since(Instant::now())
                    && !rest.is_zero()
                    && rest <= TURN
                {
                    std::hint::spin_loop();
                }
            }
            // Given a picture: the pacer looks again.
            Some(w) if w == WAIT_OBJECT_0 + 1 => {}
            _ => std::thread::sleep(left),
        }
    }
}

/// The pacer has been given a picture to show: with `LARP_PACER_HIRES`, its
/// wait ends ([`HiresWait::until`]), as the condition variable's does.
/// Nothing without.
pub(crate) fn wake() {
    let event = WAKE.load(Ordering::Acquire);
    if event != 0 {
        // SAFETY: the pacer's event, never closed.
        unsafe { SetEvent(event as HANDLE) };
    }
}

/// The pacer's start, on its thread: its priority with
/// `LARP_PACER_PRIORITY`, its timer with `LARP_PACER_HIRES` (`None`: it
/// waits on the condition variable), and a line saying the switches where
/// one is on. Nothing at all with none.
pub(crate) fn pacer_start() -> Option<HiresWait> {
    let asked = switches();
    if asked == Switches::default() {
        return None;
    }
    // SAFETY: the pseudo-handle names the calling thread.
    let raised = asked.priority && unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST) } != 0;
    let hires = if asked.hires { HiresWait::new() } else { None };
    let said = |wanted: bool, took: bool, refused: &'static str| match (wanted, took) {
        (false, _) => "off",
        (true, true) => "on",
        (true, false) => refused,
    };
    tracing::info!(
        "frame generation pacer: {HIRES} {}, {SMOOTH} {}, {PRIORITY} {}",
        said(asked.hires, hires.is_some(), "asked, but no timer was made (waits as without it)"),
        said(asked.smooth, true, ""),
        said(asked.priority, raised, "asked, but the priority was refused"),
    );
    hires
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn ms(v: f64) -> u32 {
        (v * 1e3).round() as u32
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn regular_intervals_have_no_jump_and_no_alternation() {
        let mut us = [33_333u32; 150];
        let s = summarize(&mut us).unwrap();
        assert_eq!(s.n, 150);
        for v in [s.mean_ms, s.min_ms, s.p50_ms, s.p95_ms, s.p99_ms, s.max_ms] {
            assert!(close(v, 33.333), "{s:?}");
        }
        assert_eq!(s.jump15, 0.0);
        assert_eq!(s.ac1, 0.0);
    }

    #[test]
    fn short_and_long_in_turn_are_flagged() {
        // What a generated picture shown "now" and the title's own half a
        // period later give where the card finishes the first late.
        let mut us: Vec<u32> = (0..100).map(|i| if i % 2 == 0 { 10_000 } else { 23_334 }).collect();
        let s = summarize(&mut us).unwrap();
        assert!(close(s.mean_ms, 16.667), "{s:?}");
        assert_eq!(s.jump15, 1.0);
        assert!(s.ac1 < -0.95, "{s:?}");
        assert!(close(s.min_ms, 10.0) && close(s.max_ms, 23.334), "{s:?}");
    }

    #[test]
    fn short_and_long_under_the_jump_ratio_still_show_in_ac1() {
        // 13.7 and 19.7 ms in turn: a ratio of 1.44, under 1.5.
        let mut us: Vec<u32> = (0..100).map(|i| if i % 2 == 0 { 13_700 } else { 19_700 }).collect();
        let s = summarize(&mut us).unwrap();
        assert_eq!(s.jump15, 0.0);
        assert!(s.ac1 < -0.95, "{s:?}");
    }

    #[test]
    fn a_single_hitch_is_not_alternation() {
        let mut us = [16_667u32; 100];
        us[50] = 50_000;
        let s = summarize(&mut us).unwrap();
        assert!(close(s.jump15, 2.0 / 99.0), "{s:?}");
        assert!(s.ac1 > -0.1, "{s:?}");
        assert!(close(s.max_ms, 50.0), "{s:?}");
        assert!(close(s.p99_ms, 16.667), "{s:?}");
    }

    #[test]
    fn percentiles_are_the_nearest_rank() {
        // 1 to 100 ms, in another order than sorted.
        let mut us: Vec<u32> = (1..=100).map(|i| ms(f64::from((i * 37) % 100 + 1))).collect();
        let s = summarize(&mut us).unwrap();
        assert!(close(s.mean_ms, 50.5), "{s:?}");
        assert!(close(s.min_ms, 1.0), "{s:?}");
        // Index round(99 * q) of the sorted 1..=100, as the frame line's.
        assert!(close(s.p50_ms, 51.0), "{s:?}");
        assert!(close(s.p95_ms, 95.0), "{s:?}");
        assert!(close(s.p99_ms, 99.0), "{s:?}");
        assert!(close(s.max_ms, 100.0), "{s:?}");
    }

    #[test]
    fn no_interval_no_line_and_one_interval_no_pair() {
        assert_eq!(summarize(&mut []), None);
        let s = summarize(&mut [20_000]).unwrap();
        assert_eq!((s.n, s.jump15, s.ac1), (1, 0.0, 0.0));
        assert!(close(s.p99_ms, 20.0));
    }

    #[test]
    fn the_line_has_a_fixed_prefix_and_keys() {
        let mut us: Vec<u32> = (0..100).map(|i| if i % 2 == 0 { 10_000 } else { 23_334 }).collect();
        let summary = summarize(&mut us).unwrap();
        let text = Line { fg: "fsr2x", lost: 3, summary }.to_string();
        assert_eq!(
            text,
            "pacing: v=1 src=present_calls fg=fsr2x n=100 lost=3 mean_ms=16.67 min_ms=10.00 p50_ms=23.33 \
             p95_ms=23.33 p99_ms=23.33 max_ms=23.33 jump15=1.000 ac1=-0.990"
        );
        // key=value pairs after the prefix, each once.
        let pairs: Vec<&str> = text.trim_start_matches("pacing: ").split(' ').collect();
        assert!(pairs.iter().all(|p| p.split_once('=').is_some_and(|(k, v)| !k.is_empty() && !v.is_empty())));
    }

    #[test]
    fn the_recorder_keeps_intervals_between_calls_and_counts_what_has_no_room() {
        let start = Instant::now();
        let at = |us: u64| start + Duration::from_micros(us);
        let mut r = Box::new(Recorder::new());
        let mut out = Box::new([0u32; ROOM]);
        // The first present starts the first interval.
        r.push(at(0));
        assert_eq!(r.take(&mut out), (0, 0));
        r.push(at(16_000));
        r.push(at(50_000));
        assert_eq!(r.take(&mut out), (2, 0));
        assert_eq!(&out[..2], &[16_000, 34_000]);
        // The present before a line starts the next window's first interval.
        r.push(at(60_000));
        assert_eq!(r.take(&mut out), (1, 0));
        assert_eq!(out[0], 10_000);
        // Past the room: counted, not kept.
        for i in 1..=(ROOM as u64 + 5) {
            r.push(at(60_000 + i * 1_000));
        }
        assert_eq!(r.take(&mut out), (ROOM, 5));
        assert!(out.iter().all(|&v| v == 1_000));
        assert_eq!(r.take(&mut out), (0, 0));
    }

    #[test]
    fn switches_absent_leave_the_pacer_as_it_was() {
        assert_eq!(switches_from(|_| None), Switches::default());
        assert_eq!(Switches::default(), Switches { hires: false, smooth: false, priority: false });
    }

    #[test]
    fn switches_take_one_on_and_true() {
        for on in ["1", "on", "ON", " true "] {
            let s = switches_from(|name| (name == "LARP_PACER_HIRES").then(|| on.to_owned()));
            assert_eq!(s, Switches { hires: true, smooth: false, priority: false }, "{on:?}");
        }
        for off in ["0", "", "off", "2", "yes", "high", "time"] {
            let s = switches_from(|_| Some(off.to_owned()));
            assert_eq!(s, Switches::default(), "{off:?}");
        }
        let all = switches_from(|name| name.starts_with("LARP_PACER_").then(|| "1".to_owned()));
        assert_eq!(all, Switches { hires: true, smooth: true, priority: true });
        let smooth = switches_from(|name| (name == "LARP_PACER_SMOOTH").then(|| "1".to_owned()));
        assert_eq!(smooth, Switches { hires: false, smooth: true, priority: false });
        let priority = switches_from(|name| (name == "LARP_PACER_PRIORITY").then(|| "on".to_owned()));
        assert_eq!(priority, Switches { hires: false, smooth: false, priority: true });
    }

    #[test]
    fn the_default_smoothing_is_today_s_half() {
        let d = Duration::from_micros;
        // Half the interval and half the step, the step held to 4..100 ms.
        assert_eq!(smoothed(d(33_000), d(20_000), false), d(26_500));
        assert_eq!(smoothed(d(33_000), d(1_000), false), d(18_500));
        assert_eq!(smoothed(d(33_000), d(500_000), false), d(66_500));
        // A step of 40 ms against 32: half of each, no jump.
        assert_eq!(smoothed(d(32_000), d(41_000), false), d(36_500));
    }

    #[test]
    fn seven_eighths_smoothing_jumps_on_a_real_change_of_pace() {
        let d = Duration::from_micros;
        // Within a quarter of the interval: seven eighths of it, one of the step.
        assert_eq!(smoothed(d(32_000), d(36_000), true), d(32_500));
        assert_eq!(smoothed(d(32_000), d(24_000), true), d(31_000));
        // More than a quarter away (FPL's jump): the step at once.
        assert_eq!(smoothed(d(32_000), d(41_000), true), d(41_000));
        assert_eq!(smoothed(d(32_000), d(16_000), true), d(16_000));
        // The same bounds on the step as the half's.
        assert_eq!(smoothed(d(60_000), d(500_000), true), d(100_000));
        assert_eq!(smoothed(d(80_000), d(500_000), true), d(82_500));
        assert_eq!(smoothed(d(4_000), d(1_000), true), d(4_000));
    }
}
