import { classifyMapSource } from '../components/editor/mapTreeModel.ts';
import {
  mapsStructurallyCompatible,
  tableByteSpan,
} from './workspaceReconcileLocal.ts';
import type { DType, Endian, MapDef } from '../types/kivi.ts';

export interface BlindCandidateMatchInput {
  table: {
    address: number;
    rows: number;
    cols: number;
    cell_bits: number;
    is_signed?: boolean;
    is_float?: boolean;
    little_endian: boolean;
    major_stride_bits?: number;
    minor_stride_bits?: number;
  };
  structure_diagnostics?: { is_column_major?: boolean } | null;
  canonical_identity?: { is_column_major?: boolean } | null;
}

export type BlindDefinitionMatch =
  | {
      kind: 'exact';
      map: MapDef;
      isAlreadyLinked: boolean;
    }
  | {
      kind: 'diff_layout';
      map: MapDef;
      diffs: string[];
    }
  | {
      kind: 'overlap';
      map: MapDef;
      overlapPct: number;
    };

const BLIND_SOURCE_FORMATS = new Set(['blind_v3', 'blind_v2', 'blind_scan']);

function candidateDtype(
  cellBits: number,
  isSigned: boolean,
  isFloat?: boolean
): DType {
  if (isFloat && cellBits === 32) return 'f32';
  if (cellBits === 32) return isSigned ? 'i32' : 'u32';
  if (cellBits === 16) return isSigned ? 'i16' : 'u16';
  return isSigned ? 'i8' : 'u8';
}

function candidateToStubMap(entry: BlindCandidateMatchInput): MapDef {
  const t = entry.table;
  const dtype = candidateDtype(t.cell_bits, Boolean(t.is_signed), t.is_float);
  const endian: Endian = t.little_endian ? 'little' : 'big';
  const columnMajor = Boolean(
    entry.canonical_identity?.is_column_major ??
      entry.structure_diagnostics?.is_column_major
  );
  return {
    id: '__cand__',
    name: '',
    category: '',
    address: t.address,
    rows: Math.max(1, t.rows || 1),
    cols: Math.max(1, t.cols || 1),
    dtype,
    endian,
    column_major: columnMajor,
    major_stride_bits: t.major_stride_bits ?? 0,
    minor_stride_bits: t.minor_stride_bits ?? 0,
    kind: 'table',
    origin: 'blind_v3',
    scaling: { equation: 'X', unit: '', decimals: 0 },
  };
}

export interface WorkspaceMapMatchIndex {
  defs: MapDef[];
  defsByAddress: Map<number, MapDef[]>;
  workspaceMaps: readonly MapDef[];
  wsByAddress: Map<number, MapDef[]>;
}

function pushAddressMap(bucketMap: Map<number, MapDef[]>, address: number, def: MapDef): void {
  let list = bucketMap.get(address);
  if (!list) {
    list = [];
    bucketMap.set(address, list);
  }
  list.push(def);
}

/** Pre-indexes loaded workspace and definition maps by start address for O(1) candidate lookup. */
export function buildWorkspaceMapMatchIndex(
  workspaceMaps: readonly MapDef[]
): WorkspaceMapMatchIndex {
  const defs: MapDef[] = [];
  const defsByAddress = new Map<number, MapDef[]>();
  const wsByAddress = new Map<number, MapDef[]>();
  for (const m of workspaceMaps) {
    if ((m.kind ?? 'table') !== 'table') continue;
    pushAddressMap(wsByAddress, m.address, m);
    if (classifyMapSource(m) === 'definition') {
      defs.push(m);
      pushAddressMap(defsByAddress, m.address, m);
    }
  }
  return { defs, defsByAddress, workspaceMaps, wsByAddress };
}

function resolveIndex(
  input: readonly MapDef[] | WorkspaceMapMatchIndex
): WorkspaceMapMatchIndex {
  return Array.isArray(input) ? buildWorkspaceMapMatchIndex(input) : (input as WorkspaceMapMatchIndex);
}

/**
 * Matches a discovered Blind Scan candidate against loaded definition maps in Map Explorer
 * so ROM Discovery and Calibration Workbench can show exact matches, layout diffs, or overlaps.
 */
export function matchBlindCandidateToDefinitions(
  entry: BlindCandidateMatchInput,
  workspaceMapsOrIndex: readonly MapDef[] | WorkspaceMapMatchIndex
): BlindDefinitionMatch | null {
  const index = resolveIndex(workspaceMapsOrIndex);
  if (index.defs.length === 0) return null;

  const cand = candidateToStubMap(entry);
  const candSpan = tableByteSpan(cand);
  const sameAddressDefs = index.defsByAddress.get(cand.address) ?? [];

  for (const def of sameAddressDefs) {
    if (mapsStructurallyCompatible(def, cand)) {
      const isAlreadyLinked = (def.source_records ?? []).some((rec) =>
        BLIND_SOURCE_FORMATS.has(rec.source_format)
      );
      return { kind: 'exact', map: def, isAlreadyLinked };
    }
  }

  for (const def of sameAddressDefs) {
    const diffs: string[] = [];
    const dr = Math.max(1, def.rows || 1);
    const dc = Math.max(1, def.cols || 1);
    if (dr !== cand.rows || dc !== cand.cols) {
      diffs.push(`${dr}x${dc} vs ${cand.rows}x${cand.cols}`);
    }
    const defType = `${def.dtype.toUpperCase()} ${def.endian === 'little' ? 'LE' : 'BE'}`;
    const candType = `${cand.dtype.toUpperCase()} ${cand.endian === 'little' ? 'LE' : 'BE'}`;
    if (def.dtype !== cand.dtype || def.endian !== cand.endian) {
      diffs.push(`${defType} vs ${candType}`);
    }
    if (Boolean(def.column_major) !== Boolean(cand.column_major)) {
      diffs.push(def.column_major ? 'Col-major vs Row-major' : 'Row-major vs Col-major');
    }
    if (diffs.length === 0) {
      diffs.push('Axis or stride differs');
    }
    return { kind: 'diff_layout', map: def, diffs };
  }

  let bestOverlap: { map: MapDef; overlapPct: number } | null = null;
  for (const def of index.defs) {
    const defSpan = tableByteSpan(def);
    if (candSpan[1] <= candSpan[0] || defSpan[1] <= defSpan[0]) continue;
    const start = Math.max(candSpan[0], defSpan[0]);
    const end = Math.min(candSpan[1], defSpan[1]);
    if (end <= start) continue;
    const overlapLen = end - start;
    const minLen = Math.max(1, Math.min(candSpan[1] - candSpan[0], defSpan[1] - defSpan[0]));
    if (overlapLen * 2 < minLen) continue;
    const pct = Math.min(100, Math.round((overlapLen * 100) / minLen));
    if (!bestOverlap || pct > bestOverlap.overlapPct) {
      bestOverlap = { map: def, overlapPct: pct };
    }
  }

  if (bestOverlap) {
    return { kind: 'overlap', map: bestOverlap.map, overlapPct: bestOverlap.overlapPct };
  }
  return null;
}

/**
 * Finds an already-loaded workspace map structurally matching this Blind candidate.
 */
export function findMatchingWorkspaceMap(
  entry: BlindCandidateMatchInput,
  workspaceMapsOrIndex: readonly MapDef[] | WorkspaceMapMatchIndex
): MapDef | null {
  const index = resolveIndex(workspaceMapsOrIndex);
  const cand = candidateToStubMap(entry);
  const bucket = index.wsByAddress.get(cand.address);
  if (!bucket) return null;
  for (const m of bucket) {
    if (mapsStructurallyCompatible(m, cand)) {
      return m;
    }
  }
  return null;
}
