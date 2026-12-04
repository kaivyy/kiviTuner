import { test } from 'node:test';
import assert from 'node:assert/strict';
import { exportDefinitions } from '../../lib/exportHelpers.ts';
import { parseXdfFull, hydrateMapsAxesFromRom } from '../../lib/xdfParser.ts';
import { effectiveAxisProvenance } from '../../lib/xdf/xdfHelpers.ts';
import {
  isAxisRomEditable,
  readAxisValuesFromRom,
  resolveDisplayAxisLabels,
  resolveEffectiveMapAxes,
  writeAxisAndResampleToRom,
} from '../../lib/matrixRom.ts';
import type { AxisDef, MapDef } from '../../types/kivi.ts';

function createSentinelRom(len = 256): Uint8Array {
  const rom = new Uint8Array(len).fill(0x55);
  rom.set([0xde, 0xad, 0xbe, 0xef, 0x11, 0x22, 0x33, 0x44], 0x00);
  // X breakpoints @0x40 (u16 LE): [100, 200, 300, 400], eq "X * 2" -> [200, 400, 600, 800]
  [100, 200, 300, 400].forEach((v, i) => {
    rom[0x40 + i * 2] = v & 0xff;
    rom[0x40 + i * 2 + 1] = (v >> 8) & 0xff;
  });
  // Y breakpoints @0x50 (u8): [10, 20, 30], eq "X * 10" -> [100, 200, 300]
  rom.set([10, 20, 30], 0x50);
  // Z data @0x60 (3x4 u8)
  for (let i = 0; i < 12; i++) rom[0x60 + i] = i + 1;
  return rom;
}

function makeInferredAxis(addr: number, len: number, unit: string, vals: number[]): AxisDef {
  return {
    address: addr,
    length: len,
    dtype: len === 4 ? 'u16' : 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit, decimals: 0 },
    values: [...vals],
    raw_values: [...vals],
    labels: vals.map((v) => String(v)),
    source: 'external',
    provenance: 'inferred',
    state_reason: 'Heuristically inferred axis from blind scan',
  };
}

function makeRomX(): AxisDef {
  return {
    address: 0x40,
    length: 4,
    dtype: 'u16',
    endian: 'little',
    scaling: { equation: 'X * 2', unit: 'RPM', decimals: 0 },
    source: 'internal_pure',
    provenance: 'rom_backed',
  };
}

function makeRomY(): AxisDef {
  return {
    address: 0x50,
    length: 3,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X * 10', unit: 'kPa', decimals: 0 },
    source: 'internal_pure',
    provenance: 'rom_backed',
  };
}

function baseMap(id: string, x_axis?: AxisDef | null, y_axis?: AxisDef | null): MapDef {
  return {
    id,
    name: `Map ${id}`,
    category: 'Calibration',
    address: 0x60,
    rows: 3,
    cols: 4,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: 'mg', decimals: 0 },
    x_axis,
    y_axis,
  };
}

test('Phase 1C.1: XDF round-trip persists Inferred axes cleanly and blocks ROM read/write', () => {
  const rom = createSentinelRom();
  const maps: MapDef[] = [
    baseMap('inf_x', makeInferredAxis(0x1100, 4, 'RPM_INF', [1100, 2200, 3300, 4400]), makeRomY()),
    baseMap('inf_y', makeRomX(), makeInferredAxis(0x1200, 3, 'LOAD_INF', [15, 45, 90])),
    baseMap(
      'inf_both',
      makeInferredAxis(0x1300, 4, 'RPM_B', [800, 1600, 3200, 6400]),
      makeInferredAxis(0x1400, 3, 'TP_B', [10, 50, 100])
    ),
  ];

  const xml = exportDefinitions(maps, 'xdf', rom.length).content;
  assert.ok(xml.includes('<KIVIMETA provenance="inferred" />'));
  assert.ok(xml.includes('mmedaddress="0x1100"'));
  assert.ok(xml.includes('mmedaddress="0x1200"'));
  assert.ok(xml.includes('mmedaddress="0x1300"'));
  assert.ok(xml.includes('mmedaddress="0x1400"'));

  const parsed = parseXdfFull(xml);
  const hydrated = hydrateMapsAxesFromRom(parsed.maps, rom);
  assert.strictEqual(hydrated.length, 3);

  const rx1 = hydrated[0].x_axis!;
  const ry1 = hydrated[0].y_axis!;
  assert.strictEqual(effectiveAxisProvenance(rx1), 'inferred');
  assert.strictEqual(rx1.address, 0x1100);
  assert.deepStrictEqual(rx1.values, [1100, 2200, 3300, 4400]);
  assert.deepStrictEqual(rx1.labels, ['1100', '2200', '3300', '4400']);
  assert.strictEqual(rx1.raw_values?.length ?? 0, 0);
  assert.strictEqual(rx1.scaling.unit, 'RPM_INF');
  assert.strictEqual(isAxisRomEditable(rx1, rom.length), false);
  assert.throws(() => readAxisValuesFromRom(rom, rx1), /not readable|inferred/i);
  assert.throws(
    () => writeAxisAndResampleToRom(rom, hydrated[0], 'x', [1, 2, 3, 4], false),
    /not ROM-backed/i
  );

  assert.strictEqual(effectiveAxisProvenance(ry1), 'rom_backed');
  assert.strictEqual(ry1.address, 0x50);
  assert.deepStrictEqual(ry1.raw_values, [10, 20, 30]);
  assert.deepStrictEqual(ry1.values, [100, 200, 300]);
  assert.strictEqual(isAxisRomEditable(ry1, rom.length), true);
  assert.deepStrictEqual(readAxisValuesFromRom(rom, ry1), [100, 200, 300]);
  const updatedRom = writeAxisAndResampleToRom(rom, hydrated[0], 'y', [150, 250, 350], false);
  assert.deepStrictEqual(Array.from(updatedRom.slice(0x50, 0x53)), [15, 25, 35]);

  // inf_y & inf_both
  assert.strictEqual(hydrated[1].x_axis?.provenance, 'rom_backed');
  assert.strictEqual(isAxisRomEditable(hydrated[1].x_axis, rom.length), true);
  assert.strictEqual(hydrated[1].y_axis?.provenance, 'inferred');
  assert.strictEqual(hydrated[1].y_axis?.address, 0x1200);
  assert.strictEqual(isAxisRomEditable(hydrated[1].y_axis, rom.length), false);

  assert.strictEqual(hydrated[2].x_axis?.provenance, 'inferred');
  assert.strictEqual(hydrated[2].y_axis?.provenance, 'inferred');
  assert.strictEqual(isAxisRomEditable(hydrated[2].x_axis, rom.length), false);
  assert.strictEqual(isAxisRomEditable(hydrated[2].y_axis, rom.length), false);
});

test('Phase 1C.1: all 10 axis provenance states round-trip safely through TypeScript XDF pipeline', () => {
  const rom = createSentinelRom();
  const maps: MapDef[] = [
    baseMap('valid', makeRomX(), makeRomY()),
    baseMap('fixed', {
      address: 0,
      length: 4,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: 'deg', decimals: 0 },
      values: [100, 200, 300, 400],
      labels: ['100', '200', '300', '400'],
      source: 'external',
      provenance: 'fixed',
    }),
    baseMap(
      'virt_miss',
      {
        address: 0,
        length: 4,
        dtype: 'u8',
        endian: 'little',
        scaling: { equation: 'X', unit: '', decimals: 0 },
        source: 'external',
        provenance: 'virtual',
      },
      {
        address: 0,
        length: 3,
        dtype: 'u8',
        endian: 'little',
        scaling: { equation: 'X', unit: '', decimals: 0 },
        source: 'external',
        provenance: 'missing',
      }
    ),
    baseMap('unsup', {
      address: 0x40,
      length: 4,
      dtype: 'u8',
      endian: 'little',
      scaling: { equation: 'X', unit: '', decimals: 0 },
      source: 'external',
      provenance: 'unsupported',
    }),
    baseMap(
      'addr0',
      {
        address: 0,
        length: 4,
        dtype: 'u8',
        endian: 'little',
        scaling: { equation: 'X', unit: '', decimals: 0 },
        source: 'internal_pure',
        provenance: 'rom_backed',
      },
      {
        address: 0,
        length: 3,
        dtype: 'u8',
        endian: 'little',
        scaling: { equation: 'X', unit: '', decimals: 0 },
        values: [500, 1000, 1500],
        labels: ['500', '1000', '1500'],
        source: 'internal_pure',
        provenance: 'rom_backed',
      }
    ),
    baseMap('oob', {
      address: 0x300,
      length: 4,
      dtype: 'u16',
      endian: 'little',
      scaling: { equation: 'X', unit: '', decimals: 0 },
      source: 'internal_pure',
      provenance: 'rom_backed',
    }),
  ];

  const xml = exportDefinitions(maps, 'xdf', rom.length).content;
  assert.ok(!xml.includes('mmedaddress="0x0"'));

  const parsed = parseXdfFull(xml);
  const hydrated = hydrateMapsAxesFromRom(parsed.maps, rom);
  assert.strictEqual(hydrated.length, 6);

  assert.strictEqual(hydrated[0].x_axis?.provenance, 'rom_backed');
  assert.strictEqual(isAxisRomEditable(hydrated[0].x_axis, rom.length), true);
  assert.strictEqual(hydrated[0].y_axis?.provenance, 'rom_backed');
  assert.strictEqual(isAxisRomEditable(hydrated[0].y_axis, rom.length), true);

  assert.strictEqual(hydrated[1].x_axis?.provenance, 'fixed');
  assert.deepStrictEqual(hydrated[1].x_axis?.values, [100, 200, 300, 400]);
  assert.strictEqual(isAxisRomEditable(hydrated[1].x_axis, rom.length), false);

  assert.strictEqual(hydrated[2].x_axis?.provenance, 'virtual');
  assert.strictEqual(isAxisRomEditable(hydrated[2].x_axis, rom.length), false);
  assert.strictEqual(hydrated[2].y_axis?.provenance, 'missing');
  assert.strictEqual(isAxisRomEditable(hydrated[2].y_axis, rom.length), false);

  assert.strictEqual(hydrated[3].x_axis?.provenance, 'unsupported');
  assert.strictEqual(hydrated[3].x_axis?.address, 0);
  assert.strictEqual(isAxisRomEditable(hydrated[3].x_axis, rom.length), false);

  assert.strictEqual(hydrated[4].x_axis?.provenance, 'missing');
  assert.strictEqual(hydrated[4].x_axis?.values?.length ?? 0, 0);
  assert.strictEqual(isAxisRomEditable(hydrated[4].x_axis, rom.length), false);
  assert.strictEqual(hydrated[4].y_axis?.provenance, 'fixed');
  assert.deepStrictEqual(hydrated[4].y_axis?.values, [500, 1000, 1500]);
  assert.strictEqual(isAxisRomEditable(hydrated[4].y_axis, rom.length), false);

  assert.strictEqual(hydrated[5].x_axis?.provenance, 'rom_backed');
  assert.strictEqual(hydrated[5].x_axis?.address, 0x300);
  assert.match(hydrated[5].x_axis?.state_reason ?? '', /exceeds ROM bounds/i);
  assert.strictEqual(isAxisRomEditable(hydrated[5].x_axis, rom.length), false);

  // Offset 0 sentinel bytes remain untouched
  assert.deepStrictEqual(Array.from(rom.slice(0, 4)), [0xde, 0xad, 0xbe, 0xef]);
});

test('Phase 1C.1: legacy, stripped, malformed, unknown, duplicate, and conflicting metadata never promote to RomBacked', () => {
  const rom = createSentinelRom();

  // Stripped metadata stays valid standard XDF XML
  const exported = exportDefinitions(
    [baseMap('stripped', makeInferredAxis(0x40, 4, 'RPM', [100, 200, 300, 400]))],
    'xdf',
    rom.length
  ).content;
  const stripped = exported
    .split(/\r?\n/)
    .filter((l) => !l.includes('<KIVIMETA'))
    .join('\n');
  const parsedStripped = parseXdfFull(stripped);
  assert.strictEqual(parsedStripped.maps.length, 1);
  assert.strictEqual(parsedStripped.maps[0].x_axis?.address, 0x40);

  // Adversarial cases
  const xmlAdversarial = `
  <XDFFORMAT version="1.70">
    <XDFTABLE uniqueid="0x1">
      <title>Malformed + Unknown</title>
      <XDFAXIS id="x">
        <KIVIMETA />
        <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="4" />
        <indexcount>4</indexcount>
      </XDFAXIS>
      <XDFAXIS id="y">
        <KIVIMETA provenance="unknown_future_prov" />
        <EMBEDDEDDATA mmedaddress="0x50" mmedelementsizebits="8" mmedrowcount="3" />
        <indexcount>3</indexcount>
      </XDFAXIS>
      <XDFAXIS id="z">
        <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" />
      </XDFAXIS>
    </XDFTABLE>
    <XDFTABLE uniqueid="0x2">
      <title>Duplicate + Conflicting</title>
      <XDFAXIS id="x">
        <KIVIMETA provenance="rom_backed" />
        <KIVIMETA provenance="rom_backed" />
        <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="4" />
        <indexcount>4</indexcount>
      </XDFAXIS>
      <XDFAXIS id="y">
        <KIVIMETA provenance="inferred" />
        <KIVIMETA provenance="rom_backed" />
        <EMBEDDEDDATA mmedaddress="0x50" mmedelementsizebits="8" mmedrowcount="3" />
        <indexcount>3</indexcount>
      </XDFAXIS>
      <XDFAXIS id="z">
        <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" />
      </XDFAXIS>
    </XDFTABLE>
    <XDFTABLE uniqueid="0x3">
      <title>RomBacked@0 + Legacy</title>
      <XDFAXIS id="x">
        <KIVIMETA provenance="rom_backed" />
        <EMBEDDEDDATA mmedaddress="0x0" mmedelementsizebits="8" mmedcolcount="4" />
        <indexcount>4</indexcount>
      </XDFAXIS>
      <XDFAXIS id="y">
        <embedinfo type="1" />
        <EMBEDDEDDATA mmedaddress="0x50" mmedelementsizebits="8" mmedrowcount="3" />
        <indexcount>3</indexcount>
      </XDFAXIS>
      <XDFAXIS id="z">
        <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" />
      </XDFAXIS>
    </XDFTABLE>
  </XDFFORMAT>`;

  const hydrated = hydrateMapsAxesFromRom(parseXdfFull(xmlAdversarial).maps, rom);
  assert.strictEqual(hydrated.length, 3);

  for (const ax of [
    hydrated[0].x_axis!,
    hydrated[0].y_axis!,
    hydrated[1].x_axis!,
    hydrated[1].y_axis!,
    hydrated[2].x_axis!,
  ]) {
    assert.notStrictEqual(ax.provenance, 'rom_backed');
    assert.strictEqual(ax.raw_values?.length ?? 0, 0);
    assert.strictEqual(isAxisRomEditable(ax, rom.length), false);
    assert.throws(() => readAxisValuesFromRom(rom, ax));
  }
  assert.strictEqual(hydrated[0].x_axis?.provenance, 'unsupported');
  assert.strictEqual(hydrated[0].y_axis?.provenance, 'unsupported');
  assert.strictEqual(hydrated[1].x_axis?.provenance, 'unsupported');
  assert.strictEqual(hydrated[1].y_axis?.provenance, 'unsupported');
  assert.strictEqual(hydrated[2].x_axis?.provenance, 'missing');

  // Legacy Y axis without <KIVIMETA> stays ROM-readable & hydrated, but provenance_unverified=true blocks ROM writes until verified.
  assert.strictEqual(hydrated[2].y_axis?.provenance, 'rom_backed');
  assert.strictEqual(hydrated[2].y_axis?.provenance_unverified, true);
  assert.strictEqual(isAxisRomEditable(hydrated[2].y_axis, rom.length), false);
  assert.deepStrictEqual(hydrated[2].y_axis?.values, [10, 20, 30]);
  assert.deepStrictEqual(readAxisValuesFromRom(rom, hydrated[2].y_axis!), [10, 20, 30]);
});

test('Phase 1C.2 P1-1: rehydration clears stale ROM labels, guards interpolation/export, preserves Fixed/Virtual static labels, and recovers cleanly', () => {
  const bigRom = createSentinelRom(1024);
  [10, 20, 30, 40].forEach((v, i) => {
    bigRom[0x300 + i * 2] = v & 0xff;
    bigRom[0x300 + i * 2 + 1] = (v >> 8) & 0xff;
  });
  const smallRom = createSentinelRom(256);

  const oobMap = baseMap('p1_1_oob', {
    address: 0x300,
    length: 4,
    dtype: 'u16',
    endian: 'little',
    scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
    source: 'internal_pure',
    provenance: 'rom_backed',
  });
  const fixedMap = baseMap('p1_1_fixed', {
    address: 0,
    length: 4,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: 'deg', decimals: 0 },
    values: [10, 20, 30, 40],
    labels: ['10', '20', '30', '40'],
    source: 'external',
    provenance: 'fixed',
  });
  const virtualMap = baseMap('p1_1_virtual', {
    address: 0,
    length: 4,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: '', decimals: 0 },
    labels: ['Idx0', 'Idx1', 'Idx2', 'Idx3'],
    source: 'external',
    provenance: 'virtual',
  });

  // 1. Hydrate valid axis from larger ROM.
  let maps = hydrateMapsAxesFromRom([oobMap, fixedMap, virtualMap], bigRom);
  assert.deepStrictEqual(maps[0].x_axis?.values, [10, 20, 30, 40]);
  assert.deepStrictEqual(maps[0].x_axis?.labels, ['10', '20', '30', '40']);
  assert.strictEqual(maps[0].x_axis?.labels_from_rom, true);
  assert.deepStrictEqual(resolveEffectiveMapAxes(maps[0], bigRom.length).interpolationAxes.x, [10, 20, 30, 40]);

  // Immediate synchronous OOB check even BEFORE re-hydration using romLength:
  const syncOob = resolveEffectiveMapAxes(maps[0], smallRom.length);
  assert.strictEqual(syncOob.interpolationAxes.x, null);
  assert.deepStrictEqual(syncOob.xLabels, ['0', '1', '2', '3']);
  assert.match(syncOob.xAxisNotice ?? '', /exceeds ROM bounds/i);
  assert.ok(!exportDefinitions([maps[0]], 'xdf', smallRom.length).content.includes('<LABEL '));

  // 2. Rehydrate against smaller ROM -> stale values, raw_values, and labels cleared.
  maps = hydrateMapsAxesFromRom(maps, smallRom);
  const oobX = maps[0].x_axis!;
  assert.strictEqual(oobX.provenance, 'rom_backed');
  assert.strictEqual(oobX.values?.length ?? 0, 0);
  assert.strictEqual(oobX.raw_values?.length ?? 0, 0);
  assert.strictEqual(oobX.labels?.length ?? 0, 0);
  assert.strictEqual(oobX.labels_from_rom, false);
  assert.strictEqual(isAxisRomEditable(oobX, smallRom.length), false);

  const effSmall = resolveEffectiveMapAxes(maps[0], smallRom.length);
  assert.strictEqual(effSmall.interpolationAxes.x, null);
  assert.deepStrictEqual(effSmall.xLabels, ['0', '1', '2', '3']);
  assert.match(effSmall.xAxisNotice ?? '', /exceeds ROM bounds/i);
  assert.match(effSmall.xAxisNotice ?? '', /raw and engineering breakpoints unavailable/i);

  // 3. Exported XDF must not emit stale <LABEL> entries for OOB axis.
  const oobExport = exportDefinitions([maps[0]], 'xdf', smallRom.length).content;
  assert.ok(!oobExport.includes('<LABEL '));

  // 4. Fixed and Virtual static labels remain intact cleanly.
  assert.deepStrictEqual(maps[1].x_axis?.labels, ['10', '20', '30', '40']);
  assert.deepStrictEqual(maps[2].x_axis?.labels, ['Idx0', 'Idx1', 'Idx2', 'Idx3']);
  assert.deepStrictEqual(resolveDisplayAxisLabels(maps[1]).xLabels, ['10', '20', '30', '40']);
  assert.deepStrictEqual(resolveDisplayAxisLabels(maps[2]).xLabels, ['Idx0', 'Idx1', 'Idx2', 'Idx3']);
  assert.strictEqual(resolveEffectiveMapAxes(maps[2]).interpolationAxes.x, null);
  const staticExport = exportDefinitions([maps[1], maps[2]], 'xdf', smallRom.length).content;
  assert.ok(staticExport.includes('<LABEL index="0" value="10" />'));
  assert.ok(staticExport.includes('<LABEL index="0" value="Idx0" />'));

  // 5. Recovery on larger ROM restores valid hydration & editability.
  maps = hydrateMapsAxesFromRom(maps, bigRom);
  assert.strictEqual(maps[0].x_axis?.state_reason, null);
  assert.deepStrictEqual(maps[0].x_axis?.values, [10, 20, 30, 40]);
  assert.deepStrictEqual(maps[0].x_axis?.labels, ['10', '20', '30', '40']);
  assert.strictEqual(maps[0].x_axis?.labels_from_rom, true);
  assert.strictEqual(isAxisRomEditable(maps[0].x_axis, bigRom.length), true);
  assert.deepStrictEqual(
    resolveEffectiveMapAxes(maps[0], bigRom.length).interpolationAxes.x,
    [10, 20, 30, 40]
  );

  // 6. Scaling conversion failure & address=0 also clear stale ROM-derived labels and export no <LABEL>.
  const badScaleMap: MapDef = {
    ...maps[0],
    x_axis: {
      ...maps[0].x_axis!,
      scaling: { equation: '100 / (X - 20)', unit: 'RPM', decimals: 0 },
    },
  };
  const [hydratedBad] = hydrateMapsAxesFromRom([badScaleMap], bigRom);
  assert.ok(hydratedBad.x_axis?.conversion_error);
  assert.strictEqual(hydratedBad.x_axis?.values?.length ?? 0, 0);
  assert.strictEqual(hydratedBad.x_axis?.labels?.length ?? 0, 0);
  assert.strictEqual(hydratedBad.x_axis?.labels_from_rom, false);
  assert.deepStrictEqual(hydratedBad.x_axis?.raw_values, [10, 20, 30, 40]);
  const effBad = resolveEffectiveMapAxes(hydratedBad, bigRom.length);
  assert.strictEqual(effBad.interpolationAxes.x, null);
  assert.strictEqual(effBad.xAxisName, 'X (raw)');
  assert.ok(!exportDefinitions([hydratedBad], 'xdf', bigRom.length).content.includes('<LABEL '));

  const [addr0After] = hydrateMapsAxesFromRom(
    [{ ...maps[0], x_axis: { ...maps[0].x_axis!, address: 0 } }],
    bigRom
  );
  assert.strictEqual(addr0After.x_axis?.provenance, 'missing');
  assert.strictEqual(addr0After.x_axis?.labels?.length ?? 0, 0);
  assert.strictEqual(addr0After.x_axis?.labels_from_rom, false);
});

test('Phase 1C.2 P1-2: duplicate and malformed provenance attributes in single KIVIMETA fail closed in TS', () => {
  const rom = createSentinelRom();
  const invalidCases: Array<[string, string]> = [
    ['dup_rom_backed', '<KIVIMETA provenance="rom_backed" provenance="rom_backed" />'],
    ['dup_inferred', '<KIVIMETA provenance="inferred" provenance="inferred" />'],
    ['rom_then_inferred', '<KIVIMETA provenance="rom_backed" provenance="inferred" />'],
    ['inferred_then_rom', '<KIVIMETA provenance="inferred" provenance="rom_backed" />'],
    ['mixed_case_dup_1', '<KIVIMETA provenance="rom_backed" PROVENANCE="inferred" />'],
    ['mixed_case_dup_2', '<KIVIMETA Provenance="inferred" PROVENANCE="rom_backed" />'],
    [
      'unrelated_plus_dup',
      '<KIVIMETA version="1" provenance="rom_backed" note="a" provenance="inferred" />',
    ],
    ['malformed_stray_attr', '<KIVIMETA provenance="rom_backed" strayattr />'],
    ['malformed_unquoted', '<KIVIMETA provenance=rom_backed />'],
    [
      'invalid_then_valid_sibling',
      '<KIVIMETA provenance="rom_backed" provenance="inferred" /><KIVIMETA provenance="rom_backed" />',
    ],
    ['empty_provenance', '<KIVIMETA provenance="" />'],
  ];

  for (const [name, metaTag] of invalidCases) {
    const xml = `
    <XDFFORMAT version="1.70">
      <XDFTABLE uniqueid="0x1">
        <title>${name}</title>
        <XDFAXIS id="x">
          ${metaTag}
          <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="4" />
          <indexcount>4</indexcount>
        </XDFAXIS>
        <XDFAXIS id="z">
          <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" />
        </XDFAXIS>
      </XDFTABLE>
    </XDFFORMAT>`;
    const hydrated = hydrateMapsAxesFromRom(parseXdfFull(xml).maps, rom);
    const x = hydrated[0].x_axis!;
    assert.strictEqual(x.provenance, 'unsupported', `${name} must fail closed`);
    assert.strictEqual(x.address, 0, `${name} must zero address`);
    assert.strictEqual(x.raw_values?.length ?? 0, 0, `${name} must not read ROM`);
    assert.strictEqual(isAxisRomEditable(x, rom.length), false, `${name} must not be editable`);
    assert.throws(() => readAxisValuesFromRom(rom, x));
    assert.throws(() => writeAxisAndResampleToRom(rom, hydrated[0], 'x', [1, 2, 3, 4], false));
  }

  // Valid mixed-case attribute/value with additional unrelated attributes succeeds safely.
  const validControl = `
  <XDFFORMAT version="1.70">
    <XDFTABLE uniqueid="0x2">
      <title>ValidMixedControl</title>
      <XDFAXIS id="x">
        <KIVIMETA version="1" ProVeNaNcE="Inferred" note="ok" />
        <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="4" />
        <indexcount>4</indexcount>
      </XDFAXIS>
      <XDFAXIS id="y">
        <KIVIMETA version="1" PROVENANCE="ROM_BACKED" />
        <EMBEDDEDDATA mmedaddress="0x50" mmedelementsizebits="8" mmedrowcount="3" />
        <indexcount>3</indexcount>
      </XDFAXIS>
      <XDFAXIS id="z">
        <KIVIMETA provenance="rom_backed" provenance="inferred" />
        <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" />
      </XDFAXIS>
    </XDFTABLE>
  </XDFFORMAT>`;
  const validHydrated = hydrateMapsAxesFromRom(parseXdfFull(validControl).maps, rom);
  assert.strictEqual(validHydrated[0].x_axis?.provenance, 'inferred');
  assert.strictEqual(validHydrated[0].x_axis?.address, 0x40);
  assert.strictEqual(isAxisRomEditable(validHydrated[0].x_axis, rom.length), false);
  assert.strictEqual(validHydrated[0].y_axis?.provenance, 'rom_backed');
  assert.strictEqual(isAxisRomEditable(validHydrated[0].y_axis, rom.length), true);
});

test('Phase 1C.3A P2-2/P2-3: missing provenance matrix, LinkedFunction preservation, and non-rom_backed labels_from_rom cleanup match Rust parity', () => {
  const rom = createSentinelRom();
  const matrixCases: Array<[AxisDef['provenance'] | undefined, number, boolean, boolean, AxisDef['provenance']]> = [
    ['missing', 0x40, false, false, 'missing'],
    [undefined, 0x40, false, false, 'missing'],
    [undefined, 0x0, false, true, 'missing'],
    ['missing', 0x40, true, true, 'missing'],
    ['fixed', 0x0, false, true, 'fixed'],
    ['fixed', 0x40, false, true, 'fixed'],
    ['fixed', 0x0, true, true, 'missing'],
    ['rom_backed', 0x0, false, false, 'missing'],
    ['inferred', 0x0, false, false, 'inferred'],
    ['inferred', 0x40, false, true, 'inferred'],
    ['rom_backed', 0x40, false, false, 'rom_backed'],
    ['virtual', 0x0, false, true, 'virtual'],
    ['unsupported', 0x40, false, false, 'unsupported'],
  ];

  for (const [provenance, address, labels_from_rom, hasVals, expected] of matrixCases) {
    const ax: AxisDef = {
      address,
      length: 2,
      dtype: 'u16',
      endian: 'little',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
      provenance,
      labels_from_rom,
      values: hasVals ? [10, 20] : [],
      labels: hasVals ? ['10', '20'] : [],
    };
    assert.strictEqual(effectiveAxisProvenance(ax), expected);
    assert.strictEqual(isAxisRomEditable(ax, rom.length), expected === 'rom_backed');
  }

  // Missing provenance with address > 0 in JSON/object fails closed through hydration + export round-trip.
  const legacyMissingMap: MapDef = {
    id: 'legacy_missing_ts',
    name: 'LegacyMissingTS',
    category: 'Fuel',
    address: 0x60,
    rows: 3,
    cols: 4,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: '%', decimals: 0 },
    x_axis: {
      address: 0x40,
      length: 4,
      dtype: 'u16',
      endian: 'little',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
    },
  };
  const [hydratedMissing] = hydrateMapsAxesFromRom([legacyMissingMap], rom);
  assert.strictEqual(effectiveAxisProvenance(hydratedMissing.x_axis), 'missing');
  assert.strictEqual(hydratedMissing.x_axis?.values?.length ?? 0, 0);
  assert.strictEqual(isAxisRomEditable(hydratedMissing.x_axis, rom.length), false);
  const missingXml = exportDefinitions([hydratedMissing], 'xdf', rom.length).content;
  assert.ok(!missingXml.includes('mmedaddress="0x40"'));
  assert.ok(!missingXml.includes('<LABEL '));
  const reparsedMissing = parseXdfFull(missingXml).maps[0];
  assert.strictEqual(effectiveAxisProvenance(reparsedMissing.x_axis), 'missing');
  assert.strictEqual(isAxisRomEditable(reparsedMissing.x_axis, rom.length), false);

  // P2-3: LinkedFunction preserves Inferred / Unsupported / Virtual / Fixed / read_only and clears stale targets.
  const linkXml = `
  <XDFFORMAT version="1.70">
    <XDFFUNCTION uniqueid="0x100">
      <title>InferredFn</title>
      <XDFAXIS id="x">
        <KIVIMETA provenance="inferred" />
        <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="4" />
        <indexcount>4</indexcount>
        <LABEL index="0" value="1100" />
        <LABEL index="1" value="2200" />
        <LABEL index="2" value="3300" />
        <LABEL index="3" value="4400" />
        <MATH equation="X * 2" />
      </XDFAXIS>
    </XDFFUNCTION>
    <XDFFUNCTION uniqueid="0x101">
      <title>UnsupportedFn</title>
      <XDFAXIS id="x">
        <KIVIMETA provenance="unsupported" />
        <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedcolcount="4" />
        <indexcount>4</indexcount>
      </XDFAXIS>
    </XDFFUNCTION>
    <XDFFUNCTION uniqueid="0x102">
      <title>VirtualFn</title>
      <XDFAXIS id="x">
        <KIVIMETA provenance="virtual" />
        <indexcount>4</indexcount>
        <LABEL index="0" value="Idx0" />
        <LABEL index="1" value="Idx1" />
        <LABEL index="2" value="Idx2" />
        <LABEL index="3" value="Idx3" />
      </XDFAXIS>
    </XDFFUNCTION>
    <XDFFUNCTION uniqueid="0x103">
      <title>FixedFn</title>
      <XDFAXIS id="x">
        <KIVIMETA provenance="fixed" />
        <indexcount>4</indexcount>
        <LABEL index="0" value="100" />
        <LABEL index="1" value="200" />
        <LABEL index="2" value="300" />
        <LABEL index="3" value="400" />
      </XDFAXIS>
    </XDFFUNCTION>
    <XDFFUNCTION uniqueid="0x104">
      <title>ReadOnlyRomFn</title>
      <XDFAXIS id="x" baseflags="0x2">
        <KIVIMETA provenance="rom_backed" />
        <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="4" />
        <indexcount>4</indexcount>
        <MATH equation="X * 2" />
      </XDFAXIS>
    </XDFFUNCTION>
    <XDFFUNCTION uniqueid="0x105">
      <title>ZeroAddrFn</title>
      <XDFAXIS id="x">
        <KIVIMETA provenance="rom_backed" />
        <EMBEDDEDDATA mmedaddress="0x0" mmedelementsizebits="16" mmedcolcount="4" />
        <indexcount>4</indexcount>
      </XDFAXIS>
    </XDFFUNCTION>
    <XDFFUNCTION uniqueid="0x106">
      <title>CycleA</title>
      <XDFAXIS id="x"><EMBEDINFO type="2" linkobjid="0x107" /><indexcount>4</indexcount></XDFAXIS>
    </XDFFUNCTION>
    <XDFFUNCTION uniqueid="0x107">
      <title>CycleB</title>
      <XDFAXIS id="x"><EMBEDINFO type="2" linkobjid="0x106" /><indexcount>4</indexcount></XDFAXIS>
    </XDFFUNCTION>

    <XDFTABLE uniqueid="0x200">
      <title>LinkInferred</title>
      <XDFAXIS id="x"><EMBEDINFO type="2" linkobjid="0x100" /><indexcount>4</indexcount></XDFAXIS>
      <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" /></XDFAXIS>
    </XDFTABLE>
    <XDFTABLE uniqueid="0x201">
      <title>LinkUnsupported</title>
      <XDFAXIS id="x"><EMBEDINFO type="2" linkobjid="0x101" /><indexcount>4</indexcount></XDFAXIS>
      <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" /></XDFAXIS>
    </XDFTABLE>
    <XDFTABLE uniqueid="0x202">
      <title>LinkVirtual</title>
      <XDFAXIS id="x"><EMBEDINFO type="2" linkobjid="0x102" /><indexcount>4</indexcount></XDFAXIS>
      <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" /></XDFAXIS>
    </XDFTABLE>
    <XDFTABLE uniqueid="0x203">
      <title>LinkFixed</title>
      <XDFAXIS id="x"><EMBEDINFO type="2" linkobjid="0x103" /><indexcount>4</indexcount></XDFAXIS>
      <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" /></XDFAXIS>
    </XDFTABLE>
    <XDFTABLE uniqueid="0x204">
      <title>LinkReadOnlyRom</title>
      <XDFAXIS id="x"><EMBEDINFO type="2" linkobjid="0x104" /><indexcount>4</indexcount></XDFAXIS>
      <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" /></XDFAXIS>
    </XDFTABLE>
    <XDFTABLE uniqueid="0x205">
      <title>LinkZeroAddrWithStale</title>
      <XDFAXIS id="x">
        <EMBEDINFO type="2" linkobjid="0x105" />
        <indexcount>4</indexcount>
        <LABEL index="0" value="999" />
        <LABEL index="1" value="888" />
        <LABEL index="2" value="777" />
        <LABEL index="3" value="666" />
      </XDFAXIS>
      <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" /></XDFAXIS>
    </XDFTABLE>
    <XDFTABLE uniqueid="0x206">
      <title>LinkCycle</title>
      <XDFAXIS id="x"><EMBEDINFO type="2" linkobjid="0x106" /><indexcount>4</indexcount><LABEL index="0" value="1" /></XDFAXIS>
      <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" /></XDFAXIS>
    </XDFTABLE>
    <XDFTABLE uniqueid="0x207">
      <title>LinkDangling</title>
      <XDFAXIS id="x"><EMBEDINFO type="2" linkobjid="0xDEAD" /><indexcount>4</indexcount><LABEL index="0" value="1" /></XDFAXIS>
      <XDFAXIS id="z"><EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" /></XDFAXIS>
    </XDFTABLE>
  </XDFFORMAT>`;

  const linkedMaps = hydrateMapsAxesFromRom(parseXdfFull(linkXml).maps, rom);
  const byTitle = (t: string) => linkedMaps.find((m) => m.name === t)!.x_axis!;

  assert.strictEqual(byTitle('LinkInferred').provenance, 'inferred');
  assert.strictEqual(byTitle('LinkInferred').address, 0x40);
  assert.deepStrictEqual(byTitle('LinkInferred').values, [1100, 2200, 3300, 4400]);
  assert.strictEqual(byTitle('LinkInferred').raw_values?.length ?? 0, 0);
  assert.strictEqual(isAxisRomEditable(byTitle('LinkInferred'), rom.length), false);

  assert.strictEqual(byTitle('LinkUnsupported').provenance, 'unsupported');
  assert.strictEqual(byTitle('LinkUnsupported').address, 0);

  assert.strictEqual(byTitle('LinkVirtual').provenance, 'virtual');
  assert.deepStrictEqual(byTitle('LinkVirtual').labels, ['Idx0', 'Idx1', 'Idx2', 'Idx3']);

  assert.strictEqual(byTitle('LinkFixed').provenance, 'fixed');
  assert.deepStrictEqual(byTitle('LinkFixed').values, [100, 200, 300, 400]);

  assert.strictEqual(byTitle('LinkReadOnlyRom').provenance, 'rom_backed');
  assert.strictEqual(byTitle('LinkReadOnlyRom').read_only, true);
  assert.strictEqual(isAxisRomEditable(byTitle('LinkReadOnlyRom'), rom.length), false);

  const linkCycle = byTitle('LinkCycle');
  assert.strictEqual(effectiveAxisProvenance(linkCycle), 'unsupported');
  assert.strictEqual(linkCycle.address, 0);
  assert.strictEqual(linkCycle.values?.length ?? 0, 0);
  assert.strictEqual(linkCycle.raw_values?.length ?? 0, 0);
  assert.strictEqual(linkCycle.labels?.length ?? 0, 0);
  assert.strictEqual(linkCycle.labels_from_rom, false);

  for (const name of ['LinkZeroAddrWithStale', 'LinkDangling']) {
    const ax = byTitle(name);
    assert.strictEqual(effectiveAxisProvenance(ax), 'missing', name);
    assert.strictEqual(ax.address, 0, name);
    assert.strictEqual(ax.values?.length ?? 0, 0, name);
    assert.strictEqual(ax.raw_values?.length ?? 0, 0, name);
    assert.strictEqual(ax.labels?.length ?? 0, 0, name);
    assert.strictEqual(ax.labels_from_rom, false, name);
  }

  // Poisoned labels_from_rom=true on non-rom_backed axes is scrubbed cleanly during hydration.
  const scrubbed = hydrateMapsAxesFromRom(
    [
      {
        ...legacyMissingMap,
        id: 'fixed_poisoned',
        x_axis: {
          address: 0,
          length: 2,
          dtype: 'u8',
          endian: 'little',
          scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
          provenance: 'fixed',
          labels_from_rom: true,
          values: [10, 20],
          raw_values: [10, 20],
          labels: ['10', '20'],
          conversion_error: 'stale',
        },
      },
      {
        ...legacyMissingMap,
        id: 'inferred_poisoned',
        x_axis: {
          address: 0x40,
          length: 4,
          dtype: 'u16',
          endian: 'little',
          scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
          provenance: 'inferred',
          labels_from_rom: true,
          values: [99, 99, 99, 99],
          raw_values: [99, 99, 99, 99],
          labels: ['99', '99', '99', '99'],
          conversion_error: 'stale',
        },
      },
    ],
    rom
  );

  assert.strictEqual(effectiveAxisProvenance(scrubbed[0].x_axis), 'missing');
  assert.strictEqual(scrubbed[0].x_axis?.values?.length ?? 0, 0);
  assert.strictEqual(scrubbed[0].x_axis?.labels?.length ?? 0, 0);
  assert.strictEqual(scrubbed[0].x_axis?.labels_from_rom, false);
  assert.strictEqual(scrubbed[0].x_axis?.conversion_error ?? null, null);

  assert.strictEqual(scrubbed[1].x_axis?.provenance, 'inferred');
  assert.strictEqual(scrubbed[1].x_axis?.labels_from_rom, false);
  assert.strictEqual(scrubbed[1].x_axis?.conversion_error ?? null, null);
  assert.strictEqual(scrubbed[1].x_axis?.values?.length ?? 0, 0);
  assert.strictEqual(scrubbed[1].x_axis?.raw_values?.length ?? 0, 0);
  assert.strictEqual(scrubbed[1].x_axis?.labels?.length ?? 0, 0);
  assert.strictEqual(isAxisRomEditable(scrubbed[1].x_axis, rom.length), false);
});

test('Phase 1C.4 P2-1: legacy unverified XDF is inspectable/readable, non-editable, and persists verified=false across roundtrip', () => {
  const rom = createSentinelRom();
  const legacyXml = `
  <XDFFORMAT version="1.70">
    <XDFTABLE uniqueid="0x1">
      <title>LegacyNoKiviMeta</title>
      <XDFAXIS id="x">
        <embedinfo type="1" />
        <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="4" />
        <indexcount>4</indexcount>
        <MATH equation="X * 2" />
      </XDFAXIS>
      <XDFAXIS id="y">
        <KIVIMETA provenance="rom_backed" />
        <EMBEDDEDDATA mmedaddress="0x50" mmedelementsizebits="8" mmedrowcount="3" />
        <indexcount>3</indexcount>
        <MATH equation="X * 10" />
      </XDFAXIS>
      <XDFAXIS id="z">
        <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" />
      </XDFAXIS>
    </XDFTABLE>
    <XDFTABLE uniqueid="0x2">
      <title>ExplicitVerifiedFlags</title>
      <XDFAXIS id="x">
        <KIVIMETA provenance="rom_backed" verified="false" />
        <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="4" />
        <indexcount>4</indexcount>
      </XDFAXIS>
      <XDFAXIS id="y">
        <KIVIMETA provenance="rom_backed" verified="true" />
        <EMBEDDEDDATA mmedaddress="0x50" mmedelementsizebits="8" mmedrowcount="3" />
        <indexcount>3</indexcount>
      </XDFAXIS>
      <XDFAXIS id="z">
        <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" />
      </XDFAXIS>
    </XDFTABLE>
    <XDFTABLE uniqueid="0x3">
      <title>MalformedVerifiedFlag</title>
      <XDFAXIS id="x">
        <KIVIMETA provenance="rom_backed" verified="maybe" />
        <EMBEDDEDDATA mmedaddress="0x40" mmedelementsizebits="16" mmedtypeflags="0x02" mmedcolcount="4" />
        <indexcount>4</indexcount>
      </XDFAXIS>
      <XDFAXIS id="z">
        <EMBEDDEDDATA mmedaddress="0x60" mmedelementsizebits="8" mmedrowcount="3" mmedcolcount="4" />
      </XDFAXIS>
    </XDFTABLE>
  </XDFFORMAT>`;

  const hydrated = hydrateMapsAxesFromRom(parseXdfFull(legacyXml).maps, rom);
  const legX = hydrated[0].x_axis!;
  const legY = hydrated[0].y_axis!;

  assert.strictEqual(legX.provenance, 'rom_backed');
  assert.strictEqual(legX.provenance_unverified, true);
  assert.deepStrictEqual(legX.values, [200, 400, 600, 800]);
  assert.strictEqual(isAxisRomEditable(legX, rom.length), false);
  assert.throws(() => writeAxisAndResampleToRom(rom, hydrated[0], 'x', [1, 2, 3, 4], false));
  const legEff = resolveEffectiveMapAxes(hydrated[0], rom.length);
  assert.match(legEff.xAxisNotice ?? '', /without verified provenance/i);

  assert.strictEqual(legY.provenance, 'rom_backed');
  assert.strictEqual(legY.provenance_unverified, false);
  assert.strictEqual(isAxisRomEditable(legY, rom.length), true);

  const exportedXml = exportDefinitions(hydrated, 'xdf', rom.length).content;
  assert.ok(exportedXml.includes('<KIVIMETA provenance="rom_backed" verified="false" />'));
  const reparsed = hydrateMapsAxesFromRom(parseXdfFull(exportedXml).maps, rom);
  assert.strictEqual(reparsed[0].x_axis?.provenance, 'rom_backed');
  assert.strictEqual(reparsed[0].x_axis?.provenance_unverified, true);
  assert.strictEqual(isAxisRomEditable(reparsed[0].x_axis, rom.length), false);
  assert.strictEqual(reparsed[0].y_axis?.provenance_unverified, false);
  assert.strictEqual(isAxisRomEditable(reparsed[0].y_axis, rom.length), true);

  assert.strictEqual(reparsed[1].x_axis?.provenance_unverified, true);
  assert.strictEqual(isAxisRomEditable(reparsed[1].x_axis, rom.length), false);
  assert.strictEqual(reparsed[1].y_axis?.provenance_unverified, false);
  assert.strictEqual(isAxisRomEditable(reparsed[1].y_axis, rom.length), true);

  assert.strictEqual(reparsed[2].x_axis?.provenance, 'unsupported');
  assert.strictEqual(reparsed[2].x_axis?.address, 0);
  assert.strictEqual(isAxisRomEditable(reparsed[2].x_axis, rom.length), false);
});
