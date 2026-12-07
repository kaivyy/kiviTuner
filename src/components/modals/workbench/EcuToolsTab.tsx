import React, { useEffect, useState } from 'react';
import {
  ChevronDown,
  ChevronUp,
  Cpu,
  KeyRound,
  ShieldAlert,
  Search,
  ShieldCheck,
  Usb,
} from 'lucide-react';
import {
  bridgeCheckMotoWriteBoundaries,
  bridgeCheckEcuCoherence,
  bridgeDiscoverWorkspaceTwinMaps,
  bridgeComputeOemSeedKey,
  bridgeDecodeVin,
  bridgeFingerprintEcuRom,
  bridgeListMotoEcuProfiles,
  bridgeListSeedKeyAlgorithms,
  bridgeMatchStockRomRegistry,
  bridgeOstrichProbe,
  bridgeOstrichUploadActiveRom,
  bridgeOstrichVerifyActiveRom,
  bridgeScanDensoShDescriptors,
  bridgeScanDtcTables,
  bridgeVerifyOemChecksum,
  getSeedKeyUiContract,
  parseSeedKeyAlgoIndex,
} from '../../../lib/bridge/ecuToolsBridge';
import type {
  CoherenceReport,
  DensoDescriptorMapHit,
  DtcTableCandidate,
  EcuFingerprint,
  MotoEcuProfile,
  OemChecksumReport,
  OstrichTransferSummary,
  OstrichVerifyReport,
  OstrichVersion,
  SeedKeyEngineInfo,
  SeedKeyResult,
  StockRomMatchReport,
  TwinMapGroup,
  VinDecodeInfo,
} from '../../../lib/bridge/ecuToolsBridge';
import { useMapStore } from '../../../stores/useMapStore';
import {
  EvidenceProvenanceDrawer,
  McuAssessmentPanel,
} from '../../common/EvidenceProvenanceDrawer';
import { formatEcuIdentityDisplay } from '../../common/provenanceDisplayModel';
import { EcuCapabilitiesPanel } from './EcuCapabilitiesPanel';
import { HexAndBslSection } from './HexAndBslSection';

export interface EcuToolsTabProps {
  rom: Uint8Array | null;
  onInfo: (msg: string) => void;
}

export const EcuToolsTab: React.FC<EcuToolsTabProps> = ({ rom, onInfo }) => {
  const romLoaded = useMapStore((s) => s.romLoaded);
  const activeDocId = useMapStore((s) => s.activeDocId);
  const romRevision = useMapStore((s) => s.romRevision);
  const executionMode = useMapStore((s) => s.executionMode);
  const hasRom = romLoaded || Boolean(rom && rom.length > 0);
  const actionSeqRef = React.useRef(0);
  const epochRef = React.useRef({ activeDocId, romRevision });
  epochRef.current = { activeDocId, romRevision };
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [showMcuProvenance, setShowMcuProvenance] = useState(false);

  useEffect(() => {
    actionSeqRef.current += 1;
    setBusy(false);
    setError(null);
    setFingerprint(null);
    setCoherence(null);
    setDensoHits([]);
    setDtcTables([]);
    setStockReport(null);
    setTwinGroups([]);
    setSeedKeyResult(null);
    setBoundaryStatus(null);
    setTricoreReport(null);
    setOstrichTx(null);
    setOstrichVerify(null);
    setShowMcuProvenance(false);
  }, [activeDocId]);

  const [fingerprint, setFingerprint] = useState<EcuFingerprint | null>(null);
  const [tricoreReport, setTricoreReport] = useState<OemChecksumReport | null>(null);
  const [coherence, setCoherence] = useState<CoherenceReport | null>(null);
  const [densoHits, setDensoHits] = useState<DensoDescriptorMapHit[]>([]);
  const [dtcTables, setDtcTables] = useState<DtcTableCandidate[]>([]);

  const [seedAlgos, setSeedAlgos] = useState<SeedKeyEngineInfo[]>([]);
  const [selectedAlgo, setSelectedAlgo] = useState('gm_vpw');
  const [seedHex, setSeedHex] = useState('1234');
  const [algoIndex, setAlgoIndex] = useState('1');
  const [extraHex, setExtraHex] = useState('');
  const [seedKeyResult, setSeedKeyResult] = useState<SeedKeyResult | null>(null);

  const [motoProfiles, setMotoProfiles] = useState<MotoEcuProfile[]>([]);
  const [motoQuery, setMotoQuery] = useState('');
  const [selectedProfileId, setSelectedProfileId] = useState('');
  const [writeStartHex, setWriteStartHex] = useState('0x1800');
  const [writeLenHex, setWriteLenHex] = useState('0x1000');
  const [boundaryStatus, setBoundaryStatus] = useState<string | null>(null);

  const [stockPackJson, setStockPackJson] = useState('');
  const [stockReport, setStockReport] = useState<StockRomMatchReport | null>(null);

  const [ostrichPort, setOstrichPort] = useState('/dev/ttyUSB0');
  const [ostrichBank, setOstrichBank] = useState(0);
  const [ostrichBaseHex, setOstrichBaseHex] = useState('0x0000');
  const [ostrichVersion, setOstrichVersion] = useState<OstrichVersion | null>(null);
  const [ostrichTx, setOstrichTx] = useState<OstrichTransferSummary | null>(null);
  const [ostrichVerify, setOstrichVerify] = useState<OstrichVerifyReport | null>(null);
  const [vinInput, setVinInput] = useState('');
  const [vinDecoded, setVinDecoded] = useState<VinDecodeInfo | null>(null);
  const [twinGroups, setTwinGroups] = useState<TwinMapGroup[]>([]);

  useEffect(() => {
    void (async () => {
      try {
        const [algos, profiles] = await Promise.all([
          bridgeListSeedKeyAlgorithms(),
          bridgeListMotoEcuProfiles(),
        ]);
        if (algos && algos.length > 0) {
          setSeedAlgos(algos);
          setSelectedAlgo(algos[0].id);
        }
        if (profiles && profiles.length > 0) {
          setMotoProfiles(profiles);
          setSelectedProfileId(profiles[0].id);
        }
      } catch (err) {
        setError(String(err));
      }
    })();
  }, []);

  const runAction = async (fn: () => Promise<void>) => {
    const seq = ++actionSeqRef.current;
    const expectedDoc = epochRef.current.activeDocId;
    setBusy(true);
    setError(null);
    try {
      await fn();
    } catch (err) {
      if (seq !== actionSeqRef.current || epochRef.current.activeDocId !== expectedDoc) return;
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      if (seq === actionSeqRef.current) setBusy(false);
    }
  };

  const handleFingerprint = () =>
    runAction(async () => {
      if (!hasRom) {
        setError('Load a ROM binary first.');
        return;
      }
      const seq = actionSeqRef.current;
      const expectedDoc = epochRef.current.activeDocId;
      const fp = await bridgeFingerprintEcuRom(rom);
      if (seq !== actionSeqRef.current || epochRef.current.activeDocId !== expectedDoc) return;
      if (!fp) {
        setError('Requires the kiviTuner desktop application.');
        return;
      }
      setFingerprint(fp);
      const [coh, twins, tricore] = await Promise.all([
        bridgeCheckEcuCoherence(rom),
        bridgeDiscoverWorkspaceTwinMaps(0.92, 0.15),
        bridgeVerifyOemChecksum('bosch_tricore_med17_auto', rom).catch((err) => {
          const msg = err instanceof Error ? err.message : String(err);
          if (!/does not match layout signature/i.test(msg)) {
            console.warn('TriCore MED17 auto-check unavailable:', msg);
          }
          return null;
        }),
      ]);
      if (seq !== actionSeqRef.current || epochRef.current.activeDocId !== expectedDoc) return;
      if (coh) setCoherence(coh);
      if (twins) setTwinGroups(twins);
      setTricoreReport(tricore);
      const idDisplay = formatEcuIdentityDisplay(fp, coh);
      onInfo(
        `${idDisplay.badgeLabel}: ${idDisplay.reconciledLabel} (${Math.round(fp.confidence * 100)}%)${
          coh ? ` · coherence: ${coh.status}` : ''
        }${twins && twins.length > 0 ? ` · ${twins.length} twin groups` : ''}.`
      );
    });

  const handleScanDensoAndDtc = () =>
    runAction(async () => {
      if (!hasRom) {
        setError('Load a ROM binary first.');
        return;
      }
      const seq = actionSeqRef.current;
      const expectedDoc = epochRef.current.activeDocId;
      const [sh, dtcs] = await Promise.all([
        bridgeScanDensoShDescriptors(rom),
        bridgeScanDtcTables(6, rom),
      ]);
      if (seq !== actionSeqRef.current || epochRef.current.activeDocId !== expectedDoc) return;
      if (!sh || !dtcs) {
        setError('Requires the kiviTuner desktop application.');
        return;
      }
      setDensoHits(sh);
      setDtcTables(dtcs);
      onInfo(`Found ${sh.length} Denso SH descriptor maps and ${dtcs.length} DTC table candidates.`);
    });

  const handleDecodeVin = () =>
    runAction(async () => {
      const cleaned = vinInput.trim().toUpperCase();
      if (!cleaned) {
        setError('Enter a 17-character ISO 3779 VIN to decode.');
        return;
      }
      const decoded = await bridgeDecodeVin(cleaned);
      if (!decoded) {
        setError('Requires the kiviTuner desktop application.');
        return;
      }
      setVinDecoded(decoded);
      onInfo(
        `VIN ${decoded.wmi}: ${decoded.manufacturer}${decoded.model_year ? ` (${decoded.model_year})` : ''}`
      );
    });

  const handleSelectSeedAlgo = (nextAlgo: string) => {
    setSelectedAlgo(nextAlgo);
    setSeedKeyResult(null);
    setError(null);
    const nextContract = getSeedKeyUiContract(nextAlgo);
    setAlgoIndex(nextContract.defaultAlgoIndex);
    const prevSamples = new Set(['1234', '5678', '11223344', '12345678', '']);
    if (prevSamples.has(seedHex.trim())) {
      setSeedHex(nextContract.defaultSeedHex);
    }
  };

  const handleSolveSeedKey = () =>
    runAction(async () => {
      const selectedInfo = seedAlgos.find((a) => a.id === selectedAlgo);
      if (selectedInfo?.requires_rom && !hasRom) {
        setError('This algorithm requires a loaded workspace ROM. Load a Honda Shindengen ROM binary first.');
        return;
      }
      const contract = getSeedKeyUiContract(selectedAlgo);
      if (contract.extraRequired && !extraHex.trim()) {
        setError(`${selectedAlgo} requires extra hex input (${contract.extraPlaceholder}).`);
        return;
      }
      const idx = parseSeedKeyAlgoIndex(algoIndex);
      const seq = actionSeqRef.current;
      const expectedDoc = epochRef.current.activeDocId;
      const expectedRev = epochRef.current.romRevision;
      const res = await bridgeComputeOemSeedKey(selectedAlgo, seedHex, idx, extraHex, {
        expectedDocId: expectedDoc,
        expectedRomRevision: expectedRev,
      });
      if (
        seq !== actionSeqRef.current ||
        epochRef.current.activeDocId !== expectedDoc ||
        epochRef.current.romRevision !== expectedRev
      ) {
        return;
      }
      if (!res) {
        setError('Requires the kiviTuner desktop application.');
        return;
      }
      setSeedKeyResult(res);
      onInfo(`Computed ${res.algorithm_id} key: 0x${res.key_hex}`);
    });

  const handleCheckBoundary = () =>
    runAction(async () => {
      const start = Number.parseInt(writeStartHex.replace(/^0x/i, ''), 16);
      const len = Number.parseInt(writeLenHex.replace(/^0x/i, ''), 16);
      if (Number.isNaN(start) || Number.isNaN(len)) {
        setError('Enter valid hexadecimal start address and length.');
        return;
      }
      const err = await bridgeCheckMotoWriteBoundaries(selectedProfileId, start, len);
      setBoundaryStatus(err ? `BLOCKED: ${err}` : 'SAFE: write range is within writable calibration bounds.');
    });

  const handleCheckStockRegistry = () =>
    runAction(async () => {
      if (!hasRom) {
        setError('Load a ROM binary first.');
        return;
      }
      const seq = actionSeqRef.current;
      const expectedDoc = epochRef.current.activeDocId;
      const report = await bridgeMatchStockRomRegistry(
        stockPackJson.trim() ? stockPackJson : null,
        rom
      );
      if (seq !== actionSeqRef.current || epochRef.current.activeDocId !== expectedDoc) return;
      if (!report) {
        setError('Requires the kiviTuner desktop application.');
        return;
      }
      setStockReport(report);
      onInfo(`Stock check: ${report.integrity_status} (${report.sha256.slice(0, 12)}...).`);
    });

  const handleOstrichProbe = () =>
    runAction(async () => {
      if (!ostrichPort.trim()) {
        setError('Enter the Ostrich 2.0 serial port (e.g. /dev/ttyUSB0 or COM3).');
        return;
      }
      const ver = await bridgeOstrichProbe(ostrichPort.trim());
      if (!ver) {
        setError('Requires the kiviTuner desktop application.');
        return;
      }
      setOstrichVersion(ver);
      onInfo(`Connected Ostrich 2.0 emulator: ${ver.display}`);
    });

  const parseOstrichBaseAddress = (): number | null => {
    const trimmed = ostrichBaseHex.trim();
    if (!trimmed) return 0;
    const match = /^(?:0x)?([0-9a-fA-F]{1,4})$/.exec(trimmed);
    if (!match) {
      setError('Invalid Ostrich SRAM base offset: enter 16-bit hex (e.g. 0x0000 to 0xFFFF).');
      return null;
    }
    return Number.parseInt(match[1], 16);
  };

  const handleOstrichUpload = () =>
    runAction(async () => {
      if (!romLoaded) {
        setError('Load a ROM into the desktop workspace first.');
        return;
      }
      if (!ostrichPort.trim()) {
        setError('Enter the Ostrich 2.0 serial port (e.g. /dev/ttyUSB0 or COM3).');
        return;
      }
      const base = parseOstrichBaseAddress();
      if (base === null) return;
      const res = await bridgeOstrichUploadActiveRom(ostrichPort.trim(), ostrichBank, base);
      if (!res) {
        setError('Requires the kiviTuner desktop application.');
        return;
      }
      setOstrichTx(res);
      setOstrichVerify(null);
      onInfo(`Uploaded ${res.bytes_written} bytes to Ostrich bank ${res.bank}.`);
    });

  const handleOstrichVerify = () =>
    runAction(async () => {
      if (!romLoaded) {
        setError('Load a ROM into the desktop workspace first.');
        return;
      }
      if (!ostrichPort.trim()) {
        setError('Enter the Ostrich 2.0 serial port (e.g. /dev/ttyUSB0 or COM3).');
        return;
      }
      const base = parseOstrichBaseAddress();
      if (base === null) return;
      const rep = await bridgeOstrichVerifyActiveRom(ostrichPort.trim(), ostrichBank, base);
      if (!rep) {
        setError('Requires the kiviTuner desktop application.');
        return;
      }
      setOstrichVerify(rep);
      onInfo(
        rep.verified
          ? `Ostrich bank ${rep.bank} verified OK (${rep.bytes_checked} bytes).`
          : `Ostrich verify mismatch at offset 0x${(rep.first_mismatch_offset ?? 0).toString(16).toUpperCase()}.`
      );
    });

  const filteredMoto = motoProfiles.filter((p) => {
    const q = motoQuery.trim().toLowerCase();
    if (!q) return true;
    return (
      p.make.toLowerCase().includes(q) ||
      p.model.toLowerCase().includes(q) ||
      p.part_number.toLowerCase().includes(q) ||
      p.mcu.toLowerCase().includes(q)
    );
  });

  useEffect(() => {
    if (filteredMoto.length > 0 && !filteredMoto.some((p) => p.id === selectedProfileId)) {
      setSelectedProfileId(filteredMoto[0].id);
    }
  }, [filteredMoto, selectedProfileId]);

  return (
    <div className="space-y-3">
      {error && (
        <div className="rounded border border-kiviRed/40 bg-kiviRed/10 px-3 py-2 text-[11px] text-kiviRed">
          {error}
        </div>
      )}

      {/* ROM Fingerprint, Denso Descriptors & DTC Tables */}
      <section className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 font-semibold text-kiviInk">
            <Cpu className="h-3.5 w-3.5 text-kiviAccent" />
            <span>ECU Fingerprint, Denso SH Descriptors &amp; DTC Tables</span>
          </div>
          <div className="flex gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleFingerprint()}
              className="rounded bg-kiviAccent/20 px-2.5 py-1 text-kiviAccent hover:bg-kiviAccent/30 disabled:opacity-50"
            >
              Identify ROM
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleScanDensoAndDtc()}
              className="flex items-center gap-1 rounded border border-kiviAccent/40 bg-kiviAccent/10 px-2.5 py-1 text-kiviAccent disabled:opacity-50"
            >
              <Search className="h-3 w-3" />
              Scan Denso SH &amp; DTCs
            </button>
          </div>
        </div>

        {fingerprint &&
          (() => {
            const idDisplay = formatEcuIdentityDisplay(fingerprint, coherence);
            return (
              <div className="min-w-0 break-words rounded border border-kiviBorder bg-kiviBg p-2 font-sans text-[10px] text-kiviSecondary space-y-1">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="min-w-0 flex-1 break-words">
                    Reconciled ECU:{' '}
                    <span
                      data-testid="ecu-reconciled-identity-label"
                      className={`break-words ${
                        idDisplay.state === 'contradicted'
                          ? 'font-semibold text-kiviRed'
                          : idDisplay.state === 'unknown'
                            ? 'text-kiviMuted'
                            : 'font-medium text-kiviInk'
                      }`}
                    >
                      {idDisplay.reconciledLabel}
                    </span>{' '}
                    {idDisplay.state !== 'contradicted' &&
                    idDisplay.state !== 'unknown' &&
                    fingerprint.variant
                      ? `(${fingerprint.variant})`
                      : ''}{' '}
                    | confidence {Math.round(fingerprint.confidence * 100)}%
                  </div>
                  <span
                    data-testid="ecu-identity-status-badge"
                    className={`shrink-0 rounded border px-1.5 py-0.5 text-[9.5px] font-semibold ${idDisplay.toneClasses}`}
                  >
                    {idDisplay.badgeLabel}
                  </span>
                </div>
                {idDisplay.rawCandidateLabel && idDisplay.state !== 'confirmed' && (
                  <div data-testid="ecu-raw-candidate-line" className="min-w-0 break-words text-[9.5px] text-kiviMuted">
                    Raw candidate (
                    {idDisplay.state === 'contradicted' ? 'contradicted / withheld' : 'unconfirmed'}
                    ): {idDisplay.rawCandidateLabel}
                  </div>
                )}
                {idDisplay.conflictReasons.length > 0 && (
                  <div
                    data-testid="ecu-identity-conflict-banner"
                    className="min-w-0 break-words rounded border border-kiviRed/40 bg-kiviRed/10 px-2 py-1 text-[10px] text-kiviRed"
                  >
                    {idDisplay.conflictReasons.join('; ')}
                  </div>
                )}
                {fingerprint.hw_numbers.length > 0 && <div>HW: {fingerprint.hw_numbers.join(', ')}</div>}
                {fingerprint.sw_numbers.length > 0 && <div>SW: {fingerprint.sw_numbers.join(', ')}</div>}
                {fingerprint.cal_ids.length > 0 && <div>CAL: {fingerprint.cal_ids.join(', ')}</div>}
                {coherence && (
                  <div className="space-y-1.5">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div>
                        Coherence: <span className="text-kiviInk uppercase">{coherence.status}</span> | CPU:{' '}
                        {coherence.detected_arch}
                        {coherence.expected_arch ? ` (expected ${coherence.expected_arch})` : ''}
                      </div>
                      {coherence.mcu_assessment && (
                        <button
                          type="button"
                          data-testid="btn-toggle-ecu-mcu-provenance"
                          aria-expanded={showMcuProvenance}
                          onClick={() => setShowMcuProvenance((prev) => !prev)}
                          className="inline-flex cursor-pointer items-center gap-1 rounded border border-kiviBorder bg-kiviSurface px-2 py-0.5 text-[10px] font-medium text-kiviInk hover:bg-kiviElevated focus-visible:outline-2 focus-visible:outline-kiviAccent"
                        >
                          <span>{showMcuProvenance ? 'Hide MCU Provenance' : 'Inspect MCU Provenance'}</span>
                          {showMcuProvenance ? (
                            <ChevronUp className="h-3 w-3" aria-hidden="true" />
                          ) : (
                            <ChevronDown className="h-3 w-3" aria-hidden="true" />
                          )}
                        </button>
                      )}
                    </div>
                    {coherence.mcu_assessment && !showMcuProvenance && (
                      <McuAssessmentPanel assessment={coherence.mcu_assessment} />
                    )}
                    {coherence.mcu_assessment && showMcuProvenance && (
                      <EvidenceProvenanceDrawer
                        title="MCU & Coherence Evidence Provenance"
                        subtitle={`${idDisplay.reconciledLabel}${
                          idDisplay.state !== 'contradicted' &&
                          idDisplay.state !== 'unknown' &&
                          fingerprint.variant
                            ? ` (${fingerprint.variant})`
                            : ''
                        }`}
                        mcuAssessment={coherence.mcu_assessment}
                        executionMode={executionMode}
                      />
                    )}
                  </div>
                )}
                {twinGroups.length > 0 && (
                  <div>
                    Twin map groups ({twinGroups.length}):{' '}
                    {twinGroups
                      .slice(0, 4)
                      .map(
                        (g) =>
                          `#${g.group_id} ${g.rows}x${g.cols}@0x${g.anchor_address.toString(16).toUpperCase()} (${g.member_addresses.length}x)`
                      )
                      .join(', ')}
                  </div>
                )}
              </div>
            );
          })()}

        {tricoreReport && (
          <div
            role="status"
            className="rounded border border-kiviWarn/40 bg-kiviWarn/10 p-2 font-sans text-[10px] text-kiviWarn space-y-1"
          >
            <div className="flex items-center gap-1.5 font-semibold">
              <ShieldAlert className="h-3.5 w-3.5 shrink-0" />
              <span>
                {tricoreReport.variant} ({tricoreReport.blocks.length} CRC block(s))
              </span>
            </div>
            {tricoreReport.notes.map((note, idx) => (
              <div key={idx} className="text-kiviInk">
                {note}
              </div>
            ))}
          </div>
        )}

        <div className="flex flex-wrap items-center gap-2 pt-1">
          <input
            type="text"
            aria-label="ISO 3779 VIN"
            placeholder="17-char VIN (e.g. 1FA6P8CF2H5200001)"
            value={vinInput}
            maxLength={24}
            onChange={(e) => setVinInput(e.target.value)}
            className="min-w-[220px] flex-1 rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-sans text-kiviInk"
          />
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleDecodeVin()}
            className="rounded border border-kiviBorder/70 bg-kiviElevated px-2.5 py-1 text-kiviInk disabled:opacity-50"
          >
            Decode VIN
          </button>
        </div>
        {vinDecoded && (
          <div className="rounded border border-kiviBorder bg-kiviBg px-2 py-1.5 font-sans text-[10px] text-kiviSecondary">
            <span className="text-kiviInk">{vinDecoded.manufacturer}</span> · {vinDecoded.region}
            {vinDecoded.model_year ? ` · ${vinDecoded.model_year}` : ''} · WMI {vinDecoded.wmi} · Check digit:{' '}
            <span className={vinDecoded.check_digit_valid ? 'text-kiviGreen' : 'text-kiviWarn'}>
              {vinDecoded.check_digit_valid ? 'valid' : 'mismatch/non-NA'}
            </span>
          </div>
        )}

        {(densoHits.length > 0 || dtcTables.length > 0) && (
          <div className="grid grid-cols-1 gap-2 md:grid-cols-2 font-sans text-[10px]">
            <div className="rounded border border-kiviBorder bg-kiviBg p-2">
              <div className="font-semibold text-kiviInk mb-1">Denso SH Maps ({densoHits.length})</div>
              {densoHits.slice(0, 8).map((h, i) => (
                <div key={i} className="text-kiviMuted">
                  @0x{h.descriptor_offset.toString(16).toUpperCase()} -&gt; Z:0x{h.ptr_z.toString(16).toUpperCase()}{' '}
                  ({h.rows}x{h.cols}, {h.element_bytes * 8}b)
                </div>
              ))}
            </div>
            <div className="rounded border border-kiviBorder bg-kiviBg p-2">
              <div className="font-semibold text-kiviInk mb-1">DTC Tables ({dtcTables.length})</div>
              {dtcTables.slice(0, 6).map((t, i) => (
                <div key={i} className="text-kiviMuted">
                  @0x{t.code_table_offset.toString(16).toUpperCase()} ({t.entry_count} codes,{' '}
                  {t.big_endian ? 'BE' : 'LE'}):{' '}
                  {t.entries.slice(0, 4).map((e) => e.formatted_code).join(', ')}
                </div>
              ))}
            </div>
          </div>
        )}
      </section>

      {/* Unified OEM Seed/Key Calculator */}
      <section className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-3">
        <div className="flex items-center gap-1.5 font-semibold text-kiviInk">
          <KeyRound className="h-3.5 w-3.5 text-kiviAccent" />
          <span>OEM SecurityAccess Seed/Key Calculator ({seedAlgos.length} engines)</span>
        </div>
        <div className="grid grid-cols-1 gap-2 md:grid-cols-4">
          <select
            aria-label="Seed-Key algorithm"
            value={selectedAlgo}
            onChange={(e) => handleSelectSeedAlgo(e.target.value)}
            className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 text-kiviInk"
          >
            {seedAlgos.map((a) => (
              <option key={a.id} value={a.id}>
                {a.name}
                {a.verified_for_live_hardware === false
                  ? ' [Bench/Simulated Only - Blocked on Live ECU]'
                  : ''}
              </option>
            ))}
          </select>
          <input
            type="text"
            aria-label="Seed hex"
            placeholder={getSeedKeyUiContract(selectedAlgo).seedPlaceholder}
            value={seedHex}
            onChange={(e) => setSeedHex(e.target.value)}
            className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-sans text-kiviInk"
          />
          <input
            type="text"
            aria-label="Algorithm index"
            placeholder={getSeedKeyUiContract(selectedAlgo).algoIndexPlaceholder}
            value={algoIndex}
            onChange={(e) => setAlgoIndex(e.target.value)}
            className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-sans text-kiviInk"
          />
          <input
            type="text"
            aria-label="SA2 bytecode or extra hex"
            placeholder={getSeedKeyUiContract(selectedAlgo).extraPlaceholder}
            value={extraHex}
            onChange={(e) => setExtraHex(e.target.value)}
            className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-sans text-kiviInk"
          />
        </div>
        {(() => {
          const cur = seedAlgos.find((a) => a.id === selectedAlgo);
          if (!cur) return null;
          return (
            <div className="space-y-1">
              {cur.verified_for_live_hardware === false && (
                <p className="text-[10px] text-kiviWarn">
                  [Bench/Simulated Only - Blocked on Live ECU] {cur.notes}
                </p>
              )}
              {cur.requires_rom && (
                <p className={`text-[10px] ${hasRom ? 'text-kiviGreen' : 'text-kiviRed'}`}>
                  {hasRom
                    ? `Uses active workspace ROM from backend (${activeDocId ?? 'primary'}, rev ${romRevision}).`
                    : 'Requires an active workspace ROM binary loaded in the editor before computing key.'}
                </p>
              )}
            </div>
          );
        })()}
        <div className="flex flex-wrap items-center gap-3">
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleSolveSeedKey()}
            className="rounded bg-kiviAccent/20 px-3 py-1 text-kiviAccent hover:bg-kiviAccent/30 disabled:opacity-50"
          >
            Compute Key
          </button>
          {seedKeyResult && (
            <span className="font-sans text-kiviGreen">
              Key: 0x{seedKeyResult.key_hex} ({seedKeyResult.key_bytes.length} bytes)
            </span>
          )}
        </div>
      </section>

      {/* Motorcycle ECU Write-Boundary Safety Guard */}
      <section className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-3">
        <div className="flex items-center gap-1.5 font-semibold text-kiviInk">
          <ShieldAlert className="h-3.5 w-3.5 text-kiviWarn" />
          <span>Motorcycle ECU Flash Write-Boundary Guard ({motoProfiles.length} profiles)</span>
        </div>
        <div className="grid grid-cols-1 gap-2 md:grid-cols-4">
          <input
            type="text"
            placeholder="Filter make/model/MCU..."
            value={motoQuery}
            onChange={(e) => setMotoQuery(e.target.value)}
            className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 text-kiviInk"
          />
          <select
            aria-label="Motorcycle ECU profile"
            value={selectedProfileId}
            onChange={(e) => setSelectedProfileId(e.target.value)}
            className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 text-kiviInk"
          >
            {filteredMoto.map((p) => (
              <option key={p.id} value={p.id}>
                {p.make} {p.model} ({p.part_number})
              </option>
            ))}
          </select>
          <input
            type="text"
            aria-label="Write start hex"
            value={writeStartHex}
            onChange={(e) => setWriteStartHex(e.target.value)}
            className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-sans text-kiviInk"
          />
          <input
            type="text"
            aria-label="Write length hex"
            value={writeLenHex}
            onChange={(e) => setWriteLenHex(e.target.value)}
            className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-sans text-kiviInk"
          />
        </div>
        <div className="flex flex-wrap items-center gap-3">
          <button
            type="button"
            disabled={busy || !selectedProfileId}
            onClick={() => void handleCheckBoundary()}
            className="rounded border border-kiviWarn/40 bg-kiviWarn/10 px-3 py-1 text-kiviWarn disabled:opacity-50"
          >
            Check Write Range
          </button>
          {boundaryStatus && (
            <span
              className={`font-sans text-[11px] ${
                boundaryStatus.startsWith('SAFE') ? 'text-kiviGreen' : 'text-kiviRed'
              }`}
            >
              {boundaryStatus}
            </span>
          )}
        </div>
      </section>

      {/* Intel HEX / Motorola S-Record Inspect, Export & BSL Multi-BIN Stacker */}
      <HexAndBslSection
        rom={rom}
        hasRom={hasRom}
        busy={busy}
        onRunAction={runAction}
        onError={(msg) => setError(msg)}
        onInfo={onInfo}
      />

      {/* Stock ROM SHA-256 Hash & Signature Registry Verification */}
      <section className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 font-semibold text-kiviInk">
            <ShieldCheck className="h-3.5 w-3.5 text-kiviGreen" />
            <span>Stock ROM Hash &amp; Signature Registry Check</span>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <label className="cursor-pointer rounded border border-kiviBorder/70 bg-kiviElevated px-2 py-1 text-[11px] text-kiviSecondary hover:text-kiviInk">
              <span>Load Pack JSON</span>
              <input
                type="file"
                accept=".json"
                className="hidden"
                onChange={(e) => {
                  const file = e.target.files?.[0];
                  if (!file) return;
                  void file.text().then((txt) => setStockPackJson(txt));
                }}
              />
            </label>
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleCheckStockRegistry()}
              className="rounded border border-kiviGreen/40 bg-kiviGreen/15 px-2.5 py-1 text-[11px] font-medium text-kiviGreen hover:bg-kiviGreen/25 disabled:opacity-50"
            >
              Verify Stock Registry
            </button>
          </div>
        </div>
        {stockReport && (
          <div className="space-y-1 rounded border border-kiviBorder bg-kiviBg p-2 font-sans text-[10px] tabular-nums">
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span className="text-kiviSecondary">
                Status:{' '}
                <strong
                  className={
                    stockReport.integrity_status === 'ExactStockMatch'
                      ? 'text-kiviGreen'
                      : stockReport.integrity_status === 'FamilyMatchModifiedOrUnknown'
                      ? 'text-kiviWarn'
                      : 'text-kiviMuted'
                  }
                >
                  {stockReport.integrity_status}
                </strong>
              </span>
              <span className="text-kiviMuted">
                {stockReport.rom_size.toLocaleString()} bytes ({stockReport.pack_name})
              </span>
            </div>
            <div className="break-all text-kiviInk">SHA-256: {stockReport.sha256}</div>
            {stockReport.fingerprint &&
              (() => {
                const stockId = formatEcuIdentityDisplay(stockReport.fingerprint, null);
                return (
                  <div className={stockId.state === 'contradicted' ? 'text-kiviRed' : 'text-kiviSecondary'}>
                    ECU Identity: <strong>{stockId.badgeLabel}</strong> - {stockId.reconciledLabel}
                    {stockId.rawCandidateLabel && stockId.state === 'contradicted'
                      ? ` (raw '${stockId.rawCandidateLabel}' rejected)`
                      : ''}
                  </div>
                );
              })()}
            {stockReport.matched_entry && (
              <div className="text-kiviAccent">
                Entry: {stockReport.matched_entry.label} ({stockReport.matched_entry.sw_version})
              </div>
            )}
            {stockReport.anchored_maps.length > 0 && (
              <div className="pt-1 text-kiviGreen">
                Signature-Anchored Maps: {stockReport.anchored_maps.length} matched (
                {stockReport.anchored_maps
                  .slice(0, 4)
                  .map((m) => `${m.name}@0x${m.address.toString(16).toUpperCase()}`)
                  .join(', ')}
                )
              </div>
            )}
          </div>
        )}
      </section>

      {/* Ostrich 2.0 Real-Time EPROM Emulator */}
      <section className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-3">
        <div className="flex items-center gap-1.5 font-semibold text-kiviInk">
          <Usb className="h-3.5 w-3.5 text-kiviAccent" />
          <span>Ostrich 2.0 Real-Time EPROM Emulator</span>
        </div>
        <p className="text-[11px] leading-relaxed text-kiviMuted">
          External Moates Ostrich 2.0 SRAM socket emulator only (921600 baud 8N1; automatically verifies `'V'` emulator identity before bank write/verify). Does not program ECUs over OBD, K-Line, CAN, UDS, DoIP, or J2534.
        </p>
        <div className="grid grid-cols-1 gap-2 md:grid-cols-3">
          <input
            type="text"
            aria-label="Ostrich serial port"
            placeholder="/dev/ttyUSB0 or COM3"
            value={ostrichPort}
            onChange={(e) => setOstrichPort(e.target.value)}
            className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-sans text-kiviInk"
          />
          <select
            aria-label="Ostrich bank"
            value={ostrichBank}
            onChange={(e) => setOstrichBank(Number(e.target.value))}
            className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 text-kiviInk tabular-nums"
          >
            {[0, 1, 2, 3, 4, 5, 6, 7].map((b) => (
              <option key={b} value={b}>
                Bank {b} (64 KB)
              </option>
            ))}
          </select>
          <input
            type="text"
            aria-label="Ostrich base address hex"
            placeholder="0x0000"
            value={ostrichBaseHex}
            onChange={(e) => setOstrichBaseHex(e.target.value)}
            className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-sans text-kiviInk"
          />
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleOstrichProbe()}
            className="rounded border border-kiviBorder/70 bg-kiviElevated px-2.5 py-1 text-kiviInk disabled:opacity-50"
          >
            Probe Emulator
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleOstrichUpload()}
            className="rounded bg-kiviAccent/20 px-2.5 py-1 text-kiviAccent hover:bg-kiviAccent/30 disabled:opacity-50"
          >
            Upload Active ROM
          </button>
          <button
            type="button"
            disabled={busy}
            onClick={() => void handleOstrichVerify()}
            className="rounded border border-kiviGreen/40 bg-kiviGreen/10 px-2.5 py-1 text-kiviGreen disabled:opacity-50"
          >
            Verify Bank
          </button>
          {ostrichVersion && (
            <span className="font-sans text-[10px] text-kiviGreen tabular-nums">
              {ostrichVersion.display}
            </span>
          )}
          {ostrichTx && (
            <span className="font-sans text-[10px] text-kiviAccent tabular-nums">
              Uploaded {ostrichTx.bytes_written} B ({ostrichTx.chunks} chunks)
            </span>
          )}
          {ostrichVerify && (
            <span
              className={`font-sans text-[10px] tabular-nums ${
                ostrichVerify.verified ? 'text-kiviGreen' : 'text-kiviRed'
              }`}
            >
              {ostrichVerify.verified
                ? `Verified ${ostrichVerify.bytes_checked} B OK`
                : `Mismatch @ 0x${(ostrichVerify.first_mismatch_offset ?? 0)
                    .toString(16)
                    .toUpperCase()}`}
            </span>
          )}
        </div>
      </section>

      <EcuCapabilitiesPanel />
    </div>
  );
};
