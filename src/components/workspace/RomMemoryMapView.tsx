import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Activity,
  Binary,
  ChevronLeft,
  ChevronRight,
  Cpu,
  HardDrive,
  Layers,
  RefreshCw,
  Search,
} from 'lucide-react';
import { bridgeInspectCodeXref, type CodeXrefReport } from '../../lib/bridge/ecuToolsBridge';
import {
  regionKindLabel,
  type RomMemoryMap,
  type RomRegionKind,
} from '../../lib/memoryMapLocal';
import type { MapDef } from '../../types/kivi';
import { formatCpuArchLabel, regionToneClass, RomMemoryMapBar } from './RomMemoryMapBar';

export interface RomMemoryMapViewProps {
  romData: Uint8Array | null;
  romLoaded: boolean;
  romSize: number;
  activeDocId?: string | null;
  memoryMap: RomMemoryMap | null;
  maps: MapDef[];
  onRefreshMemoryMap: () => void;
  onJumpToHex: (address: number) => void;
  onJumpToWaveform: (start: number, end: number) => void;
  onRunScanner: () => void;
  onSelectMap?: (mapId: string) => void;
}

type RegionFilter = 'all' | 'calibration' | 'code' | 'pointers_boot' | 'blank' | 'encrypted';

function matchesFilter(kind: RomRegionKind, filter: RegionFilter): boolean {
  if (filter === 'all') return true;
  if (filter === 'calibration') return kind === 'calibration';
  if (filter === 'code') return kind === 'code';
  if (filter === 'pointers_boot') {
    return (
      kind === 'boot_vectors' ||
      kind === 'descriptor_or_pointers' ||
      kind === 'trailer_checksum'
    );
  }
  if (filter === 'blank') return kind === 'blank_erased' || kind === 'blank_zero';
  if (filter === 'encrypted') return kind === 'encrypted_or_compressed';
  return true;
}

function formatKiB(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  return `${(bytes / 1024).toFixed(1)} KiB`;
}

export const RomMemoryMapView: React.FC<RomMemoryMapViewProps> = ({
  romData,
  romLoaded,
  romSize,
  activeDocId = null,
  memoryMap,
  maps,
  onRefreshMemoryMap,
  onJumpToHex,
  onJumpToWaveform,
  onRunScanner,
  onSelectMap,
}) => {
  const [filter, setFilter] = useState<RegionFilter>('all');
  const [pageSizeMode, setPageSizeMode] = useState<'default10' | 'custom'>('default10');
  const [customPageSizeText, setCustomPageSizeText] = useState<string>('15');
  const [page, setPage] = useState<number>(1);
  const [xrefReport, setXrefReport] = useState<CodeXrefReport | null>(null);
  const [xrefLoading, setXrefLoading] = useState(false);
  const [xrefError, setXrefError] = useState<string | null>(null);
  const [xrefQuery, setXrefQuery] = useState('');
  const xrefSeqRef = useRef(0);

  const hasRom = romLoaded || Boolean(romData && romData.length > 0) || romSize > 0;

  const refreshCodeXrefs = useCallback(async () => {
    if (!hasRom) {
      setXrefReport(null);
      setXrefError(null);
      return;
    }
    const seq = ++xrefSeqRef.current;
    setXrefLoading(true);
    setXrefError(null);
    try {
      const report = await bridgeInspectCodeXref(activeDocId);
      if (xrefSeqRef.current !== seq) return;
      setXrefReport(report);
    } catch (err) {
      if (xrefSeqRef.current !== seq) return;
      setXrefError(err instanceof Error ? err.message : String(err));
    } finally {
      if (xrefSeqRef.current === seq) {
        setXrefLoading(false);
      }
    }
  }, [hasRom, activeDocId]);

  useEffect(() => {
    if (hasRom && memoryMap) {
      void refreshCodeXrefs();
    } else {
      xrefSeqRef.current += 1;
      setXrefReport(null);
    }
  }, [hasRom, memoryMap, refreshCodeXrefs]);

  const filteredXrefOffsets = useMemo(() => {
    const list = xrefReport?.target_offsets ?? [];
    const q = xrefQuery.trim().toLowerCase().replace(/^0x/, '');
    if (!q) return list.slice(0, 120);
    return list
      .filter((addr) => addr.toString(16).toLowerCase().includes(q))
      .slice(0, 120);
  }, [xrefReport, xrefQuery]);

  const filteredFirmwareBlocks = useMemo(() => {
    const blocks = xrefReport?.firmware_blocks ?? [];
    const q = xrefQuery.trim().toLowerCase().replace(/^0x/, '');
    if (!q) return blocks.slice(0, 60);
    return blocks
      .filter(
        (b) =>
          b.label.toLowerCase().includes(q) ||
          b.family.toLowerCase().includes(q) ||
          b.file_start.toString(16).toLowerCase().includes(q) ||
          b.file_end.toString(16).toLowerCase().includes(q)
      )
      .slice(0, 60);
  }, [xrefReport, xrefQuery]);

  const filteredRsaZones = useMemo(() => {
    const zones = xrefReport?.rsa_signature_ranges ?? [];
    const q = xrefQuery.trim().toLowerCase().replace(/^0x/, '');
    if (!q) return zones.slice(0, 32);
    return zones
      .filter(
        ([s, e, desc]) =>
          desc.toLowerCase().includes(q) ||
          s.toString(16).toLowerCase().includes(q) ||
          e.toString(16).toLowerCase().includes(q)
      )
      .slice(0, 32);
  }, [xrefReport, xrefQuery]);

  const filteredRegions = useMemo(
    () =>
      (memoryMap?.regions ?? []).filter((r) => matchesFilter(r.kind, filter)),
    [memoryMap, filter]
  );

  const effectivePageSize = useMemo(() => {
    if (pageSizeMode === 'default10') return 10;
    const parsed = Number.parseInt(customPageSizeText, 10);
    if (!Number.isFinite(parsed) || parsed < 1) return 10;
    return Math.min(200, parsed);
  }, [pageSizeMode, customPageSizeText]);

  const totalPages = Math.max(1, Math.ceil(filteredRegions.length / effectivePageSize));
  const safePage = Math.min(Math.max(1, page), totalPages);
  const startIdx = (safePage - 1) * effectivePageSize;
  const endIdx = Math.min(filteredRegions.length, startIdx + effectivePageSize);
  const segmentsContainerRef = useRef<HTMLDivElement | null>(null);
  const [compactSegments, setCompactSegments] = useState(false);

  useEffect(() => {
    const el = segmentsContainerRef.current;
    if (!el || typeof ResizeObserver === 'undefined') return;
    const syncWidth = (width: number) => {
      if (width > 0) {
        setCompactSegments(width < 740);
      }
    };
    syncWidth(el.getBoundingClientRect().width);
    const observer = new ResizeObserver((entries) => {
      for (const entry of entries) {
        syncWidth(entry.contentRect.width);
      }
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, [hasRom, Boolean(memoryMap)]);

  const paginatedRegions = useMemo(
    () => filteredRegions.slice(startIdx, endIdx),
    [filteredRegions, startIdx, endIdx]
  );

  const mapsByRegionKey = useMemo(() => {
    const out = new Map<string, MapDef[]>();
    if (paginatedRegions.length === 0 || maps.length === 0) return out;
    for (const reg of paginatedRegions) {
      const key = `${reg.start}-${reg.end}-${reg.kind}`;
      const matched: MapDef[] = [];
      for (const m of maps) {
        if (m.address >= reg.start && m.address < reg.end) {
          matched.push(m);
        }
      }
      if (matched.length > 0) {
        out.set(key, matched);
      }
    }
    return out;
  }, [paginatedRegions, maps]);

  if (!hasRom) {
    return (
      <div
        data-testid="rom-memory-map-empty"
        className="flex flex-1 flex-col items-center justify-center gap-3 p-6 text-center"
      >
        <HardDrive className="h-10 w-10 text-kiviMuted opacity-50" />
        <div className="max-w-md space-y-1">
          <h2 className="text-sm font-semibold text-kiviInk">
            ROM Structural Memory Map
          </h2>
          <p className="text-xs text-kiviMuted">
            Load a firmware binary to inspect executable code, boot vectors, pointer tables,
            encrypted blocks, and unmapped calibration candidates.
          </p>
        </div>
      </div>
    );
  }

  if (!memoryMap) {
    return (
      <div className="flex flex-1 flex-col items-center justify-center gap-3 p-6 text-center">
        <Layers className="h-8 w-8 text-kiviAccent opacity-75" />
        <p className="text-xs text-kiviSecondary">
          Memory layout has not been profiled for the active ROM yet.
        </p>
        <button
          type="button"
          onClick={onRefreshMemoryMap}
          className="cursor-pointer rounded-md bg-kiviAccent px-3 py-1.5 text-xs font-semibold text-kiviAccentFg hover:opacity-90 focus-visible:outline-2 focus-visible:outline-kiviAccent"
        >
          Analyze Active ROM Layout
        </button>
      </div>
    );
  }

  const total = Math.max(1, memoryMap.rom_size);
  const pct = (bytes: number) => `${((bytes / total) * 100).toFixed(1)}%`;

  return (
    <div
      data-testid="rom-memory-map-view"
      className="flex min-h-0 flex-1 flex-col gap-2.5 overflow-y-auto overflow-x-hidden p-2.5 sm:p-3"
    >
      <div className="shrink-0">
        <RomMemoryMapBar
          memoryMap={memoryMap}
          onJumpToOffset={(off) => onJumpToHex(off)}
        />
      </div>

      <div className="flex shrink-0 flex-wrap items-center justify-between gap-2 rounded-lg border border-kiviBorder bg-kiviSurface p-2.5 sm:p-3">
        <div className="min-w-0 space-y-1">
          <div className="flex flex-wrap items-center gap-2">
            <h2 className="whitespace-nowrap text-sm font-semibold text-kiviInk">
              ECU Firmware Memory Map
            </h2>
            <span className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap rounded border border-kiviBorder bg-kiviBg px-2 py-0.5 font-sans text-[10px] text-kiviSecondary">
              <Cpu className="h-3 w-3 shrink-0 text-kiviAccent" />
              <span>{formatCpuArchLabel(memoryMap.arch)}</span>
            </span>
            <span className="shrink-0 whitespace-nowrap rounded border border-kiviBorder bg-kiviBg px-2 py-0.5 font-sans text-[10px] tabular-nums text-kiviSecondary">
              Base 0x{memoryMap.inferred_flash_base.toString(16).toUpperCase()}
            </span>
          </div>
          <p className="text-[11px] text-kiviMuted">
            {maps.length} active definition(s) cover{' '}
            <span className="font-sans font-semibold text-kiviInk">
              {memoryMap.mapped_table_coverage_pct.toFixed(1)}%
            </span>{' '}
            of detected calibration zones ({formatKiB(memoryMap.unmapped_calibration_bytes)}{' '}
            unmapped).
          </p>
        </div>

        <div className="flex shrink-0 flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={onRefreshMemoryMap}
            className="inline-flex shrink-0 cursor-pointer items-center gap-1.5 whitespace-nowrap rounded-md border border-kiviBorder bg-kiviBg px-2.5 py-1.5 text-xs font-medium text-kiviInk hover:bg-kiviElevated focus-visible:outline-2 focus-visible:outline-kiviAccent"
          >
            <RefreshCw className="h-3.5 w-3.5 shrink-0" />
            <span>Re-analyze</span>
          </button>
          <button
            type="button"
            onClick={onRunScanner}
            className="inline-flex shrink-0 cursor-pointer items-center gap-1.5 whitespace-nowrap rounded-md bg-kiviAccent px-3 py-1.5 text-xs font-semibold text-kiviAccentFg hover:opacity-90 focus-visible:outline-2 focus-visible:outline-kiviAccent"
          >
            <Search className="h-3.5 w-3.5 shrink-0" />
            <span>Scan Unmapped Calibration</span>
          </button>
        </div>
      </div>

      <div className="grid shrink-0 grid-cols-2 gap-2 lg:grid-cols-4">
        <div className="rounded-md border border-kiviBorder bg-kiviSurface p-2">
          <div className="truncate whitespace-nowrap text-[10px] uppercase tracking-wider text-kiviMuted">
            Executable Code
          </div>
          <div className="mt-0.5 whitespace-nowrap font-sans text-sm font-semibold tabular-nums text-kiviInk">
            {formatKiB(memoryMap.code_bytes)}
          </div>
          <div className="truncate whitespace-nowrap text-[11px] text-kiviSecondary">
            {pct(memoryMap.code_bytes)} of ROM
          </div>
        </div>
        <div className="rounded-md border border-kiviBorder bg-kiviSurface p-2">
          <div className="truncate whitespace-nowrap text-[10px] uppercase tracking-wider text-kiviMuted">
            Calibration Zones
          </div>
          <div className="mt-0.5 whitespace-nowrap font-sans text-sm font-semibold tabular-nums text-kiviAccent">
            {formatKiB(memoryMap.calibration_bytes)}
          </div>
          <div className="truncate whitespace-nowrap text-[11px] text-kiviSecondary">
            {formatKiB(memoryMap.unmapped_calibration_bytes)} unmapped
          </div>
        </div>
        <div className="rounded-md border border-kiviBorder bg-kiviSurface p-2">
          <div className="truncate whitespace-nowrap text-[10px] uppercase tracking-wider text-kiviMuted">
            Encrypted / Compressed
          </div>
          <div className="mt-0.5 whitespace-nowrap font-sans text-sm font-semibold tabular-nums text-kiviRed">
            {formatKiB(memoryMap.encrypted_bytes)}
          </div>
          <div className="truncate whitespace-nowrap text-[11px] text-kiviSecondary">
            {pct(memoryMap.encrypted_bytes)} of ROM
          </div>
        </div>
        <div className="rounded-md border border-kiviBorder bg-kiviSurface p-2">
          <div className="truncate whitespace-nowrap text-[10px] uppercase tracking-wider text-kiviMuted">
            Blank &amp; Padding
          </div>
          <div className="mt-0.5 whitespace-nowrap font-sans text-sm font-semibold tabular-nums text-kiviSecondary">
            {formatKiB(memoryMap.blank_bytes)}
          </div>
          <div className="truncate whitespace-nowrap text-[11px] text-kiviSecondary">
            Pointers: {formatKiB(memoryMap.descriptor_bytes)}
          </div>
        </div>
      </div>

      <div
        data-testid="structural-segments-card"
        className="flex shrink-0 flex-col overflow-hidden rounded-lg border border-kiviBorder bg-kiviSurface"
      >
        <div className="flex flex-wrap items-center justify-between gap-2 border-b border-kiviBorder bg-kiviBg px-3 py-2">
          <span className="whitespace-nowrap text-xs font-semibold text-kiviInk">
            Structural Segments ({filteredRegions.length})
          </span>
          <div className="flex flex-wrap items-center gap-1 text-[11px]">
            {(
              [
                ['all', 'All'],
                ['calibration', 'Calibration'],
                ['code', 'Code'],
                ['pointers_boot', 'Boot / Pointers'],
                ['encrypted', 'High Entropy'],
                ['blank', 'Blank'],
              ] as Array<[RegionFilter, string]>
            ).map(([key, label]) => (
              <button
                key={key}
                type="button"
                onClick={() => {
                  setFilter(key);
                  setPage(1);
                }}
                className={`shrink-0 whitespace-nowrap cursor-pointer rounded px-2 py-0.5 font-medium transition-colors focus-visible:outline-2 focus-visible:outline-kiviAccent ${
                  filter === key
                    ? 'bg-kiviAccent text-kiviAccentFg'
                    : 'bg-kiviSurface text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk'
                }`}
              >
                {label}
              </button>
            ))}
          </div>
        </div>

        <div ref={segmentsContainerRef} className="pb-1">
          {paginatedRegions.length === 0 ? (
            <div className="px-3 py-4 text-center text-xs text-kiviMuted">
              No structural segments match the active filter.
            </div>
          ) : compactSegments ? (
            <div data-testid="structural-segments-cards" className="divide-y divide-kiviBorder/60">
              {paginatedRegions.map((reg) => {
                const regKey = `${reg.start}-${reg.end}-${reg.kind}`;
                const mapsInReg = mapsByRegionKey.get(regKey) ?? [];
                return (
                  <div key={regKey} className="space-y-1.5 p-2.5 text-xs hover:bg-kiviBg/70">
                    <div className="flex flex-wrap items-center justify-between gap-1.5">
                      <div className="flex min-w-0 items-center gap-2 font-medium text-kiviInk">
                        <span
                          className={`h-2.5 w-2.5 shrink-0 rounded-sm ${regionToneClass(
                            reg.kind,
                            reg.mapped_tables_count > 0
                          )}`}
                        />
                        <span className="break-words" title={reg.label}>
                          {reg.label}
                        </span>
                      </div>
                      <span className="shrink-0 rounded border border-kiviBorder bg-kiviBg px-1.5 py-0.5 text-[10px] text-kiviSecondary">
                        {regionKindLabel(reg.kind)}
                      </span>
                    </div>
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <div className="flex flex-wrap items-center gap-x-3 gap-y-1 font-sans text-[11px] tabular-nums text-kiviSecondary">
                        <span className="text-kiviInk">
                          0x{reg.start.toString(16).toUpperCase()}..0x{reg.end.toString(16).toUpperCase()}
                        </span>
                        <span>{formatKiB(reg.size)}</span>
                        <span>{reg.avg_entropy.toFixed(2)} b/B</span>
                        {mapsInReg.length > 0 && onSelectMap ? (
                          <button
                            type="button"
                            onClick={() => onSelectMap(mapsInReg[0].id)}
                            className="cursor-pointer rounded border border-kiviGreen/40 bg-kiviGreen/10 px-1.5 py-0.5 font-sans text-[10px] font-semibold text-kiviGreen hover:bg-kiviGreen/20 focus-visible:outline-2 focus-visible:outline-kiviAccent"
                            title={`Jump to ${mapsInReg[0].name}`}
                          >
                            {reg.mapped_tables_count} table(s)
                          </button>
                        ) : (
                          <span className="text-kiviMuted">{reg.mapped_tables_count} map(s)</span>
                        )}
                      </div>
                      <div className="inline-flex shrink-0 items-center gap-1">
                        <button
                          type="button"
                          onClick={() => onJumpToHex(reg.start)}
                          className="inline-flex cursor-pointer items-center gap-1 rounded border border-kiviBorder bg-kiviBg px-2 py-0.5 text-[10px] font-medium text-kiviInk hover:border-kiviBorderStrong hover:bg-kiviElevated focus-visible:outline-2 focus-visible:outline-kiviAccent"
                        >
                          <Binary className="h-3 w-3 shrink-0" />
                          <span>Hex</span>
                        </button>
                        <button
                          type="button"
                          onClick={() => onJumpToWaveform(reg.start, reg.end)}
                          className="inline-flex cursor-pointer items-center gap-1 rounded border border-kiviBorder bg-kiviBg px-2 py-0.5 text-[10px] font-medium text-kiviInk hover:border-kiviBorderStrong hover:bg-kiviElevated focus-visible:outline-2 focus-visible:outline-kiviAccent"
                        >
                          <Activity className="h-3 w-3 shrink-0" />
                          <span>Wave</span>
                        </button>
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
          ) : (
            <div className="overflow-x-auto">
              <table className="w-full text-left text-xs">
                <thead className="bg-kiviSurface text-[10px] uppercase tracking-wider text-kiviMuted">
                  <tr>
                    <th className="whitespace-nowrap px-3 py-1.5">Region</th>
                    <th className="whitespace-nowrap px-2 py-1.5">Classification</th>
                    <th className="whitespace-nowrap px-2 py-1.5">Range</th>
                    <th className="whitespace-nowrap px-2 py-1.5">Size</th>
                    <th className="whitespace-nowrap px-2 py-1.5">Entropy</th>
                    <th className="whitespace-nowrap px-2 py-1.5">Maps</th>
                    <th className="whitespace-nowrap px-3 py-1.5 text-right">Inspect</th>
                  </tr>
                </thead>
                <tbody>
                  {paginatedRegions.map((reg) => {
                    const regKey = `${reg.start}-${reg.end}-${reg.kind}`;
                    const mapsInReg = mapsByRegionKey.get(regKey) ?? [];
                    return (
                      <tr
                        key={regKey}
                        className="border-t border-kiviBorder/60 hover:bg-kiviBg/70"
                      >
                        <td className="px-3 py-1.5">
                          <div className="flex items-center gap-2 font-medium text-kiviInk">
                            <span
                              className={`h-2.5 w-2.5 shrink-0 rounded-sm ${regionToneClass(
                                reg.kind,
                                reg.mapped_tables_count > 0
                              )}`}
                            />
                            <span className="max-w-[200px] truncate" title={reg.label}>
                              {reg.label}
                            </span>
                          </div>
                        </td>
                        <td className="whitespace-nowrap px-2 py-1.5 text-kiviSecondary">
                          {regionKindLabel(reg.kind)}
                        </td>
                        <td className="whitespace-nowrap px-2 py-1.5 font-sans text-[11px] tabular-nums text-kiviInk">
                          0x{reg.start.toString(16).toUpperCase()}..0x
                          {reg.end.toString(16).toUpperCase()}
                        </td>
                        <td className="whitespace-nowrap px-2 py-1.5 font-sans text-[11px] tabular-nums text-kiviSecondary">
                          {formatKiB(reg.size)}
                        </td>
                        <td className="whitespace-nowrap px-2 py-1.5 font-sans text-[11px] tabular-nums text-kiviSecondary">
                          {reg.avg_entropy.toFixed(2)} b/B
                        </td>
                        <td className="whitespace-nowrap px-2 py-1.5">
                          {mapsInReg.length > 0 && onSelectMap ? (
                            <button
                              type="button"
                              onClick={() => onSelectMap(mapsInReg[0].id)}
                              className="cursor-pointer whitespace-nowrap rounded border border-kiviGreen/40 bg-kiviGreen/10 px-1.5 py-0.5 font-sans text-[10px] font-semibold text-kiviGreen hover:bg-kiviGreen/20 focus-visible:outline-2 focus-visible:outline-kiviAccent"
                              title={`Jump to ${mapsInReg[0].name}`}
                            >
                              {reg.mapped_tables_count} table(s)
                            </button>
                          ) : (
                            <span className="whitespace-nowrap font-sans text-[11px] tabular-nums text-kiviMuted">
                              {reg.mapped_tables_count}
                            </span>
                          )}
                        </td>
                        <td className="whitespace-nowrap px-3 py-1.5 text-right">
                          <div className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap">
                            <button
                              type="button"
                              onClick={() => onJumpToHex(reg.start)}
                              className="inline-flex cursor-pointer items-center gap-1 whitespace-nowrap rounded border border-kiviBorder bg-kiviBg px-2 py-0.5 text-[10px] font-medium text-kiviInk hover:border-kiviBorderStrong hover:bg-kiviElevated focus-visible:outline-2 focus-visible:outline-kiviAccent"
                            >
                              <Binary className="h-3 w-3 shrink-0" />
                              <span>Hex</span>
                            </button>
                            <button
                              type="button"
                              onClick={() => onJumpToWaveform(reg.start, reg.end)}
                              className="inline-flex cursor-pointer items-center gap-1 whitespace-nowrap rounded border border-kiviBorder bg-kiviBg px-2 py-0.5 text-[10px] font-medium text-kiviInk hover:border-kiviBorderStrong hover:bg-kiviElevated focus-visible:outline-2 focus-visible:outline-kiviAccent"
                            >
                              <Activity className="h-3 w-3 shrink-0" />
                              <span>Wave</span>
                            </button>
                          </div>
                        </td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
            </div>
          )}
        </div>

        <div
          data-testid="structural-segments-pagination"
          className="flex min-h-[34px] shrink-0 flex-wrap items-center justify-between gap-2 border-t border-kiviBorder/60 bg-kiviBg/40 px-3 py-1.5 text-[11px]"
        >
          <div className="flex min-h-[22px] flex-wrap items-center gap-2 text-kiviMuted">
            <span className="whitespace-nowrap font-sans tabular-nums text-kiviSecondary">
              {filteredRegions.length === 0
                ? '0 of 0'
                : `${startIdx + 1}-${endIdx} of ${filteredRegions.length}`}
            </span>
            <span className="text-kiviBorderStrong">|</span>
            <div className="inline-flex shrink-0 items-center gap-1 whitespace-nowrap">
              <span>Show</span>
              <button
                type="button"
                data-testid="segments-size-10"
                onClick={() => {
                  setPageSizeMode('default10');
                  setPage(1);
                }}
                className={`cursor-pointer border-0 bg-transparent px-1 py-0.5 text-[11px] transition-colors focus-visible:outline-2 focus-visible:outline-kiviAccent ${
                  pageSizeMode === 'default10'
                    ? 'font-semibold text-kiviAccent'
                    : 'text-kiviMuted hover:text-kiviInk'
                }`}
              >
                10
              </button>
              <span className="text-kiviBorderStrong">/</span>
              <button
                type="button"
                data-testid="segments-size-custom"
                onClick={() => {
                  setPageSizeMode('custom');
                  setPage(1);
                }}
                className={`cursor-pointer border-0 bg-transparent px-1 py-0.5 text-[11px] transition-colors focus-visible:outline-2 focus-visible:outline-kiviAccent ${
                  pageSizeMode === 'custom'
                    ? 'font-semibold text-kiviAccent'
                    : 'text-kiviMuted hover:text-kiviInk'
                }`}
              >
                Custom
              </button>
              {pageSizeMode === 'custom' && (
                <input
                  type="number"
                  min={1}
                  max={200}
                  aria-label="Custom structural segments per page"
                  data-testid="segments-custom-size-input"
                  value={customPageSizeText}
                  onChange={(e) => {
                    setCustomPageSizeText(e.target.value);
                    setPage(1);
                  }}
                  onBlur={() => {
                    const parsed = Number.parseInt(customPageSizeText, 10);
                    if (!Number.isFinite(parsed) || parsed < 1) {
                      setCustomPageSizeText('10');
                    } else if (parsed > 200) {
                      setCustomPageSizeText('200');
                    }
                  }}
                  className="h-5 w-12 rounded border border-kiviBorder bg-kiviBg px-1 text-center font-sans text-[11px] text-kiviInk tabular-nums focus-visible:outline-2 focus-visible:outline-kiviAccent"
                />
              )}
            </div>
          </div>

          <div className="flex shrink-0 items-center gap-1.5 whitespace-nowrap">
            <button
              type="button"
              data-testid="segments-prev-btn"
              disabled={safePage <= 1}
              onClick={() => setPage((p) => Math.max(1, p - 1))}
              className="inline-flex cursor-pointer items-center gap-0.5 border-0 bg-transparent px-1.5 py-0.5 text-[11px] font-medium text-kiviSecondary transition-colors hover:text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:pointer-events-none disabled:opacity-35"
            >
              <ChevronLeft className="h-3.5 w-3.5 shrink-0" />
              <span>Prev</span>
            </button>
            <span
              data-testid="segments-page-indicator"
              className="min-w-[44px] text-center font-sans text-[11px] tabular-nums text-kiviMuted"
            >
              {safePage} / {totalPages}
            </span>
            <button
              type="button"
              data-testid="segments-next-btn"
              disabled={safePage >= totalPages}
              onClick={() => setPage((p) => Math.min(totalPages, p + 1))}
              className="inline-flex cursor-pointer items-center gap-0.5 border-0 bg-transparent px-1.5 py-0.5 text-[11px] font-medium text-kiviSecondary transition-colors hover:text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:pointer-events-none disabled:opacity-35"
            >
              <span>Next</span>
              <ChevronRight className="h-3.5 w-3.5 shrink-0" />
            </button>
          </div>
        </div>
      </div>

      <div
        data-testid="code-xref-explorer"
        className="flex shrink-0 flex-col gap-2 rounded-lg border border-kiviBorder bg-kiviSurface p-2.5 sm:p-3"
      >
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex flex-wrap items-center gap-2">
            <h3 className="text-xs font-semibold text-kiviInk">
              Code Cross-References
            </h3>
            {xrefReport && (
              <span className="font-sans text-[10px] tabular-nums text-kiviMuted">
                {xrefReport.target_offsets.length} targets ·{' '}
                {xrefReport.virtual_pointer_arrays.length} ptr tables ·{' '}
                {xrefReport.confidence_pairs} pairs
                {(xrefReport.firmware_blocks?.length ?? 0) > 0
                  ? ` · ${xrefReport.firmware_blocks?.length ?? 0} containers`
                  : ''}
                {(xrefReport.rsa_signature_ranges?.length ?? 0) > 0
                  ? ` · ${xrefReport.rsa_signature_ranges?.length ?? 0} RSA`
                  : ''}{' '}
                ({xrefReport.elapsed_ms} ms)
              </span>
            )}
          </div>
          <div className="flex flex-wrap items-center gap-1.5">
            <input
              type="text"
              value={xrefQuery}
              onChange={(e) => setXrefQuery(e.target.value)}
              placeholder="Filter hex e.g. 4A00"
              aria-label="Filter cross-reference offset"
              className="w-36 rounded border border-kiviBorder bg-kiviBg px-2 py-1 font-sans text-[11px] text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent"
            />
            <button
              type="button"
              data-testid="refresh-code-xrefs-btn"
              onClick={() => void refreshCodeXrefs()}
              disabled={xrefLoading}
              className="inline-flex cursor-pointer items-center gap-1 rounded border border-kiviBorder bg-kiviBg px-2 py-1 text-[11px] font-medium text-kiviInk hover:border-kiviBorderStrong hover:bg-kiviElevated focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:opacity-50"
            >
              <RefreshCw className={`h-3 w-3 shrink-0 ${xrefLoading ? 'animate-spin' : ''}`} />
              <span>{xrefLoading ? 'Scanning…' : 'Scan Xrefs'}</span>
            </button>
          </div>
        </div>

        {xrefError ? (
          <p className="text-[11px] text-kiviRed">{xrefError}</p>
        ) : !xrefReport ? (
          <p className="text-[11px] text-kiviMuted">
            Native disassembly cross-references are available in desktop workspace sessions.
          </p>
        ) : filteredXrefOffsets.length === 0 &&
          xrefReport.virtual_pointer_arrays.length === 0 &&
          filteredFirmwareBlocks.length === 0 &&
          filteredRsaZones.length === 0 ? (
          <p className="text-[11px] text-kiviMuted">
            No matching cross-references found in executable code windows.
          </p>
        ) : (
          <div className="flex flex-col gap-2">
            {filteredFirmwareBlocks.length > 0 && (
              <div
                data-testid="code-xref-firmware-blocks"
                className="flex max-h-24 flex-wrap gap-1.5 overflow-y-auto"
              >
                {filteredFirmwareBlocks.map((blk) => (
                  <button
                    key={`${blk.descriptor_offset}-${blk.file_start}-${blk.role}`}
                    type="button"
                    onClick={() => onJumpToHex(blk.file_start)}
                    title={`${blk.family} (${blk.role}) · VA 0x${blk.virtual_start.toString(16).toUpperCase()}`}
                    className="inline-flex cursor-pointer items-center gap-1 rounded border border-kiviBorder bg-kiviBg px-2 py-0.5 font-sans text-[10px] tabular-nums text-kiviInk hover:border-kiviBorderStrong hover:text-kiviAccent focus-visible:outline-2 focus-visible:outline-kiviAccent"
                  >
                    <span className="font-semibold text-kiviSecondary">{blk.family}</span>
                    <span>
                      0x{blk.file_start.toString(16).toUpperCase()}–0x
                      {blk.file_end.toString(16).toUpperCase()}
                    </span>
                    <span className="text-kiviMuted">({blk.little_endian ? 'LE' : 'BE'})</span>
                  </button>
                ))}
              </div>
            )}
            {filteredRsaZones.length > 0 && (
              <div
                data-testid="code-xref-rsa-zones"
                className="flex max-h-20 flex-wrap gap-1.5 overflow-y-auto border-t border-kiviBorder/50 pt-1.5"
              >
                {filteredRsaZones.map(([s, e, desc]) => (
                  <button
                    key={`${s}-${e}`}
                    type="button"
                    onClick={() => onJumpToHex(s)}
                    className="inline-flex cursor-pointer items-center gap-1 rounded border border-kiviBorder bg-kiviBg px-2 py-0.5 font-sans text-[10px] tabular-nums text-kiviSecondary hover:border-kiviBorderStrong hover:text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent"
                  >
                    <span className="text-kiviMuted">RSA/Sig</span>
                    <span>
                      0x{s.toString(16).toUpperCase()}–0x{e.toString(16).toUpperCase()}
                    </span>
                    <span className="text-kiviMuted">({desc})</span>
                  </button>
                ))}
              </div>
            )}
            {filteredXrefOffsets.length > 0 && (
              <div className="flex max-h-28 flex-wrap gap-1 overflow-y-auto border-t border-kiviBorder/50 pt-1.5">
                {filteredXrefOffsets.map((addr) => (
                  <button
                    key={addr}
                    type="button"
                    onClick={() => onJumpToHex(addr)}
                    className="cursor-pointer rounded border border-kiviBorder bg-kiviBg px-1.5 py-0.5 font-sans text-[10px] tabular-nums text-kiviInk hover:border-kiviBorderStrong hover:text-kiviAccent focus-visible:outline-2 focus-visible:outline-kiviAccent"
                  >
                    0x{addr.toString(16).toUpperCase().padStart(6, '0')}
                  </button>
                ))}
              </div>
            )}
            {xrefReport.virtual_pointer_arrays.length > 0 && (
              <div className="flex max-h-24 flex-wrap gap-1.5 overflow-y-auto border-t border-kiviBorder/50 pt-1.5">
                {xrefReport.virtual_pointer_arrays.slice(0, 40).map(([target, stride, le]) => (
                  <button
                    key={`${target}-${stride}`}
                    type="button"
                    onClick={() => onJumpToHex(target)}
                    className="inline-flex cursor-pointer items-center gap-1 rounded border border-kiviBorder bg-kiviBg px-2 py-0.5 font-sans text-[10px] tabular-nums text-kiviSecondary hover:border-kiviBorderStrong hover:text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent"
                  >
                    <span>PtrArray 0x{target.toString(16).toUpperCase()}</span>
                    <span className="text-kiviMuted">+{stride}B ({le ? 'LE' : 'BE'})</span>
                  </button>
                ))}
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
};
