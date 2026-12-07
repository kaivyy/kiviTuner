import React, { useEffect, useState } from 'react';
import { ArrowLeftRight, Binary, FileCode2, Layers } from 'lucide-react';
import { useMapStore } from '../../../stores/useMapStore';
import {
  bridgeTranslateAddress,
  type AddressTranslationReport,
} from '../../../lib/bridge/diffScanBridge';
import {
  bridgeExportIntelHex,
  bridgeExportSrec,
  bridgeMergeOddEvenEprom,
  bridgeMergePartialRead,
  bridgeParseBslLayout,
  bridgeParseHexOrSrec,
  bridgeSplitOddEvenEprom,
  bridgeStackBinsWithBsl,
  bridgeSwap16BitWords,
  bridgeVerifyBinEofCrc32,
  type BinEofCrc32Report,
  type BslLayout,
  type HexDocumentSummary,
} from '../../../lib/bridge/ecuToolsBridge';
import { downloadBlob, downloadTextFile } from '../../../lib/exportHelpers';

interface HexAndBslSectionProps {
  rom: Uint8Array | null;
  hasRom: boolean;
  busy: boolean;
  onRunAction: (work: () => Promise<void>) => Promise<void>;
  onError: (msg: string) => void;
  onInfo: (msg: string) => void;
}

const DEFAULT_BSL_SAMPLE = `[BinStacker]
Name=Dual Bank Stack
BlockSize=0x10000
OutputSize=0x20000
FillByte=0xFF
EndJustify=false
Slots=2
`;

export const HexAndBslSection: React.FC<HexAndBslSectionProps> = ({
  rom,
  hasRom,
  busy,
  onRunAction,
  onError,
  onInfo,
}) => {
  const activeDocId = useMapStore((s) => s.activeDocId);
  const [exportBaseHex, setExportBaseHex] = useState('0x0');
  const [exportedPreview, setExportedPreview] = useState<string | null>(null);
  const [parsedHexSummary, setParsedHexSummary] = useState<HexDocumentSummary | null>(null);
  const [eofCrcReport, setEofCrcReport] = useState<BinEofCrc32Report | null>(null);

  useEffect(() => {
    setEofCrcReport(null);
    setExportedPreview(null);
    setTranslateResult(null);
  }, [activeDocId]);

  const [bslText, setBslText] = useState(DEFAULT_BSL_SAMPLE);
  const [bslLayout, setBslLayout] = useState<BslLayout | null>(null);
  const [binBanks, setBinBanks] = useState<Array<{ name: string; bytes: Uint8Array }>>([]);

  const [epromLo, setEpromLo] = useState<{ name: string; bytes: Uint8Array } | null>(null);
  const [epromHi, setEpromHi] = useState<{ name: string; bytes: Uint8Array } | null>(null);
  const [translateDir, setTranslateDir] = useState<'cpu_to_raw' | 'raw_to_cpu'>('cpu_to_raw');
  const [translateAddrHex, setTranslateAddrHex] = useState('0x80020000');
  const [translateResult, setTranslateResult] = useState<AddressTranslationReport | null>(null);

  const [partialBaseMode, setPartialBaseMode] = useState<'blank_ff' | 'active_rom'>('blank_ff');
  const [partialTargetSizeHex, setPartialTargetSizeHex] = useState('0x80000');
  const [partialPhysicalBaseHex, setPartialPhysicalBaseHex] = useState('0x80000000');
  const [partialReadAddrHex, setPartialReadAddrHex] = useState('0x80040000');
  const [partialFile, setPartialFile] = useState<{ name: string; bytes: Uint8Array } | null>(null);

  const handleSwapWords = () =>
    onRunAction(async () => {
      if (!hasRom) {
        onError('Load a ROM binary first.');
        return;
      }
      const swapped = await bridgeSwap16BitWords(rom);
      if (!swapped) {
        onError('16-bit word swap requires the kiviTuner desktop application.');
        return;
      }
      downloadBlob(
        new Blob([swapped.slice()], { type: 'application/octet-stream' }),
        'rom_word_swapped.bin'
      );
      onInfo(`Exported 16-bit word-swapped binary (${swapped.length.toLocaleString()} bytes).`);
    });

  const handleSplitEprom = () =>
    onRunAction(async () => {
      if (!hasRom) {
        onError('Load a ROM binary first.');
        return;
      }
      const split = await bridgeSplitOddEvenEprom(rom);
      if (!split) {
        onError('Odd/Even EPROM split requires the kiviTuner desktop application.');
        return;
      }
      downloadBlob(
        new Blob([split.evenLo.slice()], { type: 'application/octet-stream' }),
        'eprom_even.lo.bin'
      );
      downloadBlob(
        new Blob([split.oddHi.slice()], { type: 'application/octet-stream' }),
        'eprom_odd.hi.bin'
      );
      onInfo(
        `Split ROM into LO (${split.evenLo.length.toLocaleString()} B) & HI (${split.oddHi.length.toLocaleString()} B) banks.`
      );
    });

  const handleMergeEprom = () =>
    onRunAction(async () => {
      if (!epromLo || !epromHi) {
        onError('Select both Even (.LO) and Odd (.HI) EPROM bank files.');
        return;
      }
      const merged = await bridgeMergeOddEvenEprom(epromLo.bytes, epromHi.bytes);
      if (!merged) {
        onError('Odd/Even EPROM merge requires the kiviTuner desktop application.');
        return;
      }
      downloadBlob(
        new Blob([merged.slice()], { type: 'application/octet-stream' }),
        'eprom_merged_16bit.bin'
      );
      onInfo(`Merged ${epromLo.name} + ${epromHi.name} -> ${merged.length.toLocaleString()} bytes.`);
    });

  const handleTranslateAddress = () =>
    onRunAction(async () => {
      const clean = translateAddrHex.trim().replace(/^0x/i, '');
      if (!/^[0-9a-fA-F]{1,8}$/.test(clean)) {
        onError(`Invalid 32-bit hex address "${translateAddrHex}".`);
        return;
      }
      const addr = Number.parseInt(clean, 16) >>> 0;
      const rep = await bridgeTranslateAddress(translateDir, addr);
      if (!rep) {
        onError('Address translation requires the kiviTuner desktop application.');
        return;
      }
      setTranslateResult(rep);
      onInfo(
        `Translated 0x${addr.toString(16).toUpperCase()} (${translateDir}) -> 0x${rep.value.toString(16).toUpperCase()}`
      );
    });

  const parseFlexUint = (raw: string): number | null => {
    const clean = raw.trim();
    if (/^0x[0-9a-f]+$/i.test(clean)) return Number.parseInt(clean.slice(2), 16) >>> 0;
    if (/^[0-9]+$/.test(clean)) return Number.parseInt(clean, 10) >>> 0;
    return null;
  };

  const handleMergePartialRead = () =>
    onRunAction(async () => {
      if (!partialFile) {
        onError('Select a partial calibration read (.bin) file first.');
        return;
      }
      const targetSize = parseFlexUint(partialTargetSizeHex);
      const physBase = parseFlexUint(partialPhysicalBaseHex);
      const readAddr = parseFlexUint(partialReadAddrHex);
      if (targetSize === null || physBase === null || readAddr === null) {
        onError('Enter valid hex/decimal Target Size, Physical Base, and Partial Read Address values.');
        return;
      }
      if (partialBaseMode === 'active_rom' && !hasRom) {
        onError('Load an active ROM first or switch Base Fill to 0xFF Blank.');
        return;
      }
      const merged = await bridgeMergePartialRead({
        useActiveRomAsBase: partialBaseMode === 'active_rom',
        baseRom: rom,
        targetRomSize: targetSize,
        physicalBaseAddress: physBase,
        partialReadAddress: readAddr,
        partialData: partialFile.bytes,
      });
      downloadBlob(
        new Blob([merged.slice()], { type: 'application/octet-stream' }),
        'merged_partial_full.bin'
      );
      onInfo(
        `Merged ${partialFile.name} (${partialFile.bytes.length.toLocaleString()} B @ 0x${readAddr.toString(16).toUpperCase()}) into ${merged.length.toLocaleString()} B full image.`
      );
    });

  const handleExportFormat = (kind: 'ihex' | 'srec') =>
    onRunAction(async () => {
      if (!hasRom) {
        onError('Load a ROM binary first.');
        return;
      }
      const trimmedBase = exportBaseHex.trim().replace(/^0x/i, '') || '0';
      if (!/^[0-9a-fA-F]+$/.test(trimmedBase)) {
        onError(`Invalid hex base address "${exportBaseHex}".`);
        return;
      }
      const base = Number.parseInt(trimmedBase, 16);
      const text =
        kind === 'ihex'
          ? await bridgeExportIntelHex(base, rom)
          : await bridgeExportSrec(base, 'KIVITUNER', rom);
      if (!text) {
        onError('Requires the kiviTuner desktop application.');
        return;
      }
      setExportedPreview(text.split('\n').slice(0, 12).join('\n'));
      downloadTextFile(
        text,
        kind === 'ihex' ? 'kivituner_export.hex' : 'kivituner_export.s37'
      );
      onInfo(`Exported ${kind.toUpperCase()} (${text.length} chars).`);
    });

  const handleParseHexFile = (file: File) =>
    onRunAction(async () => {
      const content = await file.text();
      const summary = await bridgeParseHexOrSrec(content);
      if (!summary) {
        onError('Inspecting Intel HEX / SREC files requires the kiviTuner desktop application.');
        return;
      }
      setParsedHexSummary(summary);
      const totalBytes = summary.segments.reduce((acc, seg) => acc + seg.data.length, 0);
      onInfo(
        `Parsed ${file.name} (${summary.format}): ${summary.segments.length} segment(s), ${totalBytes.toLocaleString()} bytes.`
      );
    });

  const handleParseBsl = () =>
    onRunAction(async () => {
      const layout = await bridgeParseBslLayout(bslText);
      if (!layout) {
        onError('BSL layout parsing requires the kiviTuner desktop application.');
        return;
      }
      setBslLayout(layout);
      onInfo(
        `Parsed BSL "${layout.name}": ${layout.slots} slots x 0x${layout.block_size.toString(16).toUpperCase()} -> 0x${layout.output_size.toString(16).toUpperCase()}.`
      );
    });

  const handleStackBins = () =>
    onRunAction(async () => {
      if (binBanks.length === 0) {
        onError('Select at least one .bin bank image to stack.');
        return;
      }
      const stacked = await bridgeStackBinsWithBsl(
        bslText,
        binBanks.map((b) => b.bytes)
      );
      if (!stacked) {
        onError('BSL multi-BIN stacking requires the kiviTuner desktop application.');
        return;
      }
      const copy = new Uint8Array(stacked.byteLength);
      copy.set(stacked);
      downloadBlob(new Blob([copy], { type: 'application/octet-stream' }), 'stacked_rom.bin');
      onInfo(`Stacked ${binBanks.length} bank(s) into stacked_rom.bin (${stacked.length.toLocaleString()} bytes).`);
    });

  return (
    <>
      <section className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 font-semibold text-kiviInk">
            <FileCode2 className="h-3.5 w-3.5 text-kiviAccent" />
            <span>Intel HEX / Motorola SREC &amp; EOF CRC32</span>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <input
              type="text"
              aria-label="Export base address hex"
              value={exportBaseHex}
              onChange={(e) => setExportBaseHex(e.target.value)}
              className="w-28 rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-sans text-kiviInk"
            />
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleExportFormat('ihex')}
              className="rounded border border-kiviBorder/70 bg-kiviElevated px-2.5 py-1 text-kiviInk"
            >
              Export Intel HEX
            </button>
            <button
              type="button"
              disabled={busy}
              onClick={() => void handleExportFormat('srec')}
              className="rounded border border-kiviBorder/70 bg-kiviElevated px-2.5 py-1 text-kiviInk"
            >
              Export Motorola S37
            </button>
            <label className="cursor-pointer rounded border border-kiviBorder/70 bg-kiviElevated px-2.5 py-1 text-kiviInk">
              <span>Inspect .hex/.s19</span>
              <input
                type="file"
                data-testid="input-parse-hex-srec"
                accept=".hex,.ihex,.s19,.s28,.s37,.srec,.mot"
                className="hidden"
                onChange={(e) => {
                  const file = e.target.files?.[0];
                  e.target.value = '';
                  if (file) void handleParseHexFile(file);
                }}
              />
            </label>
            <button
              type="button"
              disabled={busy || !hasRom}
              onClick={() =>
                void onRunAction(async () => {
                  const rep = await bridgeVerifyBinEofCrc32(true, rom);
                  if (!rep) {
                    onError('Requires the kiviTuner desktop application.');
                    return;
                  }
                  setEofCrcReport(rep);
                  onInfo(
                    rep.valid
                      ? `BIN EOF CRC32 OK (0x${rep.computed_crc32.toString(16).toUpperCase()})`
                      : `BIN EOF CRC32 mismatch: stored 0x${rep.stored_crc32.toString(16).toUpperCase()} != 0x${rep.computed_crc32.toString(16).toUpperCase()}`
                  );
                })
              }
              className="rounded border border-kiviBorder/70 bg-kiviElevated px-2.5 py-1 text-kiviInk disabled:opacity-50"
            >
              Verify EOF CRC32
            </button>
          </div>
        </div>

        {eofCrcReport && (
          <div className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-sans text-[10px] text-kiviSecondary">
            EOF CRC32 ({eofCrcReport.little_endian ? 'LE' : 'BE'}, payload {eofCrcReport.payload_len} B):{' '}
            <span className={eofCrcReport.valid ? 'text-kiviGreen' : 'text-kiviWarn'}>
              {eofCrcReport.valid ? 'VALID' : 'MISMATCH'}
            </span>{' '}
            · stored 0x{eofCrcReport.stored_crc32.toString(16).toUpperCase().padStart(8, '0')} · calc 0x
            {eofCrcReport.computed_crc32.toString(16).toUpperCase().padStart(8, '0')}
          </div>
        )}

        {parsedHexSummary && (() => {
          const sortedSegs = [...parsedHexSummary.segments].sort((a, b) => a.address - b.address);
          const minAddr = sortedSegs[0]?.address ?? 0;
          let prevEnd = minAddr;
          let maxEnd = minAddr;
          let payloadBytes = 0;
          let gapBytes = 0;
          for (const seg of sortedSegs) {
            payloadBytes += seg.data.length;
            if (seg.address > prevEnd) gapBytes += seg.address - prevEnd;
            const end = seg.address + seg.data.length;
            if (end > prevEnd) prevEnd = end;
            if (end > maxEnd) maxEnd = end;
          }
          const spanBytes = Math.max(0, maxEnd - minAddr);
          return (
            <div
              data-testid="parsed-hex-summary"
              className="min-w-0 break-words space-y-1 rounded border border-kiviBorder bg-kiviBg p-2 font-sans text-[10px] text-kiviSecondary tabular-nums"
            >
              <div>
                Format: <strong className="text-kiviInk">{parsedHexSummary.format}</strong> · Segments:{' '}
                {parsedHexSummary.segments.length} · Entry:{' '}
                {parsedHexSummary.entry_point !== null
                  ? `0x${parsedHexSummary.entry_point.toString(16).toUpperCase()}`
                  : 'none'}
              </div>
              {gapBytes > 0 && (
                <div
                  data-testid="parsed-hex-sparse-disclosure"
                  className="rounded border border-kiviWarn/40 bg-kiviWarn/10 px-2 py-1 text-[10px] text-kiviWarn"
                >
                  Sparse multi-segment container: base 0x{minAddr.toString(16).toUpperCase()},{' '}
                  {payloadBytes.toLocaleString()} B payload across {spanBytes.toLocaleString()} B span (
                  {gapBytes.toLocaleString()} gap B filled with 0xFF on flat load).
                </div>
              )}
              <div className="flex flex-wrap gap-2 text-kiviMuted">
                {parsedHexSummary.segments.slice(0, 6).map((seg, i) => (
                  <span key={i}>
                    0x{seg.address.toString(16).toUpperCase()} ({seg.data.length} B)
                  </span>
                ))}
              </div>
            </div>
          );
        })()}

        {exportedPreview && (
          <pre className="max-h-36 overflow-auto rounded border border-kiviBorder bg-kiviBg p-2 font-sans text-[10px] text-kiviSecondary">
            {exportedPreview}
          </pre>
        )}
      </section>

      <section className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 font-semibold text-kiviInk">
            <Layers className="h-3.5 w-3.5 text-kiviAccent" />
            <span>BSL Multi-BIN Stacker (.bsl)</span>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <label className="cursor-pointer rounded border border-kiviBorder/70 bg-kiviElevated px-2 py-1 text-[10px] text-kiviSecondary hover:text-kiviInk">
              <span>Load .bsl</span>
              <input
                type="file"
                accept=".bsl,.ini,.txt"
                className="hidden"
                onChange={(e) => {
                  const file = e.target.files?.[0];
                  e.target.value = '';
                  if (file) void file.text().then(setBslText);
                }}
              />
            </label>
            <label className="cursor-pointer rounded border border-kiviBorder/70 bg-kiviElevated px-2 py-1 text-[10px] text-kiviSecondary hover:text-kiviInk">
              <span>Select Bank BINs ({binBanks.length})</span>
              <input
                type="file"
                data-testid="input-bsl-bank-bins"
                multiple
                accept=".bin,.rom"
                className="hidden"
                onChange={(e) => {
                  const files = Array.from(e.target.files ?? []);
                  e.target.value = '';
                  if (files.length === 0) return;
                  void Promise.all(
                    files.map(async (f) => ({
                      name: f.name,
                      bytes: new Uint8Array(await f.arrayBuffer()),
                    }))
                  ).then(setBinBanks);
                }}
              />
            </label>
            <button
              type="button"
              data-testid="btn-parse-bsl"
              disabled={busy}
              onClick={() => void handleParseBsl()}
              className="rounded border border-kiviBorder/70 bg-kiviElevated px-2.5 py-1 text-kiviInk disabled:opacity-50"
            >
              Parse Layout
            </button>
            <button
              type="button"
              data-testid="btn-stack-bsl-bins"
              disabled={busy || binBanks.length === 0}
              onClick={() => void handleStackBins()}
              className="rounded border border-kiviAccent/40 bg-kiviAccent/15 px-2.5 py-1 font-medium text-kiviAccent disabled:opacity-50"
            >
              Stack &amp; Export BIN
            </button>
          </div>
        </div>

        <textarea
          rows={4}
          aria-label="BSL BinStacker layout INI"
          data-testid="bsl-layout-textarea"
          value={bslText}
          onChange={(e) => setBslText(e.target.value)}
          className="w-full rounded border border-kiviBorder bg-kiviBg p-2 font-mono text-[10px] text-kiviInk"
        />

        {bslLayout && (
          <div className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-sans text-[10px] text-kiviSecondary tabular-nums">
            Layout: <strong className="text-kiviInk">{bslLayout.name}</strong> · Slots: {bslLayout.slots} · Block: 0x
            {bslLayout.block_size.toString(16).toUpperCase()} · Output: 0x
            {bslLayout.output_size.toString(16).toUpperCase()} · Fill: 0x
            {bslLayout.fill_byte.toString(16).toUpperCase().padStart(2, '0')} ·{' '}
            {bslLayout.end_justify ? 'End-Justified' : 'Start-Aligned'}
          </div>
        )}
      </section>

      <section className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 font-semibold text-kiviInk">
            <Binary className="h-3.5 w-3.5 text-kiviAccent" />
            <span>EPROM Odd/Even (.LO/.HI) &amp; 16-bit Word Swap</span>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              data-testid="btn-swap-16bit-words"
              disabled={busy || !hasRom}
              onClick={() => void handleSwapWords()}
              className="rounded border border-kiviBorder/70 bg-kiviElevated px-2.5 py-1 text-kiviInk disabled:opacity-50"
            >
              Swap 16-bit Words
            </button>
            <button
              type="button"
              data-testid="btn-split-odd-even-eprom"
              disabled={busy || !hasRom}
              onClick={() => void handleSplitEprom()}
              className="rounded border border-kiviBorder/70 bg-kiviElevated px-2.5 py-1 text-kiviInk disabled:opacity-50"
            >
              Split .LO / .HI
            </button>
            <label className="cursor-pointer rounded border border-kiviBorder/70 bg-kiviElevated px-2 py-1 text-[10px] text-kiviSecondary hover:text-kiviInk">
              <span>{epromLo ? `LO: ${epromLo.name}` : 'Load Even (.LO)'}</span>
              <input
                type="file"
                data-testid="input-eprom-lo"
                accept=".bin,.lo,.rom,.ori"
                className="hidden"
                onChange={(e) => {
                  const f = e.target.files?.[0];
                  e.target.value = '';
                  if (f) {
                    void f.arrayBuffer().then((ab) => setEpromLo({ name: f.name, bytes: new Uint8Array(ab) }));
                  }
                }}
              />
            </label>
            <label className="cursor-pointer rounded border border-kiviBorder/70 bg-kiviElevated px-2 py-1 text-[10px] text-kiviSecondary hover:text-kiviInk">
              <span>{epromHi ? `HI: ${epromHi.name}` : 'Load Odd (.HI)'}</span>
              <input
                type="file"
                data-testid="input-eprom-hi"
                accept=".bin,.hi,.rom,.ori"
                className="hidden"
                onChange={(e) => {
                  const f = e.target.files?.[0];
                  e.target.value = '';
                  if (f) {
                    void f.arrayBuffer().then((ab) => setEpromHi({ name: f.name, bytes: new Uint8Array(ab) }));
                  }
                }}
              />
            </label>
            <button
              type="button"
              data-testid="btn-merge-odd-even-eprom"
              disabled={busy || !epromLo || !epromHi}
              onClick={() => void handleMergeEprom()}
              className="rounded border border-kiviAccent/40 bg-kiviAccent/15 px-2.5 py-1 font-medium text-kiviAccent disabled:opacity-50"
            >
              Merge .LO + .HI
            </button>
          </div>
        </div>
      </section>

      <section className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-3">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 font-semibold text-kiviInk">
            <ArrowLeftRight className="h-3.5 w-3.5 text-kiviAccent" />
            <span>CPU ↔ Raw Address Translator</span>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <select
              aria-label="Address translation direction"
              data-testid="select-address-translate-dir"
              value={translateDir}
              onChange={(e) => setTranslateDir(e.target.value as 'cpu_to_raw' | 'raw_to_cpu')}
              className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 text-[10px] text-kiviInk"
            >
              <option value="cpu_to_raw">CPU → Raw Offset</option>
              <option value="raw_to_cpu">Raw → CPU Address</option>
            </select>
            <input
              type="text"
              aria-label="Address hex input"
              data-testid="input-address-translate-hex"
              value={translateAddrHex}
              onChange={(e) => setTranslateAddrHex(e.target.value)}
              className="w-28 rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-mono text-[10px] text-kiviInk"
              placeholder="0x80020000"
            />
            <button
              type="button"
              data-testid="btn-translate-address"
              disabled={busy}
              onClick={() => void handleTranslateAddress()}
              className="rounded border border-kiviAccent/40 bg-kiviAccent/15 px-2.5 py-1 font-medium text-kiviAccent disabled:opacity-50"
            >
              Translate
            </button>
          </div>
        </div>
        {translateResult && (
          <div
            data-testid="address-translation-result"
            className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-sans text-[10px] text-kiviSecondary tabular-nums"
          >
            Result: <strong className="font-mono text-kiviInk">0x{translateResult.value.toString(16).toUpperCase().padStart(8, '0')}</strong> · Rule:{' '}
            <span className="text-kiviInk">{translateResult.matched_rule ?? 'None (identity)'}</span>
            {translateResult.is_identity_fallback ? ' · identity fallback' : ''}
          </div>
        )}
      </section>

      <section
        data-testid="partial-read-merger-section"
        className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-3"
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-1.5 font-semibold text-kiviInk">
            <Layers className="h-3.5 w-3.5 text-kiviAccent" />
            <span>Partial Read Merger (Calibration → Full BIN)</span>
          </div>
          <label className="cursor-pointer rounded border border-kiviBorder bg-kiviBg px-2 py-1 text-[10px] text-kiviInk hover:border-kiviAccent">
            <span>{partialFile ? `Partial: ${partialFile.name}` : 'Load Partial Read (.bin)'}</span>
            <input
              type="file"
              data-testid="input-partial-read-bin"
              accept=".bin,.rom,.cal"
              className="hidden"
              onChange={(e) => {
                const f = e.target.files?.[0];
                e.target.value = '';
                if (f) {
                  void f.arrayBuffer().then((ab) => setPartialFile({ name: f.name, bytes: new Uint8Array(ab) }));
                }
              }}
            />
          </label>
        </div>
        <div className="grid grid-cols-1 gap-2 sm:grid-cols-4">
          <label className="space-y-0.5 text-[10px] text-kiviMuted">
            <span className="block">Base Source</span>
            <select
              aria-label="Partial merge base source"
              data-testid="select-partial-base-mode"
              value={partialBaseMode}
              onChange={(e) => setPartialBaseMode(e.target.value as 'blank_ff' | 'active_rom')}
              className="w-full rounded border border-kiviBorder bg-kiviBg px-2 py-1 text-[10px] text-kiviInk"
            >
              <option value="blank_ff">Blank (0xFF Fill)</option>
              <option value="active_rom">Active Workspace ROM</option>
            </select>
          </label>
          <label className="space-y-0.5 text-[10px] text-kiviMuted">
            <span className="block">Target Full Size</span>
            <input
              type="text"
              aria-label="Partial merge target full size"
              data-testid="input-partial-target-size"
              value={partialTargetSizeHex}
              onChange={(e) => setPartialTargetSizeHex(e.target.value)}
              className="w-full rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-mono text-[10px] text-kiviInk"
            />
          </label>
          <label className="space-y-0.5 text-[10px] text-kiviMuted">
            <span className="block">Physical Base Addr</span>
            <input
              type="text"
              aria-label="Partial merge physical base address"
              data-testid="input-partial-physical-base"
              value={partialPhysicalBaseHex}
              onChange={(e) => setPartialPhysicalBaseHex(e.target.value)}
              className="w-full rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-mono text-[10px] text-kiviInk"
            />
          </label>
          <label className="space-y-0.5 text-[10px] text-kiviMuted">
            <span className="block">Partial Read Addr</span>
            <input
              type="text"
              aria-label="Partial merge read start address"
              data-testid="input-partial-read-addr"
              value={partialReadAddrHex}
              onChange={(e) => setPartialReadAddrHex(e.target.value)}
              className="w-full rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-mono text-[10px] text-kiviInk"
            />
          </label>
        </div>
        <div className="flex justify-end">
          <button
            type="button"
            data-testid="btn-merge-partial-read"
            disabled={busy || !partialFile}
            onClick={() => void handleMergePartialRead()}
            className="cursor-pointer rounded border border-kiviAccent/40 bg-kiviAccent/15 px-2.5 py-1 text-[10px] font-medium text-kiviAccent hover:bg-kiviAccent/25 disabled:cursor-not-allowed disabled:opacity-50"
          >
            Merge Partial into Full BIN
          </button>
        </div>
      </section>
    </>
  );
};
