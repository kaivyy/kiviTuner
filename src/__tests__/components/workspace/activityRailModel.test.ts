import test from 'node:test';
import assert from 'node:assert/strict';
import { resolveActiveRailItem, type ActiveRailStateInput } from '../../../components/workspace/activityRailModel.ts';

function baseState(overrides: Partial<ActiveRailStateInput> = {}): ActiveRailStateInput {
  return {
    focusedItem: null,
    showMapTree: true,
    isScannerOpen: false,
    showInspector: false,
    activeTabKind: 'map-table',
    isWorkbenchOpen: false,
    isFlashPanelOpen: false,
    isDiffModalOpen: false,
    isCommandPaletteOpen: false,
    ...overrides,
  };
}

test('resolveActiveRailItem highlights Map Explorer immediately on desktop startup even before user click', () => {
  assert.equal(
    resolveActiveRailItem(baseState({ focusedItem: null, showMapTree: true, showInspector: false, activeTabKind: null })),
    'maps'
  );
  assert.equal(
    resolveActiveRailItem(baseState({ focusedItem: null, showMapTree: true, showInspector: true, activeTabKind: null })),
    'maps'
  );
});

test('resolveActiveRailItem falls back cleanly when Map Explorer is closed on startup or narrow layout', () => {
  assert.equal(
    resolveActiveRailItem(baseState({ focusedItem: null, showMapTree: false, activeTabKind: null })),
    null
  );
  assert.equal(
    resolveActiveRailItem(baseState({ focusedItem: null, showMapTree: false, showInspector: true, activeTabKind: null })),
    'inspector'
  );
  assert.equal(
    resolveActiveRailItem(baseState({ focusedItem: null, showMapTree: false, isScannerOpen: true, activeTabKind: null })),
    'scanner'
  );
});

test('resolveActiveRailItem keeps a single active item across maps -> scanner -> hex -> waveform -> memory-map -> workbench -> table -> inspector', () => {
  assert.equal(resolveActiveRailItem(baseState({ focusedItem: 'maps' })), 'maps');

  // Moving from Map Explorer to Discovery Scanner leaves Map Explorer docked without dual highlight
  assert.equal(
    resolveActiveRailItem(baseState({ focusedItem: 'scanner', isScannerOpen: true })),
    'scanner'
  );

  // Opening Hex Viewer moves highlight exclusively to hex even if panels remain open
  assert.equal(
    resolveActiveRailItem(
      baseState({ focusedItem: 'hex', isScannerOpen: true, activeTabKind: 'hex' })
    ),
    'hex'
  );

  // Switching to Waveform moves highlight cleanly to waveform
  assert.equal(
    resolveActiveRailItem(
      baseState({ focusedItem: 'waveform', isScannerOpen: true, activeTabKind: 'waveform' })
    ),
    'waveform'
  );

  // Switching to Memory Map moves highlight cleanly to memory-map
  assert.equal(
    resolveActiveRailItem(
      baseState({ focusedItem: 'memory-map', isScannerOpen: true, activeTabKind: 'memory-map' })
    ),
    'memory-map'
  );

  // Opening Workbench takes primary focus, then closing returns to map-table with no stuck rail bg when panels closed
  assert.equal(
    resolveActiveRailItem(
      baseState({ focusedItem: 'workbench', isWorkbenchOpen: true, activeTabKind: 'map-table' })
    ),
    'workbench'
  );
  assert.equal(
    resolveActiveRailItem(baseState({ focusedItem: 'workbench', activeTabKind: 'map-table', showMapTree: false })),
    null
  );
  // When Map Explorer remains open after closing Workbench, highlight returns to maps
  assert.equal(
    resolveActiveRailItem(baseState({ focusedItem: 'workbench', activeTabKind: 'map-table', showMapTree: true })),
    'maps'
  );

  // Opening Inspector highlights inspector exclusively
  assert.equal(
    resolveActiveRailItem(
      baseState({ focusedItem: 'inspector', showInspector: true, activeTabKind: 'map-table' })
    ),
    'inspector'
  );
});

test('resolveActiveRailItem handles modal precedence, closing special tabs, and stale focus recovery', () => {
  // Command palette takes priority over all other overlays and tabs
  assert.equal(
    resolveActiveRailItem(
      baseState({
        focusedItem: 'hex',
        activeTabKind: 'hex',
        isWorkbenchOpen: true,
        isCommandPaletteOpen: true,
      })
    ),
    'palette'
  );

  // Flash and Diff overlays take priority cleanly
  assert.equal(resolveActiveRailItem(baseState({ isFlashPanelOpen: true, activeTabKind: 'hex' })), 'flash');
  assert.equal(resolveActiveRailItem(baseState({ isDiffModalOpen: true, activeTabKind: 'waveform' })), 'diff');

  // Special workspace tabs own the rail when restored or opened without overriding explicit focus
  assert.equal(resolveActiveRailItem(baseState({ focusedItem: null, activeTabKind: 'hex' })), 'hex');
  assert.equal(resolveActiveRailItem(baseState({ focusedItem: null, activeTabKind: 'memory-map', isScannerOpen: true })), 'memory-map');
  // Clicking Map Explorer while Hex tab is open focuses maps; closing Map Explorer returns focus to hex
  assert.equal(resolveActiveRailItem(baseState({ focusedItem: 'maps', showMapTree: true, activeTabKind: 'hex' })), 'maps');
  assert.equal(resolveActiveRailItem(baseState({ focusedItem: null, showMapTree: false, activeTabKind: 'hex' })), 'hex');

  // Closing Inspector clears stale focus and restores Map Explorer when open
  assert.equal(
    resolveActiveRailItem(baseState({ focusedItem: 'inspector', showInspector: false, showMapTree: true })),
    'maps'
  );
  // Closing Hex tab returns to Map Explorer if still docked
  assert.equal(
    resolveActiveRailItem(baseState({ focusedItem: 'hex', activeTabKind: 'map-table', showMapTree: true })),
    'maps'
  );
});
