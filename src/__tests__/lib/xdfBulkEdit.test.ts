import test from 'node:test';
import assert from 'node:assert/strict';
import type { MapDef } from '../../types/kivi.ts';
import { bulkEditMapsTs } from '../../lib/xdfBulkEdit.ts';

function makeMap(id: string, address: number, readOnly = false): MapDef {
  return {
    id,
    name: `Map ${id}`,
    category: 'Default',
    address,
    rows: 4,
    cols: 4,
    dtype: 'u16',
    endian: 'big',
    read_only: readOnly,
    scaling: { equation: 'X', unit: 'raw', decimals: 0 },
    x_axis: {
      address: address + 0x100,
      length: 4,
      dtype: 'u16',
      endian: 'big',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
      values: [],
    },
  };
}

test('xdfBulkEdit skips read-only maps by default and applies shift, sign, endian, visibility, and category when forced or writable', () => {
  const maps = [makeMap('w', 0x1000, false), makeMap('ro', 0x2000, true)];

  const shifted = bulkEditMapsTs(maps, null, { shift_address: 0x100 }, false);
  assert.equal(shifted.report.updated_count, 1);
  assert.equal(shifted.report.skipped_read_only, 1);
  assert.equal(shifted.maps[0].address, 0x1100);
  assert.equal(shifted.maps[0].x_axis?.address, 0x1200);
  assert.equal(shifted.maps[1].address, 0x2000);

  const forced = bulkEditMapsTs(shifted.maps, ['ro'], { set_signed: true }, true);
  assert.equal(forced.report.updated_count, 1);
  assert.equal(forced.maps[1].dtype, 'i16');

  const vis = bulkEditMapsTs(forced.maps, null, { set_visibility_level: 4 }, true);
  assert.equal(vis.maps[0].vis_level, 4);

  const clampedVis = bulkEditMapsTs(vis.maps, null, { set_visibility_level: 99 }, true);
  assert.equal(clampedVis.maps[0].vis_level, 10);

  const le = bulkEditMapsTs(clampedVis.maps, ['w'], { set_little_endian: true }, false);
  assert.equal(le.maps[0].endian, 'little');

  const cat = bulkEditMapsTs(le.maps, ['w'], { set_category: 'Fuel' }, false);
  assert.equal(cat.maps[0].category, 'Fuel');
});
