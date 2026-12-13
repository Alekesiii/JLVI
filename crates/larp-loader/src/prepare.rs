//! Turns a title's image into something the Windows loader maps but does
//! not run. Pure byte manipulation, so it is testable on any host.

use larp_pe::layout::{self, dir, dll_flags, file_flags};
use larp_pe::{ImageInfo, PeError};

#[derive(Debug, thiserror::Error)]
pub enum PrepareError {
    #[error(transparent)]
    Pe(#[from] PeError),
    #[error("cannot patch image: {0}")]
    Patch(&'static str),
}

/// A patched copy of an image plus everything we need from the original.
#[derive(Debug, Clone)]
pub struct PreparedImage {
    /// Parsed from the *original* bytes: imports, TLS callbacks and entry
    /// point as the title expects them.
    pub info: ImageInfo,
    /// The patched bytes to hand to the Windows loader.
    pub bytes: Vec<u8>,
    /// BLAKE3 of the original bytes: identifies the exact build.
    pub original_hash: blake3::Hash,
    /// The bytes of the original that `bytes` changed, by offset (sorted,
    /// one per offset): with them the original's SHA-256 is computed only
    /// when asked for ([`PreparedImage::original_sha256`]), with no second
    /// copy of the image kept.
    original_bytes: Vec<(usize, u8)>,
}

impl PreparedImage {
    /// File name for the patched copy, unique per original build.
    pub fn file_name(&self) -> String {
        format!("larp-image-{}.dll", &self.original_hash.to_hex()[..16])
    }

    /// SHA-256 of the original file (JLVI: the key of the list of sites the
    /// loader rewrites at load, `console_insn::eager`): `bytes` with the
    /// original's bytes put back where [`prepare`] changed them.
    pub fn original_sha256(&self) -> [u8; 32] {
        use sha2::Digest;
        let mut hash = sha2::Sha256::new();
        let mut at = 0;
        for &(offset, byte) in &self.original_bytes {
            hash.update(self.bytes.get(at..offset).unwrap_or(&[]));
            hash.update([byte]);
            at = offset + 1;
        }
        hash.update(self.bytes.get(at..).unwrap_or(&[]));
        hash.finalize().into()
    }
}

/// The copy being patched, and the ranges written in it.
struct Copy {
    bytes: Vec<u8>,
    touched: Vec<(usize, usize)>,
}

/// Produces the patched copy. The changes are:
///
/// * `IMAGE_FILE_DLL` set, entry point cleared: the OS maps it like a DLL
///   and calls nothing;
/// * import directory points to its empty terminator and the bound-import
///   directory is cleared: we bind the original slots using `info.imports`;
/// * TLS callback pointer cleared: the OS still allocates static TLS for
///   the image, but callbacks only run when we call them (after binding);
///   its base relocation is made a no-op so the 0 survives a rebase;
/// * `FORCE_INTEGRITY` cleared, checksum zeroed: the copy is unsigned.
pub fn prepare(original: &[u8]) -> Result<PreparedImage, PrepareError> {
    let info = ImageInfo::parse(original)?;
    let mut copy = Copy {
        bytes: original.to_vec(),
        touched: Vec::new(),
    };

    let fh = layout::file_header_offset(&copy.bytes).ok_or(PrepareError::Patch("no file header"))?;
    let opt =
        layout::optional_header_offset(&copy.bytes).ok_or(PrepareError::Patch("no optional header"))?;

    let characteristics = info.characteristics | file_flags::DLL;
    write_u16(
        &mut copy,
        fh + layout::FILE_HEADER_CHARACTERISTICS,
        characteristics,
    )?;
    write_u32(&mut copy, opt + layout::OPT_ADDRESS_OF_ENTRY_POINT, 0)?;
    write_u32(&mut copy, opt + layout::OPT_CHECKSUM, 0)?;
    let dll_characteristics = info.dll_characteristics & !dll_flags::FORCE_INTEGRITY;
    write_u16(
        &mut copy,
        opt + layout::OPT_DLL_CHARACTERISTICS,
        dll_characteristics,
    )?;

    // Windows 10 assigns static TLS to the prepared DLL when its empty
    // import table is present. The parser has already walked one descriptor
    // per module up to the null terminator, regardless of the recorded Size.
    if let Some(at) = layout::data_directory_offset(&copy.bytes, dir::IMPORT) {
        let rva = layout::read_u32(&copy.bytes, at).ok_or(PrepareError::Patch("no import RVA"))?;
        if rva != 0 {
            let terminator = u32::try_from(info.imports.len())
                .ok()
                .and_then(|count| count.checked_mul(IMPORT_DESCRIPTOR_SIZE))
                .and_then(|offset| rva.checked_add(offset))
                .ok_or(PrepareError::Patch("import terminator RVA overflow"))?;
            write_u32(&mut copy, at, terminator)?;
            write_u32(&mut copy, at + 4, IMPORT_DESCRIPTOR_SIZE)?;
        }
    }
    if let Some(at) = layout::data_directory_offset(&copy.bytes, dir::BOUND_IMPORT) {
        write(&mut copy, at, &[0; layout::DATA_DIRECTORY_SIZE])?;
    }

    if let Some(tls) = &info.tls
        && tls.callbacks_va != 0
    {
        let at = info
            .rva_to_file_offset(tls.directory_rva)
            .ok_or(PrepareError::Patch("TLS directory is not file-backed"))?;
        write_u64(
            &mut copy,
            at as usize + layout::TLS64_ADDRESS_OF_CALLBACKS,
            0,
        )?;
        // The field's base relocation would turn the 0 into `delta` whenever
        // the loader maps the copy away from its preferred base (Wine always
        // does for DYNAMIC_BASE images), and the loader then reads callbacks
        // from there. Make that entry a no-op.
        let field_rva = tls.directory_rva + layout::TLS64_ADDRESS_OF_CALLBACKS as u32;
        for (entry, target) in dir64_relocations(&copy.bytes, &info) {
            if target == field_rva {
                write_u16(&mut copy, entry, 0)?; // IMAGE_REL_BASED_ABSOLUTE
            }
        }
    }

    let mut original_bytes: Vec<(usize, u8)> = copy
        .touched
        .iter()
        .flat_map(|&(at, len)| at..at + len)
        .filter_map(|at| {
            let was = *original.get(at)?;
            (copy.bytes.get(at) != Some(&was)).then_some((at, was))
        })
        .collect();
    original_bytes.sort_unstable();
    original_bytes.dedup_by_key(|&mut (at, _)| at);
    Ok(PreparedImage {
        info,
        bytes: copy.bytes,
        original_hash: blake3::hash(original),
        original_bytes,
    })
}

/// Size of an IMAGE_IMPORT_DESCRIPTOR in the PE file.
const IMPORT_DESCRIPTOR_SIZE: u32 = 20;

/// Every `IMAGE_REL_BASED_DIR64` base relocation: (file offset of its entry,
/// RVA it patches). Empty if the image has no readable relocation table.
fn dir64_relocations(bytes: &[u8], info: &ImageInfo) -> Vec<(usize, u32)> {
    const DIR64: u16 = 10;
    let mut out = Vec::new();
    let Some(d) = layout::data_directory_offset(bytes, dir::BASERELOC) else {
        return out;
    };
    let (Some(rva), Some(size)) = (layout::read_u32(bytes, d), layout::read_u32(bytes, d + 4))
    else {
        return out;
    };
    let Some(start) = info.rva_to_file_offset(rva).filter(|_| size != 0) else {
        return out;
    };
    let (mut at, end) = (start as usize, start as usize + size as usize);
    while at + 8 <= end {
        let (Some(page), Some(block)) =
            (layout::read_u32(bytes, at), layout::read_u32(bytes, at + 4))
        else {
            break;
        };
        let block = block as usize;
        if block < 8 || at + block > end {
            break;
        }
        for entry in (at + 8..at + block).step_by(2) {
            let Some(e) = bytes.get(entry..entry + 2) else {
                break;
            };
            let e = u16::from_le_bytes([e[0], e[1]]);
            if e >> 12 == DIR64 {
                out.push((entry, page + u32::from(e & 0xFFF)));
            }
        }
        at += block;
    }
    out
}

fn write_u16(copy: &mut Copy, at: usize, v: u16) -> Result<(), PrepareError> {
    write(copy, at, &v.to_le_bytes())
}
fn write_u32(copy: &mut Copy, at: usize, v: u32) -> Result<(), PrepareError> {
    write(copy, at, &v.to_le_bytes())
}
fn write_u64(copy: &mut Copy, at: usize, v: u64) -> Result<(), PrepareError> {
    write(copy, at, &v.to_le_bytes())
}
fn write(copy: &mut Copy, at: usize, v: &[u8]) -> Result<(), PrepareError> {
    copy.bytes
        .get_mut(at..at + v.len())
        .ok_or(PrepareError::Patch("header field outside of file"))?
        .copy_from_slice(v);
    copy.touched.push((at, v.len()));
    Ok(())
}
