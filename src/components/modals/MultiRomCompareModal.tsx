import React, { useEffect, useMemo, useRef, useState } from 'react';
import { Columns, Copy, FolderPlus, X } from 'lucide-react';
import type { MapDef } from '../../types/kivi';
import { resolveDisplayAxisLabels } from '../../lib/matrixRom';
import { useMapStore } from '../../stores/useMapStore';
import { useAnimatedPresence } from '../../hooks/useAnimatedPresence';
import { useDialogFocusTrap } from '../../hooks/useDialogFocusTrap';

export interface MultiRomCompareModalProps {
  isOpen: boolean;
  onClose: () => void;
  selectedMap: MapDef | undefined;
  onOpenExtraRom?: () => void;
  onCopied?: (msg: string) => void;
}

export const MultiRomCompareModal: React.FC<MultiRomCompareModalProps> = ({
  isOpen,
  onClose,
  selectedMap,
  onOpenExtraRom,
  onCopied,
}) => {
  const { mounted, state: animState } = useAnimatedPresence(isOpen, 140);
  const modalCardRef = useRef<HTMLDivElement>(null);

  useDialogFocusTrap(modalCardRef, isOpen, onClose, true);

  const romDocuments = useMapStore((s) => s.romDocuments);
  const activeDocId = useMapStore((s) => s.activeDocId);
  const activeMatrix = useMapStore((s) => s.activeMatrix);
  const romRevision = useMapStore((s) => s.romRevision);
  const romSize = useMapStore((s) => s.romSize);
  const extractMapFromDocument = useMapStore((s) => s.extractMapFromDocument);
  const copyMapCellsFromDocument = useMapStore((s) => s.copyMapCellsFromDocument);
  const displayAxes = useMemo(
    () => resolveDisplayAxisLabels(selectedMap, romSize || undefined),
    [selectedMap, romSize]
  );

  const visibleDocs = useMemo(() => {
    if (!activeDocId) return romDocuments.slice(0, 4);
    const active = romDocuments.find((d) => d.id === activeDocId);
    if (!active) return romDocuments.slice(0, 4);
    return [active, ...romDocuments.filter((d) => d.id !== activeDocId).slice(0, 3)];
  }, [romDocuments, activeDocId]);
  const donorCandidates = useMemo(
    () => visibleDocs.filter((d) => d.id !== activeDocId && d.loaded),
    [visibleDocs, activeDocId]
  );

  const [donorDocId, setDonorDocId] = useState<string>('');
  const [matricesByDoc, setMatricesByDoc] = useState<Record<string, number[][]>>({});
  const [selectedCells, setSelectedCells] = useState<Set<string>>(() => new Set());
  const [loading, setLoading] = useState(false);
  const [busyCopy, setBusyCopy] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  useEffect(() => {
    if (!donorCandidates.some((d) => d.id === donorDocId)) {
      setDonorDocId(donorCandidates[0]?.id ?? '');
    }
  }, [donorCandidates, donorDocId]);

  useEffect(() => {
    if (!isOpen || !selectedMap) return;
    let cancelled = false;
    setLoading(true);
    setErrorMsg(null);
    setSelectedCells(new Set());

    const loadedDocs = visibleDocs.filter((d) => d.loaded);
    Promise.allSettled(
      loadedDocs.map(async (doc) => {
        const mat =
          doc.id === activeDocId && activeMatrix
            ? activeMatrix
            : await extractMapFromDocument(doc.id, selectedMap);
        return [doc.id, mat] as const;
      })
    )
      .then((results) => {
        if (cancelled) return;
        const mapObj: Record<string, number[][]> = {};
        const failures: string[] = [];
        results.forEach((res, idx) => {
          if (res.status === 'fulfilled') {
            const [id, mat] = res.value;
            mapObj[id] = mat;
          } else {
            const docLabel = loadedDocs[idx]?.label ?? 'ROM';
            const reason = res.reason instanceof Error ? res.reason.message : String(res.reason);
            failures.push(`${docLabel}: ${reason}`);
          }
        });
        setMatricesByDoc(mapObj);
        if (failures.length > 0 && Object.keys(mapObj).length === 0) {
          setErrorMsg(failures[0]);
        } else if (failures.length > 0) {
          setErrorMsg(`Partial compare (${failures.join('; ')})`);
        }
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });

    return () => {
      cancelled = true;
    };
  }, [isOpen, selectedMap, visibleDocs, activeDocId, activeMatrix, romRevision, extractMapFromDocument]);

  if (!mounted) return null;

  const activeMat = activeDocId ? matricesByDoc[activeDocId] : undefined;
  const donorMat = donorDocId ? matricesByDoc[donorDocId] : undefined;
  const decimals = selectedMap?.scaling.decimals ?? 1;

  const toggleCell = (r: number, c: number) => {
    const key = `${r}:${c}`;
    setSelectedCells((prev) => {
      const next = new Set(prev);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  };

  const selectAllDifferences = () => {
    if (!activeMat || !donorMat) return;
    const diffSet = new Set<string>();
    for (let r = 0; r < activeMat.length; r++) {
      for (let c = 0; c < (activeMat[r]?.length ?? 0); c++) {
        if (Math.abs((donorMat[r]?.[c] ?? 0) - (activeMat[r]?.[c] ?? 0)) > 1e-6) {
          diffSet.add(`${r}:${c}`);
        }
      }
    }
    setSelectedCells(diffSet);
  };

  const handleCopy = async (copyAll: boolean) => {
    if (!selectedMap || !donorDocId || busyCopy) return;
    const coords: Array<[number, number]> | null = copyAll
      ? null
      : Array.from(selectedCells).map((k) => {
          const [r, c] = k.split(':').map((n) => Number.parseInt(n, 10));
          return [r, c];
        });
    if (coords && coords.length === 0) return;

    setBusyCopy(true);
    setErrorMsg(null);
    try {
      const donorLabel = donorCandidates.find((d) => d.id === donorDocId)?.label ?? donorDocId;
      const ok = await copyMapCellsFromDocument(
        donorDocId,
        selectedMap,
        selectedMap,
        coords,
        copyAll
          ? `Copy full ${selectedMap.name} from ${donorLabel}`
          : `Copy ${coords?.length ?? 0} cell(s) of ${selectedMap.name} from ${donorLabel}`
      );
      if (ok) {
        onCopied?.(
          copyAll
            ? `Copied full ${selectedMap.name} from ${donorLabel}`
            : `Copied ${coords?.length ?? 0} cell(s) from ${donorLabel}`
        );
      }
    } catch (err) {
      setErrorMsg(err instanceof Error ? err.message : String(err));
    } finally {
      setBusyCopy(false);
    }
  };

  return (
    <div
      data-testid="multi-rom-compare-modal"
      role="dialog"
      aria-modal="true"
      aria-label="Multi-ROM Map Comparison (2 to 4 ROMs)"
      className={`kivi-backdrop fixed inset-0 z-50 flex items-center justify-center p-4 ${
        animState === 'closing' ? 'kivi-anim-backdrop-out' : 'kivi-anim-backdrop-in'
      }`}
      onClick={(e) => {
        if (e.target === e.currentTarget) onClose();
      }}
    >
      <div
        ref={modalCardRef}
        className={`flex max-h-[88vh] w-full max-w-5xl flex-col overflow-hidden rounded-2xl kivi-floating-window bg-kiviSurface text-xs text-kiviInk ${
          animState === 'closing' ? 'kivi-anim-pop-out' : 'kivi-anim-pop-in'
        }`}
      >
        <div className="flex items-center justify-between border-b border-kiviBorder px-4 py-3">
          <div className="flex items-center gap-2">
            <Columns className="h-4 w-4 text-kiviAccent" />
            <h2 className="text-sm font-semibold">
              Multi-ROM Map Compare (2-4 ROMs){selectedMap ? ` : ${selectedMap.name}` : ''}
            </h2>
          </div>
          <button
            type="button"
            aria-label="Close Multi-ROM Compare"
            onClick={onClose}
            className="flex h-7 w-7 items-center justify-center rounded-md text-kiviMuted hover:bg-kiviElevated hover:text-kiviInk"
          >
            <X className="h-4 w-4" />
          </button>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-kiviBorder/70 bg-kiviSurface px-4 py-2">
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-[11px] text-kiviMuted">
              Loaded Slots ({visibleDocs.length}/4):
            </span>
            {visibleDocs.map((doc, idx) => (
              <span
                key={doc.id}
                className={`rounded border px-2 py-0.5 text-[11px] font-medium ${
                  doc.id === activeDocId
                    ? 'border-kiviAccent/60 bg-kiviAccent/15 text-kiviAccent'
                    : 'border-kiviBorder bg-kiviSurface text-kiviSecondary'
                }`}
              >
                #{idx + 1} {doc.label}
                {doc.id === activeDocId ? ' (Active)' : ''}
              </span>
            ))}
            {onOpenExtraRom && visibleDocs.length < 4 && (
              <button
                type="button"
                onClick={onOpenExtraRom}
                className="flex items-center gap-1 rounded border border-kiviBorder bg-kiviSurface px-2 py-0.5 text-[11px] text-kiviInk hover:border-kiviAccent"
              >
                <FolderPlus className="h-3 w-3 text-kiviAccent" />
                <span>Add Comparison ROM</span>
              </button>
            )}
          </div>

          {donorCandidates.length > 0 && (
            <div className="flex flex-wrap items-center gap-2">
              <label className="flex items-center gap-1.5 text-[11px] text-kiviSecondary">
                <span>Donor ROM:</span>
                <select
                  data-testid="multi-rom-donor-select"
                  value={donorDocId}
                  onChange={(e) => setDonorDocId(e.target.value)}
                  className="h-7 rounded border border-kiviBorder bg-kiviSurface px-2 text-[11px] text-kiviInk"
                >
                  {donorCandidates.map((d) => (
                    <option key={d.id} value={d.id}>
                      {d.label}
                    </option>
                  ))}
                </select>
              </label>
              <button
                type="button"
                data-testid="btn-multi-rom-select-diffs"
                onClick={selectAllDifferences}
                disabled={!activeMat || !donorMat}
                className="h-7 rounded border border-kiviBorder bg-kiviSurface px-2.5 text-[11px] text-kiviInk hover:border-kiviAccent disabled:opacity-40"
              >
                Select Differences
              </button>
              <button
                type="button"
                data-testid="btn-multi-rom-copy"
                onClick={() => void handleCopy(false)}
                disabled={selectedCells.size === 0 || busyCopy || !selectedMap}
                className="flex h-7 items-center gap-1 rounded bg-kiviAccent px-2.5 text-[11px] font-semibold text-kiviAccentFg disabled:opacity-40"
              >
                <Copy className="h-3 w-3" />
                <span>Copy Selected ({selectedCells.size})</span>
              </button>
              <button
                type="button"
                data-testid="btn-multi-rom-copy-all"
                onClick={() => void handleCopy(true)}
                disabled={busyCopy || !selectedMap || !donorDocId}
                className="h-7 rounded border border-kiviAccent/50 bg-kiviAccent/15 px-2.5 text-[11px] font-semibold text-kiviAccent hover:bg-kiviAccent/25 disabled:opacity-40"
              >
                Copy Full Table
              </button>
            </div>
          )}
        </div>

        <div className="flex-1 overflow-auto p-4">
          {errorMsg && (
            <div className="mb-3 rounded border border-kiviRed/50 bg-kiviRed/10 px-3 py-2 text-[11px] text-kiviRed">
              {errorMsg}
            </div>
          )}

          {!selectedMap ? (
            <p className="py-8 text-center text-kiviMuted">
              Select a calibrated table first to compare across loaded ROM tabs.
            </p>
          ) : donorCandidates.length === 0 ? (
            <div className="py-8 text-center text-kiviMuted">
              Open at least 2 ROM tabs (up to 4) to inspect side-by-side deltas and copy values into the active ROM.
            </div>
          ) : loading || !activeMat || !donorMat ? (
            <div className="py-8 text-center text-kiviMuted">Extracting matrices across ROM documents...</div>
          ) : (
            <div className="space-y-4">
              <div className="overflow-auto rounded-lg border border-kiviBorder">
                <table className="w-max min-w-full border-collapse text-center font-sans text-[11px] tabular-nums">
                  <thead>
                    <tr className="bg-kiviBg text-kiviSecondary">
                      <th className="sticky left-0 border border-kiviBorder bg-kiviBg px-2 py-1">Row</th>
                      {Array.from({ length: selectedMap.cols }).map((_, c) => (
                        <th key={c} className="border border-kiviBorder px-2 py-1">
                          {displayAxes.xLabels[c] ?? `C${c}`}
                        </th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {activeMat.map((rowVals, r) => (
                      <tr key={r}>
                        <th className="sticky left-0 border border-kiviBorder bg-kiviBg px-2 py-1 text-right text-kiviSecondary">
                          {displayAxes.yLabels[r] ?? `R${r}`}
                        </th>
                        {rowVals.map((activeVal, c) => {
                          const donorVal = donorMat[r]?.[c] ?? activeVal;
                          const delta = donorVal - activeVal;
                          const changed = Math.abs(delta) > 1e-6;
                          const isSelected = selectedCells.has(`${r}:${c}`);
                          return (
                            <td
                              key={c}
                              className={`border border-kiviBorder/60 p-0 transition-colors ${
                                isSelected
                                  ? 'bg-kiviAccent/25 text-kiviInk ring-2 ring-inset ring-kiviAccent'
                                  : changed
                                    ? 'bg-kiviWarn/15 text-kiviInk hover:bg-kiviWarn/25'
                                    : 'bg-kiviSurface text-kiviMuted hover:bg-kiviElevated'
                              }`}
                            >
                              <button
                                type="button"
                                aria-pressed={isSelected}
                                aria-label={`Row ${r + 1} column ${c + 1}: donor ${donorVal.toFixed(decimals)}, active ${activeVal.toFixed(decimals)}`}
                                onClick={() => toggleCell(r, c)}
                                title={`Active: ${activeVal.toFixed(decimals)} | Donor: ${donorVal.toFixed(decimals)} | Delta: ${delta >= 0 ? '+' : ''}${delta.toFixed(decimals)}`}
                                className="flex h-full w-full cursor-pointer flex-col items-center justify-center px-2 py-1 focus-visible:outline-2 focus-visible:outline-kiviAccent"
                              >
                                <span className="leading-tight font-semibold">
                                  {donorVal.toFixed(decimals)}
                                </span>
                                {changed && (
                                  <span className="text-[9px] text-kiviWarn">
                                    {delta >= 0 ? '+' : ''}
                                    {delta.toFixed(decimals)}
                                  </span>
                                )}
                              </button>
                            </td>
                          );
                        })}
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>

              <div className="grid grid-cols-1 gap-2 sm:grid-cols-2 lg:grid-cols-4">
                {visibleDocs.map((doc) => {
                  const mat = matricesByDoc[doc.id];
                  const flat = mat ? mat.flat() : [];
                  const minV = flat.length > 0 ? Math.min(...flat) : 0;
                  const maxV = flat.length > 0 ? Math.max(...flat) : 0;
                  const meanV =
                    flat.length > 0 ? flat.reduce((acc, v) => acc + v, 0) / flat.length : 0;
                  return (
                    <div
                      key={doc.id}
                      className="rounded-md border border-kiviBorder/70 bg-kiviBg p-2.5 text-[11px]"
                    >
                      <div className="truncate font-semibold text-kiviInk">{doc.label}</div>
                      <div className="mt-1 space-y-0.5 font-sans text-[10px] text-kiviSecondary tabular-nums">
                        <div>Min: {minV.toFixed(decimals)}</div>
                        <div>Mean: {meanV.toFixed(decimals)}</div>
                        <div>Max: {maxV.toFixed(decimals)}</div>
                      </div>
                    </div>
                  );
                })}
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
};
