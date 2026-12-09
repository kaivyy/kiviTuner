import React, { useEffect, useMemo, useRef, useState } from 'react';
import type { ChecksumEngineInfo, DetectedChecksumMatch } from '../../../lib/workbenchBridge';
import {
  bridgeAutoDetectOemChecksums,
  bridgeListOemChecksumEngines,
  bridgeRepairCustomChecksumPlugin,
  bridgeRepairEdc17Crc32c,
  bridgeRepairOemChecksum,
  bridgeRepairXdfChecksums,
  bridgeRepairXdfChecksumSpecs,
  bridgeRunExternalChecksumPlugin,
  bridgeSampleCustomChecksumPlugin,
  bridgeScanExternalChecksumPlugins,
  bridgeSweepBlindChecksums,
  bridgeSweepBlindChecksumsStream,
  bridgeVerifyCustomChecksumPlugin,
  bridgeVerifyEdc17Crc32c,
  bridgeVerifyOemChecksum,
  bridgeVerifyXdfChecksums,
  bridgeVerifyXdfChecksumSpecs,
  type CustomChecksumReport,
  type ExternalPluginCompat,
  type ExternalPluginInfo,
  type ExternalPluginRunPayload,
  type ExternalPluginScanPayload,
  type OemAlgorithmInfo,
  type OemChecksumReport,
  type OwnedTriCoreCrcBlockSpec,
  type SweepMatch,
  type XdfChecksumResult,
  formatXdfChecksumHex,
} from '../../../lib/bridge/ecuToolsBridge';
import type { ScanProgressEvent } from '../../../lib/bridge/windowBridge';
import { useMapStore } from '../../../stores/useMapStore';

export interface ChecksumsTabProps {
  busy: boolean;
  rom: Uint8Array | null;
  engines: ChecksumEngineInfo[];
  checksumMatches: DetectedChecksumMatch[];
  onDetectChecksums: () => void;
  onRepairChecksum: (
    algorithmId: string,
    mode: 'UpdateChecksum' | 'CompensateKeepCrc'
  ) => void;
  onRomUpdated: (nextRom: Uint8Array, checksumOk?: boolean) => Promise<void> | void;
  onInfo: (msg: string) => void;
}

type CoverageFilter = 'all' | 'full' | 'partial' | 'experimental';

function parseAddressInput(raw: string): number | null {
  const s = raw.trim();
  if (!s) return null;
  const val = /^0x/i.test(s) ? Number.parseInt(s.slice(2), 16) : Number.parseInt(s, 16);
  return Number.isInteger(val) && val >= 0 ? val : null;
}

function compatBadgeLabel(compat: ExternalPluginCompat): { text: string; cls: string } {
  switch (compat) {
    case 'open_def_dll':
      return {
        text: 'OPEN DefDLLProc',
        cls: 'border-kiviGreen/40 bg-kiviGreen/10 text-kiviGreen',
      };
    case 'cli_executable':
      return {
        text: 'CLI JSON PLUGIN',
        cls: 'border-kiviGreen/40 bg-kiviGreen/10 text-kiviGreen',
      };
    case 'host_auth_required':
      return {
        text: 'HOST AUTH LOCKED',
        cls: 'border-kiviWarn/40 bg-kiviWarn/10 text-kiviWarn',
      };
    case 'packed_upx':
      return {
        text: 'UPX PACKED',
        cls: 'border-kiviWarn/40 bg-kiviWarn/10 text-kiviWarn',
      };
    default:
      return {
        text: 'UNSUPPORTED',
        cls: 'border-kiviBorder bg-kiviBg text-kiviMuted',
      };
  }
}

export const ChecksumsTab: React.FC<ChecksumsTabProps> = ({
  busy,
  rom,
  engines,
  checksumMatches,
  onDetectChecksums,
  onRepairChecksum,
  onRomUpdated,
  onInfo,
}) => {
  const romLoaded = useMapStore((s) => s.romLoaded);
  const activeDocId = useMapStore((s) => s.activeDocId);
  const romRevision = useMapStore((s) => s.romRevision);
  const refreshRomSession = useMapStore((s) => s.refreshRomSession);
  const xdfChecksums = useMapStore((s) => s.xdfChecksums);
  const hasRom = romLoaded || Boolean(rom && rom.length > 0);

  const [oemEngines, setOemEngines] = useState<OemAlgorithmInfo[]>([]);
  const [catalogSearch, setCatalogSearch] = useState('');
  const [coverageFilter, setCoverageFilter] = useState<CoverageFilter>('all');
  const [oemReports, setOemReports] = useState<OemChecksumReport[]>([]);
  const [lastScannedRev, setLastScannedRev] = useState<number | null>(null);
  const [sweepMatches, setSweepMatches] = useState<SweepMatch[]>([]);
  const [sweepProgress, setSweepProgress] = useState<ScanProgressEvent | null>(null);
  const [xdfXml, setXdfXml] = useState('');
  const [xdfResults, setXdfResults] = useState<XdfChecksumResult[]>([]);
  const [customPluginJson, setCustomPluginJson] = useState('');
  const [customPluginReport, setCustomPluginReport] = useState<CustomChecksumReport | null>(null);
  const [edc17Label, setEdc17Label] = useState('TriCore Main Block');
  const [edc17StartHex, setEdc17StartHex] = useState('0x10000');
  const [edc17EndHex, setEdc17EndHex] = useState('0x1FFFB');
  const [edc17StoreHex, setEdc17StoreHex] = useState('0x1FFFC');
  const [edc17LittleEndian, setEdc17LittleEndian] = useState(true);
  const [edc17Report, setEdc17Report] = useState<OemChecksumReport | null>(null);

  const [pluginFolderPath, setPluginFolderPath] = useState('');
  const [bridgeExecPath, setBridgeExecPath] = useState('');
  const [externalScan, setExternalScan] = useState<ExternalPluginScanPayload | null>(null);
  const [externalRun, setExternalRun] = useState<ExternalPluginRunPayload | null>(null);

  const [localBusy, setLocalBusy] = useState(false);
  const [localError, setLocalError] = useState<string | null>(null);
  const opSeqRef = useRef(0);

  useEffect(() => {
    void bridgeListOemChecksumEngines().then((list) => {
      if (list) setOemEngines(list);
    });
  }, []);

  // Reset ROM-scoped verification state whenever the active document changes.
  useEffect(() => {
    opSeqRef.current += 1;
    setLocalBusy(false);
    setOemReports([]);
    setSweepMatches([]);
    setSweepProgress(null);
    setXdfResults([]);
    setCustomPluginReport(null);
    setEdc17Report(null);
    setExternalRun(null);
    setLocalError(null);
    setLastScannedRev(null);
  }, [activeDocId]);

  const filteredOemEngines = useMemo(() => {
    const q = catalogSearch.trim().toLowerCase();
    return oemEngines.filter((eng) => {
      const cov = eng.coverage ?? 'full';
      if (coverageFilter !== 'all' && cov !== coverageFilter) return false;
      if (!q) return true;
      return `${eng.id} ${eng.name} ${eng.family} ${eng.description}`.toLowerCase().includes(q);
    });
  }, [oemEngines, catalogSearch, coverageFilter]);

  const coverageCounts = useMemo(() => {
    const counts = { full: 0, partial: 0, experimental: 0 };
    for (const eng of oemEngines) {
      const cov = eng.coverage ?? 'full';
      if (cov === 'full') counts.full += 1;
      else if (cov === 'partial') counts.partial += 1;
      else counts.experimental += 1;
    }
    return counts;
  }, [oemEngines]);

  const runLocal = async (fn: (isStale: () => boolean) => Promise<void>) => {
    const seq = ++opSeqRef.current;
    const isStale = () => seq !== opSeqRef.current;
    setLocalBusy(true);
    setLocalError(null);
    try {
      await fn(isStale);
    } catch (err) {
      if (!isStale()) setLocalError(err instanceof Error ? err.message : String(err));
    } finally {
      if (!isStale()) setLocalBusy(false);
    }
  };

  /** Shared helper syncing either active workspace session or standalone modal buffer after repair. */
  const applyRepairOutcome = async (
    applyWorkspace: boolean,
    repairedBytes: number[] | null | undefined,
    allOk: boolean,
    isStale: () => boolean,
    reverifyWorkspace = true
  ) => {
    if (applyWorkspace) {
      await refreshRomSession();
      if (isStale()) return false;
      if (reverifyWorkspace) {
        await useMapStore.getState().verifyChecksum();
      }
      setLastScannedRev(useMapStore.getState().romRevision);
      return !isStale();
    }
    if (repairedBytes) {
      await onRomUpdated(new Uint8Array(repairedBytes), allOk);
      if (isStale()) return false;
      if (reverifyWorkspace) {
        await useMapStore.getState().verifyChecksum();
      }
      setLastScannedRev(useMapStore.getState().romRevision);
      return !isStale();
    }
    if (reverifyWorkspace) {
      useMapStore.getState().setChecksumStatus(allOk ? 'valid' : 'invalid');
    }
    return true;
  };

  const handleDetectOem = () =>
    runLocal(async (isStale) => {
      if (!hasRom) {
        setLocalError('Load a ROM binary first.');
        return;
      }
      const reports = await bridgeAutoDetectOemChecksums(rom);
      if (isStale()) return;
      if (!reports) {
        setLocalError('Requires the kiviTuner desktop application.');
        return;
      }
      setOemReports(reports);
      await useMapStore.getState().verifyChecksum();
      if (isStale()) return;
      setLastScannedRev(useMapStore.getState().romRevision);
      onInfo(`OEM Checksum Scan matched ${reports.length} algorithm(s).`);
    });

  const handleVerifySpecificOem = (algorithmId: string) =>
    runLocal(async (isStale) => {
      if (!hasRom) {
        setLocalError('Load a ROM binary first.');
        return;
      }
      const report = await bridgeVerifyOemChecksum(algorithmId, rom);
      if (isStale()) return;
      if (!report) {
        setLocalError('Requires the kiviTuner desktop application.');
        return;
      }
      setOemReports((prev) => {
        const rest = prev.filter((r) => r.algorithm_id !== report.algorithm_id);
        return [report, ...rest];
      });
      setLastScannedRev(useMapStore.getState().romRevision);
      onInfo(
        `${report.algorithm_name}: ${report.all_ok ? 'ALL OK' : 'NEEDS REPAIR'} (${report.blocks.length} block(s)).`
      );
    });

  const handleRepairOem = (algorithmId: string) =>
    runLocal(async (isStale) => {
      if (!hasRom) return;
      const applyWorkspace = !rom && romLoaded;
      const expectedDoc = applyWorkspace ? activeDocId : null;
      const res = await bridgeRepairOemChecksum(algorithmId, rom, applyWorkspace, expectedDoc);
      if (isStale()) return;
      if (!res) {
        setLocalError('Requires the kiviTuner desktop application.');
        return;
      }
      await applyRepairOutcome(applyWorkspace, res.repaired_bytes, res.report.all_ok, isStale);
      if (isStale()) return;
      setOemReports((prev) => {
        const idx = prev.findIndex((r) => r.algorithm_id === algorithmId);
        if (idx < 0) return [res.report, ...prev];
        return prev.map((r) => (r.algorithm_id === algorithmId ? res.report : r));
      });
      onInfo(`Repaired ${res.report.algorithm_name} (${res.report.all_ok ? 'ALL OK' : 'CHECK'}).`);
    });

  const handleBlindSweep = () =>
    runLocal(async (isStale) => {
      if (!hasRom) {
        setLocalError('Load a ROM binary first.');
        return;
      }
      setSweepProgress({ stage: 'starting', percent: 5, message: 'Running blind checksum sweep...' });
      const hits =
        !rom && romLoaded
          ? await bridgeSweepBlindChecksumsStream((ev) => {
              if (!isStale()) setSweepProgress(ev);
            })
          : await bridgeSweepBlindChecksums(rom);
      if (isStale()) return;
      setSweepProgress(null);
      if (!hits) {
        setLocalError('Requires the kiviTuner desktop application.');
        return;
      }
      setSweepMatches(hits);
      onInfo(`Blind checksum sweep found ${hits.length} candidate(s).`);
    });

  const handleEdc17 = (repair: boolean) =>
    runLocal(async (isStale) => {
      if (!hasRom) {
        setLocalError('Load a ROM binary first.');
        return;
      }
      const start = parseAddressInput(edc17StartHex);
      const end_incl = parseAddressInput(edc17EndHex);
      const store_offset = parseAddressInput(edc17StoreHex);
      if (start === null || end_incl === null || store_offset === null) {
        setLocalError('Enter valid hex offsets for EDC17 start, end, and store.');
        return;
      }
      const specs: OwnedTriCoreCrcBlockSpec[] = [
        {
          label: edc17Label.trim() || 'TriCore CRC-32C',
          start,
          end_incl,
          store_offset,
          little_endian: edc17LittleEndian,
        },
      ];
      if (repair) {
        const applyWorkspace = !rom && romLoaded;
        const res = await bridgeRepairEdc17Crc32c(
          specs,
          rom,
          applyWorkspace,
          applyWorkspace ? activeDocId : null
        );
        if (isStale()) return;
        if (!res) {
          setLocalError('Requires the kiviTuner desktop application.');
          return;
        }
        setEdc17Report(res.report);
        await applyRepairOutcome(applyWorkspace, res.repaired_bytes, res.report.all_ok, isStale);
        if (isStale()) return;
        onInfo(`EDC17 CRC-32C repaired (${res.report.all_ok ? 'ALL OK' : 'CHECK'}).`);
      } else {
        const rep = await bridgeVerifyEdc17Crc32c(specs, rom);
        if (isStale()) return;
        if (!rep) {
          setLocalError('Requires the kiviTuner desktop application.');
          return;
        }
        setEdc17Report(rep);
        onInfo(`EDC17 CRC-32C verified (${rep.all_ok ? 'VALID' : 'STALE'}).`);
      }
    });

  const handleXdfChecksums = (repair: boolean) =>
    runLocal(async (isStale) => {
      if (!hasRom || !xdfXml.trim()) {
        setLocalError('Load a ROM and paste/load an XDF XML containing <XDFCHECKSUM>.');
        return;
      }
      if (repair) {
        const applyWorkspace = !rom && romLoaded;
        const expectedDoc = applyWorkspace ? activeDocId : null;
        const res = await bridgeRepairXdfChecksums(xdfXml, rom, applyWorkspace, expectedDoc);
        if (isStale()) return;
        if (!res) {
          setLocalError('Requires the kiviTuner desktop application.');
          return;
        }
        setXdfResults(res.results);
        const allOk = res.results.every((r) => r.ok);
        await applyRepairOutcome(applyWorkspace, res.repaired_bytes, allOk, isStale, true);
        if (isStale()) return;
        onInfo(`Repaired ${res.results.length} XDF checksum(s).`);
      } else {
        const res = await bridgeVerifyXdfChecksums(xdfXml, rom);
        if (isStale()) return;
        if (!res) {
          setLocalError('Requires the kiviTuner desktop application.');
          return;
        }
        setXdfResults(res);
        onInfo(`Verified ${res.length} XDF checksum(s).`);
      }
    });

  const handleWorkspaceXdfChecksums = (repair: boolean) =>
    runLocal(async (isStale) => {
      if (!hasRom || xdfChecksums.length === 0) {
        setLocalError('Load a ROM and an XDF containing <XDFCHECKSUM> rules first.');
        return;
      }
      if (repair) {
        const applyWorkspace = !rom && romLoaded;
        const expectedDoc = applyWorkspace ? activeDocId : null;
        const res = await bridgeRepairXdfChecksumSpecs(xdfChecksums, rom, applyWorkspace, expectedDoc);
        if (isStale()) return;
        if (!res) {
          setLocalError('Unable to repair loaded XDF checksums.');
          return;
        }
        setXdfResults(res.results);
        const allOk = res.results.every((r) => r.ok);
        await applyRepairOutcome(applyWorkspace, res.repaired_bytes, allOk, isStale);
        if (isStale()) return;
        onInfo(`Repaired ${res.results.length} loaded XDF checksum(s).`);
      } else {
        const res = await bridgeVerifyXdfChecksumSpecs(xdfChecksums, rom);
        if (isStale()) return;
        if (!res) {
          setLocalError('Unable to verify loaded XDF checksums.');
          return;
        }
        setXdfResults(res);
        const allOk = res.length > 0 && res.every((r) => r.ok);
        useMapStore.getState().setChecksumStatus(allOk ? 'valid' : 'invalid');
        await useMapStore.getState().verifyChecksum();
        onInfo(`Verified ${res.length} loaded XDF checksum(s).`);
      }
    });

  const handleLoadSampleCustomPlugin = () =>
    runLocal(async (isStale) => {
      const sample = await bridgeSampleCustomChecksumPlugin();
      if (isStale()) return;
      if (!sample) {
        setLocalError('Requires the kiviTuner desktop application.');
        return;
      }
      setCustomPluginJson(sample);
      setCustomPluginReport(null);
    });

  const handleCustomPlugin = (repair: boolean) =>
    runLocal(async (isStale) => {
      if (!hasRom || !customPluginJson.trim()) {
        setLocalError('Load a ROM binary and paste or load a custom checksum JSON plugin.');
        return;
      }
      if (repair) {
        const applyWorkspace = !rom && romLoaded;
        const res = await bridgeRepairCustomChecksumPlugin(
          customPluginJson,
          rom,
          applyWorkspace,
          applyWorkspace ? activeDocId : null
        );
        if (isStale()) return;
        if (!res) {
          setLocalError('Requires the kiviTuner desktop application.');
          return;
        }
        setCustomPluginReport(res.report);
        await applyRepairOutcome(applyWorkspace, res.repaired_bytes, res.report.all_valid, isStale, true);
        if (isStale()) return;
        onInfo(
          `Custom plugin '${res.report.plugin_name}': ${res.report.all_valid ? 'REPAIRED' : 'CHECK'}.`
        );
      } else {
        const rep = await bridgeVerifyCustomChecksumPlugin(customPluginJson, rom);
        if (isStale()) return;
        if (!rep) {
          setLocalError('Requires the kiviTuner desktop application.');
          return;
        }
        setCustomPluginReport(rep);
        onInfo(
          `Custom plugin '${rep.plugin_name}': ${rep.all_valid ? 'ALL VALID' : 'STALE'}.`
        );
      }
    });

  const handleScanExternalPlugins = () =>
    runLocal(async (isStale) => {
      if (!pluginFolderPath.trim()) {
        setLocalError('Enter an external plugin folder path to scan.');
        return;
      }
      const res = await bridgeScanExternalChecksumPlugins(pluginFolderPath);
      if (isStale()) return;
      if (!res) {
        setLocalError('External plugin scanning requires the kiviTuner desktop application.');
        return;
      }
      setExternalScan(res);
      setExternalRun(null);
      onInfo(`Scanned ${res.plugins.length} external plugin candidate(s) in ${res.dir_path}.`);
    });

  const handleRunExternalPlugin = (plugin: ExternalPluginInfo, action: 'verify' | 'repair') =>
    runLocal(async (isStale) => {
      if (!romLoaded) {
        setLocalError('Load an active ROM workspace first to run an external plugin.');
        return;
      }
      const snapRev = useMapStore.getState().romRevision;
      const res = await bridgeRunExternalChecksumPlugin(plugin.path, action, {
        bridgePath: bridgeExecPath.trim() || null,
        applyToLoaded: action === 'repair',
        expectedRomRevision: snapRev,
      });
      if (isStale()) return;
      if (!res) {
        setLocalError('External plugin execution requires the kiviTuner desktop application.');
        return;
      }
      setExternalRun(res);
      if (action === 'repair' && res.applied_to_workspace) {
        await refreshRomSession();
        if (isStale()) return;
        await useMapStore.getState().verifyChecksum();
        setLastScannedRev(useMapStore.getState().romRevision);
      }
      onInfo(`${plugin.file_name} (${action}): ${res.status.toUpperCase()}: ${res.message}`);
    });

  const isBusy = busy || localBusy;
  const staleNotice =
    oemReports.length > 0 && lastScannedRev !== null && romRevision !== lastScannedRev;

  return (
    <div className="space-y-3">
      {localError && (
        <div className="rounded border border-kiviRed/40 bg-kiviRed/10 px-3 py-2 text-[11px] text-kiviRed">
          {localError}
        </div>
      )}

      <div className="flex flex-wrap items-center justify-between gap-2 rounded border border-kiviBorder bg-kiviSurface p-3">
        <div className="space-y-0.5 text-kiviSecondary">
          <div>
            Registered Engines: <span className="font-sans font-semibold text-kiviInk">{engines.length}</span> Moto /{' '}
            <span className="font-sans font-semibold text-kiviInk">{oemEngines.length}</span> Total OEM
          </div>
          {oemEngines.length > 0 && (
            <div className="flex flex-wrap gap-1.5 text-[10px]">
              <span className="rounded border border-kiviGreen/30 bg-kiviGreen/10 px-1.5 py-0.5 text-kiviGreen">
                Full: {coverageCounts.full}
              </span>
              <span className="rounded border border-kiviWarn/30 bg-kiviWarn/10 px-1.5 py-0.5 text-kiviWarn">
                Partial (RSA/Flasher): {coverageCounts.partial}
              </span>
              <span className="rounded border border-kiviBorder bg-kiviBg px-1.5 py-0.5 text-kiviMuted">
                Experimental: {coverageCounts.experimental}
              </span>
            </div>
          )}
        </div>
        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            disabled={isBusy}
            onClick={onDetectChecksums}
            className="rounded bg-kiviAccent/20 px-3 py-1 font-medium text-kiviAccent hover:bg-kiviAccent/30 disabled:opacity-50"
          >
            {isBusy ? 'Inspecting...' : 'Auto-Detect Moto'}
          </button>
          <button
            type="button"
            disabled={isBusy}
            onClick={() => void handleDetectOem()}
            className="rounded border border-kiviGreen/40 bg-kiviGreen/10 px-3 py-1 font-medium text-kiviGreen hover:bg-kiviGreen/20 disabled:opacity-50"
          >
            Auto-Detect All OEM ({oemEngines.length || 55})
          </button>
          <button
            type="button"
            disabled={isBusy}
            onClick={() => void handleBlindSweep()}
            className="rounded border border-kiviAccent/40 bg-kiviAccent/10 px-3 py-1 font-medium text-kiviAccent hover:bg-kiviAccent/20 disabled:opacity-50"
          >
            Blind Checksum Sweep
          </button>
        </div>
      </div>

      {staleNotice && (
        <div className="flex flex-wrap items-center justify-between gap-2 rounded border border-kiviWarn/40 bg-kiviWarn/10 px-3 py-2 text-[11px] text-kiviWarn">
          <span>Active ROM changed since this scan; re-run Auto-Detect to refresh block hashes.</span>
          <button
            type="button"
            disabled={isBusy}
            onClick={() => void handleDetectOem()}
            className="rounded border border-kiviWarn/40 bg-kiviBg px-2 py-0.5 font-semibold text-kiviInk hover:border-kiviAccent"
          >
            Re-Verify Now
          </button>
        </div>
      )}

      {oemReports.length > 0 && (
        <div className="space-y-2">
          {oemReports.map((rep) => (
            <div
              key={`${rep.algorithm_id}-${rep.variant}`}
              className="space-y-1.5 rounded border border-kiviBorder bg-kiviSurface p-3"
            >
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div>
                  <span className="font-semibold text-kiviInk">{rep.algorithm_name}</span>{' '}
                  <span className="text-[10px] text-kiviMuted">({rep.family} / {rep.variant})</span>{' '}
                  <span
                    className={`rounded px-1.5 py-0.5 font-sans text-[10px] ${
                      rep.all_ok
                        ? rep.coverage === 'partial' || rep.coverage === 'experimental'
                          ? 'border border-kiviWarn/40 bg-kiviWarn/10 text-kiviWarn'
                          : 'border border-kiviGreen/40 bg-kiviGreen/10 text-kiviGreen'
                        : 'border border-kiviRed/40 bg-kiviRed/10 text-kiviRed'
                    }`}
                  >
                    {rep.all_ok
                      ? rep.coverage === 'partial'
                        ? 'PARTIAL OK'
                        : rep.coverage === 'experimental'
                          ? 'EXPERIMENTAL OK'
                          : 'VALID'
                      : 'NEEDS REPAIR'}
                  </span>
                  {rep.coverage && (
                    <span className="ml-1 rounded border border-kiviBorder bg-kiviBg px-1.5 py-0.5 font-sans text-[10px] uppercase text-kiviSecondary">
                      {rep.coverage}
                      {rep.flasher_may_be_required ? ' | Flasher CS Req' : ''}
                    </span>
                  )}
                </div>
                <button
                  type="button"
                  disabled={
                    isBusy ||
                    (rep.blocks.length === 0
                      ? rep.algorithm_id === 'bosch_tricore_med17_auto'
                      : !rep.blocks.some((b) => b.correctable))
                  }
                  onClick={() => void handleRepairOem(rep.algorithm_id)}
                  className="rounded border border-kiviGreen/40 bg-kiviGreen/10 px-2.5 py-1 text-[11px] text-kiviGreen disabled:opacity-50"
                >
                  Repair OEM Checksum
                </button>
              </div>
              {rep.notes.length > 0 && (
                <div className="space-y-0.5 rounded border border-kiviWarn/30 bg-kiviWarn/10 px-2 py-1 text-[10px] text-kiviWarn">
                  {rep.notes.map((note, ni) => (
                    <div key={ni}>{note}</div>
                  ))}
                </div>
              )}
              <div className="space-y-1 font-sans text-[10px]">
                {rep.blocks.map((blk, i) => (
                  <div key={i} className="flex justify-between border-t border-kiviBorder pt-1">
                    <span className="text-kiviSecondary">{blk.label}</span>
                    <span className={blk.ok ? 'text-kiviGreen' : 'text-kiviRed'}>
                      {blk.stored !== null ? `0x${blk.stored.toString(16).toUpperCase()}` : '-'} /{' '}
                      {blk.computed !== null ? `0x${blk.computed.toString(16).toUpperCase()}` : '-'}{' '}
                      ({blk.status})
                    </span>
                  </div>
                ))}
              </div>
            </div>
          ))}
        </div>
      )}

      {sweepMatches.length > 0 && (
        <div className="rounded border border-kiviAccent/40 bg-kiviBg p-2.5 font-sans text-[10px]">
          <div className="mb-1 font-semibold text-kiviAccent">
            Blind Checksum Sweep Matches ({sweepMatches.length})
          </div>
          {sweepMatches.slice(0, 10).map((s, i) => (
            <div key={i} className="border-t border-kiviBorder py-1 text-kiviSecondary">
              {s.algo} | region={s.region} | store={s.store_location} ({s.store_le ? 'LE' : 'BE'}) |
              pages={s.pages_matched}/{s.pages_total}
            </div>
          ))}
        </div>
      )}

      {checksumMatches.length > 0 && (
        <div className="space-y-2">
          {checksumMatches.map((m) => (
            <div
              key={m.algorithm_id}
              className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-3"
            >
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div>
                  <span className="font-semibold text-kiviInk">{m.algorithm_name}</span>{' '}
                  <span
                    className={`rounded px-1.5 py-0.5 font-sans text-[10px] ${
                      m.all_ok
                        ? 'border border-kiviGreen/40 bg-kiviGreen/10 text-kiviGreen'
                        : 'border border-kiviRed/40 bg-kiviRed/10 text-kiviRed'
                    }`}
                  >
                    {m.all_ok ? 'VALID' : 'NEEDS REPAIR'}
                  </span>
                  <p className="mt-0.5 text-[11px] text-kiviMuted">{m.notes}</p>
                </div>
                <div className="flex gap-2">
                  <button
                    type="button"
                    disabled={isBusy}
                    onClick={() => onRepairChecksum(m.algorithm_id, 'UpdateChecksum')}
                    className="rounded border border-kiviGreen/40 bg-kiviGreen/10 px-2.5 py-1 text-[11px] text-kiviGreen"
                  >
                    Repair (Update Checksum)
                  </button>
                  {m.supports_keep_crc_mode && (
                    <button
                      type="button"
                      disabled={isBusy}
                      onClick={() => onRepairChecksum(m.algorithm_id, 'CompensateKeepCrc')}
                      className="rounded border border-kiviAccent/40 bg-kiviAccent/10 px-2.5 py-1 text-[11px] text-kiviAccent"
                    >
                      Repair (GF(2) Keep-CRC)
                    </button>
                  )}
                </div>
              </div>
              <div className="space-y-1 font-sans text-[10px]">
                {m.blocks.map((blk, bi) => (
                  <div key={bi} className="flex justify-between border-t border-kiviBorder pt-1">
                    <span className="text-kiviSecondary">{blk.label}</span>
                    <span className={blk.ok ? 'text-kiviGreen' : 'text-kiviRed'}>
                      stored 0x{blk.stored.toString(16).toUpperCase()} / computed 0x
                      {blk.computed.toString(16).toUpperCase()}
                    </span>
                  </div>
                ))}
              </div>
            </div>
          ))}
        </div>
      )}

      {/* External Checksum Plugin Inspector & Open CLI / Bridge */}
      <div className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <span className="font-semibold text-kiviInk">
              External Checksum Plugins (DEV###.dll Inspector &amp; Open CLI Bridge)
            </span>
            <p className="text-[10px] text-kiviMuted">
              Statically inspects PE32 DLLs without execution. UPX-packed or host-authenticated proprietary DLLs are flagged safely and never bypassed; use native engines or open CLI JSON plugins instead.
            </p>
          </div>
          <button
            type="button"
            disabled={isBusy}
            onClick={() => void handleScanExternalPlugins()}
            className="rounded border border-kiviAccent/40 bg-kiviAccent/10 px-2.5 py-1 text-[11px] font-medium text-kiviAccent disabled:opacity-50"
          >
            Scan Folder
          </button>
        </div>

        <div className="grid grid-cols-1 gap-2 md:grid-cols-2">
          <label className="space-y-1 text-[10px] text-kiviSecondary">
            <span>Plugin Directory (DLLs / CLI JSON Scripts)</span>
            <input
              type="text"
              aria-label="External plugin directory path"
              placeholder="/path/to/checksum_plugins"
              value={pluginFolderPath}
              onChange={(e) => setPluginFolderPath(e.target.value)}
              className="w-full rounded border border-kiviBorder/70 bg-kiviBg px-2 py-1 font-sans text-[11px] text-kiviInk"
            />
          </label>
          <label className="space-y-1 text-[10px] text-kiviSecondary">
            <span>Optional Win32 Bridge Helper (winols_bridge.exe for open DefDLLProc DLLs)</span>
            <input
              type="text"
              aria-label="External bridge executable path"
              placeholder="/path/to/winols_bridge.exe"
              value={bridgeExecPath}
              onChange={(e) => setBridgeExecPath(e.target.value)}
              className="w-full rounded border border-kiviBorder/70 bg-kiviBg px-2 py-1 font-sans text-[11px] text-kiviInk"
            />
          </label>
        </div>

        {externalRun && (
          <div
            className={`rounded border px-2.5 py-1.5 text-[11px] ${
              externalRun.ok
                ? 'border-kiviGreen/40 bg-kiviGreen/10 text-kiviGreen'
                : externalRun.status === 'host_auth_required'
                  ? 'border-kiviWarn/40 bg-kiviWarn/10 text-kiviWarn'
                  : 'border-kiviRed/40 bg-kiviRed/10 text-kiviRed'
            }`}
          >
            <span className="font-sans font-semibold uppercase">[{externalRun.status}]</span>{' '}
            <span>{externalRun.message}</span>
            {externalRun.applied_to_workspace && externalRun.sha256 && (
              <span className="ml-2 font-sans text-[10px] text-kiviSecondary">
                SHA256: {externalRun.sha256.slice(0, 12)}...
              </span>
            )}
          </div>
        )}

        {externalScan && (
          <div className="space-y-1.5">
            <div className="flex flex-wrap items-center justify-between gap-2 text-[10px] text-kiviMuted">
              <span>
                Found <strong className="text-kiviInk">{externalScan.plugins.length}</strong> plugin(s) ·
                Host: <span className="font-sans">{externalScan.platform}</span> · Wine:{' '}
                <span className="font-sans">{externalScan.wine_available ? 'available' : 'not found'}</span>
              </span>
            </div>
            {externalScan.plugins.length > 0 && (
              <div className="max-h-56 space-y-1.5 overflow-y-auto pr-1">
                {externalScan.plugins.map((pl) => {
                  const badge = compatBadgeLabel(pl.compat);
                  const runnable =
                    pl.compat === 'open_def_dll' || pl.compat === 'cli_executable';
                  return (
                    <div
                      key={pl.path}
                      className="space-y-1 rounded border border-kiviBorder bg-kiviBg p-2 text-[10px]"
                    >
                      <div className="flex flex-wrap items-center justify-between gap-2">
                        <div className="flex flex-wrap items-center gap-1.5">
                          <span className="font-sans font-semibold text-kiviInk">{pl.file_name}</span>
                          {pl.dev_num !== null && (
                            <span className="rounded border border-kiviBorder px-1 py-0.5 font-sans text-[9px] text-kiviSecondary">
                              DEV{String(pl.dev_num).padStart(3, '0')}
                            </span>
                          )}
                          <span className={`rounded border px-1.5 py-0.5 font-sans text-[9px] ${badge.cls}`}>
                            {badge.text}
                          </span>
                          {pl.native_equivalent_id && (
                            <button
                              type="button"
                              disabled={isBusy || !hasRom}
                              onClick={() => void handleVerifySpecificOem(pl.native_equivalent_id!)}
                              className="rounded border border-kiviAccent/40 bg-kiviAccent/10 px-1.5 py-0.5 font-sans text-[9px] text-kiviAccent hover:bg-kiviAccent/20 disabled:opacity-50"
                            >
                              Use Native: {pl.native_equivalent_id}
                            </button>
                          )}
                        </div>
                        <div className="flex gap-1.5">
                          <button
                            type="button"
                            disabled={isBusy || !runnable || !romLoaded}
                            onClick={() => void handleRunExternalPlugin(pl, 'verify')}
                            className="rounded border border-kiviBorder/70 bg-kiviSurface px-2 py-0.5 text-kiviInk disabled:opacity-40"
                          >
                            Verify
                          </button>
                          <button
                            type="button"
                            disabled={isBusy || !runnable || !romLoaded}
                            onClick={() => void handleRunExternalPlugin(pl, 'repair')}
                            className="rounded border border-kiviGreen/40 bg-kiviGreen/10 px-2 py-0.5 text-kiviGreen disabled:opacity-40"
                          >
                            Repair
                          </button>
                        </div>
                      </div>
                      <div className="text-kiviMuted">
                        {pl.description_hint ? `${pl.description_hint}: ` : ''}
                        {pl.compat_reason}
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>
        )}
      </div>

      {/* Bosch EDC17 TriCore CRC-32C Castagnoli Block Verifier & Repair */}
      <div className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span className="font-semibold text-kiviInk">Bosch EDC17 TriCore CRC-32C</span>
          <div className="flex gap-2">
            <button
              type="button"
              disabled={isBusy}
              onClick={() => void handleEdc17(false)}
              className="rounded border border-kiviBorder/70 bg-kiviElevated px-2.5 py-1 text-[11px] text-kiviInk"
            >
              Verify CRC-32C
            </button>
            <button
              type="button"
              disabled={isBusy}
              onClick={() => void handleEdc17(true)}
              className="rounded border border-kiviGreen/40 bg-kiviGreen/15 px-2.5 py-1 text-[11px] text-kiviGreen"
            >
              Repair CRC-32C
            </button>
          </div>
        </div>
        <div className="grid grid-cols-1 gap-2 sm:grid-cols-2 md:grid-cols-5 font-sans text-[10px]">
          <label className="space-y-0.5 text-kiviSecondary">
            <span className="text-[9px] uppercase">Label</span>
            <input
              type="text"
              aria-label="EDC17 block label"
              value={edc17Label}
              onChange={(e) => setEdc17Label(e.target.value)}
              className="w-full rounded border border-kiviBorder/70 bg-kiviBg px-2 py-1 text-kiviInk"
            />
          </label>
          <label className="space-y-0.5 text-kiviSecondary">
            <span className="text-[9px] uppercase">Start (hex)</span>
            <input
              type="text"
              aria-label="EDC17 start hex"
              placeholder="0x10000"
              value={edc17StartHex}
              onChange={(e) => setEdc17StartHex(e.target.value)}
              className="w-full rounded border border-kiviBorder/70 bg-kiviBg px-2 py-1 text-kiviInk"
            />
          </label>
          <label className="space-y-0.5 text-kiviSecondary">
            <span className="text-[9px] uppercase">End Incl (hex)</span>
            <input
              type="text"
              aria-label="EDC17 end hex"
              placeholder="0x1FFFB"
              value={edc17EndHex}
              onChange={(e) => setEdc17EndHex(e.target.value)}
              className="w-full rounded border border-kiviBorder/70 bg-kiviBg px-2 py-1 text-kiviInk"
            />
          </label>
          <label className="space-y-0.5 text-kiviSecondary">
            <span className="text-[9px] uppercase">Store Offset (hex)</span>
            <input
              type="text"
              aria-label="EDC17 store offset hex"
              placeholder="0x1FFFC"
              value={edc17StoreHex}
              onChange={(e) => setEdc17StoreHex(e.target.value)}
              className="w-full rounded border border-kiviBorder/70 bg-kiviBg px-2 py-1 text-kiviInk"
            />
          </label>
          <label className="flex items-end gap-1.5 pb-1 text-kiviSecondary">
            <input
              type="checkbox"
              checked={edc17LittleEndian}
              onChange={(e) => setEdc17LittleEndian(e.target.checked)}
            />
            <span>Little Endian</span>
          </label>
        </div>
        {edc17Report && (
          <div className="space-y-1 font-sans text-[10px]">
            {edc17Report.blocks.map((blk, idx) => (
              <div key={idx} className="flex flex-wrap items-center justify-between gap-2 border-t border-kiviBorder pt-1">
                <span className="min-w-0 truncate text-kiviSecondary">{blk.label}</span>
                <span className={`break-all ${blk.ok ? 'text-kiviGreen' : 'text-kiviRed'}`}>
                  stored {blk.stored !== null ? `0x${blk.stored.toString(16).toUpperCase()}` : '-'} /
                  computed {blk.computed !== null ? `0x${blk.computed.toString(16).toUpperCase()}` : '-'} ({blk.status})
                </span>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* XDF Checksum Engine */}
      <div className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span className="font-semibold text-kiviInk">XDF &lt;XDFCHECKSUM&gt; Engine</span>
          <div className="flex flex-wrap gap-2">
            {xdfChecksums.length > 0 && (
              <>
                <button
                  type="button"
                  disabled={isBusy}
                  onClick={() => void handleWorkspaceXdfChecksums(false)}
                  className="rounded border border-kiviAccent/40 bg-kiviAccent/10 px-2.5 py-1 text-[11px] text-kiviAccent"
                >
                  Verify Loaded XDF ({xdfChecksums.length})
                </button>
                <button
                  type="button"
                  disabled={isBusy}
                  onClick={() => void handleWorkspaceXdfChecksums(true)}
                  className="rounded border border-kiviGreen/40 bg-kiviGreen/15 px-2.5 py-1 text-[11px] text-kiviGreen"
                >
                  Repair Loaded XDF
                </button>
              </>
            )}
            <button
              type="button"
              disabled={isBusy}
              onClick={() => void handleXdfChecksums(false)}
              className="rounded border border-kiviBorder/70 bg-kiviElevated px-2.5 py-1 text-[11px] text-kiviInk"
            >
              Verify XDF Checksums
            </button>
            <button
              type="button"
              disabled={isBusy}
              onClick={() => void handleXdfChecksums(true)}
              className="rounded border border-kiviGreen/40 bg-kiviGreen/10 px-2.5 py-1 text-[11px] text-kiviGreen"
            >
              Repair XDF Checksums
            </button>
          </div>
        </div>
        <textarea
          rows={3}
          placeholder="Paste XDF XML containing <XDFCHECKSUM> definitions..."
          value={xdfXml}
          onChange={(e) => setXdfXml(e.target.value)}
          className="w-full rounded border border-kiviBorder bg-kiviBg p-2 font-sans text-[10px] text-kiviInk"
        />
        {xdfResults.length > 0 && (
          <div className="space-y-1 font-sans text-[10px]">
            {xdfResults.map((r) => (
              <div key={r.id} className="flex flex-wrap items-center justify-between gap-2 border-t border-kiviBorder pt-1">
                <span className="min-w-0 truncate text-kiviSecondary">
                  {r.name} @0x{r.store_address.toString(16).toUpperCase()}
                </span>
                <span className={`break-all ${r.ok ? 'text-kiviGreen' : 'text-kiviRed'}`}>
                  stored 0x{formatXdfChecksumHex(r, 'stored')} / computed 0x
                  {formatXdfChecksumHex(r, 'computed')} ({r.ok ? 'OK' : 'STALE'})
                </span>
              </div>
            ))}
          </div>
        )}
      </div>

      {/* Custom JSON Checksum Plugin Engine */}
      <div className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <span className="font-semibold text-kiviInk">Custom JSON Checksum Plugin</span>
          <div className="flex flex-wrap gap-2">
            <button
              type="button"
              disabled={isBusy}
              onClick={() => void handleLoadSampleCustomPlugin()}
              className="rounded border border-kiviBorder/70 bg-kiviElevated px-2.5 py-1 text-[11px] text-kiviSecondary hover:text-kiviInk"
            >
              Load Example
            </button>
            <button
              type="button"
              disabled={isBusy}
              onClick={() => void handleCustomPlugin(false)}
              className="rounded border border-kiviBorder/70 bg-kiviElevated px-2.5 py-1 text-[11px] text-kiviInk"
            >
              Verify Plugin
            </button>
            <button
              type="button"
              disabled={isBusy}
              onClick={() => void handleCustomPlugin(true)}
              className="rounded border border-kiviGreen/40 bg-kiviGreen/10 px-2.5 py-1 text-[11px] text-kiviGreen"
            >
              Repair Plugin
            </button>
          </div>
        </div>
        <textarea
          rows={3}
          placeholder="Paste declarative custom checksum plugin JSON (Sum, TwosComplement, CRC16, CRC32)..."
          value={customPluginJson}
          onChange={(e) => setCustomPluginJson(e.target.value)}
          className="w-full rounded border border-kiviBorder bg-kiviBg p-2 font-sans text-[10px] text-kiviInk"
        />
        {customPluginReport && (
          <div className="space-y-1 font-sans text-[10px] tabular-nums">
            {customPluginReport.blocks.map((blk, idx) => (
              <div key={idx} className="flex flex-wrap items-center justify-between gap-2 border-t border-kiviBorder pt-1">
                <span className="min-w-0 truncate text-kiviSecondary">
                  {blk.name} @0x{blk.store_offset.toString(16).toUpperCase()}
                </span>
                <span className={`break-all ${blk.valid ? 'text-kiviGreen' : 'text-kiviRed'}`}>
                  stored {blk.stored_hex} / computed {blk.computed_hex} (
                  {blk.valid ? 'OK' : 'STALE'})
                </span>
              </div>
            ))}
          </div>
        )}
      </div>

      {sweepProgress && (
        <div className="space-y-1 rounded border border-kiviAccent/30 bg-kiviSurface p-2 font-sans text-[10px] text-kiviSecondary tabular-nums">
          <div className="flex justify-between">
            <span>{sweepProgress.message}</span>
            <span>{sweepProgress.percent}%</span>
          </div>
          <div className="h-1 w-full overflow-hidden rounded bg-kiviBorder">
            <div
              className="h-full bg-kiviAccent"
              style={{ width: `${Math.min(100, Math.max(0, sweepProgress.percent))}%` }}
            />
          </div>
        </div>
      )}

      {oemEngines.length > 0 && (
        <div className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span className="font-semibold text-kiviInk">
              Built-in OEM &amp; Moto Checksum Catalog ({filteredOemEngines.length} / {oemEngines.length})
            </span>
            <div className="flex flex-wrap items-center gap-1.5">
              {(['all', 'full', 'partial', 'experimental'] as const).map((tier) => (
                <button
                  key={tier}
                  type="button"
                  onClick={() => setCoverageFilter(tier)}
                  className={`rounded border px-2 py-0.5 text-[10px] uppercase ${
                    coverageFilter === tier
                      ? 'border-kiviAccent bg-kiviAccent/20 font-semibold text-kiviAccent'
                      : 'border-kiviBorder bg-kiviBg text-kiviMuted hover:text-kiviInk'
                  }`}
                >
                  {tier}
                </button>
              ))}
              <input
                type="text"
                aria-label="Filter checksum catalog"
                placeholder="Filter brand, ECU, or ID..."
                value={catalogSearch}
                onChange={(e) => setCatalogSearch(e.target.value)}
                className="w-44 rounded border border-kiviBorder/70 bg-kiviBg px-2 py-0.5 text-[11px] text-kiviInk placeholder:text-kiviMuted"
              />
            </div>
          </div>
          <div className="grid grid-cols-1 gap-2 md:grid-cols-2">
            {filteredOemEngines.map((eng) => {
              const cov = eng.coverage ?? 'full';
              return (
                <div key={eng.id} className="flex flex-col justify-between rounded border border-kiviBorder bg-kiviBg p-2.5">
                  <div>
                    <div className="flex flex-wrap items-center justify-between gap-1">
                      <span className="font-semibold text-kiviInk">{eng.name}</span>
                      <span
                        className={`rounded border px-1 py-0.5 font-sans text-[9px] uppercase ${
                          cov === 'full'
                            ? 'border-kiviGreen/40 bg-kiviGreen/10 text-kiviGreen'
                            : cov === 'partial'
                              ? 'border-kiviWarn/40 bg-kiviWarn/10 text-kiviWarn'
                              : 'border-kiviBorder text-kiviMuted'
                        }`}
                      >
                        {cov}
                      </span>
                    </div>
                    <div className="mt-0.5 font-sans text-[10px] text-kiviMuted">
                      {eng.id} · {eng.family}
                    </div>
                    <p className="mt-1 text-[11px] text-kiviSecondary">{eng.description}</p>
                  </div>
                  <div className="mt-2 flex items-center justify-end gap-1.5">
                    <button
                      type="button"
                      disabled={isBusy || !hasRom}
                      onClick={() => void handleVerifySpecificOem(eng.id)}
                      className="rounded border border-kiviBorder/70 bg-kiviSurface px-2 py-0.5 text-[10px] text-kiviInk hover:border-kiviAccent disabled:opacity-40"
                    >
                      Verify
                    </button>
                    {eng.supports_repair && (
                      <button
                        type="button"
                        disabled={isBusy || !hasRom}
                        onClick={() => void handleRepairOem(eng.id)}
                        className="rounded border border-kiviGreen/40 bg-kiviGreen/10 px-2 py-0.5 text-[10px] text-kiviGreen hover:bg-kiviGreen/20 disabled:opacity-40"
                      >
                        Repair
                      </button>
                    )}
                  </div>
                </div>
              );
            })}
          </div>
        </div>
      )}
    </div>
  );
};
