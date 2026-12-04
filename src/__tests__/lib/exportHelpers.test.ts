import test from 'node:test';
import assert from 'node:assert/strict';
import { exportDefinitions, serializeMapToCsv } from '../../lib/exportHelpers.ts';
import type { MapDef } from '../../types/kivi.ts';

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

test('Phase 1C.5 New-2: exportDefinitions suppresses stale labels_from_rom on non-rom_backed axes', () => {
  const mapWithMixedAxes: MapDef = {
    id: 'mix_1',
    name: 'Mixed Stale Axes',
    category: 'Fuel',
    address: 0x100,
    rows: 2,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: 'AFR', decimals: 1 },
    x_axis: {
      address: 0x40,
      length: 2,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
      source: 'external',
      provenance: 'inferred',
      labels_from_rom: true,
      values: [999, 1999],
      labels: ['999', '1999'],
    },
    y_axis: {
      address: 0,
      length: 2,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: '%', decimals: 0 },
      source: 'external',
      provenance: 'fixed',
      labels_from_rom: false,
      values: [20, 80],
      labels: ['20', '80'],
    },
  };

  const { content } = exportDefinitions([mapWithMixedAxes], 'xdf', 0x4000);
  assert.ok(!content.includes('value="999"'), 'stale inferred ROM-derived labels must be suppressed');
  assert.ok(content.includes('value="20"') && content.includes('value="80"'), 'static fixed labels must export');
});

test('Phase 1C.2 New-3: serializeMapToCsv scrubs stale OOB labels when romLength is supplied', () => {
  const oobCsvMap: MapDef = {
    id: 'csv_oob',
    name: 'CSV OOB',
    category: 'Fuel',
    address: 0x00,
    rows: 1,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: 'AFR', decimals: 1 },
    x_axis: {
      address: 0x200, // OOB for 64-byte ROM
      length: 2,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
      source: 'internal_pure',
      provenance: 'rom_backed',
      labels_from_rom: true,
      values: [900, 1800],
      labels: ['900', '1800'],
    },
  };

  const csv = serializeMapToCsv(oobCsvMap, [[14.7, 14.5]], null, 64);
  assert.ok(!csv.includes('900') && !csv.includes('1800'), 'CSV header must scrub OOB stale ROM labels');
  assert.ok(csv.includes('0,1'), 'CSV header must fall back to neutral index labels');
});
