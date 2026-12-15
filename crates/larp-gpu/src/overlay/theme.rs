//! (JLVI, ui-jlvi) JLVI's own look for the overlay's panels: the colours of
//! its logo (`JLVI-publication/logo/jlvi-icone.svg`), a night sky from
//! deep indigo to violet, and a sunset from gold through orange to pink.
//!
//! Everything here only colours pixels the panels already had: no figure
//! of the performance panel, the settings menu or the pipelines' progress
//! is computed here, and nothing here is read by the translator or by the
//! pipelines' manifest (the overlay is drawn on the processor, no shader).
//!
//! - [`JLVI`]: the default palette (`LARP_OVERLAY_THEME` still picks the
//!   others, and `jlvi` this one).
//! - [`Band::Brand`](super::Band::Brand): a title row whose first span,
//!   the mark, is drawn twice the size in the sunset, cut by two thin
//!   lines like the logo's sun, on the night sky's gradient.
//! - A sunset stripe along every panel's top, a pink "horizon" line along
//!   its bottom, and a backdrop a shade lighter at the top than below.
//! - A meter part in the accent colour is drawn as the sunset along its
//!   track (the pipelines' progress bar).

use super::{Band, OverlayPalette, Panel, Row, Span, Tone, blend};
use crate::hostmem::Pool;

const NIGHT: [u8; 3] = [0x1a, 0x0b, 0x3d];
const DUSK: [u8; 3] = [0x5b, 0x1a, 0x6e];
const ROSE: [u8; 3] = [0xd2, 0x3a, 0x7a];
const PINK: [u8; 3] = [0xff, 0x4f, 0xa3];
const ORANGE: [u8; 3] = [0xff, 0x8a, 0x3d];
const GOLD: [u8; 3] = [0xff, 0xd3, 0x6b];

/// The palette the panels have unless `LARP_OVERLAY_THEME` asks for
/// another: dark night violet, white text, gold values, pink accent.
pub(super) const JLVI: OverlayPalette = OverlayPalette {
    bg: [0x10, 0x08, 0x22],
    bg_elevated: NIGHT,
    surface: [0x2a, 0x13, 0x52],
    surface_hover: [0x3a, 0x1c, 0x66],
    border: [0x3d, 0x1f, 0x66],
    border_strong: DUSK,
    fg: [0xff, 0xf4, 0xe8],
    fg_muted: [0xbb, 0xa6, 0xd6],
    fg_subtle: [0x84, 0x6f, 0xa3],
    accent: PINK,
    value: GOLD,
    ok: [0x5f, 0xe3, 0xd0],
    warn: [0xff, 0x6b, 0x5a],
    danger: [0xff, 0x3d, 0x6e],
};

/// The sunset at `t` (0 its top, gold; 1 its foot, deep rose).
pub(super) fn sunset(t: f32) -> [u8; 3] {
    const STOPS: [[u8; 3]; 4] = [GOLD, ORANGE, PINK, ROSE];
    let t = t.clamp(0.0, 1.0) * (STOPS.len() - 1) as f32;
    let i = (t as usize).min(STOPS.len() - 2);
    blend(STOPS[i], STOPS[i + 1], t - i as f32)
}

/// The panel's top stripe at `x` of `width`: the sunset, left to right.
pub(super) fn stripe(x: u32, width: u32) -> [u8; 3] {
    sunset(x as f32 / width.max(2).saturating_sub(1) as f32)
}

/// The line along the panel's bottom, the logo's pink horizon.
pub(super) fn horizon(p: &OverlayPalette) -> [u8; 3] {
    blend(p.bg, PINK, 0.55)
}

/// The backdrop at row `y` of `height`: `bg_elevated` at the top to `bg`.
pub(super) fn backdrop(p: &OverlayPalette, y: u32, height: u32) -> [u8; 3] {
    blend(p.bg_elevated, p.bg, y as f32 / height.max(2).saturating_sub(1) as f32)
}

/// A title row's band at `x` of `width`: the night sky, left to right.
pub(super) fn title_band(p: &OverlayPalette, x: u32, width: u32) -> [u8; 3] {
    blend(p.bg_elevated, p.border_strong, x as f32 / width.max(2).saturating_sub(1) as f32)
}

/// The line under a title row.
pub(super) fn title_rule(p: &OverlayPalette) -> [u8; 3] {
    blend(p.border_strong, PINK, 0.45)
}

/// Whether the glyph row at `v` (of a mark's glyph, `glyph_h` rows before
/// its scaling, the capitals' 14 above the baseline) is in one of the two
/// thin cuts across the mark's middle, clear of the letters' horizontal
/// strokes (at least one output row each from half scale on).
pub(super) fn cut(v: f32, glyph_h: u32) -> bool {
    let at = v * 18.0 / glyph_h as f32;
    (7.5..8.4).contains(&at) || (10.0..10.9).contains(&at)
}

/// `panel` with the JLVI mark above it: a [`Band::Brand`] row, the mark at
/// the left and `subtitle` at the right.
pub(crate) fn branded(mut panel: Panel, subtitle: &str) -> Panel {
    let width = subtitle.chars().count() as u16;
    let spans = vec![
        Span { column: 0, text: "JLVI".into(), tone: Tone::Heading },
        Span { column: panel.columns.saturating_sub(width), text: subtitle.into(), tone: Tone::Dim },
    ];
    panel.rows.insert(0, Row { band: Band::Brand, spans });
    panel
}

/// A memory pool's colour in the performance panel, set against the
/// night violet: each its own hue, none the accent (a meter part in the
/// accent is drawn as the sunset).
pub(crate) fn pool(pool: Pool) -> [u8; 3] {
    match pool {
        Pool::Streamed => ORANGE,
        Pool::Textures => [0xff, 0xc8, 0x57],
        Pool::Copies => [0x5f, 0xe3, 0xd0],
        Pool::FedHeap => [0x64, 0xb5, 0xff],
        Pool::Geometry => [0xb9, 0x8c, 0xff],
        Pool::RayTracing => [0xff, 0x5d, 0x73],
        Pool::Bind => [0x39, 0xc9, 0xa8],
        Pool::FrameGen => [0xf0, 0x6c, 0xc4],
        Pool::Sharpen => [0xa6, 0xf0, 0xc6],
        Pool::RayReconstruction => [0x8c, 0x96, 0xff],
        Pool::Upload => [0xd4, 0xf0, 0x6b],
        Pool::ReadBack => [0xe8, 0xb4, 0x8f],
        Pool::Diagnostics => [0xa8, 0x98, 0xc0],
        Pool::AliasPool => [0xff, 0xa8, 0x3d],
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Look, palette, raster};
    use super::*;

    const POOLS: [Pool; 14] = [
        Pool::Streamed,
        Pool::Textures,
        Pool::Copies,
        Pool::FedHeap,
        Pool::Geometry,
        Pool::RayTracing,
        Pool::Bind,
        Pool::FrameGen,
        Pool::Sharpen,
        Pool::RayReconstruction,
        Pool::Upload,
        Pool::ReadBack,
        Pool::Diagnostics,
        Pool::AliasPool,
    ];

    #[test]
    fn jlvi_is_the_default_palette_and_a_preset() {
        assert_eq!(*palette(), JLVI);
        assert_eq!(OverlayPalette::parse("jlvi"), JLVI);
        assert_eq!(OverlayPalette::parse("unknown"), JLVI);
        assert_eq!(OverlayPalette::parse("ember").value, OverlayPalette::EMBER.accent);
        assert_eq!(OverlayPalette::parse("jlvi;value=#102030").value, [0x10, 0x20, 0x30]);
    }

    #[test]
    fn pool_colours_are_distinct_and_never_the_accent_or_the_panel_tones() {
        for (i, a) in POOLS.iter().enumerate() {
            let c = pool(*a);
            assert_ne!(c, JLVI.accent, "{a:?}");
            assert_ne!(c, JLVI.surface_hover, "{a:?} is the unnamed memory's");
            assert_ne!(c, JLVI.border_strong, "{a:?} is the free space's");
            assert_ne!(c, JLVI.fg_subtle, "{a:?} is the smaller ones'");
            for b in &POOLS[i + 1..] {
                assert_ne!(c, pool(*b), "{a:?} and {b:?}");
            }
        }
    }

    #[test]
    fn the_sunset_runs_from_gold_to_rose() {
        assert_eq!(sunset(0.0), GOLD);
        assert_eq!(sunset(-1.0), GOLD);
        assert_eq!(sunset(1.0), ROSE);
        assert_eq!(sunset(2.0 / 3.0), PINK);
        assert_eq!(stripe(0, 100), GOLD);
        assert_eq!(stripe(99, 100), ROSE);
    }

    #[test]
    fn branded_panels_keep_their_rows_under_the_mark() {
        let rows = vec![Row { band: Band::Plain, spans: vec![] }; 3];
        let panel = branded(Panel { columns: 30, rows: rows.clone() }, "performance");
        assert_eq!(panel.rows.len(), 4);
        assert_eq!(&panel.rows[1..], &rows[..]);
        assert_eq!(panel.rows[0].band, Band::Brand);
        assert_eq!(panel.rows[0].spans[1].column + 11, 30);
    }

    #[test]
    fn a_brand_row_draws_its_mark_in_the_sunset_at_every_scale() {
        let panel = branded(Panel { columns: 30, rows: vec![] }, "performance");
        for scale in [0.5, 0.75, 1.0, 1.5, 2.0] {
            let look = Look::corner(scale);
            let image = raster(&panel, look);
            // Some pixel of the mark's top half is near gold, of its foot near rose.
            let warm = |c: [u8; 3]| c[0] > 0xe0 && c[1] > 0x90 && c[2] < 0x90;
            let rose = |c: [u8; 3]| c[0] > 0xc0 && c[1] < 0x70 && c[2] > 0x60;
            assert!(image.pixels.iter().any(|&c| warm(c)), "no gold at {scale}");
            assert!(image.pixels.iter().any(|&c| rose(c)), "no rose at {scale}");
            // The stripe across the top starts gold and ends rose.
            let row = look.px(1).max(1) as usize * image.width as usize;
            assert_eq!(image.pixels[row + look.px(1).max(1) as usize], stripe(look.px(1).max(1), image.width));
        }
    }

    #[test]
    fn an_accent_meter_is_the_sunset_and_other_parts_keep_their_colour() {
        let meter = |colour| Panel {
            columns: 20,
            rows: vec![Row { band: Band::Meter { parts: vec![(u16::MAX, colour)], mark: None, thick: 6 }, spans: vec![] }],
        };
        let look = Look::corner(1.0);
        let at = |image: &super::super::Picture, x: u32| image.pixels[((look.margin + 3) * image.width + x) as usize];
        let image = raster(&meter(JLVI.accent), look);
        let (left, right) = (at(&image, look.margin), at(&image, image.width - look.margin - 1));
        assert_eq!(left, GOLD);
        assert_ne!(left, right);
        let image = raster(&meter(pool(Pool::Copies)), look);
        assert_eq!(at(&image, look.margin), pool(Pool::Copies));
        assert_eq!(at(&image, image.width - look.margin - 1), pool(Pool::Copies));
    }

    /// A preview of the three panels with the figures of a real game's
    /// capture, drawn as in the game but without it: binary PPM files in
    /// the folder `JLVI_APERCU` names, at 1080p and 4K scales. Run by hand:
    /// `JLVI_APERCU=<folder> cargo test -p larp-gpu --lib apercu -- --ignored`.
    #[test]
    #[ignore = "writes files; run by hand for a preview"]
    fn apercu() {
        let Some(dir) = std::env::var_os("JLVI_APERCU") else { return };
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        let save = |name: &str, image: super::super::Picture| {
            let mut out = format!("P6\n{} {}\n255\n", image.width, image.height).into_bytes();
            out.extend(image.pixels.iter().flatten());
            std::fs::write(dir.join(format!("{name}.ppm")), out).unwrap();
        };
        let span = |column: u16, text: &str, tone: Tone| Span { column, text: text.into(), tone };
        let row = |band: Band, spans: Vec<Span>| Row { band, spans };
        // The performance panel (`perf::panel`'s rows, 30 columns).
        const C: u16 = 30;
        let right = |text: &str, tone: Tone| span(C - text.len() as u16, text, tone);
        let line = |label: &str, value: &str, tone: Tone| row(Band::Plain, vec![span(0, label, Tone::Dim), right(value, tone)]);
        let mut rows = vec![row(
            Band::Head,
            vec![
                span(0, "26", Tone::Heading),
                span(5, "(51)", Tone::Rgb(JLVI.ok)),
                span(10, "fps", Tone::Dim),
                right("39.2 ms", Tone::Value),
            ],
        )];
        rows.push(line("Render", "1280x720 > 1920x1080", Tone::Value));
        let bars = (0..120u32)
            .map(|i| {
                let ms = 36.0 + ((i * 37 % 11) as f32) - if i % 23 == 0 { -30.0 } else { 0.0 };
                ((ms / 74.9 * 255.0) as u8, if ms > 55.0 { Tone::Fixed } else { Tone::Value })
            })
            .collect();
        rows.push(row(Band::Bars(bars), vec![]));
        rows.push(line("1% low", " 16 fps   63.6 ms", Tone::Value));
        rows.push(line("0.1% low", " 14 fps   73.7 ms", Tone::Value));
        rows.push(line("longest", " 13 fps   74.9 ms", Tone::Dim));
        rows.push(line("GPU", "83%  0 MB/frame", Tone::Value));
        rows.push(line("CPU", "84%  PC 99%", Tone::Fixed));
        rows.push(line("busiest thread", "61%", Tone::Value));
        rows.push(line("RAM", "9.7 GB", Tone::Value));
        rows.push(line("VRAM", "used 5.8  target 6.4 GB", Tone::Value));
        rows.push(line("DXGI budget", "6.6 GB", Tone::Value));
        let gb = 6.6f32;
        let share = |mb: f32| (mb / 1024.0 / gb * 65535.0) as u16;
        let pools: [(&str, f32, Option<Pool>); 12] = [
            ("streamed textures", 1024.0, Some(Pool::Streamed)),
            ("named by no pool", 914.0, None),
            ("title memory copies", 902.0, Some(Pool::Copies)),
            ("texture objects", 817.0, Some(Pool::Textures)),
            ("heaps' free space", 687.0, Some(Pool::Diagnostics)),
            ("geometry pieces", 596.0, Some(Pool::Geometry)),
            ("alias pool, shared", 415.0, Some(Pool::AliasPool)),
            ("ray tracing", 192.0, Some(Pool::RayTracing)),
            ("fed graphics heap", 174.0, Some(Pool::FedHeap)),
            ("bind scratch, tables", 151.0, Some(Pool::Bind)),
            ("the smaller ones", 78.0, Some(Pool::Upload)),
            ("", 0.0, None),
        ];
        let colour = |name: &str, p: Option<Pool>| match (name, p) {
            ("heaps' free space", _) => JLVI.border_strong,
            ("the smaller ones", _) => JLVI.fg_subtle,
            (_, Some(p)) => pool(p),
            (_, None) => JLVI.surface_hover,
        };
        let pools: Vec<_> = pools.into_iter().filter(|p| !p.0.is_empty()).collect();
        let stacked = pools.iter().map(|&(n, mb, p)| (share(mb), colour(n, p))).collect();
        rows.push(row(Band::Meter { parts: stacked, mark: Some(share(6.6 * 1024.0)), thick: 4 }, vec![]));
        for &(name, mb, p) in &pools {
            let c = colour(name, p);
            let tone = if c == JLVI.surface_hover { Tone::Dim } else { Tone::Rgb(c) };
            let size = if mb >= 1024.0 { format!("{:.1} GB", mb / 1024.0) } else { format!("{mb:.0} MB") };
            rows.push(row(Band::Plain, vec![span(0, name, tone), right(&size, Tone::Text)]));
            rows.push(row(Band::Meter { parts: vec![(share(mb), c)], mark: None, thick: 2 }, vec![]));
        }
        rows.push(line("shared", "1.1 / 15.2 GB", Tone::Value));
        rows.push(line("pipelines", "17545", Tone::Value));
        let f9 = branded(Panel { columns: C, rows }, "performance");
        // The pipelines' banner (`pipeline::make::progress_panel`, 42 columns).
        let count = "2638 / 83489";
        let banner = Panel {
            columns: 42,
            rows: vec![
                row(
                    Band::Brand,
                    vec![
                        span(0, "JLVI", Tone::Heading),
                        span(9, "Preparing shaders", Tone::Heading),
                        span(42 - count.len() as u16, count, Tone::Value),
                    ],
                ),
                row(
                    Band::Meter { parts: vec![((2638u64 * 65535 / 83489) as u16, JLVI.accent)], mark: None, thick: 6 },
                    vec![],
                ),
            ],
        };
        // The settings menu (`larp_hle::settings::menu`'s layout, 76 columns).
        let mut rows = vec![row(
            Band::Brand,
            vec![
                span(1, "JLVI", Tone::Heading),
                span(11, "Settings", Tone::Heading),
                span(42, "[Picture]", Tone::Value),
                span(52, " Untested ", Tone::Dim),
                span(63, " Controls ", Tone::Dim),
            ],
        )];
        rows.push(row(Band::Plain, vec![span(1, "Read in the title's code.", Tone::Dim), span(66, "3/9", Tone::Dim)]));
        rows.push(row(Band::Rule, vec![]));
        let options = [
            ("Upscaler", "DLSS", "now", Tone::Now),
            ("Upscaler scale", "67%", "now, resets", Tone::Now),
            ("Frame generation", "Off", "now", Tone::Now),
            ("Frame rate cap", "60", "now", Tone::Now),
            ("Sharpening", "0.20", "now", Tone::Now),
            ("Texture detail", "High", "next start", Tone::Later),
            ("Vignette", "On", "next start", Tone::Later),
            ("Depth of field", "On", "next start", Tone::Later),
            ("Heat haze", "On", "next start", Tone::Later),
        ];
        for (i, (label, value, when, tone)) in options.iter().enumerate() {
            let selected = i == 2;
            let label_tone = if selected { Tone::Heading } else { Tone::Text };
            let band = if selected { Band::Selected } else { Band::Plain };
            rows.push(row(band, vec![span(2, label, label_tone), span(34, value, Tone::Value), span(60, when, *tone)]));
        }
        rows.extend(std::iter::repeat_n(row(Band::Plain, vec![]), 14 - options.len()));
        rows.push(row(Band::Rule, vec![]));
        rows.push(row(Band::Plain, vec![span(1, "Generates frames between the title's own (DLSS 4). Needs an RTX", Tone::Text)]));
        rows.push(row(Band::Plain, vec![span(1, "40 series card or newer.", Tone::Text)]));
        rows.push(row(Band::Plain, vec![span(1, "Takes effect at once.", Tone::Now)]));
        rows.push(row(Band::Plain, vec![]));
        rows.push(row(Band::Plain, vec![span(1, "Frame generation: off", Tone::Later)]));
        rows.push(row(Band::Rule, vec![]));
        let hints = "Up/Down move   Left/Right page   A/Enter change   B/Esc close   F10 hide";
        rows.push(row(Band::Plain, vec![span(1, hints, Tone::Dim)]));
        let menu = Panel { columns: 76, rows };
        for (suffix, corner, whole) in [("1080p", 0.75, 1), ("4k", 1.5, 2)] {
            save(&format!("f9-{suffix}"), raster(&f9, Look::corner(corner)));
            save(&format!("bandeau-{suffix}"), raster(&banner, Look::corner(corner)));
            save(&format!("f10-{suffix}"), raster(&menu, Look::menu(whole)));
        }
    }
}
