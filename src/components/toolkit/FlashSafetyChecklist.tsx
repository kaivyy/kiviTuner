import React from 'react';

export interface FlashExtendedSafetyUi {
  allowUnreadableVoltage: boolean;
  allowUnrecognizedChecksum: boolean;
  allowPartialChecksum: boolean;
  expectedVin: string;
  preferDifferential: boolean;
  skipBlankErase: boolean;
}

interface FlashSafetyChecklistProps {
  knownEcu: boolean;
  stockBackup: boolean;
  checksumEnabled: boolean;
  error: string | null;
  onUpdate: (known: boolean, stock: boolean, checksum: boolean) => void;
  extended?: FlashExtendedSafetyUi;
  onUpdateExtended?: (next: FlashExtendedSafetyUi) => void;
}

export const FlashSafetyChecklist: React.FC<FlashSafetyChecklistProps> = ({
  knownEcu,
  stockBackup,
  checksumEnabled,
  error,
  onUpdate,
  extended,
  onUpdateExtended,
}) => (
  <div className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-2.5 text-[11px] text-kiviSecondary">
    <div className="space-y-1.5">
      <label className="flex cursor-pointer items-center gap-2 text-kiviInk">
        <input
          type="checkbox"
          checked={knownEcu}
          onChange={(e) => onUpdate(e.target.checked, stockBackup, checksumEnabled)}
          className="h-3.5 w-3.5 shrink-0 cursor-pointer rounded accent-kiviAccent focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-kiviAccent"
        />
        <span>Confirmed ECU identity matches active ROM target</span>
      </label>
      <label className="flex cursor-pointer items-center gap-2 text-kiviInk">
        <input
          type="checkbox"
          checked={stockBackup}
          onChange={(e) => onUpdate(knownEcu, e.target.checked, checksumEnabled)}
          className="h-3.5 w-3.5 shrink-0 cursor-pointer rounded accent-kiviAccent focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-kiviAccent"
        />
        <span>Verified stock backup / stock baseline before writing</span>
      </label>
      <label className="flex cursor-pointer items-center gap-2 text-kiviInk">
        <input
          type="checkbox"
          checked={checksumEnabled}
          onChange={(e) => onUpdate(knownEcu, stockBackup, e.target.checked)}
          className="h-3.5 w-3.5 shrink-0 cursor-pointer rounded accent-kiviAccent focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-kiviAccent"
        />
        <span>Require pre-flash checksum verification / repair</span>
      </label>
    </div>

    {extended && onUpdateExtended && (
      <details className="rounded border border-kiviBorder/70 bg-kiviBg/50 p-2">
        <summary className="cursor-pointer font-medium text-kiviInk focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-kiviAccent">
          Advanced Pre-Flash Safeguards &amp; Overrides
        </summary>
        <div className="mt-2 space-y-1.5">
          <label className="flex flex-wrap items-center justify-between gap-2 text-[10px] text-kiviInk">
            <span>Expected Vehicle VIN (optional strict pre-match):</span>
            <input
              type="text"
              aria-label="Expected VIN before flash"
              maxLength={17}
              value={extended.expectedVin}
              onChange={(e) =>
                onUpdateExtended({ ...extended, expectedVin: e.target.value.toUpperCase() })
              }
              placeholder="e.g. WBAAB310..."
              className="min-w-[140px] rounded border border-kiviBorder bg-kiviSurface px-2 py-0.5 text-[11px] uppercase text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent"
            />
          </label>
          <label className="flex cursor-pointer items-center gap-2 text-[10px] text-kiviInk">
            <input
              type="checkbox"
              checked={extended.preferDifferential}
              onChange={(e) =>
                onUpdateExtended({ ...extended, preferDifferential: e.target.checked })
              }
              className="h-3.5 w-3.5 shrink-0 cursor-pointer rounded accent-kiviAccent"
            />
            <span>Differential flash changed sectors only (boot sector ordered last)</span>
          </label>
          <label className="flex cursor-pointer items-center gap-2 text-[10px] text-kiviInk">
            <input
              type="checkbox"
              checked={extended.skipBlankErase}
              onChange={(e) =>
                onUpdateExtended({ ...extended, skipBlankErase: e.target.checked })
              }
              className="h-3.5 w-3.5 shrink-0 cursor-pointer rounded accent-kiviAccent"
            />
            <span>Skip post-erase blank verification readback (faster, less strict)</span>
          </label>
          <label className="flex cursor-pointer items-center gap-2 text-[10px] text-kiviWarn">
            <input
              type="checkbox"
              checked={extended.allowUnreadableVoltage}
              onChange={(e) =>
                onUpdateExtended({ ...extended, allowUnreadableVoltage: e.target.checked })
              }
              className="h-3.5 w-3.5 shrink-0 cursor-pointer rounded accent-kiviWarn"
            />
            <span>Override unreadable battery voltage block (high risk without charger telemetry)</span>
          </label>
          <label className="flex cursor-pointer items-center gap-2 text-[10px] text-kiviWarn">
            <input
              type="checkbox"
              checked={extended.allowUnrecognizedChecksum}
              onChange={(e) =>
                onUpdateExtended({ ...extended, allowUnrecognizedChecksum: e.target.checked })
              }
              className="h-3.5 w-3.5 shrink-0 cursor-pointer rounded accent-kiviWarn"
            />
            <span>Override missing native OEM checksum detection</span>
          </label>
          <label className="flex cursor-pointer items-center gap-2 text-[10px] text-kiviWarn">
            <input
              type="checkbox"
              checked={extended.allowPartialChecksum}
              onChange={(e) =>
                onUpdateExtended({ ...extended, allowPartialChecksum: e.target.checked })
              }
              className="h-3.5 w-3.5 shrink-0 cursor-pointer rounded accent-kiviWarn"
            />
            <span>Allow flash with Partial/RSA-signed checksum coverage</span>
          </label>
        </div>
      </details>
    )}

    {error && <p className="text-[10px] text-kiviWarn">{error}</p>}
  </div>
);
