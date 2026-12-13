//! Which key of the player's keyboard a letter of `bindings.ini` names
//! (`LARP_KEYBOARD_LAYOUT`, else `KeyboardLayout` in `bindings.ini`).
//!
//! The keys are read as virtual keys (`GetAsyncKeyState`): a letter of the
//! file is the key the player's layout prints that letter on. A file written
//! for QWERTY then spreads W/A/S/D over an AZERTY keyboard. The modes:
//!
//! - `auto` (the default; `printed`, `qwerty`, `vk` read the same): the
//!   letters as the keyboard prints them, as before this switch. Nothing is
//!   asked of the system, and a file the JLVI launcher adapted to AZERTY
//!   (its A/Q and W/Z swap) keeps working.
//! - `physical` (`scancode`, `position`): the file's letters are places on a
//!   US QWERTY keyboard; the system's layout says which letter is there
//!   (`MapVirtualKeyExW`), so W/A/S/D stay under the same fingers on AZERTY,
//!   QWERTZ or any other layout. `M` (the map) is left as printed.
//! - `azerty` (`fr`, `be`): the same for AZERTY without asking the system (A
//!   and Q, W and Z swapped).
//! - `qwertz` (`de`): the same for QWERTZ (Y and Z swapped).
//!
//! The three place modes read a file written for QWERTY: one the launcher
//! already adapted must stay on `auto`, or its letters are swapped twice.
//! Only letters move; every other key is the same in every mode. F10 shows
//! the letters as the keyboard prints them, and a key bound there is written
//! to the file as the US place it is in.
//!
//! Ported from MiniXS v2.1.2 (Androtim, `gameinput/mouse.rs` `KeyboardLayout`,
//! GPL-3.0-or-later), itself from larp-amd (iceboerg00); MiniXS reads place
//! by default, JLVI only on request.

use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering::Relaxed};

/// How the letters of `bindings.ini` are read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum KeyboardLayout {
    /// As the keyboard prints them (virtual keys): the behaviour without
    /// this switch.
    #[default]
    Auto = 0,
    /// By their place on a US keyboard, the system's layout telling which
    /// letter is there.
    Physical = 1,
    /// By their place, for AZERTY (A/Q and W/Z swapped).
    Azerty = 2,
    /// By their place, for QWERTZ (Y/Z swapped).
    Qwertz = 3,
}

impl KeyboardLayout {
    pub(crate) const ALL: [Self; 4] = [Self::Auto, Self::Physical, Self::Azerty, Self::Qwertz];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Physical => "physical",
            Self::Azerty => "azerty",
            Self::Qwertz => "qwertz",
        }
    }

    /// A value of the switch, any case; `None` for one it does not take.
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text.trim().to_ascii_lowercase().as_str() {
            "" | "auto" | "printed" | "qwerty" | "us" | "vk" | "virtual" | "0" | "off" => Self::Auto,
            "physical" | "scancode" | "scancodes" | "position" | "positions" => Self::Physical,
            "azerty" | "fr" | "french" | "be" => Self::Azerty,
            "qwertz" | "de" | "german" => Self::Qwertz,
            _ => return None,
        })
    }

    const fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Physical,
            2 => Self::Azerty,
            3 => Self::Qwertz,
            _ => Self::Auto,
        }
    }
}

/// The mode of this run: `env` (the variable's text, if set) over `file`
/// (`bindings.ini`'s), `auto` without either. A variable whose value is not
/// one of the modes is not used (the file's then).
pub(crate) fn resolve(env: Option<&str>, file: Option<KeyboardLayout>) -> KeyboardLayout {
    env.and_then(|t| {
        let mode = KeyboardLayout::parse(t);
        if mode.is_none() {
            tracing::warn!("mouse and keyboard: LARP_KEYBOARD_LAYOUT={t} is not auto, physical, azerty or qwertz; not used");
        }
        mode
    })
    .or(file)
    .unwrap_or_default()
}

/// The variable's text, if set.
pub(crate) fn env_text() -> Option<String> {
    std::env::var("LARP_KEYBOARD_LAYOUT").ok()
}

static MODE: AtomicU8 = AtomicU8::new(KeyboardLayout::Auto as u8);

/// The mode keys are read in now.
pub fn mode() -> KeyboardLayout {
    KeyboardLayout::from_u8(MODE.load(Relaxed))
}

/// Sets the mode (`mnk`, from the variable and the file).
pub(crate) fn set_mode(mode: KeyboardLayout) {
    let was = MODE.swap(mode as u8, Relaxed);
    if was != mode as u8 {
        tracing::info!(layout = mode.as_str(), "mouse and keyboard: the letters of bindings.ini are read {}", match mode {
            KeyboardLayout::Auto => "as the keyboard prints them",
            _ => "by their place on a US keyboard",
        });
        // A table made for another mode is not used.
        TABLE_HKL.store(0, Relaxed);
    }
}

/// Where a US keyboard has each letter read by its place: its scan code
/// (set 1). `M` is not one: it stays the map's key as printed on every
/// layout (AZERTY has a comma where US has M).
const POSITIONS: [(u32, u8); 25] = [
    (0x10, b'Q'), (0x11, b'W'), (0x12, b'E'), (0x13, b'R'), (0x14, b'T'),
    (0x15, b'Y'), (0x16, b'U'), (0x17, b'I'), (0x18, b'O'), (0x19, b'P'),
    (0x1E, b'A'), (0x1F, b'S'), (0x20, b'D'), (0x21, b'F'), (0x22, b'G'),
    (0x23, b'H'), (0x24, b'J'), (0x25, b'K'), (0x26, b'L'),
    (0x2C, b'Z'), (0x2D, b'X'), (0x2E, b'C'), (0x2F, b'V'), (0x30, b'B'),
    (0x31, b'N'),
];

/// The letters as a layout prints them at the US letters' places: entry
/// `i` is the key at the place of `b'A' + i`. `scan_to_vk` is the layout's
/// scan code to virtual key; a place where it has no letter keeps the US
/// one, as does `M`.
pub(crate) fn table_with(scan_to_vk: impl Fn(u32) -> u32) -> [u8; 26] {
    let mut table = identity();
    for &(scan, letter) in &POSITIONS {
        if let Ok(vk @ 0x41..=0x5A) = u8::try_from(scan_to_vk(scan)) {
            table[usize::from(letter - b'A')] = vk;
        }
    }
    table
}

const fn identity() -> [u8; 26] {
    let mut table = [0u8; 26];
    let mut i = 0;
    while i < 26 {
        table[i] = b'A' + i as u8;
        i += 1;
    }
    table
}

/// The fixed table of a mode that does not ask the system; `None` for
/// `physical`.
pub(crate) const fn fixed_table(mode: KeyboardLayout) -> Option<[u8; 26]> {
    let mut table = identity();
    let swaps: &[(u8, u8)] = match mode {
        KeyboardLayout::Auto => &[],
        KeyboardLayout::Physical => return None,
        KeyboardLayout::Azerty => &[(b'A', b'Q'), (b'W', b'Z')],
        KeyboardLayout::Qwertz => &[(b'Y', b'Z')],
    };
    let mut i = 0;
    while i < swaps.len() {
        let (a, b) = swaps[i];
        table[(a - b'A') as usize] = b;
        table[(b - b'A') as usize] = a;
        i += 1;
    }
    Some(table)
}

/// The key the player presses for letter `vk` of the file, by `table`;
/// any other key as it is.
pub(crate) fn localized_in(vk: u8, table: &[u8; 26]) -> u8 {
    if vk.is_ascii_uppercase() { table[usize::from(vk - b'A')] } else { vk }
}

/// The letter of the file a pressed key `vk` is, by `table` (the inverse
/// of [`localized_in`]); any other key as it is.
pub(crate) fn canonical_in(vk: u8, table: &[u8; 26]) -> u8 {
    match table.iter().position(|&printed| printed == vk) {
        Some(i) if vk.is_ascii_uppercase() => b'A' + i as u8,
        _ => vk,
    }
}

/// The table [`physical`](KeyboardLayout::Physical) reads with, for the
/// layout whose handle is [`TABLE_HKL`] (0: none made yet).
static TABLE: [AtomicU8; 26] = [const { AtomicU8::new(0) }; 26];
static TABLE_HKL: AtomicUsize = AtomicUsize::new(0);

/// The layout of the window in front when it is ours, else this thread's.
pub(super) fn current_layout() -> usize {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyboardLayout;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
    let mut pid = 0;
    // SAFETY: plain queries; a null window gives thread 0, this thread's layout.
    unsafe {
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
        let thread = if pid == std::process::id() { thread } else { 0 };
        GetKeyboardLayout(thread) as usize
    }
}

/// The physical table for the current layout, made again when the layout
/// changed.
fn physical_table() -> [u8; 26] {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VSC_TO_VK, MapVirtualKeyExW};
    let hkl = current_layout();
    if hkl != 0 && TABLE_HKL.load(Relaxed) == hkl {
        return std::array::from_fn(|i| TABLE[i].load(Relaxed));
    }
    // SAFETY: plain queries of a layout handle the system gave.
    let table = table_with(|scan| unsafe { MapVirtualKeyExW(scan, MAPVK_VSC_TO_VK, hkl as _) });
    for (slot, &vk) in TABLE.iter().zip(&table) {
        slot.store(vk, Relaxed);
    }
    TABLE_HKL.store(hkl, Relaxed);
    if table != identity() {
        let shown: String = table.iter().map(|&b| b as char).collect();
        tracing::debug!(hkl = format_args!("{hkl:#x}"), letters = %shown, "mouse and keyboard: the layout's letters at the US places");
    }
    table
}

/// The table of the mode now; `None` in `auto` (nothing to translate).
fn table() -> Option<[u8; 26]> {
    match mode() {
        KeyboardLayout::Auto => None,
        KeyboardLayout::Physical => Some(physical_table()),
        fixed => fixed_table(fixed),
    }
}

/// The key the player presses for letter `vk` of `bindings.ini` (any other
/// key as it is). In `auto`, `vk` itself, without asking the system.
pub(crate) fn localized(vk: u8) -> u8 {
    if !vk.is_ascii_uppercase() || mode() == KeyboardLayout::Auto {
        return vk;
    }
    table().map_or(vk, |t| localized_in(vk, &t))
}

/// The letter `bindings.ini` names a pressed key `vk` by (F10's rebinding).
/// In `auto`, `vk` itself.
pub(crate) fn canonical(vk: u8) -> u8 {
    if !vk.is_ascii_uppercase() || mode() == KeyboardLayout::Auto {
        return vk;
    }
    table().map_or(vk, |t| canonical_in(vk, &t))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An AZERTY layout's keys at the US places (A/Q and W/Z swapped, a
    /// comma at the US M, M at the US semicolon).
    fn azerty_scan_to_vk(scan: u32) -> u32 {
        match scan {
            0x10 => u32::from(b'A'),
            0x11 => u32::from(b'Z'),
            0x1E => u32::from(b'Q'),
            0x2C => u32::from(b'W'),
            0x27 => u32::from(b'M'),
            0x32 => 0xBC,
            s => POSITIONS.iter().find(|p| p.0 == s).map_or(0, |p| u32::from(p.1)),
        }
    }

    #[test]
    fn keyboard_layout_names_and_the_default_is_auto() {
        assert_eq!(KeyboardLayout::default(), KeyboardLayout::Auto);
        for (text, mode) in [
            ("auto", KeyboardLayout::Auto),
            (" QWERTY ", KeyboardLayout::Auto),
            ("printed", KeyboardLayout::Auto),
            ("physical", KeyboardLayout::Physical),
            ("scancode", KeyboardLayout::Physical),
            ("AZERTY", KeyboardLayout::Azerty),
            ("fr", KeyboardLayout::Azerty),
            ("qwertz", KeyboardLayout::Qwertz),
            ("de", KeyboardLayout::Qwertz),
        ] {
            assert_eq!(KeyboardLayout::parse(text), Some(mode), "{text}");
        }
        assert_eq!(KeyboardLayout::parse("dvorak"), None);
        for mode in KeyboardLayout::ALL {
            assert_eq!(KeyboardLayout::parse(mode.as_str()), Some(mode));
            assert_eq!(KeyboardLayout::from_u8(mode as u8), mode);
        }
    }

    #[test]
    fn keyboard_layout_variable_wins_over_the_file() {
        assert_eq!(resolve(None, None), KeyboardLayout::Auto);
        assert_eq!(resolve(None, Some(KeyboardLayout::Azerty)), KeyboardLayout::Azerty);
        assert_eq!(resolve(Some("physical"), Some(KeyboardLayout::Azerty)), KeyboardLayout::Physical);
        assert_eq!(resolve(Some("auto"), Some(KeyboardLayout::Azerty)), KeyboardLayout::Auto);
        // A value the variable does not take leaves the file's.
        assert_eq!(resolve(Some("nope"), Some(KeyboardLayout::Qwertz)), KeyboardLayout::Qwertz);
    }

    #[test]
    fn keyboard_layout_auto_reads_every_key_as_printed() {
        let t = fixed_table(KeyboardLayout::Auto).unwrap();
        for vk in 0..=255u8 {
            assert_eq!(localized_in(vk, &t), vk);
            assert_eq!(canonical_in(vk, &t), vk);
        }
        // The global mode starts at auto: nothing is translated.
        assert_eq!(mode(), KeyboardLayout::Auto);
        for vk in [b'W', b'A', b'Z', b'Q', b'M', 0x10, 0x20, 1] {
            assert_eq!(localized(vk), vk);
            assert_eq!(canonical(vk), vk);
        }
    }

    #[test]
    fn keyboard_layout_azerty_and_qwertz_swap_their_letters() {
        let az = fixed_table(KeyboardLayout::Azerty).unwrap();
        assert_eq!([b'W', b'A', b'S', b'D', b'Q', b'Z', b'M', b'E'].map(|v| localized_in(v, &az)), *b"ZQSDAWME");
        let de = fixed_table(KeyboardLayout::Qwertz).unwrap();
        assert_eq!([b'Y', b'Z', b'W', b'A'].map(|v| localized_in(v, &de)), *b"ZYWA");
        assert!(fixed_table(KeyboardLayout::Physical).is_none());
        // Keys other than letters never move.
        for vk in [0x10, 0x20, 0xBA, 0xBC, 1, b'1'] {
            assert_eq!(localized_in(vk, &az), vk);
            assert_eq!(canonical_in(vk, &az), vk);
        }
    }

    #[test]
    fn keyboard_layout_physical_follows_the_systems_layout() {
        let t = table_with(azerty_scan_to_vk);
        // W/A/S/D of the file are Z/Q/S/D on AZERTY; M stays the map's key.
        assert_eq!([b'W', b'A', b'S', b'D', b'Q', b'Z', b'M'].map(|v| localized_in(v, &t)), *b"ZQSDAWM");
        assert_eq!(t, fixed_table(KeyboardLayout::Azerty).unwrap());
        // A US layout changes nothing; a place without a letter keeps the US one.
        let us = |scan| POSITIONS.iter().find(|p| p.0 == scan).map_or(0, |p| u32::from(p.1));
        assert_eq!(table_with(us), identity());
        assert_eq!(table_with(|_| 0xBC), identity());
    }

    #[test]
    fn keyboard_layout_rebinding_writes_the_us_place() {
        let t = table_with(azerty_scan_to_vk);
        for vk in b'A'..=b'Z' {
            assert_eq!(canonical_in(localized_in(vk, &t), &t), vk, "{}", vk as char);
        }
        // Pressing the key printed Z on AZERTY binds the US W place.
        assert_eq!(canonical_in(b'Z', &t), b'W');
        assert_eq!(canonical_in(b'M', &t), b'M');
    }
}
