//! Release guard for v0.7.2 (eeb86ae): the cache's disk formats.
//! (JLVI 0.6.2) Only `disk_formats` is kept. vodka's other checks pinned the digests of
//! vodka's own translator, pipeline key inputs and replacement shaders, so that a v0.7.2
//! cache is reused without a rebuild; JLVI's translator and replacements differ by design,
//! and a JLVI release starts from a new cache.

const SHADER: &str = include_str!("../src/shader_cache.rs");
const MANIFEST: &str = include_str!("../src/pipeline/manifest.rs");
const BLOBS: &str = include_str!("../src/pipeline/blobs.rs");
const CREATED: &str = include_str!("../src/pipeline/created.rs");
const SAMPLERS: &str = include_str!("../src/pipeline/samplers.rs");
const HOST: &str = include_str!("../src/pipeline/host.rs");

#[test]
fn disk_formats() {
    for (source, declaration) in [
        (SHADER, r#"const MAGIC: &[u8; 4] = b"VSH5";"#),
        (SHADER, "CacheKey::for_version(id, 2, &input)"),
        (
            MANIFEST,
            r#"const FILE_PREFIX: &str = "warm-manifest-v2-";"#,
        ),
        (MANIFEST, r#"const MAGIC: &[u8; 8] = b"VICMAN02";"#),
        (MANIFEST, r#"const VERSION: &[u8] = b"warm-manifest-v2";"#),
        (MANIFEST, "const IDENTITY: usize = 32;"),
        (MANIFEST, "const HEADER: usize = MAGIC.len() + IDENTITY;"),
        (MANIFEST, "const RECORD: usize = 32;"),
        (BLOBS, r#"const TAG: &[u8; 8] = b"VICBLOB1";"#),
        (BLOBS, "const HEADER: usize = 8 + 8 + 16;"),
        (CREATED, r#"const TAG: &[u8; 8] = b"VICPSOS1";"#),
        (CREATED, r#"const SHADERS_TAG: &[u8; 8] = b"VICPSHD1";"#),
        (
            CREATED,
            r#"const STAGES: [&str; 8] = ["vertex", "pixel", "domain", "hull", "geometry", "compute", "amplification", "mesh"];"#,
        ),
        (SAMPLERS, "const GENERATION: u32 = 1;"),
        (
            HOST,
            "Version: windows::Win32::Graphics::Direct3D12::D3D_ROOT_SIGNATURE_VERSION_1_1,",
        ),
    ] {
        assert!(
            source.lines().any(|line| line.trim() == declaration),
            "changed v0.7.2 declaration: {declaration}"
        );
    }
    let key = larp_pipeline::CacheKey::for_version("shader.dxil", 2, b"v072");
    assert_eq!(
        key.to_hex(),
        "0c0ea0fe3bb6cd93cb1ae92edfbc83b044a9e31106b0912894c3b327ae465a83"
    );
}
