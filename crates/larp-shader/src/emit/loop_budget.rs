//! The loop budget (`LARP_SHADER_LOOP_BUDGET`): one count of the loop passes of an invocation of
//! a compute program, shared by all of its counted loops, on top of each loop's own limit
//! (`lower::LOOP_LIMIT`: 4,096 passes per entry into a compute loop).
//!
//! Why: a loop limit is per entry, so nested loops multiply it. A loop that never meets its
//! exit (a count read from data the host has not got yet, at the entry into the world) then
//! runs 4,096 x 4,096 passes and more per lane; the card's watchdog resets the device
//! (`DXGI_ERROR_DEVICE_HUNG` / `REMOVED`, NVIDIA Xid 109). larpcity/larp#2974 named the
//! programs, the 32 `Gather_Classified_*` compute programs of the world's lighting (indirect
//! dispatches, `indirect.rs`'s `BOUNDED` entries with `Bound::Writer`), and vodka#1056 the same
//! losses; JLVI 0.4 and 0.5 lost the card 45 to 96 s after the start the same way.
//!
//! What (after larpcity/larp#3007 with the review's fixes, not merged there; ported, the
//! emitters differ): each counted back edge of a compute program also counts into one
//! invocation-private counter (`bitcode::Module::loop_budget_global`, a mutable internal `i32`
//! global, HLSL's `static`). A pass is taken only while the passes before it are under the
//! budget; the count stops at the budget, so a pass past it leaves the loop as a pass past the
//! loop's own limit does: by the loop's exit at a conditional back edge, out of the program at
//! an unconditional one. The loop limits stay as they were. On by default with 65,536
//! (11 hangs in 11 world entries before, 11 clean sessions after in #2974); `0` turns it off,
//! another number (decimal or `0x` hex) sets it.
//!
//! Lane pairs (`bitcode::pairs`, a console wave64 compute program run two console lanes to a
//! host thread): the counter is carried, the two lanes of a thread sharing it, only where the
//! whole console wave takes the store with one value (outside every per-lane region, and of a
//! value that does not differ between the lanes); the thread then stores it once, so each lane
//! gets the budget as set. Anything else still refuses the pairing.
//!
//! Scope (group barriers): the budget makes a lane leave a loop, or the program, earlier than
//! the rest of its group, which is harmless unless a group barrier follows: the others would
//! wait there for a lane that left (the loop limits already had this; NVIDIA waits for every
//! thread, `lower.rs`'s `s_barrier`). So the budget stays only in a program where no group
//! barrier stands in a block a lane can reach from a back edge that spends from it
//! (`bitcode::Module::barrier_after`, in the lowered module, so the barriers the lowering makes
//! itself count as the console's do). Then a lane the budget stops meets no barrier after it,
//! and before it every lane ran as without the budget; and as a lane can be at such a back edge
//! only after it passed every barrier before it, the barriers each lane meets are the same with
//! the budget and without. Any other program is lowered again without it (`lower::lower`), as it
//! was before. The `Gather_Classified` programs have no barrier.
//!
//! Cache: the budget's code is not part of the translator's identity (`crate::sources` without
//! the marked lines, [`identity_source`]): a translation the budget does not change keeps its
//! entry through the update. The translations it may change, of compute programs that loop
//! ([`applies`]), are keyed by its value and its code ([`code_digest`]); with the budget off
//! every key is as before. So a budget-less translation is never served to a program that has
//! one. A line of the translator's sources that belongs to the budget ends with
//! [`MARK`]; a run of them stands between [`BEGIN`] and [`END`] lines; such code must change
//! nothing in a program the budget does not apply to. This file and `bitcode/loop_budget.rs`
//! are the budget's whole.

use std::borrow::Cow;

use crate::ShaderError;
use crate::native::{HwStage, NativeProgram};

/// The budget's default: 2^16 loop passes per invocation.
pub const DEFAULT: u32 = 1 << 16;

/// The switch.
pub const SWITCH: &str = "LARP_SHADER_LOOP_BUDGET";

/// The budget as `LARP_SHADER_LOOP_BUDGET` sets it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setting {
    /// On, with this many loop passes per invocation (unset: [`DEFAULT`]).
    On(u32),
    /// `0`: off, every translation as before.
    Off,
    /// A value that is no number: the default kept.
    Unreadable,
}

impl Setting {
    /// The budget, if any.
    pub fn budget(self) -> Option<u32> {
        match self {
            Setting::On(n) => Some(n),
            Setting::Off => None,
            Setting::Unreadable => Some(DEFAULT),
        }
    }
}

/// `LARP_SHADER_LOOP_BUDGET`'s value: a decimal or `0x` hex number, `0` off; unset or empty,
/// the default.
pub fn parse(value: Option<&str>) -> Setting {
    let Some(value) = value.map(str::trim).filter(|v| !v.is_empty()) else {
        return Setting::On(DEFAULT);
    };
    let parsed = match value.strip_prefix("0x").or_else(|| value.strip_prefix("0X")) {
        Some(hex) => u32::from_str_radix(hex, 16).ok(),
        None => value.parse().ok(),
    };
    match parsed {
        Some(0) => Setting::Off,
        Some(n) => Setting::On(n),
        None => Setting::Unreadable,
    }
}

#[cfg(test)]
thread_local! {
    static TEST_SETTING: std::cell::Cell<Option<Setting>> = const { std::cell::Cell::new(None) };
}

/// Runs `f` with the budget set to `setting` on this thread (tests).
#[cfg(test)]
pub(crate) fn with_setting<R>(setting: Setting, f: impl FnOnce() -> R) -> R {
    let was = TEST_SETTING.replace(Some(setting));
    let r = f();
    TEST_SETTING.set(was);
    r
}

/// The budget as the environment sets it, read once.
pub fn setting() -> Setting {
    #[cfg(test)]
    if let Some(s) = TEST_SETTING.get() {
        return s;
    }
    static SETTING: std::sync::OnceLock<Setting> = std::sync::OnceLock::new();
    *SETTING.get_or_init(|| parse(std::env::var(SWITCH).ok().as_deref()))
}

/// The budget, if it is on.
pub fn loop_budget() -> Option<u32> {
    setting().budget()
}

thread_local! {
    /// The budget held back for the program being lowered ([`hold`]).
    static HELD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// A back edge of the program being lowered spent from the budget ([`spent`]).
    static SPENT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The budget for a program of `stage` being lowered: compute programs only, and none once it
/// is held back for this program.
pub(super) fn for_program(stage: HwStage) -> Option<u32> {
    if stage != HwStage::Cs || HELD.get() {
        return None;
    }
    loop_budget()
}

/// What the lowering stops with when a group barrier can follow a back edge that spends from
/// the budget (never returned by a translation: `lower::lower` lowers the program again).
pub(super) const REACHES_BARRIER: ShaderError = ShaderError::Unsupported {
    offset: 0,
    what: "the loop budget where a group barrier can follow it",
};

/// One program's lowering (`lower::lower`): the budget neither held back nor spent at its start,
/// and both as they were once it is done.
pub(super) struct Lowering(bool, bool);

pub(super) fn lowering() -> Lowering {
    Lowering(HELD.replace(false), SPENT.replace(false))
}

impl Drop for Lowering {
    fn drop(&mut self) {
        HELD.set(self.0);
        SPENT.set(self.1);
    }
}

/// A back edge of the program being lowered spends from the budget.
pub(super) fn note_spent() {
    SPENT.set(true);
}

/// Whether a back edge of the program being lowered spent from the budget, which is not held
/// back yet. A lowering that did and stopped ([`REACHES_BARRIER`], or anything else, as lane
/// pairs that could not carry it) is done again without it: the budget never makes a lowering
/// fail that succeeds without it, nor a program lose its form for another.
pub(super) fn spent() -> bool {
    SPENT.get() && !HELD.get()
}

/// Holds the budget back for the rest of this program's lowering; whether it was not yet.
pub(super) fn hold() -> bool {
    !HELD.replace(true)
}

/// Whether the budget may change the translation of `container` ([`super::translate`]): when it
/// is on, for a compute program whose code loops ([`applies_to`]). A superset of the programs
/// it changes (it spends only at a counted back edge, and not where a barrier can follow): the
/// others' translations are those of the translator without it. With the screen effects left
/// out of the program as [`super::with_postfx_strips`] sets them, as the translation is made.
pub fn applies(container: &[u8]) -> bool {
    if loop_budget().is_none() {
        return false;
    }
    let Ok(c) = crate::dxbc::Container::parse(container) else {
        return false;
    };
    let Ok(mut native) = super::translated_program(&c) else {
        return false;
    };
    // (asked at every look-up of the cache: no more of a program of another stage)
    if native.stage != HwStage::Cs {
        return false;
    }
    // (the code `translate` builds from: the screen effects' patches, then the rules' code)
    super::postfx::apply(&mut native);
    applies_to(&native)
}

/// Whether the budget may change the translation of `native` (the program `translate` builds,
/// screen effects applied): a compute program whose code, as the IR is built from it
/// ([`NativeProgram::patched_code`], `ir::build`), has a jump or a branch back to or before
/// itself. Every loop of the IR has one (an edge of a cycle goes back), and no later form of
/// the program adds a cycle. Code that does not decode may loop.
pub fn applies_to(native: &NativeProgram) -> bool {
    native.stage == HwStage::Cs && loops_back(&native.patched_code())
}

fn loops_back(code: &[u8]) -> bool {
    use crate::gfx10::{self, Flow};
    let Ok(list) = gfx10::decode(code) else {
        return true;
    };
    list.iter().any(|inst| {
        let before = |at| list[..list.partition_point(|i| i.offset < at)].last();
        match gfx10::control(inst, code.len(), before) {
            Ok(Flow::Jump(t) | Flow::Branch(t)) => t <= inst.offset,
            Ok(_) => false,
            Err(_) => true,
        }
    })
}

/// The end of a line of the translator's sources that belongs to the budget.
pub const MARK: &str = "// @loop-budget";
/// A line that opens a run of such lines (itself one of them).
pub const BEGIN: &str = "// @loop-budget {";
/// The line that closes it (itself one of them).
pub const END: &str = "// @loop-budget }";

/// Each line of `source` (`\n`-separated, kept whole) and whether it belongs to the budget.
fn lines(source: &str) -> impl Iterator<Item = (&str, bool)> {
    let mut run = false;
    source.split_inclusive('\n').map(move |line| {
        let text = line.trim();
        if text == BEGIN {
            run = true;
            return (line, true);
        }
        if run {
            run = text != END;
            return (line, true);
        }
        (line, text.ends_with(MARK))
    })
}

/// `source` without the budget's lines: what the translator's identity is made of.
pub fn identity_source(source: &str) -> Cow<'_, str> {
    if !source.contains(MARK) {
        return Cow::Borrowed(source);
    }
    Cow::Owned(lines(source).filter(|l| !l.1).map(|l| l.0).collect())
}

/// The budget's lines of `source`.
pub fn budget_source(source: &str) -> String {
    lines(source).filter(|l| l.1).map(|l| l.0).collect()
}

/// The budget's own files, this one and `bitcode/loop_budget.rs`: `crate::sources` leaves them
/// out, their text is in [`code_digest`] (the crate's `tests/sources.rs` checks it).
pub fn own_files() -> [&'static str; 2] {
    [include_str!("loop_budget.rs"), include_str!("bitcode/loop_budget.rs")]
}

/// The budget's code in this crate: its own files ([`own_files`]) and the marked lines of the
/// translator's sources, carriage returns left out (a checkout's line ends change nothing).
/// With the budget's value, the key of a translation it changes.
pub fn code_digest() -> &'static [u8; 32] {
    static DIGEST: std::sync::OnceLock<[u8; 32]> = std::sync::OnceLock::new();
    DIGEST.get_or_init(|| {
        let mut hash = blake3::Hasher::new();
        let mut part = |text: &str| {
            let text = text.replace('\r', "");
            hash.update(&(text.len() as u64).to_le_bytes());
            hash.update(text.as_bytes());
        };
        for file in own_files() {
            part(file);
        }
        for source in crate::sources() {
            part(&budget_source(source));
        }
        *hash.finalize().as_bytes()
    })
}

#[cfg(test)]
pub(super) mod fixtures {
    use super::super::{HostShader, ShaderError};
    use crate::native::{ComputeIo, HwStage, NativeProgram, ResourceType, RootParam, RootType, StageIo, UsedResource};
    use crate::{io, ir, resource, structure};

    pub const S_ENDPGM: u32 = 0xBF81_0000;
    pub const S_NOP: u32 = 0xBF80_0000;
    pub const S_BARRIER: u32 = 0xBF8A_0000;
    /// `s_cmp_eq_u32 s0, s1`: two root constants, a condition the code cannot know.
    pub const S_CMP_S0_S1: u32 = 0xBF06_0100;
    /// `v_mov_b32 v0, s0`.
    pub const V_MOV_V0_S0: u32 = 0x7E00_0200;
    /// `v_mbcnt_lo_u32_b32 v7, -1, 0`: code that reads other lanes (a wave64 program then
    /// keeps 64 lanes, the form lane pairs start from).
    pub const V_MBCNT: [u32; 2] = [0xD765_0007, 0x0001_00C1];

    /// `s_branch` by `rel` dwords from the next instruction.
    pub const fn s_branch(rel: i16) -> u32 {
        0xBF82_0000 | rel as u16 as u32
    }
    pub const fn s_cbranch_scc0(rel: i16) -> u32 {
        0xBF84_0000 | rel as u16 as u32
    }
    pub const fn s_cbranch_scc1(rel: i16) -> u32 {
        0xBF85_0000 | rel as u16 as u32
    }

    /// No loop.
    pub fn plain() -> Vec<u32> {
        vec![V_MOV_V0_S0]
    }

    /// One loop, left by its back edge's own test (`s_cbranch_scc1` back).
    pub fn one_loop() -> Vec<u32> {
        vec![V_MOV_V0_S0, S_NOP, S_CMP_S0_S1, s_cbranch_scc1(-2)]
    }

    /// Two nested loops whose back edges are unconditional (`s_branch` back): a lane over a
    /// limit leaves the program there (larpcity/larp#3007's test program).
    pub fn nested_jump() -> Vec<u32> {
        vec![
            V_MOV_V0_S0,
            S_NOP,
            S_CMP_S0_S1, // outer header (word 2)
            S_CMP_S0_S1, // inner header (word 3)
            s_cbranch_scc0(1),
            s_branch(-3), // inner back edge to word 3
            S_CMP_S0_S1,
            s_cbranch_scc0(1),
            s_branch(-7), // outer back edge to word 2
        ]
    }

    /// Two nested loops whose back edges are conditional (`s_cbranch_scc1` back): a lane over
    /// a limit leaves each loop by its exit, so the outer loop enters the inner one again and
    /// the limits multiply (4,096 x 4,096 passes for a compute program).
    pub fn nested_branch() -> Vec<u32> {
        vec![
            V_MOV_V0_S0,
            S_NOP,
            S_CMP_S0_S1,        // outer header (word 2)
            S_CMP_S0_S1,        // inner header (word 3)
            s_cbranch_scc1(-2), // inner back edge to word 3
            S_CMP_S0_S1,
            s_cbranch_scc1(-5), // outer back edge to word 2
        ]
    }

    /// [`nested_branch`] with a group barrier after the loops.
    pub fn barrier_after() -> Vec<u32> {
        let mut body = nested_branch();
        body.push(S_BARRIER);
        body
    }

    /// [`nested_branch`] with a group barrier before the loops.
    pub fn barrier_before() -> Vec<u32> {
        let mut body = vec![S_BARRIER];
        body.extend(nested_branch());
        body
    }

    /// [`nested_jump`] after code that reads other lanes (for a wave64 program).
    pub fn wave64_nested() -> Vec<u32> {
        let mut body = V_MBCNT.to_vec();
        body.extend(nested_jump());
        body
    }

    /// A console compute program in a group of `threads` (wave64 with `wave64`): `s0..s3` root
    /// constants, a raw buffer view at `s[8:11]` from the table at `s4`, then `body`, then every
    /// lane stores `v0`.
    pub fn compute(body: &[u32], threads: u32, wave64: bool) -> NativeProgram {
        let mut words = vec![0xBE80_0000 | 5 << 16 | 0x03 << 8 | 0x80];
        words.extend([0x3D << 26 | 0x02 << 18 | 8 << 6 | (4 >> 1), 125 << 25]);
        words.extend_from_slice(body);
        words.extend([0x38 << 26 | 0x1C << 18, 0x80 << 24 | (8 >> 2) << 16]);
        words.push(S_ENDPGM);
        NativeProgram {
            stage: HwStage::Cs,
            wave64,
            vgprs: 8,
            layout: vec![
                RootParam { root: RootType::Constants, table_offset_dwords: 0, sgprs: 4, base_register: 0, user_data: 0, slot: 0 },
                RootParam { root: RootType::Table, table_offset_dwords: 0, sgprs: 1, base_register: 0, user_data: 4, slot: 1 },
            ],
            used: vec![UsedResource {
                kind: ResourceType::Uav,
                root: RootType::Table,
                table_offset_dwords: 0,
                lower_bound: 0,
                stride: 0,
                dwords: 4,
                user_data: 4,
                slot: 1,
            }],
            io: StageIo::Cs(ComputeIo { rsrc2: 5 << 1, threads: [threads, 1, 1] }),
            code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
        }
    }

    /// A console pixel program that runs `body` and exports nothing.
    pub fn pixel(body: &[u32]) -> NativeProgram {
        let mut words = body.to_vec();
        words.push(S_ENDPGM);
        NativeProgram {
            stage: HwStage::Ps,
            wave64: false,
            vgprs: 8,
            layout: vec![RootParam {
                root: RootType::Constants,
                table_offset_dwords: 0,
                sgprs: 4,
                base_register: 0,
                user_data: 0,
                slot: 0,
            }],
            used: Vec::new(),
            io: StageIo::Ps { inputs: Vec::new(), input_addr: 0, db_shader_control: 0, cb_shader_mask: 0, patches: Vec::new() },
            code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
        }
    }

    /// `native` translated as [`super::super::emit`] does (its retries included), with
    /// `paired`: as [`super::super::lane_pairs`] does on a host of 32-lane waves; and the wave
    /// size it asks of the host.
    pub fn translated(native: &NativeProgram, paired: bool) -> Result<(HostShader, Option<u32>), ShaderError> {
        let p = ir::build(&native.code, native.wave64, native.vgprs)?;
        let c = crate::dxbc::Container { digest: [0; 16], version: (0, 0), size: 0, parts: Vec::new(), raw: &[] };
        if paired {
            let was = super::super::lower::TEST_HOST_WAVE32.replace(Some(true));
            let r = super::super::lane_pairs(&c, native, &p);
            super::super::lower::TEST_HOST_WAVE32.set(was);
            return r;
        }
        let st = structure::structure(&p)?;
        let res = resource::track(&p, &native.layout, native.stage, Some(&st))?;
        let io = io::raise(&p, native)?;
        super::super::emit(&c, native, &p, &st, &io, &res).map(|s| (s, None))
    }

    /// The fixtures by name: the program, whether it is lowered as lane pairs, and the BLAKE3
    /// of its translation by JLVI 0.5 (d86c2cf, before the budget), taken there.
    // (JLVI 0.6.2) Goldens taken again with the budget off on vodka v0.7.3's translator, which
    // changes the compute fixtures' DXIL (the pixel one is unchanged).
    pub fn all() -> Vec<(&'static str, NativeProgram, bool, &'static str)> {
        vec![
            ("plain", compute(&plain(), 32, false), false, "c42fce646a9e7d0d4232cf0f4d6ca2a713a8a8bd03f7534bddf3e0610afc3572"),
            ("one_loop", compute(&one_loop(), 32, false), false, "500fb6812e0a50b63f2779a172516ac286d80e05ad143b23cef0260ddb01dd20"),
            ("nested_jump", compute(&nested_jump(), 32, false), false, "8264411e414940caeb59bae946d4fd24a9e08c3143d4fdca9fc4a3e4d459e294"),
            ("nested_branch", compute(&nested_branch(), 32, false), false, "39441087183ccd2e5633c3ade3cec2cce2833208cc0851c70899b2b825d1dda6"),
            ("barrier_after", compute(&barrier_after(), 64, false), false, "fc95eaa68ad13a59d8f62dd31f7e5ced8e7fc44266e21087d6a5165255bfea49"),
            ("barrier_before", compute(&barrier_before(), 64, false), false, "18e1adbf39dc077fcd3570369f43d3f77317e30f92943b3e86b271a2f6381c1f"),
            ("wave64_paired", compute(&wave64_nested(), 64, true), true, "73dbbce4c5425714c0bbbf0c2cd20938d9f7b1ada8e6998bb411a016807eabf7"),
            ("pixel_nested", pixel(&nested_branch()[1..]), false, "128ce08ac2ee328a7b741d3b9820fe184cf541f497c2737bd2259881ae97f9de"),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::super::bitcode::loop_budget::{Seen, watch};
    use super::fixtures::{self, compute, translated};
    use super::{Setting, with_setting};

    /// Steps the interpreter runs an invocation for: enough for a budget of 1,000 passes, far
    /// too few for the 4,096 x 4,096 passes of two nested loops without it.
    const STEPS: u64 = 400_000;

    /// `native` translated with `setting` (lane pairs with `paired`), its DXIL checked by the
    /// validator where the SDK has one, and what the interpreter saw of the module written.
    fn lowered(native: &crate::native::NativeProgram, paired: bool, setting: Setting) -> (Vec<u8>, Option<u32>, Seen) {
        let (r, mut seen) = watch(STEPS, || with_setting(setting, || translated(native, paired)));
        let (shader, wave) = r.expect("translates");
        let last = seen.pop().expect("a module written");
        if let Ok(mut v) = super::super::validator::Validator::load(super::super::validator::Validator::default_path().as_deref()) {
            let mut copy = shader.dxil.clone();
            v.validate(&mut copy).expect("DXIL validation failed");
        }
        (shader.dxil, wave, last)
    }

    #[test]
    fn the_budget_is_on_by_default_and_0_turns_it_off() {
        assert_eq!(super::parse(None), Setting::On(65_536));
        assert_eq!(super::parse(Some("")), Setting::On(65_536));
        assert_eq!(super::parse(Some(" 1000 ")), Setting::On(1000));
        assert_eq!(super::parse(Some("0x10000")), Setting::On(65_536));
        assert_eq!(super::parse(Some("0")), Setting::Off);
        assert_eq!(super::parse(Some("0x0")), Setting::Off);
        assert_eq!(super::parse(Some("no")), Setting::Unreadable);
        assert_eq!(Setting::Unreadable.budget(), Some(65_536));
        assert_eq!(Setting::Off.budget(), None);
    }

    /// Two nested loops whose limits multiply (each left by its exit at its own limit): with
    /// the budget they share one counter, and the invocation ends at the budget; without it,
    /// it runs past what the interpreter allows (4,096 x 4,096 passes). Both kinds of back edge
    /// (in [`fixtures::nested_jump`] the optimiser finds the outer one dead: the inner loop is
    /// left only where the outer one is left too, so one back edge spends there).
    #[test]
    fn nested_loops_share_one_budget_and_end_at_it() {
        let budget = 1000;
        for (name, body, stores) in [("nested_branch", fixtures::nested_branch(), 2), ("nested_jump", fixtures::nested_jump(), 1)] {
            let native = compute(&body, 32, false);
            let (_, _, on) = lowered(&native, false, Setting::On(budget));
            assert_eq!(on.budgets, 1, "{name}: one counter for both loops");
            assert_eq!(on.budget_stores, stores, "{name}: the live back edges spend from it");
            assert!(on.run.ended, "{name}: {:?}", on.run);
            assert!(
                (u64::from(budget)..=u64::from(budget) + 2).contains(&on.run.budget_passes),
                "{name}: the invocation ends at the budget: {:?}",
                on.run
            );
        }
        let native = compute(&fixtures::nested_branch(), 32, false);
        let (_, _, off) = lowered(&native, false, Setting::Off);
        assert_eq!(off.budgets, 0);
        assert!(!off.run.ended, "without the budget the nested limits multiply: {:?}", off.run);
    }

    /// A console wave64 program lowered as lane pairs (two console lanes per host thread) keeps
    /// its form with the budget: the pairing carries the counter, one store per back edge, not
    /// one per console lane, and the host waves are of 32 lanes.
    #[test]
    fn lane_pairs_carry_the_budget_with_one_store_per_back_edge() {
        let mut body = fixtures::V_MBCNT.to_vec();
        body.extend(fixtures::nested_branch());
        let native = compute(&body, 64, true);
        let (_, wave, on) = lowered(&native, true, Setting::On(1000));
        assert_ne!(wave, Some(64), "still paired");
        assert_eq!(on.budgets, 1);
        assert_eq!(on.budget_stores, 2, "one store per back edge and host thread");
        // (1,000 passes taken, then each loop's back edge refused once)
        assert!(on.run.ended && (1000..=1002).contains(&on.run.budget_passes), "{:?}", on.run);
    }

    /// The budget off: every fixture translates byte for byte as JLVI 0.5 did.
    #[test]
    fn budget_off_translates_as_jlvi_05() {
        for (name, native, paired, golden) in fixtures::all() {
            let (dxil, _, seen) = lowered(&native, paired, Setting::Off);
            assert_eq!(seen.budgets, 0, "{name}");
            assert_eq!(blake3::hash(&dxil).to_hex().as_str(), golden, "{name}");
        }
    }

    /// The budget on (its default): only compute programs that loop and have no group barrier
    /// a lane can reach after a counted back edge change; the others translate byte for byte as
    /// JLVI 0.5 did. A program the budget changes is one [`super::applies_to`] names (the
    /// cache's key depends on it).
    #[test]
    fn budget_on_changes_only_compute_loops_without_a_barrier_after_them() {
        for (name, native, paired, golden) in fixtures::all() {
            let (dxil, _, seen) = lowered(&native, paired, Setting::On(super::DEFAULT));
            let changed = blake3::hash(&dxil).to_hex().as_str() != golden;
            let expected = matches!(name, "one_loop" | "nested_jump" | "nested_branch" | "barrier_before" | "wave64_paired");
            assert_eq!(changed, expected, "{name}");
            assert_eq!(seen.budgets, usize::from(expected), "{name}");
            assert!(!changed || super::applies_to(&native), "{name}: changed but not keyed apart");
        }
    }

    /// The scope: a group barrier after the loops (a lane the budget stops would not meet it)
    /// keeps the program without the budget; one before them only does not.
    #[test]
    fn a_group_barrier_after_the_loops_keeps_the_program_without_budget() {
        let after = compute(&fixtures::barrier_after(), 64, false);
        let (_, _, seen) = lowered(&after, false, Setting::On(1000));
        assert_eq!(seen.budgets, 0);
        let before = compute(&fixtures::barrier_before(), 64, false);
        let (_, _, seen) = lowered(&before, false, Setting::On(1000));
        assert_eq!(seen.budgets, 1);
        assert!(seen.run.ended && seen.run.budget_passes <= 1002, "{:?}", seen.run);
    }

    /// The cache's question: a compute program that loops, not one without a loop nor a pixel
    /// program.
    #[test]
    fn only_compute_programs_that_loop_may_change() {
        assert!(!super::applies_to(&compute(&fixtures::plain(), 32, false)));
        assert!(super::applies_to(&compute(&fixtures::one_loop(), 32, false)));
        assert!(super::applies_to(&compute(&fixtures::nested_jump(), 32, false)));
        assert!(super::applies_to(&compute(&fixtures::barrier_after(), 64, false)));
        assert!(!super::applies_to(&fixtures::pixel(&fixtures::nested_branch()[1..])));
    }

    /// A lowering that spent from the budget and stopped is done again without it, once; one
    /// that did not spend is not; and each program's lowering starts afresh.
    #[test]
    fn a_lowering_that_spent_and_stopped_is_done_again_without_the_budget() {
        use crate::native::HwStage;
        let _outer = super::lowering();
        assert_eq!(super::for_program(HwStage::Cs), Some(super::DEFAULT));
        assert_eq!(super::for_program(HwStage::Ps), None);
        assert!(!super::spent(), "nothing spent: a failure stands");
        super::note_spent();
        assert!(super::spent());
        assert!(super::hold(), "held back once");
        assert!(!super::spent() && !super::hold(), "not twice");
        assert_eq!(super::for_program(HwStage::Cs), None, "the next attempt has no budget");
        {
            let _next = super::lowering();
            assert_eq!(super::for_program(HwStage::Cs), Some(super::DEFAULT), "the next program has it");
            assert!(!super::spent());
        }
        assert_eq!(super::for_program(HwStage::Cs), None, "restored after it");
    }

    #[test]
    fn the_budget_lines_are_cut_out_of_the_identity() {
        let source = "a();\r\nb(); // @loop-budget\r\n    // @loop-budget {\r\nfn c() {}\r\n    // @loop-budget }\r\nd();\r\n";
        assert_eq!(super::identity_source(source), "a();\r\nd();\r\n");
        assert_eq!(super::budget_source(source), "b(); // @loop-budget\r\n    // @loop-budget {\r\nfn c() {}\r\n    // @loop-budget }\r\n");
        assert_eq!(super::identity_source("x();\n"), "x();\n");
        // The translator's sources without them name nothing of the budget's in their code
        // (comments are no part of the identity: `larp-gpu`'s `hash_source_normalized`).
        for source in crate::sources() {
            let kept = super::identity_source(source);
            for line in kept.lines() {
                let code = line.split("//").next().unwrap_or_default();
                for word in ["loop_budget", "spend_budget", "budget_latches", "budget_reaches_barrier", "REACHES_BARRIER"] {
                    assert!(!code.contains(word), "{word} left in the translator's identity: {line}");
                }
            }
        }
    }
}
