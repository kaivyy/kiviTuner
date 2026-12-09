import React, { useEffect, useState } from 'react';
import { Layers, Redo2, Undo2 } from 'lucide-react';
import { useTelemetryStore } from '../../stores/useTelemetryStore';
import type { UndoStatus } from '../../lib/bridge/windowBridge';
import type { LayoutPreset } from '../../App';
import {
  getMinimizedFloatingWindows,
  requestRestoreFloatingWindow,
  subscribeWindowStack,
  type MinimizedWindowEntry,
} from '../layout/floatingWindowModel';
import { useHorizontalStripScroll } from '../../hooks/useHorizontalStripScroll';
import { useMapStore } from '../../stores/useMapStore';
import { formatShortcutCombo } from '../../lib/keyboardPlatform';
import { formatCompactRomSize, formatLayoutPresetLabel } from './statusBarModel';

const HairlineDivider: React.FC<{ className?: string }> = ({ className = '' }) => (
  <span aria-hidden="true" className={`h-3 w-px shrink-0 bg-kiviBorder/70 ${className}`} />
);

// Isolated telemetry leaf so 20 Hz ECU frames only repaint this indicator.
export const EcuStatusBarIndicator: React.FC = React.memo(() => {
  const connectionState = useTelemetryStore((s) => s.connectionState);
  const latestFrame = useTelemetryStore((s) => s.latestFrame);
  const isConnected = connectionState.state === 'Connected';
  const statusLabel = isConnected
    ? `Live (${latestFrame ? Math.round(latestFrame.rpm) : 0} RPM)`
    : connectionState.state;

  return (
    <span
      className="inline-flex shrink-0 items-center gap-1.5 whitespace-nowrap text-[11px] tabular-nums"
      title={`ECU Connection: ${statusLabel}`}
    >
      <span
        aria-hidden="true"
        className={`inline-block h-1.5 w-1.5 shrink-0 rounded-full ${
          isConnected ? 'bg-kiviGreen' : 'bg-kiviBorderStrong'
        }`}
      />
      <span>ECU: {statusLabel}</span>
    </span>
  );
});
EcuStatusBarIndicator.displayName = 'EcuStatusBarIndicator';

interface StatusBarProps {
  selectedMapName: string | undefined;
  isDesktop: boolean;
  layoutPreset: LayoutPreset;
  diffRegionsCount: number;
  waveformPitch: number;
  romLabel?: string;
  romSize?: number;
  sha256Short?: string | null;
  checksumAlgorithmName?: string | null;
  checksumStatus?: 'valid' | 'invalid' | null;
  undoStatus?: UndoStatus;
  onUndo?: () => void;
  onRedo?: () => void;
}

export const StatusBar: React.FC<StatusBarProps> = React.memo(
  ({
    selectedMapName,
    isDesktop,
    layoutPreset,
    diffRegionsCount,
    waveformPitch,
    romLabel,
    romSize = 0,
    sha256Short,
    checksumAlgorithmName,
    checksumStatus,
    undoStatus,
    onUndo,
    onRedo,
  }) => {
    const checksumCoverage = useMapStore((s) => s.checksumCoverage);
    const flasherMayBeRequired = useMapStore((s) => s.flasherMayBeRequired);
    const [minimizedWindows, setMinimizedWindows] = useState<MinimizedWindowEntry[]>(() =>
      getMinimizedFloatingWindows()
    );
    const statusStrip = useHorizontalStripScroll<HTMLElement>(
      `${selectedMapName ?? ''}:${romLabel ?? ''}:${minimizedWindows.length}:${layoutPreset}:${diffRegionsCount}`
    );

    useEffect(() => {
      setMinimizedWindows(getMinimizedFloatingWindows());
      return subscribeWindowStack(() => {
        setMinimizedWindows(getMinimizedFloatingWindows());
      });
    }, []);

    const hasChecksumWarning =
      checksumStatus === 'invalid' ||
      checksumCoverage === 'partial' ||
      checksumCoverage === 'experimental' ||
      flasherMayBeRequired;
    const showChecksum = Boolean(checksumAlgorithmName || checksumStatus === 'invalid');
    const formattedRomSize = formatCompactRomSize(romSize);
    const romSummaryText = romLabel
      ? `${romLabel} (${formattedRomSize}${sha256Short ? ` #${sha256Short}` : ''})`
      : '';

    return (
      <footer
        ref={statusStrip.ref}
        data-testid="workspace-status-bar"
        onScroll={statusStrip.refresh}
        className="kivi-tab-scrollbar flex h-[var(--kivi-statusbar-h,26px)] shrink-0 items-center justify-between gap-2 overflow-x-auto overflow-y-hidden border-t border-kiviBorderSubtle bg-kiviSurface px-2.5 text-[11px] leading-none text-kiviSecondary tabular-nums md:px-3"
      >
        <div className="flex min-w-0 items-center gap-2 whitespace-nowrap">
          <span
            className="hidden shrink-0 items-center gap-1.5 whitespace-nowrap md:inline-flex"
            title="Calibration core online"
          >
            <span aria-hidden="true" className="inline-block h-1.5 w-1.5 shrink-0 rounded-full bg-kiviGreen" />
            <span>Ready</span>
          </span>
          <HairlineDivider className="hidden md:inline-block" />

          <span
            className="min-w-0 max-w-[140px] truncate whitespace-nowrap text-[11px] sm:max-w-[220px] lg:max-w-xs"
            title={selectedMapName ? `Active map: ${selectedMapName}` : 'No active map selected'}
          >
            <span className="text-kiviMuted">Map:</span>{' '}
            <span className={selectedMapName ? 'text-kiviInk' : 'text-kiviMuted'}>
              {selectedMapName ?? 'None'}
            </span>
          </span>

          <HairlineDivider />
          <EcuStatusBarIndicator />

          {minimizedWindows.length > 0 && (
            <>
              <HairlineDivider />
              <div className="flex shrink-0 items-center gap-1" role="group" aria-label="Minimized tool windows">
                {minimizedWindows.map((win) => (
                  <button
                    key={win.id}
                    type="button"
                    onClick={() => requestRestoreFloatingWindow(win.id)}
                    title={`Restore ${win.title}`}
                    className="kivi-anim-pop-in inline-flex h-5 max-w-[136px] shrink-0 items-center gap-1 rounded border border-kiviBorder bg-kiviElevated px-1.5 text-[11px] font-medium text-kiviInk transition-colors hover:border-kiviBorderStrong"
                  >
                    <Layers className="h-3 w-3 shrink-0 text-kiviAccent" />
                    <span className="truncate">{win.title}</span>
                  </button>
                ))}
              </div>
            </>
          )}

          {romLabel && (
            <>
              <HairlineDivider className="hidden xl:inline-block" />
              <span
                className="hidden max-w-[260px] truncate whitespace-nowrap text-[11px] text-kiviMuted xl:inline"
                title={romSummaryText}
              >
                {romSummaryText}
              </span>
            </>
          )}

          {showChecksum && (
            <>
              <HairlineDivider className={hasChecksumWarning ? 'inline-block' : 'hidden lg:inline-block'} />
              <span
                title={`Checksum: ${checksumAlgorithmName ?? 'Mismatch'} (${checksumCoverage}${
                  flasherMayBeRequired ? ', external flasher checksum required' : ''
                })`}
                className={`shrink-0 whitespace-nowrap text-[11px] ${
                  hasChecksumWarning ? 'inline' : 'hidden lg:inline'
                } ${
                  checksumStatus === 'valid'
                    ? checksumCoverage === 'partial' || checksumCoverage === 'experimental'
                      ? 'text-kiviWarn'
                      : 'text-kiviGreen'
                    : checksumStatus === 'invalid'
                      ? 'font-medium text-kiviRed'
                      : 'text-kiviMuted'
                }`}
              >
                CS: {checksumAlgorithmName ?? 'Mismatch'}
                {hasChecksumWarning ? ` [${checksumCoverage.toUpperCase()}]` : ''}
              </span>
            </>
          )}
        </div>

        <div className="flex shrink-0 items-center gap-1.5 whitespace-nowrap text-[11px] md:gap-2">
          {undoStatus && onUndo && onRedo && (
            <div className="flex shrink-0 items-center gap-0.5">
              <button
                type="button"
                disabled={!undoStatus.can_undo}
                onClick={onUndo}
                title={`Undo edit (${undoStatus.undo_count}) - ${formatShortcutCombo('Ctrl+Z')}`}
                aria-label="Undo edit"
                className="flex h-5 shrink-0 items-center gap-1 whitespace-nowrap rounded px-1.5 text-[11px] text-kiviSecondary transition-colors hover:bg-kiviElevated hover:text-kiviInk disabled:pointer-events-none disabled:opacity-35"
              >
                <Undo2 className="h-3 w-3 shrink-0" />
                <span className="min-w-[1ch] text-right">{undoStatus.undo_count}</span>
              </button>
              <button
                type="button"
                disabled={!undoStatus.can_redo}
                onClick={onRedo}
                title={`Redo edit (${undoStatus.redo_count}) - ${formatShortcutCombo('Ctrl+Y')}`}
                aria-label="Redo edit"
                className="flex h-5 shrink-0 items-center gap-1 whitespace-nowrap rounded px-1.5 text-[11px] text-kiviSecondary transition-colors hover:bg-kiviElevated hover:text-kiviInk disabled:pointer-events-none disabled:opacity-35"
              >
                <Redo2 className="h-3 w-3 shrink-0" />
                <span className="min-w-[1ch] text-right">{undoStatus.redo_count}</span>
              </button>
              <HairlineDivider className="mx-1 hidden sm:inline-block" />
            </div>
          )}

          <span className="hidden shrink-0 whitespace-nowrap text-kiviMuted md:inline">
            {isDesktop ? 'Desktop' : 'Web'}
          </span>
          <HairlineDivider className="hidden lg:inline-block" />
          <span className="hidden shrink-0 whitespace-nowrap lg:inline">
            {formatLayoutPresetLabel(layoutPreset)}
          </span>
          <HairlineDivider className="hidden sm:inline-block" />
          <span className="hidden shrink-0 whitespace-nowrap sm:inline" title={`${diffRegionsCount} modified diff region(s)`}>
            Diffs: {diffRegionsCount}
          </span>
          <HairlineDivider className="hidden lg:inline-block" />
          <span className="hidden shrink-0 whitespace-nowrap lg:inline" title={`Waveform row pitch: ${waveformPitch}`}>
            Pitch: {waveformPitch}
          </span>
        </div>
      </footer>
    );
  }
);
StatusBar.displayName = 'StatusBar';
