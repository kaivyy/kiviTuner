import test from 'node:test';
import assert from 'node:assert/strict';
import {
  readRawValue,
  writeRawValue,
  checkedAxisElementByteOffset,
  checkedCellByteOffset,
  checkedDtypeByteSize,
  evaluateScaling,
  invertScaling,
  extractMatrixFromRom,
  extractMatrixWithStatusFromRom,
  extractRawMatrixFromRom,
  writeMatrixToRom,
  writeCellsToRom,
  writeRawCellsToRom,
  MAX_REVERT_CELLS,
  revertMapCellsBytes,
  isAxisRomEditable,
  generateAxisLabels,
  resolveDisplayAxisLabels,
  resolveEffectiveMapAxes,
} from '../../lib/matrixRom.ts';
import type { DType, MapDef } from '../../types/kivi';

test('readRawValue and writeRawValue: round-trips u8 and u16', () => {
  const buf = new Uint8Array(8);

  // u8
  writeRawValue(buf, 0, 200, 'u8');
  assert.strictEqual(readRawValue(buf, 0, 'u8'), 200);

  // u16 little endian
  writeRawValue(buf, 2, 45000, 'u16', 'little');
  assert.strictEqual(readRawValue(buf, 2, 'u16', 'little'), 45000);

  // u16 big endian
  writeRawValue(buf, 4, 32100, 'u16', 'big');
  assert.strictEqual(readRawValue(buf, 4, 'u16', 'big'), 32100);
});

test('evaluateScaling and invertScaling: handles linear equations', () => {
  // X * 0.5
  assert.strictEqual(evaluateScaling(200, 'X * 0.5'), 100);
  assert.strictEqual(invertScaling(100, 'X * 0.5'), 200);

  // X * 0.25
  assert.strictEqual(evaluateScaling(80, 'X * 0.25'), 20);
  assert.strictEqual(invertScaling(20, 'X * 0.25'), 80);

  // Raw X
  assert.strictEqual(evaluateScaling(123, 'X'), 123);
  assert.strictEqual(invertScaling(123, 'X'), 123);
});

test('extractMatrixFromRom and writeMatrixToRom: round-trips 2D maps', () => {
  const rom = new Uint8Array(256);
  const map: MapDef = {
    id: 'test_map',
    name: 'Test Map',
    category: 'Fuel',
    address: 0,
    rows: 2,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X * 0.5', unit: '%', decimals: 1 },
  };

  // Pre-fill rom bytes with 20, 40, 60, 80
  rom[0] = 20; // scaled: 10
  rom[1] = 40; // scaled: 20
  rom[2] = 60; // scaled: 30
  rom[3] = 80; // scaled: 40

  const matrix = extractMatrixFromRom(rom, map);
  assert.deepStrictEqual(matrix, [
    [10, 20],
    [30, 40],
  ]);

  // Modify cell
  matrix[0][1] = 25; // raw should become 50
  const updatedRom = writeMatrixToRom(rom, map, matrix);
  assert.strictEqual(updatedRom[1], 50);
});

test('generateAxisLabels: creates realistic RPM and TPS labels', () => {
  const { xLabels, yLabels, xAxisName, yAxisName } = generateAxisLabels(4, 4, 'Main Fuel');
  assert.strictEqual(xAxisName, 'TPS (%)');
  assert.strictEqual(yAxisName, 'RPM');
  assert.strictEqual(xLabels.length, 4);
  assert.strictEqual(yLabels.length, 4);
  assert.strictEqual(xLabels[0], '0%');
  assert.strictEqual(xLabels[3], '100%');
  assert.strictEqual(yLabels[0], '800');
  assert.strictEqual(yLabels[3], '8000');
});

test('readRawValue, writeRawValue, and stride decoding handle u32, i32, f32 LE/BE and affine equations', () => {
  const buf = new Uint8Array(32);

  writeRawValue(buf, 0, 305419896, 'u32', 'big');
  assert.strictEqual(readRawValue(buf, 0, 'u32', 'big'), 305419896);

  writeRawValue(buf, 4, -123456, 'i32', 'little');
  assert.strictEqual(readRawValue(buf, 4, 'i32', 'little'), -123456);

  writeRawValue(buf, 8, 12.5, 'f32', 'little');
  assert.ok(Math.abs(readRawValue(buf, 8, 'f32', 'little') - 12.5) < 1e-5);

  writeRawValue(buf, 12, -3.25, 'f32', 'big');
  assert.ok(Math.abs(readRawValue(buf, 12, 'f32', 'big') + 3.25) < 1e-5);

  // Affine scaling: X * 0.5 + 10
  assert.strictEqual(evaluateScaling(20, 'X * 0.5 + 10'), 20);
  assert.strictEqual(invertScaling(20, 'X * 0.5 + 10'), 20);

  // Stride-aware extraction (minor_stride_bits=16 for u8 every 2 bytes)
  const stridedRom = new Uint8Array([10, 0xff, 20, 0xff, 30, 0xff, 40, 0xff]);
  const stridedMap: MapDef = {
    id: 'strided',
    name: 'Strided Table',
    category: 'Fuel',
    address: 0,
    rows: 2,
    cols: 2,
    dtype: 'u8',
    endian: 'big',
    minor_stride_bits: 16,
    major_stride_bits: 32,
    scaling: { equation: 'X', unit: '%', decimals: 0 },
    x_axis: {
      address: 0,
      length: 2,
      dtype: 'u16',
      endian: 'big',
      scaling: { equation: 'X', unit: 'TPS', decimals: 0 },
      values: [10, 90],
      provenance: 'fixed',
    },
    y_axis: {
      address: 0,
      length: 2,
      dtype: 'u16',
      endian: 'big',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
      values: [1000, 6000],
      provenance: 'fixed',
    },
  };
  assert.deepStrictEqual(extractMatrixFromRom(stridedRom, stridedMap), [
    [10, 20],
    [30, 40],
  ]);

  const labels = resolveDisplayAxisLabels(stridedMap);
  assert.deepStrictEqual(labels.xLabels, ['10', '90']);
  assert.deepStrictEqual(labels.yLabels, ['1000', '6000']);
  assert.ok(labels.xAxisName.includes('TPS'));
  assert.ok(labels.yAxisName.includes('RPM'));
});

test('resolveDisplayAxisLabels and resolveEffectiveMapAxes never fabricate 800..8000', () => {
  const unlabelledMap: MapDef = {
    id: 'nolabel',
    name: 'Fuel Map 2D',
    category: 'Fuel',
    address: 0,
    rows: 4,
    cols: 4,
    dtype: 'u8',
    endian: 'big',
    scaling: { equation: 'X', unit: '%', decimals: 0 },
  };
  const disp = resolveDisplayAxisLabels(unlabelledMap);
  assert.deepStrictEqual(disp.xLabels, ['0', '1', '2', '3']);
  assert.deepStrictEqual(disp.yLabels, ['0', '1', '2', '3']);

  const eff = resolveEffectiveMapAxes(unlabelledMap);
  assert.deepStrictEqual(eff.xLabels, ['0', '1', '2', '3']);
  assert.deepStrictEqual(eff.yLabels, ['0', '1', '2', '3']);
  assert.deepStrictEqual(eff.interpolationAxes, { x: null, y: null });

  const rpm16kMap: MapDef = {
    ...unlabelledMap,
    x_axis: {
      address: 0x100,
      length: 4,
      dtype: 'u16',
      endian: 'little',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
      values: [4000, 8000, 12000, 16000],
      labels: ['4000', '8000', '12000', '16000'],
      provenance: 'rom_backed',
    },
  };
  const eff16k = resolveEffectiveMapAxes(rpm16kMap);
  assert.deepStrictEqual(eff16k.xLabels, ['4000', '8000', '12000', '16000']);
  assert.deepStrictEqual(eff16k.interpolationAxes.x, [4000, 8000, 12000, 16000]);
});

test('extractRawMatrixFromRom, writeCellsToRom, writeRawCellsToRom, and revertMapCellsBytes are byte-exact', () => {
  const stockRom = new Uint8Array([11, 22, 33, 44, 0xaa, 0xbb]);
  const mapDef: MapDef = {
    id: 'lossy_ts',
    name: 'Lossy TS',
    category: 'Fuel',
    address: 0,
    rows: 2,
    cols: 2,
    dtype: 'u8',
    endian: 'big',
    scaling: { equation: 'X * 0.3', unit: 'ms', decimals: 1 },
  };

  assert.deepStrictEqual(extractRawMatrixFromRom(stockRom, mapDef), [
    [11, 22],
    [33, 44],
  ]);

  // Sparse scaled edit leaves unselected cells & trailing bytes bit-exact
  const edited = writeCellsToRom(stockRom, mapDef, [{ row: 0, col: 1, value: 15.0 }]);
  assert.strictEqual(edited[0], 11);
  assert.strictEqual(edited[1], 50);
  assert.strictEqual(edited[2], 33);
  assert.strictEqual(edited[3], 44);
  assert.strictEqual(edited[4], 0xaa);
  assert.strictEqual(edited[5], 0xbb);

  // Direct raw edit
  const rawEdited = writeRawCellsToRom(edited, mapDef, [{ row: 1, col: 0, value: 250 }]);
  assert.strictEqual(rawEdited[2], 250);

  // Byte-exact revert restores stockRom identically
  const reverted = revertMapCellsBytes(rawEdited, stockRom, mapDef, null);
  assert.deepStrictEqual(Array.from(reverted), Array.from(stockRom));
});

test('extractMatrixFromRom & writeMatrixToRom honor cell_equations, <VAR> address/link, ADDRESS(4), and THAT()', () => {
  const rom = new Uint8Array(64);
  // Linked scalar constant at 0x20 = raw 10 -> physical 5 (X * 0.5)
  rom[0x20] = 10;
  // Direct address var at 0x30 (u8) = 2
  rom[0x30] = 2;
  // Main 1x2 table at 0x00: cells [4, 6]
  rom[0x00] = 4;
  rom[0x01] = 6;

  const linkedConst: MapDef = {
    id: 'const_20',
    unique_id: '0x200',
    name: 'Linked Factor',
    category: 'Fuel',
    address: 0x20,
    rows: 1,
    cols: 1,
    dtype: 'u8',
    endian: 'little',
    kind: 'constant',
    scaling: { equation: 'X * 0.5', unit: '', decimals: 1 },
  };

  const mainTable: MapDef = {
    id: 'main_tbl',
    unique_id: '0x300',
    name: 'Main Table',
    category: 'Fuel',
    address: 0x00,
    rows: 1,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X * L + A', unit: '', decimals: 1 },
    cell_equations: [{ row: 0, col: 1, equation: 'X * THAT("0x200"; 0; 0; FALSE)' }],
    math_vars: [
      { id: 'L', kind: 'link', address: null, size_bits: 8, flags: 0, link_id: '0x200' },
      { id: 'A', kind: 'address', address: 0x30, size_bits: 8, flags: 0, link_id: null },
    ],
  };

  const allMaps = [linkedConst, mainTable];
  const mat = extractMatrixFromRom(rom, mainTable, allMaps);
  // Cell (0,0): 4 * 5 + 2 = 22
  // Cell (0,1): 6 * 5 = 30
  assert.deepStrictEqual(mat, [[22, 30]]);

  // Modify matrix cleanly using writeMatrixToRom (must invert per-cell equation & math_vars!)
  const updatedRom = writeMatrixToRom(rom, mainTable, [[42, 45]], allMaps);
  // (42 - 2) / 5 = 8; 45 / 5 = 9
  assert.strictEqual(updatedRom[0x00], 8);
  assert.strictEqual(updatedRom[0x01], 9);
});

test('Phase 1B: extractMatrixWithStatusFromRom preserves raw cells on scaling error and reports status', () => {
  const rom = new Uint8Array([10, 0, 25]);
  const mapDef: MapDef = {
    id: 'div_zero_test',
    name: 'DivZeroMap',
    category: 'Fuel',
    address: 0,
    rows: 1,
    cols: 3,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: '100 / X', unit: '%', decimals: 1 },
  };

  const res = extractMatrixWithStatusFromRom(rom, mapDef);
  assert.ok(res.conversionError !== null && res.conversionError.length > 0);
  // Healthy cells converted (100/10=10, 100/25=4); failed cell preserves raw=0 rather than bogus calculated value
  assert.deepStrictEqual(res.matrix, [[10, 0, 4]]);
});

test('Phase 1B: resolveEffectiveMapAxes keeps physical non-ascending labels, guards interpolation, and surfaces raw fallback on error', () => {
  const nonAscMap: MapDef = {
    id: 'non_asc',
    name: 'NonAsc',
    category: 'Fuel',
    address: 0x100,
    rows: 1,
    cols: 4,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: '', decimals: 1 },
    x_axis: {
      address: 0x20,
      length: 4,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: 'TP', decimals: 1 },
      values: [100, 80, 80, 40],
      labels: ['100.0', '80.0', '80.0', '40.0'],
      source: 'internal_pure',
      provenance: 'rom_backed',
    },
    y_axis: {
      address: 0,
      length: 1,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: '', decimals: 0 },
      values: [],
      source: 'external',
      provenance: 'virtual',
    },
  };

  const effNonAsc = resolveEffectiveMapAxes(nonAscMap);
  assert.deepStrictEqual(effNonAsc.xLabels, ['100.0', '80.0', '80.0', '40.0']);
  assert.strictEqual(effNonAsc.interpolationAxes.x, null);
  assert.strictEqual(effNonAsc.xAxisProvenance, 'rom_backed');
  assert.strictEqual(effNonAsc.yAxisProvenance, 'virtual');
  assert.strictEqual(effNonAsc.xAxisNotice, null);
  assert.strictEqual(effNonAsc.yAxisNotice, null);

  const errMap: MapDef = {
    ...nonAscMap,
    cols: 2,
    x_axis: {
      address: 0x40,
      length: 2,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: '100 / X', unit: '%', decimals: 1 },
      values: [],
      raw_values: [10, 0],
      labels: [],
      conversion_error: "scaling '100 / X' failed at index 1: Division by zero",
      state_reason: "scaling '100 / X' failed at index 1: Division by zero",
      source: 'internal_pure',
      provenance: 'rom_backed',
    },
  };
  const effErr = resolveEffectiveMapAxes(errMap);
  assert.deepStrictEqual(effErr.xLabels, ['10', '0']);
  assert.strictEqual(effErr.xAxisName, 'X (raw)');
  assert.match(effErr.xAxisNotice ?? '', /showing raw ROM breakpoints/i);

  assert.strictEqual(isAxisRomEditable(nonAscMap.x_axis), true);
  assert.strictEqual(isAxisRomEditable(nonAscMap.y_axis), false);
  assert.strictEqual(
    isAxisRomEditable({
      address: 0,
      length: 4,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: '', decimals: 0 },
      values: [10, 20, 30, 40],
      source: 'external',
      provenance: 'fixed',
    }),
    false
  );
  assert.strictEqual(isAxisRomEditable(null), false);
});

test('Phase 1C.6: checked offsets reject negative strides, OOB indices, and invalid matrices instead of clamping to 0', () => {
  const rom = new Uint8Array(64);
  assert.strictEqual(
    checkedAxisElementByteOffset(
      {
        address: 0,
        length: 4,
        dtype: 'u8',
        endian: 'little',
        scaling: { equation: 'X', unit: '', decimals: 0 },
        source: 'internal_pure',
        provenance: 'rom_backed',
      },
      4,
      64
    ),
    null
  );
  assert.strictEqual(
    checkedAxisElementByteOffset(
      {
        address: 62,
        length: 2,
        dtype: 'u16',
        endian: 'little',
        scaling: { equation: 'X', unit: '', decimals: 0 },
        source: 'internal_pure',
        provenance: 'rom_backed',
      },
      1,
      64
    ),
    null
  );

  const negMap: MapDef = {
    id: 'neg_2d',
    name: 'Neg 2D',
    category: 'Fuel',
    address: 0,
    rows: 2,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    major_stride_bits: -16,
    minor_stride_bits: -8,
    scaling: { equation: 'X', unit: '', decimals: 0 },
  };
  assert.strictEqual(checkedCellByteOffset(negMap, 1, 1, 64), null);

  const rwMap: MapDef = {
    id: 'dim_chk',
    name: 'Dim Chk',
    category: 'Fuel',
    address: 0x10,
    rows: 2,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: '', decimals: 0 },
  };
  assert.throws(() => writeMatrixToRom(rom, rwMap, [[1, 2]]), /dimensions/i);
  assert.throws(() => writeMatrixToRom(rom, rwMap, [[1, Number.NaN], [3, 4]]), /finite/i);
});

test('Phase 1C.2 New-2: resolveDisplayAxisLabels prioritizes OOB notice over stale conversion_error raw values', () => {
  const shrunkMap: MapDef = {
    id: 'shrunk_oob',
    name: 'Shrunk OOB Map',
    category: 'Fuel',
    address: 0x00,
    rows: 1,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: 'raw', decimals: 0 },
    x_axis: {
      address: 0x80, // OOB for 64-byte ROM
      length: 2,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: '100 / X', unit: '%', decimals: 1 },
      values: [],
      raw_values: [10, 0],
      labels: [],
      labels_from_rom: true,
      conversion_error: "scaling '100 / X' failed at index 1: Division by zero",
      state_reason: "scaling '100 / X' failed at index 1: Division by zero",
      source: 'internal_pure',
      provenance: 'rom_backed',
    },
  };

  const eff = resolveEffectiveMapAxes(shrunkMap, 64);
  assert.deepStrictEqual(eff.xLabels, ['0', '1']);
  assert.match(eff.xAxisNotice ?? '', /exceeds ROM bounds/i);
  assert.strictEqual(eff.interpolationAxes.x, null);
});

test('G11.1 Cross-runtime parity: revertMapCellsBytes & checkedCellByteOffset validate coordinates, bounds, dtype width, overflow, and atomicity', () => {
  const stockRom = new Uint8Array([10, 20, 30, 40, 50, 60, 70, 80]);
  const editedRom = new Uint8Array([1, 2, 3, 4, 5, 6, 7, 8]);
  const editedSnapshot = new Uint8Array(editedRom);

  const map2x2: MapDef = {
    id: 'rev_2x2',
    name: 'Revert 2x2',
    category: 'Fuel',
    address: 2,
    rows: 2,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: '', decimals: 0 },
  };

  // Valid partial cell restore leaves untouched neighbors & original buffer immutable
  const partial = revertMapCellsBytes(editedRom, stockRom, map2x2, [[0, 1]]);
  assert.deepStrictEqual(Array.from(partial), [1, 2, 3, 40, 5, 6, 7, 8]);
  assert.deepStrictEqual(editedRom, editedSnapshot);

  // Explicit empty cell list is a benign no-op
  const emptyList = revertMapCellsBytes(editedRom, stockRom, map2x2, []);
  assert.deepStrictEqual(emptyList, editedSnapshot);

  // Negative, float, NaN, and out-of-range coordinates reject atomically
  for (const badCoord of [
    [-1, 0],
    [0, -1],
    [1.5, 0],
    [Number.NaN, 0],
    [2, 0],
    [0, 2],
  ] as Array<[number, number]>) {
    assert.throws(
      () => revertMapCellsBytes(editedRom, stockRom, map2x2, [badCoord]),
      /invalid|outside ROM bounds/i,
      `expected bad coord (${badCoord[0]},${badCoord[1]}) to reject`
    );
  }

  // Out-of-bounds ROM offset, truncated multi-byte u16/u32 width, and shorter originalRom
  const oobU16: MapDef = {
    ...map2x2,
    address: 7,
    rows: 1,
    cols: 1,
    dtype: 'u16',
  };
  assert.strictEqual(checkedCellByteOffset(oobU16, 0, 0, editedRom.length), null);
  assert.throws(() => revertMapCellsBytes(editedRom, stockRom, oobU16, null), /outside ROM bounds/i);

  const shortStock = new Uint8Array([10, 20, 30]);
  assert.throws(() => revertMapCellsBytes(editedRom, shortStock, map2x2, [[1, 1]]), /outside ROM bounds/i);

  // Invalid element width (runtime corrupt dtype)
  assert.strictEqual(checkedDtypeByteSize('bad_width' as unknown as DType), null);
  const badDtypeMap: MapDef = { ...map2x2, dtype: 'bad_width' as unknown as DType };
  assert.throws(() => revertMapCellsBytes(editedRom, stockRom, badDtypeMap, [[0, 0]]), /Invalid element dtype/i);

  // Overflowing offset arithmetic (address or stride overflow)
  const overflowAddrMap: MapDef = {
    ...map2x2,
    address: Number.MAX_SAFE_INTEGER,
    major_stride_bits: 64,
  };
  assert.strictEqual(checkedCellByteOffset(overflowAddrMap, 1, 1, 1024), null);
  assert.throws(() => revertMapCellsBytes(editedRom, stockRom, overflowAddrMap, null), /invalid|outside ROM bounds/i);

  const hugeStrideMap: MapDef = {
    ...map2x2,
    address: 0,
    major_stride_bits: Number.MAX_SAFE_INTEGER,
  };
  assert.strictEqual(checkedCellByteOffset(hugeStrideMap, 1, 0, 1024), null);
  assert.throws(() => revertMapCellsBytes(editedRom, stockRom, hugeStrideMap, null), /invalid|outside ROM bounds/i);

  // Mixed valid + invalid cell collection MUST reject atomically without restoring the valid cell
  const partialOobMap: MapDef = {
    ...map2x2,
    address: 6, // (0,0)=6 valid, (0,1)=7 valid, (1,0)=8 OOB!
  };
  assert.throws(
    () => revertMapCellsBytes(editedRom, stockRom, partialOobMap, [[0, 0], [1, 0]]),
    /outside ROM bounds/i
  );
  assert.throws(
    () => revertMapCellsBytes(editedRom, stockRom, map2x2, [[0, 0], [0, 99]]),
    /invalid|outside ROM bounds/i
  );
  assert.deepStrictEqual(editedRom, editedSnapshot);
});

test('G11.2-B Boundary Parity: revertMapCellsBytes enforces unified 65,536 limit without silent truncation or partial writes', () => {
  assert.strictEqual(MAX_REVERT_CELLS, 65_536);
  const romSize = 270_000;
  const stockRom = new Uint8Array(romSize);
  const editedRom = new Uint8Array(romSize);
  for (let i = 0; i < romSize; i++) {
    stockRom[i] = (i * 13 + 7) & 0xff;
    editedRom[i] = (stockRom[i] ^ 0xff) & 0xff;
  }
  const editedSnap = new Uint8Array(editedRom);

  const map256x256: MapDef = {
    id: 'map_256x256',
    name: 'Full 256x256',
    category: 'Fuel',
    address: 0,
    rows: 256,
    cols: 256,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: '', decimals: 0 },
  };

  // Empty & single cell
  assert.deepStrictEqual(revertMapCellsBytes(editedRom, stockRom, map256x256, []), editedSnap);
  const oneCell = revertMapCellsBytes(editedRom, stockRom, map256x256, [[12, 34]]);
  assert.strictEqual(oneCell[12 * 256 + 34], stockRom[12 * 256 + 34]);
  assert.strictEqual(oneCell[0], editedSnap[0]);

  // Duplicate coordinates cleanly deduplicate
  const dupCell = revertMapCellsBytes(editedRom, stockRom, map256x256, [[0, 0], [0, 0]]);
  assert.strictEqual(dupCell[0], stockRom[0]);

  // Large supported full-map (64x256 = 16,384 cells) & exact 65,536 boundary
  const map64x256: MapDef = { ...map256x256, id: 'map_64x256', rows: 64, cols: 256 };
  const revertedLarge = revertMapCellsBytes(editedRom, stockRom, map64x256, null);
  assert.deepStrictEqual(revertedLarge.slice(0, 16_384), stockRom.slice(0, 16_384));
  assert.strictEqual(revertedLarge[16_384], editedSnap[16_384]);

  const revertedExact = revertMapCellsBytes(editedRom, stockRom, map256x256, null);
  assert.deepStrictEqual(revertedExact.slice(0, 65_536), stockRom.slice(0, 65_536));
  assert.strictEqual(revertedExact[65_536], editedSnap[65_536]);

  // Already-stock benign no-op revert returns unchanged stock bytes
  assert.deepStrictEqual(revertMapCellsBytes(revertedExact, stockRom, map256x256, null), revertedExact);

  // Full-map 65,537 cells & larger 512x512 reject BEFORE copying or partial writes
  const map65537: MapDef = { ...map256x256, id: 'map_65537', rows: 1, cols: 65_537 };
  assert.throws(
    () => revertMapCellsBytes(editedRom, stockRom, map65537, null),
    /exceeds maximum supported revert limit/i
  );
  const map512x512: MapDef = { ...map256x256, id: 'map_512x512', rows: 512, cols: 512 };
  assert.throws(
    () => revertMapCellsBytes(editedRom, stockRom, map512x512, null),
    /exceeds maximum supported revert limit/i
  );

  // Explicit 65,537-cell list rejects cleanly
  const explicit65537: Array<[number, number]> = new Array(65_537).fill([0, 0]);
  assert.throws(
    () => revertMapCellsBytes(editedRom, stockRom, map256x256, explicit65537),
    /exceeds maximum supported limit/i
  );

  // Invalid coords near 65,536 boundary & mixed valid + invalid fail atomically
  assert.throws(
    () => revertMapCellsBytes(editedRom, stockRom, map256x256, [[255, 256]]),
    /outside ROM bounds/i
  );
  assert.throws(
    () => revertMapCellsBytes(editedRom, stockRom, map256x256, [[0, 0], [255, 256]]),
    /outside ROM bounds/i
  );
  assert.deepStrictEqual(editedRom, editedSnap);

  // Truncated ROM / stock buffer on full 65,536 map fails atomically
  assert.throws(
    () => revertMapCellsBytes(new Uint8Array(65_535), stockRom, map256x256, null),
    /outside ROM bounds/i
  );
  assert.throws(
    () => revertMapCellsBytes(editedRom, new Uint8Array(65_535), map256x256, null),
    /outside ROM bounds/i
  );

  // Subsequent valid retry after failure succeeds cleanly
  const retried = revertMapCellsBytes(editedRom, stockRom, map256x256, [[255, 255]]);
  assert.strictEqual(retried[65_535], stockRom[65_535]);
  assert.strictEqual(retried[0], editedSnap[0]);
});
