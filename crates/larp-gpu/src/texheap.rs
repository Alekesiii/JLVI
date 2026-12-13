//! Host textures for the textures the title places, cut from heaps that
//! stay.
//!
//! A committed texture is an allocation of the graphics kernel's on
//! Microsoft's runtime, and the title places textures by the thousand a
//! second while it streams: a capture of a drive had 171,774 of them in
//! 150 s at 0.31 ms each on the title's render thread, 72% of the time of
//! its long frames. A texture placed in a heap that
//! is there already asks the kernel for nothing.
//!
//! The heaps and their pieces are D3D12 Memory Allocator's (`d3d12ma/`,
//! built by `build.rs`). The shim keeps separate pools by size and use,
//! and takes a piece back when the host destroys the texture placed in it
//! (the piece is the texture's private data).
//!
//! Whether a heap may be made for a texture is the budget's word
//! (`crate::cardmem::may_grow`): while the card's use with one more heap is
//! at or under the target, it may; from there a texture takes free space of
//! the heaps there are, which `crate::mips` holds free by dropping kept
//! textures. A texture that finds no room there has a heap made all the
//! same, counted: it is one the title shows. A texture larger than a heap
//! has a heap of its own, counted.
//!
//! A texture that takes 128 KiB or less at the default 64 KiB is placed
//! on 4 KiB instead where the host allows it and it then takes less
//! (`d3d12ma/shim.cpp` `on_4k`): the title streams tens of thousands of
//! textures smaller than 64 KiB, and at the default each takes that. They
//! have heaps of their own, so that their coming and going leaves the
//! larger textures' heaps whole spaces.
//! Counted with the budget's line (`crate::cardmem`).
//!
//! Where the runtime and the driver have D3D12 Tight Alignment, a texture
//! that is no target is placed with it when that takes less (`d3d12ma/shim.cpp`
//! `on_tight`): its piece is cut to the size and alignment the driver
//! answers, not to multiples of 64 KiB. On unless `LARP_TIGHT_ALIGNMENT=0`
//! ([`TIGHT_SWITCH`]); the log says at the start whether the device has it.
//! (Ported from MiniXS v2.1.2-rc.4, Androtim, from VictoryX-dev/Revive #67
//! and #86, Szabolcs05; GPL-3.0-or-later.)
//!
//! The layer lets a texture go only once the submissions that name
//! it have finished, so a piece is not taken again while the card may use
//! it. A piece holds what the texture before it held: the levels a
//! placement shows are uploaded before they are read
//! (`crate::texevents`).

use std::ffi::c_void;
use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::{D3D12_RESOURCE_DESC, D3D12_RESOURCE_STATES, ID3D12Resource};
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, IDXGIAdapter, IDXGIFactory4};
use windows::core::{HRESULT, Interface};

unsafe extern "C" {
    fn larp_d3d12ma_create(device: *mut c_void, adapter: *mut c_void, block: u64, flags: u32, heaps: *mut *mut c_void) -> HRESULT;
    fn larp_d3d12ma_texture(
        heaps: *mut c_void,
        device: *mut c_void,
        desc: *const D3D12_RESOURCE_DESC,
        state: i32,
        grow: i32,
        texture: *mut *mut c_void,
        bytes: *mut u64,
        how: *mut u32,
        saved: *mut u64,
    ) -> HRESULT;
    fn larp_d3d12ma_bytes(heaps: *mut c_void, all: *mut u64, taken: *mut u64);
    fn larp_d3d12ma_blocks(heaps: *mut c_void, count: *mut u64, bytes: *mut u64);
    // LarpCity PR #5691: heap compaction.
    fn larp_d3d12ma_where(heaps: *mut c_void, texture: *mut c_void, heap: *mut u64, taken: *mut u64, size: *mut u64);
    fn larp_d3d12ma_sparse(heaps: *mut c_void, most: u64, sparse: *mut u64, cap: u64, count: *mut u64, free: *mut u64);
    fn larp_d3d12ma_relocate(
        heaps: *mut c_void,
        device: *mut c_void,
        old: *mut c_void,
        state: i32,
        texture: *mut *mut c_void,
        bytes: *mut u64,
    ) -> HRESULT;
    fn larp_d3d12ma_tight(heaps: *mut c_void, device: *mut c_void, want: i32) -> i32;
    fn larp_d3d12ma_set_over_budget(over: i32);
    fn larp_d3d12ma_trim_empty(heaps: *mut c_void) -> u64;
    #[cfg(test)]
    fn larp_d3d12ma_info_key_equal(a: *const D3D12_RESOURCE_DESC, b: *const D3D12_RESOURCE_DESC) -> i32;
}

/// The switch that leaves tight alignment out (`LARP_TIGHT_ALIGNMENT=0`):
/// the device is then not asked, and textures are placed on 4 KiB or at the
/// default alignment, as before.
const TIGHT_SWITCH: &str = "LARP_TIGHT_ALIGNMENT";

/// Whether a value of [`TIGHT_SWITCH`] asks for tight alignment: on when
/// unset, off for `0`, `off`, `false` or `no` (any case, spaces around).
fn tight_wanted(value: Option<&str>) -> bool {
    !value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// `larp_d3d12ma_create`'s flags (`d3d12ma/shim.cpp`).
const INFO_CACHE: u32 = 1;
const NARROW_SEARCH: u32 = 2;
/// The compaction of vodka PR #971 (`LARP_TEXHEAP_TIGHT=1`): sparse heaps
/// found pool by pool, moves into the fullest heap but the one left.
const DENSER: u32 = 4;

/// Whether the device's answers for a description are kept, and a
/// texture's bytes taken from its placing.
fn info_cache() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    crate::perf_flags::env_bool(&ON, "LARP_TEXTURE_ALLOC_INFO_CACHE", "placed textures' allocation info asked once")
}

/// Whether the allocator's search of a heap looks only where a texture could fit.
fn narrow_search() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    crate::perf_flags::env_bool(&ON, "LARP_TEXHEAP_FAST_SEARCH", "placed textures' heap search narrowed")
}

fn allocator_flags() -> u32 {
    u32::from(info_cache()) * INFO_CACHE
        | u32::from(narrow_search()) * NARROW_SEARCH
        | u32::from(crate::perf_flags::texheap_tight()) * DENSER
}

// Larger blocks amortize driver heap creation, but each size pool can
// retain an empty block and compaction waits for three top blocks of slack.
// The choice lasts for the run. Allow for a 10-12 GiB launch budget falling
// below 10 GiB while streaming (#871), even with ample room at startup.
const BLOCK: u64 = 64 << 20;
const BLOCK_COMPACT: u64 = 32 << 20;
const BLOCK_STREAMING: u64 = 128 << 20;

/// The pools' block: `LARP_TEX_BLOCK_MB` if given (8 to 256), else by the
/// card's figures at the first texture, for the run:
/// - less than 4 GiB of room under the card's target: 32 MiB, whatever the
///   budget (vodka 0.7.0, #871);
/// - a budget under 10 GiB (`crate::cardmem::is_tight_budget`): with `tight`
///   (`LARP_TEXHEAP_TIGHT=1`, vodka PR #971, weedeater-png; what vodka 0.7.0
///   does there by default) 32 MiB, and so the compaction's slack (three
///   blocks) is 96 MiB; without it (JLVI's default) as before: 128 MiB from a
///   budget of 6 GiB, which an 8 GB card has at the start (128 MiB on this
///   layer's 8 GB runs), else 32 MiB;
/// - 10 to 12 GiB: 64 MiB, so that a budget that falls under 10 GiB while
///   streaming still leaves the compaction its slack (vodka 0.7.0, #871: the
///   128 MiB blocks of before left 375 MiB just under it); over 12 GiB: 128 MiB.
///
/// (JLVI, fusion 0.7.0: vodka 0.7.0's rule from 10 GiB and for want of room;
/// under 10 GiB `LARP_TEXHEAP_TIGHT` decides, off by default as in JLVI 0.5.x.)
fn select_block_size(override_mb: Option<&str>, figures: Option<crate::cardmem::Figures>, tight: bool) -> u64 {
    if let Some(raw) = override_mb
        && let Ok(mb) = raw.trim().parse::<u64>()
        && (8..=256).contains(&mb)
    {
        return mb << 20;
    }
    let roomy = |f: &crate::cardmem::Figures| f.target().saturating_sub(f.used) >= 4 << 30;
    match figures {
        Some(f) if !roomy(&f) => BLOCK_COMPACT,
        Some(f) if crate::cardmem::is_tight_budget(f.budget) => {
            if !tight && f.budget >= 6 << 30 { BLOCK_STREAMING } else { BLOCK_COMPACT }
        }
        Some(f) if f.budget > 12 << 30 => BLOCK_STREAMING,
        _ => BLOCK,
    }
}

/// The heap size of the pools now: the allocator's base block
/// (`Allocator::block`), or the default before the first texture.
/// (`crate::mips` `compact` sizes the stranded space by it.)
pub(crate) fn block() -> u64 {
    ALLOCATOR.get().and_then(|a| a.as_ref()).map_or(BLOCK, |a| a.block)
}

/// The allocator and its pools (the shim's `Heaps`), kept for the run.
struct Allocator {
    raw: *mut c_void,
    block: u64,
}
// SAFETY: D3D12 Memory Allocator's allocator is made for use from any
// thread (its own locks).
unsafe impl Send for Allocator {}
// SAFETY: as above.
unsafe impl Sync for Allocator {}

static ALLOCATOR: OnceLock<Option<Allocator>> = OnceLock::new();

fn allocator(host: &crate::host::Host) -> Option<&'static Allocator> {
    if let Some(a) = ALLOCATOR.get() {
        return a.as_ref();
    }
    // Query budget before entering `OnceLock::get_or_init` to avoid any re-entrancy
    // through `cardmem::look() -> texheap::bytes()`.
    let override_mb = std::env::var("LARP_TEX_BLOCK_MB").ok();
    let block = select_block_size(override_mb.as_deref(), crate::cardmem::figures(), crate::perf_flags::texheap_tight());
    let want_tight = tight_wanted(std::env::var(TIGHT_SWITCH).ok().as_deref());
    ALLOCATOR
        .get_or_init(|| {
            // SAFETY: plain queries and object creation; the allocator
            // holds the device and the adapter it is given.
            let made = unsafe {
                (|| -> windows::core::Result<(Allocator, bool)> {
                    let adapter: IDXGIAdapter = CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0))?
                        .EnumAdapterByLuid(host.device.GetAdapterLuid())?;
                    let mut allocator = std::ptr::null_mut();
                    larp_d3d12ma_create(host.device.as_raw(), adapter.as_raw(), block, allocator_flags(), &mut allocator).ok()?;
                    // Before the first texture: no texture is placed yet.
                    let tight = larp_d3d12ma_tight(allocator, host.device.as_raw(), want_tight.into()) != 0;
                    Ok((Allocator { raw: allocator, block }, tight))
                })()
            };
            match made {
                Ok((allocator, tight)) => {
                    let tight = match (want_tight, tight) {
                        (false, _) => format!("no tight alignment ({TIGHT_SWITCH}=0)"),
                        (true, false) => "no tight alignment (the runtime or the driver has none)".to_owned(),
                        (true, true) => format!("tight alignment where it takes less ({TIGHT_SWITCH}=0 leaves it out)"),
                    };
                    tracing::info!(
                        "placed textures: host textures cut from D3D12 Memory Allocator's size-segregated pools \
                         (top block {} MiB); {tight}",
                        block >> 20
                    );
                    Some(allocator)
                }
                Err(e) => {
                    tracing::error!(error = %e, "placed textures: no allocator for their host textures: none is made");
                    None
                }
            }
        })
        .as_ref()
}

/// A host texture of `desc` (the host's layout) in `state`, placed in a
/// piece of a heap of the allocator's (module comment: whether one may be
/// made for it). `None`, said once, if the allocator or the host refuses
/// it.
#[track_caller]
pub(crate) fn texture(
    host: &crate::host::Host,
    desc: *const D3D12_RESOURCE_DESC,
    state: D3D12_RESOURCE_STATES,
) -> Option<(ID3D12Resource, u64)> {
    let allocator = allocator(host)?;
    let mut texture = std::ptr::null_mut();
    let (mut bytes, mut how, mut saved) = (0u64, 0u32, 0u64);
    let grow = crate::cardmem::may_grow(allocator.block);
    // SAFETY: the allocator and the device are live; `desc` is a whole
    // description the caller holds; the out pointers are ours.
    let made = unsafe {
        larp_d3d12ma_texture(
            allocator.raw,
            host.device.as_raw(),
            desc,
            state.0,
            grow.into(),
            &mut texture,
            &mut bytes,
            &mut how,
            &mut saved,
        )
    };
    if made.is_err() || texture.is_null() {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| {
            tracing::error!(
                error = %windows::core::Error::from(made),
                bytes,
                "placed textures: a host texture could not be placed in a heap: none is made (said once)"
            );
        });
        return None;
    }
    match how & 3 {
        1 => crate::cardmem::add(crate::cardmem::PAST_TARGET, 1),
        2 => crate::cardmem::add(crate::cardmem::OWN_HEAP, 1),
        _ => {}
    }
    crate::cardmem::add(crate::cardmem::PLACED, 1);
    if how & 4 != 0 {
        crate::cardmem::add(crate::cardmem::PLACED_SMALL, 1);
        crate::cardmem::add(crate::cardmem::PLACED_SMALL_SAVED, saved);
    }
    if how & 8 != 0 {
        crate::cardmem::add(crate::cardmem::PLACED_TIGHT, 1);
    }
    crate::made::at("texture placed in a heap", bytes);
    // SAFETY: a reference the call gave us.
    Some((unsafe { ID3D12Resource::from_raw(texture) }, bytes))
}

/// The bytes of the heaps on the card and, of them, those in pieces taken
/// (the allocator's own counts); `None` before the first texture. A piece
/// given back is free space of its heap, for the next texture: the heap
/// itself goes back to the system only when it is empty, so letting
/// textures go lowers the second figure and, as a rule, not the card's
/// memory in use.
pub(crate) fn bytes() -> Option<[u64; 2]> {
    let allocator = ALLOCATOR.get()?.as_ref()?;
    let (mut heaps, mut taken) = (0u64, 0u64);
    // SAFETY: the allocator is live for the run; the out pointers are ours.
    unsafe { larp_d3d12ma_bytes(allocator.raw, &mut heaps, &mut taken) };
    Some([heaps, taken])
}

/// The heap `texture` was placed in, as a number (never 0); `None` for a
/// texture with a heap of its own, or one not placed here.
/// (LarpCity PR #5691: heap compaction.)
pub(crate) fn heap_of(texture: &ID3D12Resource) -> Option<u64> {
    let allocator = ALLOCATOR.get()?.as_ref()?;
    let (mut heap, mut taken, mut size) = (0u64, 0u64, 0u64);
    // SAFETY: the allocator is live for the run, the texture is the caller's
    // live reference; the out pointers are ours.
    unsafe { larp_d3d12ma_where(allocator.raw, texture.as_raw(), &mut heap, &mut taken, &mut size) };
    (heap != 0).then_some(heap)
}

/// The heaps of the pools for textures that are no targets that hold at
/// most `most_milli` thousandths of their size, those that hold least first
/// (at most `cap`), and the free bytes of the other heaps of those pools.
/// (LarpCity PR #5691: heap compaction.)
pub(crate) fn sparse(most_milli: u64, cap: usize) -> Option<(Vec<u64>, u64)> {
    let allocator = ALLOCATOR.get()?.as_ref()?;
    let mut heaps = vec![0u64; cap];
    let (mut count, mut free) = (0u64, 0u64);
    // SAFETY: the allocator is live for the run; `heaps` has room for `cap`
    // numbers; the out pointers are ours.
    unsafe { larp_d3d12ma_sparse(allocator.raw, most_milli, heaps.as_mut_ptr(), cap as u64, &mut count, &mut free) };
    heaps.truncate(count as usize);
    Some((heaps, free))
}

/// A texture like `old` (its description, in the copy-destination state),
/// placed in the free space of a heap that holds more than `old`'s heap: no
/// heap is made for it. `None` where there is no such room, or `old` was not
/// placed in a pool's heap. `old` is left as it is: the caller copies it into
/// the new texture and lets it go, and its heap empties with the last.
/// (LarpCity PR #5691: heap compaction.)
pub(crate) fn relocate(host: &crate::host::Host, old: &ID3D12Resource) -> Option<(ID3D12Resource, u64)> {
    use windows::Win32::Graphics::Direct3D12::D3D12_RESOURCE_STATE_COPY_DEST;
    let allocator = ALLOCATOR.get()?.as_ref()?;
    let mut texture = std::ptr::null_mut();
    let mut bytes = 0u64;
    // SAFETY: the allocator, the device and `old` are live; the out pointers
    // are ours.
    let made = unsafe {
        larp_d3d12ma_relocate(
            allocator.raw,
            host.device.as_raw(),
            old.as_raw(),
            D3D12_RESOURCE_STATE_COPY_DEST.0,
            &mut texture,
            &mut bytes,
        )
    };
    if made.is_err() || texture.is_null() {
        return None;
    }
    crate::made::at("texture moved to a fuller heap", bytes);
    // SAFETY: a reference the call gave us.
    Some((unsafe { ID3D12Resource::from_raw(texture) }, bytes))
}

/// Whether the pools' heaps hold enough free space for their textures to be
/// moved together ([`sparse`], `crate::mips` `compact`): `heaps` bytes of
/// heaps, `taken` of them in pieces. Past [`COMPACT_SLACK_BLOCKS`] heaps'
/// worth and a quarter of the heaps, the free space is stranded in heaps
/// that hold a few textures each. With the card past its target
/// (`card_over`), the quarter is not waited for: the streaming pressure
/// thins textures then.
/// (LarpCity PR #5691: heap compaction.)
pub(crate) fn compaction_wanted(heaps: u64, taken: u64, block: u64, card_over: bool) -> bool {
    let free = heaps.saturating_sub(taken);
    block != 0 && free >= block * COMPACT_SLACK_BLOCKS && (card_over || free * 4 >= heaps)
}

/// [`compaction_wanted`]'s free space, in heaps. (LarpCity PR #5691.)
const COMPACT_SLACK_BLOCKS: u64 = 3;

/// Updates D3D12MA's over-budget flag from `cardmem` (`used >= target`),
/// so emptied texture pool blocks are released immediately rather than
/// retaining one empty block per pool when VRAM is at or above target.
/// (vodka PR #971, weedeater-png; only with `LARP_TEXHEAP_TIGHT=1`, else the
/// flag stays down and D3D12MA asks DXGI's budget alone, as before.)
pub(crate) fn set_over_budget(over: bool) {
    let over = over && crate::perf_flags::texheap_tight();
    // SAFETY: atomic store in D3D12MemAlloc.cpp; safe before allocator init.
    unsafe { larp_d3d12ma_set_over_budget(i32::from(over)) };
}

/// Releases any completely empty texture pool blocks when VRAM is at or above
/// `cardmem`'s target. Returns the bytes freed. (vodka PR #971; only with
/// `LARP_TEXHEAP_TIGHT=1`.)
pub(crate) fn trim_empty_if_over_target() -> u64 {
    if !crate::perf_flags::texheap_tight() {
        return 0;
    }
    let over = crate::cardmem::figures().is_some_and(|f| f.used >= f.target());
    set_over_budget(over);
    if !over {
        return 0;
    }
    let Some(allocator) = ALLOCATOR.get().and_then(|a| a.as_ref()) else {
        return 0;
    };
    // SAFETY: the allocator is live for the run.
    unsafe { larp_d3d12ma_trim_empty(allocator.raw) }
}

/// The pools' heaps, their count and bytes, and the bytes of all the
/// allocator's heaps (the rest are heaps of one texture); `None` before
/// the first texture. A pass over the heaps: for a line, not a frame.
pub(crate) fn blocks() -> Option<[u64; 3]> {
    block_usage().map(|[count, pooled, all, _]| [count, pooled, all])
}

/// Same pass, including allocated bytes for compaction.
pub(crate) fn block_usage() -> Option<[u64; 4]> {
    let allocator = ALLOCATOR.get()?.as_ref()?;
    let (mut count, mut pooled, mut all, mut taken) = (0u64, 0u64, 0u64, 0u64);
    // SAFETY: the allocator is live for the run; the out pointers are ours.
    unsafe {
        larp_d3d12ma_blocks(allocator.raw, &mut count, &mut pooled);
        larp_d3d12ma_bytes(allocator.raw, &mut all, &mut taken);
    }
    Some([count, pooled, all, taken])
}

/// (JLVI, port of MiniXS v2.1.2-rc.4's tight alignment.)
#[cfg(test)]
mod tight_tests {
    use super::tight_wanted;
    use windows::Win32::Graphics::Direct3D12::{
        D3D12_RESOURCE_DESC, D3D12_RESOURCE_DIMENSION, D3D12_RESOURCE_DIMENSION_BUFFER,
        D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_DIMENSION_TEXTURE3D, D3D12_RESOURCE_FLAG_ALLOW_CROSS_ADAPTER,
        D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_FLAGS,
        D3D12_TEXTURE_LAYOUT, D3D12_TEXTURE_LAYOUT_64KB_STANDARD_SWIZZLE, D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE,
        D3D12_TEXTURE_LAYOUT_ROW_MAJOR, D3D12_TEXTURE_LAYOUT_UNKNOWN,
    };
    use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_BC7_UNORM, DXGI_SAMPLE_DESC};

    unsafe extern "C" {
        fn larp_d3d12ma_tight_eligible(asked: *const D3D12_RESOURCE_DESC) -> i32;
        fn larp_d3d12ma_small_piece(alignment: u64, size: u64) -> i32;
        fn larp_d3d12ma_relocated_desc(old: *const D3D12_RESOURCE_DESC, tight: i32, out: *mut D3D12_RESOURCE_DESC);
    }

    fn texture(dimension: D3D12_RESOURCE_DIMENSION, flags: D3D12_RESOURCE_FLAGS) -> D3D12_RESOURCE_DESC {
        D3D12_RESOURCE_DESC {
            Dimension: dimension,
            Alignment: 0,
            Width: 512,
            Height: 512,
            DepthOrArraySize: 1,
            MipLevels: 10,
            Format: DXGI_FORMAT_BC7_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: flags,
        }
    }

    fn eligible(desc: &D3D12_RESOURCE_DESC) -> bool {
        // SAFETY: a whole description of ours; the shim only reads it.
        unsafe { larp_d3d12ma_tight_eligible(desc) != 0 }
    }

    #[test]
    fn tight_alignment_is_on_unless_an_off_word() {
        assert!(tight_wanted(None));
        for on in ["1", "on", "yes", "", "anything"] {
            assert!(tight_wanted(Some(on)), "{on:?}");
        }
        for off in ["0", "off", "false", "no", " 0 ", "OFF", "No"] {
            assert!(!tight_wanted(Some(off)), "{off:?}");
        }
    }

    /// Asked for a texture of one sample, of the driver's layout, at the
    /// default alignment, that is no target nor shared across adapters.
    #[test]
    fn tight_alignment_is_asked_only_for_plain_textures() {
        let plain = texture(D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_NONE);
        assert!(eligible(&plain));
        assert!(eligible(&texture(D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS)));
        assert!(eligible(&texture(D3D12_RESOURCE_DIMENSION_TEXTURE3D, D3D12_RESOURCE_FLAG_NONE)));
        for flags in [
            D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
            D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
            D3D12_RESOURCE_FLAG_ALLOW_CROSS_ADAPTER,
        ] {
            assert!(!eligible(&texture(D3D12_RESOURCE_DIMENSION_TEXTURE2D, flags)), "{flags:?}");
        }
        assert!(!eligible(&texture(D3D12_RESOURCE_DIMENSION_BUFFER, D3D12_RESOURCE_FLAG_NONE)));
        let samples = D3D12_RESOURCE_DESC { SampleDesc: DXGI_SAMPLE_DESC { Count: 4, Quality: 0 }, ..plain };
        assert!(!eligible(&samples));
        let aligned = D3D12_RESOURCE_DESC { Alignment: 4096, ..plain };
        assert!(!eligible(&aligned));
        let layouts: [D3D12_TEXTURE_LAYOUT; 3] = [
            D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE,
            D3D12_TEXTURE_LAYOUT_64KB_STANDARD_SWIZZLE,
        ];
        for layout in layouts {
            assert!(!eligible(&D3D12_RESOURCE_DESC { Layout: layout, ..plain }), "{layout:?}");
        }
    }

    /// A texture vodka 0.6.0's compaction moves to a fuller heap
    /// (`larp_d3d12ma_relocate`) is made again with the tight alignment it
    /// was placed with, at the default alignment the flag asks for, so the
    /// move takes the same size in the same pool; one placed otherwise
    /// keeps its description as it was (on 4 KiB, or at the default).
    #[test]
    fn a_moved_texture_keeps_its_tight_alignment() {
        const TIGHT: D3D12_RESOURCE_FLAGS = D3D12_RESOURCE_FLAGS(0x400);
        let moved = |old: &D3D12_RESOURCE_DESC, tight: bool| {
            let mut out = D3D12_RESOURCE_DESC::default();
            // SAFETY: whole descriptions of ours; the shim reads one and writes the other.
            unsafe { larp_d3d12ma_relocated_desc(old, tight.into(), &mut out) };
            out
        };
        let plain = texture(D3D12_RESOURCE_DIMENSION_TEXTURE2D, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS);
        // As `GetDesc` may give it: the flag, the alignment it was placed at.
        let got = D3D12_RESOURCE_DESC { Flags: plain.Flags | TIGHT, Alignment: 4096, ..plain };
        for old in [plain, got] {
            let new = moved(&old, true);
            assert_eq!(new.Flags, plain.Flags | TIGHT);
            assert_eq!(new.Alignment, 0);
            assert_eq!((new.Width, new.Height, new.MipLevels, new.Format), (old.Width, old.Height, old.MipLevels, old.Format));
        }
        let on_4k = D3D12_RESOURCE_DESC { Alignment: 4096, ..plain };
        assert_eq!(moved(&on_4k, false), on_4k);
        assert_eq!(moved(&plain, false), plain);
    }

    /// A piece aligned under 64 KiB and of 128 KiB at most goes to the
    /// small textures' pool (as the pieces on 4 KiB did); a larger one, or
    /// one at 64 KiB, to the pool its size names.
    #[test]
    fn small_pieces_go_to_the_small_pool() {
        // SAFETY: plain values.
        let small = |alignment: u64, size: u64| unsafe { larp_d3d12ma_small_piece(alignment, size) != 0 };
        assert!(small(4096, 64 << 10));
        assert!(small(4096, 128 << 10));
        assert!(small(256, 100 << 10));
        assert!(small(512, 1024));
        assert!(!small(4096, (128 << 10) + 4096));
        assert!(!small(256, 200 << 10));
        assert!(!small(65536, 64 << 10));
        assert!(!small(4 << 20, 4 << 20));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cache's key holds every field of a description: two that differ
    /// in any one are two keys.
    #[cfg(windows)]
    #[test]
    fn every_field_of_a_description_is_in_its_key() {
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_BC7_UNORM, DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
        let base = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
            Alignment: 0,
            Width: 512,
            Height: 256,
            DepthOrArraySize: 1,
            MipLevels: 10,
            Format: DXGI_FORMAT_BC7_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_UNKNOWN,
            Flags: D3D12_RESOURCE_FLAG_NONE,
        };
        let equal = |a: &D3D12_RESOURCE_DESC, b: &D3D12_RESOURCE_DESC| {
            // SAFETY: two whole descriptions.
            unsafe { larp_d3d12ma_info_key_equal(a, b) == 1 }
        };
        assert!(equal(&base, &base.clone()));
        let changes: [fn(&mut D3D12_RESOURCE_DESC); 11] = [
            |d| d.Dimension = D3D12_RESOURCE_DIMENSION_TEXTURE3D,
            |d| d.Alignment = 4096,
            |d| d.Width = 1024,
            |d| d.Height = 512,
            |d| d.DepthOrArraySize = 6,
            |d| d.MipLevels = 9,
            |d| d.Format = DXGI_FORMAT_R8G8B8A8_UNORM,
            |d| d.SampleDesc.Count = 4,
            |d| d.SampleDesc.Quality = 1,
            |d| d.Layout = D3D12_TEXTURE_LAYOUT_64KB_UNDEFINED_SWIZZLE,
            |d| d.Flags = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
        ];
        for (i, change) in changes.iter().enumerate() {
            let mut other = base;
            change(&mut other);
            assert!(!equal(&base, &other), "field {i}");
        }
    }

    // LarpCity PR #5691: heap compaction.
    #[test]
    fn compaction_waits_for_stranded_space() {
        const B: u64 = 32 << 20;
        // Full heaps, or one heap's worth free: nothing to gain.
        assert!(!super::compaction_wanted(20 * B, 20 * B, B, false));
        assert!(!super::compaction_wanted(20 * B, 19 * B, B, false));
        // A drive on a 6 GB card: 37 heaps holding 16 heaps' worth.
        assert!(super::compaction_wanted(37 * B, 16 * B, B, false));
        // Three heaps free of forty: under a quarter.
        assert!(!super::compaction_wanted(40 * B, 37 * B, B, false));
        // No heaps, or an allocator not made.
        assert!(!super::compaction_wanted(0, 0, B, false));
        assert!(!super::compaction_wanted(10 * B, 0, 0, false));
    }

    // LarpCity PR #5691: heap compaction.
    #[test]
    fn past_the_cards_target_the_slack_alone_decides() {
        const B: u64 = 32 << 20;
        // 31 heaps with 182 MB free: under a quarter, taken only when the card is over.
        let (heaps, taken) = (31 * B, 31 * B - (182 << 20));
        assert!(!super::compaction_wanted(heaps, taken, B, false));
        assert!(super::compaction_wanted(heaps, taken, B, true));
        // The allocator's own slack is never moved for.
        assert!(!super::compaction_wanted(40 * B, 38 * B, B, true));
        assert!(!super::compaction_wanted(10 * B, 0, 0, true));
    }

    unsafe extern "C" {
        fn larp_d3d12ma_fail_growths(count: i32);
    }

    static SHIM_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// The shim's counts of its heaps grow a map and a list, which throw where
    /// memory is short: the shim answers a failure and gives the allocator's
    /// piece back, and nothing is thrown across to Rust (which would end the
    /// process). On WARP, which every Windows has.
    /// (LarpCity PR #5691.)
    #[test]
    fn a_failed_growth_of_the_shims_counts_is_an_answer_and_gives_the_piece_back() {
        let _guard = SHIM_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use windows::Win32::Foundation::E_OUTOFMEMORY;
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
        use windows::Win32::Graphics::Dxgi::CreateDXGIFactory1;
        // SAFETY: plain DXGI and D3D12 calls; the shim's on a device and
        // allocator made here, with pointers to live locals.
        unsafe {
            let Ok(adapter) = CreateDXGIFactory1::<IDXGIFactory4>().and_then(|f| f.EnumWarpAdapter::<IDXGIAdapter>()) else {
                eprintln!("no WARP adapter: skipped");
                return;
            };
            let mut device: Option<ID3D12Device> = None;
            if D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device).is_err() {
                eprintln!("no WARP device: skipped");
                return;
            }
            let device = device.expect("device");
            let mut heaps = std::ptr::null_mut();
            larp_d3d12ma_create(device.as_raw(), adapter.as_raw(), BLOCK_COMPACT, allocator_flags(), &mut heaps).ok().expect("allocator");
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: 64,
                Height: 64,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            let place = |texture: &mut *mut c_void| {
                let (mut bytes, mut how, mut saved) = (0, 0, 0);
                larp_d3d12ma_texture(heaps, device.as_raw(), &desc, D3D12_RESOURCE_STATE_COMMON.0, 1, texture, &mut bytes, &mut how, &mut saved)
            };
            let taken = || {
                let (mut all, mut taken) = (0, 0);
                larp_d3d12ma_bytes(heaps, &mut all, &mut taken);
                taken
            };

            // Both tries (on 4 KiB, then at the default alignment) fail to count their piece.
            larp_d3d12ma_fail_growths(2);
            let mut texture = std::ptr::null_mut();
            assert_eq!(place(&mut texture), E_OUTOFMEMORY);
            assert!(texture.is_null());
            assert_eq!(taken(), 0, "the allocator's piece is given back");

            // And the shim works on: no lock is left taken, nothing is counted twice.
            larp_d3d12ma_fail_growths(0);
            place(&mut texture).ok().expect("placed once memory is there");
            let texture = ID3D12Resource::from_raw(texture);
            assert!(taken() > 0);

            // The sparse heaps' list cannot grow: none is found, nothing is free.
            // (`LARP_TEXHEAP_TIGHT` off: the look of before vodka PR #971.)
            let (mut sparse, mut count, mut free) = ([0u64; 4], 7, 7);
            larp_d3d12ma_fail_growths(1);
            larp_d3d12ma_sparse(heaps, 1000, sparse.as_mut_ptr(), 4, &mut count, &mut free);
            assert_eq!((count, free), (0, 0));
            larp_d3d12ma_sparse(heaps, 1000, sparse.as_mut_ptr(), 4, &mut count, &mut free);
            assert_eq!(count, 1, "the heap the texture is in, once the list can grow");

            drop(texture);
            assert_eq!(taken(), 0);
        }
    }

    #[test]
    fn relocate_consolidates_sparse_heaps_excludes_old_heap_and_trim_frees_empty_blocks() {
        let _guard = SHIM_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_11_0;
        use windows::Win32::Graphics::Direct3D12::*;
        use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_R8G8B8A8_UNORM, DXGI_SAMPLE_DESC};
        use windows::Win32::Graphics::Dxgi::CreateDXGIFactory1;
        // SAFETY: plain DXGI/D3D12 WARP device and shim calls with valid local pointers.
        unsafe {
            let Ok(adapter) = CreateDXGIFactory1::<IDXGIFactory4>().and_then(|f| f.EnumWarpAdapter::<IDXGIAdapter>()) else {
                eprintln!("no WARP adapter: skipped");
                return;
            };
            let mut device: Option<ID3D12Device> = None;
            if D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_11_0, &mut device).is_err() {
                eprintln!("no WARP device: skipped");
                return;
            }
            let device = device.expect("device");
            let mut heaps = std::ptr::null_mut();
            // (JLVI: the compaction of the PR is `LARP_TEXHEAP_TIGHT`'s, `DENSER`.)
            larp_d3d12ma_create(device.as_raw(), adapter.as_raw(), BLOCK_COMPACT, allocator_flags() | DENSER, &mut heaps)
                .ok()
                .expect("allocator");

            // 512x512 RGBA8 = 1 MiB -> lands in pool 0 (16 MiB blocks under BLOCK_COMPACT).
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: 512,
                Height: 512,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            };
            let place = || -> ID3D12Resource {
                let (mut tex, mut bytes, mut how, mut saved) = (std::ptr::null_mut(), 0, 0, 0);
                larp_d3d12ma_texture(
                    heaps,
                    device.as_raw(),
                    &desc,
                    D3D12_RESOURCE_STATE_COMMON.0,
                    1,
                    &mut tex,
                    &mut bytes,
                    &mut how,
                    &mut saved,
                )
                .ok()
                .expect("placed texture");
                ID3D12Resource::from_raw(tex)
            };
            let heap_of_raw = |tex: &ID3D12Resource| -> u64 {
                let (mut h, mut t, mut s) = (0, 0, 0);
                larp_d3d12ma_where(heaps, tex.as_raw(), &mut h, &mut t, &mut s);
                h
            };
            let block_count = || -> u64 {
                let (mut count, mut bytes) = (0, 0);
                larp_d3d12ma_blocks(heaps, &mut count, &mut bytes);
                count
            };

            // A single-heap pool has no peer heap to consolidate into (the PR's change to the
            // test above, which JLVI keeps for the look without the switch).
            {
                let lone = place();
                let (mut sparse, mut count, mut free) = ([0u64; 4], 7, 7);
                larp_d3d12ma_sparse(heaps, 1000, sparse.as_mut_ptr(), 4, &mut count, &mut free);
                assert_eq!((count, free), (0, 0));
                drop(lone);
                larp_d3d12ma_trim_empty(heaps);
                assert_eq!(block_count(), 0);
            }

            // Allocate until we have 2 blocks in pool 0, with the last texture alone in block B.
            larp_d3d12ma_set_over_budget(0);
            let mut textures = Vec::new();
            let first_heap = {
                let t = place();
                let h = heap_of_raw(&t);
                assert_ne!(h, 0);
                textures.push(t);
                h
            };
            let mut second_tex = None;
            for _ in 0..32 {
                let t = place();
                if heap_of_raw(&t) != first_heap {
                    second_tex = Some(t);
                    break;
                }
                textures.push(t);
            }
            let second_tex = second_tex.expect("spilled to second pool block");
            let second_heap = heap_of_raw(&second_tex);
            assert_ne!(second_heap, first_heap);
            assert_eq!(block_count(), 2);

            // Drop most textures from block A so BOTH block A (~25-37% full) and block B (~6% full)
            // are under 50% occupancy (`SPARSE_MILLI = 500`).
            let keep = (textures.len() / 3).max(2);
            textures.truncate(keep);

            // Sparse-into-sparse consolidation must still report block B as evacuable with free > 0.
            let (mut sparse, mut count, mut free) = ([0u64; 8], 0, 0);
            larp_d3d12ma_sparse(heaps, 500, sparse.as_mut_ptr(), 8, &mut count, &mut free);
            assert_eq!(count, 1, "only the sparser block B should be scheduled for evacuation");
            assert_eq!(sparse[0], second_heap);
            assert!(free > 0, "block A's free space must be counted as consolidation room");

            // Relocating from block B must exclude block B and land in the denser block A.
            let (mut moved_raw, mut moved_bytes) = (std::ptr::null_mut(), 0);
            larp_d3d12ma_relocate(
                heaps,
                device.as_raw(),
                second_tex.as_raw(),
                D3D12_RESOURCE_STATE_COPY_DEST.0,
                &mut moved_raw,
                &mut moved_bytes,
            )
            .ok()
            .expect("relocate into denser heap A");
            let moved = ID3D12Resource::from_raw(moved_raw);
            assert_eq!(heap_of_raw(&moved), first_heap);
            assert!(moved_bytes > 0);

            // Dropping the original texture empties block B; trim_empty releases it immediately.
            drop(second_tex);
            let trimmed = larp_d3d12ma_trim_empty(heaps);
            assert!(trimmed >= 16 << 20 || block_count() == 1);
            assert_eq!(block_count(), 1, "emptied block B must be freed by trim_empty");

            // With over-budget set, dropping the remaining textures frees block A immediately on Free.
            larp_d3d12ma_set_over_budget(1);
            drop(moved);
            drop(textures);
            assert_eq!(block_count(), 0, "over-budget Free must not retain an empty block");
            larp_d3d12ma_set_over_budget(0);
        }
    }

    /// `LARP_TEXHEAP_TIGHT` off: as before vodka PR #971 (an 8 GB card with
    /// its room at the start takes 128 MiB blocks, as JLVI's logs show).
    #[test]
    fn streaming_blocks_require_budget_and_headroom() {
        let card = |budget, used| Some(crate::cardmem::Figures { budget, used, system: 8 << 30 });
        let small = card(5 << 30, 0);
        let roomy = card(7 << 30, 1 << 30);
        assert_eq!(select_block_size(None, None, false), BLOCK);
        assert_eq!(select_block_size(None, small, false), BLOCK_COMPACT);
        assert_eq!(select_block_size(None, roomy, false), BLOCK_STREAMING);
        assert_eq!(select_block_size(None, card(7 << 30, 3 << 30), false), BLOCK_COMPACT);
        assert_eq!(select_block_size(None, card(6 << 30, 8 << 30), false), BLOCK_COMPACT);
        assert_eq!(select_block_size(Some(" 8 "), roomy, false), 8 << 20);
        assert_eq!(select_block_size(Some("256"), small, false), 256 << 20);
        assert_eq!(select_block_size(Some("7"), small, false), BLOCK_COMPACT);
        assert_eq!(select_block_size(Some("257"), roomy, false), BLOCK_STREAMING);
    }

    /// `LARP_TEXHEAP_TIGHT=1` (vodka PR #971's test).
    #[test]
    fn an_8_gb_card_takes_compact_blocks_with_the_tight_switch() {
        let card = |budget, used| Some(crate::cardmem::Figures { budget, used, system: budget });
        let small = card(5 << 30, 0);
        let eight_gb = card(7_500 << 20, 1 << 30);
        let roomy_12gb = card(11 << 30, 1 << 30);
        assert_eq!(select_block_size(None, None, true), BLOCK);
        assert_eq!(select_block_size(None, small, true), BLOCK_COMPACT);
        // 8 GB GPUs (< 10 GiB budget) must use 32 MiB compact blocks even at low startup usage.
        assert_eq!(select_block_size(None, eight_gb, true), BLOCK_COMPACT);
        assert_eq!(select_block_size(None, eight_gb, false), BLOCK_STREAMING);
        // (Fusion 0.7.0) 10 to 12 GiB with room: 64 MiB, the switch or not (vodka 0.7.0, #871);
        // 128 MiB here before.
        assert_eq!(select_block_size(None, roomy_12gb, true), BLOCK);
        assert_eq!(select_block_size(None, card(11 << 30, 8 << 30), true), BLOCK_COMPACT);
        assert_eq!(select_block_size(None, card(10 << 30, 12 << 30), true), BLOCK_COMPACT);
        assert_eq!(select_block_size(Some(" 8 "), roomy_12gb, true), 8 << 20);
        assert_eq!(select_block_size(Some("256"), small, true), 256 << 20);
        assert_eq!(select_block_size(Some("7"), small, true), BLOCK_COMPACT);
        assert_eq!(select_block_size(Some("257"), roomy_12gb, true), BLOCK);
    }

    /// vodka 0.7.0's test (#871). From 10 GiB, or short of room, the rule is
    /// the same with `LARP_TEXHEAP_TIGHT` or without; under 10 GiB vodka 0.7.0's
    /// 32 MiB is the switch's (`tight`), and JLVI's default keeps 128 MiB from a
    /// budget of 6 GiB with room (fusion 0.7.0).
    #[test]
    fn vodka_070_blocks_by_budget_and_headroom() {
        const GIB: u64 = 1 << 30;
        let card = |budget, used| Some(crate::cardmem::Figures { budget, used, system: 16 * GIB });
        for tight in [true, false] {
            assert_eq!(select_block_size(None, None, tight), BLOCK);
            assert_eq!(select_block_size(None, card(10 * GIB, 0), tight), BLOCK);
            assert_eq!(select_block_size(None, card(12 * GIB, 0), tight), BLOCK);
            assert_eq!(select_block_size(None, card(12 * GIB + 1, 0), tight), BLOCK_STREAMING);
            for (budget, expected) in [(11 * GIB, BLOCK), (16 * GIB, BLOCK_STREAMING)] {
                let used = card(budget, 0).unwrap().target() - 4 * GIB;
                assert_eq!(select_block_size(None, card(budget, used), tight), expected);
                assert_eq!(select_block_size(None, card(budget, used + 1), tight), BLOCK_COMPACT);
                assert_eq!(select_block_size(None, card(budget, budget + 1), tight), BLOCK_COMPACT);
            }
        }
        // vodka 0.7.0's figures under 10 GiB, with the switch.
        assert_eq!(select_block_size(None, card(7 * GIB, GIB), true), BLOCK_COMPACT);
        assert_eq!(select_block_size(None, card(10 * GIB - 1, 0), true), BLOCK_COMPACT);
        // JLVI's default there.
        assert_eq!(select_block_size(None, card(7 * GIB, GIB), false), BLOCK_STREAMING);
        assert_eq!(select_block_size(None, card(10 * GIB - 1, 0), false), BLOCK_STREAMING);
    }

    #[test]
    fn launch_block_allows_compaction_after_a_budget_drop() {
        // #871: the budget fell to 9864 MiB with 10195 MiB in use. The
        // original 128 MiB blocks left 375 MiB just below the slack gate.
        let launch = crate::cardmem::Figures {
            budget: 11175 << 20,
            system: 11175 << 20,
            used: 1295 << 20,
        };
        for tight in [false, true] {
            let block = select_block_size(None, Some(launch), tight);
            assert_eq!(block, BLOCK);
            assert!(compaction_wanted(1408 << 20, 1033 << 20, block, true));
        }
        assert!(!compaction_wanted(1408 << 20, 1033 << 20, BLOCK_STREAMING, true));
    }

    #[test]
    fn explicit_block_size_takes_precedence_over_budget() {
        let small = Some(crate::cardmem::Figures { budget: 5 << 30, used: 0, system: 16 << 30 });
        let roomy = Some(crate::cardmem::Figures { budget: 16 << 30, used: 0, system: 16 << 30 });
        for tight in [false, true] {
            assert_eq!(select_block_size(Some(" 8 "), roomy, tight), 8 << 20);
            assert_eq!(select_block_size(Some("256"), small, tight), 256 << 20);
            assert_eq!(select_block_size(Some("128"), None, tight), BLOCK_STREAMING);
            assert_eq!(select_block_size(Some("auto"), None, tight), BLOCK);
            assert_eq!(select_block_size(Some("7"), small, tight), BLOCK_COMPACT);
            assert_eq!(select_block_size(Some("257"), roomy, tight), BLOCK_STREAMING);
        }
    }
}
