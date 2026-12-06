import { invoke } from '@tauri-apps/api/core';
import { isDesktopApp, isMissingTauriHandlerError } from './romBridge.ts';

export interface CrashReportRecord {
  schema_version: number;
  report_id: string;
  timestamp_ms: number;
  app_version: string;
  os: string;
  arch: string;
  message: string;
  location: string | null;
}

export interface CrashDiagnosticsSummary {
  app_version: string;
  os: string;
  arch: string;
  report_count: number;
  max_retained_reports: number;
  recent_reports: CrashReportRecord[];
}

export async function bridgeGetCrashDiagnosticsSummary(): Promise<CrashDiagnosticsSummary | null> {
  if (!isDesktopApp()) return null;
  try {
    return await invoke<CrashDiagnosticsSummary>('get_crash_diagnostics_summary_cmd');
  } catch (err) {
    if (isMissingTauriHandlerError(err)) return null;
    throw err instanceof Error ? err : new Error(String(err));
  }
}

export interface ProcessMemorySnapshot {
  rss_bytes: number;
  anon_bytes: number;
  vm_peak_bytes: number;
  fd_count: number | null;
  handle_count?: number | null;
  thread_count: number | null;
  platform: string;
  supported: boolean;
}

export async function bridgeGetProcessHealth(): Promise<ProcessMemorySnapshot | null> {
  if (!isDesktopApp()) return null;
  try {
    return await invoke<ProcessMemorySnapshot>('get_process_health_cmd');
  } catch (err) {
    if (isMissingTauriHandlerError(err)) return null;
    throw err instanceof Error ? err : new Error(String(err));
  }
}

export async function bridgeExportDiagnosticBundle(): Promise<string | null> {
  if (!isDesktopApp()) return null;
  try {
    return await invoke<string>('export_diagnostic_bundle_cmd');
  } catch (err) {
    if (isMissingTauriHandlerError(err)) return null;
    throw err instanceof Error ? err : new Error(String(err));
  }
}
