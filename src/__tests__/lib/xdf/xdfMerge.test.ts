import { describe, it } from 'node:test';
import assert from 'node:assert/strict';
import { parseXdfFull } from '../../../lib/xdfParser.ts';
import {
  applyXdfMergeTs,
  bridgeApplyXdfMerge,
  bridgePreviewXdfMerge,
  bridgeResolveXdfIncludes,
  previewXdfMergeTs,
} from '../../../lib/xdf/xdfMerge.ts';

const ROOT_XDF = `<XDFFORMAT version="1.80">
  <XDFHEADER>
    <deftitle>Base</deftitle>
    <DEFGUID>GUID-SHARED-123</DEFGUID>
  </XDFHEADER>
  <INCLUDE path="child.xdf" flags="0x0" />
  <XDFTABLE uniqueid="0x1"><title>Main Fuel</title><XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x100" mmedelementsizebits="8"/><indexcount>1</indexcount></XDFAXIS></XDFTABLE>
</XDFFORMAT>`;

const CHILD_XDF = `<XDFFORMAT version="1.80">
  <XDFHEADER><deftitle>Child</deftitle></XDFHEADER>
  <XDFTABLE uniqueid="0x2"><title>Child Timing</title><XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x200" mmedelementsizebits="8"/><indexcount>1</indexcount></XDFAXIS></XDFTABLE>
</XDFFORMAT>`;

const INCOMING_MERGE_XDF = `<XDFFORMAT version="1.80">
  <XDFHEADER>
    <deftitle>Incoming</deftitle>
    <DEFGUID>GUID-SHARED-123</DEFGUID>
  </XDFHEADER>
  <XDFTABLE uniqueid="0x1"><title>Main Fuel Rev2</title><XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x100" mmedelementsizebits="8"/><indexcount>1</indexcount></XDFAXIS></XDFTABLE>
  <XDFCONSTANT uniqueid="0x9"><title>Rev Limit</title><EMBEDDEDDATA mmedaddress="0x300" mmedelementsizebits="16"/></XDFCONSTANT>
</XDFFORMAT>`;

describe('xdfMerge', () => {
  it('resolves browser-supplied XDF includes and propagates tables', async () => {
    const out = await bridgeResolveXdfIncludes(ROOT_XDF, null, { 'child.xdf': CHILD_XDF }, false);
    assert.equal(out.warnings.length, 0);
    assert.equal(out.payload.maps.length, 2);
    assert.ok(out.payload.maps.some((m) => m.name === 'Child Timing'));
  });

  it('previews GUID collision and Selective Merge add vs overwrite', async () => {
    const base = parseXdfFull(ROOT_XDF);
    const inc = parseXdfFull(INCOMING_MERGE_XDF);
    const preview = previewXdfMergeTs(base, inc);
    assert.ok(preview.some((p) => p.kind === 'guid_collision'));
    assert.ok(preview.some((p) => p.kind === 'table' && p.action === 'overwrite'));
    assert.ok(preview.some((p) => p.kind === 'constant' && p.action === 'add'));

    const bridgedPreview = await bridgePreviewXdfMerge(base, INCOMING_MERGE_XDF);
    assert.equal(bridgedPreview.length, preview.length);

    const applied = await bridgeApplyXdfMerge(base, INCOMING_MERGE_XDF, 'inc.xdf', true, ['0x9']);
    assert.equal(applied.merged_count, 1);
    assert.ok(applied.payload.maps.some((m) => m.name === 'Rev Limit'));
    assert.ok(applied.payload.maps.some((m) => m.name === 'Main Fuel'));

    const allCount = applyXdfMergeTs(base, inc, 'inc.xdf', true, null);
    assert.equal(allCount, 2);
  });
});
