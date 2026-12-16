use kivi_core::types::Endian;
use kivi_defs::model::{Definitions, FlagDef};
use kivi_defs::xdf::{apply_xdf_merge, parse_xdf_full, preview_xdf_merge, resolve_xdf_includes};
use kivi_defs::xdf_export::export_xdf_definitions;

const XDF_MERGE_PARITY_FIXTURE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<XDFFORMAT version="1.80">
  <XDFHEADER>
    <fileversion>2.1</fileversion>
    <defguid>{11111111-2222-3333-4444-555555555555}</defguid>
    <deftitle>Wave3 Extended XDF Parity</deftitle>
    <openpassword>open_pw</openpassword>
    <modifypassword>edit_pw</modifypassword>
    <BASEOFFSET>0x1000</BASEOFFSET>
    <INCLUDE path="common_axes.xdf" flags="0x1" />
    <INCLUDEOVERRIDE path="common_axes.xdf" id="0x99" srcid="0x10" />
    <MERGE file="stock_base.xdf" guid="{AAAA-BBBB}">
      <MAP kind="0" from="0x10" to="0x20" />
    </MERGE>
    <SYNCGROUP name="SG1" desc="Sync Desc" flags="0x1">
      <SYNCEDITEM ID="0x100" />
    </SYNCGROUP>
    <CATEGORY index="0x0" name="Fuel" />
  </XDFHEADER>
  <XDFCONSTANT uniqueid="0x50" flags="0x30">
    <title>Range Const</title>
    <EMBEDDEDDATA mmedaddress="0x10" mmedelementsizebits="8" />
    <rangelow>10</rangelow>
    <rangehigh>200</rangehigh>
    <MATH equation="X" />
  </XDFCONSTANT>
  <XDFFLAG uniqueid="0x51">
    <title>Flag Default</title>
    <EMBEDDEDDATA mmedaddress="0x12" mmedelementsizebits="8" mmedtypeflags="0x02" />
    <mask>0x04</mask>
  </XDFFLAG>
  <XDFFUNCTION uniqueid="0x52">
    <title>MAF Curve</title>
    <description>Transfer</description>
    <XDFAXIS id="x"><EMBEDDEDDATA mmedaddress="0x20" mmedelementsizebits="8" mmedcolcount="2" /><indexcount>2</indexcount><MATH equation="X" /></XDFAXIS>
    <XDFAXIS id="y"><EMBEDDEDDATA mmedaddress="0x22" mmedelementsizebits="8" mmedcolcount="2" /><indexcount>2</indexcount><MATH equation="X" /></XDFAXIS>
  </XDFFUNCTION>
  <XDFTABLE uniqueid="0x100">
    <title>Main VE</title>
    <XDFLOOKUPTABLE id="inl_t" flags="0x04">
      <title>Inline Modes</title>
      <tableentry input="1" output="Sport" />
    </XDFLOOKUPTABLE>
    <XDFAXIS id="z" vislevel="7">
      <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="8" mmedrowcount="1" mmedcolcount="2" />
      <MATH equation="X" />
    </XDFAXIS>
  </XDFTABLE>
</XDFFORMAT>"#;

#[test]
fn parses_inline_table_lookup_flag_endian_and_exports_directives() {
    assert_eq!(FlagDef::default().endian, Endian::Little);

    let defs = parse_xdf_full(XDF_MERGE_PARITY_FIXTURE).expect("parse xdf merge parity fixture");
    assert_eq!(defs.header.file_version.as_deref(), Some("2.1"));
    assert_eq!(defs.header.base_offset, 0x1000);
    assert!(defs.header.has_open_password);
    assert!(defs.header.has_modify_password);
    assert_eq!(defs.constants[0].address, 0x1010);
    assert!(defs.constants[0].use_low_range && defs.constants[0].use_high_range);
    assert_eq!(defs.sync_groups[0].description, "Sync Desc");
    assert_eq!(defs.functions[0].description, "Transfer");
    assert_eq!(defs.maps[0].vis_level, 7);

    // Inline <XDFLOOKUPTABLE> inside <XDFTABLE> must attach to table.inline_lookup
    assert!(defs.maps[0].inline_lookup.is_some(), "XDFTABLE inline lookup must attach to map");
    assert!(defs.maps[0].disable_arbitrary_input);
    assert!(defs.lookup_tables.is_empty(), "table-inline lookup must not leak globally");

    let exported = export_xdf_definitions(&defs, "Wave3 Export");
    assert!(exported.contains("<tableentry input="), "export must use <tableentry>");
    assert!(exported.contains("<INCLUDE path=\"common_axes.xdf\""), "export must preserve <INCLUDE>");
    assert!(exported.contains("<INCLUDEOVERRIDE "), "export must preserve <INCLUDEOVERRIDE>");
    assert!(exported.contains("<MERGE file=\"stock_base.xdf\""), "export must preserve <MERGE>");
    assert!(exported.contains("<description>Transfer</description>"), "export must preserve function description");
    assert!(exported.contains("<BASEOFFSET offset=\"0\" subtract=\"0\""), "export must normalize BASEOFFSET to prevent double-shifting");

    let reparsed = parse_xdf_full(&exported).expect("reparse exported");
    assert_eq!(reparsed.constants[0].address, defs.constants[0].address);
    assert_eq!(reparsed.includes.len(), 1);
    assert_eq!(reparsed.include_overrides.len(), 1);
    assert_eq!(reparsed.merges.len(), 1);
    assert_eq!(reparsed.functions[0].description, "Transfer");
}

#[test]
fn resolve_includes_and_merge_propagate_checksums_sync_groups_categories_and_guid_collisions() {
    let sub_xml = r#"<XDFFORMAT version="1.80">
      <XDFHEADER>
        <defguid>{11111111-2222-3333-4444-555555555555}</defguid>
        <CATEGORY index="0x0" name="SubCat" />
        <SYNCGROUP name="SubSync" desc="From Sub"><SYNCEDITEM ID="0x70" /></SYNCGROUP>
      </XDFHEADER>
      <XDFFUNCTION uniqueid="0x71"><title>SubFn</title><XDFAXIS id="x"><indexcount>1</indexcount><MATH equation="X"/></XDFAXIS></XDFFUNCTION>
      <XDFLOOKUPTABLE id="sub_lt"><tableentry input="0" output="Off"/></XDFLOOKUPTABLE>
      <XDFCHECKSUM uniqueid="0x72"><title>SubSum</title><REGION datastart="0x0" dataend="0xF" storeaddress="0x10" datasizebits="8" storesizebits="8" calculationmethod="SUM" /></XDFCHECKSUM>
    </XDFFORMAT>"#;

    let root_xml = r#"<XDFFORMAT version="1.80">
      <XDFHEADER>
        <defguid>{11111111-2222-3333-4444-555555555555}</defguid>
        <INCLUDE path="sub.xdf" flags="0x1" />
      </XDFHEADER>
    </XDFFORMAT>"#;

    let (included, _warnings) = resolve_xdf_includes(root_xml, |_| Ok(sub_xml.to_string())).expect("includes");
    assert_eq!(included.checksums.len(), 1, "includes must propagate checksums");
    assert_eq!(included.sync_groups.len(), 1, "includes must propagate sync_groups");
    assert_eq!(included.categories.len(), 1, "includes must propagate categories");

    let target: Definitions = parse_xdf_full(root_xml).unwrap();
    let incoming: Definitions = parse_xdf_full(sub_xml).unwrap();
    let preview = preview_xdf_merge(&target, &incoming);
    assert!(preview.iter().any(|e| e.kind == "checksum"), "preview must include checksums");
    assert!(preview.iter().any(|e| e.kind == "sync_group"), "preview must include sync_groups");
    assert!(preview.iter().any(|e| e.kind == "guid_collision"), "preview must detect GUID collisions");

    let mut target_mut = target;
    let merged = apply_xdf_merge(&mut target_mut, &incoming, "sub.xdf", None, true);
    assert!(merged >= 4);
    assert_eq!(target_mut.checksums.len(), 1);
    assert_eq!(target_mut.sync_groups.len(), 1);
    assert_eq!(target_mut.functions.len(), 1);
    assert_eq!(target_mut.lookup_tables.len(), 1);
}
