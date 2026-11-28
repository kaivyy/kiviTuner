/** Pure clamping and auto-collapse threshold calculations for resizable panels and split views. */

export interface PanelResizeInput {
  rawWidth: number;
  minWidth: number;
  maxWidth: number;
  collapseThreshold?: number;
  minPreviewWidth?: number;
}

export interface PanelResizeOutcome {
  width: number;
  willCollapse: boolean;
}

export function computePanelResize({
  rawWidth,
  minWidth,
  maxWidth,
  collapseThreshold,
  minPreviewWidth,
}: PanelResizeInput): PanelResizeOutcome {
  if (!Number.isFinite(rawWidth)) {
    return { width: minWidth, willCollapse: false };
  }
  const safeMax = Math.max(minWidth, maxWidth);
  if (collapseThreshold !== undefined && rawWidth < collapseThreshold) {
    const floorW = Math.max(96, Math.min(minPreviewWidth ?? collapseThreshold, minWidth));
    return {
      width: Math.max(floorW, Math.round(rawWidth)),
      willCollapse: true,
    };
  }
  return {
    width: Math.round(Math.max(minWidth, Math.min(safeMax, rawWidth))),
    willCollapse: false,
  };
}

export interface SplitRatioInput {
  pointerPos: number;
  containerStart: number;
  containerSize: number;
  minRatio?: number;
  maxRatio?: number;
}

export function computeSplitRatio({
  pointerPos,
  containerStart,
  containerSize,
  minRatio = 0.25,
  maxRatio = 0.75,
}: SplitRatioInput): number {
  if (!Number.isFinite(containerSize) || containerSize <= 0) {
    return 0.5;
  }
  if (!Number.isFinite(pointerPos) || !Number.isFinite(containerStart)) {
    return 0.5;
  }
  const lo = Math.max(0.1, Math.min(minRatio, maxRatio));
  const hi = Math.min(0.9, Math.max(minRatio, maxRatio));
  const raw = (pointerPos - containerStart) / containerSize;
  return Number(Math.max(lo, Math.min(hi, raw)).toFixed(4));
}

export interface DockedPanelsClampInput {
  viewportWidth: number;
  railWidth: number;
  minMainWidth: number;
  explorerOpen: boolean;
  explorerWidth: number;
  explorerMin: number;
  explorerMax: number;
  explorerResizing: boolean;
  rightOpen: boolean;
  rightWidth: number;
  rightMin: number;
  rightMax: number;
  rightResizing: boolean;
}

export interface DockedPanelsClampOutput {
  explorerWidth: number;
  rightWidth: number;
  explorerMaxAllowed: number;
  rightMaxAllowed: number;
}

/**
 * Keeps docked sidebars proportioned inside desktop viewports (`>= 1024px`) so `main`
 * always retains at least `minMainWidth`, without interrupting an active auto-collapse drag.
 */
export function clampDockedPanelWidths(input: DockedPanelsClampInput): DockedPanelsClampOutput {
  const {
    viewportWidth,
    railWidth,
    minMainWidth,
    explorerOpen,
    explorerWidth,
    explorerMin,
    explorerMax,
    explorerResizing,
    rightOpen,
    rightWidth,
    rightMin,
    rightMax,
    rightResizing,
  } = input;

  if (!Number.isFinite(viewportWidth) || viewportWidth < 1024) {
    return {
      explorerWidth: Math.round(explorerWidth),
      rightWidth: Math.round(rightWidth),
      explorerMaxAllowed: explorerMax,
      rightMaxAllowed: rightMax,
    };
  }

  const budget = Math.max(0, viewportWidth - railWidth - minMainWidth);
  const expFloor = Math.min(explorerMin, budget);
  const rightFloor = Math.min(rightMin, budget);

  const explorerMaxAllowed = Math.max(
    expFloor,
    Math.min(explorerMax, Math.floor(budget - (rightOpen ? rightFloor : 0)))
  );
  const rightMaxAllowed = Math.max(
    rightFloor,
    Math.min(rightMax, Math.floor(budget - (explorerOpen ? expFloor : 0)))
  );

  let nextExplorer = explorerOpen ? explorerWidth : 0;
  let nextRight = rightOpen ? rightWidth : 0;

  if (explorerOpen && rightOpen && nextExplorer + nextRight > budget) {
    const excess = nextExplorer + nextRight - budget;
    if (explorerResizing) {
      nextRight = Math.max(rightFloor, Math.round(rightWidth - excess));
      const leftover = Math.max(0, nextExplorer + nextRight - budget);
      nextExplorer = Math.round(Math.max(Math.min(nextExplorer, explorerMaxAllowed), nextExplorer - leftover));
    } else if (rightResizing) {
      nextExplorer = Math.max(expFloor, Math.round(explorerWidth - excess));
      const leftover = Math.max(0, nextExplorer + nextRight - budget);
      nextRight = Math.round(Math.max(Math.min(nextRight, rightMaxAllowed), nextRight - leftover));
    } else {
      const flexExp = Math.max(0, nextExplorer - expFloor);
      const flexRight = Math.max(0, nextRight - rightFloor);
      const totalFlex = flexExp + flexRight;
      if (totalFlex > 0) {
        const expShare = Math.round(excess * (flexExp / totalFlex));
        nextExplorer = Math.max(expFloor, Math.round(nextExplorer - expShare));
        nextRight = Math.max(rightFloor, Math.round(budget - nextExplorer));
      } else {
        const half = Math.floor(budget / 2);
        nextExplorer = half;
        nextRight = Math.max(0, budget - half);
      }
    }
  } else {
    if (explorerOpen && !explorerResizing) {
      nextExplorer = Math.max(expFloor, Math.min(explorerMaxAllowed, Math.round(explorerWidth)));
    }
    if (rightOpen && !rightResizing) {
      nextRight = Math.max(rightFloor, Math.min(rightMaxAllowed, Math.round(rightWidth)));
    }
  }

  return {
    explorerWidth: explorerOpen ? Math.round(nextExplorer) : Math.round(explorerWidth),
    rightWidth: rightOpen ? Math.round(nextRight) : Math.round(rightWidth),
    explorerMaxAllowed,
    rightMaxAllowed,
  };
}
