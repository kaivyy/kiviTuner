import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import type { MapDef } from '../../types/kivi.ts';
import {
  cellByteOffset,
  extractMatrixWithStatusFromRom,
  extractRawMatrixFromRom,
  formatMapDiagnosticNotice,
  isAxisRomEditable,
  readAxisValuesFromRom,
  resolveDisplayAxisLabels,
  resolveEffectiveMapAxes,
  writeAxisAndResampleToRom,
} from '../../lib/matrixRom.ts';
import { exportDefinitions, serializeMapToCsv } from '../../lib/exportHelpers.ts';
import { buildQuads, normalizeMatrixFor3D } from '../../lib/surface3d.ts';
import { effectiveAxisProvenance } from '../../lib/xdf/xdfHelpers.ts';
import { hydrateMapsAxesFromRom, resolveLinkedAxes } from '../../lib/xdf/xdfHydrate.ts';
import { blindTableToMapDef } from '../../components/modals/calibrationWorkbenchController.ts';
import { useMapStore } from '../../stores/useMapStore.ts';
import {
  buildMatrixCacheKey,
  buildSelectedMapSyncFingerprint,
  getCachedMatrix,
} from '../../stores/mapStoreState.ts';
import { extractStatusAndRawForMap } from '../../stores/slices/mapCellEditsSlice.ts';
import { bridgeExtractMapMatrixWithStatus } from '../../lib/bridge/romBridge.ts';
import { formatHeatmapCellValue } from '../../components/editor/heatmap/heatmapClipboard.ts';
import type { PatchDef } from '../../lib/xdfParser.ts';

test('Phase 1C: asymmetric 3x4 and 3x5 row-major vs column-major orientation parity across store, 3D, and CSV', async () => {
  const rom = new Uint8Array(512);
  const expected3x4 = [
    [1, 2, 3, 4],
    [5, 6, 7, 8],
    [9, 10, 11, 12],
  ];
  const expected3x5 = [
    [10, 20, 30, 40, 50],
    [60, 70, 80, 90, 100],
    [110, 120, 130, 140, 150],
  ];
  for (let r = 0; r < 3; r++) {
    for (let c = 0; c < 4; c++) {
      rom[0x20 + r * 4 + c] = expected3x4[r][c];
      rom[0x40 + c * 3 + r] = expected3x4[r][c];
    }
    for (let c = 0; c < 5; c++) {
      rom[0x80 + r * 5 + c] = expected3x5[r][c];
      rom[0xa0 + c * 3 + r] = expected3x5[r][c];
    }
  }

  const mkAxis = (addr: number, len: number, vals: number[], unit: string) => ({
    address: addr,
    length: len,
    dtype: 'u8' as const,
    endian: 'little' as const,
    scaling: { equation: 'X', unit, decimals: 0 },
    source: 'internal_pure' as const,
    provenance: 'rom_backed' as const,
    values: vals,
    labels: vals.map(String),
  });

  const colMajor3x4: MapDef = {
    id: 'cm_3x4',
    name: 'Asym ColMajor 3x4',
    category: 'Fuel',
    address: 0x40,
    rows: 3,
    cols: 4,
    dtype: 'u8',
    endian: 'little',
    column_major: true,
    scaling: { equation: 'X', unit: '%', decimals: 0 },
    x_axis: mkAxis(0x100, 4, [100, 200, 300, 400], 'TPS'),
    y_axis: mkAxis(0x110, 3, [1000, 2000, 3000], 'RPM'),
  };
  const colMajor3x5: MapDef = {
    ...colMajor3x4,
    id: 'cm_3x5',
    name: 'Asym ColMajor 3x5',
    address: 0xa0,
    rows: 3,
    cols: 5,
    x_axis: mkAxis(0x120, 5, [10, 20, 30, 40, 50], 'TPS'),
  };

  assert.deepStrictEqual(extractRawMatrixFromRom(rom, colMajor3x4), expected3x4);
  assert.deepStrictEqual(extractMatrixWithStatusFromRom(rom, colMajor3x4).matrix, expected3x4);
  assert.deepStrictEqual(extractRawMatrixFromRom(rom, colMajor3x5), expected3x5);
  assert.strictEqual(cellByteOffset(colMajor3x4, 1, 2, 1), 0x40 + 2 * 3 + 1);

  useMapStore.getState().reset();
  await useMapStore.getState().loadRomBuffer(rom, undefined, { label: 'Asym.bin' });
  useMapStore.getState().setMaps([colMajor3x4, colMajor3x5]);
  useMapStore.getState().selectMap('cm_3x4');
  const mat3x4 = await useMapStore.getState().extractMatrix(colMajor3x4);
  assert.deepStrictEqual(mat3x4, expected3x4);

  // Surface 3D preserves rows x cols logical coordinates without transposing 2D surfaces.
  const surf = normalizeMatrixFor3D(mat3x4);
  assert.strictEqual(surf.is1DRibbon, false);
  assert.strictEqual(surf.transpose1D, false);
  assert.strictEqual(surf.matrix.length, 3);
  assert.strictEqual(surf.matrix[0].length, 4);
  const quads = buildQuads(surf.matrix);
  assert.strictEqual(quads.length, (3 - 1) * (4 - 1));

  // CSV export preserves Y rows x X columns orientation and axis alignment.
  const csv = serializeMapToCsv(colMajor3x4, mat3x4);
  const lines = csv.split('\r\n');
  assert.strictEqual(lines[1], 'Y (RPM) \\ X (TPS),100,200,300,400');
  assert.strictEqual(lines[2], '1000,1,2,3,4');
  assert.strictEqual(lines[4], '3000,9,10,11,12');

  // Editing logical (row=2, col=1) writes to column-major byte 0x40 + (1*3 + 2) and syncs state.
  await useMapStore.getState().patchActiveMapCells(colMajor3x4, [{ row: 2, col: 1, value: 99 }]);
  assert.strictEqual(useMapStore.getState().activeMatrix?.[2]?.[1], 99);
  assert.strictEqual(useMapStore.getState().rawMatrix?.[2]?.[1], 99);
  assert.strictEqual(useMapStore.getState().romData?.[0x40 + 5], 99);
});

test('Phase 1C: raw vs engineering separation, edit sync, cache invalidation, and undo/redo', async () => {
  const rom = new Uint8Array(128);
  rom[0x10] = 10;
  rom[0x11] = 20;
  rom[0x20] = 4; // X axis breakpoint 0
  rom[0x21] = 8; // X axis breakpoint 1

  const scalarOrDiv: MapDef = {
    id: 'div_sync',
    name: 'Reciprocal Sync',
    category: 'Fuel',
    address: 0x10,
    rows: 1,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: '100 / X', unit: '%', decimals: 1 },
    x_axis: {
      address: 0x20,
      length: 2,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X * 10', unit: 'RPM', decimals: 0 },
      source: 'internal_pure',
      provenance: 'rom_backed',
    },
  };

  useMapStore.getState().reset();
  await useMapStore.getState().loadRomBuffer(rom, undefined, { label: 'Div.bin' });
  useMapStore.getState().setMaps([scalarOrDiv]);
  useMapStore.getState().selectMap('div_sync');
  await useMapStore.getState().extractMatrix(scalarOrDiv);

  let s = useMapStore.getState();
  assert.deepStrictEqual(s.activeMatrix, [[10, 5]]);
  assert.deepStrictEqual(s.rawMatrix, [[10, 20]]);
  assert.strictEqual(s.matrixConversionError, null);

  // Raw cell edit sets cell (0,1) to 0 -> triggers scaling failure while keeping raw values intact.
  await useMapStore.getState().patchActiveMapRawCells(s.maps[0], [{ row: 0, col: 1, value: 0 }]);
  s = useMapStore.getState();
  assert.strictEqual(s.rawMatrix?.[0]?.[1], 0);
  assert.deepStrictEqual(s.activeMatrix, [[10, 0]]);
  assert.match(s.matrixConversionError ?? '', /Division by zero|Cell \(0,1\)/i);

  // Undo clears the conversion error and restores healthy engineering values.
  assert.strictEqual(await useMapStore.getState().undoEdit(), true);
  s = useMapStore.getState();
  assert.strictEqual(s.matrixConversionError, null);
  assert.deepStrictEqual(s.activeMatrix, [[10, 5]]);

  // Redo restores the raw 0 and error status; updateMapDef fixes the equation and invalidates cache.
  assert.strictEqual(await useMapStore.getState().redoEdit(), true);
  assert.ok(useMapStore.getState().matrixConversionError);

  assert.notStrictEqual(
    buildMatrixCacheKey('d', 1, { ...scalarOrDiv, cell_equations: [{ row: 0, col: 0, equation: 'X' }] }),
    buildMatrixCacheKey('d', 1, { ...scalarOrDiv, cell_equations: [{ row: 0, col: 0, equation: 'X*2' }] })
  );

  await useMapStore.getState().updateMapDef({
    ...useMapStore.getState().maps[0],
    scaling: { equation: 'X * 2', unit: '%', decimals: 1 },
  });
  s = useMapStore.getState();
  assert.strictEqual(s.matrixConversionError, null);
  assert.deepStrictEqual(s.activeMatrix, [[20, 0]]);
  assert.deepStrictEqual(s.rawMatrix, [[10, 0]]);

  // Axis edit bumps workspaceRevision and re-hydrates ROM-backed axis values.
  const wsRevBeforeAxis = s.workspaceRevision;
  const patchedAxis = await useMapStore
    .getState()
    .patchMapAxis(s.maps[0], 'x', [100, 200], false, 'Axis edit');
  assert.strictEqual(patchedAxis, true);
  s = useMapStore.getState();
  assert.ok(s.workspaceRevision > wsRevBeforeAxis);
  assert.deepStrictEqual(s.maps[0].x_axis?.values, [100, 200]);

  // Hex byte edit updates activeMatrix, rawMatrix, workspaceRevision, and ROM-backed axes.
  const wsRevBeforeHex = s.workspaceRevision;
  assert.strictEqual(await useMapStore.getState().patchRomBytes([{ offset: 0x11, bytes: [7] }]), true);
  s = useMapStore.getState();
  assert.ok(s.workspaceRevision > wsRevBeforeHex);
  assert.deepStrictEqual(s.rawMatrix, [[10, 7]]);
  assert.deepStrictEqual(s.activeMatrix, [[20, 14]]);
});

test('Phase 1C: provenance correctness, offset-0 isolation, blind inferred axes, and XDF export parity', () => {
  const rom = new Uint8Array(128);
  rom.set([0xde, 0xad, 0xbe, 0xef], 0x00); // sentinel bytes at offset 0
  rom.set([10, 40, 25, 60], 0x20); // non-monotonic physical axis (Suzuki style)

  const inferredMap = blindTableToMapDef(
    {
      table: {
        address: 0x40,
        rows: 2,
        cols: 4,
        cell_bits: 8,
        little_endian: true,
        major_stride_bits: 0,
        minor_stride_bits: 0,
        raw_min: 1,
        raw_max: 8,
        matrix: [[1, 2, 3, 4], [5, 6, 7, 8]],
        x_axis: {
          address: 0x20,
          points: 4,
          is_16bit: false,
          little_endian: true,
          values: [10, 40, 25, 60],
          suggested_unit: 'TP',
        },
        y_axis: null,
        suggested_scaling: { equation: 'X', unit: '', decimals: 0, rationale: '' },
        label: 'Blind_2x4',
      },
      classification: null,
    },
    0
  );
  assert.strictEqual(effectiveAxisProvenance(inferredMap.x_axis), 'inferred');
  assert.strictEqual(isAxisRomEditable(inferredMap.x_axis), false);
  const inferredDisplay = resolveEffectiveMapAxes(inferredMap);
  const directDisplay = resolveDisplayAxisLabels(inferredMap);
  assert.strictEqual(directDisplay.xAxisName, inferredDisplay.xAxisName);
  assert.match(inferredDisplay.xAxisName, /Inferred/);
  assert.deepStrictEqual(inferredDisplay.xLabels, ['10', '40', '25', '60']);
  assert.strictEqual(inferredDisplay.interpolationAxes.x, null);
  assert.match(inferredDisplay.xAxisNotice ?? '', /inferred|definition/i);

  // Out-of-range ROM-backed axis preserves metadata, avoids fabricating values, and reports actionable diagnostic.
  const oobMap: MapDef = {
    ...inferredMap,
    x_axis: {
      address: 0xffe,
      length: 4,
      dtype: 'u16',
      endian: 'little',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
      source: 'internal_pure',
      provenance: 'rom_backed',
    },
  };
  const hydratedOob = hydrateMapsAxesFromRom([oobMap], rom)[0];
  const oobAxes = resolveEffectiveMapAxes(hydratedOob);
  assert.strictEqual(hydratedOob.x_axis?.raw_values?.length ?? 0, 0);
  assert.match(oobAxes.xAxisNotice ?? '', /exceeds ROM bounds/i);
  assert.match(oobAxes.xAxisNotice ?? '', /editing and interpolation disabled/i);

  // Virtual, Missing, Unresolved Linked, Fixed, and corrupt offset-0 axes never read 0xDE/0xAD.
  const defs = {
    maps: [
      {
        id: 'iso_map',
        name: 'Isolation Check',
        category: 'Test',
        address: 0x40,
        rows: 2,
        cols: 4,
        dtype: 'u8' as const,
        endian: 'little' as const,
        scaling: { equation: 'X', unit: '', decimals: 0 },
        x_axis: {
          address: 0,
          length: 4,
          dtype: 'u8' as const,
          endian: 'little' as const,
          scaling: { equation: 'X', unit: '', decimals: 0 },
          source: 'linked_function' as const,
          link_obj_id: '0xNONEXISTENT',
          provenance: 'rom_backed' as const,
        },
        y_axis: {
          address: 0,
          length: 2,
          dtype: 'u8' as const,
          endian: 'little' as const,
          scaling: { equation: 'X', unit: '', decimals: 0 },
          source: 'external' as const,
          provenance: 'virtual' as const,
        },
      },
    ],
    constants: [],
    flags: [],
    patches: [],
    checksums: [],
    functions: [],
  };
  resolveLinkedAxes(defs);
  const hydrated = hydrateMapsAxesFromRom(defs.maps, rom)[0];
  assert.strictEqual(hydrated.x_axis?.provenance, 'missing');
  assert.strictEqual(hydrated.x_axis?.raw_values?.length ?? 0, 0);
  assert.strictEqual(hydrated.y_axis?.provenance, 'virtual');
  assert.strictEqual(hydrated.y_axis?.raw_values?.length ?? 0, 0);
  assert.strictEqual(isAxisRomEditable(hydrated.x_axis), false);
  assert.strictEqual(isAxisRomEditable(hydrated.y_axis), false);

  // Fixed axis never exports as embedded ROM-backed in XDF XML.
  const fixedMap: MapDef = {
    ...hydrated,
    x_axis: {
      address: 0,
      length: 2,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
      source: 'external',
      provenance: 'fixed',
      values: [1000, 2000],
      labels: ['1000', '2000'],
    },
  };
  assert.strictEqual(isAxisRomEditable(fixedMap.x_axis), false);
  assert.throws(() => writeAxisAndResampleToRom(rom, fixedMap, 'x', [1500, 2500], false), /not ROM-backed/);
  const xdfXml = exportDefinitions([fixedMap], 'xdf', rom.length).content;
  assert.ok(!xdfXml.includes('<embedinfo type="1" />'), 'fixed axis must not export as embedinfo type=1');
});

test('Phase 1C: actionable diagnostics cover all six criteria and wire across Table, 3D, and Scalar editors', () => {
  const notice = formatMapDiagnosticNotice(
    'Cell (0,0): Division by zero',
    'Scaling conversion failed (div0) — showing raw ROM breakpoints; engineering values unavailable, axis editing and interpolation disabled. Fix the axis scaling equation in Map Properties.',
    null
  );
  assert.ok(notice);
  assert.match(notice, /Matrix scaling failed/i);
  assert.match(notice, /Z table cells affected/i);
  assert.match(notice, /raw ROM values preserved/i);
  assert.match(notice, /engineering values unavailable/i);
  assert.match(notice, /editing and interpolation disabled/i);
  assert.match(notice, /Map Properties/i);

  const viewportSrc = readFileSync('src/components/workspace/WorkspaceViewport.tsx', 'utf8');
  const tabContentSrc = readFileSync('src/components/workspace/WorkspaceTabContent.tsx', 'utf8');
  const scalarSrc = readFileSync('src/components/editor/ScalarFlagEditor.tsx', 'utf8');
  const propsModalSrc = readFileSync('src/components/modals/MapPropertiesModal.tsx', 'utf8');

  assert.match(scalarSrc, /scalar-diagnostic-notice/);
  assert.match(scalarSrc, /conversionError/);
  assert.match(viewportSrc, /<ScalarFlagEditor[\s\S]*diagnosticNotice=\{diagnosticNotice\}/);
  assert.match(viewportSrc, /<ScalarFlagEditor[\s\S]*conversionError=\{matrixConversionError\}/);
  assert.match(tabContentSrc, /<ScalarFlagEditor[\s\S]*diagnosticNotice=\{diagnosticNotice\}/);
  assert.match(tabContentSrc, /<ScalarFlagEditor[\s\S]*conversionError=\{conversionError\}/);
  assert.doesNotMatch(propsModalSrc, /address:\s*prevAxis\?\.address\s*\?\?\s*parsedAddr/);
});

test('Phase 1C Remediation C.1-C.4: address-0 InternalPure, OOB non-editability, recovery, and readAxisValuesFromRom guards', () => {
  const rom = new Uint8Array(128);
  rom.set([0xde, 0xad, 0xbe, 0xef, 0x11, 0x22, 0x33, 0x44], 0x00);
  rom.set([10, 20, 30, 40], 0x30);
  rom.set([1, 2, 3, 4], 0x40);

  // Use Proxy spy on ROM buffer to prove byte 0..3 is never accessed by offset-0 axes.
  let zeroByteRead = false;
  const spyRom = new Proxy(rom, {
    get(target, prop, receiver) {
      if (typeof prop === 'string' && /^\d+$/.test(prop) && Number(prop) < 4) {
        zeroByteRead = true;
      }
      const v = Reflect.get(target, prop, receiver);
      return typeof v === 'function' ? v.bind(target) : v;
    },
  });

  // 1. Dangerous combination: address=0, source='internal_pure', explicit provenance='rom_backed' (empty values).
  const dangerMap: MapDef = {
    id: 'danger_zero_ts',
    name: 'Danger Zero TS',
    category: 'Fuel',
    address: 0x40,
    rows: 2,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: '%', decimals: 0 },
    x_axis: {
      address: 0,
      length: 4,
      dtype: 'u8',
      endian: 'little',
      source: 'internal_pure',
      provenance: 'rom_backed',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
    },
    y_axis: {
      address: 0,
      length: 4,
      dtype: 'u8',
      endian: 'little',
      source: 'internal_pure',
      provenance: 'rom_backed',
      values: [1000, 2000, 3000, 4000],
      labels: ['1000', '2000', '3000', '4000'],
      scaling: { equation: 'X', unit: 'kPa', decimals: 0 },
    },
  };
  assert.strictEqual(effectiveAxisProvenance(dangerMap.x_axis), 'missing');
  assert.strictEqual(effectiveAxisProvenance(dangerMap.y_axis), 'fixed');
  assert.strictEqual(isAxisRomEditable(dangerMap.x_axis), false);
  assert.strictEqual(isAxisRomEditable(dangerMap.y_axis), false);
  assert.throws(() => readAxisValuesFromRom(spyRom, dangerMap.x_axis!), /offset 0x00/i);
  assert.throws(
    () => writeAxisAndResampleToRom(spyRom, dangerMap, 'x', [100, 200, 300, 400], false),
    /not ROM-backed/i
  );

  const hydratedDanger = hydrateMapsAxesFromRom([dangerMap], spyRom)[0];
  assert.strictEqual(zeroByteRead, false, 'offset-0 InternalPure+RomBacked must never read ROM byte 0');
  assert.strictEqual(hydratedDanger.x_axis?.provenance, 'missing');
  assert.strictEqual(hydratedDanger.x_axis?.raw_values?.length ?? 0, 0);
  assert.match(hydratedDanger.x_axis?.state_reason ?? '', /0x00/);
  assert.strictEqual(hydratedDanger.y_axis?.provenance, 'fixed');
  assert.deepStrictEqual(hydratedDanger.y_axis?.values, [1000, 2000, 3000, 4000]);
  assert.strictEqual(hydratedDanger.y_axis?.raw_values?.length ?? 0, 0);

  // Export must omit <embedinfo type="1" /> for address-0 axes.
  const dangerXdf = exportDefinitions([hydratedDanger], 'xdf', rom.length).content;
  assert.ok(!dangerXdf.includes('<embedinfo type="1" />'));
  assert.deepStrictEqual(Array.from(rom.slice(0, 4)), [0xde, 0xad, 0xbe, 0xef]);

  // Additional address=0 provenances must all reject readAxisValuesFromRom and isAxisRomEditable.
  for (const ax of [
    { ...dangerMap.x_axis!, provenance: 'missing' as const },
    { ...dangerMap.x_axis!, source: 'external' as const, provenance: 'virtual' as const },
    { ...dangerMap.x_axis!, source: 'external' as const, provenance: 'fixed' as const, values: [1, 2, 3, 4] },
    { ...dangerMap.x_axis!, source: 'external' as const, provenance: 'inferred' as const },
  ]) {
    assert.strictEqual(isAxisRomEditable(ax), false);
    assert.throws(() => readAxisValuesFromRom(spyRom, ax), /offset 0x00|only rom_backed/i);
  }
  assert.strictEqual(zeroByteRead, false);

  // Inferred non-zero axis is still rejected by readAxisValuesFromRom & isAxisRomEditable.
  const inferredNz = { ...dangerMap.x_axis!, address: 0x30, source: 'external' as const, provenance: 'inferred' as const };
  assert.strictEqual(isAxisRomEditable(inferredNz, rom.length), false);
  assert.throws(() => readAxisValuesFromRom(rom, inferredNz), /only rom_backed/i);

  // Valid non-zero InternalPure RomBacked succeeds.
  const validAx = { ...dangerMap.x_axis!, address: 0x30 };
  assert.strictEqual(effectiveAxisProvenance(validAx), 'rom_backed');
  assert.strictEqual(isAxisRomEditable(validAx, rom.length), true);
  assert.deepStrictEqual(readAxisValuesFromRom(rom, validAx), [10, 20, 30, 40]);

  // C.3: OOB addr == rom.length, addr > rom.length, partial OOB tail, conversion error, and recovery.
  const oobConfigs: MapDef[] = [
    { ...dangerMap, id: 'oob_eq', x_axis: { ...validAx, address: rom.length, length: 2 } },
    { ...dangerMap, id: 'oob_gt', x_axis: { ...validAx, address: rom.length + 24, length: 2 } },
    { ...dangerMap, id: 'oob_partial', x_axis: { ...validAx, address: rom.length - 1, length: 2 } },
  ];
  const hydratedOobList = hydrateMapsAxesFromRom(oobConfigs, rom);
  for (const hm of hydratedOobList) {
    assert.strictEqual(isAxisRomEditable(hm.x_axis), false);
    assert.strictEqual(isAxisRomEditable(hm.x_axis, rom.length), false);
    assert.ok(hm.x_axis?.state_reason);
    const axesDiag = resolveEffectiveMapAxes(hm);
    assert.match(axesDiag.xAxisNotice ?? '', /editing and interpolation disabled/i);
  }

  // Recovery when loaded with a larger ROM.
  const largerRom = new Uint8Array(256);
  largerRom.set([10, 20, 30, 40], rom.length - 1);
  largerRom.set([50, 60], rom.length + 24);
  const recovered = hydrateMapsAxesFromRom(hydratedOobList, largerRom);
  for (const rm of recovered) {
    assert.strictEqual(rm.x_axis?.state_reason, null);
    assert.strictEqual(isAxisRomEditable(rm.x_axis, largerRom.length), true);
  }

  // Conversion failure after raw hydration preserves raw_values and disables editability.
  const badScaleMap: MapDef = {
    ...dangerMap,
    x_axis: {
      address: 0x30,
      length: 4,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: '100 / (X - 20)', unit: '%', decimals: 1 },
      source: 'internal_pure',
      provenance: 'rom_backed',
    },
  };
  const hydratedBad = hydrateMapsAxesFromRom([badScaleMap], rom)[0];
  assert.deepStrictEqual(hydratedBad.x_axis?.raw_values, [10, 20, 30, 40]);
  assert.ok(hydratedBad.x_axis?.conversion_error);
  assert.strictEqual(isAxisRomEditable(hydratedBad.x_axis, rom.length), false);
});

function installMockTauriInternals(
  handler: (cmd: string, args: Record<string, unknown>) => unknown
): () => void {
  const g = globalThis as unknown as {
    window?: Record<string, unknown>;
    isTauri?: boolean;
  };
  const prevWindow = g.window;
  const prevIsTauri = g.isTauri;
  g.isTauri = true;
  g.window = {
    ...(prevWindow ?? {}),
    isTauri: true,
    __TAURI_INTERNALS__: {
      invoke: (cmd: string, args: Record<string, unknown> = {}) =>
        Promise.resolve(handler(cmd, args)),
      transformCallback: () => 0,
      unregisterCallback: () => undefined,
      convertFileSrc: (s: string) => s,
    },
  };
  return () => {
    if (prevWindow === undefined) {
      delete g.window;
    } else {
      g.window = prevWindow;
    }
    if (prevIsTauri === undefined) {
      delete g.isTauri;
    } else {
      g.isTauri = prevIsTauri;
    }
  };
}

function createDeferred<T>(): {
  promise: Promise<T>;
  resolve: (val: T) => void;
  reject: (err: unknown) => void;
} {
  let resolve!: (val: T) => void;
  let reject!: (err: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

test('Phase 1C Remediation D.1: buildMatrixCacheKey covers all math_vars fields, order, cell_equations, and sync fingerprint', () => {
  const baseMap: MapDef = {
    id: 'm_vars',
    name: 'Vars Map',
    category: 'Fuel',
    address: 0x40,
    rows: 2,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X * V1 + V2', unit: 'ms', decimals: 2 },
    math_vars: [
      { id: 'V1', kind: 'address', address: 0x10, size_bits: 8, flags: 0x01, link_id: 'uid1' },
      { id: 'V2', kind: 'link', address: 0x20, size_bits: 16, flags: 0x02, link_id: 'uid2' },
    ],
    cell_equations: [{ row: 0, col: 0, equation: 'X' }],
  };

  const kBase = buildMatrixCacheKey('doc-1', 3, baseMap);
  assert.strictEqual(
    kBase,
    buildMatrixCacheKey('doc-1', 3, {
      ...baseMap,
      math_vars: baseMap.math_vars?.map((v) => ({ ...v })),
      cell_equations: baseMap.cell_equations?.map((e) => ({ ...e })),
    })
  );

  // Constant math_vars array length (=2), varying individual fields:
  assert.notStrictEqual(
    kBase,
    buildMatrixCacheKey('doc-1', 3, {
      ...baseMap,
      math_vars: [{ ...baseMap.math_vars![0], address: 0x12 }, baseMap.math_vars![1]],
    })
  );
  assert.notStrictEqual(
    kBase,
    buildMatrixCacheKey('doc-1', 3, {
      ...baseMap,
      math_vars: [{ ...baseMap.math_vars![0], link_id: 'uid99' }, baseMap.math_vars![1]],
    })
  );
  assert.notStrictEqual(
    kBase,
    buildMatrixCacheKey('doc-1', 3, {
      ...baseMap,
      math_vars: [{ ...baseMap.math_vars![0], size_bits: 16 }, baseMap.math_vars![1]],
    })
  );
  assert.notStrictEqual(
    kBase,
    buildMatrixCacheKey('doc-1', 3, {
      ...baseMap,
      math_vars: [{ ...baseMap.math_vars![0], flags: 0x09 }, baseMap.math_vars![1]],
    })
  );
  assert.notStrictEqual(
    kBase,
    buildMatrixCacheKey('doc-1', 3, {
      ...baseMap,
      math_vars: [baseMap.math_vars![1], baseMap.math_vars![0]],
    })
  );
  assert.notStrictEqual(
    kBase,
    buildMatrixCacheKey('doc-1', 3, {
      ...baseMap,
      cell_equations: [{ row: 0, col: 0, equation: 'X * 2' }],
    })
  );

  // Same map.id and romRevision, changed metadata or mapsRevision -> different sync fingerprint.
  const fp1 = buildSelectedMapSyncFingerprint('doc-1', 3, 1, baseMap);
  const fp2 = buildSelectedMapSyncFingerprint('doc-1', 3, 2, baseMap);
  const fpMeta = buildSelectedMapSyncFingerprint('doc-1', 3, 1, {
    ...baseMap,
    math_vars: [{ ...baseMap.math_vars![0], address: 0x99 }, baseMap.math_vars![1]],
  });
  assert.notStrictEqual(fp1, fp2);
  assert.notStrictEqual(fp1, fpMeta);
});

test('Phase 1C Remediation D.2: interleaved browser workspaceRevision monotonicity and extraction status refresh', async () => {
  useMapStore.getState().reset();
  const donorRom = new Uint8Array(256).fill(10);
  donorRom[0x40] = 20;
  donorRom[0x41] = 25;
  const mainRom = new Uint8Array(256).fill(10);
  mainRom[0x40] = 5; // 100 / (5 - 5) -> div by zero!
  mainRom[0x41] = 15;

  await useMapStore.getState().openRomDocument(donorRom, { docId: 'donor', label: 'Donor.bin' });
  await useMapStore.getState().openRomDocument(mainRom, { docId: 'main', label: 'Main.bin' });
  await useMapStore.getState().openRomDocument(new Uint8Array(256), { docId: 'spare', label: 'Spare.bin' });
  await useMapStore.getState().switchRomDocument('main');

  const revisions: number[] = [useMapStore.getState().workspaceRevision];
  const recordMonotonic = (label: string) => {
    const rev = useMapStore.getState().workspaceRevision;
    const prev = revisions[revisions.length - 1];
    assert.ok(rev > prev, `${label}: expected workspaceRevision ${rev} > ${prev}`);
    revisions.push(rev);
  };

  const divMap: MapDef = {
    id: 'div_map',
    name: 'Divisor Map',
    category: 'Fuel',
    address: 0x40,
    rows: 1,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: '100 / (X - 5)', unit: '%', decimals: 1 },
  };

  useMapStore.getState().setMaps([divMap]);
  recordMonotonic('setMaps');
  useMapStore.getState().selectMap('div_map');
  await useMapStore.getState().extractMatrix(divMap);
  assert.ok(useMapStore.getState().matrixConversionError);
  assert.deepStrictEqual(useMapStore.getState().rawMatrix, [[5, 15]]);
  assert.deepStrictEqual(useMapStore.getState().engineeringMatrix, [[null, 10]]);

  // 2. updateMapDef
  const updatedDef = { ...divMap, description: 'v2' };
  await useMapStore.getState().updateMapDef(updatedDef);
  recordMonotonic('updateMapDef');

  // 3. fixChecksum with an active XDF checksum repairs ROM and strictly advances workspaceRevision
  useMapStore.getState().setXdfMetadata([], [
    {
      id: 'cs1',
      name: 'Sum16',
      start_address: 0x0,
      end_address: 0xff,
      store_address: 0xfe,
      data_bits: 8,
      sum_bits: 16,
      little_endian: false,
      calculation_method: 'SUM1.0',
    },
  ]);
  assert.strictEqual(await useMapStore.getState().fixChecksum(), true);
  recordMonotonic('fixChecksum');

  // 4. Close inactive document
  await useMapStore.getState().closeRomDocument('spare');
  recordMonotonic('closeRomDocument(inactive)');

  // 5. applyWorkspaceXdfPatch fixes raw cell 0x40 from 5 -> 25 => clears conversion error!
  const patchFix: PatchDef = {
    id: 'p_fix',
    name: 'FixDivisor',
    category: 'Test',
    description: '',
    entries: [{ name: 'fix', address: 0x40, patch_data: [25], base_data: [5], op: 'overwrite' }],
  };
  assert.strictEqual(await useMapStore.getState().applyWorkspaceXdfPatch(patchFix, false), true);
  recordMonotonic('applyWorkspaceXdfPatch');
  assert.strictEqual(useMapStore.getState().matrixConversionError, null);
  assert.deepStrictEqual(useMapStore.getState().engineeringMatrix, [[5, 10]]);
  assert.deepStrictEqual(useMapStore.getState().rawMatrix, [[25, 15]]);

  // Snapshot after patch so we can checkout back to broken state later.
  const snapFixed = await useMapStore.getState().commitProjectSnapshot('Fixed div');
  assert.ok(snapFixed);

  // 6. applyWorkspaceXdfPatch revert -> re-introduces conversion error & refreshes status!
  assert.strictEqual(await useMapStore.getState().applyWorkspaceXdfPatch(patchFix, true), true);
  recordMonotonic('applyWorkspaceXdfPatch(revert)');
  assert.ok(useMapStore.getState().matrixConversionError);
  assert.deepStrictEqual(useMapStore.getState().engineeringMatrix, [[null, 10]]);
  assert.deepStrictEqual(useMapStore.getState().rawMatrix, [[5, 15]]);

  // 7. checkoutProjectSnapshot restores fixed bytes and clears stale conversion error.
  assert.strictEqual(await useMapStore.getState().checkoutProjectSnapshot(snapFixed.id), true);
  recordMonotonic('checkoutProjectSnapshot(fixed)');
  assert.strictEqual(useMapStore.getState().matrixConversionError, null);
  assert.deepStrictEqual(useMapStore.getState().engineeringMatrix, [[5, 10]]);

  // Checkout back to commit 0 restores raw 5 and flags conversion error again.
  assert.strictEqual(await useMapStore.getState().checkoutProjectSnapshot(0), true);
  recordMonotonic('checkoutProjectSnapshot(0)');
  assert.ok(useMapStore.getState().matrixConversionError);
  assert.deepStrictEqual(useMapStore.getState().engineeringMatrix, [[null, 10]]);

  // Donor engineering value 20 written through target inverse of `100 / (X - 5)` encodes raw byte 10 -> engineering 20.0.
  const donorCopyMap: MapDef = { ...updatedDef, scaling: { equation: 'X', unit: 'raw', decimals: 0 } };
  const targetIdentityMap: MapDef = { ...updatedDef, scaling: { equation: '100 / (X - 5)', unit: '%', decimals: 1 } };
  assert.strictEqual(
    await useMapStore.getState().copyMapCellsFromDocument('donor', donorCopyMap, targetIdentityMap, [[0, 0]], 'Copy cell'),
    true
  );
  recordMonotonic('copyMapCellsFromDocument');
  assert.strictEqual(useMapStore.getState().matrixConversionError, null);
  assert.deepStrictEqual(useMapStore.getState().rawMatrix, [[10, 15]]);
  assert.deepStrictEqual(useMapStore.getState().engineeringMatrix, [[20, 10]]);

  // 9. loadRomBuffer advances workspaceRevision monotonically too.
  await useMapStore.getState().loadRomBuffer(new Uint8Array(256).fill(1), undefined, { label: 'Fresh.bin' });
  recordMonotonic('loadRomBuffer');
});

test('Phase 1C Remediation D.3 & D.4: async extraction/hydration race invalidation and desktop/browser conversion parity', async () => {
  useMapStore.getState().reset();
  const extractDeferredRevN = createDeferred<{
    matrix: number[][];
    engineering_matrix: Array<Array<number | null>>;
    raw_matrix: number[][];
    failed_cells: Array<[number, number]>;
    conversion_error: string | null;
  }>();
  const extractDeferredRevN1 = createDeferred<{
    matrix: number[][];
    engineering_matrix: Array<Array<number | null>>;
    raw_matrix: number[][];
    failed_cells: Array<[number, number]>;
    conversion_error: string | null;
  }>();
  const hydrateDeferredSlow = createDeferred<MapDef[]>();
  const hydrateDeferredFast = createDeferred<MapDef[]>();

  let extractStatusCount = 0;
  let hydrateCallCount = 0;
  let forceLegacyExtractError = false;

  const raceMapV1: MapDef = {
    id: 'race_map',
    name: 'Race Table',
    category: 'Fuel',
    address: 0x20,
    rows: 1,
    cols: 3,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: '100 / (X - 5)', unit: '%', decimals: 1 },
    x_axis: {
      address: 0x10,
      length: 3,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
      source: 'internal_pure',
      provenance: 'rom_backed',
    },
  };

  const cleanupTauri = installMockTauriInternals((cmd) => {
    if (cmd === 'extract_map_matrix_with_status') {
      extractStatusCount += 1;
      if (extractStatusCount === 1) return extractDeferredRevN.promise;
      if (extractStatusCount === 2) return extractDeferredRevN1.promise;
      if (forceLegacyExtractError) {
        throw new Error('unknown command extract_map_matrix_with_status');
      }
      return {
        matrix: [[20, 0, 4]],
        engineering_matrix: [[20, null, 4]],
        raw_matrix: [[10, 5, 25]],
        failed_cells: [[0, 1]],
        conversion_error: 'Cell (0,1): Division by zero',
      };
    }
    if (cmd === 'extract_map_matrix') {
      if (forceLegacyExtractError) {
        throw new Error('Division by zero');
      }
      return [[20, 0, 4]];
    }
    if (cmd === 'extract_original_map_matrix') {
      return [[20, 20, 4]];
    }
    if (cmd === 'extract_map_raw_matrix') {
      return [[10, 5, 25]];
    }
    if (cmd === 'patch_map_cells') {
      return {
        hashes: { md5: 'm2', sha1: 's2', sha256: 'h2' },
        undo: {
          can_undo: true,
          can_redo: false,
          undo_label: 'Edit',
          redo_label: null,
          undo_count: 1,
          redo_count: 0,
        },
        changed_bytes: 1,
      };
    }
    if (cmd === 'hydrate_workspace_axes') {
      hydrateCallCount += 1;
      if (hydrateCallCount === 1) return hydrateDeferredSlow.promise;
      return hydrateDeferredFast.promise;
    }
    if (cmd === 'sync_workspace_maps' || cmd === 'verify_workspace_definitions' || cmd === 'get_workspace_safety_overview') {
      return null;
    }
    return null;
  });

  try {
    useMapStore.getState().reset();
    useMapStore.setState({
      isDesktop: true,
      romLoaded: true,
      romSize: 256,
      activeDocId: 'desktop-1',
      romRevision: 1,
      mapsRevision: 1,
      maps: [raceMapV1],
      selectedMapId: 'race_map',
    });

    // 1. Start extraction for ROM revision N (=1).
    const pOldExtract = useMapStore.getState().extractMatrix(raceMapV1);
    const oldCacheKey = buildMatrixCacheKey('desktop-1', 1, raceMapV1);

    // 2. Simulate concurrent ROM edit advancing revision to N+1 (=2) and starting current extraction.
    useMapStore.setState({ romRevision: 2 });
    const pNewExtract = useMapStore.getState().extractMatrix(raceMapV1);

    // 3. Resolve older rev N extraction with stale numbers -> MUST be discarded & NOT cached!
    extractDeferredRevN.resolve({
      matrix: [[999, 999, 999]],
      engineering_matrix: [[999, 999, 999]],
      raw_matrix: [[99, 99, 99]],
      failed_cells: [],
      conversion_error: null,
    });
    await pOldExtract;
    assert.strictEqual(getCachedMatrix(oldCacheKey), undefined, 'stale extraction must not populate matrixCache');
    assert.strictEqual(useMapStore.getState().activeMatrix, null, 'stale extraction must not commit activeMatrix');

    // 4. Resolve current rev N+1 extraction (with partial conversion failure!) -> MUST commit cleanly.
    extractDeferredRevN1.resolve({
      matrix: [[20, 0, 4]],
      engineering_matrix: [[20, null, 4]],
      raw_matrix: [[10, 5, 25]],
      failed_cells: [[0, 1]],
      conversion_error: 'Cell (0,1): Division by zero',
    });
    await pNewExtract;
    assert.deepStrictEqual(useMapStore.getState().rawMatrix, [[10, 5, 25]]);
    assert.deepStrictEqual(useMapStore.getState().engineeringMatrix, [[20, null, 4]]);
    assert.deepStrictEqual(useMapStore.getState().matrixFailedCells, [[0, 1]]);
    assert.match(useMapStore.getState().matrixConversionError ?? '', /Division by zero/i);

    // 5. Out-of-order hydration test: fire updateMapDef #1 (slow), then #2 (fast), resolve #2 then #1.
    const slowDef: MapDef = {
      ...raceMapV1,
      x_axis: { ...raceMapV1.x_axis!, scaling: { equation: 'X * 10', unit: 'RPM', decimals: 0 } },
    };
    const fastDef: MapDef = {
      ...raceMapV1,
      x_axis: { ...raceMapV1.x_axis!, scaling: { equation: 'X * 100', unit: 'RPM', decimals: 0 } },
    };
    const pHydrate1 = useMapStore.getState().updateMapDef(slowDef);
    const pHydrate2 = useMapStore.getState().updateMapDef(fastDef);

    hydrateDeferredFast.resolve([
      {
        ...fastDef,
        x_axis: { ...fastDef.x_axis!, values: [1000, 2000, 3000], labels: ['1000', '2000', '3000'] },
      },
    ]);
    await pHydrate2;
    assert.deepStrictEqual(useMapStore.getState().maps[0].x_axis?.values, [1000, 2000, 3000]);

    hydrateDeferredSlow.resolve([
      {
        ...slowDef,
        x_axis: { ...slowDef.x_axis!, values: [10, 20, 30], labels: ['10', '20', '30'] },
      },
    ]);
    await pHydrate1;
    assert.deepStrictEqual(
      useMapStore.getState().maps[0].x_axis?.values,
      [1000, 2000, 3000],
      'slow older hydration response must never overwrite newer hydrated axes'
    );

    // 6. Legacy desktop extract_map_matrix fallback: preserves rawMatrix and NEVER turns raw bytes into engineeringMatrix!
    forceLegacyExtractError = true;
    const legacyBridge = await bridgeExtractMapMatrixWithStatus(raceMapV1, null);
    assert.match(legacyBridge.conversionError ?? '', /Division by zero/i);
    assert.deepStrictEqual(legacyBridge.matrix, []);
    assert.deepStrictEqual(legacyBridge.engineeringMatrix, []);
    const legacySnap = await extractStatusAndRawForMap(raceMapV1, null, [raceMapV1], true);
    assert.deepStrictEqual(legacySnap.rawMatrix, [[10, 5, 25]]);
    assert.deepStrictEqual(legacySnap.engineeringMatrix, [[null, null, null]]);
    assert.ok(legacySnap.activeMatrix.every((row) => row.every((v) => Number.isNaN(v))));

    // Browser equivalent with nonzero raw=5 failure also never puts 5 into engineeringMatrix or matrix.
    const browserRom = new Uint8Array(64);
    browserRom.set([10, 5, 25], 0x20);
    const browserRes = extractMatrixWithStatusFromRom(browserRom, raceMapV1);
    assert.deepStrictEqual(browserRes.rawMatrix, [[10, 5, 25]]);
    assert.deepStrictEqual(browserRes.engineeringMatrix, [[20, null, 5]]);
    assert.deepStrictEqual(browserRes.failedCells, [[0, 1]]);
    assert.deepStrictEqual(browserRes.matrix, [[20, 0, 5]]);
  } finally {
    cleanupTauri();
    useMapStore.getState().reset();
  }
});

test('Phase 1C Remediation Group 3: failed cell formatting shows "--" in eng/delta modes and preserves raw_dec/raw_hex, while diagnostics match non-editability', () => {
  // Failed cell (engVal=null, rawVal=20)
  assert.strictEqual(
    formatHeatmapCellValue(0, 0, 1, 'engineering', 1, [[10, 10]], 20, 'u8', null),
    '--'
  );
  assert.strictEqual(
    formatHeatmapCellValue(Number.NaN, 0, 1, 'delta', 1, [[10, 10]], 20, 'u8', null),
    '--'
  );
  assert.strictEqual(
    formatHeatmapCellValue(0, 0, 1, 'percent_delta', 1, [[10, 10]], 20, 'u8', null),
    '--'
  );
  assert.strictEqual(
    formatHeatmapCellValue(0, 0, 1, 'raw_dec', 1, [[10, 10]], 20, 'u8', null),
    '20'
  );
  assert.strictEqual(
    formatHeatmapCellValue(0, 0, 1, 'raw_hex', 1, [[10, 10]], 20, 'u8', null),
    '0x14'
  );

  // Even if stale labels exist alongside state_reason on a rom_backed axis, notice & isAxisRomEditable agree.
  const staleOobMap: MapDef = {
    id: 'stale_oob',
    name: 'Stale OOB',
    category: 'Fuel',
    address: 0x20,
    rows: 2,
    cols: 3,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: '', decimals: 0 },
    x_axis: {
      address: 0x400,
      length: 3,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
      source: 'internal_pure',
      provenance: 'rom_backed',
      values: [],
      labels: ['1000', '2000', '3000'],
      state_reason: 'ROM-backed axis at 0x400 exceeds ROM bounds',
    },
    y_axis: {
      address: 0,
      length: 2,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: '', decimals: 0 },
      source: 'external',
      provenance: 'virtual',
      state_reason: 'virtual index axis (no ROM breakpoint address)',
    },
  };
  assert.strictEqual(isAxisRomEditable(staleOobMap.x_axis, 128), false);
  assert.strictEqual(isAxisRomEditable(staleOobMap.x_axis), false);
  assert.strictEqual(isAxisRomEditable(staleOobMap.y_axis), false);
  const axes = resolveEffectiveMapAxes(staleOobMap);
  assert.deepStrictEqual(axes.xLabels, ['0', '1', '2']);
  assert.strictEqual(axes.interpolationAxes.x, null);
  assert.match(axes.xAxisNotice ?? '', /exceeds ROM bounds/i);
  assert.match(axes.xAxisNotice ?? '', /editing and interpolation disabled/i);
  assert.match(axes.yAxisNotice ?? '', /virtual index axis/i);
});

test('Phase 1C.5 New-2 & Cache Key: stale labels_from_rom scrubbed on non-rom_backed, missing notices complete, and axis fields invalidate cache', () => {
  for (const prov of ['inferred', 'virtual', 'fixed'] as const) {
    const staleMap: MapDef = {
      id: `stale_${prov}`,
      name: `Stale ${prov}`,
      category: 'Fuel',
      address: 0x20,
      rows: 2,
      cols: 3,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: '', decimals: 0 },
      x_axis: {
        address: prov === 'inferred' ? 0x40 : 0,
        length: 3,
        dtype: 'u8',
        endian: 'little',
        scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
        source: 'external',
        provenance: prov,
        labels_from_rom: true,
        values: [1000, 2000, 3000],
        labels: ['1000', '2000', '3000'],
      },
    };
    const eff = resolveEffectiveMapAxes(staleMap, 256);
    assert.deepStrictEqual(eff.xLabels, ['0', '1', '2'], `${prov} stale labels_from_rom must be suppressed`);
    assert.strictEqual(eff.interpolationAxes.x, null);
  }

  for (const reason of [
    'no valid ROM address',
    'stale ROM labels from prior buffer',
    'circular linked axis reference',
  ]) {
    const missingMap: MapDef = {
      id: 'missing_notice',
      name: 'Missing Notice',
      category: 'Fuel',
      address: 0x20,
      rows: 1,
      cols: 3,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: '', decimals: 0 },
      x_axis: {
        address: 0,
        length: 3,
        dtype: 'u8',
        endian: 'little',
        scaling: { equation: 'X', unit: '', decimals: 0 },
        source: 'external',
        provenance: 'missing',
        state_reason: reason,
      },
    };
    const disp = resolveDisplayAxisLabels(missingMap);
    assert.match(disp.xAxisNotice ?? '', new RegExp(reason, 'i'));
    assert.match(disp.xAxisNotice ?? '', /editing and physical interpolation disabled/i);
  }

  const baseAxisMap: MapDef = {
    id: 'axis_cache_map',
    name: 'Axis Cache Map',
    category: 'Fuel',
    address: 0x20,
    rows: 2,
    cols: 3,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: '', decimals: 0 },
    x_axis: {
      address: 0x40,
      length: 3,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
      source: 'internal_pure',
      provenance: 'rom_backed',
      provenance_unverified: false,
      labels_from_rom: true,
    },
    y_axis: {
      address: 0x50,
      length: 2,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: 'kPa', decimals: 0 },
      source: 'internal_pure',
      provenance: 'rom_backed',
    },
  };
  const baseKey = buildMatrixCacheKey('doc-1', 1, baseAxisMap);
  assert.notStrictEqual(
    baseKey,
    buildMatrixCacheKey('doc-1', 1, {
      ...baseAxisMap,
      x_axis: { ...baseAxisMap.x_axis!, provenance: 'inferred' },
    })
  );
  assert.notStrictEqual(
    baseKey,
    buildMatrixCacheKey('doc-1', 1, {
      ...baseAxisMap,
      x_axis: { ...baseAxisMap.x_axis!, provenance_unverified: true },
    })
  );
  assert.notStrictEqual(
    baseKey,
    buildMatrixCacheKey('doc-1', 1, {
      ...baseAxisMap,
      x_axis: { ...baseAxisMap.x_axis!, labels_from_rom: false },
    })
  );
  assert.notStrictEqual(
    baseKey,
    buildMatrixCacheKey('doc-1', 1, {
      ...baseAxisMap,
      y_axis: { ...baseAxisMap.y_axis!, state_reason: 'OOB' },
    })
  );
  assert.notStrictEqual(
    baseKey,
    buildMatrixCacheKey('doc-1', 1, {
      ...baseAxisMap,
      y_axis: { ...baseAxisMap.y_axis!, conversion_error: 'Division by zero' },
    })
  );
});
