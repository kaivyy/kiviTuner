import type { MenuBarCallbacks, MenuBarState, MenuNode } from './menuModel.ts';

export function buildEcuAndHelpMenus(
  ecuDriver: string,
  state: MenuBarState,
  cb: MenuBarCallbacks
): MenuNode[] {
  return [
    // 6. ACQUISITION & ECU MENU
    {
      id: 'ecu',
      label: 'Acquisition & ECU',
      type: 'submenu',
      children: [
        {
          id: 'ecu-driver',
          label: 'Driver Profile',
          type: 'submenu',
          children: [
            {
              id: 'ecu-driver-obd2',
              label: 'OBD-II Auto (Serial / Bluetooth SPP)',
              type: 'radio',
              checked: ecuDriver === 'obd2:auto' || ecuDriver.startsWith('obd2:'),
              onSelect: () => cb.onDriverChange?.('obd2:auto'),
            },
            {
              id: 'ecu-driver-ini',
              label: 'INI / Speeduino / rusEFI Serial',
              type: 'radio',
              checked: ecuDriver === 'ini_serial' || ecuDriver.startsWith('ini_serial:'),
              onSelect: () => cb.onDriverChange?.('ini_serial'),
            },
            {
              id: 'ecu-driver-wifi',
              label: 'OBD-II ELM327 Wi-Fi',
              type: 'radio',
              checked: ecuDriver === 'obd2_wifi' || ecuDriver.startsWith('obd2_wifi:'),
              onSelect: () => cb.onDriverChange?.('obd2_wifi'),
            },
            {
              id: 'ecu-driver-adx',
              label: 'ADX Serial Definition Stream',
              type: 'radio',
              checked: ecuDriver === 'adx_serial' || ecuDriver.startsWith('adx_serial:'),
              onSelect: () => cb.onDriverChange?.('adx_serial'),
            },
            {
              id: 'ecu-driver-j2534',
              label: 'SAE J2534 PassThru (Offline)',
              type: 'radio',
              checked: ecuDriver === 'j2534' || ecuDriver.startsWith('j2534:'),
              onSelect: () => cb.onDriverChange?.('j2534'),
            },
          ],
        },
        { id: 'ecu-sep-1', label: '', type: 'separator' },
        {
          id: 'ecu-session',
          label: 'Connection & Session',
          type: 'submenu',
          children: [
            {
              id: 'ecu-connect-fast',
              label: 'Connect (Fast Init 10400 bps)',
              type: 'action',
              disabled: state.ecuConnected,
              onSelect: cb.onConnectEcu,
            },
            {
              id: 'ecu-disconnect',
              label: 'Disconnect',
              type: 'action',
              disabled: !state.ecuConnected,
              onSelect: cb.onDisconnectEcu,
            },
            {
              id: 'ecu-read-id',
              label: 'Read ECU ID',
              type: 'action',
              onSelect: cb.onReadEcuId,
            },
            {
              id: 'ecu-catalogue',
              label: 'Reference Catalogue…',
              type: 'action',
              onSelect: cb.onOpenCatalogue,
            },
          ],
        },
        {
          id: 'ecu-telemetry',
          label: 'Live Telemetry & Auto-Tune',
          type: 'submenu',
          children: [
            {
              id: 'ecu-telem-dash',
              label: 'Telemetry Dashboard (20Hz)',
              type: 'action',
              onSelect: cb.onToggleTelemetry,
            },
            {
              id: 'ecu-telem-crosshair',
              label: 'Live Crosshair Sync',
              type: 'checkbox',
              checked: state.crosshairSync ?? true,
              onSelect: cb.onToggleCrosshairSync,
            },
            {
              id: 'ecu-telem-afr',
              label: 'AFR Auto-Tune Assistant',
              type: 'action',
              onSelect: cb.onAfrAutoTune,
            },
          ],
        },
        {
          id: 'ecu-logging',
          label: 'Datalogging',
          type: 'submenu',
          children: [
            {
              id: 'ecu-log-start',
              label: 'Start Datalog',
              type: 'action',
              shortcut: 'F9',
              disabled: Boolean(state.isLogging || !state.ecuConnected),
              onSelect: cb.onStartLogging,
            },
            {
              id: 'ecu-log-stop',
              label: 'Stop Datalog',
              type: 'action',
              disabled: Boolean(!state.isLogging),
              onSelect: cb.onStopLogging,
            },
            {
              id: 'ecu-log-export',
              label: 'Export CSV Log...',
              type: 'action',
              disabled: Boolean(state.isLogging),
              onSelect: cb.onExportLogCsv,
            },
          ],
        },
        { id: 'ecu-sep-2', label: '', type: 'separator' },
        {
          id: 'ecu-flash',
          label: 'Flash ECU',
          type: 'submenu',
          children: [
            {
              id: 'ecu-flash-read',
              label: 'Read Flash',
              type: 'action',
              onSelect: cb.onReadFlash,
            },
            {
              id: 'ecu-flash-write',
              label: 'Write Flash',
              type: 'action',
              onSelect: cb.onWriteFlash,
            },
          ],
        },
      ],
    },

    // 7. HELP MENU
    {
      id: 'help',
      label: 'Help',
      type: 'submenu',
      children: [
        {
          id: 'help-how-to-use',
          label: 'How to Use',
          type: 'action',
          onSelect: cb.onOpenHowToUse,
        },
        {
          id: 'help-shortcuts',
          label: 'Keyboard Shortcuts',
          type: 'action',
          shortcut: 'F1',
          onSelect: cb.onOpenShortcuts,
        },
        {
          id: 'help-reset',
          label: 'Reset UI Settings',
          type: 'action',
          onSelect: cb.onResetSettings,
        },
        {
          id: 'help-check-updates',
          label: 'Check for Updates...',
          type: 'action',
          onSelect: cb.onCheckForUpdates,
        },
        { id: 'help-sep-1', label: '', type: 'separator' },
        {
          id: 'help-about',
          label: 'About kiviTuner',
          type: 'action',
          onSelect: cb.onAbout,
        },
      ],
    },
  ];
}

/**
 * Searches a MenuNode tree recursively by ID.
 */
export function findMenuNode(nodes: MenuNode[], id: string): MenuNode | null {
  for (const node of nodes) {
    if (node.id === id) return node;
    if (node.children) {
      const found = findMenuNode(node.children, id);
      if (found) return found;
    }
  }
  return null;
}

/**
 * Extracts all shortcut mappings from the menu tree.
 */
export function collectShortcuts(nodes: MenuNode[]): Array<{ id: string; label: string; shortcut: string }> {
  const result: Array<{ id: string; label: string; shortcut: string }> = [];
  function walk(items: MenuNode[]) {
    for (const item of items) {
      if (item.shortcut) {
        result.push({ id: item.id, label: item.label, shortcut: item.shortcut });
      }
      if (item.children) {
        walk(item.children);
      }
    }
  }
  walk(nodes);
  return result;
}

export interface RectLike {
  left: number;
  top: number;
  right: number;
  bottom: number;
  width: number;
  height: number;
}

export interface PositionResult {
  x: number;
  y: number;
  flippedHorizontal: boolean;
  flippedVertical: boolean;
}

/**
 * Calculates flyout menu position with boundary clamping and horizontal/vertical flipping.
 * If rect.right + flyoutWidth > viewportWidth, flips leftwards.
 * If rect.top + flyoutHeight > viewportHeight, clamps upwards.
 */
export function calculateFlyoutPosition(
  triggerRect: RectLike,
  flyoutWidth: number,
  flyoutHeight: number,
  viewportWidth: number,
  viewportHeight: number,
  isRootDropdown: boolean = false
): PositionResult {
  let x: number;
  let y: number;
  let flippedHorizontal = false;
  let flippedVertical = false;

  if (isRootDropdown) {
    // Root dropdown opens directly beneath the trigger button
    x = triggerRect.left;
    y = triggerRect.bottom;

    if (x + flyoutWidth > viewportWidth - 8) {
      x = Math.max(8, viewportWidth - flyoutWidth - 8);
      flippedHorizontal = true;
    }
    if (y + flyoutHeight > viewportHeight - 8) {
      y = Math.max(8, triggerRect.top - flyoutHeight);
      flippedVertical = true;
    }
  } else {
    // Nested submenu flyout opens to the right
    x = triggerRect.right - 2;
    y = triggerRect.top - 4;

    if (triggerRect.right + flyoutWidth > viewportWidth - 8) {
      // Flip leftwards
      x = triggerRect.left - flyoutWidth + 2;
      flippedHorizontal = true;
      if (x < 8) {
        x = Math.max(8, viewportWidth - flyoutWidth - 8);
      }
    }

    if (y + flyoutHeight > viewportHeight - 8) {
      y = Math.max(8, viewportHeight - flyoutHeight - 8);
      flippedVertical = true;
    }
  }

  return { x, y, flippedHorizontal, flippedVertical };
}
