import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { useMapStore } from '../../stores/useMapStore.ts';
import { runDtcLookupWithTsv } from '../../components/toolkit/dtcController.ts';
import {
  bridgeCreateSavepoint,
  bridgeExportOlsProject,
  bridgeExportTuningReport,
  bridgeListMapAnnotations,
  bridgeListSavepoints,
  bridgeSetMapAnnotation,
} from '../../lib/bridge/projectBridge.ts';
import { bridgeParseHexOrSrec } from '../../lib/bridge/ecuToolsBridge.ts';
import {
  bridgeMergeOddEvenEprom,
  bridgeParseBslLayout,
  bridgeSplitOddEvenEprom,
  bridgeStackBinsWithBsl,
  bridgeSwap16BitWords,
} from '../../lib/bridge/ecuAnalysisExtBridge.ts';
import type { MapDef } from '../../types/kivi.ts';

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

test('Slice 4 Priority A: DTC TSV lookup validates locally, returns no-backend in browser, and passes custom TSV on desktop', async () => {
  const badLen = await runDtcLookupWithTsv('P042', null);
  assert.strictEqual(badLen.kind, 'error');

  const badPrefix = await runDtcLookupWithTsv('Z0420', null);
  assert.strictEqual(badPrefix.kind, 'error');

  const noBackend = await runDtcLookupWithTsv('p0420', 'P0420\tCustom High-Flow Cat\n');
  assert.deepStrictEqual(noBackend, {
    kind: 'no-backend',
    message: 'This requires the desktop application. It is not available in the browser build.',
  });

  const seen: Array<{ cmd: string; args: Record<string, unknown> }> = [];
  const restore = installMockTauriInternals((cmd, args) => {
    seen.push({ cmd, args });
    return {
      code: 'P0420',
      system: 'Emissions',
      summary: 'Custom High-Flow Cat',
      probable_causes: ['High-flow catalyst'],
      severity: 'Warning',
    };
  });
  try {
    const ok = await runDtcLookupWithTsv(' p0420 ', 'P0420\tCustom High-Flow Cat\n');
    assert.strictEqual(ok.kind, 'ok');
    if (ok.kind === 'ok') {
      assert.strictEqual(ok.data.summary, 'Custom High-Flow Cat');
    }
    assert.strictEqual(seen.length, 1);
    assert.strictEqual(seen[0].cmd, 'diag_lookup_dtc_with_tsv');
    assert.strictEqual(seen[0].args.code, 'p0420');
    assert.strictEqual(seen[0].args.tsv, 'P0420\tCustom High-Flow Cat\n');
  } finally {
    restore();
  }
});

test('Slice 4 Priority A: restoreSavepoint synchronizes desktop ROM state, clears undo, and bumps revisions', async () => {
  useMapStore.getState().reset();
  assert.strictEqual(await useMapStore.getState().restoreSavepoint('sp-1'), false);

  const testMap: MapDef = {
    id: 'm1',
    name: 'Fuel',
    category: 'Fuel',
    address: 0,
    rows: 1,
    cols: 2,
    dtype: 'u8',
    endian: 'little',
    scaling: { equation: 'X', unit: 'raw', decimals: 0 },
  };

  useMapStore.setState({
    activeDocId: 'doc-1',
    romLoaded: true,
    romSize: 16,
    maps: [testMap],
    selectedMapId: 'm1',
    romRevision: 3,
    workspaceRevision: 5,
    undoStatus: {
      can_undo: true,
      can_redo: false,
      undo_count: 1,
      redo_count: 0,
      last_label: 'Edit',
      revision: 1,
    },
  });

  const calls: string[] = [];
  const restore = installMockTauriInternals((cmd) => {
    calls.push(cmd);
    if (cmd === 'restore_savepoint_cmd') {
      return {
        id: 'sp-1',
        hashes: { md5: 'm1', sha1: 's1', sha256: 'sp-sha256' },
        byte_len: 16,
      };
    }
    if (cmd === 'get_undo_status') {
      return {
        can_undo: false,
        can_redo: false,
        undo_count: 0,
        redo_count: 0,
        last_label: null,
        revision: 0,
      };
    }
    if (cmd === 'extract_map_matrix_with_status') {
      return {
        matrix: [[42, 84]],
        engineering_matrix: [[42, 84]],
        raw_matrix: [[42, 84]],
        failed_cells: [],
        conversion_error: null,
      };
    }
    if (cmd === 'extract_map_raw_matrix') {
      return [[42, 84]];
    }
    if (cmd === 'verify_checksum_keihin') {
      return true;
    }
    return null;
  });

  try {
    const ok = await useMapStore.getState().restoreSavepoint('sp-1');
    assert.strictEqual(ok, true);
    const s = useMapStore.getState();
    assert.strictEqual(s.hashes?.sha256, 'sp-sha256');
    assert.strictEqual(s.undoStatus.can_undo, false);
    assert.strictEqual(s.romRevision, 4);
    assert.strictEqual(s.workspaceRevision, 6);
    assert.deepStrictEqual(s.engineeringMatrix, [[42, 84]]);
    assert.ok(calls.includes('restore_savepoint_cmd'));
    assert.ok(calls.includes('get_undo_status'));
  } finally {
    useMapStore.getState().reset();
    restore();
  }
});

test('Slice 4 Priority A: Savepoint, annotation, OLS, tuning report, hex/SREC, and BSL bridges follow desktop contracts', async () => {
  assert.strictEqual(await bridgeCreateSavepoint('pre-dyno'), null);
  assert.strictEqual(await bridgeListSavepoints(), null);
  assert.strictEqual(await bridgeSetMapAnnotation('m1', 'Lean at 6k'), null);
  assert.strictEqual(await bridgeListMapAnnotations(), null);
  assert.strictEqual(await bridgeExportOlsProject({ make: 'Honda' }), null);
  assert.strictEqual(await bridgeExportTuningReport('html'), null);
  assert.strictEqual(await bridgeParseHexOrSrec(':00000001FF'), null);
    assert.strictEqual(await bridgeParseBslLayout('[BinStacker]'), null);
    assert.strictEqual(await bridgeStackBinsWithBsl('[BinStacker]', [new Uint8Array([1])]), null);
    assert.strictEqual(await bridgeSwap16BitWords(new Uint8Array([1, 2])), null);
    assert.strictEqual(await bridgeSplitOddEvenEprom(new Uint8Array([1, 2])), null);
    assert.strictEqual(await bridgeMergeOddEvenEprom(new Uint8Array([1]), new Uint8Array([2])), null);

  const calls: Array<{ cmd: string; args: Record<string, unknown> }> = [];
  const restore = installMockTauriInternals((cmd, args) => {
    calls.push({ cmd, args });
    if (cmd === 'create_savepoint_cmd') {
      return { id: 'sp-9', label: 'pre-dyno', rom_sha256: 'abcdef', created_at_ms: 1, byte_len: 512 };
    }
    if (cmd === 'export_ols_project_cmd') return [0x4f, 0x4c, 0x53];
    if (cmd === 'export_tuning_report_cmd') return '<h1>Report</h1>';
    if (cmd === 'parse_hex_or_srec_cmd') {
      return { format: 'IntelHex', metadata: {}, entry_point: 0, segments: [] };
    }
    if (cmd === 'parse_bsl_layout_cmd') {
      return { name: 'Dual', block_size: 256, output_size: 512, fill_byte: 255, end_justify: false, slots: 2 };
    }
    if (cmd === 'stack_bins_with_bsl_cmd') return [1, 2, 3, 4];
    if (cmd === 'swap_16bit_words_cmd') return [0x22, 0x11, 0x44, 0x33];
    if (cmd === 'split_odd_even_eprom_cmd') return { even_lo: [0x11, 0x33], odd_hi: [0x22, 0x44] };
    if (cmd === 'merge_odd_even_eprom_cmd') return [0x11, 0x22, 0x33, 0x44];
    return [];
  });

  try {
    const sp = await bridgeCreateSavepoint('pre-dyno');
    assert.strictEqual(sp?.id, 'sp-9');
    await bridgeListSavepoints();
    await bridgeSetMapAnnotation('m1', 'Lean at 6k');
    await bridgeListMapAnnotations();
    const ols = await bridgeExportOlsProject({ make: 'Honda' });
    assert.deepStrictEqual(Array.from(ols ?? []), [0x4f, 0x4c, 0x53]);
    const report = await bridgeExportTuningReport('html', { title: 'Dyno' });
    assert.strictEqual(report, '<h1>Report</h1>');
    const hex = await bridgeParseHexOrSrec(':00000001FF');
    assert.strictEqual(hex?.format, 'IntelHex');
    const layout = await bridgeParseBslLayout('[BinStacker]\nSlots=2');
    assert.strictEqual(layout?.slots, 2);
    const stacked = await bridgeStackBinsWithBsl('[BinStacker]\nSlots=2', [new Uint8Array([1, 2])]);
    assert.deepStrictEqual(Array.from(stacked ?? []), [1, 2, 3, 4]);
    const swapped = await bridgeSwap16BitWords(new Uint8Array([0x11, 0x22, 0x33, 0x44]));
    assert.deepStrictEqual(Array.from(swapped ?? []), [0x22, 0x11, 0x44, 0x33]);
    const split = await bridgeSplitOddEvenEprom(new Uint8Array([0x11, 0x22, 0x33, 0x44]));
    assert.deepStrictEqual(Array.from(split?.evenLo ?? []), [0x11, 0x33]);
    assert.deepStrictEqual(Array.from(split?.oddHi ?? []), [0x22, 0x44]);
    const merged = await bridgeMergeOddEvenEprom(new Uint8Array([0x11, 0x33]), new Uint8Array([0x22, 0x44]));
    assert.deepStrictEqual(Array.from(merged ?? []), [0x11, 0x22, 0x33, 0x44]);
    assert.strictEqual(calls.length, 12);
  } finally {
    restore();
  }
});

test('Slice 4 Priority A: UI components wire all new workflow entry points', () => {
  const inspectorSrc = readFileSync('src/components/workspace/InspectorSidebar.tsx', 'utf8');
  assert.match(inspectorSrc, /InspectorSavepointsSection/);
  assert.match(inspectorSrc, /InspectorMapAnnotationSection/);

  const defsSrc = readFileSync('src/components/modals/workbench/DefinitionsTab.tsx', 'utf8');
  assert.match(defsSrc, /bridgeExportOlsProject/);
  assert.match(defsSrc, /btn-export-ols-project/);

  const ecuToolsSrc = readFileSync('src/components/modals/workbench/EcuToolsTab.tsx', 'utf8');
  assert.match(ecuToolsSrc, /HexAndBslSection/);

  const hexBslSrc = readFileSync('src/components/modals/workbench/HexAndBslSection.tsx', 'utf8');
  assert.match(hexBslSrc, /bridgeParseHexOrSrec/);
  assert.match(hexBslSrc, /bridgeParseBslLayout/);
  assert.match(hexBslSrc, /bridgeStackBinsWithBsl/);
  assert.match(hexBslSrc, /bridgeSwap16BitWords/);
  assert.match(hexBslSrc, /bridgeSplitOddEvenEprom/);
  assert.match(hexBslSrc, /bridgeMergeOddEvenEprom/);
  assert.match(hexBslSrc, /bridgeTranslateAddress/);

  const toolkitSrc = readFileSync('src/components/toolkit/EngineeringToolkit.tsx', 'utf8');
  assert.match(toolkitSrc, /runDtcLookupWithTsv/);
  assert.match(toolkitSrc, /btn-dtc-tsv-lookup/);

  const docActionsSrc = readFileSync('src/hooks/useAppDocumentActions.ts', 'utf8');
  assert.match(docActionsSrc, /bridgeExportTuningReport/);
});
