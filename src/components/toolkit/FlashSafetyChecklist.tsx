import React from 'react';

interface FlashSafetyChecklistProps {
  knownEcu: boolean;
  stockBackup: boolean;
  checksumEnabled: boolean;
  error: string | null;
  onUpdate: (known: boolean, stock: boolean, checksum: boolean) => void;
}

export const FlashSafetyChecklist: React.FC<FlashSafetyChecklistProps> = ({
  knownEcu,
  stockBackup,
  checksumEnabled,
  error,
  onUpdate,
}) => (
  <div className="space-y-1.5 rounded border border-kiviBorder bg-kiviSurface p-2.5 text-[11px] text-kiviSecondary">
    <label className="flex cursor-pointer items-center gap-2 text-kiviInk">
      <input
        type="checkbox"
        checked={knownEcu}
        onChange={(e) => onUpdate(e.target.checked, stockBackup, checksumEnabled)}
        className="h-3.5 w-3.5 rounded accent-kiviAccent focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-kiviAccent"
      />
      <span>Confirmed ECU identity matches active ROM target</span>
    </label>
    <label className="flex cursor-pointer items-center gap-2 text-kiviInk">
      <input
        type="checkbox"
        checked={stockBackup}
        onChange={(e) => onUpdate(knownEcu, e.target.checked, checksumEnabled)}
        className="h-3.5 w-3.5 rounded accent-kiviAccent focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-kiviAccent"
      />
      <span>Verified stock backup / stock baseline before writing</span>
    </label>
    <label className="flex cursor-pointer items-center gap-2 text-kiviInk">
      <input
        type="checkbox"
        checked={checksumEnabled}
        onChange={(e) => onUpdate(knownEcu, stockBackup, e.target.checked)}
        className="h-3.5 w-3.5 rounded accent-kiviAccent focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-kiviAccent"
      />
      <span>Require pre-flash checksum verification / repair</span>
    </label>
    {error && <p className="text-[10px] text-kiviWarn">{error}</p>}
  </div>
);
