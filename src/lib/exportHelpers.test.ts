import test from 'node:test';
import assert from 'node:assert/strict';
import { exportDefinitions } from './exportHelpers.ts';
import type { MapDef } from '../types/kivi.ts';

test('exportDefinitions emits valid <tableentry> tags and preserves BASEOFFSET', () => {
  const sampleMap: MapDef = {
    id: 'map_1',
    name: 'Fuel Target',
    category: 'Fuel',
    address: 0x2000,
    rows: 1,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: 'AFR', decimals: 1 },
  };
  const { content } = exportDefinitions([sampleMap], 'xdf', 0x4000, {
    header: {
      title: 'Export Parity',
      description: '',
      author: 'kiviTuner',
      base_offset: 0x1000,
      base_subtract: false,
    },
    lookupTables: [
      {
        id: 'mode_lkp',
        title: 'Modes',
        flags: 0,
        entries: [{ input: '0', output: 'Eco' }, { input: '1', output: 'Sport' }],
      },
    ],
  });

  assert.ok(content.includes('<tableentry input="0" output="Eco"'), 'must emit <tableentry>');
  assert.ok(!content.includes('<ROW val='), 'must not emit <ROW> inside <XDFLOOKUPTABLE>');
  assert.ok(
    content.includes('<BASEOFFSET offset="4096" subtract="0" />'),
    'must preserve header base_offset rather than resetting to 0'
  );
});
