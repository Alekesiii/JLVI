//! Native mods: with `LARP_MODS=1`, every `.dll` and `.asi` in the `mods`
//! folder beside `jlvi.exe` (and in `LARP_MODS_DIR`, when set) is loaded
//! before the title starts. Ported from LarpCity's `apps/larp/src/mods.rs`
//! (the `mods\` loader; its MFG Unlocker, `winmm.dll` and host-name parts
//! are not part of this port). JLVI loads no mod by default (vodka loaded
//! them unless `LARP_NO_MODS=1`); `LARP_NO_MODS=1` still turns it off.
//!
//! `LARP_ULTRAWIDE=1` (the launcher's Ultrawide toggle) starts the built-in
//! VI-Ultrawide by outcome (github.com/outcome/VI-Ultrawide, crate
//! `larp-ultrawide`), its options in `ultrawide\uw-options.ini`. Choosing 3440x1440
//! or a 16:10 preset through `LARP_RESOLUTION` starts only the resolution,
//! aspect and UI patches at the requested size.
//!
//! The `.asi` files beside a plugin host ([`ASI_HOSTS`], ViceHook) are left
//! to that host, which loads them itself once it has loaded; if it fails to
//! load, they are loaded here as without it.
//!
//! Script hooks (JLVI 0.6.3, vodka-rdna 20b03d5 by VGLALALA,
//! GPL-3.0-or-later): `LARP_SCRIPT_HOOKS`, a list of absolute paths of `.dll`
//! and `.asi` files separated by `;` (Windows' path-list form, as `PATH`;
//! [`std::env::split_paths`]), each kept in a folder of its own by the
//! launcher, is loaded with `LoadLibraryExW(LOAD_WITH_ALTERED_SEARCH_PATH)`, so
//! the DLLs beside each hook resolve from its own folder first. Only the files
//! listed are loaded: no folder is searched, and an unset or empty list loads
//! nothing. Independent of `LARP_MODS` (the `mods` folder stays off unless
//! `LARP_MODS=1`) and of `LARP_NO_MODS`: the JLVI launcher keeps
//! `LARP_NO_MODS=1` set (its safety rule), which turns off the `mods` folder
//! only; the list it passes is loaded all the same (JLVI 0.6.3's launcher
//! contract; vodka-rdna turned both off).

use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Plugin hosts that load the `.asi` files beside them themselves.
const ASI_HOSTS: &[&str] = &["vicehook.dll"];

/// What happened to one mod file in [`load_folders`].
#[derive(Debug, PartialEq, Eq)]
enum ModEvent {
    /// Loaded.
    Loaded(PathBuf),
    /// `LoadLibraryW` failed with this Windows error.
    Failed(PathBuf, u32),
    /// An `.asi` beside a plugin host that loaded: the host loads it. Loaded
    /// here as well, it would run twice, or fail with error 126 when it sorts
    /// before the host DLL it imports.
    LeftToHost { asi: PathBuf, host: PathBuf },
}

#[cfg(windows)]
fn load_library(path: &Path) -> Result<(), u32> {
    use std::os::windows::ffi::OsStrExt;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut std::ffi::c_void;
        fn GetLastError() -> u32;
    }
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    // SAFETY: a NUL-terminated UTF-16 path; the module stays loaded for the process.
    let handle = unsafe { LoadLibraryW(wide.as_ptr()) };
    if handle.is_null() {
        // SAFETY: plain query of this thread's last error.
        Err(unsafe { GetLastError() })
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn load_library(_path: &Path) -> Result<(), u32> {
    Err(0)
}

/// (JLVI 0.6.3, vodka-rdna 20b03d5) Loads a script hook kept in a folder of its
/// own with `LOAD_WITH_ALTERED_SEARCH_PATH`: the DLLs it imports and the
/// plugins it loads by name resolve from its own folder first. `path` is
/// absolute ([`script_hooks`]).
#[cfg(windows)]
fn load_script_hook_library(path: &Path) -> Result<(), u32> {
    use std::os::windows::ffi::OsStrExt;
    const LOAD_WITH_ALTERED_SEARCH_PATH: u32 = 0x0000_0008;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryExW(name: *const u16, file: *mut std::ffi::c_void, flags: u32) -> *mut std::ffi::c_void;
        fn GetLastError() -> u32;
    }
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    // SAFETY: a NUL-terminated UTF-16 absolute path; the module stays loaded for the process.
    let handle = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null_mut(), LOAD_WITH_ALTERED_SEARCH_PATH) };
    if handle.is_null() {
        // SAFETY: plain query of this thread's last error.
        Err(unsafe { GetLastError() })
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn load_script_hook_library(_path: &Path) -> Result<(), u32> {
    Err(0)
}

/// The variable of the script hooks' list.
const SCRIPT_HOOKS: &str = "LARP_SCRIPT_HOOKS";

/// What became of one entry of the script hooks' list ([`load_script_hooks`]).
#[derive(Debug, PartialEq, Eq)]
enum HookEvent {
    /// Loaded.
    Loaded(PathBuf),
    /// `LoadLibraryExW` failed with this Windows error.
    Failed(PathBuf, u32),
    /// No such file: skipped.
    Missing(PathBuf),
    /// Not loaded: not absolute, or neither a `.dll` nor an `.asi`.
    Refused(PathBuf),
}

/// The entries of a script hooks' list ([`SCRIPT_HOOKS`]): each path once (by
/// its text, any case), in order, empty entries left out. Which may be loaded
/// is [`hook_loadable`]'s.
fn script_hooks(raw: &std::ffi::OsStr) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    std::env::split_paths(raw)
        .filter(|path| !path.as_os_str().is_empty())
        .filter(|path| seen.insert(path.to_string_lossy().to_ascii_lowercase()))
        .collect()
}

/// Whether an entry of the list may be loaded: an absolute path (what
/// `LOAD_WITH_ALTERED_SEARCH_PATH` needs) of a `.dll` or an `.asi`.
fn hook_loadable(path: &Path) -> bool {
    path.is_absolute() && (has_ext(path, "dll") || has_ext(path, "asi"))
}

/// Loads the script hooks listed in `raw` (`LARP_SCRIPT_HOOKS`'s value) with
/// `load`, in the list's order, and tells `event` what became of each. Unset
/// (`None`), empty or without an entry: nothing is loaded, nothing said.
fn load_script_hooks(
    raw: Option<&std::ffi::OsStr>,
    is_file: impl Fn(&Path) -> bool,
    mut load: impl FnMut(&Path) -> Result<(), u32>,
    mut event: impl FnMut(HookEvent),
) {
    let Some(raw) = raw.filter(|v| !v.is_empty()) else { return };
    for hook in script_hooks(raw) {
        if !hook_loadable(&hook) {
            event(HookEvent::Refused(hook));
        } else if !is_file(&hook) {
            event(HookEvent::Missing(hook));
        } else {
            match load(&hook) {
                Ok(()) => event(HookEvent::Loaded(hook)),
                Err(code) => event(HookEvent::Failed(hook, code)),
            }
        }
    }
}

fn has_ext(path: &Path, ext: &str) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(ext))
}

fn file_stem(path: &Path) -> String {
    path.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Loads the mods of `folders` (each one's `.dll` and `.asi` files, the
/// folders in search order) with `load`, by file name within a folder, a file
/// name already seen in an earlier folder skipped, and tells `event` what
/// happened to each. In a folder with a plugin host, the `.asi` files wait
/// for the host's result: left to the host once it has loaded, else loaded
/// after it, as without a host.
fn load_folders(folders: Vec<Vec<PathBuf>>, mut load: impl FnMut(&Path) -> Result<(), u32>, mut event: impl FnMut(ModEvent)) {
    let lower = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_ascii_lowercase());
    let mut seen: HashSet<String> = HashSet::new();
    let mut load_one = |path: PathBuf, event: &mut dyn FnMut(ModEvent)| -> bool {
        match load(&path) {
            Ok(()) => {
                event(ModEvent::Loaded(path));
                true
            }
            Err(code) => {
                event(ModEvent::Failed(path, code));
                false
            }
        }
    };
    for mut files in folders {
        files.sort();
        let host = files
            .iter()
            .find(|p| lower(p).is_some_and(|n| ASI_HOSTS.contains(&n.as_str()) && !seen.contains(&n)))
            .cloned();
        let mut waiting: Vec<PathBuf> = Vec::new();
        let mut host_loaded = false;
        for path in files {
            let Some(name) = lower(&path) else { continue };
            if !seen.insert(name) {
                continue;
            }
            if host.is_some() && has_ext(&path, "asi") {
                waiting.push(path);
            } else if host.as_ref() == Some(&path) {
                host_loaded = load_one(path, &mut event);
            } else {
                load_one(path, &mut event);
            }
        }
        for asi in waiting {
            match &host {
                Some(host) if host_loaded => event(ModEvent::LeftToHost { asi, host: host.clone() }),
                _ => {
                    load_one(asi, &mut event);
                }
            }
        }
    }
}

/// The folders mods are read from, in order: `LARP_MODS_DIR` when set, then
/// `mods` beside the executable.
fn mod_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(dir) = std::env::var_os("LARP_MODS_DIR").filter(|v| !v.is_empty()) {
        dirs.push(PathBuf::from(dir));
    }
    if let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|d| d.join("mods"))) {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    dirs
}

/// Pending resolution patches. The title can still report a listed size
/// when the mod renders to a different output and UI target.
#[derive(Clone, Copy)]
pub struct UltrawideTarget {
    pub output: (u32, u32),
    pub ui: (u32, u32),
    pub hosted: bool,
}

static ULTRAWIDE_TARGET: std::sync::OnceLock<UltrawideTarget> = std::sync::OnceLock::new();

pub fn ultrawide_target() -> Option<UltrawideTarget> {
    ULTRAWIDE_TARGET.get().copied()
}

/// Starts the built-in VI-Ultrawide ([`larp_ultrawide`]) when
/// `LARP_ULTRAWIDE=1`, its options in `ultrawide\uw-options.ini` beside the
/// executable; or, for a Resolution the title does not list
/// ([`unlisted_resolution`], 3440x1440 or 16:10), only its resolution, aspect and UI
/// patches at that size, whatever the toggle says: the ini is not used
/// then, and the back-buffer block, heaps and page pool stay this layer's
/// (`hooks` capacities and `backbuffer_budget`, sized from that output).
/// `game_dir` is the title's folder (its version check).
pub fn start_ultrawide(game_dir: Option<&Path>) {
    let toggled = std::env::var("LARP_ULTRAWIDE").is_ok_and(|v| v.trim() == "1");
    let custom = unlisted_resolution();
    if !toggled && custom.is_none() {
        return;
    }
    let Some(dir) = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|d| d.join("ultrawide"))) else {
        return;
    };
    let started = larp_ultrawide::start_at(dir, game_dir.map(Path::to_path_buf), custom);
    if started.patching
        && let Some(output) = started.res
    {
        let _ = ULTRAWIDE_TARGET.set(UltrawideTarget {
            output,
            ui: started.ui.unwrap_or(output),
            hosted: started.hosted,
        });
        larp_hle::settings::any_size_patches(larp_ultrawide::settle);
    }
    let res = started.res.map_or("the title's own".to_string(), |(w, h)| format!("{w}x{h}"));
    tracing::info!(res = %res, patching = started.patching, toggled, hosted = started.hosted, "ultrawide on");
    match custom {
        Some(_) => eprintln!(
            "Resolution {res} requests the built-in VI-Ultrawide patches by outcome. This preset ignores uw-options.ini."
        ),
        None => eprintln!(
            "Ultrawide on (VI-Ultrawide by outcome): {res} resolution; options in {}.",
            started.ini.display()
        ),
    }
}

/// The Resolution option's size (`LARP_RESOLUTION`) when the title's own
/// mode list lacks it (3440x1440 or a 16:10 preset). These sizes need
/// [`larp_ultrawide`]'s any-resolution patches, which this then starts
/// with that size whatever the Ultrawide toggle says.
fn unlisted_resolution() -> Option<(u32, u32)> {
    let text = std::env::var("LARP_RESOLUTION").ok()?;
    let (w, h) = larp_game::settings::output_choice(&text)?;
    (!larp_game::settings::title_lists(w, h)).then_some((w, h))
}

/// Whether the `mods` folder is loaded: only with `LARP_MODS=1`, and never
/// with `LARP_NO_MODS=1`; `Err` names why not, for the log.
fn mods_folder_wanted(no_mods: Option<&str>, mods: Option<&str>) -> Result<(), &'static str> {
    if no_mods.is_some_and(|v| v.trim() == "1") {
        Err("mods: off (LARP_NO_MODS=1)")
    } else if mods.is_some_and(|v| v.trim() == "1") {
        Ok(())
    } else {
        Err("mods: off (the default; LARP_MODS=1 loads the mods folder)")
    }
}

/// [`load_mods`] on given values: the `mods` folder by
/// [`mods_folder_wanted`] (`folder`, else `off` with why), then the script
/// hooks `hooks` lists ([`load_script_hooks`]), whatever `LARP_NO_MODS` and
/// `LARP_MODS` are (the launcher's contract, module comment).
#[allow(clippy::too_many_arguments)]
fn load_mods_with(
    no_mods: Option<&str>,
    mods: Option<&str>,
    hooks: Option<&std::ffi::OsStr>,
    folder: impl FnOnce(),
    off: impl FnOnce(&'static str),
    is_file: impl Fn(&Path) -> bool,
    load: impl FnMut(&Path) -> Result<(), u32>,
    event: impl FnMut(HookEvent),
) {
    match mods_folder_wanted(no_mods, mods) {
        Ok(()) => folder(),
        Err(why) => off(why),
    }
    load_script_hooks(hooks, is_file, load, event);
}

/// Loads the `.dll` and `.asi` mods ([`mod_dirs`], [`load_folders`]) when
/// `LARP_MODS=1` and not `LARP_NO_MODS=1`, and the script hooks
/// `LARP_SCRIPT_HOOKS` lists ([`load_script_hooks`]) in any case: none by
/// default (no list, no mods).
pub fn load_mods() {
    let no_mods = std::env::var("LARP_NO_MODS").ok();
    let mods = std::env::var("LARP_MODS").ok();
    let hooks = std::env::var_os(SCRIPT_HOOKS);
    load_mods_with(
        no_mods.as_deref(),
        mods.as_deref(),
        hooks.as_deref(),
        load_mods_folder,
        |why| tracing::info!("{why}"),
        |p| p.is_file(),
        load_script_hook_library,
        |event| {
            match event {
                HookEvent::Loaded(hook) => {
                    let name = file_stem(&hook);
                    tracing::info!(hook_name = %name, path = %hook.display(), "script hook loaded");
                    eprintln!("Script hook {name} loaded ({}).", hook.display());
                }
                HookEvent::Failed(hook, code) => {
                    let name = file_stem(&hook);
                    tracing::warn!(hook_name = %name, path = %hook.display(), error = code, "script hook failed to load");
                    eprintln!("Script hook {name} did not load (Windows error {code}): running without it.");
                }
                HookEvent::Missing(hook) => {
                    tracing::warn!(path = %hook.display(), "script hook missing");
                    eprintln!("Script hook {} not found: skipping.", hook.display());
                }
                HookEvent::Refused(hook) => {
                    tracing::warn!(path = %hook.display(), "script hook not loaded: not an absolute path of a .dll or .asi");
                    eprintln!("Script hook {} not loaded: not an absolute path of a .dll or .asi.", hook.display());
                }
            }
        },
    );
}

/// The `mods` folders' `.dll` and `.asi` files ([`mod_dirs`], [`load_folders`]).
fn load_mods_folder() {
    let folders: Vec<Vec<PathBuf>> = mod_dirs()
        .iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .map(|entries| {
            entries
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.is_file() && (has_ext(p, "dll") || has_ext(p, "asi")))
                .collect()
        })
        .collect();
    load_folders(folders, load_library, |event| match event {
        ModEvent::Loaded(dll) => {
            let name = file_stem(&dll);
            tracing::info!(mod_name = %name, path = %dll.display(), "mod loaded");
            eprintln!("Mod {name} loaded ({}).", dll.display());
        }
        ModEvent::Failed(dll, code) => {
            let name = file_stem(&dll);
            tracing::warn!(mod_name = %name, path = %dll.display(), error = code, "mod failed to load");
            eprintln!("Mod {name} did not load (Windows error {code}): running without it.");
        }
        ModEvent::LeftToHost { asi, host } => {
            let name = file_stem(&asi);
            let host_file = host.file_name().unwrap_or_default().to_string_lossy();
            tracing::info!(mod_name = %name, path = %asi.display(), host = %host.display(), "mod left to its plugin host");
            eprintln!("Mod {name}: left to {host_file}, which loads the .asi files beside it.");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{HookEvent, ModEvent, load_folders, load_mods_with, load_script_hooks, mods_folder_wanted};
    use std::ffi::OsStr;
    use std::path::{Path, PathBuf};

    /// The script hooks of `raw`: what was loaded and what was said.
    fn hooks(raw: Option<&OsStr>, fail: &[&str]) -> (Vec<PathBuf>, Vec<HookEvent>) {
        let mut loaded = Vec::new();
        let mut events = Vec::new();
        load_script_hooks(
            raw,
            |p: &Path| !p.to_string_lossy().contains("gone"),
            |p| {
                loaded.push(p.to_path_buf());
                if fail.iter().any(|f| p.ends_with(f)) { Err(126) } else { Ok(()) }
            },
            |e| events.push(e),
        );
        (loaded, events)
    }

    /// (JLVI 0.6.3) The support is on, but an absent or empty list loads
    /// nothing and says nothing: no file is looked for, no folder searched.
    #[test]
    fn an_absent_or_empty_script_hook_list_loads_nothing() {
        for raw in [None, Some(""), Some(";"), Some(";;;")] {
            let (loaded, events) = hooks(raw.map(OsStr::new), &[]);
            assert!(loaded.is_empty(), "{raw:?} loaded {loaded:?}");
            assert!(events.is_empty(), "{raw:?} said {events:?}");
        }
    }

    /// (JLVI 0.6.3, launcher contract) A lone `.asi` in the list is loaded
    /// (vodka-rdna left the `.asi` files out), any case of its extension.
    #[test]
    fn a_listed_asi_script_hook_is_loaded() {
        for path in [r"D:\JLVI\hooks\menu\menu.asi", r"D:\JLVI\hooks\trainer\TRAINER.ASI"] {
            let (loaded, events) = hooks(Some(OsStr::new(path)), &[]);
            assert_eq!(loaded, vec![PathBuf::from(path)]);
            assert_eq!(events, vec![HookEvent::Loaded(path.into())]);
        }
    }

    /// The mods and hooks together, as `load_mods` runs them: what the folder
    /// did, what was said of it, what the hooks loaded.
    fn mods_and_hooks(no_mods: Option<&str>, mods: Option<&str>, raw: Option<&str>) -> (bool, Option<&'static str>, Vec<PathBuf>) {
        let (mut folder, mut said, mut loaded) = (false, None, Vec::new());
        load_mods_with(
            no_mods,
            mods,
            raw.map(OsStr::new),
            || folder = true,
            |why| said = Some(why),
            |_: &Path| true,
            |p| {
                loaded.push(p.to_path_buf());
                Ok(())
            },
            |_| {},
        );
        (folder, said, loaded)
    }

    /// (JLVI 0.6.3, launcher contract) The launcher keeps `LARP_NO_MODS=1`:
    /// it turns off the `mods` folder, even with `LARP_MODS=1`, and never
    /// the script hooks the launcher lists; an empty list loads nothing there
    /// either.
    #[test]
    fn no_mods_turns_off_the_mods_folder_but_not_the_listed_script_hooks() {
        let list = r"D:\JLVI\hooks\a\ScriptHookVI.dll;D:\JLVI\hooks\b\menu.asi";
        let both = [PathBuf::from(r"D:\JLVI\hooks\a\ScriptHookVI.dll"), PathBuf::from(r"D:\JLVI\hooks\b\menu.asi")];
        for mods in [None, Some("1")] {
            let (folder, said, loaded) = mods_and_hooks(Some("1"), mods, Some(list));
            assert!(!folder, "LARP_MODS={mods:?}");
            assert_eq!(said, Some("mods: off (LARP_NO_MODS=1)"));
            assert_eq!(loaded, both);
            let (folder, _, loaded) = mods_and_hooks(Some("1"), mods, Some(""));
            assert!(!folder && loaded.is_empty());
            let (folder, _, loaded) = mods_and_hooks(Some("1"), mods, None);
            assert!(!folder && loaded.is_empty());
        }
        // Without LARP_NO_MODS: the folder only with LARP_MODS=1, the hooks either way.
        assert_eq!(mods_and_hooks(None, Some("1"), Some(list)), (true, None, both.to_vec()));
        assert_eq!(
            mods_and_hooks(None, None, Some(list)),
            (false, Some("mods: off (the default; LARP_MODS=1 loads the mods folder)"), both.to_vec())
        );
        assert_eq!(mods_folder_wanted(Some("0"), Some("1")), Ok(()));
        assert!(mods_folder_wanted(Some(" 1 "), Some("1")).is_err());
    }

    /// (vodka-rdna 20b03d5) Each listed file once, in order; a relative path or
    /// another kind of file is refused, a missing one skipped, never loaded.
    #[test]
    fn listed_script_hooks_load_once_in_order() {
        let raw = std::env::join_paths([
            r"C:\hooks\a\ScriptHookVI.dll",
            r"C:\hooks\b\menu.asi",
            r"c:\HOOKS\A\scripthookvi.DLL",
            r"C:\hooks\c\readme.txt",
            r"relative\hook.dll",
            r"C:\hooks\gone\x.dll",
        ])
        .unwrap();
        let (loaded, events) = hooks(Some(&raw), &["menu.asi"]);
        assert_eq!(loaded, vec![PathBuf::from(r"C:\hooks\a\ScriptHookVI.dll"), PathBuf::from(r"C:\hooks\b\menu.asi")]);
        assert_eq!(
            events,
            vec![
                HookEvent::Loaded(r"C:\hooks\a\ScriptHookVI.dll".into()),
                HookEvent::Failed(r"C:\hooks\b\menu.asi".into(), 126),
                HookEvent::Refused(r"C:\hooks\c\readme.txt".into()),
                HookEvent::Refused(r"relative\hook.dll".into()),
                HookEvent::Missing(r"C:\hooks\gone\x.dll".into()),
            ]
        );
    }

    fn run(folders: Vec<Vec<&str>>, fail: &[&str]) -> Vec<ModEvent> {
        let folders = folders.into_iter().map(|f| f.into_iter().map(PathBuf::from).collect()).collect();
        let mut events = Vec::new();
        load_folders(
            folders,
            |p| if fail.iter().any(|f| p.ends_with(f)) { Err(126) } else { Ok(()) },
            |e| events.push(e),
        );
        events
    }

    #[test]
    fn loads_dlls_and_asis_and_skips_duplicate_names() {
        let events = run(vec![vec!["a/menu.dll", "a/trainer.asi"], vec!["b/MENU.dll", "b/other.dll"]], &[]);
        assert_eq!(
            events,
            vec![
                ModEvent::Loaded("a/menu.dll".into()),
                ModEvent::Loaded("a/trainer.asi".into()),
                ModEvent::Loaded("b/other.dll".into()),
            ]
        );
    }

    #[test]
    fn asis_beside_vicehook_are_left_to_it_unless_it_fails() {
        let events = run(vec![vec!["m/x.asi", "m/ViceHook.dll"]], &[]);
        assert_eq!(
            events,
            vec![
                ModEvent::Loaded("m/ViceHook.dll".into()),
                ModEvent::LeftToHost { asi: "m/x.asi".into(), host: "m/ViceHook.dll".into() },
            ]
        );
        let events = run(vec![vec!["m/x.asi", "m/ViceHook.dll"]], &["ViceHook.dll"]);
        assert_eq!(
            events,
            vec![ModEvent::Failed("m/ViceHook.dll".into(), 126), ModEvent::Loaded("m/x.asi".into())]
        );
    }
}
