use kivi_protocol::datalogger::{DatalogSession, SessionMetadata};
use kivi_protocol::model::{EcuIdentity, TelemetryFrame, TelemetryStatusFlags};

#[test]
fn xdl_roundtrips_metadata_channels_flags_and_escaped_notes() {
    let mut meta = SessionMetadata::new("ses-xdl-1", "2026-11-29T12:00:00Z");
    meta.notes = "Track pull <WOT & E85> \"run #2\"".to_string();
    meta.sample_rate_hz = 25.0;
    meta.ecu_identity = Some(EcuIdentity {
        ecu_id: "ME7.5".to_string(),
        vin: Some("WVWZZZ1JZ2W000001".to_string()),
        software_version: "1037360123".to_string(),
        hardware_version: "0261207440".to_string(),
        protocol_name: "KWP2000".to_string(),
        is_simulated: false,
    });

    let f1 = TelemetryFrame {
        timestamp_ms: 100,
        sequence: 1,
        is_simulated: false,
        rpm: 3250.5,
        tps: 78.2,
        map_kpa: 185.0,
        ect_c: 91.5,
        iat_c: 34.0,
        battery_volts: 13.8,
        ignition_advance_deg: 16.5,
        injector_pulse_width_ms: 11.2,
        afr: 11.8,
        speed_kph: 98.4,
        gear: 3,
        status_flags: TelemetryStatusFlags {
            check_engine_light: true,
            ..Default::default()
        },
    };
    let session = DatalogSession::new(meta, vec![f1.clone()]);
    let xdl = session.to_xdl().expect("serialize XDL");
    assert!(xdl.contains("<XDLFORMAT"));
    assert!(xdl.contains("&lt;WOT &amp; E85&gt;"));

    let parsed = DatalogSession::from_xdl_str(&xdl).expect("parse XDL");
    assert_eq!(parsed.metadata.session_id, "ses-xdl-1");
    assert_eq!(parsed.metadata.notes, "Track pull <WOT & E85> \"run #2\"");
    assert_eq!(parsed.frames.len(), 1);
    assert_eq!(parsed.frames[0].timestamp_ms, 100);
    assert!((parsed.frames[0].rpm - 3250.5).abs() < 0.01);
    assert!((parsed.frames[0].afr - 11.8).abs() < 0.01);
    assert_eq!(parsed.frames[0].gear, 3);
    assert!(parsed.frames[0].status_flags.check_engine_light);
    assert!(DatalogSession::from_xdl_str("<NOTXDL/>").is_err());
}
