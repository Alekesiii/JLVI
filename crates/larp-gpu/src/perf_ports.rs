//! (JLVI 0.5.3, milestone 234, CPU lot B.) Ports that look for CPU time per
//! frame, each behind a switch that is OFF unless asked, in two groups:
//!
//! - [`SEND_GATES`] (`LARP_SEND_GATES`), the submission side, from vodka:
//!   [`upload_growth_gate`] (vodka 0.7.0, #677), [`copy_order_lockfree`]
//!   (vodka PR #1119);
//! - [`DRAW_MEMOS`] (`LARP_DRAW_MEMOS`), the draws' side, from MiniXS
//!   v2.2.0-rc.3 (#660): [`looked_memo`] (#635), [`tablefill_cache`] (`53be13e`).
//!
//! A group's variable turns every port of it on; each port has a variable of
//! its own, which wins over its group's when it says on (`1`, `on`, `true`,
//! `yes`) or off (`0`, `off`, `false`, `no`), any case, spaces around. Unset
//! or any other value: the group's. A group's variable is on only for the
//! words that say on. Off, every path is JLVI 0.5.2's.
//!
//! Each is read once ([`std::sync::OnceLock`]) and said in the log with its
//! state and where the state came from; [`say`] reads them all when the host
//! is made, so the lines are at the start of every log. Each is runtime-only
//! (`crate::pipeline::manifest`'s `RUNTIME_ONLY`, `SWITCHES`): none changes
//! a translation, a root signature, a description or a static sampler.

use std::ffi::OsStr;
use std::sync::OnceLock;

/// The submission side's group (vodka).
pub(crate) const SEND_GATES: &str = "LARP_SEND_GATES";
/// The draws' side's group (MiniXS v2.2.0-rc.3).
pub(crate) const DRAW_MEMOS: &str = "LARP_DRAW_MEMOS";

/// Every variable of this module, the groups' first: each is in
/// `crate::pipeline::manifest`'s `RUNTIME_ONLY` (checked there by a test).
#[cfg(test)]
pub(crate) const SWITCHES: &[&str] = &[
    SEND_GATES,
    DRAW_MEMOS,
    "LARP_UPLOAD_GROWTH_GATE",
    "LARP_COPY_ORDER_LOCKFREE",
    "LARP_LOOKED_MEMO",
    "LARP_TABLEFILL_CACHE",
];

/// What a value says: on, off, or nothing (unset, not text, another word).
fn said(value: Option<&OsStr>) -> Option<bool> {
    let v = value?.to_str()?.trim().to_ascii_lowercase();
    match v.as_str() {
        "1" | "on" | "true" | "yes" => Some(true),
        "0" | "off" | "false" | "no" => Some(false),
        _ => None,
    }
}

/// A port's state: its own variable's word if it says one, else its group's.
fn port_state(own: Option<&OsStr>, group: bool) -> (bool, bool) {
    match said(own) {
        Some(on) => (on, true),
        None => (group, false),
    }
}

/// A group's switch, read once and said in the log: on only if asked.
fn group(cell: &OnceLock<bool>, var: &'static str, label: &str) -> bool {
    *cell.get_or_init(|| {
        let on = said(std::env::var_os(var).as_deref()) == Some(true);
        tracing::info!(on, "perf (lot B) : groupe {label} ({var}, eteint sauf 1)");
        on
    })
}

/// A port's switch, read once and said in the log, with the variable that
/// decided it (its own, or its group's).
fn port(
    cell: &OnceLock<bool>,
    var: &'static str,
    group_var: &'static str,
    group_on: fn() -> bool,
    label: &str,
) -> bool {
    *cell.get_or_init(|| {
        let (on, own) = port_state(std::env::var_os(var).as_deref(), group_on());
        let by = if own { var } else { group_var };
        tracing::info!(on, par = by, "perf (lot B) : {label} ({var})");
        on
    })
}

/// `LARP_SEND_GATES`: every port of the submission side.
pub(crate) fn send_gates() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    group(&ON, SEND_GATES, "envois (vodka #677, PR #1119)")
}

/// `LARP_DRAW_MEMOS`: every port of the draws' side.
pub(crate) fn draw_memos() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    group(&ON, DRAW_MEMOS, "tirages (MiniXS rc.3)")
}

/// vodka 0.7.0, otormund's #677 (`a25f70de7d`, GPL-3.0-or-later): an upload
/// heap is made by one thread at a time through a gate shared with the
/// speculative worker (`crate::refill`), waited for at most 2 s; past that,
/// or asked again by the thread that holds it (a driver callback during the
/// creation), the caller falls back to a committed buffer instead of waiting
/// on the kind's lock without end (`crate::heaps` `take`, `request_growth`).
/// With `LARP_HEAP_GROW_ONE=0` it changes nothing. Off: `GROWTH`'s lock, as
/// JLVI 0.5.2.
pub(crate) fn upload_growth_gate() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    port(&ON, "LARP_UPLOAD_GROWTH_GATE", SEND_GATES, send_gates, "croissance des tas d'envoi par une porte bornee a 2 s (vodka #677)")
}

/// vodka PR #1119 (open upstream, `c29090f6a9`, GPL-3.0-or-later): a host queue's place
/// behind the copy queue's fence (`crate::host` `Host::behind_copies`) is published per
/// queue (`CopyOrder`), so a repeated check is an atomic load instead of a lock, and the
/// copies' fence is signalled (`Host::signal_copies`) without an atomic exchange when
/// nothing was sent. The same waits go on the same queues, under the submission lock as
/// before: only the CPU's bookkeeping changes (nanoseconds a check, vodka's measure). Off:
/// the lock of `copy_waited`, as JLVI 0.5.2.
pub(crate) fn copy_order_lockfree() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    port(&ON, "LARP_COPY_ORDER_LOCKFREE", SEND_GATES, send_gates, "file de copie : ordre publie sans verrou (vodka PR #1119)")
}

/// MiniXS v2.2.0-rc.3 (`f24d23b`, Androtim/MiniXS#635 "Looked v1"): `crate::draw`'s
/// `readable` remembers, per host list on each recording thread, its answer (`Steady` in
/// `crate::draw`) for a view without a staged slot, by the view and its kind, while the list,
/// its refreshes and its texture writes stand (as `Seen` does for numbered slots; up to 4096
/// answers, a buffer of the layer's kept until the list resets), and answers a later use of
/// the same view from it: the view's resolution, its refresh or hold and the texture's use
/// are not asked again. With it, a read that the command's own write took the place of
/// leaves no answer (MiniXS `b063a30`'s guard). Off: asked at every use, as JLVI 0.5.2.
pub(crate) fn looked_memo() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    port(&ON, "LARP_LOOKED_MEMO", DRAW_MEMOS, draw_memos, "memo Looked des vues sans case (MiniXS #635)")
}

/// MiniXS v2.2.0-rc.3 (`53be13e`): `crate::tablefill` `entries` keeps, per recording thread
/// in 512 slots by the layout's address, the entries it read from a table layout, and gives
/// them again while the layout's header (its count and runs, bytes +8 to +15) and first
/// word are the same, instead of reading its words. Only where a table's list is built again
/// (`crate::draw` `stand`). A word after the first changed under the same header and first
/// word would not be seen (title layouts live as long as their users). Off: read each time,
/// as JLVI 0.5.2.
pub(crate) fn tablefill_cache() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    port(&ON, "LARP_TABLEFILL_CACHE", DRAW_MEMOS, draw_memos, "cache des dispositions de tables (MiniXS 53be13e)")
}

/// Reads every switch of this module, so that each says its state in the
/// log when the host is made (`crate::host` `create`).
pub(crate) fn say() {
    let _ = (send_gates(), draw_memos(), upload_growth_gate(), copy_order_lockfree(), looked_memo(), tablefill_cache());
}

#[cfg(test)]
mod tests {
    use super::{port_state, said};
    use std::ffi::OsStr;

    /// (JLVI 0.5.3, lot B.) A group is on only for the words that say on.
    #[test]
    fn a_lot_b_group_is_off_unless_asked() {
        let on = |v: Option<&str>| said(v.map(OsStr::new)) == Some(true);
        assert!(!on(None));
        for off in ["", "0", "off", "no", "false", "2", "anything", " "] {
            assert!(!on(Some(off)), "{off:?}");
        }
        for asked in ["1", " 1 ", "on", "ON", "true", "Yes", "\t1\r\n"] {
            assert!(on(Some(asked)), "{asked:?}");
        }
    }

    /// (JLVI 0.5.3, lot B.) A port's own variable wins when it says on or
    /// off; unset or another word leaves its group's state.
    #[test]
    fn a_lot_b_port_follows_its_group_unless_it_says_otherwise() {
        for group in [false, true] {
            assert_eq!(port_state(None, group), (group, false));
            for other in ["", "2", "maybe", " "] {
                assert_eq!(port_state(Some(OsStr::new(other)), group), (group, false), "{other:?}");
            }
            for on in ["1", "on", " TRUE ", "yes"] {
                assert_eq!(port_state(Some(OsStr::new(on)), group), (true, true), "{on:?}");
            }
            for off in ["0", "off", "False", " no "] {
                assert_eq!(port_state(Some(OsStr::new(off)), group), (false, true), "{off:?}");
            }
        }
    }

    /// (JLVI 0.5.3, lot B.) Every switch is a `LARP_` name, upper case, once.
    #[test]
    fn lot_b_switches_are_listed_once() {
        let mut seen = std::collections::HashSet::new();
        for knob in super::SWITCHES {
            assert!(seen.insert(*knob), "{knob} is listed twice");
            assert!(knob.starts_with("LARP_") && *knob == knob.to_ascii_uppercase(), "{knob}");
        }
    }
}
