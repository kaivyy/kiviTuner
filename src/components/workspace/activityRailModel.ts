/**
 * Pure single-active focus resolution for ActivityRail and MobileBottomNav.
 * Keeps at most one primary navigation button visibly active at any time so
 * previously clicked tool/sidebar buttons never look stuck highlighted.
 */

export type ActivityRailItemId =
  | 'maps'
  | 'scanner'
  | 'hex'
  | 'waveform'
  | 'memory-map'
  | 'workbench'
  | 'flash'
  | 'diff'
  | 'inspector'
  | 'palette';

export interface ActiveRailStateInput {
  focusedItem: ActivityRailItemId | null;
  showMapTree: boolean;
  isScannerOpen: boolean;
  showInspector: boolean;
  activeTabKind: string | null;
  isWorkbenchOpen: boolean;
  isFlashPanelOpen: boolean;
  isDiffModalOpen: boolean;
  isCommandPaletteOpen: boolean;
}

export function resolveActiveRailItem(input: ActiveRailStateInput): ActivityRailItemId | null {
  const {
    focusedItem,
    showMapTree,
    isScannerOpen,
    showInspector,
    activeTabKind,
    isWorkbenchOpen,
    isFlashPanelOpen,
    isDiffModalOpen,
    isCommandPaletteOpen,
  } = input;

  // 1. Foreground modal and comparison overlays always own rail focus.
  if (isCommandPaletteOpen) return 'palette';
  if (isWorkbenchOpen) return 'workbench';
  if (isFlashPanelOpen) return 'flash';
  if (isDiffModalOpen) return 'diff';

  // 2. Explicit user focus when its target panel or special workspace tab is still active.
  if (focusedItem === 'scanner' && isScannerOpen) return 'scanner';
  if (focusedItem === 'inspector' && showInspector) return 'inspector';
  if (focusedItem === 'maps' && showMapTree) return 'maps';
  if (focusedItem === 'hex' && activeTabKind === 'hex') return 'hex';
  if (focusedItem === 'waveform' && activeTabKind === 'waveform') return 'waveform';
  if (focusedItem === 'memory-map' && activeTabKind === 'memory-map') return 'memory-map';

  // 3. Dedicated full-viewport workspace tabs own the rail even before focusedItem syncs.
  if (activeTabKind === 'hex') return 'hex';
  if (activeTabKind === 'waveform') return 'waveform';
  if (activeTabKind === 'memory-map') return 'memory-map';

  // 4. Fallback to visible docked panels (ensures startup auto-opened Map Explorer highlights).
  if (showMapTree) return 'maps';
  if (isScannerOpen) return 'scanner';
  if (showInspector) return 'inspector';

  return null;
}
