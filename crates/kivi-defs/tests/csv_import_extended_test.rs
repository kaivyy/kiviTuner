use kivi_core::types::DType;
use kivi_defs::csv_import::parse_delimited_xdf;

#[test]
fn csv_import_supports_f32_scalar_x_fallback_zero_address_and_header_guard() {
    let csv = "\
ObjType,Name,Category,XOffsetHex,XSizeInBits,XFloatingPt,XEquation,XUnits,ZOffsetHex,ZSizeInBits,ZFloatingPt
5,MAF Voltage Scalar,Sensors,$0,32,1,X * 1.0,g/s,,,
7,Boost Target,Boost,0,16,0,X,kPa,0,32,1
0,123,NotAHeader,0x10,8,0,X,,0x20,8,0
5,After Guard,Misc,,,0,X,,0x200,16,0";

    let defs = parse_delimited_xdf(csv, None).expect("parse extended csv xdf");
    assert_eq!(defs.constants.len(), 2);
    assert_eq!(defs.constants[0].address, 0);
    assert_eq!(defs.constants[0].dtype, DType::F32);
    assert_eq!(defs.constants[0].scaling.unit, "g/s");
    assert_eq!(defs.constants[1].address, 0x200);

    assert_eq!(defs.maps.len(), 1);
    assert_eq!(defs.maps[0].address, 0);
    assert_eq!(defs.maps[0].dtype, DType::F32);
    assert_eq!(defs.maps[0].x_axis.as_ref().unwrap().address, 0);
}
