//! WDDM video-memory residency priorities by tier
//! (`ID3D12Device1::SetResidencyPriority`), behind `LARP_RESIDENCY_PRIORITY`
//! (ON by default since JLVI 0.6.2, off with `0`, `off`, `false` or `no`:
//! `crate::perf_flags::residency_priority`).
//!
//! Ported from MiniXS v2.2.0-rc.6 (Androtim, `5cdc5e848b`, `residency.rs`), itself
//! from upstream `larpcity/larp` PR #1450 (GPL-3.0-or-later). JLVI's own
//! `crate::residency` is the paging of committed read-only textures (iPixzl/larp);
//! this module only tags priorities, hence its other name. The shared alias pool's
//! heaps already get `HIGH` in JLVI (`crate::poolheap`, larpcity #4650,
//! `LARP_RESIDENCY_ALIAS_POOL`, on by default), independently of this switch.
//!
//! By default every D3D12 heap and committed resource has
//! `D3D12_RESIDENCY_PRIORITY_NORMAL`. On a card of 6 to 12 GiB under memory
//! pressure, WDDM's video memory manager treats the render targets, depth
//! buffers, frame-generation surfaces and the card's buffer heaps as it does
//! cold streamed textures or system-memory staging buffers, and may page hot
//! frame resources out over PCIe. With the switch on, the tiers are, within
//! D3D12's guaranteed range (`LOW`..=`HIGH`; `MAXIMUM` is avoided):
//!
//! - [`Priority::Critical`] (`D3D12_RESIDENCY_PRIORITY_HIGH`): committed render
//!   targets and depth textures, depth twins, frame-generation and sharpening
//!   surfaces, the card's heaps of placed buffers (`crate::heaps`
//!   `Kind::Card` and `Kind::CardTilesFixed`: ray tracing's structures and
//!   positions).
//! - [`Priority::Elevated`] (`0x9000_0000`, between `NORMAL` and `HIGH`):
//!   committed unordered-access textures, unordered-access buffers of the
//!   card, card memory the CPU maps (`GPU_UPLOAD`).
//! - untouched (`NORMAL`): read-only streamed textures and the streamed
//!   geometry's chunk heaps (`Kind::CardTiles`), so that WDDM trims them
//!   before the hot targets.
//! - [`Priority::Low`] (`D3D12_RESIDENCY_PRIORITY_LOW`): upload, read-back and
//!   shared (system memory) heaps and buffers.
//!
//! D3D12 takes a priority on a committed resource or on a heap, never on a
//! placed resource ([`set_resource`], [`set_heap`]).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use windows::Win32::Foundation::{E_NOINTERFACE, E_NOTIMPL};
use windows::Win32::Graphics::Direct3D12::{
    D3D12_RESIDENCY_PRIORITY, D3D12_RESIDENCY_PRIORITY_HIGH, D3D12_RESIDENCY_PRIORITY_LOW, ID3D12Device,
    ID3D12Device1, ID3D12Heap, ID3D12Pageable, ID3D12Resource,
};
use windows::core::Interface;

/// Midpoint between `D3D12_RESIDENCY_PRIORITY_NORMAL` (`0x7800_0000`) and
/// `D3D12_RESIDENCY_PRIORITY_HIGH` (`0xA001_0000`).
const PRIORITY_ELEVATED: D3D12_RESIDENCY_PRIORITY = D3D12_RESIDENCY_PRIORITY(0x9000_0000_u32 as i32);

/// Residency tier of a committed resource or an `ID3D12Heap`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Priority {
    /// Render targets, depth buffers, frame-generation and sharpening
    /// surfaces, the card's heaps of placed buffers (`HIGH`).
    Critical,
    /// Unordered-access textures and buffers, card memory the CPU maps
    /// (above `NORMAL`, below [`Priority::Critical`]).
    Elevated,
    /// Upload, read-back and shared staging memory (`LOW`).
    Low,
}

impl Priority {
    #[inline]
    pub(crate) const fn raw(self) -> D3D12_RESIDENCY_PRIORITY {
        match self {
            Self::Critical => D3D12_RESIDENCY_PRIORITY_HIGH,
            Self::Elevated => PRIORITY_ELEVATED,
            Self::Low => D3D12_RESIDENCY_PRIORITY_LOW,
        }
    }

    #[inline]
    const fn bucket(self) -> usize {
        match self {
            Self::Critical => 0,
            Self::Elevated => 1,
            Self::Low => 2,
        }
    }
}

/// Priorities set, by tier (`[Critical, Elevated, Low]`), then failures.
static COUNTS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// Cleared once if the runtime has no `ID3D12Device1` / `SetResidencyPriority`.
static SUPPORTED: AtomicBool = AtomicBool::new(true);

/// The tier of a committed texture by its `D3D12_RESOURCE_FLAGS`
/// (`0x1` render target, `0x2` depth stencil, `0x4` unordered access), or
/// `None` to leave a read-only texture at WDDM's `NORMAL`.
#[inline]
pub(crate) const fn for_texture_flags(flags: u32) -> Option<Priority> {
    const ALLOW_RENDER_TARGET: u32 = 1;
    const ALLOW_DEPTH_STENCIL: u32 = 2;
    const ALLOW_UNORDERED_ACCESS: u32 = 4;
    if flags & (ALLOW_RENDER_TARGET | ALLOW_DEPTH_STENCIL) != 0 {
        Some(Priority::Critical)
    } else if flags & ALLOW_UNORDERED_ACCESS != 0 {
        Some(Priority::Elevated)
    } else {
        None
    }
}

/// Sets the priority of a **committed** resource (never a placed one: its
/// heap's, [`set_heap`]). Nothing unless `LARP_RESIDENCY_PRIORITY` is on.
pub(crate) fn set_resource(device: &ID3D12Device, resource: &ID3D12Resource, priority: Priority) {
    if !crate::perf_flags::residency_priority() || !SUPPORTED.load(Ordering::Relaxed) {
        return;
    }
    if let Ok(pageable) = resource.cast::<ID3D12Pageable>() {
        set_pageable(device, &pageable, priority);
    }
}

/// Sets the priority of a heap (every resource placed in it). Nothing unless
/// `LARP_RESIDENCY_PRIORITY` is on.
pub(crate) fn set_heap(device: &ID3D12Device, heap: &ID3D12Heap, priority: Priority) {
    if !crate::perf_flags::residency_priority() || !SUPPORTED.load(Ordering::Relaxed) {
        return;
    }
    if let Ok(pageable) = heap.cast::<ID3D12Pageable>() {
        set_pageable(device, &pageable, priority);
    }
}

fn set_pageable(device: &ID3D12Device, pageable: &ID3D12Pageable, priority: Priority) {
    let Ok(device1) = device.cast::<ID3D12Device1>() else {
        if SUPPORTED.swap(false, Ordering::Relaxed) {
            tracing::info!("residency tiers: no ID3D12Device1, the default priorities stay");
        }
        return;
    };
    let objects = [Some(pageable.clone())];
    let priorities = [priority.raw()];
    // SAFETY: two arrays of one element, a live pageable object.
    let result = unsafe { device1.SetResidencyPriority(1, objects.as_ptr(), priorities.as_ptr()) };
    match result {
        Ok(()) => {
            COUNTS[priority.bucket()].fetch_add(1, Ordering::Relaxed);
        }
        Err(e) if e.code() == E_NOTIMPL || e.code() == E_NOINTERFACE => {
            if SUPPORTED.swap(false, Ordering::Relaxed) {
                tracing::info!(error = %e, "residency tiers: SetResidencyPriority unsupported, the default priorities stay");
            }
        }
        Err(e) => {
            COUNTS[3].fetch_add(1, Ordering::Relaxed);
            static SAID: AtomicBool = AtomicBool::new(false);
            if !SAID.swap(true, Ordering::Relaxed) {
                tracing::debug!(error = %e, ?priority, "residency tiers: SetResidencyPriority failed (said once)");
            }
        }
    }
}

/// Priorities set so far by tier, then failures (`[Critical, Elevated, Low, failed]`).
#[cfg(test)]
pub(crate) fn counts() -> [u64; 4] {
    [
        COUNTS[0].load(Ordering::Relaxed),
        COUNTS[1].load(Ordering::Relaxed),
        COUNTS[2].load(Ordering::Relaxed),
        COUNTS[3].load(Ordering::Relaxed),
    ]
}

#[cfg(test)]
mod tests {
    use windows::Win32::Graphics::Direct3D12::{
        D3D12_RESIDENCY_PRIORITY_HIGH, D3D12_RESIDENCY_PRIORITY_LOW, D3D12_RESIDENCY_PRIORITY_MAXIMUM,
        D3D12_RESIDENCY_PRIORITY_MINIMUM, D3D12_RESIDENCY_PRIORITY_NORMAL,
    };

    use super::{Priority, counts, for_texture_flags};

    /// (MiniXS v2.2.0-rc.6, larpcity #1450.) The tiers keep their order and stay in
    /// D3D12's guaranteed range: never `MAXIMUM`.
    #[test]
    fn priority_ordering_stays_within_d3d12_guaranteed_range() {
        let min = D3D12_RESIDENCY_PRIORITY_MINIMUM.0 as u32;
        let low = Priority::Low.raw().0 as u32;
        let normal = D3D12_RESIDENCY_PRIORITY_NORMAL.0 as u32;
        let elevated = Priority::Elevated.raw().0 as u32;
        let critical = Priority::Critical.raw().0 as u32;
        let max = D3D12_RESIDENCY_PRIORITY_MAXIMUM.0 as u32;
        assert_eq!(low, D3D12_RESIDENCY_PRIORITY_LOW.0 as u32);
        assert_eq!(critical, D3D12_RESIDENCY_PRIORITY_HIGH.0 as u32);
        assert!(min < low);
        assert!(low < normal);
        assert!(normal < elevated);
        assert!(elevated < critical);
        assert!(critical < max);
    }

    /// (MiniXS v2.2.0-rc.6.) Targets and depth textures are critical, unordered-access
    /// ones elevated, read-only ones left alone.
    #[test]
    fn texture_flags_classify_targets_uavs_and_read_only_textures() {
        assert_eq!(for_texture_flags(0), None);
        assert_eq!(for_texture_flags(0x8), None);
        assert_eq!(for_texture_flags(0x1), Some(Priority::Critical));
        assert_eq!(for_texture_flags(0x2), Some(Priority::Critical));
        assert_eq!(for_texture_flags(0x1 | 0x4), Some(Priority::Critical));
        assert_eq!(for_texture_flags(0x2 | 0x4), Some(Priority::Critical));
        assert_eq!(for_texture_flags(0x4), Some(Priority::Elevated));
    }

    /// (JLVI 0.6.2.) Nothing asked, the switch is on (it was off before 0.6.2);
    /// `LARP_RESIDENCY_PRIORITY=0` turns it off. No device, nothing set.
    #[test]
    fn residency_tiers_are_on_by_default_and_off_with_zero() {
        if std::env::var_os("LARP_RESIDENCY_PRIORITY").is_none() {
            assert!(crate::perf_flags::residency_priority());
            assert_eq!(counts(), [0; 4]);
        }
        assert!(!crate::perf_flags::default_on(Some(std::ffi::OsStr::new("0"))));
    }
}
