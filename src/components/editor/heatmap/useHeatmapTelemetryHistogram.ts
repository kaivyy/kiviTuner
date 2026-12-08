import { useEffect, useRef, useState } from 'react';
import { recordCellHit, createHitTracerState, type HitTracerState } from '../../../lib/hitTracerModel';
import type { CellCoordinate } from '../../../lib/crosshairModel';
import {
  computeZHistogramUnified,
  createZHistogramState,
  extractTelemetryZValue,
  findNearestAxisIndex,
  recordZHistogramCell,
  type HistogramOverlayMode,
  type TelemetryZChannel,
  type ZHistogramState,
} from '../../../lib/telemetryHistogram';
import { useTelemetryStore, type TelemetryState } from '../../../stores/useTelemetryStore';

type TelemetryFrameItem = NonNullable<TelemetryState['latestFrame']>;

export interface UseHeatmapTelemetryHistogramParams {
  tableId?: string;
  numRows: number;
  numCols: number;
  activeCorrelatedCell: CellCoordinate | null;
  telemetryLatestFrame?: TelemetryFrameItem | null;
  telemetryHistory?: TelemetryFrameItem[];
  interpXValues: number[];
  interpYValues: number[];
}

export function useHeatmapTelemetryHistogram({
  tableId,
  numRows,
  numCols,
  activeCorrelatedCell,
  telemetryLatestFrame: propLatestFrame,
  telemetryHistory: propHistory,
  interpXValues,
  interpYValues,
}: UseHeatmapTelemetryHistogramParams) {
  const [showSliceChart, setShowSliceChart] = useState<boolean>(false);
  const [hitTraceEnabled, setHitTraceEnabled] = useState<boolean>(true);
  const [hitTracer, setHitTracer] = useState<HitTracerState>(() => createHitTracerState());
  const [histogramMode, setHistogramMode] = useState<HistogramOverlayMode>('off');
  const [histogramChannel, setHistogramChannel] = useState<TelemetryZChannel>('afr');
  const [histogramState, setHistogramState] = useState<ZHistogramState>(() =>
    createZHistogramState(numRows, numCols)
  );
  // Subscribe to 20 Hz telemetry store ONLY when histogram overlay is turned on.
  const subLatestFrame = useTelemetryStore((s) => (histogramMode !== 'off' ? s.latestFrame : null));
  const subHistoryVersion = useTelemetryStore((s) => (histogramMode !== 'off' ? s.historyVersion : 0));
  const telemetryLatestFrame = propLatestFrame !== undefined ? propLatestFrame : subLatestFrame;
  const lastHistFrameRef = useRef<TelemetryFrameItem | null>(null);
  const lastHistHistorySigRef = useRef<string | null>(null);
  const histSeqRef = useRef<number>(0);

  useEffect(() => {
    histSeqRef.current += 1;
    setHitTracer(createHitTracerState());
    setHistogramState(createZHistogramState(numRows, numCols));
    lastHistFrameRef.current = null;
    lastHistHistorySigRef.current = null;
  }, [tableId, numRows, numCols, histogramChannel]);

  useEffect(() => {
    if (!hitTraceEnabled || !activeCorrelatedCell) return;
    setHitTracer((prev) =>
      recordCellHit(prev, activeCorrelatedCell.r, activeCorrelatedCell.c)
    );
  }, [activeCorrelatedCell, hitTraceEnabled]);

  useEffect(() => {
    if (histogramMode === 'off') {
      histSeqRef.current += 1;
      lastHistHistorySigRef.current = null;
      return;
    }
    const telemetryHistory = propHistory ?? useTelemetryStore.getState().getHistorySnapshot();
    if (telemetryHistory.length === 0) return;
    const tail = telemetryHistory[telemetryHistory.length - 1];
    const sig = `${histogramMode}:${telemetryHistory.length}:${tail?.timestamp_ms ?? ''}:${telemetryHistory[0]?.timestamp_ms ?? ''}`;
    if (lastHistHistorySigRef.current === sig) return;
    const mySeq = ++histSeqRef.current;
    void computeZHistogramUnified({
      rowAxis: interpYValues,
      colAxis: interpXValues,
      frames: telemetryHistory,
      rowSelector: (f) => f.rpm,
      colSelector: (f) => f.map_kpa,
      channel: histogramChannel,
    })
      .then((nextState) => {
        if (mySeq !== histSeqRef.current) return;
        lastHistHistorySigRef.current = sig;
        setHistogramState(nextState);
      })
      .catch((err) => {
        if (mySeq !== histSeqRef.current) return;
        console.warn('Z-histogram compute failed:', err);
      });
  }, [histogramMode, propHistory, subHistoryVersion, interpYValues, interpXValues, histogramChannel]);

  useEffect(() => {
    if (histogramMode === 'off' || !telemetryLatestFrame) return;
    if (lastHistFrameRef.current === telemetryLatestFrame) return;
    lastHistFrameRef.current = telemetryLatestFrame;
    const zVal = extractTelemetryZValue(telemetryLatestFrame, histogramChannel);
    if (zVal === null) return;
    const coord =
      activeCorrelatedCell ??
      (numRows > 0 && numCols > 0
        ? {
            r: findNearestAxisIndex(interpYValues, telemetryLatestFrame.rpm),
            c: findNearestAxisIndex(interpXValues, telemetryLatestFrame.map_kpa),
          }
        : null);
    if (!coord) return;
    setHistogramState((prev) => recordZHistogramCell(prev, coord.r, coord.c, zVal));
  }, [
    histogramMode,
    telemetryLatestFrame,
    activeCorrelatedCell,
    histogramChannel,
    interpYValues,
    interpXValues,
    numRows,
    numCols,
  ]);

  const clearHistogram = () => {
    histSeqRef.current += 1;
    setHistogramState(createZHistogramState(numRows, numCols));
    const telemetryHistory = propHistory ?? useTelemetryStore.getState().getHistorySnapshot();
    const tail = telemetryHistory[telemetryHistory.length - 1];
    lastHistHistorySigRef.current =
      telemetryHistory.length > 0
        ? `${histogramMode}:${telemetryHistory.length}:${tail?.timestamp_ms ?? ''}:${telemetryHistory[0]?.timestamp_ms ?? ''}`
        : null;
  };

  return {
    showSliceChart,
    setShowSliceChart,
    hitTraceEnabled,
    setHitTraceEnabled,
    hitTracer,
    setHitTracer,
    histogramMode,
    setHistogramMode,
    histogramChannel,
    setHistogramChannel,
    histogramState,
    setHistogramState,
    clearHistogram,
  };
}
