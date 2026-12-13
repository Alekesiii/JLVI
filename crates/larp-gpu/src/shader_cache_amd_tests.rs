//! (JLVI 0.6, vodka-rdna.) The AMD code ported from vodka-rdna (`larp_shader::emit::amd`) is out
//! of the translator's identity on every host: the keys an NVIDIA or Intel card kept its
//! translations by are those of the base it was ported onto. Only tests compile this file; it is
//! no part of the identity.

use std::path::PathBuf;

use super::hash_source_normalized;

/// What the translation key takes of `source` on every host: neither the AMD code's lines nor
/// the loop budget's.
fn identity(hash: &mut blake3::Hasher, source: &str) {
    let source = larp_shader::emit::amd::identity_source(source);
    hash_source_normalized(hash, &larp_shader::emit::loop_budget::identity_source(&source));
}

/// The translator's identity without the AMD code's lines is the one of the sources at
/// `JLVI_AMD_IDENTITY_BASE` (a checkout of the base: JLVI 0.6, 12e39f1), the loop budget's
/// lines left out on both sides as the key does: every translation a host that is not AMD's
/// kept keeps its entry. Skipped without it.
#[test]
fn the_amd_code_keeps_the_translator_identity_of_its_base() {
    let Some(base) = std::env::var_os("JLVI_AMD_IDENTITY_BASE") else {
        return;
    };
    let base = PathBuf::from(base);
    let read = |path: PathBuf| std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let lib = read(base.join("crates/larp-shader/src/lib.rs"));
    let mut theirs = blake3::Hasher::new();
    let mut files = 0;
    for piece in lib.split("include_str!(\"").skip(1) {
        let path = piece.split('"').next().expect("a path");
        identity(&mut theirs, &read(base.join("crates/larp-shader/src").join(path)));
        files += 1;
    }
    assert_eq!(files, larp_shader::sources().len(), "the same files");
    identity(&mut theirs, &read(base.join("crates/larp-gpu/src/shader_cache.rs")));
    let mut ours = blake3::Hasher::new();
    for source in larp_shader::sources().iter().copied().chain([include_str!("shader_cache.rs")]) {
        identity(&mut ours, source);
    }
    assert_eq!(ours.finalize(), theirs.finalize(), "the translator's identity differs from {}'s", base.display());
}

/// This file's marked lines (the AMD key and this module) are in an AMD host's key, and out
/// of every host's identity.
#[test]
fn the_amd_key_lines_of_this_file_are_marked() {
    let own = larp_shader::emit::amd::marked_source(include_str!("shader_cache.rs"));
    assert!(own.contains("larp_shader::emit::amd::hash_key(hash"), "{own}");
    assert!(own.contains("amd::identity_source(source)"), "{own}");
    let kept = larp_shader::emit::amd::identity_source(include_str!("shader_cache.rs"));
    assert!(!kept.contains("emit::amd::"), "an AMD line is not marked");
}
