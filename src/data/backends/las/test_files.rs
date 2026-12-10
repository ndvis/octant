//! Synthetic minimal LAS/LAZ byte builders for unit tests (no external files needed).

use hdf5_pure::{FormatError, Source};

use crate::data::backends::netcdf::pure::read_ahead::RangeSource;

/// In-memory `RangeSource` for unit tests.
pub struct MemSource(pub Vec<u8>);

impl Source for MemSource {
    fn len(&self) -> u64 {
        self.0.len() as u64
    }

    fn read_at(&self, offset: u64, buf: &mut [u8]) -> Result<(), FormatError> {
        let start =
            usize::try_from(offset).map_err(|_| FormatError::Source("offset overflow".into()))?;
        let end = start
            .checked_add(buf.len())
            .ok_or_else(|| FormatError::Source("end overflow".into()))?;
        let slice = self
            .0
            .get(start..end)
            .ok_or_else(|| FormatError::Source("out of bounds".into()))?;
        buf.copy_from_slice(slice);
        Ok(())
    }
}

impl RangeSource for MemSource {}

/// Builds a tiny uncompressed LAS 1.2 format 3 file with 4 points and a WKT VLR.
pub fn tiny_las12_format3() -> Vec<u8> {
    let wkt =
        b"PROJCS[\"WGS 84 / UTM zone 32N\",UNIT[\"metre\",1],AUTHORITY[\"EPSG\",\"32632\"]]\0";
    let vlr_total = 54 + wkt.len() as u32;
    let header = las::raw::Header {
        version: las::Version::new(1, 2),
        global_encoding: 0, // week time
        header_size: 227,
        number_of_variable_length_records: 1,
        offset_to_point_data: 227 + vlr_total,
        point_data_record_format: 3,
        point_data_record_length: 34,
        number_of_point_records: 4,
        x_scale_factor: 0.01,
        y_scale_factor: 0.01,
        z_scale_factor: 0.01,
        x_offset: 500_000.0,
        y_offset: 5_600_000.0,
        z_offset: 100.0,
        min_x: 500_000.0,
        max_x: 500_003.0,
        min_y: 5_600_000.0,
        max_y: 5_600_003.0,
        min_z: 100.0,
        max_z: 103.0,
        ..Default::default()
    };

    let mut buf = Vec::new();
    header.write_to(&mut buf).unwrap();

    let mut vlr = las::raw::Vlr::default();
    vlr.user_id[..15].copy_from_slice(b"LASF_Projection");
    vlr.record_id = 2112;
    vlr.record_length_after_header = las::raw::vlr::RecordLength::Vlr(wkt.len() as u16);
    vlr.data = wkt.to_vec();
    vlr.write_to(&mut buf).unwrap();

    let fmt = las::point::Format::new(3).unwrap();
    let classes = [2u8, 5, 6, 9];
    for (i, &cls) in classes.iter().enumerate() {
        let pt = las::raw::Point {
            x: (i as i32) * 100,
            y: (i as i32) * 100,
            z: (i as i32) * 100,
            intensity: (i as u16 + 1) * 1000,
            flags: las::raw::point::Flags::TwoByte(0b00_001_001, cls),
            scan_angle: las::raw::point::ScanAngle::Rank(-10 + i as i8 * 5),
            user_data: i as u8,
            point_source_id: 42,
            gps_time: Some(123_456.5 + i as f64),
            color: Some(las::Color {
                red: 1000,
                green: 2000,
                blue: 3000,
            }),
            nir: None,
            waveform: None,
            extra_bytes: Vec::new(),
        };
        pt.write_to(&mut buf, &fmt).unwrap();
    }
    buf
}

/// Builds a tiny uncompressed LAS 1.4 format 8 file with 2 points and an Extra Bytes VLR (`EchoWidth`, f32).
pub fn tiny_las14_format8_with_extra() -> Vec<u8> {
    let mut eb_rec = [0u8; 192];
    eb_rec[2] = 9; // f32
    eb_rec[3] = 0x01 | 0x08 | 0x10; // no_data + scale + offset
    eb_rec[4..13].copy_from_slice(b"EchoWidth");
    eb_rec[40..48].copy_from_slice(&(-9999.0f64).to_le_bytes()); // no_data
    eb_rec[112..120].copy_from_slice(&0.5f64.to_le_bytes()); // scale
    eb_rec[136..144].copy_from_slice(&1.0f64.to_le_bytes()); // offset
    eb_rec[160..176].copy_from_slice(b"Pulse echo width");

    let header = las::raw::Header {
        version: las::Version::new(1, 4),
        global_encoding: 0x0001, // adjusted standard GPS time
        header_size: 375,
        number_of_variable_length_records: 1,
        offset_to_point_data: 375 + 54 + 192,
        point_data_record_format: 8,
        point_data_record_length: 38 + 4, // format 8 (38B) + 4B extra f32
        number_of_point_records: 0,
        large_file: Some(las::raw::header::LargeFile {
            number_of_point_records: 2,
            ..Default::default()
        }),
        x_scale_factor: 0.01,
        y_scale_factor: 0.01,
        z_scale_factor: 0.01,
        min_x: 0.0,
        max_x: 1.0,
        min_y: 0.0,
        max_y: 1.0,
        min_z: 10.0,
        max_z: 20.0,
        ..Default::default()
    };

    let mut buf = Vec::new();
    header.write_to(&mut buf).unwrap();

    let mut vlr = las::raw::Vlr::default();
    vlr.user_id[..9].copy_from_slice(b"LASF_Spec");
    vlr.record_id = 4;
    vlr.record_length_after_header = las::raw::vlr::RecordLength::Vlr(192);
    vlr.data = eb_rec.to_vec();
    vlr.write_to(&mut buf).unwrap();

    let mut fmt = las::point::Format::new(8).unwrap();
    fmt.extra_bytes = 4;
    for (i, &extra_val) in [4.0f32, -9999.0f32].iter().enumerate() {
        let pt = las::raw::Point {
            x: (i as i32) * 100,
            y: (i as i32) * 100,
            z: 1000 + (i as i32) * 1000,
            intensity: 500,
            flags: las::raw::point::Flags::ThreeByte(0x11, 0x00, 2),
            scan_angle: las::raw::point::ScanAngle::Scaled(1000),
            user_data: 0,
            point_source_id: 7,
            gps_time: Some(394_527_001.0 + i as f64),
            color: Some(las::Color {
                red: 10,
                green: 20,
                blue: 30,
            }),
            nir: Some(40),
            waveform: None,
            extra_bytes: extra_val.to_le_bytes().to_vec(),
        };
        pt.write_to(&mut buf, &fmt).unwrap();
    }
    buf
}
