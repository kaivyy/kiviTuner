import React, { useEffect, useRef, useState } from 'react';
import {
  bridgeWindowClose,
  bridgeWindowIsMaximized,
  bridgeWindowMinimize,
  bridgeWindowToggleMaximize,
  getWindowControlsVariant,
  subscribeWindowState,
  type WindowControlsVariant,
} from '../../lib/windowControlsBridge.ts';
import { formatShortcutCombo } from '../../lib/keyboardPlatform.ts';

export interface WindowTrafficLightsProps {
  onClose?: () => void;
  onMinimize?: () => void;
  onToggleMaximize?: (altKey: boolean) => void;
  isMaximized?: boolean;
  isMinimized?: boolean;
  closeLabel?: string;
  minimizeLabel?: string;
  maximizeLabel?: string;
  /** Override auto-detected OS layout ('windows' = pure right-side icons, 'macos' = left traffic lights). */
  variant?: WindowControlsVariant;
}

interface ControlDescriptor {
  key: 'close' | 'minimize' | 'maximize';
  label: string;
  title: string;
  onClick: (e: React.MouseEvent<HTMLButtonElement>) => void;
  dotClass?: string;
  winTextClass?: string;
  glyph: React.ReactNode;
}

/**
 * OS-adaptive window controls with enlarged hit targets and synchronized state:
 * - Windows: pure background-free vector icons (Minimize, Maximize/Restore, Close) on the right
 * - macOS & Linux: enlarged 13px Tahoe traffic lights inside 21x22px hit targets on the left
 */
export const WindowTrafficLights: React.FC<WindowTrafficLightsProps> = ({
  onClose,
  onMinimize,
  onToggleMaximize,
  isMaximized: controlledMaximized,
  isMinimized = false,
  closeLabel,
  minimizeLabel,
  maximizeLabel,
  variant,
}) => {
  const resolvedVariant = variant ?? getWindowControlsVariant();
  const isWindows = resolvedVariant === 'windows';
  const isNativeMaximize = !onToggleMaximize;

  const [focused, setFocused] = useState(
    () => (typeof document === 'undefined' ? true : document.hasFocus())
  );
  const [nativeMaximized, setNativeMaximized] = useState(false);
  const maximized = controlledMaximized ?? nativeMaximized;

  const isMountedRef = useRef(true);
  const syncRequestIdRef = useRef(0);

  useEffect(() => {
    isMountedRef.current = true;
    return () => {
      isMountedRef.current = false;
    };
  }, []);

  useEffect(() => {
    if (!isNativeMaximize) {
      setFocused(true);
      return;
    }
    let active = true;
    const syncMaximized = () => {
      const reqId = ++syncRequestIdRef.current;
      void bridgeWindowIsMaximized().then((state) => {
        if (active && reqId === syncRequestIdRef.current) {
          setNativeMaximized(state);
        }
      });
    };

    syncMaximized();
    const unsubscribe = subscribeWindowState((isFocused) => {
      if (!active) return;
      setFocused(isFocused);
      syncMaximized();
    });
    return () => {
      active = false;
      unsubscribe();
    };
  }, [isNativeMaximize]);

  const handleClose = (e: React.MouseEvent<HTMLButtonElement>) => {
    e.stopPropagation();
    if (onClose) {
      onClose();
    } else {
      void bridgeWindowClose();
    }
  };

  const handleMinimize = (e: React.MouseEvent<HTMLButtonElement>) => {
    e.stopPropagation();
    if (onMinimize) {
      onMinimize();
    } else {
      void bridgeWindowMinimize();
    }
  };

  const handleToggleMax = (e: React.MouseEvent<HTMLButtonElement>) => {
    e.stopPropagation();
    if (onToggleMaximize) {
      onToggleMaximize(e.altKey);
    } else {
      const reqId = ++syncRequestIdRef.current;
      void bridgeWindowToggleMaximize(e.altKey).then((nextState) => {
        if (isMountedRef.current && reqId === syncRequestIdRef.current) {
          setNativeMaximized(nextState);
        }
      });
    }
  };

  const effectiveCloseLabel = closeLabel ?? 'Close window';
  const effectiveMinLabel =
    minimizeLabel ?? (isMinimized ? 'Expand window' : 'Minimize window');
  const effectiveMaxLabel =
    maximizeLabel ?? (maximized ? 'Restore window' : 'Maximize window');
  const effectiveMaxTitle = onToggleMaximize
    ? effectiveMaxLabel
    : maximized
      ? `Restore window (${formatShortcutCombo('Alt+Click')} for Fullscreen)`
      : `Maximize window (${formatShortcutCombo('Alt+Click')} for Fullscreen)`;

  if (isWindows) {
    const winButtonBase =
      'flex h-8 w-8 items-center justify-center rounded border-0 bg-transparent hover:bg-transparent active:bg-transparent transition-colors duration-150 active:scale-90 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-kiviAccent';
    const neutralColor = focused
      ? 'text-kiviSecondary hover:text-kiviInk'
      : 'text-kiviMuted hover:text-kiviInk';
    const closeColor = focused
      ? 'text-kiviSecondary hover:text-kiviRed'
      : 'text-kiviMuted hover:text-kiviRed';

    const winControls: ControlDescriptor[] = [
      {
        key: 'minimize',
        label: effectiveMinLabel,
        title: effectiveMinLabel,
        onClick: handleMinimize,
        winTextClass: neutralColor,
        glyph: (
          <svg viewBox="0 0 12 12" fill="none" className="h-[13px] w-[13px]" aria-hidden="true">
            <path d="M2 6H10" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" />
          </svg>
        ),
      },
      {
        key: 'maximize',
        label: effectiveMaxLabel,
        title: effectiveMaxTitle,
        onClick: handleToggleMax,
        winTextClass: neutralColor,
        glyph: (
          <svg viewBox="0 0 12 12" fill="none" className="h-[13px] w-[13px]" aria-hidden="true">
            {maximized ? (
              <>
                <rect
                  x="1.75"
                  y="3.75"
                  width="6.5"
                  height="6.5"
                  rx="1"
                  stroke="currentColor"
                  strokeWidth="1.3"
                />
                <path
                  d="M3.75 3.75V2.75C3.75 2.2 4.2 1.75 4.75 1.75H9.25C9.8 1.75 10.25 2.2 10.25 2.75V7.25C10.25 7.8 9.8 8.25 9.25 8.25H8.25"
                  stroke="currentColor"
                  strokeWidth="1.3"
                  strokeLinecap="round"
                />
              </>
            ) : (
              <rect
                x="2.25"
                y="2.25"
                width="7.5"
                height="7.5"
                rx="1"
                stroke="currentColor"
                strokeWidth="1.35"
              />
            )}
          </svg>
        ),
      },
      {
        key: 'close',
        label: effectiveCloseLabel,
        title: effectiveCloseLabel,
        onClick: handleClose,
        winTextClass: closeColor,
        glyph: (
          <svg viewBox="0 0 12 12" fill="none" className="h-[13px] w-[13px]" aria-hidden="true">
            <path
              d="M2.5 2.5L9.5 9.5M9.5 2.5L2.5 9.5"
              stroke="currentColor"
              strokeWidth="1.45"
              strokeLinecap="round"
            />
          </svg>
        ),
      },
    ];

    return (
      <div
        className="relative z-20 flex shrink-0 items-center gap-0.5"
        role="group"
        aria-label="Window controls"
        data-window-controls-variant="windows"
        data-tauri-drag-region="false"
        onPointerDown={(e) => e.stopPropagation()}
        onMouseDown={(e) => e.stopPropagation()}
        onDoubleClick={(e) => e.stopPropagation()}
      >
        {winControls.map((ctrl) => (
          <button
            key={ctrl.key}
            type="button"
            data-window-control={ctrl.key}
            aria-label={ctrl.label}
            title={ctrl.title}
            onClick={ctrl.onClick}
            className={`${winButtonBase} ${ctrl.winTextClass}`}
          >
            {ctrl.glyph}
          </button>
        ))}
      </div>
    );
  }

  const macGlyphClass =
    'h-[8.5px] w-[8.5px] opacity-0 transition-opacity group-hover/lights:opacity-100 group-focus-within/lights:opacity-100';

  const macControls: ControlDescriptor[] = [
    {
      key: 'close',
      label: effectiveCloseLabel,
      title: effectiveCloseLabel,
      onClick: handleClose,
      dotClass: focused
        ? 'bg-[#FF5F57]'
        : 'bg-kiviMuted/35 group-hover/lights:bg-[#FF5F57]',
      glyph: (
        <svg viewBox="0 0 8 8" className={macGlyphClass} aria-hidden="true">
          <path
            d="M1.75 1.75L6.25 6.25M6.25 1.75L1.75 6.25"
            stroke="#4C0002"
            strokeWidth="1.25"
            strokeLinecap="round"
          />
        </svg>
      ),
    },
    {
      key: 'minimize',
      label: effectiveMinLabel,
      title: effectiveMinLabel,
      onClick: handleMinimize,
      dotClass: focused
        ? 'bg-[#FEBC2E]'
        : 'bg-kiviMuted/35 group-hover/lights:bg-[#FEBC2E]',
      glyph: (
        <svg viewBox="0 0 8 8" className={macGlyphClass} aria-hidden="true">
          <path
            d="M1.5 4H6.5"
            stroke="#5C3B00"
            strokeWidth="1.35"
            strokeLinecap="round"
          />
        </svg>
      ),
    },
    {
      key: 'maximize',
      label: effectiveMaxLabel,
      title: effectiveMaxTitle,
      onClick: handleToggleMax,
      dotClass: focused
        ? 'bg-[#28C840]'
        : 'bg-kiviMuted/35 group-hover/lights:bg-[#28C840]',
      glyph: (
        <svg viewBox="0 0 8 8" className={macGlyphClass} aria-hidden="true">
          {maximized ? (
            <path d="M4.2 1.4L4.2 3.8L6.6 3.8M3.8 6.6L3.8 4.2L1.4 4.2" fill="#004D0F" />
          ) : (
            <path d="M1.4 1.4L4.4 1.4L1.4 4.4ZM6.6 6.6L3.6 6.6L6.6 3.6Z" fill="#004D0F" />
          )}
        </svg>
      ),
    },
  ];

  return (
    <div
      className="group/lights relative z-20 flex shrink-0 items-center gap-0"
      role="group"
      aria-label="Window controls"
      data-window-controls-variant="macos"
      data-tauri-drag-region="false"
      onPointerDown={(e) => e.stopPropagation()}
      onMouseDown={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
    >
      {macControls.map((ctrl) => (
        <button
          key={ctrl.key}
          type="button"
          data-window-control={ctrl.key}
          aria-label={ctrl.label}
          title={ctrl.title}
          onClick={ctrl.onClick}
          className="group/btn flex h-[22px] w-[21px] items-center justify-center rounded-full border-0 bg-transparent p-0 focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-kiviAccent"
        >
          <span
            className={`flex h-[13px] w-[13px] items-center justify-center rounded-full shadow-[inset_0_1px_0_rgba(255,255,255,0.28)] transition-all duration-150 group-hover/btn:brightness-110 group-active/btn:scale-90 ${ctrl.dotClass}`}
          >
            {ctrl.glyph}
          </span>
        </button>
      ))}
    </div>
  );
};
