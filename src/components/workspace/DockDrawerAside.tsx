import React from 'react';
import type { PresenceState } from '../../hooks/useAnimatedPresence';
import type { RightDockAnimState } from './rightDockModel';

export type DockDrawerPhase = 'entering' | 'open' | 'closing';

export interface DockDrawerMotion {
  phase: DockDrawerPhase;
  instant: boolean;
  swapFadeClass: string;
}

/** Resolves continuous CSS drawer phase without stacking competing opacity animations. */
export function resolveDockDrawerMotion(
  animState: PresenceState | RightDockAnimState,
  isResizing: boolean,
  suppressAnimation: boolean
): DockDrawerMotion {
  const instant = Boolean(isResizing || suppressAnimation);
  const phase: DockDrawerPhase =
    animState === 'closing'
      ? 'closing'
      : animState === 'entering'
        ? 'entering'
        : 'open';
  const swapFadeClass = animState === 'swap' && !instant ? 'kivi-anim-fade-in' : '';
  return { phase, instant, swapFadeClass };
}

export interface DockDrawerAsideProps {
  side: 'left' | 'right';
  animState: PresenceState | RightDockAnimState;
  desktopWidth: number;
  isResizing: boolean;
  suppressAnimation: boolean;
  collapsePreview: boolean;
  mobileWidthClass: string;
  testId: string;
  ariaLabel?: string;
  children: React.ReactNode;
}

/**
 * Shared dock drawer shell for Map Explorer, Inspector, and ROM Discovery.
 * Slides cleanly off-screen on compact viewports (`< 1024px`) and glides width `0 <-> desktopWidth`
 * on desktop without reflowing inner drawer content or snapping on unmount.
 */
export const DockDrawerAside: React.FC<DockDrawerAsideProps> = ({
  side,
  animState,
  desktopWidth,
  isResizing,
  suppressAnimation,
  collapsePreview,
  mobileWidthClass,
  testId,
  ariaLabel,
  children,
}) => {
  const { phase, instant, swapFadeClass } = resolveDockDrawerMotion(
    animState,
    isResizing,
    suppressAnimation
  );
  const sidePositionClass =
    side === 'left'
      ? 'left-0 md:left-11 lg:left-auto lg:border-r'
      : 'right-0 lg:right-auto lg:border-l';

  return (
    <aside
      data-testid={testId}
      aria-label={ariaLabel}
      data-dock-side={side}
      data-dock-phase={phase}
      data-dock-instant={instant ? 'true' : 'false'}
      style={{ '--kivi-panel-w': `${desktopWidth}px` } as React.CSSProperties}
      className={`kivi-dock-drawer absolute inset-y-0 z-40 flex flex-col overflow-hidden rounded-none kivi-panel-surface bg-kiviSurface lg:static lg:inset-y-auto lg:z-auto lg:shrink-0 lg:shadow-none lg:border-kiviBorder/60 ${mobileWidthClass} ${sidePositionClass}`}
    >
      <div
        className={`kivi-dock-drawer-inner flex min-h-0 flex-1 flex-col ${
          collapsePreview ? 'opacity-55' : 'opacity-100'
        } ${instant ? '' : 'transition-opacity duration-150'} ${swapFadeClass}`}
      >
        {children}
      </div>
    </aside>
  );
};
