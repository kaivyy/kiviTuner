import test from 'node:test';
import assert from 'node:assert/strict';
import {
  resolveMapExplorerEmptyState,
  type MapExplorerEmptyStateInput,
} from '../../../components/workspace/mapExplorerEmptyState.ts';

function baseInput(
  overrides: Partial<MapExplorerEmptyStateInput> = {}
): MapExplorerEmptyStateInput {
  return {
    hasRom: false,
    mapsCount: 0,
    visibleCount: 0,
    hasActiveFilters: false,
    query: '',
    isRestoringSession: false,
    isLoadingDefinitions: false,
    isScanning: false,
    scanProgressMessage: null,
    scanProgressPercent: null,
    scanError: null,
    hasScannedRom: false,
    ...overrides,
  };
}

test('resolveMapExplorerEmptyState distinguishes restoring, loading definitions, and scanning states', () => {
  const restoring = resolveMapExplorerEmptyState(baseInput({ isRestoringSession: true }));
  assert.equal(restoring.kind, 'restoring');
  assert.equal(restoring.primaryAction, null);

  const loading = resolveMapExplorerEmptyState(
    baseInput({ hasRom: true, isLoadingDefinitions: true })
  );
  assert.equal(loading.kind, 'loading_definitions');

  const scanning = resolveMapExplorerEmptyState(
    baseInput({
      hasRom: true,
      isScanning: true,
      scanProgressPercent: 45,
      scanProgressMessage: 'Analyzing 2D blocks',
    })
  );
  assert.equal(scanning.kind, 'scanning');
  assert.match(scanning.title, /45%/);
  assert.equal(scanning.description, 'Analyzing 2D blocks');
});

test('resolveMapExplorerEmptyState never claims missing definitions when filters or query hide loaded maps', () => {
  const filtered = resolveMapExplorerEmptyState(
    baseInput({
      hasRom: true,
      mapsCount: 240,
      hasActiveFilters: true,
      query: 'boost',
    })
  );
  assert.equal(filtered.kind, 'filtered_empty');
  assert.match(filtered.description, /0 of 240 maps match "boost"/);
  assert.doesNotMatch(filtered.title, /No definitions loaded|No map definitions loaded/i);
  assert.equal(filtered.primaryAction?.kind, 'reset_filters');
});

test('resolveMapExplorerEmptyState separates no ROM, ROM without defs, scan zero results, and scan failure', () => {
  const noRom = resolveMapExplorerEmptyState(baseInput());
  assert.equal(noRom.kind, 'no_rom');
  assert.equal(noRom.primaryAction?.kind, 'smart_open');

  const romNoDefs = resolveMapExplorerEmptyState(baseInput({ hasRom: true }));
  assert.equal(romNoDefs.kind, 'rom_no_definitions');
  assert.equal(romNoDefs.primaryAction?.kind, 'import_definition');
  assert.equal(romNoDefs.secondaryAction?.kind, 'run_scan');

  const zeroScan = resolveMapExplorerEmptyState(
    baseInput({ hasRom: true, hasScannedRom: true })
  );
  assert.equal(zeroScan.kind, 'scan_zero_results');
  assert.equal(zeroScan.secondaryAction?.kind, 'retry_scan');

  const failedScan = resolveMapExplorerEmptyState(
    baseInput({ hasRom: true, scanError: 'Binary entropy threshold could not read header' })
  );
  assert.equal(failedScan.kind, 'scan_failed');
  assert.match(failedScan.description, /Binary entropy threshold/);
  assert.equal(failedScan.primaryAction?.kind, 'retry_scan');
});
