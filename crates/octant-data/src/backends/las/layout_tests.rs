use super::layout::{Flags, Layout};

/// A record of `len` bytes with `fields` written at their offsets.
fn record(len: usize, fields: &[(usize, &[u8])]) -> Vec<u8> {
    let mut rec = vec![0u8; len];
    for (at, bytes) in fields {
        rec[*at..*at + bytes.len()].copy_from_slice(bytes);
    }
    rec
}

#[test]
fn a_legacy_record_reads_its_packed_bits() {
    let layout = Layout::of(1, 30).unwrap();
    let rec = record(
        30,
        &[
            (0, &(-5i32).to_le_bytes()),
            (12, &700u16.to_le_bytes()),
            // Return 2 of 3, scan direction and edge set; class 6, withheld.
            (14, &[0b1101_1010, 0b1000_0110]),
            (16, &[(-12i8) as u8, 9]),
            (18, &77u16.to_le_bytes()),
            (20, &1.5f64.to_le_bytes()),
            (28, &[0xAB, 0xCD]),
        ],
    );
    assert_eq!(layout.xyz(&rec), [-5, 0, 0]);
    assert_eq!(layout.intensity(&rec), 700);
    let expected = Flags {
        return_number: 2,
        number_of_returns: 3,
        scan_direction: true,
        edge_of_flight_line: true,
        classification: 6,
        withheld: true,
        ..Flags::default()
    };
    assert_eq!(layout.flags(&rec), expected);
    assert_eq!(layout.scan_angle_deg(&rec), -12.0);
    assert_eq!(layout.user_data(&rec), 9);
    assert_eq!(layout.point_source_id(&rec), 77);
    assert_eq!(layout.gps_time(&rec), Some(1.5));
    assert_eq!(layout.rgb(&rec), None);
    assert_eq!(layout.extra_bytes(&rec), &[0xAB, 0xCD]);
}

#[test]
fn an_extended_record_reads_its_flag_bytes_and_colours() {
    let layout = Layout::of(8, 38).unwrap();
    let rec = record(
        38,
        &[
            // Return 3 of 5; overlap, channel 2, edge of flight line; class 40.
            (14, &[0x53, 0b1010_1000, 40, 4]),
            (18, &1000i16.to_le_bytes()),
            (20, &9u16.to_le_bytes()),
            (30, &[1, 0, 2, 0, 3, 0, 4, 0]),
        ],
    );
    let flags = layout.flags(&rec);
    assert_eq!((flags.return_number, flags.number_of_returns), (3, 5));
    assert!(flags.overlap && flags.edge_of_flight_line && !flags.synthetic);
    assert_eq!((flags.scanner_channel, flags.classification), (2, 40));
    assert_eq!(layout.user_data(&rec), 4);
    assert!((layout.scan_angle_deg(&rec) - 6.0).abs() < 1e-4);
    assert_eq!(layout.point_source_id(&rec), 9);
    assert_eq!(layout.rgb(&rec), Some([1, 2, 3]));
    assert_eq!(layout.nir(&rec), Some(4));
    assert!(layout.extra_bytes(&rec).is_empty());
}

#[test]
fn a_short_record_or_unknown_format_is_refused() {
    assert_eq!(
        Layout::of(3, 30),
        Err("LAS point record length 30 is shorter than format 3's 34".to_owned())
    );
    assert_eq!(
        Layout::of(11, 100),
        Err("Unsupported LAS point format 11".to_owned())
    );
}
