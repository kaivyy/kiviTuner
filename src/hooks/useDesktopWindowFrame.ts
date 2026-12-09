import { useEffect, useState } from 'react';
import { isWindowsOS } from '../lib/keyboardPlatform';
import { bridgeWindowIsMaximized, subscribeWindowState } from '../lib/windowControlsBridge';

/**
 * Computes outer rounded corner classes for undecorated desktop windows.
 * Windows 11 DWM clips undecorated HWNDs to an 8px radius (DWMWCP_ROUND),
 * so using rounded-lg (8px) on Windows prevents exposing white HTML/WebView2
 * backdrop slivers between 8px DWM and 16px CSS corners.
 */
export function getDesktopWindowCornerClass(rounded: boolean): string {
  if (!rounded) return '';
  return isWindowsOS()
    ? 'rounded-lg border border-kiviBorder/80'
    : 'rounded-2xl border border-kiviBorder/80';
}

/**
 * Tracks whether an undecorated desktop Tauri window should render outer
 * rounded window corners (disabled while maximized/fullscreen or in browser).
 */
export function useDesktopWindowFrame(enabled: boolean): boolean {
  const [isMaximized, setIsMaximized] = useState(false);

  useEffect(() => {
    if (!enabled) {
      setIsMaximized(false);
      return;
    }
    if (typeof document !== 'undefined') {
      document.documentElement.dataset.kiviDesktop = 'true';
    }

    let cancelled = false;
    let reqId = 0;
    const sync = () => {
      const id = ++reqId;
      void bridgeWindowIsMaximized().then((max) => {
        if (!cancelled && id === reqId) setIsMaximized(max);
      });
    };

    sync();
    const unsubState = subscribeWindowState(() => sync());

    return () => {
      cancelled = true;
      unsubState();
    };
  }, [enabled]);

  return enabled && !isMaximized;
}
