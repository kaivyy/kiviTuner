import { isTauri } from '@tauri-apps/api/core';

export const APP_VERSION = '0.1.14';

/**
 * Checks whether the application is running inside a Tauri desktop container
 * without importing heavy domain/math modules into leaf UI or popup bundles.
 */
export function isDesktopApp(): boolean {
  try {
    return isTauri();
  } catch {
    return false;
  }
}

export function isMissingTauriHandlerError(err: unknown): boolean {
  const msg = err instanceof Error ? err.message : typeof err === 'string' ? err : String(err);
  return /\b(?:Command\s+\S+\s+not found|unknown command|unhandled(?:\s+command)?)\b/i.test(msg);
}
