//! The list of sites a scan found in one executable, kept in the layer's
//! cache so that the next starts rewrite them without scanning again.
//!
//! One text file per executable, named by its SHA-256: a header line, the
//! executable's SHA-256 and BLAKE3, the layer's identity (the scan's rules and the
//! layer's own executable: a list made by another layer is made again), the
//! sites (offset, form, the instruction's bytes), the sites left (offset,
//! form, reason) and the scan's counts; then a line of counts and a BLAKE3
//! of everything before it. A list whose checksum, header, executable or
//! layer does not match is refused, and the scan made again; each site's
//! bytes are compared with the image's before anything is written anyway.

use std::fmt::Write as _;

use super::scan::{Kind, Reason, Scan, Site, Skip, Stats};

const MAGIC: &str = "jlvi-native-sites 1";

/// Why a saved list is not used.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Refusal {
    /// No list for this executable yet.
    Missing,
    /// Its checksum, its format or a line is wrong.
    Corrupt,
    /// It is another executable's.
    OtherExe,
    /// Another layer (or other scan rules) made it.
    OtherLayer,
}

impl Refusal {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Refusal::Missing => "missing",
            Refusal::Corrupt => "corrupt",
            Refusal::OtherExe => "other_exe",
            Refusal::OtherLayer => "other_layer",
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes
        .iter()
        .fold(String::with_capacity(2 * bytes.len()), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

/// An executable's identity: its SHA-256 (the list's key) and its BLAKE3.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ExeId {
    pub(crate) sha256: [u8; 32],
    pub(crate) blake3: [u8; 32],
}

/// The file's name for an executable.
pub(crate) fn file_name(exe_sha256: &[u8; 32]) -> String {
    format!("{}.sites", hex(exe_sha256))
}

/// The name of the key file that leads from an executable's BLAKE3 to its
/// list, and the key file's text and reading.
pub(crate) fn key_name(exe_blake3: &[u8; 32]) -> String {
    format!("{}.key", hex(exe_blake3))
}

pub(crate) fn key_text(exe_sha256: &[u8; 32]) -> String {
    format!("sha256 {}\n", hex(exe_sha256))
}

pub(crate) fn parse_key(text: &str) -> Option<[u8; 32]> {
    let hex = text.strip_prefix("sha256 ")?.strip_suffix('\n')?;
    unhex(hex)?.try_into().ok()
}

/// The text of the list of `scan`, for the executable `exe` and the layer
/// `layer`.
pub(crate) fn to_text(scan: &Scan, exe: &ExeId, layer: &[u8; 32]) -> String {
    let mut text = String::new();
    let _ = writeln!(text, "{MAGIC}");
    let _ = writeln!(text, "exe-sha256 {}", hex(&exe.sha256));
    let _ = writeln!(text, "exe-blake3 {}", hex(&exe.blake3));
    let _ = writeln!(text, "layer {}", hex(layer));
    for s in &scan.sites {
        let _ = writeln!(
            text,
            "site {:08x} {} {}",
            s.rva,
            s.kind.name(),
            hex(&s.bytes)
        );
    }
    for s in &scan.skipped {
        let _ = writeln!(
            text,
            "skip {:08x} {} {}",
            s.rva,
            s.kind.name(),
            s.reason.name()
        );
    }
    let st = &scan.stats;
    let _ = writeln!(
        text,
        "stats {} {} {} {} {} {} {}",
        st.functions, st.seeds, st.pointers, st.instructions, st.bytes, st.bad_runs, st.conflicts
    );
    let _ = writeln!(text, "end {} {}", scan.sites.len(), scan.skipped.len());
    let sum = blake3::hash(text.as_bytes());
    let _ = writeln!(text, "blake3 {}", sum.to_hex());
    text
}

/// The scan a list holds, if it is whole and made for this executable by
/// this layer.
pub(crate) fn parse(text: &str, exe: &ExeId, layer: &[u8; 32]) -> Result<Scan, Refusal> {
    let body_end = text.rfind("\nblake3 ").ok_or(Refusal::Corrupt)? + 1;
    let (body, sum_line) = text.split_at(body_end);
    let sum = sum_line
        .strip_prefix("blake3 ")
        .and_then(|s| s.strip_suffix('\n'))
        .ok_or(Refusal::Corrupt)?;
    if blake3::hash(body.as_bytes()).to_hex().as_str() != sum {
        return Err(Refusal::Corrupt);
    }
    let mut lines = body.lines();
    if lines.next() != Some(MAGIC) {
        return Err(Refusal::Corrupt);
    }
    let field = |line: Option<&str>, name: &str| -> Result<Vec<u8>, Refusal> {
        line.and_then(|l| l.strip_prefix(name))
            .and_then(|v| v.strip_prefix(' '))
            .and_then(unhex)
            .ok_or(Refusal::Corrupt)
    };
    if field(lines.next(), "exe-sha256")? != exe.sha256 {
        return Err(Refusal::OtherExe);
    }
    if field(lines.next(), "exe-blake3")? != exe.blake3 {
        return Err(Refusal::OtherExe);
    }
    if field(lines.next(), "layer")? != layer {
        return Err(Refusal::OtherLayer);
    }
    let mut scan = Scan::default();
    let mut ended = false;
    for line in lines {
        if ended {
            return Err(Refusal::Corrupt);
        }
        let words: Vec<&str> = line.split(' ').collect();
        let rva = |w: &str| u32::from_str_radix(w, 16).map_err(|_| Refusal::Corrupt);
        let kind = |w: &str| Kind::from_name(w).ok_or(Refusal::Corrupt);
        match words.as_slice() {
            ["site", at, k, bytes] => scan.sites.push(Site {
                rva: rva(at)?,
                kind: kind(k)?,
                bytes: unhex(bytes)
                    .filter(|b| !b.is_empty())
                    .ok_or(Refusal::Corrupt)?,
            }),
            ["skip", at, k, reason] => scan.skipped.push(Skip {
                rva: rva(at)?,
                kind: kind(k)?,
                reason: Reason::from_name(reason).ok_or(Refusal::Corrupt)?,
            }),
            ["stats", rest @ ..] if rest.len() == 7 => {
                let n: Vec<u64> = rest
                    .iter()
                    .map(|w| w.parse().map_err(|_| Refusal::Corrupt))
                    .collect::<Result<_, _>>()?;
                scan.stats = Stats {
                    functions: n[0] as u32,
                    seeds: n[1] as u32,
                    pointers: n[2] as u32,
                    instructions: n[3],
                    bytes: n[4],
                    bad_runs: n[5] as u32,
                    conflicts: n[6] as u32,
                };
            }
            ["end", sites, skips] => {
                let sites: usize = sites.parse().map_err(|_| Refusal::Corrupt)?;
                let skips: usize = skips.parse().map_err(|_| Refusal::Corrupt)?;
                if sites != scan.sites.len() || skips != scan.skipped.len() {
                    return Err(Refusal::Corrupt);
                }
                ended = true;
            }
            _ => return Err(Refusal::Corrupt),
        }
    }
    if !ended {
        return Err(Refusal::Corrupt);
    }
    // Each site once, in order: what a scan writes.
    if !scan.sites.windows(2).all(|w| w[0].rva < w[1].rva) {
        return Err(Refusal::Corrupt);
    }
    Ok(scan)
}
