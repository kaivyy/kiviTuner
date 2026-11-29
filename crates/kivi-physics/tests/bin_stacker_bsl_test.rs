use kivi_physics::bin_stacker::{parse_bsl_layout, serialize_bsl_layout, BinStacker, BslLayout};

#[test]
fn bsl_layout_parses_serializes_and_stacks_with_fill_byte_and_end_justify() {
    let bsl = "[BinStacker]\nName=Dual Switch 27C512\nBlockSize=16\nOutputSize=32\nFillByte=0xAA\nEndJustify=1\nSlots=2\n";
    let layout = parse_bsl_layout(bsl).expect("parse valid bsl");
    assert_eq!(layout.name, "Dual Switch 27C512");
    assert_eq!(layout.block_size, 16);
    assert_eq!(layout.output_size, 32);
    assert_eq!(layout.fill_byte, 0xAA);
    assert!(layout.end_justify);
    assert_eq!(layout.slots, 2);

    let bin_a = vec![0x11u8, 0x22, 0x33, 0x44];
    let bin_b = vec![0x55u8, 0x66, 0x77, 0x88];
    let stacked = BinStacker::stack_with_bsl(&[&bin_a, &bin_b], &layout).expect("stack with bsl");
    assert_eq!(stacked.len(), 32);
    // Slot 0 end-justified: first 12 bytes are fill 0xAA, last 4 bytes are bin_a
    assert_eq!(&stacked[0..12], &vec![0xAAu8; 12][..]);
    assert_eq!(&stacked[12..16], &bin_a[..]);
    // Slot 1 end-justified: bytes 16..28 are fill 0xAA, bytes 28..32 are bin_b
    assert_eq!(&stacked[16..28], &vec![0xAAu8; 12][..]);
    assert_eq!(&stacked[28..32], &bin_b[..]);

    let split = BinStacker::split_with_bsl(&stacked, &layout).expect("split with bsl");
    assert_eq!(split.len(), 2);
    assert_eq!(&split[0][12..16], &bin_a[..]);
    assert_eq!(&split[1][12..16], &bin_b[..]);

    let roundtrip: BslLayout = parse_bsl_layout(&serialize_bsl_layout(&layout)).expect("roundtrip");
    assert_eq!(roundtrip, layout);
}
