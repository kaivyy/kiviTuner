import {
  CAMERA_PRESETS,
  type buildQuads,
  computeAxisTickIndices,
  computeQuadShade,
  getPaletteColor,
  getShadedPaletteColor,
  projectMatrixVerticesFlat,
  projectPoint,
  sortQuadsByDepth,
  type CameraState,
  type Point3D,
  type ProjectedVertexBuffers,
  type Surface3DScratchPool,
  type SurfacePalette,
} from '../../../lib/surface3d';
import type { BoundedEffectCache } from '../../../lib/canvasLifecycle';
import { get3DSurfaceCrosshairGeometry, type CellCoordinate } from '../../../lib/crosshairModel';
import type { SelectionRange } from '../HeatmapTable';

let nextSceneObjId = 1;
const sceneObjIds = new WeakMap<object, number>();
function getSceneObjId(obj: unknown): number {
  if (!obj || (typeof obj !== 'object' && typeof obj !== 'function')) return 0;
  const rec = obj as object;
  let id = sceneObjIds.get(rec);
  if (id === undefined) {
    id = nextSceneObjId++;
    sceneObjIds.set(rec, id);
  }
  return id;
}

export function buildSurface3DBaseCacheKey(params: RenderSurface3DBaseParams, dpr: number): string {
  const { camera, center, dimensions, selectedRange } = params;
  const selKey = selectedRange
    ? `${selectedRange.minR}:${selectedRange.maxR}:${selectedRange.minC}:${selectedRange.maxC}`
    : 'none';
  return [
    dimensions.width,
    dimensions.height,
    dpr,
    params.theme,
    params.renderMode,
    params.activePalette,
    params.showCage ? 1 : 0,
    params.showGhost ? 1 : 0,
    params.is1DRibbon ? 1 : 0,
    params.decimals,
    params.minVal,
    params.maxVal,
    params.effectiveYScaling,
    params.numRows,
    params.numCols,
    params.origRows,
    params.origCols,
    camera.yaw.toFixed(6),
    camera.pitch.toFixed(6),
    camera.scale.toFixed(4),
    camera.panX.toFixed(2),
    camera.panY.toFixed(2),
    center.x,
    center.y,
    center.z,
    params.effectiveXAxisName,
    params.effectiveYAxisName,
    selKey,
    getSceneObjId(params.displayMatrix),
    getSceneObjId(params.renderMatrix),
    getSceneObjId(params.renderBaseMatrix),
    getSceneObjId(params.quads),
    getSceneObjId(params.effectiveXLabels),
    getSceneObjId(params.effectiveYLabels),
  ].join('|');
}

export type SurfaceRenderMode = 'shaded' | 'smooth' | 'wireframe';
export type CameraPresetKey = keyof typeof CAMERA_PRESETS;

export function formatCompactTick(val: number, decimals: number): string {
  if (!Number.isFinite(val)) return '0';
  if (Math.abs(val) >= 1000 && decimals === 0) return Math.round(val).toString();
  const fixed = val.toFixed(Math.min(decimals, 2));
  return fixed.replace(/\.00$/, '');
}

export function drawPolygon(ctx: CanvasRenderingContext2D, pts: Array<{ x: number; y: number }>): void {
  if (pts.length === 0) return;
  ctx.beginPath();
  ctx.moveTo(pts[0].x, pts[0].y);
  for (let i = 1; i < pts.length; i++) {
    ctx.lineTo(pts[i].x, pts[i].y);
  }
  ctx.closePath();
}

export interface RenderSurface3DBaseParams {
  canvas: HTMLCanvasElement;
  ctx: CanvasRenderingContext2D;
  dimensions: { width: number; height: number };
  displayMatrix: number[][];
  renderMatrix: number[][];
  renderBaseMatrix?: number[][];
  quads: ReturnType<typeof buildQuads>;
  camera: CameraState;
  center: Point3D;
  minVal: number;
  maxVal: number;
  effectiveYScaling: number;
  activePalette: SurfacePalette;
  renderMode: SurfaceRenderMode;
  showCage: boolean;
  showGhost: boolean;
  selectedRange?: SelectionRange | null;
  numRows: number;
  numCols: number;
  origRows: number;
  origCols: number;
  effectiveXLabels?: (string | number)[];
  effectiveYLabels?: (string | number)[];
  effectiveXAxisName: string;
  effectiveYAxisName: string;
  is1DRibbon: boolean;
  decimals: number;
  theme: 'dark' | 'light';
  mapRenderToOrigCoord: (r: number, c: number) => { r: number; c: number };
  mapOrigToRenderCoord: (r: number, c: number) => { r: number; c: number };
  scratchPool?: Surface3DScratchPool;
  baseLayerCache?: BoundedEffectCache;
}

export interface RenderSurface3DOverlayParams {
  canvas: HTMLCanvasElement;
  ctx: CanvasRenderingContext2D;
  dimensions: { width: number; height: number };
  displayMatrix: number[][];
  renderMatrix: number[][];
  camera: CameraState;
  center: Point3D;
  minVal: number;
  effectiveYScaling: number;
  hoveredCell: { r: number; c: number } | null;
  activeCorrelatedCell: CellCoordinate | null;
  theme: 'dark' | 'light';
  mapOrigToRenderCoord: (r: number, c: number) => { r: number; c: number };
}

function ensureSurfaceCanvasSize(
  canvas: HTMLCanvasElement,
  dimensions: { width: number; height: number }
): { dpr: number; pixelW: number; pixelH: number } {
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const pixelW = Math.max(1, Math.floor(dimensions.width * dpr));
  const pixelH = Math.max(1, Math.floor(dimensions.height * dpr));
  if (canvas.width !== pixelW || canvas.height !== pixelH) {
    canvas.width = pixelW;
    canvas.height = pixelH;
  }
  return { dpr, pixelW, pixelH };
}

function drawSurface3DOverlayLayer(
  ctx: CanvasRenderingContext2D,
  dpr: number,
  params: Omit<RenderSurface3DOverlayParams, 'canvas' | 'ctx'>
): void {
  const {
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
  } = params;
  const { width, height } = dimensions;
  const isLight = theme === 'light';
  const accentColor = isLight ? '#0369A1' : '#38BDF8';
  const warnColor = isLight ? '#B45309' : '#FBBF24';

  ctx.save();
  ctx.scale(dpr, dpr);

  // 6. Live Telemetry Crosshair Needle
  if (activeCorrelatedCell) {
    const mapped = mapOrigToRenderCoord(activeCorrelatedCell.r, activeCorrelatedCell.c);
    const crosshairGeom = get3DSurfaceCrosshairGeometry({
      r: mapped.r,
      c: mapped.c,
      matrix: renderMatrix,
      minVal,
      center,
      camera,
      width,
      height,
      effectiveYScaling,
    });

    if (crosshairGeom && crosshairGeom.isValid) {
      const { topProj, baseProj } = crosshairGeom;
      ctx.save();
      ctx.beginPath();
      ctx.setLineDash([3, 3]);
      ctx.strokeStyle = warnColor;
      ctx.lineWidth = 1.6;
      ctx.moveTo(baseProj.x, baseProj.y);
      ctx.lineTo(topProj.x, topProj.y);
      ctx.stroke();
      ctx.setLineDash([]);

      ctx.beginPath();
      ctx.arc(topProj.x, topProj.y, 6, 0, Math.PI * 2);
      ctx.strokeStyle = warnColor;
      ctx.lineWidth = 1.8;
      ctx.stroke();

      ctx.beginPath();
      ctx.arc(topProj.x, topProj.y, 2.2, 0, Math.PI * 2);
      ctx.fillStyle = warnColor;
      ctx.fill();
      ctx.restore();
    }
  }

  // 7. Hover Target Pin
  if (hoveredCell) {
    const hVal = displayMatrix[hoveredCell.r]?.[hoveredCell.c];
    if (hVal !== undefined) {
      const mapped = mapOrigToRenderCoord(hoveredCell.r, hoveredCell.c);
      const hProj = projectPoint(
        { x: mapped.c, y: hVal, z: mapped.r },
        center,
        camera,
        width,
        height,
        effectiveYScaling
      );
      ctx.beginPath();
      ctx.arc(hProj.x, hProj.y, 5.5, 0, Math.PI * 2);
      ctx.strokeStyle = accentColor;
      ctx.lineWidth = 1.8;
      ctx.stroke();
    }
  }

  ctx.restore();
}

export function renderSurface3DBaseCanvas(
  params: RenderSurface3DBaseParams
): ProjectedVertexBuffers {
  const {
    canvas,
    ctx,
    dimensions,
    center,
    camera,
    effectiveYScaling,
    renderMatrix,
    scratchPool,
    baseLayerCache,
  } = params;
  const { dpr, pixelW, pixelH } = ensureSurfaceCanvasSize(canvas, dimensions);
  const { width, height } = dimensions;

  if (baseLayerCache && typeof document !== 'undefined' && typeof ctx.drawImage === 'function') {
    baseLayerCache.syncDpr(dpr);
    const baseKey = buildSurface3DBaseCacheKey(params, dpr);
    const cached = baseLayerCache.get(baseKey);
    if (cached && cached.width === pixelW && cached.height === pixelH) {
      ctx.clearRect(0, 0, canvas.width, canvas.height);
      ctx.drawImage(cached, 0, 0, canvas.width, canvas.height);
      return projectMatrixVerticesFlat(
        renderMatrix,
        center,
        camera,
        width,
        height,
        effectiveYScaling,
        scratchPool
      );
    }
  }

  const proj = (x: number, y: number, z: number) =>
    projectPoint({ x, y, z }, center, camera, width, height, effectiveYScaling);
  const projectedGrid = drawSurface3DBaseScene(ctx, dpr, params, proj);

  if (baseLayerCache && typeof document !== 'undefined' && typeof ctx.drawImage === 'function') {
    const offscreen = document.createElement('canvas');
    offscreen.width = pixelW;
    offscreen.height = pixelH;
    const offCtx = offscreen.getContext('2d');
    if (offCtx && typeof offCtx.drawImage === 'function') {
      offCtx.drawImage(canvas, 0, 0);
      baseLayerCache.set(buildSurface3DBaseCacheKey(params, dpr), offscreen);
    }
  }

  return projectedGrid;
}

export function renderSurface3DOverlayCanvas(params: RenderSurface3DOverlayParams): void {
  const { canvas, ctx, dimensions, hoveredCell, activeCorrelatedCell } = params;
  const { dpr } = ensureSurfaceCanvasSize(canvas, dimensions);
  ctx.clearRect(0, 0, canvas.width, canvas.height);
  if (!hoveredCell && !activeCorrelatedCell) return;
  drawSurface3DOverlayLayer(ctx, dpr, params);
}

function drawSurface3DBaseScene(
  ctx: CanvasRenderingContext2D,
  dpr: number,
  params: RenderSurface3DBaseParams,
  proj: (x: number, y: number, z: number) => ReturnType<typeof projectPoint>
): ProjectedVertexBuffers {
  const {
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
    is1DRibbon,
    decimals,
    theme,
    mapRenderToOrigCoord,
    mapOrigToRenderCoord,
  } = params;
  const { width, height } = dimensions;

  ctx.save();
  ctx.scale(dpr, dpr);

  const isLight = theme === 'light';
  const bgColor = isLight ? '#F4F6F9' : '#0A0D12';
  const plateFill = isLight ? 'rgba(226, 232, 240, 0.55)' : 'rgba(17, 22, 31, 0.72)';
  const wallFill = isLight ? 'rgba(241, 245, 249, 0.72)' : 'rgba(15, 20, 29, 0.72)';
  const cageBorder = isLight ? 'rgba(100, 116, 139, 0.55)' : 'rgba(71, 85, 105, 0.65)';
  const gridMajor = isLight ? 'rgba(148, 163, 184, 0.45)' : 'rgba(51, 65, 85, 0.55)';
  const labelColor = isLight ? '#334155' : '#94A3B8';
  const accentColor = isLight ? '#0369A1' : '#38BDF8';

  ctx.fillStyle = bgColor;
  ctx.fillRect(0, 0, width, height);

  const maxC = numCols - 1;
  const maxR = numRows - 1;
  const midX = maxC / 2;
  const midZ = maxR / 2;
  const spanY = Math.max(maxVal - minVal, 1e-6);
  const topBoxVal = minVal + spanY * 1.05;

  const maxTicks = width < 480 ? 4 : width < 560 ? 5 : 7;
  const xTicks = computeAxisTickIndices(numCols, Math.min(maxTicks, numCols));
  const zTicks = computeAxisTickIndices(numRows, Math.min(maxTicks, numRows));

  // Determine back vs front walls cleanly from projected zDepth so walls never occlude mesh.
  const x0Depth = proj(0, minVal, midZ).zDepth;
  const x1Depth = proj(maxC, minVal, midZ).zDepth;
  const backX = x0Depth <= x1Depth ? 0 : maxC;
  const frontX = backX === 0 ? maxC : 0;

  const z0Depth = proj(midX, minVal, 0).zDepth;
  const z1Depth = proj(midX, minVal, maxR).zDepth;
  const backZ = z0Depth <= z1Depth ? 0 : maxR;
  const frontZ = backZ === 0 ? maxR : 0;

  // 1. 3D Calibration Cage (Floor + Camera-Aware Back Walls + Ticks)
  if (showCage) {
    const f00 = proj(0, minVal, 0);
    const f10 = proj(maxC, minVal, 0);
    const f11 = proj(maxC, minVal, maxR);
    const f01 = proj(0, minVal, maxR);

    let zMinLabelPos: { x: number; y: number } | null = null;

    ctx.save();
    drawPolygon(ctx, [f00, f10, f11, f01]);
    ctx.fillStyle = plateFill;
    ctx.fill();

    // Back wall perpendicular to X (`x = backX`)
    if (Math.abs(camera.pitch) < Math.PI / 2 - 0.14) {
      const wA = proj(backX, minVal, 0);
      const wB = proj(backX, minVal, maxR);
      const wC = proj(backX, topBoxVal, maxR);
      const wD = proj(backX, topBoxVal, 0);
      drawPolygon(ctx, [wA, wB, wC, wD]);
      ctx.fillStyle = wallFill;
      ctx.fill();
      ctx.strokeStyle = cageBorder;
      ctx.lineWidth = 1;
      ctx.stroke();

      // Back wall perpendicular to Z (`z = backZ`)
      const zA = proj(0, minVal, backZ);
      const zB = proj(maxC, minVal, backZ);
      const zC = proj(maxC, topBoxVal, backZ);
      const zD = proj(0, topBoxVal, backZ);
      drawPolygon(ctx, [zA, zB, zC, zD]);
      ctx.fillStyle = wallFill;
      ctx.fill();
      ctx.strokeStyle = cageBorder;
      ctx.stroke();

      // Z elevation gridlines + numeric labels on the leftmost outer cage vertical edge
      ctx.font = '10px "Google Sans Variable", "Google Sans", system-ui, sans-serif';
      const edgeA = proj(frontX, minVal, backZ);
      const edgeB = proj(backX, minVal, frontZ);
      const useEdgeA = edgeA.x <= edgeB.x;
      const zRailX = useEdgeA ? frontX : backX;
      const zRailZ = useEdgeA ? backZ : frontZ;
      const steps = 4;
      for (let s = 0; s <= steps; s++) {
        const v = minVal + (spanY * s) / steps;
        ctx.beginPath();
        const a = proj(backX, v, 0);
        const b = proj(backX, v, maxR);
        const c = proj(0, v, backZ);
        const d = proj(maxC, v, backZ);
        ctx.moveTo(a.x, a.y);
        ctx.lineTo(b.x, b.y);
        ctx.moveTo(c.x, c.y);
        ctx.lineTo(d.x, d.y);
        ctx.strokeStyle = gridMajor;
        ctx.lineWidth = s === 0 ? 1.1 : 0.75;
        ctx.stroke();

        if (width >= 300) {
          const lp = proj(zRailX, v, zRailZ);
          if (lp.x >= 26) {
            const labelX = lp.x - 6;
            const labelY = lp.y;
            ctx.fillStyle = labelColor;
            ctx.textAlign = 'right';
            ctx.textBaseline = 'middle';
            ctx.fillText(formatCompactTick(v, decimals), labelX, labelY);
            if (s === 0) {
              zMinLabelPos = { x: labelX, y: labelY };
            }
          }
        }
      }
    }

    // Floor grid lines aligned with X & Z ticks
    ctx.beginPath();
    for (const cIdx of xTicks) {
      const a = proj(cIdx, minVal, 0);
      const b = proj(cIdx, minVal, maxR);
      ctx.moveTo(a.x, a.y);
      ctx.lineTo(b.x, b.y);
    }
    for (const rIdx of zTicks) {
      const a = proj(0, minVal, rIdx);
      const b = proj(maxC, minVal, rIdx);
      ctx.moveTo(a.x, a.y);
      ctx.lineTo(b.x, b.y);
    }
    ctx.strokeStyle = gridMajor;
    ctx.lineWidth = 0.75;
    ctx.stroke();

    // Floor outer outline
    drawPolygon(ctx, [f00, f10, f11, f01]);
    ctx.strokeStyle = cageBorder;
    ctx.lineWidth = 1.1;
    ctx.stroke();

    // X-axis tick labels along frontZ (de-duped against Z-min label and nearby ticks)
    const xSlopeDownRight = proj(maxC, minVal, frontZ).y >= proj(0, minVal, frontZ).y;
    const xAlign: CanvasTextAlign = xSlopeDownRight ? 'right' : 'left';
    const xTickDx = xSlopeDownRight ? -6 : 6;
    ctx.font = '10px "Google Sans Variable", "Google Sans", system-ui, sans-serif';
    ctx.fillStyle = labelColor;
    ctx.textAlign = xAlign;
    ctx.textBaseline = 'top';
    let lastXLabelPos: { x: number; y: number } | null = null;
    for (const cIdx of xTicks) {
      const pTick = proj(cIdx, minVal, frontZ);
      const lx = Math.max(8, Math.min(width - 8, pTick.x + xTickDx));
      const ly = Math.max(10, Math.min(height - 16, pTick.y + 5));
      if (zMinLabelPos && Math.hypot(lx - zMinLabelPos.x, ly - zMinLabelPos.y) < 26) continue;
      if (lastXLabelPos && Math.hypot(lx - lastXLabelPos.x, ly - lastXLabelPos.y) < 22) continue;
      const rawLbl = effectiveXLabels?.[cIdx] ?? cIdx;
      ctx.fillText(String(rawLbl), lx, ly);
      lastXLabelPos = { x: lx, y: ly };
    }
    if (effectiveXAxisName) {
      const xTitlePos = proj(midX, minVal, frontZ);
      ctx.fillStyle = accentColor;
      ctx.font = '600 10px "Google Sans Variable", "Google Sans", system-ui, sans-serif';
      ctx.textAlign = xAlign;
      ctx.fillText(
        effectiveXAxisName,
        Math.max(12, Math.min(width - 12, xTitlePos.x + (xSlopeDownRight ? -26 : 26))),
        Math.max(14, Math.min(height - 14, xTitlePos.y + 24))
      );
    }

    // Y/Row-axis tick labels along frontX (only for genuine 2D maps)
    if (!is1DRibbon) {
      const labelOnLeft = proj(frontX, minVal, midZ).x < width / 2;
      const yAlign: CanvasTextAlign = labelOnLeft ? 'right' : 'left';
      ctx.font = '10px "Google Sans Variable", "Google Sans", system-ui, sans-serif';
      ctx.fillStyle = labelColor;
      ctx.textAlign = yAlign;
      ctx.textBaseline = 'top';
      let lastYLabelPos: { x: number; y: number } | null = null;
      for (const rIdx of zTicks) {
        const pTick = proj(frontX, minVal, rIdx);
        const lx = Math.max(8, Math.min(width - 8, pTick.x + (labelOnLeft ? -8 : 8)));
        const ly = Math.max(10, Math.min(height - 16, pTick.y + 5));
        if (zMinLabelPos && Math.hypot(lx - zMinLabelPos.x, ly - zMinLabelPos.y) < 26) continue;
        if (lastYLabelPos && Math.hypot(lx - lastYLabelPos.x, ly - lastYLabelPos.y) < 22) continue;
        const rawLbl = effectiveYLabels?.[rIdx] ?? rIdx;
        ctx.fillText(String(rawLbl), lx, ly);
        lastYLabelPos = { x: lx, y: ly };
      }
      if (effectiveYAxisName) {
        const yTitlePos = proj(frontX, minVal, midZ);
        ctx.fillStyle = accentColor;
        ctx.font = '600 10px "Google Sans Variable", "Google Sans", system-ui, sans-serif';
        ctx.textAlign = yAlign;
        ctx.fillText(
          effectiveYAxisName,
          Math.max(12, Math.min(width - 12, yTitlePos.x + (labelOnLeft ? -26 : 26))),
          Math.max(14, Math.min(height - 14, yTitlePos.y + 24))
        );
      }
    }
    ctx.restore();
  }

  // 2. Base ROM Ghost Wireframe (if enabled)
  if (showGhost && renderBaseMatrix) {
    const bRows = renderBaseMatrix.length;
    const bCols = renderBaseMatrix[0].length;
    ctx.save();
    ctx.setLineDash([3, 3]);
    ctx.strokeStyle = isLight ? 'rgba(71, 85, 105, 0.42)' : 'rgba(148, 163, 184, 0.42)';
    ctx.lineWidth = 1;
    for (let r = 0; r < bRows; r++) {
      ctx.beginPath();
      for (let c = 0; c < bCols; c++) {
        const p = proj(c, renderBaseMatrix[r][c], r);
        if (c === 0) ctx.moveTo(p.x, p.y);
        else ctx.lineTo(p.x, p.y);
      }
      ctx.stroke();
    }
    for (let c = 0; c < bCols; c++) {
      ctx.beginPath();
      for (let r = 0; r < bRows; r++) {
        const p = proj(c, renderBaseMatrix[r][c], r);
        if (r === 0) ctx.moveTo(p.x, p.y);
        else ctx.lineTo(p.x, p.y);
      }
      ctx.stroke();
    }
    ctx.restore();
  }

  // 3. Subtle Base Skirt Walls along Front Perimeter (solid CAD volume anchor)
  if (renderMode !== 'wireframe' && showCage) {
    ctx.save();
    const skirtFill = isLight ? 'rgba(100, 116, 139, 0.14)' : 'rgba(56, 189, 248, 0.10)';
    const skirtEdge = isLight ? 'rgba(71, 85, 105, 0.28)' : 'rgba(56, 189, 248, 0.22)';
    ctx.fillStyle = skirtFill;
    ctx.strokeStyle = skirtEdge;
    ctx.lineWidth = 0.8;

    for (let c = 0; c < maxC; c++) {
      const b0 = proj(c, minVal, frontZ);
      const b1 = proj(c + 1, minVal, frontZ);
      const t1 = proj(c + 1, renderMatrix[frontZ][c + 1], frontZ);
      const t0 = proj(c, renderMatrix[frontZ][c], frontZ);
      drawPolygon(ctx, [b0, b1, t1, t0]);
      ctx.fill();
      ctx.stroke();
    }
    for (let r = 0; r < maxR; r++) {
      const b0 = proj(frontX, minVal, r);
      const b1 = proj(frontX, minVal, r + 1);
      const t1 = proj(frontX, renderMatrix[r + 1][frontX], r + 1);
      const t0 = proj(frontX, renderMatrix[r][frontX], r);
      drawPolygon(ctx, [b0, b1, t1, t0]);
      ctx.fill();
      ctx.stroke();
    }
    ctx.restore();
  }

  // 4. Depth-Sorted Sculpted Surface Quads using pre-projected grid buffer (zero per-vertex object churn)
  const projectedGrid = projectMatrixVerticesFlat(
    renderMatrix,
    center,
    camera,
    width,
    height,
    effectiveYScaling,
    params.scratchPool
  );
  const sortedQuads = sortQuadsByDepth(quads, center, camera, effectiveYScaling, params.scratchPool);
  const vRows = projectedGrid.rows;
  const vCols = projectedGrid.cols;
  const vx = projectedGrid.x;
  const vy = projectedGrid.y;

  for (const quad of sortedQuads) {
    const qr = quad.r;
    const qc = quad.c;
    if (qr + 1 >= vRows || qc + 1 >= vCols) continue;
    const i0 = qr * vCols + qc;
    const i1 = i0 + 1;
    const i2 = i0 + vCols + 1;
    const i3 = i0 + vCols;

    ctx.beginPath();
    ctx.moveTo(vx[i0], vy[i0]);
    ctx.lineTo(vx[i1], vy[i1]);
    ctx.lineTo(vx[i2], vy[i2]);
    ctx.lineTo(vx[i3], vy[i3]);
    ctx.closePath();

    const origCorner = mapRenderToOrigCoord(qr, qc);
    const isSelected = Boolean(
      selectedRange &&
        origCorner.r >= selectedRange.minR &&
        origCorner.r <= selectedRange.maxR &&
        origCorner.c >= selectedRange.minC &&
        origCorner.c <= selectedRange.maxC
    );

    if (renderMode === 'wireframe') {
      const strokeColor = getPaletteColor(
        quad.avgValue,
        minVal,
        maxVal,
        activePalette,
        isSelected ? 1.0 : 0.9
      );
      ctx.strokeStyle = isSelected ? accentColor : strokeColor;
      ctx.lineWidth = isSelected ? 1.8 : 1.15;
      ctx.stroke();
    } else {
      const shade = computeQuadShade(quad, effectiveYScaling);
      ctx.fillStyle = getShadedPaletteColor(
        quad.avgValue,
        minVal,
        maxVal,
        activePalette,
        shade,
        isSelected ? 0.98 : 0.92
      );
      ctx.fill();

      if (isSelected) {
        ctx.strokeStyle = accentColor;
        ctx.lineWidth = 1.6;
      } else if (renderMode === 'shaded') {
        ctx.strokeStyle = isLight ? 'rgba(15, 23, 42, 0.32)' : 'rgba(10, 13, 18, 0.55)';
        ctx.lineWidth = 0.8;
      } else {
        ctx.strokeStyle = isLight ? 'rgba(15, 23, 42, 0.12)' : 'rgba(255, 255, 255, 0.08)';
        ctx.lineWidth = 0.45;
      }
      ctx.stroke();
    }
  }

  // 5. Selected Range Vertex Markers
  if (selectedRange) {
    const rMin = Math.max(0, Math.min(selectedRange.minR, selectedRange.maxR));
    const rMax = Math.min(origRows - 1, Math.max(selectedRange.minR, selectedRange.maxR));
    const cMin = Math.max(0, Math.min(selectedRange.minC, selectedRange.maxC));
    const cMax = Math.min(origCols - 1, Math.max(selectedRange.minC, selectedRange.maxC));
    const selCount = (rMax - rMin + 1) * (cMax - cMin + 1);

    for (let r = rMin; r <= rMax; r++) {
      for (let c = cMin; c <= cMax; c++) {
        const val = displayMatrix[r]?.[c];
        if (val === undefined) continue;
        const mapped = mapOrigToRenderCoord(r, c);
        const projTop = proj(mapped.c, val, mapped.r);
        const projBase = proj(mapped.c, minVal, mapped.r);

        if (selCount <= 16) {
          ctx.beginPath();
          ctx.setLineDash([2, 3]);
          ctx.strokeStyle = accentColor;
          ctx.lineWidth = 1.1;
          ctx.moveTo(projBase.x, projBase.y);
          ctx.lineTo(projTop.x, projTop.y);
          ctx.stroke();
          ctx.setLineDash([]);
        }

        ctx.beginPath();
        ctx.arc(projTop.x, projTop.y, selCount <= 4 ? 4.5 : 3.0, 0, Math.PI * 2);
        ctx.fillStyle = isLight ? '#FFFFFF' : '#0A0D12';
        ctx.fill();
        ctx.strokeStyle = accentColor;
        ctx.lineWidth = 1.8;
        ctx.stroke();
      }
    }
  }

  ctx.restore();
  return projectedGrid;
}
