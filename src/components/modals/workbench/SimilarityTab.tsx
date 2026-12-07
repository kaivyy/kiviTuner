import React, { useEffect, useRef, useState } from 'react';
import { Download, GitCompare, Plus } from 'lucide-react';
import type { MapDef } from '../../../types/kivi';
import type { SimilarMapHit } from '../../../lib/workbenchBridge';
import {
  bridgePortDefinitionsAcrossRoms,
  type PortAcrossRomsOutcome,
} from '../../../lib/smartImport';
import { isDesktopApp } from '../../../lib/bridge/romBridge';
import { downloadTextFile } from '../../../lib/exportHelpers';
import { useMapStore } from '../../../stores/useMapStore';
import { similarHitToMapDef } from '../calibrationWorkbenchController';
import { CalibrationScriptCard } from './CalibrationScriptCard';

export interface SimilarityTabProps {
  busy: boolean;
  rom?: Uint8Array | null;
  simMode: 'in-rom' | 'cross-rom';
  simAddrText: string;
  simRows: number;
  simCols: number;
  simBits: number;
  simLittleEndian: boolean;
  simSigned?: boolean;
  minPearsonR: number;
  maxNrmse: number;
  targetRomName: string | null;
  simHits: SimilarMapHit[];
  onSetSimMode: (m: 'in-rom' | 'cross-rom') => void;
  onSetSimAddrText: (v: string) => void;
  onSetSimRows: (n: number) => void;
  onSetSimCols: (n: number) => void;
  onSetSimBits: (n: number) => void;
  onSetSimLittleEndian: (v: boolean) => void;
  onSetMinPearsonR: (v: number) => void;
  onSetMaxNrmse: (v: number) => void;
  onSelectTargetRom: (buf: Uint8Array, name: string) => void;
  onRunSimilarity: () => void;
  onAddMaps: (newMaps: MapDef[], selectFirst?: boolean) => void;
  onSelectMap: (mapId: string) => void;
  onInfo?: (msg: string) => void;
}

export const SimilarityTab: React.FC<SimilarityTabProps> = ({
  busy,
  rom = null,
  simMode,
  simAddrText,
  simRows,
  simCols,
  simBits,
  simLittleEndian,
  simSigned = false,
  minPearsonR,
  maxNrmse,
  targetRomName,
  simHits,
  onSetSimMode,
  onSetSimAddrText,
  onSetSimRows,
  onSetSimCols,
  onSetSimBits,
  onSetSimLittleEndian,
  onSetMinPearsonR,
  onSetMaxNrmse,
  onSelectTargetRom,
  onRunSimilarity,
  onAddMaps,
  onSelectMap: _onSelectMap,
  onInfo,
}) => {
  const activeDocId = useMapStore((s) => s.activeDocId);
  const romLoaded = useMapStore((s) => s.romLoaded);
  const maps = useMapStore((s) => s.maps);
  const [portTargetBytes, setPortTargetBytes] = useState<Uint8Array | null>(null);
  const [portTargetName, setPortTargetName] = useState<string | null>(null);
  const [portBusy, setPortBusy] = useState(false);
  const [portError, setPortError] = useState<string | null>(null);
  const [portOutcome, setPortOutcome] = useState<PortAcrossRomsOutcome | null>(null);
  const portSeqRef = useRef(0);
  const activeDocRef = useRef(activeDocId);
  activeDocRef.current = activeDocId;

  useEffect(() => {
    portSeqRef.current += 1;
    setPortBusy(false);
    setPortError(null);
    setPortOutcome(null);
  }, [activeDocId]);

  const handleAutoPortAll = async () => {
    if (maps.length === 0) {
      setPortError('Load source definitions (XDF/A2L/DAMOS) first.');
      return;
    }
    if (!portTargetBytes || portTargetBytes.length === 0) {
      setPortError('Choose a target ROM binary to port definitions onto.');
      return;
    }
    if (!isDesktopApp()) {
      setPortError(
        'Full 1-click multi-map Auto-Porting requires the kiviTuner desktop engine.'
      );
      return;
    }
    const seq = ++portSeqRef.current;
    const expectedDoc = activeDocId;
    setPortBusy(true);
    setPortError(null);
    try {
      const outcome = await bridgePortDefinitionsAcrossRoms({
        source_doc_id: activeDocId,
        source_rom_bytes: !romLoaded && rom ? Array.from(rom) : null,
        source_maps: maps,
        target_rom_bytes: Array.from(portTargetBytes),
        options: {
          min_pearson_r: minPearsonR,
          max_nrmse: maxNrmse,
          title: `Ported -> ${portTargetName ?? 'Target ROM'}`,
        },
        apply_to_workspace: false,
      });
      if (seq !== portSeqRef.current || activeDocRef.current !== expectedDoc) return;
      if (!outcome) {
        setPortError('Auto-porting engine unavailable.');
        return;
      }
      setPortOutcome(outcome);
      const portedTotal =
        outcome.report.ported_maps +
        outcome.report.ported_constants +
        outcome.report.ported_flags;
      onInfo?.(
        `Auto-port completed: ${portedTotal}/${outcome.report.total_items} item(s) matched (${outcome.report.verification.match_level}).`
      );
    } catch (err) {
      if (seq !== portSeqRef.current) return;
      setPortError(err instanceof Error ? err.message : String(err));
    } finally {
      if (seq === portSeqRef.current) setPortBusy(false);
    }
  };

  return (
  <div className="space-y-3">
    <div className="grid grid-cols-2 gap-2 rounded border border-kiviBorder bg-kiviSurface p-3 md:grid-cols-4">
      <label className="flex flex-col gap-1 text-kiviMuted">
        <span>Mode</span>
        <select
          value={simMode}
          onChange={(e) => onSetSimMode(e.target.value as 'in-rom' | 'cross-rom')}
          className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 text-kiviInk"
        >
          <option value="in-rom">Find Similar in ROM</option>
          <option value="cross-rom">Cross-ROM Migration</option>
        </select>
      </label>
      <label className="flex flex-col gap-1 text-kiviMuted">
        <span>Source Address</span>
        <input
          type="text"
          value={simAddrText}
          onChange={(e) => onSetSimAddrText(e.target.value)}
          className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-sans text-kiviInk"
        />
      </label>
      <label className="flex flex-col gap-1 text-kiviMuted">
        <span>Rows x Cols</span>
        <div className="flex gap-1">
          <input
            type="number"
            min={1}
            value={simRows}
            onChange={(e) => onSetSimRows(Number(e.target.value) || 1)}
            className="w-1/2 rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-sans text-kiviInk"
          />
          <input
            type="number"
            min={1}
            value={simCols}
            onChange={(e) => onSetSimCols(Number(e.target.value) || 1)}
            className="w-1/2 rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-sans text-kiviInk"
          />
        </div>
      </label>
      <label className="flex flex-col gap-1 text-kiviMuted">
        <span>Width / Endian</span>
        <div className="flex items-center gap-2">
          <select
            value={simBits}
            onChange={(e) => onSetSimBits(Number(e.target.value))}
            className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 text-kiviInk"
          >
            <option value={8}>8-bit</option>
            <option value={16}>16-bit</option>
            <option value={32}>32-bit</option>
          </select>
          <label className="flex items-center gap-1 text-kiviSecondary">
            <input
              type="checkbox"
              checked={simLittleEndian}
              onChange={(e) => onSetSimLittleEndian(e.target.checked)}
            />
            <span>LE</span>
          </label>
        </div>
      </label>
      <label className="flex flex-col gap-1 text-kiviMuted">
        <span>Min Pearson r</span>
        <input
          type="number"
          step="0.01"
          min={0}
          max={1}
          value={minPearsonR}
          onChange={(e) => onSetMinPearsonR(Number(e.target.value))}
          className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-sans text-kiviInk"
        />
      </label>
      <label className="flex flex-col gap-1 text-kiviMuted">
        <span>Max NRMSE</span>
        <input
          type="number"
          step="0.01"
          min={0}
          value={maxNrmse}
          onChange={(e) => onSetMaxNrmse(Number(e.target.value))}
          className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-sans text-kiviInk"
        />
      </label>
      {simMode === 'cross-rom' && (
        <label className="col-span-2 flex flex-col gap-1 text-kiviMuted">
          <span>Target ROM ({targetRomName ?? 'none selected'})</span>
          <input
            type="file"
            accept=".bin,.rom"
            onChange={(e) => {
              const file = e.target.files?.[0];
              if (!file) return;
              void file.arrayBuffer().then((buf) => {
                onSelectTargetRom(new Uint8Array(buf), file.name);
              });
            }}
            className="text-[11px] text-kiviSecondary"
          />
        </label>
      )}
    </div>

    <button
      type="button"
      disabled={busy}
      onClick={onRunSimilarity}
      className="rounded bg-kiviAccent/20 px-3 py-1.5 font-medium text-kiviAccent hover:bg-kiviAccent/30 disabled:opacity-50"
    >
      {busy ? 'Matching...' : simMode === 'cross-rom' ? 'Find Migrated Map' : 'Find Similar Maps'}
    </button>

    {simHits.length > 0 && (
      <div className="overflow-x-auto rounded border border-kiviBorder">
        <table className="w-full text-left font-sans text-[11px]">
          <thead className="bg-kiviSurface text-kiviMuted">
            <tr>
              <th className="px-2 py-1.5">Address</th>
              <th className="px-2 py-1.5">Pearson r</th>
              <th className="px-2 py-1.5">NRMSE</th>
              <th className="px-2 py-1.5">Exact Copy</th>
              <th className="px-2 py-1.5">Action</th>
            </tr>
          </thead>
          <tbody className="text-kiviInk">
            {simHits.map((hit, i) => (
              <tr key={i} className="border-t border-kiviBorder">
                <td className="px-2 py-1 text-kiviAccent">
                  0x{hit.address.toString(16).toUpperCase()}
                </td>
                <td className="px-2 py-1">{hit.pearson_r.toFixed(4)}</td>
                <td className="px-2 py-1">{hit.nrmse.toFixed(4)}</td>
                <td className="px-2 py-1">{hit.is_exact_copy ? 'YES' : 'NO'}</td>
                <td className="px-2 py-1">
                  {simMode === 'in-rom' && (
                    <button
                      type="button"
                      onClick={() => {
                        const m = similarHitToMapDef(hit, i, 'sim', simSigned);
                        onAddMaps([m], true);
                      }}
                      className="rounded border border-kiviBorder/70 bg-kiviElevated px-2 py-0.5 text-[10px]"
                    >
                      Open Map
                    </button>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    )}

    <section
      data-testid="workbench-autoport-panel"
      className="space-y-2.5 rounded border border-kiviBorder bg-kiviSurface p-3"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-1.5 font-semibold text-kiviInk">
          <GitCompare className="h-3.5 w-3.5 text-kiviAccent" />
          <span>1-Click Auto-Port Definitions Across ROMs</span>
        </div>
        <span className="font-sans text-[10px] text-kiviMuted">
          Source definitions: {maps.length}
        </span>
      </div>
      <p className="text-[11px] text-kiviMuted">
        Migrates loaded XDF/A2L tables, scalars, and axes to a related software revision using
        weighted Pearson r + NRMSE scoring, consensus shift detection, and shared axis matching.
      </p>

      <div className="flex flex-wrap items-end gap-2">
        <label className="flex flex-1 flex-col gap-1 text-[11px] text-kiviMuted">
          <span>Target ROM Binary ({portTargetName ?? 'not selected'})</span>
          <input
            type="file"
            accept=".bin,.rom,.hex,.s19,.srec"
            onChange={(e) => {
              const f = e.target.files?.[0];
              if (!f) return;
              void f.arrayBuffer().then((buf) => {
                setPortTargetBytes(new Uint8Array(buf));
                setPortTargetName(f.name);
                setPortOutcome(null);
                setPortError(null);
              });
            }}
            className="text-[11px] text-kiviSecondary"
          />
        </label>
        <button
          type="button"
          data-testid="btn-run-autoport"
          disabled={busy || portBusy || maps.length === 0 || !portTargetBytes}
          onClick={() => void handleAutoPortAll()}
          className="cursor-pointer rounded bg-kiviAccent px-3 py-1.5 text-xs font-semibold text-kiviAccentFg hover:opacity-90 disabled:opacity-45 focus-visible:outline-2 focus-visible:outline-kiviAccent"
        >
          {portBusy ? 'Porting Maps...' : 'Run 1-Click Auto-Port'}
        </button>
      </div>

      {portError && (
        <div className="rounded border border-kiviRed/40 bg-kiviRed/10 px-2.5 py-1.5 text-[11px] text-kiviRed">
          {portError}
        </div>
      )}

      {portOutcome && (
        <div className="space-y-2 rounded border border-kiviBorder bg-kiviBg p-2.5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex flex-wrap items-center gap-2 font-sans text-[10px]">
              <span className="rounded border border-kiviGreen/40 bg-kiviGreen/10 px-1.5 py-0.5 text-kiviGreen">
                Maps: {portOutcome.report.ported_maps}
              </span>
              <span className="rounded border border-kiviAccent/40 bg-kiviAccent/10 px-1.5 py-0.5 text-kiviAccent">
                Scalars: {portOutcome.report.ported_constants}
              </span>
              <span className="rounded border border-kiviBorder px-1.5 py-0.5 text-kiviSecondary">
                Flags: {portOutcome.report.ported_flags}
              </span>
              <span className="rounded border border-kiviWarn/40 bg-kiviWarn/10 px-1.5 py-0.5 text-kiviWarn">
                Unmatched: {portOutcome.report.unmatched_items}
              </span>
              <span className="text-kiviMuted">
                Verify: {portOutcome.report.verification.match_level}
              </span>
            </div>

            <div className="flex flex-wrap gap-1.5">
              {portOutcome.ported_maps.length > 0 && (
                <button
                  type="button"
                  onClick={() => {
                    onAddMaps(portOutcome.ported_maps, true);
                    onInfo?.(
                      `Added ${portOutcome.ported_maps.length} ported definition(s) to Map Explorer.`
                    );
                  }}
                  className="inline-flex cursor-pointer items-center gap-1 rounded border border-kiviAccent/50 bg-kiviAccent/15 px-2 py-1 text-[10px] font-semibold text-kiviAccent hover:bg-kiviAccent/25"
                >
                  <Plus className="h-3 w-3" />
                  <span>Apply ({portOutcome.ported_maps.length})</span>
                </button>
              )}
              {portOutcome.report.exported_xdf_xml && (
                <button
                  type="button"
                  onClick={() =>
                    downloadTextFile(
                      portOutcome.report.exported_xdf_xml,
                      `ported_${(portTargetName || 'target').replace(/\.[^.]+$/, '')}.xdf`,
                      'application/xml'
                    )
                  }
                  className="inline-flex cursor-pointer items-center gap-1 rounded border border-kiviBorder bg-kiviSurface px-2 py-1 text-[10px] font-medium text-kiviInk hover:bg-kiviElevated"
                >
                  <Download className="h-3 w-3" />
                  <span>Download .XDF</span>
                </button>
              )}
            </div>
          </div>

          {portOutcome.report.entries.length > 0 && (
            <div className="max-h-48 overflow-auto rounded border border-kiviBorder/70">
              <table className="w-full text-left font-sans text-[10px]">
                <thead className="sticky top-0 bg-kiviSurface text-kiviMuted">
                  <tr>
                    <th className="px-2 py-1">Map</th>
                    <th className="px-2 py-1">Src -&gt; Target</th>
                    <th className="px-2 py-1">Shift</th>
                    <th className="px-2 py-1">r</th>
                    <th className="px-2 py-1">Method</th>
                  </tr>
                </thead>
                <tbody>
                  {portOutcome.report.entries.slice(0, 80).map((entry) => (
                    <tr key={entry.id} className="border-t border-kiviBorder/50 text-kiviSecondary">
                      <td className="max-w-[140px] truncate px-2 py-1 font-sans text-kiviInk">
                        {entry.name}
                      </td>
                      <td className="px-2 py-1 tabular-nums">
                        0x{entry.source_address.toString(16).toUpperCase()} -&gt;{' '}
                        {entry.target_address !== null
                          ? `0x${entry.target_address.toString(16).toUpperCase()}`
                          : 'N/A'}
                      </td>
                      <td className="px-2 py-1 tabular-nums">
                        {entry.ported
                          ? `${entry.shift_bytes >= 0 ? '+' : '-'}0x${Math.abs(entry.shift_bytes)
                              .toString(16)
                              .toUpperCase()}`
                          : '-'}
                      </td>
                      <td className="px-2 py-1 tabular-nums">
                        {entry.ported ? entry.pearson_r.toFixed(3) : '-'}
                      </td>
                      <td className="px-2 py-1">{entry.method}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          )}
        </div>
      )}
    </section>

    <CalibrationScriptCard rom={rom} onInfo={onInfo} />
  </div>
  );
};
