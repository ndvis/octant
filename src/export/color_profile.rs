//! Optional Display P3 color profile metadata for exported figures.
//!
//! Exports default to untagged sRGB so saved files match the on-screen
//! framebuffer. When enabled, [`ExportColorProfile`] embeds Display P3
//! primaries and a configurable power-law gamma via an ICC v2 profile
//! (PNG, SVG, JPEG, WebP) or a `/CalRGB` color space (PDF).

const DEFAULT_DISPLAY_P3_GAMMA: f32 = 2.2;
/// Minimum supported gamma value for Display P3 export tagging.
pub const MIN_DISPLAY_P3_GAMMA: f32 = 1.8;
/// Maximum supported gamma value for Display P3 export tagging.
pub const MAX_DISPLAY_P3_GAMMA: f32 = 2.6;

/// Color profile configuration applied when encoding an exported figure.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct ExportColorProfile {
    pub display_p3: bool,
    pub gamma: f32,
}

impl Default for ExportColorProfile {
    fn default() -> Self {
        Self {
            display_p3: false,
            gamma: DEFAULT_DISPLAY_P3_GAMMA,
        }
    }
}

impl ExportColorProfile {
    /// Clamped gamma value when Display P3 tagging is enabled, or `None` for sRGB.
    pub fn display_p3_gamma(self) -> Option<f32> {
        self.display_p3.then(|| clamp_gamma(self.gamma))
    }
}

fn clamp_gamma(gamma: f32) -> f32 {
    if !gamma.is_finite() {
        return DEFAULT_DISPLAY_P3_GAMMA;
    }
    gamma.clamp(MIN_DISPLAY_P3_GAMMA, MAX_DISPLAY_P3_GAMMA)
}

/// PDF `/CalRGB` color space entry matching Display P3 (D65) with power-law `gamma`.
pub(crate) fn pdf_cal_rgb_color_space(gamma: f32) -> String {
    let g = clamp_gamma(gamma);
    format!(
        "[/CalRGB << /WhitePoint [0.950456 1.0 1.089058] /Gamma [{g:.4} {g:.4} {g:.4}] /Matrix [0.486571 0.228975 0.0 0.265668 0.691739 0.045113 0.198217 0.079287 1.043944] >>]"
    )
}

/// Builds a minimal ICC v2.4 RGB display profile with Display P3 primaries
/// (Bradford-adapted to D50 PCS) and a power-law `curv` TRC for `gamma`.
pub(crate) fn display_p3_icc_profile(gamma: f32) -> Vec<u8> {
    const D50: [i32; 3] = [0x0000_F6D6, 0x0001_0000, 0x0000_D32D];
    const XYZ_TAGS: [([u8; 4], [i32; 3]); 4] = [
        (*b"wtpt", D50),
        (*b"rXYZ", [0x0000_83DF, 0x0000_3DBF, -0x0000_0045]),
        (*b"gXYZ", [0x0000_4ABF, 0x0000_B137, 0x0000_0AB9]),
        (*b"bXYZ", [0x0000_2838, 0x0000_110B, 0x0000_C8B9]),
    ];
    const TAG_COUNT: u32 = 9;
    let table_end = 128 + 4 + (TAG_COUNT as usize) * 12;

    let mut desc = [0u8; 101];
    desc[0..4].copy_from_slice(b"desc");
    desc[8..12].copy_from_slice(&11u32.to_be_bytes());
    desc[12..23].copy_from_slice(b"Display P3\0");

    let mut entries = Vec::with_capacity(TAG_COUNT as usize);
    let mut body = Vec::new();
    let mut push = |sig: [u8; 4], data: &[u8]| {
        let loc = ((table_end + body.len()) as u32, data.len() as u32);
        entries.push((sig, loc.0, loc.1));
        body.extend_from_slice(data);
        body.resize(body.len().next_multiple_of(4), 0);
        loc
    };

    push(*b"desc", &desc);
    push(*b"cprt", b"text\0\0\0\0CC0\0");
    for (sig, xyz) in XYZ_TAGS {
        push(sig, &xyz_tag(xyz));
    }
    let trc_loc = push(*b"rTRC", &curv_tag(gamma));
    entries.push((*b"gTRC", trc_loc.0, trc_loc.1));
    entries.push((*b"bTRC", trc_loc.0, trc_loc.1));

    let mut out = icc_header((table_end + body.len()) as u32, D50);
    out.extend_from_slice(&TAG_COUNT.to_be_bytes());
    for (sig, offset, len) in entries {
        out.extend_from_slice(&sig);
        out.extend_from_slice(&offset.to_be_bytes());
        out.extend_from_slice(&len.to_be_bytes());
    }
    out.extend_from_slice(&body);
    out
}

fn xyz_tag(xyz: [i32; 3]) -> [u8; 20] {
    let mut buf = [0u8; 20];
    buf[0..4].copy_from_slice(b"XYZ ");
    for (i, v) in xyz.into_iter().enumerate() {
        buf[8 + i * 4..12 + i * 4].copy_from_slice(&v.to_be_bytes());
    }
    buf
}

fn curv_tag(gamma: f32) -> [u8; 14] {
    let fixed = (f64::from(clamp_gamma(gamma)) * 256.0)
        .round()
        .clamp(1.0, 65535.0) as u16;
    let mut buf = [0u8; 14];
    buf[0..4].copy_from_slice(b"curv");
    buf[8..12].copy_from_slice(&1u32.to_be_bytes());
    buf[12..14].copy_from_slice(&fixed.to_be_bytes());
    buf
}

fn icc_header(total_size: u32, d50: [i32; 3]) -> Vec<u8> {
    let mut hdr = vec![0u8; 128];
    hdr[0..4].copy_from_slice(&total_size.to_be_bytes());
    hdr[8..12].copy_from_slice(&0x0240_0000u32.to_be_bytes()); // ICC v2.4.0
    hdr[12..24].copy_from_slice(b"mntrRGB XYZ ");
    hdr[24..30].copy_from_slice(&[0x07, 0xEA, 0x00, 0x01, 0x00, 0x01]); // 2026-01-01
    hdr[36..44].copy_from_slice(b"acspAPPL");
    for (i, v) in d50.into_iter().enumerate() {
        hdr[68 + i * 4..72 + i * 4].copy_from_slice(&v.to_be_bytes());
    }
    hdr
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icc_profile_structure_and_gamma_are_exact() {
        let icc = display_p3_icc_profile(2.2);
        assert_eq!(icc.len(), 452);
        assert_eq!(u32::from_be_bytes([icc[0], icc[1], icc[2], icc[3]]), 452);
        assert_eq!(&icc[12..24], b"mntrRGB XYZ ");
        assert_eq!(&icc[36..44], b"acspAPPL");
        assert_eq!(
            u32::from_be_bytes([icc[128], icc[129], icc[130], icc[131]]),
            9
        );
        // All 9 tag offsets are 4-byte aligned, and rTRC/gTRC/bTRC share the same curv tag.
        let mut trc_locs = Vec::new();
        for i in 0..9 {
            let base = 132 + i * 12;
            let sig = &icc[base..base + 4];
            let off = u32::from_be_bytes(icc[base + 4..base + 8].try_into().unwrap()) as usize;
            let len = u32::from_be_bytes(icc[base + 8..base + 12].try_into().unwrap()) as usize;
            assert_eq!(off % 4, 0);
            assert!(off + len <= icc.len());
            if matches!(sig, b"rTRC" | b"gTRC" | b"bTRC") {
                trc_locs.push((off, len));
            }
        }
        assert_eq!(trc_locs.len(), 3);
        assert_eq!(trc_locs[0], trc_locs[1]);
        assert_eq!(trc_locs[1], trc_locs[2]);
        // Gamma 2.2 in u8Fixed8Number: round(2.2 * 256) = 563 = 0x0233
        let (trc_off, trc_len) = trc_locs[0];
        assert_eq!(trc_len, 14);
        assert_eq!(&icc[trc_off..trc_off + 4], b"curv");
        assert_eq!(&icc[trc_off + 8..trc_off + 14], &[0, 0, 0, 1, 0x02, 0x33]);
    }

    #[test]
    fn pdf_cal_rgb_and_gamma_clamping_are_exact() {
        assert_eq!(
            pdf_cal_rgb_color_space(2.2),
            "[/CalRGB << /WhitePoint [0.950456 1.0 1.089058] /Gamma [2.2000 2.2000 2.2000] /Matrix [0.486571 0.228975 0.0 0.265668 0.691739 0.045113 0.198217 0.079287 1.043944] >>]"
        );
        assert_eq!(clamp_gamma(f32::NAN), DEFAULT_DISPLAY_P3_GAMMA);
        assert_eq!(clamp_gamma(f32::INFINITY), DEFAULT_DISPLAY_P3_GAMMA);
        assert_eq!(clamp_gamma(f32::NEG_INFINITY), DEFAULT_DISPLAY_P3_GAMMA);
        assert_eq!(clamp_gamma(0.5), MIN_DISPLAY_P3_GAMMA);
        assert_eq!(clamp_gamma(5.0), MAX_DISPLAY_P3_GAMMA);
    }

    #[test]
    fn color_profile_deserializes_partial_json_with_defaults() {
        let partial: ExportColorProfile = serde_json::from_str(r#"{"display_p3": true}"#).unwrap();
        assert_eq!(
            partial,
            ExportColorProfile {
                display_p3: true,
                gamma: DEFAULT_DISPLAY_P3_GAMMA,
            }
        );
        let empty: ExportColorProfile = serde_json::from_str("{}").unwrap();
        assert_eq!(empty, ExportColorProfile::default());
    }
}
