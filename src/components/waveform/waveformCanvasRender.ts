import type { DetectedMapCandidate, DiffRegion } from '../../types/kivi';
import type { BoundedEffectCache } from '../../lib/canvasLifecycle';
import type { WaveformBuckets } from '../../lib/bridge/windowBridge';

let nextWaveformObjId = 1;
const waveformObjIds = new WeakMap<object, number>();
function getWaveformObjId(obj: unknown): number {
  if (!obj || (typeof obj !== 'object' && typeof obj !== 'function')) return 0;
  const rec = obj as object;
  let id = waveformObjIds.get(rec);
  if (id === undefined) {
    id = nextWaveformObjId++;
    waveformObjIds.set(rec, id);
  }
  return id;
}

export function buildWaveformStaticKey(
  params: RenderWaveformBaseParams | RenderWaveformFrameParams,
  dpr: number
): string {
  return [
    params.width,
    params.height,
    dpr,
    params.theme,
    params.is16Bit ? 1 : 0,
    params.isBigEndian ? 1 : 0,
    params.totalSamples,
    params.zoom,
    params.pitch,
    params.viewOffset,
    params.stepBytes,
    params.zoomSlice ? `${params.zoomSlice.start}:${params.zoomSlice.bytes.length}` : 'none',
    getWaveformObjId(params.zoomSlice?.bytes ?? null),
    getWaveformObjId(params.data),
    getWaveformObjId(params.windowBuckets),
    getWaveformObjId(params.detectedCandidates),
    getWaveformObjId(params.diffRegions),
  ].join('|');
}

export interface RenderWaveformFrameParams {
  canvas: HTMLCanvasElement;
  width: number;
  height: number;
  theme: string;
  is16Bit: boolean;
  isBigEndian?: boolean;
  totalSamples: number;
  zoom: number;
  pitch: number;
  viewOffset: number;
  windowBuckets: WaveformBuckets | null;
  zoomSlice?: { start: number; bytes: Uint8Array } | null;
  data: Uint8Array | null;
  getSample: (sampleIdx: number) => number;
  detectedCandidates?: DetectedMapCandidate[];
  diffRegions?: DiffRegion[];
  dragState: {
    isDragging: boolean;
    mode: 'select' | 'pan';
    startX: number;
    currentX: number;
    initialOffset: number;
  } | null;
  snapToPitch: boolean;
  selectedRange: { start: number; end: number } | null;
  stepBytes: number;
}

export type RenderWaveformBaseParams = Omit<
  RenderWaveformFrameParams,
  'dragState' | 'snapToPitch' | 'selectedRange'
> & {
  baseLayerCache?: BoundedEffectCache;
};

export interface RenderWaveformOverlayParams {
  canvas: HTMLCanvasElement;
  width: number;
  height: number;
  totalSamples: number;
  zoom: number;
  pitch: number;
  viewOffset: number;
  dragState: RenderWaveformFrameParams['dragState'];
  snapToPitch: boolean;
  selectedRange: { start: number; end: number } | null;
  stepBytes: number;
}

function ensureWaveformCanvasSize(
  canvas: HTMLCanvasElement,
  width: number,
  h: number
): { dpr: number; targetW: number; targetH: number } {
  const dpr = Math.min(window.devicePixelRatio || 1, 2);
  const targetW = Math.max(1, Math.floor(width * dpr));
  const targetH = Math.max(1, Math.floor(h * dpr));
  if (canvas.width !== targetW || canvas.height !== targetH) {
    canvas.width = targetW;
    canvas.height = targetH;
  }
  return { dpr, targetW, targetH };
}

function strokeRectSafe(
  ctx: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number
): void {
  if (typeof ctx.strokeRect === 'function') {
    ctx.strokeRect(x, y, w, h);
    return;
  }
  ctx.beginPath();
  ctx.moveTo(x, y);
  ctx.lineTo(x + w, y);
  ctx.lineTo(x + w, y + h);
  ctx.lineTo(x, y + h);
  ctx.closePath();
  ctx.stroke();
}

function drawWaveformEmptyState(
  ctx: CanvasRenderingContext2D,
  dpr: number,
  width: number,
  h: number,
  bgHex: string,
  labelHex: string
): void {
  ctx.save();
  ctx.scale(dpr, dpr);
  ctx.fillStyle = bgHex;
  ctx.fillRect(0, 0, width, h);
  ctx.fillStyle = labelHex;
  ctx.font = '12px "Google Sans Variable", "Google Sans", sans-serif';
  ctx.textAlign = 'center';
  ctx.textBaseline = 'middle';
  ctx.fillText('No binary ROM data loaded in viewport', width / 2, h / 2);
  ctx.restore();
}

function drawWaveformSelectionOverlay(
  ctx: CanvasRenderingContext2D,
  dpr: number,
  params: Omit<RenderWaveformOverlayParams, 'canvas'>
): void {
  const {
    width,
    height: h,
    totalSamples,
    zoom,
    pitch,
    viewOffset,
    dragState,
    snapToPitch,
    selectedRange,
    stepBytes,
  } = params;
  const topMargin = 22;
  const bottomMargin = 26;
  const plotHeight = Math.max(10, h - topMargin - bottomMargin);
  const effectiveZoom = Math.max(1, zoom);

  const activeSelection = (() => {
    if (dragState && dragState.mode === 'select') {
      const s1 = Math.floor(viewOffset + (dragState.startX / width) * effectiveZoom);
      const s2 = Math.floor(viewOffset + (dragState.currentX / width) * effectiveZoom);
      let start = Math.max(0, Math.min(s1, s2));
      let end = Math.min(totalSamples - 1, Math.max(s1, s2));

      if (snapToPitch && pitch > 1) {
        start = Math.floor(start / pitch) * pitch;
        end = Math.min(totalSamples - 1, Math.ceil((end + 1) / pitch) * pitch - 1);
      }
      return { start, end };
    }
    return selectedRange;
  })();

  if (!activeSelection || activeSelection.start > activeSelection.end) {
    return;
  }

  ctx.save();
  ctx.scale(dpr, dpr);

  const x1 = ((activeSelection.start - viewOffset) / effectiveZoom) * width;
  const x2 = (((activeSelection.end + 1) - viewOffset) / effectiveZoom) * width;

  const boxX = Math.max(0, Math.min(x1, x2));
  const boxW = Math.min(width - boxX, Math.abs(x2 - x1));

  if (boxW > 0 && boxX < width && boxX + boxW > 0) {
    ctx.fillStyle = 'rgba(56, 189, 248, 0.2)';
    ctx.fillRect(boxX, topMargin, boxW, plotHeight);

    ctx.strokeStyle = '#38bdf8';
    ctx.lineWidth = 1.5;
    strokeRectSafe(ctx, boxX, topMargin, boxW, plotHeight);

    const selSamples = activeSelection.end - activeSelection.start + 1;
    const selBytes = selSamples * stepBytes;
    const selRows = pitch > 0 ? (selSamples / pitch).toFixed(selSamples % pitch === 0 ? 0 : 1) : '-';

    const badgeText = `${selBytes} B (${selRows}×${pitch} cols) [0x${(activeSelection.start * stepBytes).toString(16).toUpperCase()}..0x${((activeSelection.end + 1) * stepBytes).toString(16).toUpperCase()}]`;

    ctx.font = '10px "Google Sans Variable", "Google Sans", sans-serif';
    const textWidth =
      typeof ctx.measureText === 'function'
        ? ctx.measureText(badgeText).width
        : badgeText.length * 6;
    const badgeW = textWidth + 12;
    const badgeX = Math.max(4, Math.min(width - badgeW - 4, boxX));

    ctx.fillStyle = 'rgba(15, 23, 42, 0.85)';
    ctx.fillRect(badgeX, topMargin + 4, badgeW, 16);
    ctx.strokeStyle = '#38bdf8';
    ctx.lineWidth = 1;
    strokeRectSafe(ctx, badgeX, topMargin + 4, badgeW, 16);

    ctx.fillStyle = '#38bdf8';
    ctx.textAlign = 'left';
    ctx.fillText(badgeText, badgeX + 6, topMargin + 15);
  }

  ctx.restore();
}

export function renderWaveformBaseCanvas(params: RenderWaveformBaseParams): void {
  const {
    canvas,
    width,
    height: h,
    theme,
    is16Bit,
    totalSamples,
    zoom,
    pitch,
    viewOffset,
    windowBuckets,
    data,
    getSample,
    detectedCandidates,
    diffRegions,
    stepBytes,
    baseLayerCache,
  } = params;
  const ctx = canvas.getContext('2d', { alpha: false }) ?? canvas.getContext('2d');
  if (!ctx) return;

  const { dpr, targetW, targetH } = ensureWaveformCanvasSize(canvas, width, h);
  const isLight = theme === 'light';
  const bgHex = isLight ? '#F8FAFC' : '#0A0D12';
  const gridHex = isLight ? '#E2E8F0' : '#1E293B';
  const majorGridHex = isLight ? '#CBD5E1' : '#334155';
  const labelHex = isLight ? '#475569' : '#94A3B8';
  const waveHex = isLight ? '#0369A1' : '#38BDF8';

  if (totalSamples === 0) {
    drawWaveformEmptyState(ctx, dpr, width, h, bgHex, labelHex);
    return;
  }

  const canCache =
    Boolean(baseLayerCache) && typeof document !== 'undefined' && typeof ctx.drawImage === 'function';
  if (canCache && baseLayerCache) {
    baseLayerCache.syncDpr(dpr);
    const staticKey = buildWaveformStaticKey(params, dpr);
    const cached = baseLayerCache.get(staticKey);
    if (cached && cached.width === targetW && cached.height === targetH) {
      ctx.drawImage(cached, 0, 0, canvas.width, canvas.height);
      return;
    }
  }

  const topMargin = 22;
  const bottomMargin = 26;
  const plotHeight = Math.max(10, h - topMargin - bottomMargin);
  const maxVal = is16Bit ? 65535 : 255;
  const effectiveZoom = Math.max(1, zoom);
  const step = effectiveZoom / width;

  drawWaveformStaticLayers({
    ctx,
    dpr,
    width,
    h,
    topMargin,
    plotHeight,
    maxVal,
    effectiveZoom,
    step,
    is16Bit,
    isLight,
    bgHex,
    gridHex,
    majorGridHex,
    labelHex,
    waveHex,
    totalSamples,
    pitch,
    viewOffset,
    stepBytes,
    windowBuckets,
    data,
    getSample,
    detectedCandidates,
    diffRegions,
  });

  if (canCache && baseLayerCache) {
    const offscreen = document.createElement('canvas');
    offscreen.width = targetW;
    offscreen.height = targetH;
    const offCtx = offscreen.getContext('2d', { alpha: false }) ?? offscreen.getContext('2d');
    if (offCtx && typeof offCtx.drawImage === 'function') {
      offCtx.drawImage(canvas, 0, 0);
      baseLayerCache.set(buildWaveformStaticKey(params, dpr), offscreen);
    }
  }
}

export function renderWaveformOverlayCanvas(params: RenderWaveformOverlayParams): void {
  const { canvas, width, height: h, totalSamples, dragState, selectedRange } = params;
  const ctx = canvas.getContext('2d');
  if (!ctx) return;

  const { dpr } = ensureWaveformCanvasSize(canvas, width, h);
  ctx.clearRect(0, 0, canvas.width, canvas.height);

  if (totalSamples === 0) return;
  const hasDrag = Boolean(dragState && dragState.mode === 'select');
  const hasSel = Boolean(selectedRange && selectedRange.start <= selectedRange.end);
  if (!hasDrag && !hasSel) return;

  drawWaveformSelectionOverlay(ctx, dpr, params);
}

function drawWaveformStaticLayers({
  ctx,
  dpr,
  width,
  h,
  topMargin,
  plotHeight,
  maxVal,
  effectiveZoom,
  step,
  is16Bit,
  isLight,
  bgHex,
  gridHex,
  majorGridHex,
  labelHex,
  waveHex,
  totalSamples,
  pitch,
  viewOffset,
  stepBytes,
  windowBuckets,
  data,
  getSample,
  detectedCandidates,
  diffRegions,
}: {
  ctx: CanvasRenderingContext2D;
  dpr: number;
  width: number;
  h: number;
  topMargin: number;
  plotHeight: number;
  maxVal: number;
  effectiveZoom: number;
  step: number;
  is16Bit: boolean;
  isLight: boolean;
  bgHex: string;
  gridHex: string;
  majorGridHex: string;
  labelHex: string;
  waveHex: string;
  totalSamples: number;
  pitch: number;
  viewOffset: number;
  stepBytes: number;
  windowBuckets: WaveformBuckets | null;
  data: Uint8Array | null;
  getSample: (sampleIdx: number) => number;
  detectedCandidates?: DetectedMapCandidate[];
  diffRegions?: DiffRegion[];
}): void {
  ctx.save();
  ctx.scale(dpr, dpr);

  ctx.fillStyle = bgHex;
  ctx.fillRect(0, 0, width, h);

  // Amplitude horizontal guide lines (0%, 25%, 50%, 75%, 100%)
  ctx.strokeStyle = gridHex;
  ctx.lineWidth = 1;
  ctx.font = '10px "Google Sans Variable", "Google Sans", sans-serif';
  ctx.fillStyle = labelHex;
  ctx.textBaseline = 'middle';

  const gridSteps = [0, 0.25, 0.5, 0.75, 1.0];
  for (const ratio of gridSteps) {
    const y = topMargin + plotHeight - ratio * plotHeight;
    ctx.beginPath();
    ctx.moveTo(36, y);
    ctx.lineTo(width, y);
    ctx.stroke();

    const valLabel = Math.round(ratio * maxVal);
    ctx.fillText(is16Bit ? `0x${valLabel.toString(16).toUpperCase().padStart(4, '0')}` : `${valLabel}`, 2, y);
  }

  // 1. Column Pitch Guides (strobe vertical grid)
  if (pitch > 0) {
    const pixelsPerPitch = (pitch / effectiveZoom) * width;
    let stride = 1;
    if (pixelsPerPitch < 4) stride = 16;
    else if (pixelsPerPitch < 12) stride = 8;
    else if (pixelsPerPitch < 24) stride = 4;

    const firstK = Math.floor(viewOffset / pitch);
    const lastK = Math.ceil((viewOffset + effectiveZoom) / pitch);

    ctx.save();
    for (let k = firstK; k <= lastK; k++) {
      if (k % stride !== 0) continue;
      const sampleIdx = k * pitch;
      const x = ((sampleIdx - viewOffset) / effectiveZoom) * width;
      if (x < 0 || x > width) continue;

      const isMajor = k % (stride * 4) === 0;
      ctx.strokeStyle = isMajor ? majorGridHex : gridHex;
      ctx.lineWidth = isMajor ? 1.2 : 0.8;
      ctx.setLineDash(isMajor ? [] : [3, 3]);

      ctx.beginPath();
      ctx.moveTo(x, topMargin);
      ctx.lineTo(x, topMargin + plotHeight);
      ctx.stroke();

      if (pixelsPerPitch >= 28 && isMajor) {
        ctx.fillStyle = labelHex;
        ctx.font = '9px "Google Sans Variable", "Google Sans", sans-serif';
        ctx.textAlign = 'center';
        ctx.fillText(`R${k}`, x, 12);
      }
    }
    ctx.restore();
  }

  // 2. Waveform Signal Rendering (LoD Virtualization via Rust buckets or browser slice)
  const samplesPerPixel = effectiveZoom / width;

  if (samplesPerPixel > 2) {
    if (windowBuckets && windowBuckets.buckets.length > 0 && (!data || data.length === 0 || windowBuckets.buckets.length >= width * 0.5)) {
      const bCount = windowBuckets.buckets.length;
      ctx.fillStyle = waveHex;
      for (let x = 0; x < width; x++) {
        const bIdx = Math.min(bCount - 1, Math.floor((x / width) * bCount));
        const bucket = windowBuckets.buckets[bIdx];
        const minY = topMargin + plotHeight - (bucket.max / 255) * plotHeight;
        const maxY = topMargin + plotHeight - (bucket.min / 255) * plotHeight;
        const barHeight = Math.max(1.2, maxY - minY);
        ctx.fillRect(x, minY, 1, barHeight);
      }
    } else {
      ctx.fillStyle = waveHex;
      for (let x = 0; x < width; x++) {
        const sStart = Math.floor(viewOffset + x * samplesPerPixel);
        const sEnd = Math.min(totalSamples, Math.floor(viewOffset + (x + 1) * samplesPerPixel));
        if (sStart >= totalSamples) break;

        let bucketMin = getSample(sStart);
        let bucketMax = bucketMin;

        for (let s = sStart + 1; s < sEnd; s++) {
          const val = getSample(s);
          if (val < bucketMin) bucketMin = val;
          if (val > bucketMax) bucketMax = val;
        }

        const minY = topMargin + plotHeight - (bucketMax / maxVal) * plotHeight;
        const maxY = topMargin + plotHeight - (bucketMin / maxVal) * plotHeight;
        const barHeight = Math.max(1.2, maxY - minY);
        ctx.fillRect(x, minY, 1, barHeight);
      }
    }
  } else {
    ctx.beginPath();
    ctx.strokeStyle = waveHex;
    ctx.lineWidth = 1.4;
    ctx.lineJoin = 'round';

    let started = false;
    for (let x = 0; x < width; x++) {
      const sIdx = Math.floor(viewOffset + x * step);
      if (sIdx >= totalSamples) break;

      const val = getSample(sIdx);
      const y = topMargin + plotHeight - (val / maxVal) * plotHeight;

      if (!started) {
        ctx.moveTo(x, y);
        started = true;
      } else {
        ctx.lineTo(x, y);
      }
    }
    ctx.stroke();

    if (samplesPerPixel < 0.3) {
      ctx.fillStyle = '#7dd3fc';
      for (let x = 0; x < width; x++) {
        const sIdx = Math.floor(viewOffset + x * step);
        if (sIdx >= totalSamples) break;

        const sampleScreenX = ((sIdx - viewOffset) / effectiveZoom) * width;
        if (Math.abs(sampleScreenX - x) < 0.5) {
          const val = getSample(sIdx);
          const y = topMargin + plotHeight - (val / maxVal) * plotHeight;
          ctx.beginPath();
          ctx.arc(sampleScreenX, y, 2.5, 0, Math.PI * 2);
          ctx.fill();
        }
      }
    }
  }

  // 2.5 Detected Map Candidates Overlay (amber instrument highlight)
  if (detectedCandidates && detectedCandidates.length > 0) {
    ctx.save();
    for (const candidate of detectedCandidates) {
      const sStart = Math.floor(candidate.start_addr / stepBytes);
      const sEnd = Math.floor(candidate.end_addr / stepBytes);
      if (sEnd < viewOffset || sStart > viewOffset + effectiveZoom) continue;

      const x1 = ((sStart - viewOffset) / effectiveZoom) * width;
      const x2 = ((sEnd - viewOffset) / effectiveZoom) * width;
      const boxX = Math.max(0, Math.min(x1, x2));
      const boxW = Math.max(2, Math.min(width - boxX, Math.abs(x2 - x1)));

      ctx.fillStyle = 'rgba(245, 158, 11, 0.20)';
      ctx.fillRect(boxX, topMargin, boxW, plotHeight);
      ctx.strokeStyle = 'rgba(245, 158, 11, 0.75)';
      ctx.lineWidth = 1.2;
      ctx.strokeRect(boxX, topMargin, boxW, plotHeight);

      const tagText = `${candidate.cols}x${candidate.rows} (${candidate.confidence}%)`;
      ctx.font = '9px "Google Sans Variable", "Google Sans", sans-serif';
      const tagW = ctx.measureText(tagText).width + 8;
      if (boxW >= 20) {
        const tagX = Math.max(2, Math.min(width - tagW - 2, boxX + 2));
        ctx.fillStyle = isLight ? 'rgba(255, 255, 255, 0.92)' : 'rgba(17, 22, 31, 0.92)';
        ctx.fillRect(tagX, topMargin + 2, tagW, 14);
        ctx.strokeStyle = isLight ? 'rgba(180, 83, 9, 0.7)' : 'rgba(251, 191, 36, 0.65)';
        ctx.lineWidth = 1;
        ctx.strokeRect(tagX, topMargin + 2, tagW, 14);
        ctx.fillStyle = isLight ? '#92400E' : '#FBBF24';
        ctx.textAlign = 'left';
        ctx.fillText(tagText, tagX + 4, topMargin + 12);
      }
    }
    ctx.restore();
  }

  // 2.6 Binary Diff Regions Overlay (red/orange)
  if (diffRegions && diffRegions.length > 0) {
    ctx.save();
    for (const region of diffRegions) {
      const sStart = Math.floor(region.start_addr / stepBytes);
      const sEnd = Math.floor(region.end_addr / stepBytes);
      if (sEnd < viewOffset || sStart > viewOffset + effectiveZoom) continue;

      const x1 = ((sStart - viewOffset) / effectiveZoom) * width;
      const x2 = ((sEnd - viewOffset) / effectiveZoom) * width;
      const boxX = Math.max(0, Math.min(x1, x2));
      const boxW = Math.max(2, Math.min(width - boxX, Math.abs(x2 - x1)));

      ctx.fillStyle = 'rgba(239, 68, 68, 0.25)';
      ctx.fillRect(boxX, topMargin, boxW, plotHeight);
      ctx.strokeStyle = 'rgba(239, 68, 68, 0.75)';
      ctx.lineWidth = 1.2;
      ctx.strokeRect(boxX, topMargin, boxW, plotHeight);

      const tagText = `Diff: ${region.byte_len}B (Δ${region.max_abs_delta})`;
      ctx.font = '9px "Google Sans Variable", "Google Sans", sans-serif';
      const tagW = ctx.measureText(tagText).width + 8;
      if (boxW >= 20) {
        const tagX = Math.max(2, Math.min(width - tagW - 2, boxX + 2));
        ctx.fillStyle = 'rgba(38, 15, 15, 0.85)';
        ctx.fillRect(tagX, topMargin + 18, tagW, 14);
        ctx.strokeStyle = 'rgba(239, 68, 68, 0.7)';
        ctx.lineWidth = 1;
        ctx.strokeRect(tagX, topMargin + 18, tagW, 14);
        ctx.fillStyle = '#f87171';
        ctx.textAlign = 'left';
        ctx.fillText(tagText, tagX + 4, topMargin + 28);
      }
    }
    ctx.restore();
  }

  // 5. Bottom Address Timeline / Ruler
  ctx.strokeStyle = majorGridHex;
  ctx.lineWidth = 1;
  ctx.beginPath();
  ctx.moveTo(0, topMargin + plotHeight);
  ctx.lineTo(width, topMargin + plotHeight);
  ctx.stroke();

  ctx.fillStyle = labelHex;
  ctx.font = '9px "Google Sans Variable", "Google Sans", sans-serif';
  ctx.textAlign = 'left';

  const tickCount = 6;
  for (let i = 0; i <= tickCount; i++) {
    const tx = (i / tickCount) * width;
    const tSample = Math.floor(viewOffset + (i / tickCount) * effectiveZoom);
    const tByte = tSample * stepBytes;

    ctx.beginPath();
    ctx.moveTo(tx, topMargin + plotHeight);
    ctx.lineTo(tx, topMargin + plotHeight + 4);
    ctx.stroke();

    const addrStr = `0x${tByte.toString(16).toUpperCase().padStart(6, '0')}`;
    const labelX = Math.max(2, Math.min(width - 55, tx - 2));
    ctx.fillText(addrStr, labelX, h - 8);
  }

  ctx.restore();
}
