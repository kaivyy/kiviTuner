import { useEffect, useState } from 'react';
import { bridgeWindowIsMaximized, subscribeWindowState } from '../lib/windowControlsBridge';

/**
 * Tracks whether an undecorated desktop Tauri window should render outer
 * full-rounded window corners (disabled while maximized/fullscreen or in browser).
 */
export function useDesktopWindowFrame(enabled: boolean): boolean {
  const [isMaximized, setIsMaximized] = useState(false);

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
