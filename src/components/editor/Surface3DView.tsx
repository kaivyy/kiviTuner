import React, { useState, useEffect, useRef, useCallback, useMemo } from 'react';
import { Box } from 'lucide-react';
import type { SelectionRange } from './HeatmapTable';
import { Surface3DOverlayHud } from './surface3d/Surface3DOverlayHud';
import {
  renderSurface3DBaseCanvas,
  renderSurface3DOverlayCanvas,
  type CameraPresetKey,
  type SurfaceRenderMode,
} from './surface3d/surface3dCanvasRenderer';
import {
  CAMERA_PRESETS,
  buildQuads,
  calculateAutoYScaling,
  calculateMatrixCenter,
  computeVertexDragDelta,
  findClosestCell,
  findClosestCellFromProjected,
  getMatrixExtremes,
  getPaletteColor,
  normalizeMatrixFor3D,
  resolve3DStepAction,
  shouldAutoFitSurfaceCamera,
  type CameraState,
  type Point3D,
  type ProjectedVertexBuffers,
  Surface3DScratchPool,
  type SurfacePalette,
} from '../../lib/surface3d';
import {
  BoundedEffectCache,
  shrinkCanvasBackingStore,
  subscribeVisibilityAndDpr,
} from '../../lib/canvasLifecycle';
import { adjustSelection, scaleSelection } from '../../lib/interpolation';
import { evaluateSpring, prefersReducedMotion } from '../../lib/motion';
import { resolveWritableSyncPeers } from '../../lib/xdfParser';
import { useCorrelationStore } from '../../stores/useCorrelationStore';
import { useMapStore } from '../../stores/useMapStore';
import { useThemeStore } from '../../stores/useThemeStore';
import { resolveCorrelatedCell, type CellCoordinate } from '../../lib/crosshairModel';
import { HeatmapSyncConfirmBanner } from './heatmap/HeatmapTableExtras';
import { observeWriteOutcome, type HeatmapWriteOutcome } from './heatmap/useHeatmapActions';
import { formatWriteErrorMessage } from './scalarFlagModel';

const DEFAULT_SURFACE3D_WRITE_ERROR = 'Operation was rejected and did not modify the ROM';

interface CachedSurfaceCamera {
  camera: CameraState;
  activePreset: CameraPresetKey | null;
  elevationMultiplier: number;
  renderMode: SurfaceRenderMode;
}

const SURFACE_CAMERA_CACHE_MAX = 32;
const surfaceCameraCache = new Map<string, CachedSurfaceCamera>();

function setCachedSurfaceCamera(key: string, val: CachedSurfaceCamera): void {
  if (surfaceCameraCache.size >= SURFACE_CAMERA_CACHE_MAX && !surfaceCameraCache.has(key)) {
    const oldest = surfaceCameraCache.keys().next().value;
    if (oldest !== undefined) surfaceCameraCache.delete(oldest);
  }
  surfaceCameraCache.set(key, val);
}

export interface Surface3DViewProps {
  title?: string;
  tableId?: string;
  tableUniqueId?: string | null;
  correlatedCell?: CellCoordinate | null;
  matrix: number[][];
  engineeringMatrix?: Array<Array<number | null>> | null;
  baseMatrix?: number[][];
  rawMatrix?: number[][] | null;
  xLabels?: (string | number)[];
  yLabels?: (string | number)[];
  xAxisName?: string;
  yAxisName?: string;
  unit?: string;
  decimals?: number;
  selectedRange?: SelectionRange | null;
  onSelectCell?: (r: number, c: number) => void;
  onChangeMatrix?: (newMatrix: number[][]) => Promise<boolean | void> | boolean | void;
  onPatchCells?: (
    edits: Array<{ row: number; col: number; value: number }>,
    label?: string
  ) => Promise<boolean | void> | boolean | void;
  palette?: 'classic' | 'thermal' | 'spectrum' | 'monochrome';
  readOnly?: boolean;
  conversionError?: string | null;
  diagnosticNotice?: string | null;
  headerActions?: React.ReactNode;
}

export const Surface3DView: React.FC<Surface3DViewProps> = React.memo(({
  title,
  tableId,
  tableUniqueId = null,
  correlatedCell: propCorrelatedCell,
  matrix,
  engineeringMatrix = null,
  baseMatrix,
  rawMatrix: _rawMatrix = null,
  xLabels,
  yLabels,
  xAxisName = 'X',
  yAxisName = 'Y',
  unit = 'Raw',
  decimals = 1,
  selectedRange,
  onSelectCell,
  onChangeMatrix,
  onPatchCells,
  palette: initialPalette = 'classic',
  readOnly = false,
  conversionError = null,
  diagnosticNotice = null,
  headerActions,
}) => {
  const effectiveReadOnly = Boolean(readOnly || conversionError);
  const cacheKey = tableId ?? '__default__';
  const initialCached = surfaceCameraCache.get(cacheKey);
  const canvasHostRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const overlayCanvasRef = useRef<HTMLCanvasElement>(null);
  const projectedGridRef = useRef<ProjectedVertexBuffers | null>(null);
  const scratchPoolRef = useRef<Surface3DScratchPool | null>(null);
  const baseCacheRef = useRef<BoundedEffectCache | null>(null);
  const [visibilityTick, setVisibilityTick] = useState(0);
  const canvasRectRef = useRef<{ left: number; top: number; width: number; height: number } | null>(
    null
  );
  const hoverRafRef = useRef<number | null>(null);
  const pendingPointerRef = useRef<{ x: number; y: number } | null>(null);
  const hasMeasuredRef = useRef(false);
  const hasRealLayoutRef = useRef(false);
  const userInteractedRef = useRef(Boolean(initialCached));
  const theme = useThemeStore((s) => s.theme);
  const activeDocId = useMapStore((s) => s.activeDocId);
  const xdfSyncGroups = useMapStore((s) => s.xdfSyncGroups);
  const workspaceMaps = useMapStore((s) => s.maps);
  const promptBeforeSyncGroup = useMapStore((s) => s.promptBeforeSyncGroup);
  const setPromptBeforeSyncGroup = useMapStore((s) => s.setPromptBeforeSyncGroup);

  const [dragPreview, setDragPreview] = useState<{
    anchor: { r: number; c: number };
    delta: number;
    targets: Array<{ r: number; c: number; origVal: number }>;
  } | null>(null);
  const [panMode, setPanMode] = useState<boolean>(false);
  const [vertexDragMode, setVertexDragMode] = useState<boolean>(false);

  const displayMatrix = useMemo(() => {
    if (!dragPreview) return matrix;
    const next = matrix.map((r) => [...r]);
    for (const t of dragPreview.targets) {
      if (next[t.r]?.[t.c] !== undefined) {
        next[t.r][t.c] = t.origVal + dragPreview.delta;
      }
    }
    return next;
  }, [matrix, dragPreview]);

  const normalized = useMemo(() => normalizeMatrixFor3D(displayMatrix), [displayMatrix]);
  const normalizedBase = useMemo(
    () => (baseMatrix ? normalizeMatrixFor3D(baseMatrix) : null),
    [baseMatrix]
  );

  const renderMatrix = normalized.matrix;
  const renderBaseMatrix =
    normalizedBase && normalizedBase.matrix.length >= 2 ? normalizedBase.matrix : undefined;

  const origRows = displayMatrix?.length ?? 0;
  const origCols = displayMatrix?.[0]?.length ?? 0;
  const numRows = renderMatrix.length;
  const numCols = renderMatrix[0]?.length ?? 0;

  const syncPeerInfo = useMemo(
    () =>
      resolveWritableSyncPeers(
        xdfSyncGroups,
        workspaceMaps,
        tableId,
        tableUniqueId,
        origRows,
        origCols
      ),
    [xdfSyncGroups, workspaceMaps, tableId, tableUniqueId, origRows, origCols]
  );
  const isMountedRef = useRef(true);
  const writeOpSeqRef = useRef(0);
  const [syncConfirmed, setSyncConfirmed] = useState(false);
  const [pendingSyncAction, setPendingSyncAction] = useState<(() => void) | null>(null);
  const [writeError, setWriteError] = useState<string | null>(null);

  useEffect(() => {
    isMountedRef.current = true;
    return () => {
      isMountedRef.current = false;
      writeOpSeqRef.current += 1;
    };
  }, []);

  useEffect(() => {
    writeOpSeqRef.current += 1;
    setSyncConfirmed(false);
    setPendingSyncAction(null);
    setWriteError(null);
    setDragPreview(null);
  }, [tableId, activeDocId]);

  const runObservedSurfaceWrite = useCallback((fn: () => HeatmapWriteOutcome) => {
    const seq = ++writeOpSeqRef.current;
    setWriteError(null);
    let outcome: HeatmapWriteOutcome;
    try {
      outcome = fn();
    } catch (err) {
      console.error('Surface3D operation failed:', err);
      if (isMountedRef.current && seq === writeOpSeqRef.current) {
        setWriteError(formatWriteErrorMessage(err, DEFAULT_SURFACE3D_WRITE_ERROR));
      }
      return;
    }
    observeWriteOutcome(
      outcome,
      () => {
        if (!isMountedRef.current || seq !== writeOpSeqRef.current) return;
        setWriteError(null);
      },
      (msg, rawErr) => {
        if (!isMountedRef.current || seq !== writeOpSeqRef.current) return;
        console.error('Surface3D operation failed:', rawErr ?? msg);
        setWriteError(
          rawErr !== undefined
            ? formatWriteErrorMessage(rawErr, DEFAULT_SURFACE3D_WRITE_ERROR)
            : msg
        );
      }
    );
  }, []);

  const runWithSyncConfirmation = useCallback(
    (fn: () => void) => {
      if (effectiveReadOnly) return;
      if (syncPeerInfo.count > 0 && promptBeforeSyncGroup && !syncConfirmed) {
        setPendingSyncAction(() => fn);
        return;
      }
      fn();
    },
    [effectiveReadOnly, syncPeerInfo.count, promptBeforeSyncGroup, syncConfirmed]
  );

  // Map axis labels cleanly when 1D column curves are transposed into 2xN ribbons.
  const effectiveXLabels = useMemo(() => {
    if (normalized.transpose1D) return yLabels;
    return xLabels;
  }, [normalized.transpose1D, xLabels, yLabels]);

  const effectiveYLabels = useMemo(() => {
    if (normalized.is1DRibbon) return ['0', '1'];
    return yLabels;
  }, [normalized.is1DRibbon, yLabels]);

  const effectiveXAxisName = normalized.transpose1D ? yAxisName : xAxisName;
  const effectiveYAxisName = normalized.is1DRibbon ? '' : yAxisName;

  const activeCorrelation = useCorrelationStore((s) => s.activeCorrelation);
  const targetTableId = useCorrelationStore((s) => s.targetTableId);

  const activeCorrelatedCell: CellCoordinate | null = useMemo(() => {
    if (propCorrelatedCell !== undefined) {
      if (
        propCorrelatedCell &&
        propCorrelatedCell.r >= 0 &&
        propCorrelatedCell.r < origRows &&
        propCorrelatedCell.c >= 0 &&
        propCorrelatedCell.c < origCols
      ) {
        return propCorrelatedCell;
      }
      return null;
    }
    return resolveCorrelatedCell({
      matrixDimensions: { numRows: origRows, numCols: origCols },
      activeCorrelation,
      targetTableId,
      currentTableId: tableId,
    });
  }, [propCorrelatedCell, origRows, origCols, activeCorrelation, targetTableId, tableId]);

  const [dimensions, setDimensions] = useState<{ width: number; height: number }>({
    width: 600,
    height: 360,
  });

  const [activePalette, setActivePalette] = useState<SurfacePalette>(initialPalette);
  const [renderMode, setRenderMode] = useState<SurfaceRenderMode>(initialCached?.renderMode ?? 'shaded');
  const [showCage, setShowCage] = useState<boolean>(true);
  const [showGhost, setShowGhost] = useState<boolean>(true);
  const [showColorScale, setShowColorScale] = useState<boolean>(true);
  const [elevationMultiplier, setElevationMultiplier] = useState<number>(
    initialCached?.elevationMultiplier ?? 1.0
  );
  const [activePreset, setActivePreset] = useState<CameraPresetKey | null>(
    initialCached ? initialCached.activePreset : 'ISOMETRIC'
  );
  const [hoveredCell, setHoveredCell] = useState<{ r: number; c: number } | null>(null);

  useEffect(() => {
    setActivePalette(initialPalette);
  }, [initialPalette]);

  const [camera, setCamera] = useState<CameraState>(() =>
    initialCached
      ? { ...initialCached.camera }
      : {
          ...CAMERA_PRESETS.ISOMETRIC,
          scale: 24,
          panX: 0,
          panY: 0,
        }
  );
  const cameraRef = useRef<CameraState>(camera);
  cameraRef.current = camera;

  const baseNormalized = useMemo(() => normalizeMatrixFor3D(matrix), [matrix]);
  const center: Point3D = useMemo(() => calculateMatrixCenter(baseNormalized.matrix), [baseNormalized.matrix]);
  const extremes = useMemo(() => getMatrixExtremes(baseNormalized.matrix), [baseNormalized.matrix]);
  const baseExtremes = useMemo(
    () => (renderBaseMatrix ? getMatrixExtremes(renderBaseMatrix) : null),
    [renderBaseMatrix]
  );

  const dragExtremes = useMemo(
    () => (dragPreview ? getMatrixExtremes(renderMatrix) : extremes),
    [dragPreview, renderMatrix, extremes]
  );

  const minVal = useMemo(
    () => {
      const m = Math.min(extremes.min, dragExtremes.min);
      return baseExtremes ? Math.min(m, baseExtremes.min) : m;
    },
    [extremes.min, dragExtremes.min, baseExtremes]
  );
  const maxVal = useMemo(
    () => {
      const m = Math.max(extremes.max, dragExtremes.max);
      return baseExtremes ? Math.max(m, baseExtremes.max) : m;
    },
    [extremes.max, dragExtremes.max, baseExtremes]
  );

  const quads = useMemo(() => buildQuads(renderMatrix), [renderMatrix]);
  const baseYScaling = useMemo(() => calculateAutoYScaling(baseNormalized.matrix), [baseNormalized.matrix]);
  const effectiveYScaling = baseYScaling * elevationMultiplier;

  const computeAutoFitScale = useCallback(
    (w: number, h: number): number => {
      const spanX = Math.max(numCols - 1, 2);
      const spanZ = Math.max(numRows - 1, 2);
      const span = Math.max(spanX, spanZ, 5);
      const reserveLeft = w >= 340 ? 48 : 20;
      const reserveRight = 24;
      const usableW = Math.max(120, w - reserveLeft - reserveRight);
      const usableH = Math.max(110, h - 46);
      return Math.max(6, Math.min(260, Math.min(usableW, usableH) / (span * 1.52)));
    },
    [numRows, numCols]
  );

  // Measure only the dedicated canvas host element so the canvas NEVER inflates container height.
  useEffect(() => {
    const host = canvasHostRef.current;
    if (!host) return;

    const refreshRect = () => {
      if (canvasRef.current) {
        const cr = canvasRef.current.getBoundingClientRect();
        canvasRectRef.current = {
          left: cr.left,
          top: cr.top,
          width: cr.width,
          height: cr.height,
        };
      }
    };

    const updateSize = () => {
      hasMeasuredRef.current = true;
      const rawW = Math.floor(host.clientWidth);
      const rawH = Math.floor(host.clientHeight);
      if (rawW > 0 && rawH > 0) {
        hasRealLayoutRef.current = true;
      } else if (hasRealLayoutRef.current) {
        setDimensions((prev) => (prev.width === 0 && prev.height === 0 ? prev : { width: 0, height: 0 }));
        shrinkCanvasBackingStore(canvasRef.current);
        shrinkCanvasBackingStore(overlayCanvasRef.current);
        projectedGridRef.current = null;
        return;
      }
      const w = Math.max(220, Math.min(4096, rawW));
      const h = Math.max(130, Math.min(4096, rawH));
      setDimensions((prev) => (prev.width === w && prev.height === h ? prev : { width: w, height: h }));
      refreshRect();
    };

    updateSize();
    const observer = new ResizeObserver(updateSize);
    observer.observe(host);
    window.addEventListener('resize', refreshRect, { passive: true });
    window.addEventListener('scroll', refreshRect, { capture: true, passive: true });
    const unsubVisibilityDpr = subscribeVisibilityAndDpr(
      () => {
        shrinkCanvasBackingStore(canvasRef.current);
        shrinkCanvasBackingStore(overlayCanvasRef.current);
        baseCacheRef.current?.clear();
        scratchPoolRef.current?.release();
        projectedGridRef.current = null;
      },
      () => {
        refreshRect();
        setVisibilityTick((t) => t + 1);
      }
    );

    return () => {
      observer.disconnect();
      unsubVisibilityDpr();
      window.removeEventListener('resize', refreshRect);
      window.removeEventListener('scroll', refreshRect, { capture: true });
      if (hoverRafRef.current !== null) cancelAnimationFrame(hoverRafRef.current);
      shrinkCanvasBackingStore(canvasRef.current);
      shrinkCanvasBackingStore(overlayCanvasRef.current);
      baseCacheRef.current?.dispose();
      baseCacheRef.current = null;
      scratchPoolRef.current?.release();
      projectedGridRef.current = null;
    };
  }, []);

  // Re-fit scale on table dimension change or initial real viewport measurement.
  const fitSignatureRef = useRef<string>(
    initialCached ? `${tableId ?? 'none'}:${origRows}x${origCols}` : ''
  );
  useEffect(() => {
    const nextSig = `${tableId ?? 'none'}:${origRows}x${origCols}:${dimensions.width}x${dimensions.height}`;
    const prevTable = fitSignatureRef.current.split(':').slice(0, 2).join(':');
    const nextTable = nextSig.split(':').slice(0, 2).join(':');
    if (prevTable !== nextTable) {
      const saved = surfaceCameraCache.get(cacheKey);
      if (saved) {
        userInteractedRef.current = true;
        setCamera({ ...saved.camera });
        setActivePreset(saved.activePreset);
        setElevationMultiplier(saved.elevationMultiplier);
        setRenderMode(saved.renderMode);
        fitSignatureRef.current = nextSig;
        return;
      }
      userInteractedRef.current = false;
    }
    if (
      dimensions.width > 0 &&
      dimensions.height > 0 &&
      shouldAutoFitSurfaceCamera(
        hasMeasuredRef.current,
        userInteractedRef.current,
        fitSignatureRef.current,
        nextSig
      )
    ) {
      const initialScale = computeAutoFitScale(dimensions.width, dimensions.height);
      setCamera((prev) => ({
        ...prev,
        scale: initialScale,
        panX: dimensions.width >= 340 ? 12 : 0,
        panY: 4,
      }));
      fitSignatureRef.current = nextSig;
    }
  }, [cacheKey, tableId, origRows, origCols, dimensions, computeAutoFitScale]);

  useEffect(() => {
    if (!userInteractedRef.current) return;
    setCachedSurfaceCamera(cacheKey, {
      camera,
      activePreset,
      elevationMultiplier,
      renderMode,
    });
  }, [cacheKey, camera, activePreset, elevationMultiplier, renderMode]);

  const springAnimRafRef = useRef<number | null>(null);
  const cancelSpringAnim = useCallback(() => {
    if (springAnimRafRef.current !== null) {
      cancelAnimationFrame(springAnimRafRef.current);
      springAnimRafRef.current = null;
    }
  }, []);

  useEffect(() => () => cancelSpringAnim(), [cancelSpringAnim]);

  const animateCameraTo = useCallback(
    (target: CameraState) => {
      cancelSpringAnim();
      if (prefersReducedMotion() || typeof requestAnimationFrame !== 'function') {
        cameraRef.current = target;
        setCamera(target);
        return;
      }
      const startSnapshot: CameraState = { ...cameraRef.current };
      const startTime = performance.now();
      const spec = { stiffness: 320, damping: 28, mass: 1, restEpsilon: 0.002 };

      const tick = (now: number) => {
        const elapsed = now - startTime;
        const sy = evaluateSpring(elapsed, startSnapshot.yaw, target.yaw, 0, spec);
        const sp = evaluateSpring(elapsed, startSnapshot.pitch, target.pitch, 0, spec);
        const ss = evaluateSpring(elapsed, startSnapshot.scale, target.scale, 0, spec);
        const sx = evaluateSpring(elapsed, startSnapshot.panX, target.panX, 0, spec);
        const spy = evaluateSpring(elapsed, startSnapshot.panY, target.panY, 0, spec);
        const settled = sy.settled && sp.settled && ss.settled && sx.settled && spy.settled;
        const nextCam: CameraState = settled
          ? target
          : {
              yaw: sy.value,
              pitch: sp.value,
              scale: ss.value,
              panX: sx.value,
              panY: spy.value,
            };
        cameraRef.current = nextCam;
        setCamera(nextCam);
        if (!settled) {
          springAnimRafRef.current = requestAnimationFrame(tick);
        } else {
          springAnimRafRef.current = null;
        }
      };

      springAnimRafRef.current = requestAnimationFrame(tick);
    },
    [cancelSpringAnim]
  );

  const handleResetCamera = useCallback(() => {
    userInteractedRef.current = false;
    surfaceCameraCache.delete(cacheKey);
    const scale = computeAutoFitScale(dimensions.width, dimensions.height);
    setActivePreset('ISOMETRIC');
    setElevationMultiplier(1.0);
    animateCameraTo({
      ...CAMERA_PRESETS.ISOMETRIC,
      scale,
      panX: dimensions.width >= 340 ? 12 : 0,
      panY: 4,
    });
  }, [animateCameraTo, cacheKey, computeAutoFitScale, dimensions.width, dimensions.height]);

  const applyPreset = useCallback(
    (presetKey: CameraPresetKey) => {
      userInteractedRef.current = true;
      const preset = CAMERA_PRESETS[presetKey];
      setActivePreset(presetKey);
      const prev = cameraRef.current;
      animateCameraTo({
        ...prev,
        yaw: preset.yaw,
        pitch: preset.pitch,
      });
    },
    [animateCameraTo]
  );

  const handleZoom = useCallback((factor: number) => {
    cancelSpringAnim();
    userInteractedRef.current = true;
    setCamera((prev) => ({
      ...prev,
      scale: Math.max(4, Math.min(400, prev.scale * factor)),
    }));
  }, [cancelSpringAnim]);

  // Native non-passive wheel handler prevents parent scroll hijacking while zooming 3D surface.
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      e.stopPropagation();
      const factor = e.deltaY < 0 ? 1.09 : 0.91;
      handleZoom(factor);
    };
    canvas.addEventListener('wheel', onWheel, { passive: false });
    return () => canvas.removeEventListener('wheel', onWheel);
  }, [handleZoom]);

  const mapRenderToOrigCoord = useCallback(
    (r: number, c: number): { r: number; c: number } => {
      if (normalized.is1DRibbon) {
        return normalized.transpose1D ? { r: c, c: 0 } : { r: 0, c };
      }
      return { r, c };
    },
    [normalized.is1DRibbon, normalized.transpose1D]
  );

  const mapOrigToRenderCoord = useCallback(
    (r: number, c: number): { r: number; c: number } => {
      if (normalized.is1DRibbon) {
        return normalized.transpose1D ? { r: 0, c: r } : { r: 0, c };
      }
      return { r, c };
    },
    [normalized.is1DRibbon, normalized.transpose1D]
  );

  const isScalarNonRenderable = origRows <= 1 && origCols <= 1;

  // Base Canvas Render (mesh, cage, ghost, selection markers — decoupled from hover/telemetry)
  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;

    if (
      dimensions.width <= 0 ||
      dimensions.height <= 0 ||
      numRows < 2 ||
      numCols < 2 ||
      isScalarNonRenderable ||
      (typeof document !== 'undefined' && document.hidden)
    ) {
      shrinkCanvasBackingStore(canvas);
      projectedGridRef.current = null;
      return;
    }

    const ctx = canvas.getContext('2d');
    if (!ctx) return;

    scratchPoolRef.current ??= new Surface3DScratchPool();
    baseCacheRef.current ??= new BoundedEffectCache(16);

    projectedGridRef.current = renderSurface3DBaseCanvas({
      canvas,
      ctx,
      dimensions,
      displayMatrix,
      renderMatrix,
      renderBaseMatrix,
      quads,
      camera,
      center,
      minVal,
      maxVal,
      effectiveYScaling,
      activePalette,
      renderMode,
      showCage,
      showGhost,
      selectedRange,
      numRows,
      numCols,
      origRows,
      origCols,
      effectiveXLabels,
      effectiveYLabels,
      effectiveXAxisName,
      effectiveYAxisName,
      is1DRibbon: normalized.is1DRibbon,
      decimals,
      theme,
      mapRenderToOrigCoord,
      mapOrigToRenderCoord,
      scratchPool: scratchPoolRef.current,
      baseLayerCache: baseCacheRef.current,
    });
  }, [
    dimensions,
    displayMatrix,
    renderMatrix,
    renderBaseMatrix,
    quads,
    camera,
    center,
    minVal,
    maxVal,
    effectiveYScaling,
    activePalette,
    renderMode,
    showCage,
    showGhost,
    selectedRange,
    numRows,
    numCols,
    origRows,
    origCols,
    isScalarNonRenderable,
    effectiveXLabels,
    effectiveYLabels,
    effectiveXAxisName,
    effectiveYAxisName,
    normalized.is1DRibbon,
    decimals,
    theme,
    mapRenderToOrigCoord,
    mapOrigToRenderCoord,
    visibilityTick,
  ]);

  // Overlay Canvas Render (hover pin & live telemetry crosshair only)
  useEffect(() => {
    const overlay = overlayCanvasRef.current;
    if (!overlay) return;

    if (
      dimensions.width <= 0 ||
      dimensions.height <= 0 ||
      numRows < 2 ||
      numCols < 2 ||
      isScalarNonRenderable ||
      (typeof document !== 'undefined' && document.hidden)
    ) {
      shrinkCanvasBackingStore(overlay);
      return;
    }

    const ctx = overlay.getContext('2d');
    if (!ctx) return;

    renderSurface3DOverlayCanvas({
      canvas: overlay,
      ctx,
      dimensions,
      displayMatrix,
      renderMatrix,
      camera,
      center,
      minVal,
      effectiveYScaling,
      hoveredCell,
      activeCorrelatedCell,
      theme,
      mapOrigToRenderCoord,
    });
  }, [
    dimensions,
    displayMatrix,
    renderMatrix,
    camera,
    center,
    minVal,
    effectiveYScaling,
    hoveredCell,
    activeCorrelatedCell,
    numRows,
    numCols,
    isScalarNonRenderable,
    theme,
    mapOrigToRenderCoord,
    visibilityTick,
  ]);

  const findClosestRenderCell = (mouseX: number, mouseY: number) => {
    const projected = projectedGridRef.current;
    if (projected && projected.rows === numRows && projected.cols === numCols) {
      return findClosestCellFromProjected(mouseX, mouseY, projected);
    }
    return findClosestCell(
      mouseX,
      mouseY,
      renderMatrix,
      center,
      camera,
      dimensions.width,
      dimensions.height,
      effectiveYScaling
    );
  };

  const isDraggingRef = useRef(false);
  const dragStartRef = useRef<{ x: number; y: number; isPan: boolean }>({
    x: 0,
    y: 0,
    isPan: false,
  });
  const hasMovedRef = useRef(false);
  const vertexDragRef = useRef<{
    startY: number;
    anchor: { r: number; c: number };
    targets: Array<{ r: number; c: number; origVal: number }>;
    currentDelta: number;
  } | null>(null);

  const readCachedCanvasCoords = (clientX: number, clientY: number) => {
    const canvas = canvasRef.current;
    if (!canvas) return null;
    const rect = canvasRectRef.current ?? canvas.getBoundingClientRect();
    if (!canvasRectRef.current) {
      canvasRectRef.current = {
        left: rect.left,
        top: rect.top,
        width: rect.width,
        height: rect.height,
      };
    }
    return {
      mouseX: clientX - rect.left,
      mouseY: clientY - rect.top,
    };
  };

  const handlePointerDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    if (canvasRef.current) {
      const cr = canvasRef.current.getBoundingClientRect();
      canvasRectRef.current = { left: cr.left, top: cr.top, width: cr.width, height: cr.height };
    }
    const wantsVertexDrag = (vertexDragMode || (e.altKey && e.button === 0)) && !effectiveReadOnly && e.button === 0;
    if (wantsVertexDrag) {
      const pt = readCachedCanvasCoords(e.clientX, e.clientY);
      if (pt) {
        const closest = findClosestRenderCell(pt.mouseX, pt.mouseY);
        if (closest && closest.distance < 36) {
          const anchor = mapRenderToOrigCoord(closest.r, closest.c);
          const inExisting =
            selectedRange &&
            anchor.r >= selectedRange.minR &&
            anchor.r <= selectedRange.maxR &&
            anchor.c >= selectedRange.minC &&
            anchor.c <= selectedRange.maxC;
          const targets: Array<{ r: number; c: number; origVal: number }> = [];
          if (inExisting && selectedRange) {
            for (let r = selectedRange.minR; r <= selectedRange.maxR; r++) {
              for (let c = selectedRange.minC; c <= selectedRange.maxC; c++) {
                const v = matrix[r]?.[c];
                if (v !== undefined) targets.push({ r, c, origVal: v });
              }
            }
          } else {
            onSelectCell?.(anchor.r, anchor.c);
            const v = matrix[anchor.r]?.[anchor.c];
            if (v !== undefined) targets.push({ r: anchor.r, c: anchor.c, origVal: v });
          }
          if (targets.length > 0) {
            vertexDragRef.current = {
              startY: e.clientY,
              anchor,
              targets,
              currentDelta: 0,
            };
            setDragPreview({ anchor, delta: 0, targets });
            (e.target as HTMLElement).setPointerCapture(e.pointerId);
            return;
          }
        }
      }
    }

    const isPan = panMode || e.shiftKey || e.button === 1 || e.button === 2;
    if (e.button === 1) {
      e.preventDefault();
    }
    isDraggingRef.current = true;
    hasMovedRef.current = false;
    dragStartRef.current = { x: e.clientX, y: e.clientY, isPan };
    (e.target as HTMLElement).setPointerCapture(e.pointerId);
  };

  const handlePointerMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const activeVDrag = vertexDragRef.current;
    if (activeVDrag) {
      const dy = e.clientY - activeVDrag.startY;
      const delta = computeVertexDragDelta(dy, camera, effectiveYScaling, e.shiftKey);
      activeVDrag.currentDelta = delta;
      setDragPreview({
        anchor: activeVDrag.anchor,
        delta,
        targets: activeVDrag.targets,
      });
      return;
    }

    const pt = readCachedCanvasCoords(e.clientX, e.clientY);
    if (!pt) return;

    if (isDraggingRef.current) {
      cancelSpringAnim();
      const dx = e.clientX - dragStartRef.current.x;
      const dy = e.clientY - dragStartRef.current.y;
      if (Math.hypot(dx, dy) > 2) {
        hasMovedRef.current = true;
        userInteractedRef.current = true;
        setActivePreset(null);
      }
      dragStartRef.current = {
        x: e.clientX,
        y: e.clientY,
        isPan: dragStartRef.current.isPan,
      };

      if (dragStartRef.current.isPan) {
        setCamera((prev) => ({
          ...prev,
          panX: prev.panX + dx,
          panY: prev.panY + dy,
        }));
      } else {
        setCamera((prev) => ({
          ...prev,
          yaw: prev.yaw + dx * 0.007,
          pitch: Math.max(-Math.PI / 2 + 0.01, Math.min(Math.PI / 2 - 0.01, prev.pitch + dy * 0.007)),
        }));
      }
      return;
    }

    pendingPointerRef.current = { x: pt.mouseX, y: pt.mouseY };
    if (hoverRafRef.current !== null) return;
    hoverRafRef.current = requestAnimationFrame(() => {
      hoverRafRef.current = null;
      const coords = pendingPointerRef.current;
      if (!coords) return;
      const closest = findClosestRenderCell(coords.x, coords.y);
      if (closest && closest.distance < 26) {
        const mapped = mapRenderToOrigCoord(closest.r, closest.c);
        setHoveredCell((prev) =>
          prev && prev.r === mapped.r && prev.c === mapped.c ? prev : mapped
        );
      } else {
        setHoveredCell((prev) => (prev === null ? null : null));
      }
    });
  };

  const handlePointerUp = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const activeVDrag = vertexDragRef.current;
    if (activeVDrag) {
      vertexDragRef.current = null;
      setDragPreview(null);
      try {
        (e.target as HTMLElement).releasePointerCapture(e.pointerId);
      } catch {
        // Ignore if capture already released.
      }
      if (!effectiveReadOnly && Math.abs(activeVDrag.currentDelta) > 1e-6) {
        const { targets, currentDelta } = activeVDrag;
        runWithSyncConfirmation(() => {
          runObservedSurfaceWrite(() => {
            if (onPatchCells) {
              const edits = targets.map((t) => ({
                row: t.r,
                col: t.c,
                value: Number((t.origVal + currentDelta).toFixed(decimals)),
              }));
              if (edits.length > 0) {
                return onPatchCells(
                  edits,
                  `3D Drag Z (${currentDelta >= 0 ? '+' : ''}${currentDelta.toFixed(decimals)})`
                );
              }
              return;
            }
            if (onChangeMatrix) {
              const next = matrix.map((r) => [...r]);
              for (const t of targets) {
                if (next[t.r]?.[t.c] !== undefined) {
                  next[t.r][t.c] = Number((t.origVal + currentDelta).toFixed(decimals));
                }
              }
              return onChangeMatrix(next);
            }
            return;
          });
        });
      }
      return;
    }

    if (!isDraggingRef.current) return;
    isDraggingRef.current = false;
    try {
      (e.target as HTMLElement).releasePointerCapture(e.pointerId);
    } catch {
      // Ignore if pointer capture already released.
    }

    if (!hasMovedRef.current && onSelectCell) {
      const pt = readCachedCanvasCoords(e.clientX, e.clientY);
      if (!pt) return;
      const closest = findClosestRenderCell(pt.mouseX, pt.mouseY);
      if (closest && closest.distance < 32) {
        const mapped = mapRenderToOrigCoord(closest.r, closest.c);
        onSelectCell(mapped.r, mapped.c);
      }
    }
  };

  const handlePointerCancel = (e: React.PointerEvent<HTMLCanvasElement>) => {
    vertexDragRef.current = null;
    setDragPreview(null);
    isDraggingRef.current = false;
    try {
      (e.target as HTMLElement).releasePointerCapture(e.pointerId);
    } catch {
      // Ignore if pointer capture already released.
    }
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLDivElement>) => {
    if (e.key === 'Escape' && vertexDragRef.current) {
      e.preventDefault();
      e.stopPropagation();
      e.nativeEvent.stopImmediatePropagation?.();
      vertexDragRef.current = null;
      setDragPreview(null);
      return;
    }
    if (effectiveReadOnly || (!onChangeMatrix && !onPatchCells) || !selectedRange) return;
    const { minR, maxR, minC, maxC } = selectedRange;
    const baseStep = decimals > 0 ? 0.1 : 1;

    const commitSelectionMatrix = (next: number[][], label: string) => {
      runWithSyncConfirmation(() => {
        runObservedSurfaceWrite(() => {
          if (onPatchCells) {
            const edits: Array<{ row: number; col: number; value: number }> = [];
            const r0 = Math.max(0, minR);
            const r1 = Math.min(origRows - 1, maxR);
            const c0 = Math.max(0, minC);
            const c1 = Math.min(origCols - 1, maxC);
            for (let r = r0; r <= r1; r++) {
              for (let c = c0; c <= c1; c++) {
                const v = next[r]?.[c];
                if (v !== undefined && v !== matrix[r]?.[c]) {
                  edits.push({ row: r, col: c, value: v });
                }
              }
            }
            if (edits.length > 0) {
              return onPatchCells(edits, label);
            }
            return;
          }
          if (onChangeMatrix) {
            return onChangeMatrix(next);
          }
          return;
        });
      });
    };

    const stepAct = resolve3DStepAction(e.key, e.shiftKey, e.altKey, baseStep);
    if (stepAct) {
      e.preventDefault();
      commitSelectionMatrix(
        adjustSelection(matrix, minR, maxR, minC, maxC, stepAct.delta, decimals),
        stepAct.delta >= 0 ? '3D Step Up' : '3D Step Down'
      );
      return;
    }

    switch (e.key) {
      case '%':
        e.preventDefault();
        commitSelectionMatrix(
          scaleSelection(matrix, minR, maxR, minC, maxC, 5, decimals),
          '3D Scale +5%'
        );
        break;
      case 'ArrowUp':
        e.preventDefault();
        onSelectCell?.(Math.max(0, minR - 1), minC);
        break;
      case 'ArrowDown':
        e.preventDefault();
        onSelectCell?.(Math.min(origRows - 1, minR + 1), minC);
        break;
      case 'ArrowLeft':
        e.preventDefault();
        onSelectCell?.(minR, Math.max(0, minC - 1));
        break;
      case 'ArrowRight':
        e.preventDefault();
        onSelectCell?.(minR, Math.min(origCols - 1, minC + 1));
        break;
    }
  };

  const activeCellCoord = useMemo(() => {
    if (dragPreview) return dragPreview.anchor;
    if (hoveredCell) return hoveredCell;
    if (selectedRange) return { r: selectedRange.minR, c: selectedRange.minC };
    return null;
  }, [dragPreview, hoveredCell, selectedRange]);

  const rawCellCandidate = activeCellCoord
    ? displayMatrix[activeCellCoord.r]?.[activeCellCoord.c]
    : null;
  const engCellCandidate =
    activeCellCoord && engineeringMatrix
      ? engineeringMatrix[activeCellCoord.r]?.[activeCellCoord.c]
      : undefined;
  const cellFailed =
    activeCellCoord !== null &&
    (engCellCandidate === null ||
      (engCellCandidate === undefined && Boolean(conversionError)) ||
      (typeof rawCellCandidate === 'number' && !Number.isFinite(rawCellCandidate)));
  const activeCellValue: number | string | null | undefined =
    activeCellCoord === null ? null : cellFailed ? '--' : rawCellCandidate;
  const activeBaseValue =
    activeCellCoord && baseMatrix ? baseMatrix[activeCellCoord.r]?.[activeCellCoord.c] : null;
  const activeDelta =
    !cellFailed &&
    typeof activeCellValue === 'number' &&
    Number.isFinite(activeCellValue) &&
    activeBaseValue !== null &&
    activeBaseValue !== undefined &&
    Number.isFinite(activeBaseValue)
      ? activeCellValue - activeBaseValue
      : null;

  const colorScaleGradient = useMemo(() => {
    const stops = [0, 0.25, 0.5, 0.75, 1].map((frac) => {
      const val = minVal + frac * Math.max(maxVal - minVal, 1e-6);
      return `${getPaletteColor(val, minVal, maxVal, activePalette, 1)} ${Math.round(frac * 100)}%`;
    });
    return `linear-gradient(90deg, ${stops.join(', ')})`;
  }, [minVal, maxVal, activePalette]);

  return (
    <div
      tabIndex={0}
      onKeyDown={handleKeyDown}
      className="relative flex h-full w-full min-h-0 min-w-0 flex-col overflow-hidden rounded-md border border-kiviBorder/60 bg-kiviBg select-none focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-kiviAccent"
    >
      {/* Slim Borderless 1-Row 3D Header */}
      <div
        data-testid="panel-titlebar-surface3d"
        className="z-10 flex h-9 shrink-0 items-center justify-between gap-2 bg-kiviSurface px-3"
      >
        <div className="flex min-w-0 items-center gap-1.5">
          <Box className="h-3.5 w-3.5 shrink-0 text-kiviAccent" />
          <span className="truncate text-xs font-semibold text-kiviInk">
            {title || '3D Surface Mesh'}
          </span>
          <span className="shrink-0 whitespace-nowrap rounded bg-kiviElevated px-1.5 py-0.5 font-sans text-[10px] text-kiviMuted tabular-nums">
            {origRows}&times;{origCols}
          </span>
          {normalized.is1DRibbon && (
            <span className="shrink-0 whitespace-nowrap rounded bg-kiviAccent/15 px-1.5 py-0.5 font-sans text-[10px] text-kiviAccent">
              1D Ribbon
            </span>
          )}
        </div>
        {headerActions && <div className="flex shrink-0 items-center gap-1">{headerActions}</div>}
      </div>

      {diagnosticNotice && (
        <div
          data-testid="surface3d-diagnostic-notice"
          role="status"
          className="mx-2 mt-1.5 rounded border border-amber-500/40 bg-amber-500/10 px-2.5 py-1 text-[11px] font-medium text-amber-600 dark:text-amber-200"
        >
          {diagnosticNotice}
        </div>
      )}

      {writeError && (
        <div
          data-testid="surface3d-write-error"
          role="alert"
          className="mx-2 mt-1.5 rounded border border-kiviRed/50 bg-kiviRed/10 px-2.5 py-1 text-[11px] font-medium text-kiviRed"
        >
          {writeError}
        </div>
      )}

      {/* Dedicated Fixed-Bounds Canvas Host with Craftlab + Map Overlay HUD */}
      <div
        ref={canvasHostRef}
        data-testid="surface3d-canvas-host"
        className="relative min-h-[130px] min-w-0 flex-1 overflow-hidden"
      >
        <canvas
          ref={canvasRef}
          onPointerDown={handlePointerDown}
          onPointerMove={handlePointerMove}
          onPointerUp={handlePointerUp}
          onPointerCancel={handlePointerCancel}
          onPointerLeave={() => setHoveredCell(null)}
          onAuxClick={(e) => {
            if (e.button === 1) e.preventDefault();
          }}
          onContextMenu={(e) => e.preventDefault()}
          className={`absolute inset-0 block h-full w-full touch-none ${
            vertexDragMode
              ? 'cursor-ns-resize'
              : panMode
                ? 'cursor-move'
                : 'cursor-grab active:cursor-grabbing'
          }`}
        />
        <canvas
          ref={overlayCanvasRef}
          aria-hidden="true"
          className="pointer-events-none absolute inset-0 block h-full w-full"
        />

        <Surface3DOverlayHud
          activeCellCoord={activeCellCoord}
          activeCellValue={activeCellValue}
          activeDelta={activeDelta}
          decimals={decimals}
          unit={unit}
          xLabels={xLabels}
          yLabels={yLabels}
          readOnly={effectiveReadOnly}
          panMode={panMode}
          onTogglePanMode={() => {
            setPanMode((v) => {
              const next = !v;
              if (next) setVertexDragMode(false);
              return next;
            });
          }}
          vertexDragMode={vertexDragMode}
          onToggleVertexDragMode={() => {
            setVertexDragMode((v) => {
              const next = !v;
              if (next) setPanMode(false);
              return next;
            });
          }}
          activePreset={activePreset}
          applyPreset={applyPreset}
          handleResetCamera={handleResetCamera}
          renderMode={renderMode}
          setRenderMode={setRenderMode}
          showCage={showCage}
          setShowCage={setShowCage}
          renderBaseMatrix={renderBaseMatrix}
          showGhost={showGhost}
          setShowGhost={setShowGhost}
          showColorScale={showColorScale}
          setShowColorScale={setShowColorScale}
          activePalette={activePalette}
          setActivePalette={setActivePalette}
          initialPalette={initialPalette}
          elevationMultiplier={elevationMultiplier}
          setElevationMultiplier={setElevationMultiplier}
          extremes={{ min: minVal, max: maxVal }}
          colorScaleGradient={colorScaleGradient}
          handleZoom={handleZoom}
        />
        {isScalarNonRenderable && (
          <div className="pointer-events-none absolute inset-0 z-10 flex items-center justify-center p-4 text-center text-xs text-kiviMuted">
            1x1 scalar parameter cannot render as a 3D surface — switch to Scalar / 2D view.
          </div>
        )}
      </div>
      <HeatmapSyncConfirmBanner
        syncPeerInfo={syncPeerInfo}
        pendingSyncAction={pendingSyncAction}
        setSyncConfirmed={setSyncConfirmed}
        setPendingSyncAction={setPendingSyncAction}
        setPromptBeforeSyncGroup={setPromptBeforeSyncGroup}
      />
    </div>
  );
});
