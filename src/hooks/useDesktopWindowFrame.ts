import { useEffect, useState } from 'react';
import { bridgeWindowIsMaximized, subscribeWindowState } from '../lib/windowControlsBridge';

export function isWindowsDesktopAgent(): boolean {
  return typeof navigator !== 'undefined' && /Windows/i.test(navigator.userAgent);
}

/**
 * Computes outer rounded corner classes for undecorated desktop windows.
 * Windows 11 DWM clips undecorated HWNDs to an 8px radius (DWMWCP_ROUND),
 * so using rounded-lg (8px) on Windows prevents exposing white HTML/WebView2
 * backdrop slivers between 8px DWM and 16px CSS corners.
 */
export function getDesktopWindowCornerClass(rounded: boolean): string {
  if (!rounded) return '';
  return isWindowsDesktopAgent()
    ? 'rounded-lg border border-kiviBorder/80'
    : 'rounded-2xl border border-kiviBorder/80';
}

/**
 * Tracks whether an undecorated desktop Tauri window should render outer
 * rounded window corners (disabled while maximized/fullscreen or in browser).
 */
export function useDesktopWindowFrame(enabled: boolean): boolean {
  const [isMaximized, setIsMaximized] = useState(false);

  if (typeof document !== 'undefined') {
    if (enabled) {
      document.documentElement.dataset.kiviDesktop = 'true';
    }
  }

  useEffect(() => {
    if (typeof document !== 'undefined') {
      if (enabled) {
        document.documentElement.dataset.kiviDesktop = 'true';
      } else {
        delete document.documentElement.dataset.kiviDesktop;
      }
    }
    if (!enabled) {
      setIsMaximized(false);
      return;
    }

    let cancelled = false;
    const sync = () => {
      void bridgeWindowIsMaximized().then((max) => {
        if (!cancelled) setIsMaximized(max);
      });
    };

    sync();
    const unsubState = subscribeWindowState(() => sync());
    const onResize = () => sync();
    if (typeof window !== 'undefined') {
      window.addEventListener('resize', onResize);
    }

    return () => {
      cancelled = true;
      unsubState();
      if (typeof window !== 'undefined') {
        window.removeEventListener('resize', onResize);
      }
    };
  }, [enabled]);

  return enabled && !isMaximized;
}
