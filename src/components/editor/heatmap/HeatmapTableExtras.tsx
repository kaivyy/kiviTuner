import React from 'react';
import type { SelectionRange } from '../HeatmapTable';

export interface EditingHeaderState {
  axis: 'x' | 'y';
  index: number;
  value: string;
}

export interface HeatmapColumnHeadersProps {
  dispCols: number;
  dispXLabels?: (string | number)[];
  dispXAxisName: string;
  dispSelection: SelectionRange | null;
  editingHeader: EditingHeaderState | null;
  setEditingHeader: React.Dispatch<React.SetStateAction<EditingHeaderState | null>>;
  headerCommittedRef: React.MutableRefObject<boolean>;
  canEditDispX: boolean;
  handleColHeaderClick: (dc: number) => void;
  commitAxisHeaderEdit: () => Promise<void>;
  virtualizeCols?: boolean;
  virtualStartCol?: number;
  virtualEndCol?: number;
}

export const HeatmapColumnHeaders: React.FC<HeatmapColumnHeadersProps> = React.memo(({
  dispCols,
  dispXLabels,
  dispXAxisName,
  dispSelection,
  editingHeader,
  setEditingHeader,
  headerCommittedRef,
  canEditDispX,
  handleColHeaderClick,
  commitAxisHeaderEdit,
  virtualizeCols = false,
  virtualStartCol = 0,
  virtualEndCol,
}) => {
  const startCol = virtualizeCols ? Math.max(0, virtualStartCol) : 0;
  const endCol = virtualizeCols
    ? Math.min(dispCols - 1, virtualEndCol ?? dispCols - 1)
    : dispCols - 1;
  const visibleCount = Math.max(0, endCol - startCol + 1);
  return (
  <>
              {virtualizeCols && startCol > 0 && (
                <th
                  aria-hidden="true"
                  style={{ width: `${startCol * 56}px`, minWidth: `${startCol * 56}px`, padding: 0, border: 0 }}
                />
              )}
              {Array.from({ length: visibleCount }, (_, sliceIdx) => {
                const colIdx = startCol + sliceIdx;
                const label = dispXLabels?.[colIdx] ?? `${colIdx}`;
                const isColInSelection =
                  dispSelection && colIdx >= dispSelection.minC && colIdx <= dispSelection.maxC;
                const isEditingHdr = editingHeader?.axis === 'x' && editingHeader.index === colIdx;
                return (
                  <th
                    key={colIdx}
                    onClick={() => {
                      if (!isEditingHdr) handleColHeaderClick(colIdx);
                    }}
                    onDoubleClick={() => {
                      if (canEditDispX) {
                        headerCommittedRef.current = false;
                        setEditingHeader({ axis: 'x', index: colIdx, value: String(label) });
                      }
                    }}
                    title={
                      canEditDispX
                        ? `Column ${colIdx} (${dispXAxisName}): Click select column, Double-Click edit ROM axis`
                        : `Column ${colIdx} (${dispXAxisName}): Click to select column`
                    }
                    className={`sticky top-0 z-20 min-w-[56px] whitespace-nowrap border border-kiviBorder px-2 py-1 cursor-pointer tabular-nums transition-colors ${
                      isColInSelection
                        ? 'bg-kiviAccent/20 text-kiviAccent font-semibold'
                        : 'bg-kiviSurface text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk'
                    }`}
                  >
                    <span className={isEditingHdr ? 'invisible' : ''}>{label}</span>
                    {isEditingHdr && (
                      <input
                        type="text"
                        size={1}
                        autoFocus
                        aria-label={`Edit X axis breakpoint ${colIdx}`}
                        value={editingHeader.value}
                        onChange={(e) =>
                          setEditingHeader((prev) => (prev ? { ...prev, value: e.target.value } : null))
                        }
                        onFocus={(e) => e.currentTarget.select()}
                        onMouseDown={(e) => e.stopPropagation()}
                        onDoubleClick={(e) => e.stopPropagation()}
                        onBlur={() => void commitAxisHeaderEdit()}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter') {
                            e.preventDefault();
                            e.stopPropagation();
                            void commitAxisHeaderEdit();
                          } else if (e.key === 'Escape') {
                            e.preventDefault();
                            e.stopPropagation();
                            headerCommittedRef.current = true;
                            setEditingHeader(null);
                          }
                        }}
                        className="absolute inset-0 z-30 h-full w-full min-w-0 bg-kiviBg px-1 text-center font-sans text-xs font-bold text-kiviAccent focus-visible:outline-2 focus-visible:outline-kiviAccent ring-2 ring-inset ring-kiviAccent"
                      />
                    )}
                  </th>
                );
              })}
              {virtualizeCols && endCol < dispCols - 1 && (
                <th
                  aria-hidden="true"
                  style={{
                    width: `${(dispCols - 1 - endCol) * 56}px`,
                    minWidth: `${(dispCols - 1 - endCol) * 56}px`,
                    padding: 0,
                    border: 0,
                  }}
                />
              )}
  </>
  );
});
HeatmapColumnHeaders.displayName = 'HeatmapColumnHeaders';

export interface HeatmapSyncConfirmBannerProps {
  syncPeerInfo: { count: number; names: string[] };
  pendingSyncAction: (() => void) | null;
  setSyncConfirmed: React.Dispatch<React.SetStateAction<boolean>>;
  setPendingSyncAction: React.Dispatch<React.SetStateAction<(() => void) | null>>;
  setPromptBeforeSyncGroup: (prompt: boolean) => void;
}

export const HeatmapSyncConfirmBanner: React.FC<HeatmapSyncConfirmBannerProps> = ({
  syncPeerInfo,
  pendingSyncAction,
  setSyncConfirmed,
  setPendingSyncAction,
  setPromptBeforeSyncGroup,
}) => (
  <>
      {pendingSyncAction && (
        <div
          data-testid="table-sync-confirm-banner"
          className="flex flex-wrap items-center justify-between gap-2 border-t border-kiviAccent/50 bg-kiviAccent/10 px-3 py-1.5 text-[11px] text-kiviInk"
        >
          <span>
            Synchronized group ({syncPeerInfo.names.join(', ')}) updates {syncPeerInfo.count} peer map(s).
          </span>
          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              onClick={() => {
                const fn = pendingSyncAction;
                setSyncConfirmed(true);
                setPendingSyncAction(null);
                fn();
              }}
              className="rounded bg-kiviAccent px-2.5 py-0.5 font-semibold text-kiviAccentFg"
            >
              Confirm & Sync
            </button>
            <button
              type="button"
              onClick={() => {
                const fn = pendingSyncAction;
                setPromptBeforeSyncGroup(false);
                setSyncConfirmed(true);
                setPendingSyncAction(null);
                fn();
              }}
              className="rounded border border-kiviAccent/50 bg-kiviSurface px-2 py-0.5 text-kiviAccent hover:bg-kiviElevated"
            >
              Always Auto-Sync
            </button>
            <button
              type="button"
              onClick={() => setPendingSyncAction(null)}
              className="rounded border border-kiviBorder bg-kiviBg px-2 py-0.5 text-kiviSecondary hover:text-kiviInk"
            >
              Cancel
            </button>
          </div>
        </div>
      )}
  </>
);

export interface HeatmapSetConstantDialogProps {
  setConstantPresence: { mounted: boolean; state: 'entering' | 'open' | 'closing' | string };
  setIsSetConstantOpen: React.Dispatch<React.SetStateAction<boolean>>;
  handleApplySetConstant: (constantVal: number) => void;
  constantInput: string;
  setConstantInput: React.Dispatch<React.SetStateAction<string>>;
  selectedCount: number;
}

export const HeatmapSetConstantDialog: React.FC<HeatmapSetConstantDialogProps> = ({
  setConstantPresence,
  setIsSetConstantOpen,
  handleApplySetConstant,
  constantInput,
  setConstantInput,
  selectedCount,
}) => {
  const selectionStats = { count: selectedCount };
  return (
    <>
      {setConstantPresence.mounted && (
        <div
          className={`fixed inset-0 z-50 flex items-center justify-center bg-slate-950/40 p-4 ${
            setConstantPresence.state === 'closing'
              ? 'kivi-anim-backdrop-out'
              : 'kivi-anim-backdrop-in'
          }`}
          role="dialog"
          aria-modal="true"
          aria-label="Set Constant Cell Value"
          onClick={(e) => {
            if (e.target === e.currentTarget) setIsSetConstantOpen(false);
          }}
        >
          <form
            onSubmit={(e) => {
              e.preventDefault();
              handleApplySetConstant(Number.parseFloat(constantInput));
            }}
            className={`w-full max-w-xs space-y-3 rounded-2xl kivi-floating-window bg-kiviSurface p-4 text-xs text-kiviInk ${
              setConstantPresence.state === 'closing' ? 'kivi-anim-pop-out' : 'kivi-anim-pop-in'
            }`}
          >
            <h4 className="text-sm font-semibold">Set Constant Value (=)</h4>
            <p className="text-[11px] text-kiviSecondary">
              Assign value to {selectionStats?.count ?? 1} selected cell(s):
            </p>
            <input
              type="number"
              step="any"
              autoFocus
              aria-label="Constant cell value"
              value={constantInput}
              onChange={(e) => setConstantInput(e.target.value)}
              className="w-full rounded border border-kiviBorder/70 bg-kiviBg px-2.5 py-1.5 font-sans text-xs text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent"
            />
            <div className="flex justify-end gap-2">
              <button
                type="button"
                onClick={() => setIsSetConstantOpen(false)}
                className="rounded border border-kiviBorder bg-kiviBg px-3 py-1 text-kiviSecondary hover:text-kiviInk"
              >
                Cancel
              </button>
              <button
                type="submit"
                className="rounded bg-kiviAccent px-3 py-1 font-semibold text-kiviAccentFg"
              >
                Apply
              </button>
            </div>
          </form>
        </div>
      )}
    </>
  );
};
