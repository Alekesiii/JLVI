//! The title's `Sleep`, passed to the host with the call's place in the
//! title noted for the frame's waits (`larp_gpu::framewaits`): its
//! polls sleep where its render thread ends a frame and where one of its
//! pools has run out, and only the place tells those apart.
//!
//! (JLVI 0.6, vodka-rdna `5b8061e` by Sting Zhang, from MrEikka/jaxe and
//! VictoryX-dev/Revive PR #106, GPL-3.0-or-later.) `LARP_WAIT_SPIN_US=<µs>`
//! (off unless set, on every card, as upstream): the title's non-alertable
//! `WaitForSingleObject(Ex)` poll the object for that long (1 to 200 µs)
//! before blocking. Unset or `0`, those two are not hooked at all.
#![allow(non_snake_case)]

use std::hint::spin_loop;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HANDLE, WAIT_TIMEOUT};
use windows_sys::Win32::System::Threading::{
    WaitForSingleObject as host_wait_for_single_object,
    WaitForSingleObjectEx as host_wait_for_single_object_ex,
};

use super::apu::workers;
use crate::{HleModule, hle_export, runtime};

/// `Sleep(ms)`: the return address is the place, and it is on the stack
/// only here, before any frame of ours.
#[unsafe(naked)]
extern "system" fn Sleep(_ms: u32) {
    core::arch::naked_asm!("mov rdx, [rsp]", "jmp {from}", from = sym sleep_from::<false>)
}

// Choose the entry point when registering imports. Regular Sleep calls
// have no audio bookkeeping, TLS lookups or extra timing checks.
#[unsafe(naked)]
extern "system" fn timed_Sleep(_ms: u32) {
    core::arch::naked_asm!("mov rdx, [rsp]", "jmp {from}", from = sym sleep_from::<true>)
}

/// `Sleep(ms)` called from `caller`.
extern "system" fn sleep_from<const TIMED: bool>(ms: u32, caller: usize) {
    // An offset past the image's end is a caller above the title, and
    // reads as one.
    let place = runtime::main_image()
        .and_then(|base| caller.checked_sub(base))
        .unwrap_or(0);
    // SAFETY: plain wait.
    let sleep = || unsafe { windows_sys::Win32::System::Threading::Sleep(ms) };
    larp_gpu::framewaits::title_sleep(place, ms, || {
        if TIMED {
            workers::timed_sleep(place, ms, sleep);
        } else {
            sleep();
        }
    });
}

/// The longest spin the variable may ask for.
const MAX_WAIT_SPIN_US: u32 = 200;

/// The time between two polls while the title's wait spins.
const WAIT_POLL_INTERVAL: Duration = Duration::from_micros(1);

/// `LARP_WAIT_SPIN_US` read: unset, empty or no number, 0 (off); else at most
/// [`MAX_WAIT_SPIN_US`].
fn parse_wait_spin_us(raw: Option<&str>) -> u32 {
    raw.and_then(|v| v.trim().parse::<u32>().ok()).unwrap_or(0).min(MAX_WAIT_SPIN_US)
}

/// The spin, read once when the module is made (before the title's imports
/// are bound); its state is said in the log then.
fn wait_spin_us() -> u32 {
    static SPIN_US: OnceLock<u32> = OnceLock::new();
    *SPIN_US.get_or_init(|| {
        let spin_us = parse_wait_spin_us(std::env::var("LARP_WAIT_SPIN_US").ok().as_deref());
        tracing::info!(
            on = spin_us != 0,
            spin_us,
            "stabilite : attente courte des WaitForSingleObject du titre avant de bloquer (vodka-rdna 5b8061e, \
             Revive #106) : {} (LARP_WAIT_SPIN_US, eteint sauf 1 a 200 microsecondes)",
            if spin_us == 0 { "eteint" } else { "ACTIVE" }
        );
        spin_us
    })
}

/// Polls with `wait(0)` for `spin_us` before the wait asked for,
/// `wait(timeout_ms)`; a zero timeout or spin is that wait alone.
#[inline]
fn wait_with_spin(timeout_ms: u32, spin_us: u32, mut wait: impl FnMut(u32) -> u32) -> u32 {
    if timeout_ms == 0 || spin_us == 0 {
        return wait(timeout_ms);
    }
    let deadline = Instant::now() + Duration::from_micros(u64::from(spin_us));
    loop {
        let result = wait(0);
        if result != WAIT_TIMEOUT {
            return result;
        }
        let now = Instant::now();
        if now >= deadline {
            break;
        }
        let next_poll = now + WAIT_POLL_INTERVAL;
        while {
            let now = Instant::now();
            now < next_poll && now < deadline
        } {
            spin_loop();
        }
    }
    wait(timeout_ms)
}

/// An alertable wait goes straight to the host: APCs are its to deliver.
#[inline]
fn wait_ex_with_spin(timeout_ms: u32, spin_us: u32, alertable: i32, mut wait: impl FnMut(u32, i32) -> u32) -> u32 {
    if alertable != 0 {
        return wait(timeout_ms, alertable);
    }
    wait_with_spin(timeout_ms, spin_us, |timeout| wait(timeout, alertable))
}

extern "system" fn WaitForSingleObject(handle: HANDLE, timeout_ms: u32) -> u32 {
    // SAFETY: the title's own handle and timeout, passed on.
    wait_with_spin(timeout_ms, wait_spin_us(), |timeout| unsafe { host_wait_for_single_object(handle, timeout) })
}

extern "system" fn WaitForSingleObjectEx(handle: HANDLE, timeout_ms: u32, alertable: i32) -> u32 {
    wait_ex_with_spin(timeout_ms, wait_spin_us(), alertable, |timeout, alertable| {
        // SAFETY: the title's own handle, timeout and alertable flag, passed on.
        unsafe { host_wait_for_single_object_ex(handle, timeout, alertable) }
    })
}

pub(crate) fn module() -> HleModule {
    // (vodka v0.7.1) `Sleep`'s timed entry only when the audio timing is on.
    let mut sleep = hle_export!(Sleep);
    if workers::timing_enabled() {
        sleep.address = timed_Sleep as *const () as usize;
    }
    let mut exports = vec![sleep];
    // (Unset: the title's waits are not hooked, as JLVI 0.6.0.)
    if wait_spin_us() != 0 {
        exports.push(hle_export!(WaitForSingleObject));
        exports.push(hle_export!(WaitForSingleObjectEx));
    }
    HleModule {
        name: "waits",
        dlls: &["kernel32.dll", "kernelbase.dll", "api-ms-win-core-synch-*"],
        exports,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Foundation::WAIT_OBJECT_0;

    // (JLVI 0.6, vodka-rdna 5b8061e.) Unset, the spin is off: the waits are
    // not hooked and JLVI 0.6.0's path stands.
    #[test]
    fn wait_spin_is_off_unless_set_and_bounded() {
        assert_eq!(parse_wait_spin_us(None), 0);
        assert_eq!(parse_wait_spin_us(Some("")), 0);
        assert_eq!(parse_wait_spin_us(Some("0")), 0);
        assert_eq!(parse_wait_spin_us(Some("not-a-number")), 0);
        assert_eq!(parse_wait_spin_us(Some(" 50 ")), 50);
        assert_eq!(parse_wait_spin_us(Some("200")), 200);
        assert_eq!(parse_wait_spin_us(Some("201")), MAX_WAIT_SPIN_US);
        if std::env::var_os("LARP_WAIT_SPIN_US").is_none() {
            assert_eq!(wait_spin_us(), 0);
            let names: Vec<&str> = module().exports.iter().map(|e| e.name).collect();
            assert_eq!(names, ["Sleep"], "unset, only Sleep is hooked");
        }
    }

    #[test]
    fn a_spin_returns_what_a_poll_found_and_keeps_the_waits_asked_for() {
        let mut calls = Vec::new();
        assert_eq!(wait_with_spin(100, 50, |t| { calls.push(t); WAIT_OBJECT_0 }), WAIT_OBJECT_0);
        assert_eq!(calls, [0]);
        // A zero timeout, or no spin: the wait asked for alone.
        let mut calls = Vec::new();
        assert_eq!(wait_with_spin(0, 50, |t| { calls.push(t); WAIT_TIMEOUT }), WAIT_TIMEOUT);
        assert_eq!(wait_with_spin(25, 0, |t| { calls.push(t); WAIT_TIMEOUT }), WAIT_TIMEOUT);
        assert_eq!(calls, [0, 25]);
        // Nothing found in the spin: the wait asked for after it.
        let mut calls = Vec::new();
        assert_eq!(wait_with_spin(25, 5, |t| { calls.push(t); WAIT_TIMEOUT }), WAIT_TIMEOUT);
        assert_eq!(calls.last(), Some(&25));
        assert!(calls[..calls.len() - 1].iter().all(|&t| t == 0));
        // An alertable wait is passed on as it is.
        let mut calls = Vec::new();
        assert_eq!(wait_ex_with_spin(25, 50, 1, |t, a| { calls.push((t, a)); WAIT_OBJECT_0 }), WAIT_OBJECT_0);
        assert_eq!(calls, [(25, 1)]);
    }
}
