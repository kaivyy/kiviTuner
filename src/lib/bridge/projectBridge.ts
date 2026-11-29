import { invoke } from '@tauri-apps/api/core';
import { isDesktopApp } from './romBridge.ts';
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
}

export async function bridgeProjectCommitSnapshot(
  message: string
): Promise<ProjectSnapshotResult | null> {
  if (!isDesktopApp()) return null;
  return await invoke<ProjectSnapshotResult>('project_commit_snapshot', { message });
}

export async function bridgeProjectListSnapshots(): Promise<ProjectCommitSummary[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<ProjectCommitSummary[]>('project_list_snapshots');
}

export async function bridgeProjectCheckoutSnapshot(
  commitId: number
): Promise<ProjectCheckoutResult | null> {
  if (!isDesktopApp()) return null;
  return await invoke<ProjectCheckoutResult>('project_checkout_snapshot', { commitId });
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
