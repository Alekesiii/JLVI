//! Samplers as the host describes them, from the console's sampler
//! description (`CreateSamplerX`), which names the hardware's sampler
//! fields. (Immediate samplers in shader code come decoded with the
//! translation.)

use std::sync::OnceLock;

use windows::Win32::Graphics::Direct3D12::*;

/// The fields both forms share.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Fields {
    /// Point 0, bilinear 1, anisotropic point 2, anisotropic bilinear 3.
    mag: u32,
    min: u32,
    /// None 0, point 1, linear 2.
    mip: u32,
    /// Plain 0, minimum 1, maximum 2.
    mode: u32,
    /// Host address modes.
    address: [u32; 3],
    anisotropy: u32,
    /// Host comparison function.
    compare: u32,
    min_lod: f32,
    max_lod: f32,
    bias: f32,
    border: [f32; 4],
}

impl Fields {
    fn host(&self) -> D3D12_SAMPLER_DESC {
        let linear = |f: u32| u32::from(f == 1 || f == 3);
        let aniso = self.mag >= 2 || self.min >= 2;
        // The console compares when the instruction says so, with the
        // sampler's function; the host needs a comparison sampler for that.
        // A sampler given a real test (less ... greater-or-equal) is one;
        // never, always and none are plain samplers.
        const LESS: u32 = 2;
        const GREATER_EQUAL: u32 = 7;
        let compares = (LESS..=GREATER_EQUAL).contains(&self.compare);
        let reduction = match self.mode {
            1 => 2,
            2 => 3,
            _ => u32::from(compares),
        };
        let filter = if aniso {
            0x55
        } else {
            linear(self.min) << 4 | linear(self.mag) << 2 | u32::from(self.mip == 2)
        };
        D3D12_SAMPLER_DESC {
            Filter: D3D12_FILTER((reduction << 7 | filter) as i32),
            AddressU: D3D12_TEXTURE_ADDRESS_MODE(self.address[0] as i32),
            AddressV: D3D12_TEXTURE_ADDRESS_MODE(self.address[1] as i32),
            AddressW: D3D12_TEXTURE_ADDRESS_MODE(self.address[2] as i32),
            // Tequila 94e3ef8: leave LARP_MIP_BIAS to the shared host policy.
            MipLODBias: self.bias,
            MaxAnisotropy: if aniso {
                raised(self.anisotropy.clamp(1, 16), true, anisotropy_floor())
            } else {
                1
            },
            ComparisonFunc: D3D12_COMPARISON_FUNC(self.compare.max(1) as i32),
            BorderColor: self.border,
            MinLOD: self.min_lod,
            // Without a mip filter the console samples mip 0 only.
            MaxLOD: if self.mip == 0 {
                self.min_lod
            } else {
                self.max_lod
            },
        }
    }
}

/// The console's sampler description (27 words): flags, magnification,
/// minification, mip and depth filters, filter mode, three address modes,
/// minimum and maximum LOD, LOD bias, secondary bias, anisotropy, its bias
/// and threshold, comparison, border color, then tuning words.
pub(crate) fn console(words: &[u32; 27]) -> D3D12_SAMPLER_DESC {
    let f = |i: usize| f32::from_bits(words[i]);
    Fields {
        mag: words[1],
        min: words[2],
        mip: words[3],
        mode: words[5],
        address: [words[6], words[7], words[8]],
        min_lod: f(9),
        max_lod: f(10),
        bias: title_bias(words, crate::perf_flags::secondary_bias()),
        anisotropy: words[13],
        compare: words[16],
        border: [f(17), f(18), f(19), f(20)],
    }
    .host()
}

/// (JLVI 0.6, vodka-rdna `abd7f39` by VGLALALA, from SousaTrashBin/larp
/// 6827d49, GPL-3.0-or-later.) The title's level bias as the host takes it:
/// word 11 as it is (JLVI 0.6.0's, bit for bit) unless `secondary`
/// (`LARP_SECONDARY_BIAS`, `crate::perf_flags::secondary_bias`): then words
/// 11 and 12 summed ([`level_bias`]).
fn title_bias(words: &[u32; 27], secondary: bool) -> f32 {
    let first = f32::from_bits(words[11]);
    if !secondary {
        return first;
    }
    let second = f32::from_bits(words[12]);
    let bias = level_bias(first, second);
    note_bias(first, second, bias);
    bias
}

/// Says each new pair of the title's two biases with what the host takes for
/// them (the first 16): the upscaler's is the second.
fn note_bias(first: f32, second: f32, bias: f32) {
    use std::sync::Mutex;
    static SEEN: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
    let key = (first.to_bits(), second.to_bits());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if seen.len() < 16 && !seen.contains(&key) {
        seen.push(key);
        tracing::info!(first, second, host = bias, "samplers: the title's level bias (its upscaler's is the second)");
    }
}

/// The host's level bias for the console description's two, its LOD bias
/// (word 11) and its secondary LOD bias (word 12): their sum, within what the
/// host takes. The console's sampler has both, each added to the computed
/// level; the second (signed 1.4) holds -2 to 1.9375, so a larger one stops
/// there as the hardware's field does. A word that is no number is no bias.
/// The second is where the title puts its upscaler's bias (-1.58 at two
/// thirds, -2 at half): left out, textures are sampled as the render size
/// would, not the output's.
fn level_bias(first: f32, second: f32) -> f32 {
    const SECOND: (f32, f32) = (-2.0, 31.0 / 16.0);
    let number = |v: f32| if v.is_finite() { v } else { 0.0 };
    let sum = number(first) + number(second).clamp(SECOND.0, SECOND.1);
    sum.clamp(D3D12_MIP_LOD_BIAS_MIN, D3D12_MIP_LOD_BIAS_MAX)
}

/// (JLVI 0.6, vodka-rdna `abd7f39`, from SousaTrashBin/larp a46b0a1.)
/// `LARP_ANISOTROPY=<2..16>`: samplers the title made anisotropic filter at
/// this level at least (the console build asks for 2x to 8x). Unset: 16 on an
/// AMD card (vodka-rdna's), the title's levels on any other (JLVI 0.6.0's);
/// `0`, `off` or another value: the title's levels. Read once, after the host
/// device is made (`crate::perf_flags::say_vodka_rdna`, before the static
/// samplers are primed). Changes static samplers, so root signatures: a blob
/// whose samplers it raises is named apart (`pipeline::samplers::places`), and
/// the variable is not runtime-only.
pub(crate) fn anisotropy_floor() -> Option<u32> {
    static FLOOR: OnceLock<Option<u32>> = OnceLock::new();
    *FLOOR.get_or_init(|| {
        let text = std::env::var("LARP_ANISOTROPY").ok();
        let floor = floor_of(text.as_deref(), larp_shader::emit::host_is_amd());
        tracing::info!(
            on = floor.is_some(),
            "stabilite : samplers anisotropes releves a {} (vodka-rdna abd7f39) : {} (LARP_ANISOTROPY, 16 sur AMD, \
             eteint ailleurs sauf 2 a 16)",
            floor.map_or("-".to_owned(), |n| format!("{n}x au moins")),
            if floor.is_some() { "ACTIVE" } else { "eteint" }
        );
        floor
    })
}

/// [`anisotropy_floor`]'s reading of the variable, on an AMD card or not.
fn floor_of(text: Option<&str>, amd: bool) -> Option<u32> {
    match text {
        None => amd.then_some(16),
        Some(text) => {
            let n: u32 = text.trim().trim_end_matches(['x', 'X']).parse().ok()?;
            (2..=16).contains(&n).then_some(n)
        }
    }
}

/// The level a sampler filters at on the host: the title's `level`, raised
/// to `floor` when the sampler is anisotropic and over 1.
pub(crate) fn raised(level: u32, anisotropic: bool, floor: Option<u32>) -> u32 {
    match floor {
        Some(n) if anisotropic && level > 1 => level.max(n).min(16),
        _ => level,
    }
}

#[cfg(test)]
mod tests {
    use super::console;

    // (JLVI 0.6, vodka-rdna abd7f39.) Off (a non-AMD card unset), word 11 bit
    // for bit and the title's levels: JLVI 0.6.0's samplers.
    #[test]
    fn samplers_keep_jlvis_bias_and_levels_unless_asked() {
        use super::{floor_of, level_bias, raised, title_bias};
        let mut words = [0u32; 27];
        for (first, second) in [(-0.0f32, -2.0f32), (0.5, -1.5), (f32::NAN, 1.0)] {
            words[11] = first.to_bits();
            words[12] = second.to_bits();
            assert_eq!(title_bias(&words, false).to_bits(), first.to_bits());
        }
        words[11] = 0.5f32.to_bits();
        words[12] = (-1.5f32).to_bits();
        assert_eq!(title_bias(&words, true), -1.0);
        assert_eq!(level_bias(0.0, -2.585), -2.0);
        assert_eq!(level_bias(0.0, 3.0), 1.9375);
        assert_eq!(level_bias(-15.0, -2.0), -16.0);
        assert_eq!(level_bias(f32::NAN, -2.0), -2.0);
        assert_eq!(floor_of(None, false), None);
        assert_eq!(floor_of(None, true), Some(16));
        assert_eq!(floor_of(Some(" 8x "), false), Some(8));
        for off in ["", "0", "1", "17", "on", "off", "-4"] {
            assert_eq!(floor_of(Some(off), true), None, "{off}");
        }
        assert_eq!(raised(4, true, None), 4);
        assert_eq!(raised(4, true, Some(16)), 16);
        assert_eq!(raised(16, true, Some(8)), 16);
        assert_eq!(raised(1, true, Some(16)), 1);
        assert_eq!(raised(4, false, Some(16)), 4);
    }

    #[test]
    fn console_passes_title_bias_to_the_shared_policy_unchanged() {
        let mut words = [0; 27];
        words[10] = 8.0f32.to_bits();
        for filters in [[1, 1, 2], [3, 3, 2], [0, 0, 1], [1, 1, 0]] {
            words[1..=3].copy_from_slice(&filters);
            for bias in [-1.5f32, -0.0, 0.5] {
                words[11] = bias.to_bits();
                assert_eq!(console(&words).MipLODBias.to_bits(), words[11]);
            }
        }
    }
}
