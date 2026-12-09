import React from 'react';
import {
  Compass,
  Hand,
  Layers,
  MoveVertical,
  RotateCcw,
  Sliders,
  ZoomIn,
  ZoomOut,
} from 'lucide-react';
import type { SurfacePalette } from '../../../lib/surface3d';
import { formatShortcutCombo } from '../../../lib/keyboardPlatform';
import { ViewportIconMenu, ViewportIconPopover } from './ViewportOverlayControls';
import {
  formatCompactTick,
  type CameraPresetKey,
  type SurfaceRenderMode,
} from './surface3dCanvasRenderer';

export interface Surface3DOverlayHudProps {
  activeCellCoord: { r: number; c: number } | null;
  activeCellValue: number | string | null | undefined;
  activeDelta: number | null;
  decimals: number;
  unit: string;
  xLabels?: (string | number)[];
  yLabels?: (string | number)[];
  readOnly: boolean;
  panMode: boolean;
  onTogglePanMode: () => void;
  vertexDragMode: boolean;
  onToggleVertexDragMode: () => void;
  activePreset: CameraPresetKey | null;
  applyPreset: (preset: CameraPresetKey) => void;
  handleResetCamera: () => void;
  renderMode: SurfaceRenderMode;
  setRenderMode: React.Dispatch<React.SetStateAction<SurfaceRenderMode>>;
  showCage: boolean;
  setShowCage: React.Dispatch<React.SetStateAction<boolean>>;
  renderBaseMatrix?: number[][];
  showGhost: boolean;
  setShowGhost: React.Dispatch<React.SetStateAction<boolean>>;
  showColorScale: boolean;
  setShowColorScale: React.Dispatch<React.SetStateAction<boolean>>;
  activePalette: SurfacePalette;
  setActivePalette: React.Dispatch<React.SetStateAction<SurfacePalette>>;
  initialPalette: SurfacePalette;
  elevationMultiplier: number;
  setElevationMultiplier: React.Dispatch<React.SetStateAction<number>>;
  extremes: { min: number; max: number };
  colorScaleGradient: string;
  handleZoom: (factor: number) => void;
}

export const Surface3DOverlayHud: React.FC<Surface3DOverlayHudProps> = ({
  activeCellCoord,
  activeCellValue,
  activeDelta,
  decimals,
  unit,
  xLabels,
  yLabels,
  readOnly,
  panMode,
  onTogglePanMode,
  vertexDragMode,
  onToggleVertexDragMode,
  activePreset,
  applyPreset,
  handleResetCamera,
  renderMode,
  setRenderMode,
  showCage,
  setShowCage,
  renderBaseMatrix,
  showGhost,
  setShowGhost,
  showColorScale,
  setShowColorScale,
  activePalette,
  setActivePalette,
  initialPalette,
  elevationMultiplier,
  setElevationMultiplier,
  extremes,
  colorScaleGradient,
  handleZoom,
}) => (
  <>
      {/* Ultra-Compact Top-Left Cell Readout Pill */}
      {activeCellCoord && activeCellValue !== null && activeCellValue !== undefined && (
        <div
          data-testid="surface3d-cell-pill"
          className="kivi-panel-surface pointer-events-none absolute top-2 left-2 z-10 flex max-w-[calc(100%-156px)] flex-wrap items-center gap-x-2 gap-y-0.5 rounded-md bg-kiviSurface/95 px-2 py-1 font-sans text-[11px] tabular-nums"
        >
          <span className="text-[10px] text-kiviMuted">
            [{activeCellCoord.r},{activeCellCoord.c}]
          </span>
          <span className="font-semibold text-kiviAccent">
            {typeof activeCellValue === 'number'
              ? Number.isFinite(activeCellValue)
                ? activeCellValue.toFixed(decimals)
                : '--'
              : activeCellValue}
            {unit &&
            activeCellValue !== '--' &&
            !(typeof activeCellValue === 'number' && !Number.isFinite(activeCellValue)) ? (
              <span className="ml-1 text-[10px] font-normal text-kiviSecondary">{unit}</span>
            ) : null}
          </span>
          <span className="text-[10px] text-kiviSecondary">
            {xLabels?.[activeCellCoord.c] ?? activeCellCoord.c} &middot;{' '}
            {yLabels?.[activeCellCoord.r] ?? activeCellCoord.r}
          </span>
          {activeDelta !== null && Math.abs(activeDelta) > 1e-6 && (
            <span
              className={`text-[10px] font-semibold ${
                activeDelta > 0 ? 'text-kiviGreen' : 'text-kiviRed'
              }`}
            >
              {activeDelta > 0
                ? `+${activeDelta.toFixed(decimals)}`
                : activeDelta.toFixed(decimals)}
            </span>
          )}
        </div>
      )}

      {/* Top-Right Craftlab Click-to-Expand 3D Controls */}
      <div
        data-testid="surface3d-overlay-controls"
        className="absolute top-2 right-2 z-20 flex items-center gap-1"
      >
        <button
          type="button"
          aria-label="Pan View Mode (Free Move)"
          aria-pressed={panMode}
          data-testid="surface3d-pan-toggle"
          title="Free Pan / Move view (or Middle-click / Right-click / Shift+Drag)"
          onClick={onTogglePanMode}
          className={`flex h-7 w-7 items-center justify-center rounded-lg border transition-colors ${
            panMode
              ? 'border-kiviAccent bg-kiviAccent text-kiviAccentFg'
              : 'border-kiviBorder/70 bg-kiviSurface/95 text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk'
          }`}
        >
          <Hand className="h-3.5 w-3.5" />
        </button>

        <button
          type="button"
          disabled={readOnly}
          aria-label="Drag Z Vertex Mode"
          aria-pressed={vertexDragMode}
          data-testid="surface3d-drag-toggle"
          title={`Drag surface vertices along Z axis (or hold ${formatShortcutCombo('Alt+Drag')})`}
          onClick={onToggleVertexDragMode}
          className={`flex h-7 w-7 items-center justify-center rounded-lg border transition-colors disabled:opacity-40 ${
            vertexDragMode
              ? 'border-kiviAccent bg-kiviAccent text-kiviAccentFg'
              : 'border-kiviBorder/70 bg-kiviSurface/95 text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk'
          }`}
        >
          <MoveVertical className="h-3.5 w-3.5" />
        </button>

        <ViewportIconMenu<CameraPresetKey>
          testId="surface3d-camera-menu"
          ariaLabel="3D Camera View"
          headerLabel="Camera Angle"
          icon={<Compass className="h-3.5 w-3.5" />}
          value={activePreset}
          onSelect={applyPreset}
          extraAction={{ label: 'Reset View', onClick: handleResetCamera }}
          items={[
            { value: 'ISOMETRIC', label: 'Isometric', badge: 'Iso' },
            { value: 'TOP_DOWN', label: 'Top Plan', badge: 'Top' },
            { value: 'FRONT_RPM', label: 'Front Profile', badge: 'X' },
            { value: 'SIDE_TPS', label: 'Side Profile', badge: 'Y' },
          ]}
        />

        <ViewportIconPopover
          testId="surface3d-layers-popover"
          ariaLabel="3D Display Options"
          headerLabel="3D Surface Options"
          icon={<Layers className="h-3.5 w-3.5" />}
          active={renderMode !== 'shaded' || !showCage || activePalette !== initialPalette || Math.abs(elevationMultiplier - 1.0) > 0.05}
          popupWidth={238}
        >
          <div className="space-y-2.5 text-[11px]">
            <div>
              <div className="mb-1 text-[10px] font-semibold uppercase tracking-wider text-kiviMuted">
                Surface Mode
              </div>
              <div className="grid grid-cols-3 gap-1 rounded-md bg-kiviBg p-0.5">
                {(
                  [
                    { id: 'shaded', label: 'Mesh' },
                    { id: 'smooth', label: 'Solid' },
                    { id: 'wireframe', label: 'Wire' },
                  ] as const
                ).map((mode) => (
                  <button
                    key={mode.id}
                    type="button"
                    onClick={() => setRenderMode(mode.id)}
                    className={`rounded py-1 font-medium transition-colors ${
                      renderMode === mode.id
                        ? 'bg-kiviAccent text-kiviAccentFg'
                        : 'text-kiviSecondary hover:text-kiviInk'
                    }`}
                  >
                    {mode.label}
                  </button>
                ))}
              </div>
            </div>

            <div>
              <div className="mb-1 text-[10px] font-semibold uppercase tracking-wider text-kiviMuted">
                Overlays
              </div>
              <div className="flex flex-wrap gap-1">
                <button
                  type="button"
                  aria-pressed={showCage}
                  onClick={() => setShowCage((v) => !v)}
                  className={`rounded px-2 py-1 text-[11px] font-medium transition-colors ${
                    showCage
                      ? 'bg-kiviAccent/15 text-kiviAccent'
                      : 'bg-kiviBg text-kiviSecondary hover:text-kiviInk'
                  }`}
                >
                  Cage &amp; Axes
                </button>
                {renderBaseMatrix && (
                  <button
                    type="button"
                    aria-pressed={showGhost}
                    onClick={() => setShowGhost((v) => !v)}
                    className={`rounded px-2 py-1 text-[11px] font-medium transition-colors ${
                      showGhost
                        ? 'bg-kiviWarn/15 text-kiviWarn'
                        : 'bg-kiviBg text-kiviSecondary hover:text-kiviInk'
                    }`}
                  >
                    Base Ghost
                  </button>
                )}
                <button
                  type="button"
                  aria-pressed={showColorScale}
                  onClick={() => setShowColorScale((v) => !v)}
                  className={`rounded px-2 py-1 text-[11px] font-medium transition-colors ${
                    showColorScale
                      ? 'bg-kiviAccent/15 text-kiviAccent'
                      : 'bg-kiviBg text-kiviSecondary hover:text-kiviInk'
                  }`}
                >
                  Color Scale
                </button>
              </div>
            </div>

            <div>
              <div className="mb-1 text-[10px] font-semibold uppercase tracking-wider text-kiviMuted">
                Color Palette
              </div>
              <div className="grid grid-cols-2 gap-1">
                {(
                  [
                    { id: 'classic', label: 'Classic' },
                    { id: 'thermal', label: 'Thermal' },
                    { id: 'spectrum', label: 'Spectrum' },
                    { id: 'monochrome', label: 'Mono' },
                  ] as const
                ).map((p) => (
                  <button
                    key={p.id}
                    type="button"
                    onClick={() => setActivePalette(p.id)}
                    className={`rounded px-2 py-1 text-left font-medium transition-colors ${
                      activePalette === p.id
                        ? 'bg-kiviAccent/15 text-kiviAccent'
                        : 'bg-kiviBg text-kiviSecondary hover:text-kiviInk'
                    }`}
                  >
                    {p.label}
                  </button>
                ))}
              </div>
            </div>

            <div>
              <div className="mb-1 flex items-center justify-between text-[10px] font-semibold uppercase tracking-wider text-kiviMuted">
                <span className="flex items-center gap-1">
                  <Sliders className="h-3 w-3 text-kiviAccent" />
                  <label htmlFor="surface3d-elevation">Z-Scale</label>
                </span>
                <span className="font-sans text-kiviAccent tabular-nums">
                  {elevationMultiplier.toFixed(1)}&times;
                </span>
              </div>
              <input
                id="surface3d-elevation"
                type="range"
                min="0.2"
                max="3.0"
                step="0.1"
                value={elevationMultiplier}
                onChange={(e) => setElevationMultiplier(parseFloat(e.target.value))}
                className="h-1.5 w-full cursor-pointer appearance-none rounded-lg bg-kiviBorderStrong accent-kiviAccent"
              />
            </div>
          </div>
        </ViewportIconPopover>
      </div>

      {/* Bottom-Left Sleek Horizontal Color Scale Pill */}
      {showColorScale && (
        <div
          data-testid="surface3d-color-scale"
          className="kivi-panel-surface pointer-events-none absolute bottom-2.5 left-2.5 z-10 flex items-center gap-2 rounded-md bg-kiviSurface/95 px-2 py-1 font-sans text-[10px] text-kiviSecondary tabular-nums"
        >
          <span>{formatCompactTick(extremes.min, decimals)}</span>
          <div
            className="h-1.5 w-20 rounded-full border border-kiviBorder/60"
            style={{ background: colorScaleGradient }}
          />
          <span>
            {formatCompactTick(extremes.max, decimals)}
            {unit ? ` ${unit}` : ''}
          </span>
        </div>
      )}

      {/* Bottom-Right Map-Style Vertical Zoom & Reset Capsule */}
      <div
        data-testid="surface3d-zoom-capsule"
        className="kivi-panel-surface absolute right-2.5 bottom-2.5 z-20 flex flex-col overflow-hidden rounded-lg border border-kiviBorder/70 bg-kiviSurface/95"
      >
        <button
          type="button"
          aria-label="Zoom In"
          title="Zoom In"
          onClick={() => handleZoom(1.15)}
          className="flex h-7 w-7 items-center justify-center text-kiviSecondary transition-colors hover:bg-kiviElevated hover:text-kiviInk"
        >
          <ZoomIn className="h-3.5 w-3.5" />
        </button>
        <div className="h-px bg-kiviBorder/60" />
        <button
          type="button"
          aria-label="Zoom Out"
          title="Zoom Out"
          onClick={() => handleZoom(0.85)}
          className="flex h-7 w-7 items-center justify-center text-kiviSecondary transition-colors hover:bg-kiviElevated hover:text-kiviInk"
        >
          <ZoomOut className="h-3.5 w-3.5" />
        </button>
        <div className="h-px bg-kiviBorder/60" />
        <button
          type="button"
          aria-label="Reset Camera & Zoom"
          title="Reset Camera & Zoom"
          onClick={handleResetCamera}
          className="flex h-7 w-7 items-center justify-center text-kiviSecondary transition-colors hover:bg-kiviElevated hover:text-kiviInk"
        >
          <RotateCcw className="h-3.5 w-3.5" />
        </button>
      </div>
  </>
);
