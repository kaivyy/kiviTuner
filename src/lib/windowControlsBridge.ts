import { invoke } from '@tauri-apps/api/core';
import { getCurrentWindow } from '@tauri-apps/api/window';
import {
  isMacOS,
  isWindowsOS,
  type PlatformNavigatorDeps,
} from './keyboardPlatform.ts';
import { isDesktopApp } from './tauriRuntime.ts';

export const TOOL_WINDOW_IDS = [
  'telemetry',
  'flash',
  'toolkit',
  'catalogue',
  'diff',
  'workbench',
  'autotune',
  'guide',
  'shortcuts',
  'about',
  'updater',
  'map-props',
] as const;

export type ToolWindowId = (typeof TOOL_WINDOW_IDS)[number];

export interface StandaloneTabParams {
  tabId: string;
  kind: string;
  title: string;
  mapId?: string;
}

export interface OpenToolWindowOptions {
  toolId: ToolWindowId;
  title: string;
  width: number;
  height: number;
  minWidth: number;
  minHeight: number;
  alwaysOnTop?: boolean;
}

export interface DesktopWindowLike {
  close: () => Promise<void>;
  minimize: () => Promise<void>;
  toggleMaximize: () => Promise<void>;
  isMaximized: () => Promise<boolean>;
  isFullscreen: () => Promise<boolean>;
  setFullscreen: (fullscreen: boolean) => Promise<void>;
  startDragging: () => Promise<void>;
}

export interface WindowControlsDeps {
  isDesktop?: () => boolean;
  getWindow?: () => DesktopWindowLike;
  invokeFn?: typeof invoke;
}

function defaultIsDesktop(deps?: WindowControlsDeps): boolean {
  try {
    return (deps?.isDesktop ?? isDesktopApp)();
  } catch {
    return false;
  }
}

export type WindowControlsVariant = 'macos' | 'windows';

/**
 * Resolves native window-control styling & placement per OS:
 * Windows uses pure vector icons on the right; macOS and Linux use traffic lights on the left.
 */
export function getWindowControlsVariant(
  deps?: PlatformNavigatorDeps
): WindowControlsVariant {
  return isWindowsOS(deps) ? 'windows' : 'macos';
}

/** Returns `true` only when running inside the Tauri macOS desktop runtime. */
export function isMacDesktop(
  deps?: WindowControlsDeps & PlatformNavigatorDeps
): boolean {
  return defaultIsDesktop(deps) && isMacOS(deps);
}

function desktopWindow(deps?: WindowControlsDeps): DesktopWindowLike {
  return (deps?.getWindow ?? getCurrentWindow)();
}

/** Extracts a validated `?window=<id>` tool window identifier from URL search query. */
export function getStandaloneWindowId(search?: string): ToolWindowId | null {
  const rawSearch =
    search !== undefined
      ? search
      : typeof window !== 'undefined'
        ? window.location.search
        : '';
  if (!rawSearch) return null;
  const params = new URLSearchParams(rawSearch.startsWith('?') ? rawSearch : `?${rawSearch}`);
  const value = params.get('window');
  if (!value) return null;
  return (TOOL_WINDOW_IDS as readonly string[]).includes(value) ? (value as ToolWindowId) : null;
}

/** Extracts validated `?window=tab&tabId=...` parameters when running in a popped-out tab window. */
export function getStandaloneTabParams(search?: string): StandaloneTabParams | null {
  const rawSearch =
    search !== undefined
      ? search
      : typeof window !== 'undefined'
        ? window.location.search
        : '';
  if (!rawSearch) return null;
  const params = new URLSearchParams(rawSearch.startsWith('?') ? rawSearch : `?${rawSearch}`);
  if (params.get('window') !== 'tab') return null;
  const tabId = params.get('tabId')?.trim();
  const kind = params.get('kind')?.trim();
  const title = params.get('title')?.trim() || 'kiviTuner Workspace';
  const mapId = params.get('mapId')?.trim() || undefined;
  if (!tabId || !kind) return null;
  return { tabId, kind, title, mapId };
}

/** Spawns or focuses a frameless secondary desktop window for a detached studio tab. */
export async function bridgeOpenWorkspaceTabWindow(
  opts: StandaloneTabParams & { width?: number; height?: number },
  deps?: WindowControlsDeps
): Promise<boolean> {
  if (!defaultIsDesktop(deps)) return false;
  try {
    const call = deps?.invokeFn ?? invoke;
    await call<string>('open_workspace_tab_window', {
      spec: {
        tab_id: opts.tabId,
        kind: opts.kind,
        title: opts.title,
        map_id: opts.mapId ?? null,
        width: opts.width ?? null,
        height: opts.height ?? null,
      },
    });
    return true;
  } catch (err) {
    console.warn('open_workspace_tab_window IPC error:', err);
    return false;
  }
}

/** Spawns or focuses a frameless separate Tauri desktop window; returns `false` in browsers. */
export async function bridgeOpenToolWindow(
  opts: OpenToolWindowOptions,
  deps?: WindowControlsDeps
): Promise<boolean> {
  if (!defaultIsDesktop(deps)) return false;
  try {
    const call = deps?.invokeFn ?? invoke;
    await call<string>('open_tool_window', {
      spec: {
        tool_id: opts.toolId,
        title: opts.title,
        width: opts.width,
        height: opts.height,
        min_width: opts.minWidth,
        min_height: opts.minHeight,
        always_on_top: opts.alwaysOnTop ?? false,
      },
    });
    return true;
  } catch (err) {
    console.warn('open_tool_window IPC error:', err);
    return false;
  }
}

/** Toggles OS always-on-top pinning for the current Tauri desktop window. */
export async function bridgeSetWindowAlwaysOnTop(
  alwaysOnTop: boolean,
  deps?: WindowControlsDeps
): Promise<boolean> {
  if (!defaultIsDesktop(deps)) return false;
  try {
    const call = deps?.invokeFn ?? invoke;
    return await call<boolean>('set_current_window_always_on_top', {
      alwaysOnTop,
    });
  } catch (err) {
    console.warn('set_current_window_always_on_top IPC error:', err);
    return false;
  }
}

export async function bridgeWindowClose(deps?: WindowControlsDeps): Promise<boolean> {
  if (defaultIsDesktop(deps)) {
    try {
      await desktopWindow(deps).close();
      return true;
    } catch {
      return false;
    }
  }
  if (typeof window !== 'undefined' && typeof window.close === 'function') {
    try {
      window.close();
      return true;
    } catch {
      return false;
    }
  }
  return false;
}

export async function bridgeWindowMinimize(deps?: WindowControlsDeps): Promise<boolean> {
  if (defaultIsDesktop(deps)) {
    try {
      await desktopWindow(deps).minimize();
      return true;
    } catch {
      return false;
    }
  }
  if (
    typeof document !== 'undefined' &&
    document.fullscreenElement &&
    typeof document.exitFullscreen === 'function'
  ) {
    try {
      await document.exitFullscreen();
      return true;
    } catch {
      return false;
    }
  }
  return false;
}

export async function bridgeWindowToggleMaximize(
  fullscreen = false,
  deps?: WindowControlsDeps
): Promise<boolean> {
  if (defaultIsDesktop(deps)) {
    try {
      const win = desktopWindow(deps);
      if (fullscreen) {
        const nextFs = !(await win.isFullscreen());
        await win.setFullscreen(nextFs);
        return nextFs;
      }
      if (await win.isFullscreen()) {
        await win.setFullscreen(false);
        return false;
      }
      await win.toggleMaximize();
      return (await win.isMaximized()) || (await win.isFullscreen());
    } catch {
      return false;
    }
  }
  if (typeof document !== 'undefined' && document.documentElement) {
    try {
      if (document.fullscreenElement && typeof document.exitFullscreen === 'function') {
        await document.exitFullscreen();
        return false;
      }
      if (typeof document.documentElement.requestFullscreen === 'function') {
        await document.documentElement.requestFullscreen();
        return true;
      }
    } catch {
      return Boolean(document.fullscreenElement);
    }
  }
  return false;
}

export async function bridgeWindowIsMaximized(deps?: WindowControlsDeps): Promise<boolean> {
  if (defaultIsDesktop(deps)) {
    try {
      const win = desktopWindow(deps);
      return (await win.isMaximized()) || (await win.isFullscreen());
    } catch {
      return false;
    }
  }
  if (typeof document !== 'undefined') {
    return Boolean(document.fullscreenElement);
  }
  return false;
}

export async function bridgeWindowStartDragging(deps?: WindowControlsDeps): Promise<boolean> {
  if (defaultIsDesktop(deps)) {
    try {
      await desktopWindow(deps).startDragging();
      return true;
    } catch {
      return false;
    }
  }
  return false;
}

const windowStateListeners = new Set<(focused: boolean) => void>();
let windowStateTeardown: (() => void) | null = null;
let windowStateEpoch = 0;

function ensureWindowStateSubscription(): () => void {
  if (typeof window === 'undefined' || typeof document === 'undefined') {
    return () => {};
  }
  const epoch = ++windowStateEpoch;
  let rafId: number | null = null;
  let microtaskQueued = false;
  let unlistenResized: (() => void) | null = null;
  let unlistenFocus: (() => void) | null = null;

  const deliver = (focused: boolean) => {
    if (epoch !== windowStateEpoch || windowStateListeners.size === 0) return;
    for (const listener of Array.from(windowStateListeners)) {
      listener(focused);
    }
  };

  const flushLayout = () => {
    rafId = null;
    microtaskQueued = false;
    deliver(typeof document.hasFocus === 'function' ? document.hasFocus() : true);
  };

  const scheduleLayoutNotify = () => {
    if (rafId !== null || microtaskQueued) return;
    if (typeof window.requestAnimationFrame === 'function') {
      rafId = window.requestAnimationFrame(flushLayout);
    } else {
      microtaskQueued = true;
      queueMicrotask(flushLayout);
    }
  };

  const onFocus = () => deliver(true);
  const onBlur = () => deliver(false);

  window.addEventListener('focus', onFocus);
  window.addEventListener('blur', onBlur);
  window.addEventListener('resize', scheduleLayoutNotify);
  document.addEventListener('fullscreenchange', scheduleLayoutNotify);
  document.addEventListener('visibilitychange', scheduleLayoutNotify);

  if (defaultIsDesktop()) {
    try {
      const win = getCurrentWindow();
      void win
        .onResized(() => {
          if (epoch === windowStateEpoch) scheduleLayoutNotify();
        })
        .then((unsub) => {
          if (epoch !== windowStateEpoch) {
            unsub();
          } else {
            unlistenResized = unsub;
          }
        })
        .catch(() => {});
      void win
        .onFocusChanged(({ payload }) => {
          if (epoch === windowStateEpoch) deliver(Boolean(payload));
        })
        .then((unsub) => {
          if (epoch !== windowStateEpoch) {
            unsub();
          } else {
            unlistenFocus = unsub;
          }
        })
        .catch(() => {});
    } catch {
      // Ignore outside an initialized Tauri window context.
    }
  }

  return () => {
    windowStateEpoch += 1;
    if (rafId !== null && typeof window.cancelAnimationFrame === 'function') {
      window.cancelAnimationFrame(rafId);
      rafId = null;
    }
    window.removeEventListener('focus', onFocus);
    window.removeEventListener('blur', onBlur);
    window.removeEventListener('resize', scheduleLayoutNotify);
    document.removeEventListener('fullscreenchange', scheduleLayoutNotify);
    document.removeEventListener('visibilitychange', scheduleLayoutNotify);
    if (unlistenResized) {
      unlistenResized();
      unlistenResized = null;
    }
    if (unlistenFocus) {
      unlistenFocus();
      unlistenFocus = null;
    }
  };
}

export function subscribeWindowState(onChange: (focused: boolean) => void): () => void {
  if (typeof window === 'undefined' || typeof document === 'undefined') {
    return () => {};
  }
  windowStateListeners.add(onChange);
  if (!windowStateTeardown) {
    windowStateTeardown = ensureWindowStateSubscription();
  }
  return () => {
    windowStateListeners.delete(onChange);
    if (windowStateListeners.size === 0 && windowStateTeardown) {
      windowStateTeardown();
      windowStateTeardown = null;
    }
  };
}
