use super::*;
use std::collections::HashMap;

#[test]
fn parses_adx_xml_lookups_trackers_and_runs_bounded_scripts() {
    let adx_xml = r#"
    <ADXFORMAT version="2.10">
      <ADXHEADER>
        <title>Honda K-Series Telemetry</title>
        <author>Community</author>
        <baud>38400</baud>
        <monitorcmd>CMD_POLL</monitorcmd>
      </ADXHEADER>
      <ADXCSENDCOMMAND id="CMD_POLL" title="Poll Block" hex="80 F0 01" />
      <ADXLOOKUPTABLE id="LKP_GEAR" title="Gear Table" lookupmode="4">
        <ROW val="0" text="0.0" />
        <ROW val="10" text="100.0" />
      </ADXLOOKUPTABLE>
      <ADXSTATETRACKER id="TRK_WOT" title="WOT State" initialstate="ST_IDLE">
        <ADXSTSTATE id="ST_IDLE" name="Idle" />
        <ADXSTSTATE id="ST_WOT" name="WOT">
          <ADXSTCOND idhash="VAL_TPS" op=">=" val="80" />
        </ADXSTSTATE>
      </ADXSTATETRACKER>
      <ADXVALUE id="VAL_DTC" title="Active DTC" packetoffset="0" datasizeinbits="16" displayscript="hi = buf_byte(&quot;raw&quot;, 0); lo = buf_byte(&quot;raw&quot;, 1); dtc_format(hi, lo)" />
    </ADXFORMAT>"#;

    let doc = parse_adx_xml(adx_xml).expect("parse adx xml");
    assert_eq!(doc.title, "Honda K-Series Telemetry");
    assert_eq!(doc.baud, 38400);
    assert_eq!(doc.commands.len(), 1);
    assert_eq!(doc.commands[0].hex_payload, vec![0x80, 0xF0, 0x01]);
    assert_eq!(doc.lookup_tables[0].evaluate(5.0).as_deref(), Some("50.0000"));

    let mut vals = HashMap::new();
    vals.insert("VAL_TPS".to_string(), 92.0);
    assert_eq!(doc.state_trackers[0].evaluate_state(&vals), Some("WOT"));

    // Raw big-endian P0301 = 0x03, 0x01
    let dtc_text = doc.values[0].format_display(&[0x03, 0x01], &doc.lookup_tables).unwrap();
    assert_eq!(dtc_text, "P0301");

    // Reject encrypted ADX binary magic
    assert!(parse_adx_bytes(&[0x05, 0x22, 0x97, 0x00, 0xAA]).is_err());

    // Checksum + buffer script test & read-only enforcement
    let mut eng = AdxScriptEngine::default();
    eng.set_read_only_buffer("reply", vec![0x10, 0x20, 0x30]);
    eng.run("replylen = buf_size(\"reply\"); buf_append(\"dump\", \"reply\", 0, replylen); chk = checksum(\"dump\", 0, 3, 1)").unwrap();
    assert_eq!(eng.vars.get("CHK"), Some(&96.0));
    assert!(eng.run("buf_clear(\"reply\")").is_err());
}

#[test]
fn adx_statetracker_bitmask_scripts_and_ui_tags_match_spec() {
    let adx_xml = r#"
    <ADXFORMAT version="2.10">
      <ADXHEADER>
        <title>Extended Full Telemetry</title>
        <baud>57600</baud>
      </ADXHEADER>
      <PORTDEF port="COM4" baud="57600" parity="N" databits="8" stopbits="1" />
      <ADXCSENDCOMMAND id="CMD_BYTESTR" title="Req">
        <BYTESTRING>80 F0 01</BYTESTRING>
        <ONSENDSCRIPT>msg("tx"); buf_clear("out")</ONSENDSCRIPT>
        <ONREPLYSCRIPT>buf_append("dump", "reply", 0, replylen)</ONREPLYSCRIPT>
      </ADXCSENDCOMMAND>
      <ADXBITMASK id="BIT_16" title="Fan High" packetoffset="2" sizeinbits="16" operand="0x0100" result="Fan ON" truestring="Yes" falsestring="No" />
      <ADXSTATETRACKER id="TRK_FUEL" title="Fuel Loop" defaultstring="Open Idle">
        <ADXSTSTATE id="ST_CL" name="Closed Loop">
          <ADXSTCOND idhash="VAL_O2" op=">" val="0.45" />
        </ADXSTSTATE>
      </ADXSTATETRACKER>
      <ADXDASHBOARD id="DASH_1" title="Main Dash">
        <ADXGAUGE id="G1" targetid="VAL_O2" min="0" max="1" />
      </ADXDASHBOARD>
      <ADXLISTVIEW id="LV_1" title="Live List">
        <ADXLVITEM id="LV_ITEM1" targetid="VAL_O2" title="O2 Volts" />
      </ADXLISTVIEW>
      <ADXHISTOGRAM id="HIST_1" title="Fuel Hist" xid="VAL_RPM" yid="VAL_LOAD" zid="VAL_O2" />
      <ADXMONITOR id="MON_1" title="Bus Monitor" />
    </ADXFORMAT>"#;

    let doc = parse_adx_xml(adx_xml).expect("parse extended adx xml");
    assert_eq!(doc.port_def.as_ref().unwrap().baud, 57600);
    assert_eq!(doc.commands[0].hex_payload, vec![0x80, 0xF0, 0x01]);
    assert!(doc.commands[0].on_send_script.as_deref().unwrap().contains("buf_clear"));
    assert!(doc.commands[0].on_reply_script.as_deref().unwrap().contains("buf_append"));
    assert_eq!(doc.bitmasks[0].size_bits, 16);
    assert_eq!(doc.bitmasks[0].bitmask_u32, 0x0100);
    assert_eq!(doc.bitmasks[0].result.as_deref(), Some("Fan ON"));
    assert!(doc.bitmasks[0].is_active(&[0x00, 0x00, 0x01, 0x00]));
    assert!(!doc.bitmasks[0].is_active(&[0x00, 0x00, 0x00, 0x01]));
    assert_eq!(doc.state_trackers[0].default_string.as_deref(), Some("Open Idle"));
    assert_eq!(doc.state_trackers[0].evaluate_state(&HashMap::new()), Some("Open Idle"));
    assert_eq!(doc.dashboards.len(), 1);
    assert_eq!(doc.list_views.len(), 1);
    assert_eq!(doc.histograms.len(), 1);
    assert_eq!(doc.monitors.len(), 1);

    // ADXCScript checksum types (1=Sum, 2=Two's comp 32-bit, 3=Ones' comp 32-bit, other=0), OOB error, text_append_* & buf_save
    let mut eng = AdxScriptEngine::default();
    eng.buffers.insert("pkt".into(), vec![0xFF, 0xFF, 0x02]);
    eng.run(
        "s1 = checksum(\"pkt\"; 0; 2; 1); s2 = checksum(\"pkt\", 0, 2, 2); s3 = checksum(\"pkt\", 0, 2, 3); bad = checksum(\"pkt\", 0, 2, 9); text_clear(); text_append_num(769.9); text_append(\"-\"); text_append_hex(10, 4); set_text(); ok = buf_save(\"pkt\", \"cap.bin\")",
    )
    .expect("run adx script");

    assert_eq!(eng.vars.get("S1"), Some(&510.0));
    assert_eq!(eng.vars.get("S2"), Some(&(0u32.wrapping_sub(510) as f64)));
    assert_eq!(eng.vars.get("S3"), Some(&((!510u32) as f64)));
    assert_eq!(eng.vars.get("BAD"), Some(&0.0));
    assert_eq!(eng.display_text.as_deref(), Some("769-000A"));
    assert_eq!(eng.vars.get("OK"), Some(&1.0));
    assert_eq!(eng.saved_buffers.get("pkt").map(|(_, b)| b.clone()), Some(vec![0xFF, 0xFF, 0x02]));

    assert!(eng.run("x = checksum(\"pkt\", -1, 1, 1)").is_err());
    assert!(eng.run("x = checksum(\"pkt\", 2, 5, 1)").is_err());
    assert!(eng.run("text_append_hex(1, 0)").is_err());
    assert!(eng.run("text_append_hex(1, 17)").is_err());
}
