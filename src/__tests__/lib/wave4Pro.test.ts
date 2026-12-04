import test from 'node:test';
import assert from 'node:assert/strict';
import type { MapDef } from '../../types/kivi.ts';
import type { TelemetryFrame } from '../../types/telemetry.ts';
import {
  applyCoupledWritesToRom,
  computeCoupledSlaveMatrix,
} from '../../lib/coupledMaps.ts';
import {
  buildKiviProjectBundleJson,
  commitBrowserProjectSnapshot,
  parseKiviProjectBundleJson,
  reconstructRomAtCommit,
} from '../../lib/kiviProject.ts';
import {
  batchBuildZHistogram,
  createZHistogramState,
  formatHistogramOverlayValue,
  recordZHistogramCell,
} from '../../lib/telemetryHistogram.ts';
import { exportDefinitions } from '../../lib/exportHelpers.ts';
import { parseXdfFull } from '../../lib/xdfParser.ts';
import { extractMatrixFromRom } from '../../lib/matrixRom.ts';
import { useMapStore } from '../../stores/useMapStore.ts';

function sampleMap(id: string, name: string, address: number): MapDef {
  return {
    id,
    name,
    category: 'Fuel',
    address,
    rows: 2,
    cols: 2,
    dtype: 'u8',
    endian: 'big',
    scaling: { equation: 'X', unit: 'raw', decimals: 0 },
    x_axis: {
      address: 0,
      length: 2,
      dtype: 'u8',
      endian: 'big',
      scaling: { equation: 'X', unit: 'kPa', decimals: 0 },
      values: [40, 80],
    },
    y_axis: {
      address: 0,
      length: 2,
      dtype: 'u8',
      endian: 'big',
      scaling: { equation: 'X', unit: 'RPM', decimals: 0 },
      values: [1000, 2000],
    },
  };
}

test('coupledMaps: computes Absolute, Delta, Percent modes accurately', () => {
  const master = [
    [10, 20],
    [30, 40],
  ];
  const slave = [
    [20, 40],
    [60, 80],
  ];

  const absRes = computeCoupledSlaveMatrix(
    master,
    slave,
    [{ row: 0, col: 0, value: 25 }],
    'absolute'
  );
  assert.equal(absRes.nextSlave[0][0], 25);

  const deltaRes = computeCoupledSlaveMatrix(
    master,
    slave,
    [{ row: 0, col: 0, value: 15 }],
    'delta'
  );
  assert.equal(deltaRes.nextSlave[0][0], 25);

  const pctRes = computeCoupledSlaveMatrix(
    master,
    slave,
    [{ row: 0, col: 0, value: 15 }],
    'percent'
  );
  assert.equal(pctRes.nextSlave[0][0], 30);

  const rom = new Uint8Array(64);
  rom.set([10, 20, 30, 40], 0x10);
  rom.set([20, 40, 60, 80], 0x20);
  const m = sampleMap('m', 'Master', 0x10);
  const s = sampleMap('s', 'Slave', 0x20);
  const nextRom = applyCoupledWritesToRom(rom, m, [{ row: 0, col: 0, value: 15 }], [
    { mapDef: s, mode: 'percent' },
  ]);
  assert.equal(nextRom[0x10], 15);
  assert.equal(nextRom[0x20], 30);
});

test('useMapStore: coupled map write, multi-ROM compare/copy, project snapshots & .kiviproj round-trip', async () => {
  const store = useMapStore.getState();
  store.reset();

  const stock = new Uint8Array(128).fill(10);
  stock.set([10, 20, 30, 40], 0x10);
  stock.set([15, 25, 35, 45], 0x20);

  const donor = new Uint8Array(128).fill(50);
  donor.set([55, 65, 75, 85], 0x10);

  await store.openRomDocument(stock, { docId: 'stock', label: 'Stock.bin' });
  const master = sampleMap('m', 'Bank 1', 0x10);
  const slave = sampleMap('s', 'Bank 2', 0x20);
  store.setMaps([master, slave]);
  store.selectMap(master.id);
  store.addCoupledLink(master.id, slave.id, 'delta');

  await store.patchActiveMapCells(master, [{ row: 0, col: 0, value: 20 }], 'Boost B1');
  assert.equal(extractMatrixFromRom(useMapStore.getState().romData!, master)[0][0], 20);
  assert.equal(extractMatrixFromRom(useMapStore.getState().romData!, slave)[0][0], 25);

  const snap1 = await store.commitProjectSnapshot('Stage 1');
  assert.ok(snap1);
  assert.equal(snap1.id, 1);

  await store.openRomDocument(donor, { docId: 'donor', label: 'Donor.bin' });
  await store.switchRomDocument('stock');
  const extractedDonor = await store.extractMapFromDocument('donor', master);
  assert.equal(extractedDonor[1][1], 85);

  const copied = await store.copyMapCellsFromDocument('donor', master, master, [[1, 1]], 'Copy Donor [1,1]');
  assert.equal(copied, true);
  assert.equal(extractMatrixFromRom(useMapStore.getState().romData!, master)[1][1], 85);

  const snap2 = await store.commitProjectSnapshot('Stage 2');
  assert.ok(snap2);
  assert.equal(snap2.id, 2);

  await store.checkoutProjectSnapshot(1);
  assert.equal(extractMatrixFromRom(useMapStore.getState().romData!, master)[1][1], 40);

  await store.checkoutProjectSnapshot(2);
  assert.equal(extractMatrixFromRom(useMapStore.getState().romData!, master)[1][1], 85);

  const bundleJson = await store.exportKiviProject();
  assert.ok(bundleJson);

  await store.checkoutProjectSnapshot(1);
  const importedOk = await store.importKiviProject(bundleJson);
  assert.equal(importedOk, true);
  const afterImport = useMapStore.getState();
  assert.equal(afterImport.projectCommits.length, 2);
  assert.equal(afterImport.coupledLinks.length, 1);
  assert.equal(extractMatrixFromRom(afterImport.romData!, master)[0][0], 20);
  assert.equal(extractMatrixFromRom(afterImport.romData!, master)[1][1], 85);
});

test('kiviProject pure snapshot diff/reconstruct & bundle round-trip', () => {
  const orig = new Uint8Array([1, 2, 3, 4, 5]);
  const s1Rom = new Uint8Array([1, 9, 3, 4, 5]);
  const s1 = commitBrowserProjectSnapshot(orig, s1Rom, [], 'Rev 1', 1000);
  assert.equal(s1.summary.delta_count, 1);
  assert.deepEqual(reconstructRomAtCommit(orig, s1.commits, 0), orig);
  assert.deepEqual(reconstructRomAtCommit(orig, s1.commits, 1), s1Rom);

  const json = buildKiviProjectBundleJson({
    romLabel: 'BenchROM',
    baseAddress: 0x8000,
    originalRom: orig,
    currentRom: s1Rom,
    commits: s1.commits,
    maps: [sampleMap('f', 'Fuel', 0)],
    coupledLinks: [],
  });
  const parsed = parseKiviProjectBundleJson(json);
  assert.equal(parsed.romLabel, 'BenchROM');
  assert.equal(parsed.baseAddress, 0x8000);
  assert.deepEqual(parsed.currentRom, s1Rom);
});

test('telemetryHistogram computes mean/min/max/delta/count & XDF DALINK round-trips', () => {
  const frameA: TelemetryFrame = {
    timestamp_ms: 10,
    sequence: 1,
    is_simulated: true,
    rpm: 1020,
    speed_kph: 40,
    gear: 3,
    tps: 45,
    map_kpa: 41,
    ect_c: 88,
    iat_c: 30,
    afr: 14.2,
    ignition_advance_deg: 18,
    injector_pulse_width_ms: 3.2,
    battery_volts: 14.1,
    status_flags: {
      check_engine_light: false,
      limp_mode: false,
      low_voltage: false,
      overheating: false,
      stale_sample: false,
      communication_fault: false,
    },
  };
  const frameB: TelemetryFrame = { ...frameA, timestamp_ms: 20, rpm: 1050, map_kpa: 39, afr: 14.6 };

  const hist = batchBuildZHistogram(
    [1000, 2000],
    [40, 80],
    [frameA, frameB],
    (f) => f.rpm,
    (f) => f.map_kpa,
    'afr'
  );
  assert.equal(hist.totalSamples, 2);
  const cell = hist.grid[0][0]!;
  assert.equal(cell.hits, 2);
  assert.ok(Math.abs(cell.mean - 14.4) < 1e-6);
  assert.equal(formatHistogramOverlayValue(cell, 14.0, 'mean', 1), '14.4');
  assert.equal(formatHistogramOverlayValue(cell, 14.0, 'min', 1), '14.2');
  assert.equal(formatHistogramOverlayValue(cell, 14.0, 'max', 1), '14.6');
  assert.equal(formatHistogramOverlayValue(cell, 14.0, 'delta', 1), '+0.4');
  assert.equal(formatHistogramOverlayValue(cell, 14.0, 'count', 1), '2x');

  const empty = createZHistogramState(2, 2);
  const updated = recordZHistogramCell(empty, 1, 1, 13.5);
  assert.equal(updated.grid[1][1]?.hits, 1);

  const xml = `
<XDFFORMAT version="1.70">
  <XDFHEADER><BASEOFFSET offset="0" subtract="0" /></XDFHEADER>
  <XDFTABLE uniqueid="0x10">
    <title>Spark</title>
    <DALINK objid="0x9100" />
    <XDFAXIS id="x">
      <DALINK objid="0x9200" />
      <indexcount>2</indexcount>
      <LABEL index="0" value="40" />
      <LABEL index="1" value="80" />
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
    <XDFAXIS id="z">
      <EMBEDDEDDATA mmedaddress="0x10" mmedelementsizebits="8" mmedtypeflags="0x0" mmedrowcount="1" mmedcolcount="2" />
      <MATH equation="X"><VAR id="X" /></MATH>
    </XDFAXIS>
  </XDFTABLE>
</XDFFORMAT>`;
  const defs = parseXdfFull(xml);
  assert.equal(defs.maps[0].da_link_id, '0x9100');
  assert.equal(defs.maps[0].x_axis?.da_link_id, '0x9200');
  const exported = exportDefinitions(defs.maps, 'xdf', 1024).content;
  const reparsed = parseXdfFull(exported);
  assert.equal(reparsed.maps[0].da_link_id, '0x9100');
  assert.equal(reparsed.maps[0].x_axis?.da_link_id, '0x9200');
});
