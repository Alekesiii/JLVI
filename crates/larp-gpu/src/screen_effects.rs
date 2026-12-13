//! The screen effects a translation leaves out (the `F10` `depth_of_field`,
//! `vignette`, `dark_edges` and `heat_haze` rows; `LARP_DEPTH_OF_FIELD`,
//! `LARP_VIGNETTE`, `LARP_DARK_EDGES`, `LARP_HEAT_HAZE`), as the settings ask
//! for them: `larp_hle::settings` gives each the environment's value, else the
//! settings file's, once, before the title runs. Each is given to the
//! translations (`shader_cache::ask_*`) and kept here for the warm manifest's
//! identity (`pipeline::manifest`): a pipeline whose program was translated
//! without an effect has another name than one translated with it, whatever
//! asked for it, the variable or the settings file.
//!
//! (JLVI, jalon 212.) Kept here, not read back from `shader_cache`: a change to
//! that file's code changes the translations' cache key (`shader_cache::build`
//! hashes its source) and has every shader translated again.

use std::sync::atomic::{AtomicBool, Ordering};

use larp_shader::emit::Strips;

/// Whether each screen effect is left out, as last asked; none at the start.
static DEPTH_OF_FIELD: AtomicBool = AtomicBool::new(false);
static VIGNETTE: AtomicBool = AtomicBool::new(false);
static DARK_EDGES: AtomicBool = AtomicBool::new(false);
static HEAT_HAZE: AtomicBool = AtomicBool::new(false);

/// Keeps the title's depth of field (`kept`) or leaves it out of the programs
/// that work out a circle of confusion (`shader_cache::ask_depth_of_field`).
pub fn ask_depth_of_field(kept: bool) {
    DEPTH_OF_FIELD.store(!kept, Ordering::Relaxed);
    crate::shader_cache::ask_depth_of_field(kept);
}

/// Keeps the vignette of the title's final composite (`kept`) or leaves it out
/// (`shader_cache::ask_vignette`).
pub fn ask_vignette(kept: bool) {
    VIGNETTE.store(!kept, Ordering::Relaxed);
    crate::shader_cache::ask_vignette(kept);
}

/// Keeps the screen gradient behind the dark screen edges (`kept`) or leaves it
/// out (`shader_cache::ask_dark_edges`).
pub fn ask_dark_edges(kept: bool) {
    DARK_EDGES.store(!kept, Ordering::Relaxed);
    crate::shader_cache::ask_dark_edges(kept);
}

/// Keeps the heat-haze distortion (`kept`) or takes its zero-heat-haze path
/// (`shader_cache::ask_heat_haze`).
pub fn ask_heat_haze(kept: bool) {
    HEAT_HAZE.store(!kept, Ordering::Relaxed);
    crate::shader_cache::ask_heat_haze(kept);
}

/// The screen effects left out, as asked so far: those the first translation
/// takes (`shader_cache::postfx_asked`), since the settings ask for them once,
/// before the title runs, and the `F10` menu changes them only at the next
/// start.
pub(crate) fn left_out() -> Strips {
    Strips {
        vignette: VIGNETTE.load(Ordering::Relaxed),
        gradient: DARK_EDGES.load(Ordering::Relaxed),
        dof: DEPTH_OF_FIELD.load(Ordering::Relaxed),
        heat_haze: HEAT_HAZE.load(Ordering::Relaxed),
    }
}
