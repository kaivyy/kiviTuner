import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  countMaps,
  filterMapTree,
  groupMapsByCategory,
} from '../components/editor';
import { clampDockedPanelWidths } from '../components/layout/resizeModel';
import type { ActivityRailItemId } from '../components/workspace/activityRailModel';
import type { RightDockPanel } from '../components/workspace/rightDockModel';
import { useAnimatedPresence } from './useAnimatedPresence';
import { useMapStore } from '../stores/useMapStore';
import type { MapDef } from '../types/kivi';
import type { LayoutPreset } from '../App';

export const EXPLORER_DEFAULT_W = 264;
export const EXPLORER_MIN_W = 180;
export const EXPLORER_MAX_W = 520;
export const EXPLORER_COLLAPSE_THRESHOLD = 140;

export const RIGHT_DOCK_DEFAULT_W = 280;
export const RIGHT_DOCK_MIN_W = 220;
export const RIGHT_DOCK_MAX_W = 480;
export const RIGHT_DOCK_COLLAPSE_THRESHOLD = 160;

export function useAppDockLayout(
  maps: MapDef[],
  mapFilter: string,
  explorerModeOverride?: 'simple' | 'advanced'
) {
  const storeExplorerMode = useMapStore((s) => s.explorerMode);
  const explorerMode = explorerModeOverride ?? storeExplorerMode;
  const workspaceRowRef = useRef<HTMLDivElement | null>(null);
  const explorerOriginXRef = useRef<number>(44);
  const rightDockOriginXRef = useRef<number>(1440);
  const explorerCollapseRef = useRef<boolean>(false);
  const rightDockCollapseRef = useRef<boolean>(false);

  const [explorerWidth, setExplorerWidth] = useState<number>(EXPLORER_DEFAULT_W);
  const [isResizingExplorer, setIsResizingExplorer] = useState<boolean>(false);
  const [explorerCollapsePreview, setExplorerCollapsePreview] = useState<boolean>(false);

  const [rightDockWidth, setRightDockWidth] = useState<number>(RIGHT_DOCK_DEFAULT_W);
  const [isResizingRightDock, setIsResizingRightDock] = useState<boolean>(false);
  const [rightDockCollapsePreview, setRightDockCollapsePreview] = useState<boolean>(false);

  const [layoutPreset, setLayoutPreset] = useState<LayoutPreset>('standard');
  const [showMapTree, setShowMapTree] = useState<boolean>(() =>
    typeof window !== 'undefined' ? window.innerWidth >= 1024 : true
  );
  const [activeRightPanel, setActiveRightPanel] = useState<RightDockPanel | null>(() =>
    typeof window !== 'undefined' && window.innerWidth >= 1400 ? 'inspector' : null
  );
  const [lastRightPanel, setLastRightPanel] = useState<RightDockPanel>('inspector');
  const [wasRightPanelSwapped, setWasRightPanelSwapped] = useState<boolean>(false);
  const activeRightPanelRef = useRef<RightDockPanel | null>(activeRightPanel);
  activeRightPanelRef.current = activeRightPanel;

  const setRightPanel = useCallback((next: RightDockPanel | null) => {
    const prev = activeRightPanelRef.current;
    if (prev === next) return;
    activeRightPanelRef.current = next;
    if (next !== null) {
      setLastRightPanel(next);
      setWasRightPanelSwapped(prev !== null && prev !== next);
    } else {
      setWasRightPanelSwapped(false);
    }
    setActiveRightPanel(next);
  }, []);

  const showInspector = activeRightPanel === 'inspector';
  const isScannerDrawerOpen = activeRightPanel === 'scanner';
  const [focusedRailItem, setFocusedRailItem] = useState<ActivityRailItemId | null>(null);

  const [viewportWidth, setViewportWidth] = useState<number>(() =>
    typeof window !== 'undefined' ? window.innerWidth : 1440
  );
  const [isViewportResizing, setIsViewportResizing] = useState<boolean>(false);
  const viewportResizeTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null);

  useEffect(() => {
    if (typeof window === 'undefined') return;
    let wasWide = window.innerWidth >= 1024;
    const onResize = () => {
      const nextW = window.innerWidth;
      setViewportWidth(nextW);
      setIsViewportResizing(true);
      if (viewportResizeTimerRef.current) clearTimeout(viewportResizeTimerRef.current);
      viewportResizeTimerRef.current = setTimeout(() => setIsViewportResizing(false), 180);

      const isWide = nextW >= 1024;
      if (wasWide && !isWide) {
        setShowMapTree(false);
        setRightPanel(null);
        setFocusedRailItem((cur) =>
          cur === 'maps' || cur === 'scanner' || cur === 'inspector' ? null : cur
        );
      } else if (!wasWide && isWide) {
        setShowMapTree(true);
      }
      wasWide = isWide;
    };
    window.addEventListener('resize', onResize);
    return () => {
      window.removeEventListener('resize', onResize);
      if (viewportResizeTimerRef.current) clearTimeout(viewportResizeTimerRef.current);
    };
  }, [setRightPanel]);

  const groupedMaps = useMemo(() => groupMapsByCategory(maps), [maps]);
  const mapTree = useMemo(
    () => filterMapTree(groupedMaps, mapFilter, explorerMode),
    [groupedMaps, mapFilter, explorerMode]
  );
  const totalMaps = useMemo(() => countMaps(groupedMaps), [groupedMaps]);

  const presenceExitMs = isViewportResizing ? 0 : 120;
  const mapTreePresence = useAnimatedPresence(showMapTree, presenceExitMs);
  const rightDockPresence = useAnimatedPresence(activeRightPanel !== null, presenceExitMs);
  const drawerBackdropPresence = useAnimatedPresence(
    showMapTree || activeRightPanel !== null,
    presenceExitMs
  );

  const clampedPanels = useMemo(
    () =>
      clampDockedPanelWidths({
        viewportWidth,
        railWidth: 44,
        minMainWidth: 360,
        explorerOpen: showMapTree && mapTreePresence.mounted,
        explorerWidth,
        explorerMin: EXPLORER_MIN_W,
        explorerMax: EXPLORER_MAX_W,
        explorerResizing: isResizingExplorer,
        rightOpen: activeRightPanel !== null && rightDockPresence.mounted,
        rightWidth: rightDockWidth,
        rightMin: RIGHT_DOCK_MIN_W,
        rightMax: RIGHT_DOCK_MAX_W,
        rightResizing: isResizingRightDock,
      }),
    [
      viewportWidth,
      showMapTree,
      mapTreePresence.mounted,
      explorerWidth,
      isResizingExplorer,
      activeRightPanel,
      rightDockPresence.mounted,
      rightDockWidth,
      isResizingRightDock,
    ]
  );

  useEffect(() => {
    if (!mapTreePresence.mounted || (showMapTree && !isResizingExplorer)) {
      setExplorerCollapsePreview(false);
      setExplorerWidth((w) => (w < EXPLORER_MIN_W ? EXPLORER_DEFAULT_W : w));
    }
  }, [mapTreePresence.mounted, showMapTree, isResizingExplorer]);

  useEffect(() => {
    if (!rightDockPresence.mounted || (activeRightPanel !== null && !isResizingRightDock)) {
      setRightDockCollapsePreview(false);
      setRightDockWidth((w) => (w < RIGHT_DOCK_MIN_W ? RIGHT_DOCK_DEFAULT_W : w));
    }
  }, [rightDockPresence.mounted, activeRightPanel, isResizingRightDock]);

  return {
    EXPLORER_DEFAULT_W,
    EXPLORER_MIN_W,
    EXPLORER_COLLAPSE_THRESHOLD,
    RIGHT_DOCK_DEFAULT_W,
    RIGHT_DOCK_MIN_W,
    RIGHT_DOCK_COLLAPSE_THRESHOLD,
    workspaceRowRef,
    explorerOriginXRef,
    rightDockOriginXRef,
    explorerCollapseRef,
    rightDockCollapseRef,
    explorerWidth,
    setExplorerWidth,
    isResizingExplorer,
    setIsResizingExplorer,
    explorerCollapsePreview,
    setExplorerCollapsePreview,
    rightDockWidth,
    setRightDockWidth,
    isResizingRightDock,
    setIsResizingRightDock,
    rightDockCollapsePreview,
    setRightDockCollapsePreview,
    layoutPreset,
    setLayoutPreset,
    showMapTree,
    setShowMapTree,
    activeRightPanel,
    lastRightPanel,
    wasRightPanelSwapped,
    activeRightPanelRef,
    setRightPanel,
    showInspector,
    isScannerDrawerOpen,
    focusedRailItem,
    setFocusedRailItem,
    isViewportResizing,
    mapTree,
    totalMaps,
    mapTreePresence,
    rightDockPresence,
    drawerBackdropPresence,
    clampedPanels,
  };
}
