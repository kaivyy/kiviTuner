import React, { useMemo, useRef, useState } from 'react';
import { GitMerge, FolderTree, Upload } from 'lucide-react';
import type { MapDef } from '../../../types/kivi';
import type { XdfFullDefinitions } from '../../../lib/workbenchBridge';
import { isDesktopApp } from '../../../lib/tauriRuntime';
import { parseXdfFull, hydrateMapsAxesFromRom } from '../../../lib/xdfParser';
import {
  bridgeApplyXdfMerge,
  bridgePreviewXdfMerge,
  bridgeResolveXdfIncludes,
  type XdfMergePreviewEntry,
} from '../../../lib/xdf/xdfMerge';
import { useMapStore } from '../../../stores/useMapStore';

export interface XdfMergeControlsProps {
  rom: Uint8Array | null;
  defText: string;
  xdfSummary: XdfFullDefinitions;
  onAddMaps: (newMaps: MapDef[], selectFirst?: boolean) => void;
  onInfo: (msg: string) => void;
  onError: (err: string | null) => void;
}

export const XdfMergeControls: React.FC<XdfMergeControlsProps> = ({
  rom,
  defText,
  xdfSummary,
  onAddMaps,
  onInfo,
  onError,
}) => {
  const [busy, setBusy] = useState(false);
  const [warnings, setWarnings] = useState<string[]>([]);
  const [incomingName, setIncomingName] = useState('');
  const [incomingXml, setIncomingXml] = useState('');
  const [previewRows, setPreviewRows] = useState<XdfMergePreviewEntry[] | null>(null);
  const [selectedIds, setSelectedIds] = useState<Set<string>>(new Set());
  const [overwriteExisting, setOverwriteExisting] = useState(true);
  const seqRef = useRef(0);

  const parsedXdf = useMemo(() => {
    try {
      return parseXdfFull(defText);
    } catch {
      return null;
    }
  }, [defText]);

  const includeCount = parsedXdf?.includes?.length ?? 0;
  const mergeCount = parsedXdf?.merges?.length ?? 0;

  const syncPayloadToStore = (payload: {
    maps: MapDef[];
    header?: NonNullable<typeof parsedXdf>['header'];
    patches?: NonNullable<typeof parsedXdf>['patches'];
    checksums?: NonNullable<typeof parsedXdf>['checksums'];
    functions?: NonNullable<typeof parsedXdf>['functions'];
    lookup_tables?: NonNullable<typeof parsedXdf>['lookup_tables'];
    sync_groups?: NonNullable<typeof parsedXdf>['sync_groups'];
    includes?: NonNullable<typeof parsedXdf>['includes'];
    include_overrides?: NonNullable<typeof parsedXdf>['include_overrides'];
    merges?: NonNullable<typeof parsedXdf>['merges'];
  }) => {
    const finalMaps =
      !isDesktopApp() && rom ? hydrateMapsAxesFromRom(payload.maps, rom) : payload.maps;
    useMapStore.getState().setXdfMetadata(
      payload.patches ?? xdfSummary.patches,
      payload.checksums ?? xdfSummary.checksums,
      payload.functions,
      {
        xdfHeaderMeta: payload.header ?? parsedXdf?.header ?? null,
        xdfLookupTables: payload.lookup_tables ?? parsedXdf?.lookup_tables ?? [],
        xdfSyncGroups: payload.sync_groups ?? parsedXdf?.sync_groups ?? [],
        xdfIncludes: payload.includes ?? parsedXdf?.includes ?? [],
        xdfMerges: payload.merges ?? parsedXdf?.merges ?? [],
      }
    );
    if (isDesktopApp()) {
      void useMapStore
        .getState()
        .refreshRomSession()
        .then(() => {
          const st = useMapStore.getState();
          if (st.maps.length > 0 && !st.selectedMapId) {
            st.selectMap(st.maps[0].id);
          }
        })
        .catch(() => {
          useMapStore.getState().setMaps(finalMaps, false);
        });
    } else {
      onAddMaps(finalMaps, true);
    }
  };

  const handleResolveIncludes = async (extraFiles?: Record<string, string>) => {
    const seq = ++seqRef.current;
    setBusy(true);
    onError(null);
    try {
      const outcome = await bridgeResolveXdfIncludes(defText, null, extraFiles, true);
      if (seq !== seqRef.current) return;
      setWarnings(outcome.warnings);
      syncPayloadToStore(outcome.payload);
      onInfo(
        `Resolved ${includeCount} XDF include(s) -> ${outcome.payload.maps.length} total maps${
          outcome.warnings.length ? ` (${outcome.warnings.length} notice(s))` : ''
        }.`
      );
    } catch (err) {
      if (seq !== seqRef.current) return;
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      if (seq === seqRef.current) setBusy(false);
    }
  };

  const handleUploadIncludeFiles = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const files = e.target.files;
    if (!files || files.length === 0) return;
    const map: Record<string, string> = {};
    for (const file of Array.from(files)) {
      map[file.name] = await file.text();
    }
    e.target.value = '';
    await handleResolveIncludes(map);
  };

  const handleSelectMergeFile = async (e: React.ChangeEvent<HTMLInputElement>) => {
    const file = e.target.files?.[0];
    if (!file) return;
    const xml = await file.text();
    e.target.value = '';
    const seq = ++seqRef.current;
    setBusy(true);
    onError(null);
    try {
      const targetDefs = parsedXdf ?? {
        maps: xdfSummary.maps,
        constants: xdfSummary.constants,
        flags: xdfSummary.flags,
        patches: xdfSummary.patches,
        checksums: xdfSummary.checksums,
        functions: [],
      };
      const rows = await bridgePreviewXdfMerge(targetDefs, xml);
      if (seq !== seqRef.current) return;
      setIncomingName(file.name);
      setIncomingXml(xml);
      setPreviewRows(rows);
      setSelectedIds(
        new Set(rows.filter((r) => r.kind !== 'guid_collision' && r.action !== 'skip').map((r) => r.item_id))
      );
    } catch (err) {
      if (seq !== seqRef.current) return;
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      if (seq === seqRef.current) setBusy(false);
    }
  };

  const handleApplyMerge = async () => {
    if (!incomingXml) return;
    const seq = ++seqRef.current;
    setBusy(true);
    onError(null);
    try {
      const targetDefs = parsedXdf ?? {
        maps: xdfSummary.maps,
        constants: xdfSummary.constants,
        flags: xdfSummary.flags,
        patches: xdfSummary.patches,
        checksums: xdfSummary.checksums,
        functions: [],
      };
      const outcome = await bridgeApplyXdfMerge(
        targetDefs,
        incomingXml,
        incomingName || 'merged.xdf',
        overwriteExisting,
        Array.from(selectedIds)
      );
      if (seq !== seqRef.current) return;
      syncPayloadToStore(outcome.payload);
      setPreviewRows(null);
      setIncomingXml('');
      onInfo(`Merged ${outcome.merged_count} item(s) from ${incomingName || 'incoming.xdf'}.`);
    } catch (err) {
      if (seq !== seqRef.current) return;
      onError(err instanceof Error ? err.message : String(err));
    } finally {
      if (seq === seqRef.current) setBusy(false);
    }
  };

  return (
    <div
      data-testid="xdf-merge-controls"
      className="space-y-2 rounded border border-kiviBorder bg-kiviBg/60 p-2.5 text-[11px]"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex flex-wrap items-center gap-2 font-sans text-[10px] text-kiviSecondary">
          <span className="inline-flex items-center gap-1 font-semibold text-kiviInk">
            <FolderTree className="h-3 w-3 text-kiviAccent" />
            <span>XDF Links:</span>
          </span>
          <span>Includes: {includeCount}</span>
          <span>| Merges: {mergeCount}</span>
        </div>
        <div className="flex flex-wrap items-center gap-1.5">
          {includeCount > 0 && (
            <>
              <button
                type="button"
                disabled={busy}
                onClick={() => void handleResolveIncludes()}
                className="rounded border border-kiviBorder bg-kiviSurface px-2 py-0.5 text-[10px] text-kiviInk hover:border-kiviAccent disabled:opacity-40"
              >
                Resolve Includes ({includeCount})
              </button>
              <label className="cursor-pointer rounded border border-kiviBorder bg-kiviSurface px-2 py-0.5 text-[10px] text-kiviSecondary hover:text-kiviInk">
                Attach Include XDFs
                <input
                  type="file"
                  multiple
                  accept=".xdf,.xml"
                  onChange={(e) => void handleUploadIncludeFiles(e)}
                  className="hidden"
                />
              </label>
            </>
          )}
          <label className="inline-flex cursor-pointer items-center gap-1 rounded border border-kiviAccent/40 bg-kiviAccent/10 px-2 py-0.5 text-[10px] text-kiviAccent hover:bg-kiviAccent/20">
            <GitMerge className="h-3 w-3" />
            <span>Merge XDF...</span>
            <input
              type="file"
              accept=".xdf,.xml"
              onChange={(e) => void handleSelectMergeFile(e)}
              className="hidden"
            />
          </label>
        </div>
      </div>

      {warnings.length > 0 && (
        <div className="rounded border border-kiviWarn/40 bg-kiviWarn/10 px-2 py-1 font-sans text-[10px] text-kiviWarn">
          {warnings.map((w, i) => (
            <div key={i}>{w}</div>
          ))}
        </div>
      )}

      {previewRows && (
        <div className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-2">
          <div className="flex flex-wrap items-center justify-between gap-2 text-[10px]">
            <span className="font-sans font-semibold text-kiviInk">
              Merge Preview: {incomingName} ({previewRows.length} entries)
            </span>
            <label className="flex items-center gap-1 text-kiviSecondary">
              <input
                type="checkbox"
                checked={overwriteExisting}
                onChange={(e) => setOverwriteExisting(e.target.checked)}
              />
              <span>Overwrite collisions</span>
            </label>
          </div>
          <div className="max-h-36 overflow-y-auto rounded border border-kiviBorder bg-kiviBg">
            <table className="w-full text-left font-sans text-[10px]">
              <thead className="bg-kiviSurface text-kiviMuted">
                <tr>
                  <th className="px-2 py-1">Use</th>
                  <th className="px-2 py-1">Kind</th>
                  <th className="px-2 py-1">Name</th>
                  <th className="px-2 py-1">Action</th>
                </tr>
              </thead>
              <tbody>
                {previewRows.map((row) => {
                  const isCollisionWarning = row.kind === 'guid_collision';
                  const checked = selectedIds.has(row.item_id);
                  return (
                    <tr key={`${row.kind}-${row.item_id}`} className="border-t border-kiviBorder/60">
                      <td className="px-2 py-0.5">
                        {!isCollisionWarning && (
                          <input
                            type="checkbox"
                            aria-label={`Include ${row.name} (${row.kind}) in XDF merge`}
                            checked={checked}
                            onChange={(e) => {
                              setSelectedIds((prev) => {
                                const next = new Set(prev);
                                if (e.target.checked) next.add(row.item_id);
                                else next.delete(row.item_id);
                                return next;
                              });
                            }}
                          />
                        )}
                      </td>
                      <td className="px-2 py-0.5 text-kiviMuted">{row.kind}</td>
                      <td className="px-2 py-0.5 text-kiviInk">
                        {row.name}
                        {row.existing_name ? ` (existing: ${row.existing_name})` : ''}
                      </td>
                      <td
                        className={`px-2 py-0.5 ${
                          isCollisionWarning || row.action === 'overwrite'
                            ? 'text-kiviWarn'
                            : 'text-kiviGreen'
                        }`}
                      >
                        {row.action}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
          <div className="flex justify-end gap-2">
            <button
              type="button"
              onClick={() => {
                setPreviewRows(null);
                setIncomingXml('');
              }}
              className="rounded border border-kiviBorder px-2 py-0.5 text-[10px] text-kiviSecondary hover:text-kiviInk"
            >
              Cancel
            </button>
            <button
              type="button"
              disabled={busy || selectedIds.size === 0}
              onClick={() => void handleApplyMerge()}
              className="inline-flex cursor-pointer items-center gap-1 rounded bg-kiviAccent px-2.5 py-0.5 text-[10px] font-medium text-kiviAccentFg focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:opacity-40"
            >
              <Upload className="h-3 w-3" />
              <span>Apply Merge ({selectedIds.size})</span>
            </button>
          </div>
        </div>
      )}
    </div>
  );
};
