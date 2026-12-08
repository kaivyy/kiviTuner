import type {
  BinaryHashes,
  FunctionDef,
  MapDef,
  PatchDef,
  SignatureMatchResult,
  SyncGroupDef,
  ValueLookupTableDef,
  XdfChecksumDef,
  XdfHeaderMeta,
  XdfIncludeDef,
  XdfMergeDef,
} from '../types/kivi.ts';
import {
  normalizeBlindReviewList,
  type BlindCandidateReviewRecord,
} from './blindReviewModel.ts';
import type { CoupledLink } from './coupledMaps.ts';

export const KIVIPROJ_FORMAT_VERSION = 1;

export interface KiviProjectXdfMeta {
  xdfPatches: PatchDef[];
  xdfChecksums: XdfChecksumDef[];
  xdfFunctions: FunctionDef[];
  xdfHeaderMeta: XdfHeaderMeta | null;
  xdfLookupTables: ValueLookupTableDef[];
  xdfSyncGroups: SyncGroupDef[];
  xdfIncludes: XdfIncludeDef[];
  xdfMerges: XdfMergeDef[];
  xdfSignatureMatch: SignatureMatchResult | null;
}

export interface ProjectByteDelta {
  address: number;
  old_raw: number;
  new_raw: number;
}

export interface ProjectCommitRecord {
  id: number;
  message: string;
  timestamp: number;
  deltas: ProjectByteDelta[];
}

export interface ProjectCommitSummary {
  id: number;
  message: string;
  timestamp: number;
  delta_count: number;
}

export interface CoupledLinkRecord {
  id: string;
  master_map_id: string;
  slave_map_id: string;
  mode: string;
}

export interface KiviProjectBundle {
  format_version: number;
  rom_label: string;
  base_address: number | null;
  original_rom_b64: string;
  commits: ProjectCommitRecord[];
  maps: MapDef[];
  coupled_links: CoupledLinkRecord[];
  xdf_meta?: KiviProjectXdfMeta | null;
  blind_reviews?: BlindCandidateReviewRecord[];
}

export interface ProjectSnapshotResult {
  commit: ProjectCommitSummary;
  commits: ProjectCommitSummary[];
}

export function bytesToBase64(bytes: Uint8Array): string {
  const CHUNK = 0x8000;
  let binary = '';
  for (let i = 0; i < bytes.length; i += CHUNK) {
    const slice = bytes.subarray(i, Math.min(bytes.length, i + CHUNK));
    binary += String.fromCharCode(...slice);
  }
  return btoa(binary);
}

export function base64ToBytes(b64: string): Uint8Array {
  const clean = b64.replace(/\s+/g, '');
  const binary = atob(clean);
  const out = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) {
    out[i] = binary.charCodeAt(i);
  }
  return out;
}

export function computeProjectByteDiff(before: Uint8Array, after: Uint8Array): ProjectByteDelta[] {
  if (before === after) return [];
  const len = Math.min(before.length, after.length);
  const deltas: ProjectByteDelta[] = [];
  for (let i = 0; i < len; i++) {
    if (before[i] !== after[i]) {
      deltas.push({ address: i, old_raw: before[i], new_raw: after[i] });
    }
  }
  return deltas;
}

export function reconstructRomAtCommit(
  originalRom: Uint8Array,
  commits: ProjectCommitRecord[],
  commitId: number
): Uint8Array {
  const rom = new Uint8Array(originalRom);
  if (commitId === 0) return rom;
  const targetIdx = commits.findIndex((c) => c.id === commitId);
  if (targetIdx < 0) {
    throw new Error(`Snapshot commit #${commitId} not found`);
  }
  for (let i = 0; i <= targetIdx; i++) {
    for (const d of commits[i].deltas) {
      if (d.address >= 0 && d.address < rom.length) {
        rom[d.address] = d.new_raw & 0xff;
      }
    }
  }
  return rom;
}

export function summarizeProjectCommits(commits: ProjectCommitRecord[]): ProjectCommitSummary[] {
  return commits.map((c) => ({
    id: c.id,
    message: c.message,
    timestamp: c.timestamp,
    delta_count: c.deltas.length,
  }));
}

export function commitBrowserProjectSnapshot(
  originalRom: Uint8Array,
  currentRom: Uint8Array,
  prevCommits: ProjectCommitRecord[],
  message: string,
  timestamp = Date.now()
): { commits: ProjectCommitRecord[]; summary: ProjectCommitSummary } {
  const trimmed = message.trim();
  if (!trimmed) {
    throw new Error('Snapshot commit message cannot be empty');
  }
  const lastCommitted =
    prevCommits.length > 0
      ? reconstructRomAtCommit(originalRom, prevCommits, prevCommits[prevCommits.length - 1].id)
      : new Uint8Array(originalRom);
  const deltas = computeProjectByteDiff(lastCommitted, currentRom);
  const nextId = prevCommits.length + 1;
  const created: ProjectCommitRecord = {
    id: nextId,
    message: trimmed,
    timestamp,
    deltas,
  };
  const commits = [...prevCommits, created];
  return {
    commits,
    summary: {
      id: nextId,
      message: created.message,
      timestamp: created.timestamp,
      delta_count: deltas.length,
    },
  };
}

export function serializeCoupledLinks(links: CoupledLink[]): CoupledLinkRecord[] {
  return links.map((l) => ({
    id: l.id,
    master_map_id: l.masterMapId,
    slave_map_id: l.slaveMapId,
    mode: l.mode,
  }));
}

export function deserializeCoupledLinks(records: CoupledLinkRecord[] | undefined): CoupledLink[] {
  if (!Array.isArray(records)) return [];
  const valid: CoupledLink[] = [];
  for (const r of records) {
    const mode = r.mode === 'delta' || r.mode === 'percent' ? r.mode : 'absolute';
    if (r.id && r.master_map_id && r.slave_map_id && r.master_map_id !== r.slave_map_id) {
      valid.push({
        id: r.id,
        masterMapId: r.master_map_id,
        slaveMapId: r.slave_map_id,
        mode,
      });
    }
  }
  return valid;
}

export function buildKiviProjectBundleJson(args: {
  romLabel: string;
  baseAddress: number | null;
  originalRom: Uint8Array;
  currentRom: Uint8Array;
  commits: ProjectCommitRecord[];
  maps: MapDef[];
  coupledLinks: CoupledLink[];
  xdfMeta?: KiviProjectXdfMeta | null;
  blindReviews?: BlindCandidateReviewRecord[];
}): string {
  const lastCommitted =
    args.commits.length > 0
      ? reconstructRomAtCommit(
          args.originalRom,
          args.commits,
          args.commits[args.commits.length - 1].id
        )
      : args.originalRom;
  const uncommitted = computeProjectByteDiff(lastCommitted, args.currentRom);
  const commitsToSave =
    uncommitted.length > 0
      ? commitBrowserProjectSnapshot(
          args.originalRom,
          args.currentRom,
          args.commits,
          'Saved Workspace State'
        ).commits
      : args.commits;

  const bundle: KiviProjectBundle = {
    format_version: KIVIPROJ_FORMAT_VERSION,
    rom_label: args.romLabel || 'Project ROM',
    base_address: args.baseAddress,
    original_rom_b64: bytesToBase64(args.originalRom),
    commits: commitsToSave,
    maps: args.maps,
    coupled_links: serializeCoupledLinks(args.coupledLinks),
    ...(args.xdfMeta ? { xdf_meta: args.xdfMeta } : {}),
    ...(args.blindReviews && args.blindReviews.length > 0
      ? { blind_reviews: args.blindReviews }
      : {}),
  };
  return JSON.stringify(bundle, null, 2);
}

export function parseKiviProjectBundleJson(jsonStr: string): {
  romLabel: string;
  baseAddress: number | null;
  originalRom: Uint8Array;
  currentRom: Uint8Array;
  commits: ProjectCommitRecord[];
  maps: MapDef[];
  coupledLinks: CoupledLink[];
  xdfMeta: KiviProjectXdfMeta | null;
  blindReviews: BlindCandidateReviewRecord[];
} {
  const parsed = JSON.parse(jsonStr) as Partial<KiviProjectBundle>;
  if (parsed.format_version !== KIVIPROJ_FORMAT_VERSION) {
    throw new Error(`Unsupported .kiviproj format version: ${String(parsed.format_version)}`);
  }
  if (typeof parsed.original_rom_b64 !== 'string' || !parsed.original_rom_b64.trim()) {
    throw new Error('Missing baseline ROM payload in .kiviproj bundle');
  }
  const originalRom = base64ToBytes(parsed.original_rom_b64);
  if (originalRom.length === 0) {
    throw new Error('Baseline ROM payload in .kiviproj bundle is empty');
  }
  const commits = Array.isArray(parsed.commits) ? parsed.commits : [];
  for (const c of commits) {
    for (const d of c.deltas ?? []) {
      if (!Number.isInteger(d.address) || d.address < 0 || d.address >= originalRom.length) {
        throw new Error(`Invalid commit delta address 0x${Number(d.address).toString(16)}`);
      }
    }
  }
  const lastId = commits.length > 0 ? commits[commits.length - 1].id : 0;
  const currentRom = reconstructRomAtCommit(originalRom, commits, lastId);
  return {
    romLabel: typeof parsed.rom_label === 'string' && parsed.rom_label.trim() ? parsed.rom_label : 'Imported Project',
    baseAddress: typeof parsed.base_address === 'number' ? parsed.base_address : null,
    originalRom,
    currentRom,
    commits,
    maps: Array.isArray(parsed.maps) ? parsed.maps : [],
    coupledLinks: deserializeCoupledLinks(parsed.coupled_links),
    xdfMeta: parsed.xdf_meta ?? null,
    blindReviews: normalizeBlindReviewList(parsed.blind_reviews),
  };
}

export type { BinaryHashes };
