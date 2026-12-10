import test from 'node:test';
import assert from 'node:assert/strict';
import { useMapStore } from '../../stores/useMapStore.ts';
import { useBlindScanStore } from '../../stores/useBlindScanStore.ts';
import type { BlindAutoWorkspaceReport, BlindV3TableEntry } from '../../lib/bridge/scannerV3Bridge.ts';
import {
  bridgeImportFilesBatchSmart,
  bridgeInspectFileSmart,
  encodeUint8ArrayToBase64,
} from '../../lib/smartImport.ts';
import { createDeferred, flushMicrotasks, withMockTauriDesktop } from '../../testUtils/tauriTestHelpers.ts';

function makeTableEntry(address: number, label: string): BlindV3TableEntry {
  return {
    table: {
      address,
      rows: 8,
      cols: 8,
      cell_bits: 16,
      little_endian: true,
      major_stride_bits: 0,
      minor_stride_bits: 0,
      raw_min: 100,
      raw_max: 2400,
      x_axis: null,
      y_axis: null,
      suggested_scaling: {
        equation: 'X',
        unit: '%',
        decimals: 1,
        rationale: 'Synthetic test scaling',
      },
      label,
    },
    classification: null,
    confirmation: null,
    structure_diagnostics: null,
    canonical_identity: null,
    normalized_label: null,
  };
}

function makeReport(romRevision: number, entries: BlindV3TableEntry[]): BlindAutoWorkspaceReport {
  return {
    rom_revision: romRevision,
    core: {
      priors: {
        fingerprint: {
          manufacturer: 'Honda',
          family: 'Keihin',
          variant: 'SH7058',
          cal_ids: [],
          hw_numbers: [],
          sw_numbers: [],
          part_numbers: [],
          confidence: 0.9,
          evidence: [],
        },
        arch: 'sh2a',
        inferred_flash_base: 0,
        code_xref_count: 0,
        is_bike: true,
        prefer_little_endian: false,
        preferred_include_8bit: false,
        preferred_include_32bit: false,
        preferred_shapes: [[8, 8]],
      },
      tables: entries,
      classified_count: entries.length,
      limiters: [],
      dtc_tables: [],
      rulepack: {
        total_groups: 1,
        total_rules: 10,
        bundled_v3_rules: 10,
        custom_rules: 0,
        starter_rules: 0,
        group_names: ['Fuel'],
      },
    },
    checksum_summary: {
      oem_reports: [],
      sweep_matches: [],
      rsa_tprot_warning: false,
      tprot_zones: [],
      status_label: 'No issues',
    },
    is_stale: false,
  };
}

test('useBlindScanStore retains scan progress and results across panel close and reopen for the same ROM', async () => {
  useMapStore.getState().reset();
  useBlindScanStore.getState().reset();

  useMapStore.setState({
    isDesktop: true,
    activeDocId: 'rom-1',
    romLoaded: true,
    romSize: 65536,
    romRevision: 3,
  });

  const store = useBlindScanStore.getState();
  store.syncRomContext('rom-1', 65536, 3, true);

  const syntheticReport = makeReport(3, [
    makeTableEntry(0x1200, 'Main Fuel Map'),
    makeTableEntry(0x1600, 'Ignition Advance'),
  ]);

  const result = await store.runBlindV3Scan({
    isDesktop: true,
    scanFn: async (_req, onProgress) => {
      onProgress({ stage: 'tables', percent: 60, message: 'Discovering 2D tables' });
      return syntheticReport;
    },
  });

  assert.ok(result);
  assert.equal(useBlindScanStore.getState().isRunning, false);
  assert.equal(useBlindScanStore.getState().progress?.percent, 100);
  assert.equal(useBlindScanStore.getState().results.length, 2);
  assert.equal(useBlindScanStore.getState().report, syntheticReport);

  // Simulate closing ScannerDrawer and reopening it later without changing the ROM
  useBlindScanStore.getState().setActiveTab('blind_v2');
  useBlindScanStore.getState().syncRomContext('rom-1', 65536, 3, true);
  useBlindScanStore.getState().ensureDefaultTab(true);

  const reopened = useBlindScanStore.getState();
  assert.equal(reopened.activeTab, 'blind_v2');
  assert.equal(reopened.progress?.percent, 100);
  assert.equal(reopened.results.length, 2);
  assert.equal(reopened.report, syntheticReport);
  assert.deepEqual(reopened.snapshotRev, { docId: 'rom-1', romRevision: 3 });
});

test('useBlindScanStore keeps in-flight scan running across unmount and completes into store', async () => {
  useMapStore.getState().reset();
  useBlindScanStore.getState().reset();

  useMapStore.setState({
    isDesktop: true,
    activeDocId: 'rom-live',
    romLoaded: true,
    romSize: 131072,
    romRevision: 7,
  });

  const deferred = createDeferred<BlindAutoWorkspaceReport | null>();
  const scanPromise = useBlindScanStore.getState().runBlindV3Scan({
    isDesktop: true,
    scanFn: async (_req, onProgress) => {
      onProgress({ stage: 'priors', percent: 45, message: 'Scanning mid-stream' });
      return deferred.promise;
    },
  });

  await flushMicrotasks();
  assert.equal(useBlindScanStore.getState().isRunning, true);
  assert.equal(useBlindScanStore.getState().progress?.percent, 45);

  // Panel closes and reopens on same ROM while scan is still running
  useBlindScanStore.getState().syncRomContext('rom-live', 131072, 7, true);
  assert.equal(useBlindScanStore.getState().isRunning, true);
  assert.equal(useBlindScanStore.getState().progress?.percent, 45);

  const finalReport = makeReport(7, [makeTableEntry(0x2000, 'Torque Limit')]);
  deferred.resolve(finalReport);
  await scanPromise;

  assert.equal(useBlindScanStore.getState().isRunning, false);
  assert.equal(useBlindScanStore.getState().progress?.percent, 100);
  assert.equal(useBlindScanStore.getState().results.length, 1);
  assert.equal(useBlindScanStore.getState().report, finalReport);
});

test('useBlindScanStore clears cache and cancels active scans when ROM changes or unloads', async () => {
  useMapStore.getState().reset();
  useBlindScanStore.getState().reset();

  await withMockTauriDesktop(
    (cmd) => {
      if (cmd === 'cancel_blind_v3_scan_cmd') return 1;
      return null;
    },
    async (calls) => {
      useMapStore.setState({
        isDesktop: true,
        activeDocId: 'rom-a',
        romLoaded: true,
        romSize: 65536,
        romRevision: 1,
      });

      const firstReport = makeReport(1, [makeTableEntry(0x1000, 'Map A')]);
      await useBlindScanStore.getState().runBlindV3Scan({
        isDesktop: true,
        scanFn: async () => firstReport,
      });
      assert.equal(useBlindScanStore.getState().results.length, 1);

      // Switching ROM clears cached report and results immediately via useMapStore subscription
      useMapStore.setState({ activeDocId: 'rom-b', romRevision: 2 });
      assert.equal(useBlindScanStore.getState().report, null);
      assert.equal(useBlindScanStore.getState().results.length, 0);
      assert.equal(useBlindScanStore.getState().progress, null);

      // Starting another scan then unloading ROM cancels backend scan and drops late results
      const staleDeferred = createDeferred<BlindAutoWorkspaceReport | null>();
      const stalePromise = useBlindScanStore.getState().runBlindV3Scan({
        isDesktop: true,
        scanFn: async () => staleDeferred.promise,
      });
      await flushMicrotasks();
      assert.equal(useBlindScanStore.getState().isRunning, true);

      useMapStore.setState({ romLoaded: false, romData: null, romSize: 0 });
      await flushMicrotasks();

      assert.ok(calls.some((c) => c.cmd === 'cancel_blind_v3_scan_cmd'));
      assert.equal(useBlindScanStore.getState().isRunning, false);
      assert.equal(useBlindScanStore.getState().report, null);

      staleDeferred.resolve(makeReport(2, [makeTableEntry(0x3000, 'Late Stale Map')]));
      const staleOut = await stalePromise;
      assert.equal(staleOut, null);
      assert.equal(useBlindScanStore.getState().results.length, 0);
    }
  );
});

test('encodeUint8ArrayToBase64 and desktop Smart Import IPC send bytes_b64 with null integer arrays', async () => {
  const sample = new Uint8Array([0, 1, 127, 128, 255, 0xaa, 0x55]);
  const b64 = encodeUint8ArrayToBase64(sample);
  assert.deepEqual(new Uint8Array(Buffer.from(b64, 'base64')), sample);

  // Verify chunk boundary (> 32 KiB)
  const large = new Uint8Array(65 * 1024 + 17);
  for (let i = 0; i < large.length; i += 1) {
    large[i] = (i * 31) & 0xff;
  }
  const largeB64 = encodeUint8ArrayToBase64(large);
  assert.deepEqual(new Uint8Array(Buffer.from(largeB64, 'base64')), large);

  await withMockTauriDesktop(
    (cmd) => {
      if (cmd === 'inspect_file_smart_cmd') {
        return {
          file_name: 'ecu.bin',
          file_path: null,
          kind: 'rom',
          size_bytes: large.length,
          summary: 'Binary ROM',
          warnings: [],
          can_load_into_active_rom: true,
        };
      }
      if (cmd === 'import_files_batch_smart_cmd') {
        return {
          loaded_rom: true,
          loaded_definitions: false,
          loaded_project: false,
          awaiting_confirmation: false,
          maps: [],
          inspections: [],
          warnings: [],
          session: null,
          verification: null,
          compatibility_report: null,
          signature_match: null,
          analysis_mode: 'desktop_ipc',
          xdf_details: null,
        };
      }
      return null;
    },
    async (calls) => {
      await bridgeInspectFileSmart('ecu.bin', sample);
      await bridgeImportFilesBatchSmart([{ file_name: 'large.bin', bytes: large }]);

      const inspectCall = calls.find((c) => c.cmd === 'inspect_file_smart_cmd');
      assert.ok(inspectCall, 'inspect_file_smart_cmd should be invoked');
      assert.equal(inspectCall.args.bytes, null);
      assert.equal(inspectCall.args.bytesB64 ?? inspectCall.args.bytes_b64, b64);

      const batchCall = calls.find((c) => c.cmd === 'import_files_batch_smart_cmd');
      assert.ok(batchCall, 'import_files_batch_smart_cmd should be invoked');
      const sentFiles = batchCall.args.files as Array<Record<string, unknown>>;
      assert.equal(sentFiles.length, 1);
      assert.equal(sentFiles[0].bytes, null);
      assert.equal(sentFiles[0].bytes_b64, largeB64);
    }
  );
});

test('syncRomContext clears per-document search and dimension filters on ROM switch', () => {
  useMapStore.getState().reset();
  useBlindScanStore.getState().reset();

  const store = useBlindScanStore.getState();
  store.syncRomContext('rom-a', 65536, 1, true);
  store.setSearchQuery('0x1C10');
  store.setDimFilter('1d');

  assert.equal(useBlindScanStore.getState().searchQuery, '0x1C10');
  assert.equal(useBlindScanStore.getState().dimFilter, '1d');

  // A different ROM must not inherit the previous document's filters, otherwise
  // the fresh scan renders as an empty list with no visible cause.
  useBlindScanStore.getState().syncRomContext('rom-b', 131072, 2, true);

  const next = useBlindScanStore.getState();
  assert.equal(next.searchQuery, '');
  assert.equal(next.dimFilter, 'all');
  assert.equal(next.results.length, 0);
  assert.equal(next.report, null);
});

test('syncRomContext preserves scan and filters across in-place edits but resets on same-size ROM replacement', () => {
  useMapStore.getState().reset();
  useBlindScanStore.getState().reset();

  const store = useBlindScanStore.getState();
  store.syncRomContext('rom-c', 65536, 4, true, 'sha-rom-1');
  store.setWorkbenchResult({
    docId: 'rom-c',
    romSize: 65536,
    romRevision: 4,
    hasRomData: true,
    baselineRomSha256: 'sha-rom-1',
    results: [
      {
        table: {
          address: 0x1000,
          rows: 8,
          cols: 8,
          cell_bits: 16,
          little_endian: true,
          major_stride_bits: 0,
          minor_stride_bits: 0,
          raw_min: 10,
          raw_max: 200,
          matrix: [[10]],
          x_axis: null,
          y_axis: null,
          suggested_scaling: { equation: 'X', unit: '', decimals: 0, rationale: 'test' },
          label: 'Fuel',
        },
        classification: null,
      },
    ],
    report: null,
  });
  store.setSearchQuery('fuel');
  store.setDimFilter('2d');

  // Same document, in-place cell edit (revision 4 -> 5) with same baseline SHA:
  // results, snapshotRev, and filters survive so the stale banner can warn the user.
  useBlindScanStore.getState().syncRomContext('rom-c', 65536, 5, true, 'sha-rom-1');
  let next = useBlindScanStore.getState();
  assert.equal(next.romRevision, 5);
  assert.equal(next.results.length, 1);
  assert.deepEqual(next.snapshotRev, { docId: 'rom-c', romRevision: 4 });
  assert.equal(next.searchQuery, 'fuel');
  assert.equal(next.dimFilter, '2d');

  // Different same-size ROM loaded into the same doc slot (baseline SHA changed):
  // cached results and filters MUST reset cleanly.
  useBlindScanStore.getState().syncRomContext('rom-c', 65536, 6, true, 'sha-rom-2');
  next = useBlindScanStore.getState();
  assert.equal(next.baselineRomSha256, 'sha-rom-2');
  assert.equal(next.results.length, 0);
  assert.equal(next.snapshotRev, null);
  assert.equal(next.searchQuery, '');
  assert.equal(next.dimFilter, 'all');
});
