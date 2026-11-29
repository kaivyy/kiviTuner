use kivi_protocol::kw1281::{
    decode_ascii_block, decode_dtc_block, decode_measuring_block, Kw1281Block,
};
use kivi_protocol::slcan::{SlcanBitrate, SlcanCommand, SlcanFrame, SlcanReply, SlcanStreamParser};

#[test]
fn kw1281_decodes_ecu_id_dtcs_and_measuring_blocks_from_wire_frames() {
    // 0xF6 ASCII controller ID frame: len=15 (3 + 12), counter=0x01, title=0xF6, payload="06A906032HJ ", end=0x03
    let id_block = Kw1281Block::new(0x01, 0xF6, b"06A906032HJ ".to_vec());
    let wire = id_block.encode();
    let decoded = Kw1281Block::decode(&wire).expect("decode kw1281");
    assert_eq!(decoded.title, 0xF6);
    assert_eq!(decode_ascii_block(&decoded).as_deref(), Some("06A906032HJ"));

    // 0xFC DTC block: VAG code 16684 (0x412C -> P0300) with status 0x23
    let dtc_block = Kw1281Block::new(0x03, 0xFC, vec![0x41, 0x2C, 0x23]);
    let dtc_wire = dtc_block.encode();
    let parsed_dtc = Kw1281Block::decode(&dtc_wire).expect("decode dtc");
    let dtcs = decode_dtc_block(&parsed_dtc).expect("dtc rows");
    assert_eq!(dtcs.len(), 1);
    assert_eq!(dtcs[0].vag_code, 16684);
    assert_eq!(dtcs[0].status, 0x23);

    // 0xE7 Measuring block group: [formula=0x01 (RPM: 0.2*a*b), a=25, b=160] => 800.0 RPM,
    // [formula=0x05 (Temp: a*(b-100)*0.1), a=10, b=190] => 90.0 degC
    let mb_block = Kw1281Block::new(0x05, 0xE7, vec![0x01, 25, 160, 0x05, 10, 190]);
    let readings = decode_measuring_block(&mb_block).expect("measuring readings");
    assert_eq!(readings.len(), 2);
    assert!((readings[0].value - 800.0).abs() < 0.01);
    assert_eq!(readings[0].unit, "RPM");
    assert!((readings[1].value - 90.0).abs() < 0.01);
    assert_eq!(readings[1].unit, "C");
}

#[test]
fn slcan_encodes_commands_and_parses_11bit_29bit_and_bell_errors() {
    assert_eq!(SlcanCommand::SetBitrate(SlcanBitrate::Kbps500).encode(), "S6\r");
    assert_eq!(SlcanCommand::Open.encode(), "O\r");
    assert_eq!(SlcanCommand::Close.encode(), "C\r");

    let std_frame = SlcanFrame::standard(0x7E0, &[0x02, 0x01, 0x0C, 0x55, 0x55, 0x55, 0x55, 0x55])
        .expect("valid std frame");
    assert_eq!(std_frame.encode(), "t7E0802010C5555555555\r");

    let ext_frame = SlcanFrame::extended(0x18DAF110, &[0x03, 0x41, 0x0C, 0x1A, 0xF8])
        .expect("valid ext frame");
    assert_eq!(ext_frame.encode(), "T18DAF110503410C1AF8\r");

    let mut parser = SlcanStreamParser::new();
    let replies = parser.push_bytes(b"t7E8403410C1AF8\rT18DAF1102027F\r\x07z\r");
    assert_eq!(replies.len(), 4);
    assert!(matches!(&replies[0], SlcanReply::Frame(f) if f.id == 0x7E8 && f.data == [0x03, 0x41, 0x0C, 0x1A]));
    assert!(matches!(&replies[1], SlcanReply::Frame(f) if f.extended && f.id == 0x18DAF110 && f.data == [0x02, 0x7F]));
    assert!(matches!(&replies[2], SlcanReply::BellError));
    assert!(matches!(&replies[3], SlcanReply::TxAck));
}
