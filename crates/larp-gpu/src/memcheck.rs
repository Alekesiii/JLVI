//! (JLVI, port-minixs-amd-1213.) Windows' memory at the start, in the log, with
//! `LARP_MEMORY_CHECK` (`crate::perf_flags::memory_check`, off unless asked: nothing read,
//! nothing said).
//!
//! After larp-amd 4.7.3 (`amd-4.7.3`, 13/12; its launcher, whose source is not published,
//! issues 1116, 1149 and 1151): with a page file of a set size and less than 56 GB of RAM and
//! page file together, Windows has too little memory to commit for the game, which needs about
//! 25 GB beside everything else that runs: a page file that cannot grow leaves Windows nothing
//! more to give it. Its "Save logs as a zip" notes what Windows can commit and whether the page
//! file has a fixed size; here a line of the log does, so that every report has it.
//!
//! The page files' sizes are the registry's (`Memory Management`, `PagingFiles`): one entry a
//! file, `<path> <initial MB> <maximum MB>`. `?:\pagefile.sys` (every drive) or a file with no
//! sizes or `0 0` is sized by Windows itself, and can grow ([`PageFiles::Managed`]).
//!
//! Nothing here changes what the host does: a read of the registry and of
//! `GlobalMemoryStatusEx`, once, and one or two lines.

/// RAM and page files of a set size together under this, in MiB: the warning (larp-amd 4.7.3's
/// 56 GB).
const ENOUGH_MB: u64 = 56 * 1024;

/// How the page files are sized.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PageFiles {
    /// Windows sizes at least one of them itself: they can grow.
    Managed,
    /// Every one has a size set: the most they reach together (MB; 0 for none at all), and
    /// whether each is of one size (initial = maximum).
    Set { max_mb: u64, fixed: bool },
}

/// The page files' sizes from the registry's `PagingFiles` entries.
pub(crate) fn page_files<'a>(entries: impl IntoIterator<Item = &'a str>) -> PageFiles {
    let mut max_mb = 0u64;
    let mut fixed = true;
    for entry in entries {
        let mut words = entry.split_whitespace();
        let Some(path) = words.next() else { continue };
        // `?:\pagefile.sys`: "Automatically manage paging file size for all drives".
        if path.starts_with('?') {
            return PageFiles::Managed;
        }
        let sizes: Vec<u64> = words.filter_map(|w| w.parse().ok()).collect();
        match sizes.as_slice() {
            // "System managed size" for this file.
            [] | [0] | [0, 0, ..] => return PageFiles::Managed,
            [one] => max_mb = max_mb.saturating_add(*one),
            [initial, maximum, ..] => {
                max_mb = max_mb.saturating_add(*initial.max(maximum));
                fixed &= initial == maximum;
            }
        }
    }
    PageFiles::Set { max_mb, fixed }
}

/// Whether RAM (`ram_mb`) and page files of a set size together are under [`ENOUGH_MB`]:
/// never when Windows sizes a page file itself.
pub(crate) fn short(ram_mb: u64, files: PageFiles) -> bool {
    match files {
        PageFiles::Managed => false,
        PageFiles::Set { max_mb, .. } => ram_mb.saturating_add(max_mb) < ENOUGH_MB,
    }
}

/// The page files in words, for the log.
fn describe(files: Option<PageFiles>) -> String {
    match files {
        None => "not read".into(),
        Some(PageFiles::Managed) => "sized by Windows (can grow)".into(),
        Some(PageFiles::Set { max_mb: 0, .. }) => "none".into(),
        Some(PageFiles::Set { max_mb, fixed: true }) => format!("fixed size, {max_mb} MB in all"),
        Some(PageFiles::Set { max_mb, fixed: false }) => format!("size set, at most {max_mb} MB in all"),
    }
}

/// The strings of a `REG_MULTI_SZ` value (UTF-16, each ended by a NUL, the list by another).
fn multi_sz(units: &[u16]) -> Vec<String> {
    units.split(|&c| c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// The registry's `PagingFiles` entries, or `None` if they cannot be read.
fn registry_entries() -> Option<Vec<String>> {
    use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_MULTI_SZ, RegGetValueW};
    let key = wide(r"SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management");
    let value = wide("PagingFiles");
    let mut buffer = vec![0u16; 4096];
    let mut bytes = (buffer.len() * 2) as u32;
    // SAFETY: terminated strings and a buffer of `bytes` bytes.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_MULTI_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if status != 0 {
        return None;
    }
    let len = (bytes as usize / 2).min(buffer.len());
    Some(multi_sz(&buffer[..len]))
}

/// RAM, the commit limit (RAM and page files as they stand), and what is left of both, in MiB.
fn memory_mb() -> Option<[u64; 4]> {
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut mem = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: `dwLength` is the struct's size and Windows fills the rest.
    (unsafe { GlobalMemoryStatusEx(&mut mem) } != 0).then_some(
        [mem.ullTotalPhys, mem.ullTotalPageFile, mem.ullAvailPageFile, mem.ullAvailPhys].map(|b| b >> 20),
    )
}

/// Says Windows' memory in the log, and warns when it is short for the game ([`short`]).
/// Called once at the start, with `LARP_MEMORY_CHECK` (`crate::perf_flags::say_minixs_amd_1213`).
pub(crate) fn say() {
    let files = registry_entries().map(|e| page_files(e.iter().map(String::as_str)));
    let Some([ram_mb, commit_limit_mb, avail_commit_mb, avail_phys_mb]) = memory_mb() else {
        tracing::info!(page_files = %describe(files), "memory: Windows' memory status not read (LARP_MEMORY_CHECK)");
        return;
    };
    tracing::info!(
        ram_mb,
        commit_limit_mb,
        avail_commit_mb,
        avail_phys_mb,
        page_files = %describe(files),
        "memory: Windows (LARP_MEMORY_CHECK)"
    );
    if let Some(files @ PageFiles::Set { max_mb, .. }) = files
        && short(ram_mb, files)
    {
        tracing::warn!(
            ram_mb,
            page_file_mb = max_mb,
            together_mb = ram_mb.saturating_add(max_mb),
            enough_mb = ENOUGH_MB,
            "memory: the page file's size is set and RAM and page file together are under 56 GB: the game needs \
             about 25 GB beside everything else that runs, and Windows cannot grow the page file to give it; \
             let Windows manage the size (System, About, Advanced system settings, Performance, Advanced, \
             Virtual memory: Automatically manage) (larp-amd 4.7.3, issues 1116, 1149, 1151)"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Entries as the registry has them, for each way Windows offers to size the page file.
    #[test]
    fn page_files_are_read_as_windows_writes_them() {
        // "Automatically manage paging file size for all drives".
        assert_eq!(page_files([r"?:\pagefile.sys"]), PageFiles::Managed);
        // "System managed size" for one drive, with or without the zeros.
        assert_eq!(page_files([r"C:\pagefile.sys 0 0"]), PageFiles::Managed);
        assert_eq!(page_files([r"C:\pagefile.sys"]), PageFiles::Managed);
        // "Custom size", initial = maximum: fixed.
        assert_eq!(page_files([r"C:\pagefile.sys 16384 16384"]), PageFiles::Set { max_mb: 16384, fixed: true });
        // "Custom size" with room to grow up to its maximum.
        assert_eq!(page_files([r"C:\pagefile.sys 4096 32768"]), PageFiles::Set { max_mb: 32768, fixed: false });
        // Two drives, both set: their maxima add up.
        assert_eq!(
            page_files([r"C:\pagefile.sys 8192 8192", r"D:\pagefile.sys 4096 8192"]),
            PageFiles::Set { max_mb: 16384, fixed: false }
        );
        // One of two sized by Windows: the whole can grow.
        assert_eq!(page_files([r"C:\pagefile.sys 8192 8192", r"D:\pagefile.sys 0 0"]), PageFiles::Managed);
        // "No paging file": nothing to grow.
        assert_eq!(page_files(Vec::<&str>::new()), PageFiles::Set { max_mb: 0, fixed: true });
        assert_eq!(page_files(["", "   "]), PageFiles::Set { max_mb: 0, fixed: true });
    }

    /// larp-amd 4.7.3's rule: a set size, and RAM and page file together under 56 GB.
    #[test]
    fn short_only_with_a_set_size_under_56_gb() {
        let gb = |n: u64| n * 1024;
        let fixed = |mb: u64| PageFiles::Set { max_mb: mb, fixed: true };
        // 16 GB of RAM and a fixed 16 GB page file: 32 GB, short.
        assert!(short(gb(16), fixed(gb(16))));
        // 16 GB and no page file at all: short.
        assert!(short(gb(16), fixed(0)));
        // 32 GB and a fixed 24 GB: 56 GB, enough.
        assert!(!short(gb(32), fixed(gb(24))));
        // 64 GB of RAM, no page file: enough.
        assert!(!short(gb(64), fixed(0)));
        // A size Windows sets: never short, whatever the RAM.
        assert!(!short(gb(8), PageFiles::Managed));
        // A range: its maximum counts.
        assert!(short(gb(16), PageFiles::Set { max_mb: gb(32), fixed: false }));
        assert!(!short(gb(16), PageFiles::Set { max_mb: gb(40), fixed: false }));
    }

    /// The registry's `REG_MULTI_SZ`: strings ended by NULs, the list by one more.
    #[test]
    fn a_multi_string_value_is_split_at_its_nuls() {
        let units: Vec<u16> = "C:\\pagefile.sys 0 0\0D:\\pagefile.sys 4096 4096\0\0".encode_utf16().collect();
        assert_eq!(multi_sz(&units), [r"C:\pagefile.sys 0 0", r"D:\pagefile.sys 4096 4096"]);
        assert!(multi_sz(&[0, 0]).is_empty());
        assert!(multi_sz(&[]).is_empty());
    }

    #[test]
    fn the_page_files_are_said_in_words() {
        assert_eq!(describe(None), "not read");
        assert_eq!(describe(Some(PageFiles::Managed)), "sized by Windows (can grow)");
        assert_eq!(describe(Some(PageFiles::Set { max_mb: 0, fixed: true })), "none");
        assert_eq!(describe(Some(PageFiles::Set { max_mb: 16384, fixed: true })), "fixed size, 16384 MB in all");
        assert_eq!(describe(Some(PageFiles::Set { max_mb: 8192, fixed: false })), "size set, at most 8192 MB in all");
    }
}
