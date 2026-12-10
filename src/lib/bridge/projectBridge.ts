import { invoke } from '@tauri-apps/api/core';
import { isDesktopApp } from './romBridge.ts';
import type { BlindCandidateReviewRecord } from '../blindReviewModel.ts';
import type { BinaryHashes, MapDef } from '../../types/kivi.ts';
import type { XdfWorkspacePayload } from '../xdf/xdfHelpers.ts';
import type {
  CoupledLinkRecord,
  ProjectCommitSummary,
  ProjectSnapshotResult,
} from '../kiviProject.ts';
import type { RomSessionSummary, UndoStatus } from './windowBridge.ts';

export interface ProjectCheckoutResult {
  checked_out_id: number;
  hashes: BinaryHashes;
  changed_bytes: number;
  undo: UndoStatus;
  commits: ProjectCommitSummary[];
}

export interface ImportedKiviProjectResult {
  session: RomSessionSummary;
  commits: ProjectCommitSummary[];
  maps: MapDef[];
  coupled_links: CoupledLinkRecord[];
  xdf_details?: XdfWorkspacePayload | null;
  blind_reviews?: BlindCandidateReviewRecord[];
}

export async function bridgeProjectCommitSnapshot(
  message: string,
  expectedDocId?: string | null
): Promise<ProjectSnapshotResult | null> {
  if (!isDesktopApp()) return null;
  return await invoke<ProjectSnapshotResult>('project_commit_snapshot', {
    message,
    ...(expectedDocId != null ? { expectedDocId } : {}),
  });
}

export async function bridgeProjectCheckoutSnapshot(
  commitId: number,
  expectedDocId?: string | null
): Promise<ProjectCheckoutResult | null> {
  if (!isDesktopApp()) return null;
  return await invoke<ProjectCheckoutResult>('project_checkout_snapshot', {
    commitId,
    ...(expectedDocId != null ? { expectedDocId } : {}),
  });
}

export async function bridgeExportKiviProjectBundle(
  romLabel: string | null,
  coupledLinks: CoupledLinkRecord[]
): Promise<string | null> {
  if (!isDesktopApp()) return null;
  return await invoke<string>('export_kiviproj_bundle', {
    romLabel,
    coupledLinks,
  });
}

export async function bridgeImportKiviProjectBundle(
  jsonStr: string
): Promise<ImportedKiviProjectResult | null> {
  if (!isDesktopApp()) return null;
  return await invoke<ImportedKiviProjectResult>('import_kiviproj_bundle', { jsonStr });
}

export interface SavepointMeta {
  id: string;
  label: string;
  rom_sha256: string;
  created_at_ms: number;
  byte_len: number;
}

export interface RestoreSavepointResult {
  id: string;
  hashes: BinaryHashes;
  byte_len: number;
}

export interface MapAnnotationRecord {
  map_id: string;
  author: string;
  note: string;
  updated_at_ms: number;
}

export async function bridgeCreateSavepoint(
  label?: string,
  expectedDocId?: string | null
): Promise<SavepointMeta | null> {
  if (!isDesktopApp()) return null;
  return await invoke<SavepointMeta>('create_savepoint_cmd', {
    label: label ?? null,
    ...(expectedDocId != null ? { expectedDocId } : {}),
  });
}

export async function bridgeListSavepoints(): Promise<SavepointMeta[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<SavepointMeta[]>('list_savepoints_cmd');
}

export async function bridgeRestoreSavepoint(
  id: string,
  expectedDocId?: string | null
): Promise<RestoreSavepointResult | null> {
  if (!isDesktopApp()) return null;
  return await invoke<RestoreSavepointResult>('restore_savepoint_cmd', {
    id,
    ...(expectedDocId != null ? { expectedDocId } : {}),
  });
}

export async function bridgeSetMapAnnotation(
  mapId: string,
  note: string,
  author?: string
): Promise<MapAnnotationRecord[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<MapAnnotationRecord[]>('set_map_annotation_cmd', {
    mapId,
    author: author ?? null,
    note,
  });
}

export async function bridgeListMapAnnotations(): Promise<MapAnnotationRecord[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<MapAnnotationRecord[]>('list_map_annotations_cmd');
}

export async function bridgeExportOlsProject(params?: {
  make?: string;
  model?: string;
  ecuName?: string;
  hwNumber?: string;
  swNumber?: string;
  baseAddress?: number;
}): Promise<Uint8Array | null> {
  if (!isDesktopApp()) return null;
  const bytes = await invoke<number[]>('export_ols_project_cmd', {
    make: params?.make ?? null,
    model: params?.model ?? null,
    ecuName: params?.ecuName ?? null,
    hwNumber: params?.hwNumber ?? null,
    swNumber: params?.swNumber ?? null,
    baseAddress: params?.baseAddress ?? null,
  });
  return new Uint8Array(bytes);
}

export async function bridgeExportTuningReport(
  format: 'html' | 'markdown',
  options?: { baseLabel?: string; tunedLabel?: string; title?: string }
): Promise<string | null> {
  if (!isDesktopApp()) return null;
  return await invoke<string>('export_tuning_report_cmd', {
    format,
    baseLabel: options?.baseLabel ?? null,
    tunedLabel: options?.tunedLabel ?? null,
    title: options?.title ?? null,
  });
}
