import React, { useEffect, useMemo, useRef, useState } from 'react';
import { ChevronDown, ChevronRight, Cpu, Layers, ShieldAlert, Upload } from 'lucide-react';
import {
  bridgeDescribeFlashTarget,
  bridgePlanDifferentialFlash,
  type DifferentialPlanReport,
  type FlashTargetReport,
} from '../../lib/bridge/romBridge.ts';
import { useMapStore } from '../../stores/useMapStore.ts';
import {
  FLASH_SILICON_PRESETS,
  analyzeFlashSiliconGaps,
  parseJedecChipIdHex,
  sectorSizesFromFlashBlocks,
} from './differentialPreviewModel.ts';

export interface DifferentialFlashPreviewProps {
  baseRom?: Uint8Array | null;
  tunedRom?: Uint8Array | null;
  tunedLabel?: string | null;
  defaultOpen?: boolean;
}

export const DifferentialFlashPreview: React.FC<DifferentialFlashPreviewProps> = ({
  baseRom: propBaseRom,
  tunedRom: propTunedRom = null,
  tunedLabel: propTunedLabel = null,
  defaultOpen = false,
}) => {
  const storeRomData = useMapStore((s) => s.romData);
  const storeOriginalRom = useMapStore((s) => s.originalRomData);
  const romLoaded = useMapStore((s) => s.romLoaded);
  const activeDocId = useMapStore((s) => s.activeDocId);
  const romRevision = useMapStore((s) => s.romRevision);
  const effectiveBase = propBaseRom ?? storeOriginalRom ?? storeRomData;

  const [open, setOpen] = useState(defaultOpen);
  const [chipIdText, setChipIdText] = useState<string>(FLASH_SILICON_PRESETS[0].hexId);
  const [siliconReport, setSiliconReport] = useState<FlashTargetReport | null>(null);
  const [siliconError, setSiliconError] = useState<string | null>(null);

  const [pickedTuned, setPickedTuned] = useState<{ name: string; bytes: Uint8Array } | null>(null);
  const [planReport, setPlanReport] = useState<DifferentialPlanReport | null>(null);
  const [planError, setPlanError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const siliconSeqRef = useRef(0);
  const planSeqRef = useRef(0);

  const activeTunedBytes = propTunedRom ?? pickedTuned?.bytes ?? null;
  const activeTunedName = propTunedLabel ?? pickedTuned?.name ?? null;

  useEffect(() => {
    planSeqRef.current += 1;
    setPlanReport(null);
    setPlanError(null);
  }, [activeDocId, romRevision]);

  const lookupSilicon = async (hexIdStr: string) => {
    const seq = ++siliconSeqRef.current;
    const parsed = parseJedecChipIdHex(hexIdStr);
    if (parsed === null) {
      if (siliconSeqRef.current === seq) {
        setSiliconReport(null);
        setSiliconError('Enter a valid 32-bit JEDEC hex chip ID (e.g. 0x00894471).');
      }
      return null;
    }
    setSiliconError(null);
    try {
      const rep = await bridgeDescribeFlashTarget(parsed);
      if (siliconSeqRef.current !== seq) return null;
      if (!rep) {
        setSiliconReport(null);
        setSiliconError(`Unknown JEDEC flash target 0x${parsed.toString(16).toUpperCase()}.`);
        return null;
      }
      setSiliconReport(rep);
      return rep;
    } catch (err) {
      if (siliconSeqRef.current !== seq) return null;
      setSiliconReport(null);
      setSiliconError(err instanceof Error ? err.message : String(err));
      return null;
    }
  };

  useEffect(() => {
    if (!open) return;
    void lookupSilicon(chipIdText);
  }, [open]);

  const gapSummary = useMemo(
    () => (siliconReport ? analyzeFlashSiliconGaps(siliconReport) : null),
    [siliconReport]
  );

  const runDiffPlan = async () => {
    if (busy) return;
    const seq = ++planSeqRef.current;
    setPlanError(null);
    setPlanReport(null);
    if (!romLoaded && !effectiveBase) {
      setPlanError('Load a stock/base ROM in the workspace first.');
      return;
    }
    if (!activeTunedBytes) {
      setPlanError('Select a tuned .bin image to preview differential flash sectors.');
      return;
    }
    setBusy(true);
    try {
      const silicon = siliconReport ?? (await lookupSilicon(chipIdText));
      if (planSeqRef.current !== seq) return;
      if (!silicon) {
        setPlanError('Select or look up a valid JEDEC flash target first.');
        return;
      }
      const sectorSizes = sectorSizesFromFlashBlocks(silicon.blocks);
      const report = await bridgePlanDifferentialFlash(
        activeTunedBytes,
        effectiveBase ?? null,
        sectorSizes
      );
      if (planSeqRef.current !== seq) return;
      if (!report) {
        setPlanError('Stock and tuned ROM lengths must match to compute a differential sector plan.');
        return;
      }
      setPlanReport(report);
    } catch (err) {
      if (planSeqRef.current === seq) {
        setPlanError(err instanceof Error ? err.message : String(err));
      }
    } finally {
      setBusy(false);
    }
  };

  return (
    <section
      data-testid="differential-flash-preview"
      className="rounded-lg border border-kiviBorder bg-kiviSurface/70 text-xs"
    >
      <button
        type="button"
        data-testid="btn-toggle-diff-preview"
        aria-expanded={open}
        onClick={() => setOpen((v) => !v)}
        className="flex w-full cursor-pointer items-center justify-between gap-2 px-3 py-2 text-left text-[11px] font-semibold text-kiviInk hover:bg-kiviElevated/50 focus-visible:outline-2 focus-visible:outline-kiviAccent"
      >
        <span className="flex items-center gap-1.5">
          {open ? (
            <ChevronDown className="h-3.5 w-3.5 text-kiviAccent" aria-hidden="true" />
          ) : (
            <ChevronRight className="h-3.5 w-3.5 text-kiviMuted" aria-hidden="true" />
          )}
          <Layers className="h-3.5 w-3.5 text-kiviAccent" aria-hidden="true" />
          <span>Differential Sector &amp; Flash Silicon Preview (Read-Only)</span>
        </span>
        <span className="rounded border border-kiviBorder bg-kiviBg px-1.5 py-0.5 text-[9.5px] font-medium text-kiviMuted">
          No Hardware TX
        </span>
      </button>

      {open && (
        <div
          data-testid="differential-flash-preview-body"
          className="max-h-[min(42vh,320px)] space-y-3 overflow-y-auto overscroll-contain border-t border-kiviBorder px-3 py-3"
        >
          <p className="rounded border border-kiviWarn/40 bg-kiviWarn/10 px-2.5 py-1.5 text-[10.5px] text-kiviWarn">
            Read-Only Engineering Preview: classifies JEDEC NOR flash sectors and estimates modified sector erase scope without emitting hardware write/erase commands (`0/17` vendor flashers hardware-validated).
          </p>

          {/* Silicon Flash Target Picker */}
          <div className="flex flex-wrap items-center gap-2">
            <label htmlFor="silicon-preset-select" className="shrink-0 text-[10.5px] text-kiviMuted">
              Flash Silicon:
            </label>
            <select
              id="silicon-preset-select"
              data-testid="select-silicon-preset"
              value={
                FLASH_SILICON_PRESETS.some((p) => p.hexId.toLowerCase() === chipIdText.toLowerCase())
                  ? FLASH_SILICON_PRESETS.find((p) => p.hexId.toLowerCase() === chipIdText.toLowerCase())!.hexId
                  : 'custom'
              }
              onChange={(e) => {
                if (e.target.value !== 'custom') {
                  setChipIdText(e.target.value);
                  void lookupSilicon(e.target.value);
                }
              }}
              className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 text-[11px] text-kiviInk"
            >
              {FLASH_SILICON_PRESETS.map((p) => (
                <option key={p.hexId} value={p.hexId}>
                  {p.label} [{p.hexId}]
                </option>
              ))}
              <option value="custom">Custom JEDEC ID...</option>
            </select>

            <input
              type="text"
              aria-label="Custom JEDEC chip hex ID"
              data-testid="input-jedec-chip-id"
              value={chipIdText}
              onChange={(e) => setChipIdText(e.target.value)}
              className="w-28 rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-mono text-[11px] text-kiviInk"
              placeholder="0x00894471"
            />
            <button
              type="button"
              data-testid="btn-lookup-silicon"
              onClick={() => void lookupSilicon(chipIdText)}
              className="inline-flex cursor-pointer items-center gap-1 rounded border border-kiviAccent/40 bg-kiviAccent/15 px-2.5 py-1 text-[10.5px] font-medium text-kiviAccent hover:bg-kiviAccent/25"
            >
              <Cpu className="h-3 w-3" aria-hidden="true" />
              <span>Classify Chip</span>
            </button>
          </div>

          {siliconError && (
            <div data-testid="silicon-error" className="text-[11px] text-kiviRed">
              {siliconError}
            </div>
          )}

          {siliconReport && (
            <div data-testid="silicon-report-card" className="space-y-2 rounded border border-kiviBorder bg-kiviBg p-2.5">
              <div className="flex flex-wrap items-center justify-between gap-2 text-[11px]">
                <span className="font-semibold text-kiviInk">
                  {siliconReport.model_name} (JEDEC 0x{siliconReport.jedec_id.toString(16).toUpperCase().padStart(8, '0')})
                </span>
                <span className="text-kiviSecondary tabular-nums">
                  {siliconReport.total_size_bytes.toLocaleString()} B · {siliconReport.boot_block_count} Boot Protected · {siliconReport.write_safe_block_count} Write-Safe
                </span>
              </div>

              {gapSummary?.hasPartitionGap && gapSummary.warningMessage && (
                <div
                  data-testid="silicon-partition-gap-warning"
                  role="alert"
                  className="flex items-start gap-1.5 rounded border border-kiviWarn/50 bg-kiviWarn/10 px-2 py-1.5 text-[10.5px] text-kiviWarn"
                >
                  <ShieldAlert className="mt-0.5 h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                  <span>{gapSummary.warningMessage}</span>
                </div>
              )}

              <div className="max-h-36 overflow-y-auto rounded border border-kiviBorder/60">
                <table className="w-full text-left text-[10px] tabular-nums">
                  <thead className="bg-kiviSurface text-kiviMuted">
                    <tr>
                      <th className="px-2 py-1">Start</th>
                      <th className="px-2 py-1">Length</th>
                      <th className="px-2 py-1">Region</th>
                      <th className="px-2 py-1">Protection</th>
                    </tr>
                  </thead>
                  <tbody>
                    {siliconReport.blocks.map((blk, i) => (
                      <tr key={`${blk.start_address}-${i}`} className="border-t border-kiviBorder/40 text-kiviInk">
                        <td className="px-2 py-0.5 font-mono">0x{blk.start_address.toString(16).toUpperCase().padStart(5, '0')}</td>
                        <td className="px-2 py-0.5">{blk.length.toLocaleString()} B</td>
                        <td className="px-2 py-0.5">{blk.block_type}</td>
                        <td className="px-2 py-0.5">
                          {blk.write_safe ? (
                            <span className="text-kiviGreen">Write-Safe Sector</span>
                          ) : (
                            <span className="font-semibold text-kiviRed">Boot Protected</span>
                          )}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          )}

          {/* Differential Planner */}
          <div className="flex flex-wrap items-center gap-2 pt-1">
            {!propTunedRom && (
              <label className="inline-flex cursor-pointer items-center gap-1 rounded border border-kiviBorder bg-kiviBg px-2 py-1 text-[10.5px] text-kiviInk hover:border-kiviAccent">
                <Upload className="h-3 w-3 text-kiviAccent" aria-hidden="true" />
                <span>{activeTunedName ? `Target: ${activeTunedName}` : 'Choose Tuned .bin'}</span>
                <input
                  type="file"
                  data-testid="input-diff-tuned-bin"
                  accept=".bin,.rom,.ori"
                  className="hidden"
                  onChange={(e) => {
                    const f = e.target.files?.[0];
                    e.target.value = '';
                    if (f) {
                      void f.arrayBuffer().then((ab) => setPickedTuned({ name: f.name, bytes: new Uint8Array(ab) }));
                    }
                  }}
                />
              </label>
            )}
            <button
              type="button"
              data-testid="btn-run-diff-plan"
              disabled={busy || !activeTunedBytes}
              onClick={() => void runDiffPlan()}
              className="cursor-pointer rounded border border-kiviAccent/40 bg-kiviAccent/15 px-2.5 py-1 text-[10.5px] font-medium text-kiviAccent hover:bg-kiviAccent/25 disabled:cursor-not-allowed disabled:opacity-50"
            >
              {busy ? 'Planning...' : 'Preview Differential Sectors'}
            </button>
            {activeTunedName && propTunedRom && (
              <span className="text-[10px] text-kiviMuted">Comparing against {activeTunedName}</span>
            )}
          </div>

          {planError && (
            <div data-testid="diff-plan-error" className="text-[11px] text-kiviRed">
              {planError}
            </div>
          )}

          {planReport && (
            <div data-testid="diff-plan-summary" className="space-y-1.5 rounded border border-kiviBorder bg-kiviBg p-2.5">
              <div className="flex flex-wrap items-center justify-between gap-2 text-[11px] tabular-nums">
                <span className="font-semibold text-kiviInk">
                  Modified Sectors: {planReport.modified_sector_count} / {planReport.sectors.length}
                </span>
                <span className="text-kiviAccent font-medium">
                  Bytes to Flash: {planReport.total_bytes_to_flash.toLocaleString()} / {planReport.rom_len.toLocaleString()} B
                </span>
              </div>
              <div className="max-h-36 overflow-y-auto rounded border border-kiviBorder/60">
                <table className="w-full text-left text-[10px] tabular-nums">
                  <thead className="bg-kiviSurface text-kiviMuted">
                    <tr>
                      <th className="px-2 py-1">Sector</th>
                      <th className="px-2 py-1">Offset</th>
                      <th className="px-2 py-1">Size</th>
                      <th className="px-2 py-1">Delta Bytes</th>
                    </tr>
                  </thead>
                  <tbody>
                    {planReport.sectors.map((s) => (
                      <tr key={s.sector_index} className="border-t border-kiviBorder/40">
                        <td className="px-2 py-0.5 text-kiviInk">#{s.sector_index}</td>
                        <td className="px-2 py-0.5 font-mono text-kiviSecondary">
                          0x{s.start_address.toString(16).toUpperCase().padStart(5, '0')}
                        </td>
                        <td className="px-2 py-0.5 text-kiviInk">{s.length.toLocaleString()} B</td>
                        <td className="px-2 py-0.5">
                          {s.is_modified ? (
                            <span className="font-semibold text-kiviWarn">
                              Modified ({s.modified_bytes_count} B)
                            </span>
                          ) : (
                            <span className="text-kiviMuted">Unchanged</span>
                          )}
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          )}
        </div>
      )}
    </section>
  );
};
