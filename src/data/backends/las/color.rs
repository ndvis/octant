//! Points coloured straight by their RGB: each value carries 8-bit `(r, g, b, a)` in an `f32`'s
//! bits, which `points.wgsl` reads back with `bitcast<u32>`.

use std::sync::Arc;

use super::attributes::LasField;
use super::header::LasHeaderInfo;

/// Packs 8-bit `(r, g, b, a)` into an `f32` bit pattern.
pub fn pack_rgba_bits(r: u8, g: u8, b: u8, a: u8) -> f32 {
    f32::from_bits(u32::from_le_bytes([r, g, b, a]))
}

pub fn is_direct_color_field(field: &LasField) -> bool {
    matches!(
        field,
        LasField::Rgb | LasField::RgbaIntensity | LasField::Red | LasField::Green | LasField::Blue
    )
}

/// One file's colour scaling, sampled once so every chunk of it looks alike: whether its RGB
/// is 16- or 8-bit, and its intensity's 2-98 % range (the alpha of RGBA (Intensity)).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorScale {
    pub rgb_max: f32,
    pub intensity: (f32, f32),
}

impl Default for ColorScale {
    fn default() -> Self {
        Self {
            rgb_max: 65_535.0,
            intensity: (0.0, 65_535.0),
        }
    }
}

impl ColorScale {
    /// The scale of sampled records: 8-bit RGB when every value fits in 8 bits (the default
    /// when there are none).
    pub fn sample<'a>(recs: impl Iterator<Item = &'a [u8]>, header: &LasHeaderInfo) -> Self {
        let layout = &header.layout;
        let (mut max_c, mut intensities) = (0u16, Vec::new());
        for rec in recs {
            let max_rec = layout.rgb(rec).unwrap_or([0; 3]).into_iter().max();
            max_c = max_c.max(max_rec.unwrap_or(0));
            intensities.push(f32::from(layout.intensity(rec)));
        }
        if intensities.is_empty() {
            return Self::default();
        }
        let intensity = crate::data::points::compute_percentile_range(
            std::iter::once(intensities.as_slice()),
            intensities.len(),
            0.02,
            0.98,
        );
        let fallback = Self::default();
        Self {
            rgb_max: if max_c > 255 { 65_535.0 } else { 255.0 },
            intensity: intensity.unwrap_or(fallback.intensity),
        }
    }
}

impl super::store::LasBlockStore {
    /// The file's colour scale, sampled once from the chunks `presence` samples (default
    /// 16-bit, full range, when they cannot be read).
    pub(super) fn color_scale(&self) -> ColorScale {
        *self.color_scale_cell().get_or_init(|| {
            let header = self.header();
            let Ok(nodes) = super::presence::sample_nodes(self) else {
                return ColorScale::default();
            };
            let raws: Vec<Arc<[u8]>> = (nodes.iter())
                .filter_map(|n| self.full_records(n).ok())
                .collect();
            let recs = (raws.iter())
                .filter_map(|raw| super::columns::records(raw, header).ok())
                .flat_map(|r| r.take(super::presence::SAMPLE_POINTS_PER_CHUNK));
            ColorScale::sample(recs, header)
        })
    }
}

/// RGB, RGBA (intensity stretched over `scale`, as alpha) or one of Red, Green and Blue of
/// `recs` as packed colours.
pub fn pack_direct_color(
    recs: std::slice::ChunksExact<'_, u8>,
    header: &LasHeaderInfo,
    field: &LasField,
    scale: ColorScale,
) -> Arc<[f32]> {
    let layout = &header.layout;
    let rgb: Vec<[u16; 3]> = (recs.clone())
        .map(|rec| layout.rgb(rec).unwrap_or([0; 3]))
        .collect();
    let denom = scale.rgb_max;
    // Saturating float-to-int cast of a value in 0..=255.
    let to_u8 = |v: u16| ((f32::from(v) / denom).clamp(0.0, 1.0) * 255.0).round() as u8;
    let alphas = match field {
        LasField::RgbaIntensity => intensity_alphas(recs, header, scale.intensity),
        _ => Vec::new(),
    };
    let packed = rgb.iter().enumerate().map(|(i, &[r, g, b])| match field {
        LasField::Red => pack_rgba_bits(to_u8(r), 0, 0, 255),
        LasField::Green => pack_rgba_bits(0, to_u8(g), 0, 255),
        LasField::Blue => pack_rgba_bits(0, 0, to_u8(b), 255),
        _ => {
            let a = alphas.get(i).copied().unwrap_or(255);
            pack_rgba_bits(to_u8(r), to_u8(g), to_u8(b), a)
        }
    });
    Arc::from(packed.collect::<Vec<f32>>())
}

/// Each record's intensity as an alpha, stretched over the file's `(lo, hi)`; a floor of
/// 16/255 keeps the faintest points visible.
fn intensity_alphas(
    recs: std::slice::ChunksExact<'_, u8>,
    header: &LasHeaderInfo,
    (lo, hi): (f32, f32),
) -> Vec<u8> {
    let layout = &header.layout;
    let span = (hi - lo).max(1.0);
    // Saturating float-to-int cast of a value in 16..=255.
    let alpha = |v: f32| (16.0 + ((v - lo) / span).clamp(0.0, 1.0) * 239.0).round() as u8;
    recs.map(|rec| alpha(f32::from(layout.intensity(rec))))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::backends::las::test_files::{MemSource, tiny_las12_format3};

    /// A format-3 record with only intensity and RGB set.
    fn record(len: usize, intensity: u16, rgb: [u16; 3]) -> Vec<u8> {
        let mut rec = vec![0u8; len];
        rec[12..14].copy_from_slice(&intensity.to_le_bytes());
        for (i, c) in rgb.iter().enumerate() {
            rec[28 + 2 * i..30 + 2 * i].copy_from_slice(&c.to_le_bytes());
        }
        rec
    }

    #[test]
    fn a_dark_chunk_of_a_16_bit_file_keeps_the_file_scale() {
        let header = LasHeaderInfo::read_from_source(&MemSource(tiny_las12_format3())).unwrap();
        let len = usize::from(header.point_record_length);
        let bright = record(len, 100, [60_000, 30_000, 0]);
        let dark = record(len, 50, [200, 100, 0]);
        let scale = ColorScale::sample([bright.as_slice(), dark.as_slice()].into_iter(), &header);
        assert_eq!(scale.rgb_max, 65_535.0);
        let packed = pack_direct_color(dark.chunks_exact(len), &header, &LasField::Rgb, scale);
        let [r, g, b, _] = packed[0].to_bits().to_le_bytes();
        assert_eq!((r, g, b), (1, 0, 0));
        let eight_bit = ColorScale::sample(std::iter::once(dark.as_slice()), &header);
        assert_eq!(eight_bit.rgb_max, 255.0);
    }
}
