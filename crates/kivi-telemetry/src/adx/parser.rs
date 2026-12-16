use super::model::{
    AdxBitmaskChannel, AdxCommandDef, AdxCommandKind, AdxDashboardDef, AdxDocument, AdxGaugeDef,
    AdxHistogramDef, AdxListViewDef, AdxListViewItem, AdxLookupMode, AdxLookupRow,
    AdxLookupTable, AdxMonitorDef, AdxPortDef, AdxStateCondition, AdxStateDef, AdxStateTracker,
    AdxTroubleCodeEntry, AdxTroubleCodeTable, AdxValueChannel,
};
use kivi_core::xdf_primitives::parse_xdf_usize as parse_num_usize;
use kivi_defs::model::MapDef;
use quick_xml::events::Event;
use quick_xml::Reader;

fn attr_ci(e: &quick_xml::events::BytesStart<'_>, wanted: &str) -> Option<String> {
    for attr in e.attributes().flatten() {
        if attr.key.into_inner().eq_ignore_ascii_case(wanted) {
            let val = attr
                .normalized_value(quick_xml::XmlVersion::Implicit1_0)
                .map(|v| v.into_owned())
                .unwrap_or_else(|_| attr.value.into_owned());
            return Some(val.trim().to_string());
        }
    }
    None
}

fn decode_hex_bytes(s: &str) -> Vec<u8> {
    let clean: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    let mut out = Vec::with_capacity(clean.len() / 2);
    for pair in clean.as_bytes().as_chunks::<2>().0 {
        if let Ok(hex) = std::str::from_utf8(pair) {
            if let Ok(b) = u8::from_str_radix(hex, 16) {
                out.push(b);
            }
        }
    }
    out
}

/// Parses `.adx` raw bytes, rejecting proprietary binary encryption (`[0x05, 0x22, 0x97, 0x00]`).
pub fn parse_adx_bytes(bytes: &[u8]) -> Result<AdxDocument, String> {
    if bytes.starts_with(&[0x05, 0x22, 0x97, 0x00]) {
        return Err("ADX definition is encrypted and cannot be parsed in plain XML mode".to_string());
    }
    let text = if bytes.starts_with(&[0xFF, 0xFE]) {
        let units: Vec<u16> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&units)
    } else {
        String::from_utf8_lossy(bytes).to_string()
    };
    parse_adx_xml(&text)
}

#[derive(Default)]
struct AdxParseBuilder {
    tag_stack: Vec<String>,
    text_buf: String,
    cur_cmd: Option<AdxCommandDef>,
    cur_val: Option<AdxValueChannel>,
    cur_bit: Option<AdxBitmaskChannel>,
    cur_lookup: Option<AdxLookupTable>,
    cur_tracker: Option<AdxStateTracker>,
    cur_state: Option<AdxStateDef>,
    cur_dtc_tbl: Option<AdxTroubleCodeTable>,
    cur_dashboard: Option<AdxDashboardDef>,
    cur_list_view: Option<AdxListViewDef>,
    cur_histogram: Option<AdxHistogramDef>,
    cur_monitor: Option<AdxMonitorDef>,
}

/// Parses an XML `<ADXFORMAT>` telemetry definition into [`AdxDocument`].
pub fn parse_adx_xml(xml: &str) -> Result<AdxDocument, String> {
    if !xml.to_ascii_lowercase().contains("<adxformat") {
        return Err("Not a valid ADX XML document (missing <ADXFORMAT>)".to_string());
    }
    let mut reader = Reader::from_str(xml);

    let mut doc = AdxDocument::default();
    let mut st = AdxParseBuilder::default();
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let tag = e.name().into_inner().to_ascii_uppercase();
                st.text_buf.clear();
                handle_adx_start(&tag, &e, &mut doc, &mut st);
                st.tag_stack.push(tag);
            }
            Ok(Event::Empty(e)) => {
                let tag = e.name().into_inner().to_ascii_uppercase();
                handle_adx_start(&tag, &e, &mut doc, &mut st);
                handle_adx_end(&tag, &mut doc, &mut st);
            }
            Ok(Event::Text(e)) => {
                st.text_buf.push_str(e.as_ref());
            }
            Ok(Event::GeneralRef(e)) => {
                if let Ok(Some(ch)) = e.resolve_char_ref() {
                    st.text_buf.push(ch);
                } else if let Some(ent) = quick_xml::escape::resolve_predefined_entity(e.as_ref()) {
                    st.text_buf.push_str(ent);
                } else {
                    st.text_buf.push('&');
                    st.text_buf.push_str(e.as_ref());
                    st.text_buf.push(';');
                }
            }
            Ok(Event::CData(e)) => {
                st.text_buf.push_str(e.as_ref());
            }
            Ok(Event::End(e)) => {
                let tag = e.name().into_inner().to_ascii_uppercase();
                handle_adx_text(&tag, &mut doc, &mut st);
                handle_adx_end(&tag, &mut doc, &mut st);
                st.tag_stack.pop();
                st.text_buf.clear();
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(format!("ADX XML parse error: {e}")),
            _ => {}
        }
        buf.clear();
    }

    if doc.encrypted {
        return Err("ADX definition declares encryption and requires key decryption".to_string());
    }
    Ok(doc)
}

fn handle_adx_start(
    tag: &str,
    e: &quick_xml::events::BytesStart<'_>,
    doc: &mut AdxDocument,
    st: &mut AdxParseBuilder,
) {
    let id = attr_ci(e, "id")
        .or_else(|| attr_ci(e, "idhash"))
        .or_else(|| attr_ci(e, "uniqueid"))
        .unwrap_or_default();

    match tag {
        "ADXFORMAT" => {
            doc.file_version = attr_ci(e, "version").or_else(|| attr_ci(e, "fileversion"));
        }
        "ADXHEADER" => {
            if let Some(fv) = attr_ci(e, "fileversion") {
                doc.file_version = Some(fv);
            }
            if attr_ci(e, "encryption").is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true")) {
                doc.encrypted = true;
            }
            if attr_ci(e, "openpassword").is_some_and(|v| !v.is_empty()) {
                doc.has_open_password = true;
            }
        }
        "ADXCSENDCOMMAND" | "ADXSENDCOMMAND" => {
            let mut cmd = AdxCommandDef {
                id,
                kind: AdxCommandKind::SendCommand,
                title: attr_ci(e, "title").unwrap_or_default(),
                repeat_count: 1,
                on_send_script: attr_ci(e, "onsendscript"),
                on_reply_script: attr_ci(e, "onreplyscript"),
                ..Default::default()
            };
            if let Some(h) = attr_ci(e, "hex")
                .or_else(|| attr_ci(e, "hexbytes"))
                .or_else(|| attr_ci(e, "bytestring"))
            {
                cmd.hex_payload = decode_hex_bytes(&h);
            }
            st.cur_cmd = Some(cmd);
        }
        "ADXCLISTENPACKET" | "ADXLISTENPACKET" => {
            st.cur_cmd = Some(AdxCommandDef {
                id,
                kind: AdxCommandKind::ListenPacket,
                title: attr_ci(e, "title").unwrap_or_default(),
                repeat_count: 1,
                timeout_ms: attr_ci(e, "listentimeout").and_then(|v| parse_num_usize(&v)).unwrap_or(500),
                body_length: attr_ci(e, "packetbodylength").and_then(|v| parse_num_usize(&v)).unwrap_or(0),
                payload_offset: attr_ci(e, "packetoffsetinbody").and_then(|v| parse_num_usize(&v)).unwrap_or(0),
                payload_size: attr_ci(e, "packetsize").and_then(|v| parse_num_usize(&v)).unwrap_or(0),
                on_send_script: attr_ci(e, "onsendscript"),
                on_reply_script: attr_ci(e, "onreplyscript"),
                ..Default::default()
            });
        }
        "ADXCLISTENSILENCE" | "ADXCLISTEN160BAUD" | "ADXCSCRIPT" | "ADXMACRO" | "ADXCTRIGGER" => {
            let kind = match tag {
                "ADXCLISTENSILENCE" => AdxCommandKind::ListenSilence,
                "ADXCLISTEN160BAUD" => AdxCommandKind::Listen160Baud,
                "ADXCSCRIPT" => AdxCommandKind::Script,
                "ADXMACRO" => AdxCommandKind::Macro,
                _ => AdxCommandKind::Trigger,
            };
            st.cur_cmd = Some(AdxCommandDef {
                id,
                kind,
                title: attr_ci(e, "title").unwrap_or_default(),
                repeat_count: attr_ci(e, "repeatcount").and_then(|v| parse_num_usize(&v)).unwrap_or(1),
                ..Default::default()
            });
        }
        "ADXVALUE" => {
            let flags = attr_ci(e, "flags")
                .or_else(|| attr_ci(e, "mmedtypeflags"))
                .and_then(|v| parse_num_usize(&v))
                .unwrap_or(0);
            st.cur_val = Some(AdxValueChannel {
                id,
                title: attr_ci(e, "title").unwrap_or_default(),
                packet_offset: attr_ci(e, "packetoffset").and_then(|v| parse_num_usize(&v)).unwrap_or(0),
                size_bits: attr_ci(e, "datasizeinbits")
                    .or_else(|| attr_ci(e, "sizeinbits"))
                    .and_then(|v| parse_num_usize(&v))
                    .unwrap_or(8),
                is_little_endian: (flags & 0x02) != 0,
                signed: (flags & 0x01) != 0,
                equation: attr_ci(e, "equation").unwrap_or_else(|| "X".to_string()),
                units: attr_ci(e, "units").unwrap_or_default(),
                decimals: attr_ci(e, "decimalpl").and_then(|v| parse_num_usize(&v)).unwrap_or(2) as u8,
                parent_cmd_id: attr_ci(e, "parentcmdidhash"),
                lookup_id: attr_ci(e, "lookupidhash"),
                lookup_mode: attr_ci(e, "lookupmode")
                    .as_deref()
                    .map(AdxLookupMode::from_code)
                    .unwrap_or(AdxLookupMode::Exact),
                gate_tracker_id: attr_ci(e, "gatetrackeridhash"),
                display_script: attr_ci(e, "displayscript"),
            });
        }
        "ADXBITMASK" => {
            let flags = attr_ci(e, "flags").and_then(|v| parse_num_usize(&v)).unwrap_or(0);
            let mask_u32 = attr_ci(e, "operand")
                .or_else(|| attr_ci(e, "bitmask"))
                .and_then(|v| parse_num_usize(&v))
                .unwrap_or(1) as u32;
            let size_bits = attr_ci(e, "sizeinbits")
                .or_else(|| attr_ci(e, "datasizeinbits"))
                .and_then(|v| parse_num_usize(&v))
                .unwrap_or(8);
            st.cur_bit = Some(AdxBitmaskChannel {
                id,
                title: attr_ci(e, "title").unwrap_or_default(),
                packet_offset: attr_ci(e, "packetoffset").and_then(|v| parse_num_usize(&v)).unwrap_or(0),
                size_bits,
                bitmask: (mask_u32 & 0xFF) as u8,
                bitmask_u32: mask_u32,
                active_high: (flags & 0x04) == 0,
                true_string: attr_ci(e, "truestring").unwrap_or_else(|| "ON".to_string()),
                false_string: attr_ci(e, "falsestring").unwrap_or_else(|| "OFF".to_string()),
                bit_op: attr_ci(e, "bitop").or_else(|| attr_ci(e, "operation")).unwrap_or_else(|| "and".to_string()),
                result: attr_ci(e, "result"),
                parent_cmd_id: attr_ci(e, "parentcmdidhash"),
            });
        }
        "ADXLOOKUPTABLE" => {
            st.cur_lookup = Some(AdxLookupTable {
                id,
                title: attr_ci(e, "title").unwrap_or_default(),
                mode: attr_ci(e, "lookupmode")
                    .or_else(|| attr_ci(e, "mode"))
                    .as_deref()
                    .map(AdxLookupMode::from_code)
                    .unwrap_or(AdxLookupMode::Exact),
                rows: Vec::new(),
            });
        }
        "ROW" => {
            if let Some(ref mut lt) = st.cur_lookup {
                let raw_in = attr_ci(e, "val")
                    .or_else(|| attr_ci(e, "rowval"))
                    .or_else(|| attr_ci(e, "in"))
                    .unwrap_or_default();
                let output = attr_ci(e, "text")
                    .or_else(|| attr_ci(e, "colval"))
                    .or_else(|| attr_ci(e, "out"))
                    .unwrap_or_default();
                if let Ok(input) = raw_in.parse::<f64>() {
                    let numeric_output = output.trim().parse::<f64>().ok();
                    lt.rows.push(AdxLookupRow {
                        input,
                        output,
                        numeric_output,
                    });
                }
            }
        }
        "ADXSTATETRACKER" => {
            st.cur_tracker = Some(AdxStateTracker {
                id,
                title: attr_ci(e, "title").unwrap_or_default(),
                initial_state_id: attr_ci(e, "initialstate"),
                default_string: attr_ci(e, "defaultstring"),
                states: Vec::new(),
            });
        }
        "PORTDEF" => {
            let baud = attr_ci(e, "baud").and_then(|v| v.parse::<u32>().ok()).unwrap_or(doc.baud);
            if doc.baud == 0 && baud > 0 {
                doc.baud = baud;
            }
            doc.port_def = Some(AdxPortDef {
                port: attr_ci(e, "port").unwrap_or_default(),
                baud,
                parity: attr_ci(e, "parity").unwrap_or_else(|| "N".to_string()),
                data_bits: attr_ci(e, "databits").and_then(|v| v.parse::<u8>().ok()).unwrap_or(8),
                stop_bits: attr_ci(e, "stopbits").and_then(|v| v.parse::<u8>().ok()).unwrap_or(1),
                flow_control: attr_ci(e, "flowcontrol").unwrap_or_default(),
            });
        }
        "ADXDASHBOARD" => {
            st.cur_dashboard = Some(AdxDashboardDef {
                id,
                title: attr_ci(e, "title").unwrap_or_default(),
                gauges: Vec::new(),
            });
        }
        "ADXGAUGE" | "GAUGE" => {
            if let Some(ref mut dash) = st.cur_dashboard {
                dash.gauges.push(AdxGaugeDef {
                    id,
                    title: attr_ci(e, "title").unwrap_or_default(),
                    target_id: attr_ci(e, "targetid").or_else(|| attr_ci(e, "idhash")).unwrap_or_default(),
                    min: attr_ci(e, "min").and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0),
                    max: attr_ci(e, "max").and_then(|v| v.parse::<f64>().ok()).unwrap_or(100.0),
                });
            }
        }
        "ADXLISTVIEW" => {
            st.cur_list_view = Some(AdxListViewDef {
                id,
                title: attr_ci(e, "title").unwrap_or_default(),
                items: Vec::new(),
            });
        }
        "ADXLVITEM" => {
            if let Some(ref mut lv) = st.cur_list_view {
                lv.items.push(AdxListViewItem {
                    id,
                    title: attr_ci(e, "title").unwrap_or_default(),
                    target_id: attr_ci(e, "targetid").or_else(|| attr_ci(e, "idhash")).unwrap_or_default(),
                });
            }
        }
        "ADXHISTOGRAM" => {
            st.cur_histogram = Some(AdxHistogramDef {
                id,
                title: attr_ci(e, "title").unwrap_or_default(),
                x_id: attr_ci(e, "xid").or_else(|| attr_ci(e, "xidhash")).unwrap_or_default(),
                y_id: attr_ci(e, "yid").or_else(|| attr_ci(e, "yidhash")).unwrap_or_default(),
                z_id: attr_ci(e, "zid").or_else(|| attr_ci(e, "zidhash")).unwrap_or_default(),
            });
        }
        "ADXMONITOR" | "ADXCMONITOR" => {
            st.cur_monitor = Some(AdxMonitorDef {
                id,
                title: attr_ci(e, "title").unwrap_or_default(),
                command_ids: Vec::new(),
            });
        }
        "ADXSTSTATE" => {
            st.cur_state = Some(AdxStateDef {
                id,
                name: attr_ci(e, "name").or_else(|| attr_ci(e, "title")).unwrap_or_default(),
                conditions: Vec::new(),
            });
        }
        "ADXSTCOND" => {
            if let Some(ref mut state) = st.cur_state {
                let target_id = attr_ci(e, "idhash").or_else(|| attr_ci(e, "target")).unwrap_or_default();
                let operator = attr_ci(e, "op").or_else(|| attr_ci(e, "operator")).unwrap_or_else(|| "==".to_string());
                let threshold = attr_ci(e, "val")
                    .or_else(|| attr_ci(e, "value"))
                    .and_then(|v| v.parse::<f64>().ok())
                    .unwrap_or(0.0);
                state.conditions.push(AdxStateCondition {
                    target_id,
                    operator,
                    threshold,
                });
            }
        }
        "ADXTROUBLECODES" => {
            st.cur_dtc_tbl = Some(AdxTroubleCodeTable {
                id,
                title: attr_ci(e, "title").unwrap_or_default(),
                clear_cmd_id: attr_ci(e, "clearcmdidhash"),
                entries: Vec::new(),
            });
        }
        "ADXTCENTRY" => {
            if let Some(ref mut tbl) = st.cur_dtc_tbl {
                tbl.entries.push(AdxTroubleCodeEntry {
                    code: attr_ci(e, "code").unwrap_or_default(),
                    description: attr_ci(e, "desc").or_else(|| attr_ci(e, "description")).unwrap_or_default(),
                    target_id: attr_ci(e, "idhash").unwrap_or_default(),
                });
            }
        }
        "CMD" | "ENTRY" => {
            if let Some(ref mut cmd) = st.cur_cmd {
                if !id.is_empty() {
                    cmd.child_cmd_ids.push(id);
                }
            }
        }
        _ => {}
    }
}

fn handle_adx_text(tag: &str, doc: &mut AdxDocument, st: &mut AdxParseBuilder) {
    let text = st.text_buf.trim().to_string();
    if text.is_empty() {
        return;
    }
    let parent = st.tag_stack.iter().rev().nth(1).map(String::as_str).unwrap_or("");
    if let Some(ref mut val) = st.cur_val {
        match tag {
            "TITLE" => val.title = text,
            "EQUATION" | "MATH" => val.equation = text,
            "UNITS" => val.units = text,
            "DECIMALPL" => {
                if let Some(d) = parse_num_usize(&text) {
                    val.decimals = d.min(8) as u8;
                }
            }
            "PACKETOFFSET" => {
                if let Some(o) = parse_num_usize(&text) {
                    val.packet_offset = o;
                }
            }
            "DATASIZEINBITS" | "SIZEINBITS" => {
                if let Some(b) = parse_num_usize(&text) {
                    val.size_bits = b;
                }
            }
            "DISPLAYSCRIPT" | "SCRIPT" => val.display_script = Some(text),
            "LOOKUPIDHASH" => val.lookup_id = Some(text),
            "PARENTCMDIDHASH" => val.parent_cmd_id = Some(text),
            _ => {}
        }
        return;
    }
    if let Some(ref mut bit) = st.cur_bit {
        match tag {
            "TITLE" => bit.title = text,
            "PACKETOFFSET" => {
                if let Some(o) = parse_num_usize(&text) {
                    bit.packet_offset = o;
                }
            }
            "SIZEINBITS" | "DATASIZEINBITS" => {
                if let Some(b) = parse_num_usize(&text) {
                    bit.size_bits = b;
                }
            }
            "OPERAND" | "BITMASK" => {
                if let Some(op) = parse_num_usize(&text) {
                    bit.bitmask_u32 = op as u32;
                    bit.bitmask = (op & 0xFF) as u8;
                }
            }
            "BITOP" | "OPERATION" => bit.bit_op = text,
            "RESULT" => bit.result = Some(text),
            "TRUESTRING" => bit.true_string = text,
            "FALSESTRING" => bit.false_string = text,
            "PARENTCMDIDHASH" => bit.parent_cmd_id = Some(text),
            _ => {}
        }
        return;
    }
    if let Some(ref mut tr) = st.cur_tracker {
        match tag {
            "TITLE" if st.cur_state.is_none() => tr.title = text,
            "DEFAULTSTRING" => tr.default_string = Some(text),
            "INITIALSTATE" => tr.initial_state_id = Some(text),
            _ => {}
        }
        return;
    }
    if let Some(ref mut cmd) = st.cur_cmd {
        match tag {
            "TITLE" => cmd.title = text,
            "DESCRIPTION" => cmd.description = text,
            "HEX" | "HEXBYTES" | "BYTESTRING" => cmd.hex_payload = decode_hex_bytes(&text),
            "SCRIPT" => cmd.script = Some(text),
            "ONSENDSCRIPT" => {
                cmd.on_send_script = Some(text.clone());
                if cmd.script.is_none() {
                    cmd.script = Some(text);
                }
            }
            "ONREPLYSCRIPT" => cmd.on_reply_script = Some(text),
            "LISTENTIMEOUT" => {
                if let Some(t) = parse_num_usize(&text) {
                    cmd.timeout_ms = t;
                }
            }
            "PACKETBODYLENGTH" => {
                if let Some(l) = parse_num_usize(&text) {
                    cmd.body_length = l;
                }
            }
            _ => {}
        }
        return;
    }
    if parent == "ADXHEADER" {
        match tag {
            "TITLE" | "DEFTITLE" => doc.title = text,
            "AUTHOR" => doc.author = text,
            "VERSION" => doc.version = text,
            "DESCRIPTION" => doc.description = text,
            "BAUD" => {
                if let Ok(b) = text.parse::<u32>() {
                    doc.baud = b;
                }
            }
            "CONNECTCMD" => doc.connect_cmd_id = Some(text),
            "MONITORCMD" => doc.monitor_cmd_id = Some(text),
            "DISCONNECTCMD" => doc.disconnect_cmd_id = Some(text),
            "PAUSECMD" => doc.pause_cmd_id = Some(text),
            "UNPAUSECMD" => doc.unpause_cmd_id = Some(text),
            "ENCRYPTION" if text == "1" || text.eq_ignore_ascii_case("true") => {
                doc.encrypted = true;
            }
            "OPENPASSWORD" if !text.is_empty() => doc.has_open_password = true,
            _ => {}
        }
    }
}

fn handle_adx_end(tag: &str, doc: &mut AdxDocument, st: &mut AdxParseBuilder) {
    match tag {
        "ADXCSENDCOMMAND" | "ADXSENDCOMMAND" | "ADXCLISTENPACKET" | "ADXLISTENPACKET"
        | "ADXCLISTENSILENCE" | "ADXCLISTEN160BAUD" | "ADXCSCRIPT" | "ADXMACRO"
        | "ADXCTRIGGER" => {
            if let Some(cmd) = st.cur_cmd.take() {
                doc.commands.push(cmd);
            }
        }
        "ADXVALUE" => {
            if let Some(val) = st.cur_val.take() {
                doc.values.push(val);
            }
        }
        "ADXBITMASK" => {
            if let Some(bit) = st.cur_bit.take() {
                doc.bitmasks.push(bit);
            }
        }
        "ADXLOOKUPTABLE" => {
            if let Some(lt) = st.cur_lookup.take() {
                doc.lookup_tables.push(lt);
            }
        }
        "ADXSTSTATE" => {
            if let (Some(ref mut tr), Some(state)) = (&mut st.cur_tracker, st.cur_state.take()) {
                tr.states.push(state);
            }
        }
        "ADXSTATETRACKER" => {
            if let Some(tr) = st.cur_tracker.take() {
                doc.state_trackers.push(tr);
            }
        }
        "ADXTROUBLECODES" => {
            if let Some(tbl) = st.cur_dtc_tbl.take() {
                doc.trouble_code_tables.push(tbl);
            }
        }
        "ADXDASHBOARD" => {
            if let Some(d) = st.cur_dashboard.take() {
                doc.dashboards.push(d);
            }
        }
        "ADXLISTVIEW" => {
            if let Some(lv) = st.cur_list_view.take() {
                doc.list_views.push(lv);
            }
        }
        "ADXHISTOGRAM" => {
            if let Some(h) = st.cur_histogram.take() {
                doc.histograms.push(h);
            }
        }
        "ADXMONITOR" | "ADXCMONITOR" => {
            if let Some(m) = st.cur_monitor.take() {
                doc.monitors.push(m);
            }
        }
        _ => {}
    }
}

/// Matches XDF table/axis `<DALINK objid="..." />` IDs and names against ADX channels.
pub fn auto_link_xdf_to_adx(maps: &[MapDef], adx: &AdxDocument) -> Vec<(String, String)> {
    let mut links = Vec::new();
    for m in maps {
        if let Some(ref da_id) = m.da_link_id {
            if let Some(ch) = adx.values.iter().find(|v| {
                v.id.eq_ignore_ascii_case(da_id) || v.title.eq_ignore_ascii_case(da_id)
            }) {
                links.push((m.id.clone(), ch.id.clone()));
            }
        }
        for ax in [&m.x_axis, &m.y_axis].into_iter().flatten() {
            if let Some(ref da_id) = ax.da_link_id {
                if let Some(ch) = adx.values.iter().find(|v| {
                    v.id.eq_ignore_ascii_case(da_id) || v.title.eq_ignore_ascii_case(da_id)
                }) {
                    links.push((format!("{}:axis", m.id), ch.id.clone()));
                }
            }
        }
    }
    links
}

