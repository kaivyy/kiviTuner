import React, { useCallback, useRef } from 'react';
import type { HitTracerState } from '../../../lib/hitTracerModel';
import { formatShortcutCombo } from '../../../lib/keyboardPlatform';
import type { HistogramOverlayMode, ZHistogramState } from '../../../lib/telemetryHistogram';
import type { DType, ValueLookupTableDef } from '../../../types/kivi';
import type { CellDisplayMode, SelectionRange, TablePalette } from '../HeatmapTable';
import { formatWriteErrorMessage, parseFlexibleNumericInput } from '../scalarFlagModel';
import { CurveProfileChart } from './CurveProfileChart';
import { HeatmapRow, rowSelectionProps } from './HeatmapRow';
import { HeatmapColumnHeaders } from './HeatmapTableExtras';
import { observeWriteOutcome } from './useHeatmapActions';

export interface HeatmapTableBodyProps {
  title: string;
  matrix: number[][];
  numRows: number;
  numCols: number;
  is1D: boolean;
  showSliceChart: boolean;
  curveValues: number[];
  baseCurveValues?: number[] | null;
  curveLabels: (string | number)[];
  activeSliceRowIdx: number;
  xLabels?: (string | number)[];
  yLabels?: (string | number)[];
  xAxisName: string;
  yAxisName: string;
  unit: string;
  decimals: number;
  readOnly: boolean;
  conversionError?: string | null;
  onGuardEngineeringAction?: () => boolean;
  showToast?: (msg: string) => void;
  lookupTable: ValueLookupTableDef | null;
  disableLookupArbitrary: boolean;
  activeSelection: SelectionRange;
  runWithSyncConfirmation: (fn: () => void) => void;
  onPatchCells?: (
    edits: Array<{ row: number; col: number; value: number }>,
    label?: string
  ) => Promise<boolean | void> | boolean | void;
  onChangeMatrix: (newMatrix: number[][]) => Promise<boolean | void> | boolean | void;
  tableScrollRef: React.RefObject<HTMLDivElement>;
  virtualizeRows: boolean;
  setTableScrollTop: React.Dispatch<React.SetStateAction<number>>;
  virtualizeCols?: boolean;
  setTableScrollLeft?: React.Dispatch<React.SetStateAction<number>>;
  virtualStartCol?: number;
  virtualEndCol?: number;
  fillHeight: boolean;
  handleSelectAll: () => void;
  dispRows: number;
  dispCols: number;
  dispXLabels?: (string | number)[];
  dispYLabels?: (string | number)[];
  dispXAxisName: string;
  dispYAxisName: string;
  dispSelection: SelectionRange | null;
  editingHeader: { axis: 'x' | 'y'; index: number; value: string } | null;
  setEditingHeader: React.Dispatch<
    React.SetStateAction<{ axis: 'x' | 'y'; index: number; value: string } | null>
  >;
  headerCommittedRef: React.MutableRefObject<boolean>;
  canEditDispX: boolean;
  canEditDispY: boolean;
  handleColHeaderClick: (dc: number) => void;
  commitAxisHeaderEdit: () => Promise<void>;
  virtualStartRow: number;
  virtualEndRow: number;
  dispMatrix: number[][];
  dispEngineeringMatrix?: Array<Array<number | null>> | null;
  dispBaseMatrix?: number[][];
  dispRawMatrix?: number[][];
  dispPreviewMatrix: number[][] | null;
  dispHistogramGrid: ZHistogramState['grid'];
  histogramMode: HistogramOverlayMode;
  dtype?: DType;
  dispAnchorCell: { r: number; c: number } | null;
  dispEditingCell: { r: number; c: number; value: string } | null;
  dispCorrelatedCell: { r: number; c: number } | null;
  hitTraceEnabled: boolean;
  hitTracer: HitTracerState;
  minVal: number;
  maxVal: number;
  palette: TablePalette;
  displayMode: CellDisplayMode;
  handleRowHeaderClick: (dr: number) => void;
  handleCellMouseDown: (dr: number, dc: number, e: React.MouseEvent) => void;
  handleCellMouseEnter: (dr: number, dc: number) => void;
  toCanon: (dr: number, dc: number) => { r: number; c: number };
  setEditingCell: React.Dispatch<React.SetStateAction<{ r: number; c: number; value: string } | null>>;
  formatInitialEditValue: (r: number, c: number, scaledVal: number) => string;
  commitEdit: () => void;
}

export const HeatmapTableBody: React.FC<HeatmapTableBodyProps> = React.memo(({
  title,
  matrix,
  numRows,
  numCols,
  is1D,
  showSliceChart,
  curveValues,
  baseCurveValues,
  curveLabels,
  activeSliceRowIdx,
  yLabels,
  xAxisName,
  yAxisName,
  unit,
  decimals,
  readOnly,
  conversionError = null,
  onGuardEngineeringAction,
  showToast,
  lookupTable,
  disableLookupArbitrary,
  activeSelection,
  runWithSyncConfirmation,
  onPatchCells,
  onChangeMatrix,
  tableScrollRef,
  virtualizeRows,
  setTableScrollTop,
  virtualizeCols = false,
  setTableScrollLeft,
  virtualStartCol = 0,
  virtualEndCol,
  fillHeight,
  handleSelectAll,
  dispRows,
  dispCols,
  dispXLabels,
  dispYLabels,
  dispXAxisName,
  dispYAxisName,
  dispSelection,
  editingHeader,
  setEditingHeader,
  headerCommittedRef,
  canEditDispX,
  canEditDispY,
  handleColHeaderClick,
  commitAxisHeaderEdit,
  virtualStartRow,
  virtualEndRow,
  dispMatrix,
  dispEngineeringMatrix,
  dispBaseMatrix,
  dispRawMatrix,
  dispPreviewMatrix,
  dispHistogramGrid,
  histogramMode,
  dtype,
  dispAnchorCell,
  dispEditingCell,
  dispCorrelatedCell,
  hitTraceEnabled,
  hitTracer,
  minVal,
  maxVal,
  palette,
  displayMode,
  handleRowHeaderClick,
  handleCellMouseDown,
  handleCellMouseEnter,
  toCanon,
  setEditingCell,
  formatInitialEditValue,
  commitEdit,
}) => {
  const editDepsRef = useRef({
    conversionError,
    displayMode,
    onGuardEngineeringAction,
    toCanon,
    formatInitialEditValue,
    commitAxisHeaderEdit,
  });
  editDepsRef.current = {
    conversionError,
    displayMode,
    onGuardEngineeringAction,
    toCanon,
    formatInitialEditValue,
    commitAxisHeaderEdit,
  };

  const handleStartEdit = useCallback(
    (dr: number, dc: number, v: number) => {
      const {
        conversionError: convErr,
        displayMode: dMode,
        onGuardEngineeringAction: onGuard,
        toCanon: toCanonFn,
        formatInitialEditValue: fmtInit,
      } = editDepsRef.current;
      if (convErr && dMode !== 'raw_hex' && dMode !== 'raw_dec') {
        onGuard?.();
        return;
      }
      const canon = toCanonFn(dr, dc);
      setEditingCell({
        r: canon.r,
        c: canon.c,
        value: fmtInit(canon.r, canon.c, v),
      });
    },
    [setEditingCell]
  );

  const handleChangeEditingValue = useCallback(
    (value: string) => {
      setEditingCell((prev) => (prev ? { ...prev, value } : null));
    },
    [setEditingCell]
  );

  const handleStartEditYHeader = useCallback(
    (rowIdx: number, curLbl: string | number) => {
      headerCommittedRef.current = false;
      setEditingHeader({ axis: 'y', index: rowIdx, value: String(curLbl) });
    },
    [headerCommittedRef, setEditingHeader]
  );

  const handleChangeYHeaderValue = useCallback(
    (value: string) => {
      setEditingHeader((prev) => (prev ? { ...prev, value } : null));
    },
    [setEditingHeader]
  );

  const handleCommitYHeader = useCallback(() => {
    void editDepsRef.current.commitAxisHeaderEdit();
  }, []);

  const handleCancelYHeader = useCallback(() => {
    headerCommittedRef.current = true;
    setEditingHeader(null);
  }, [headerCommittedRef, setEditingHeader]);

  return (
  <>
    {(is1D || showSliceChart) && curveValues.length > 1 && (
      <div className="border-b border-kiviBorder p-2">
        <CurveProfileChart
          title={
            numCols === 1 && numRows > 1
              ? `${title} (Column)`
              : is1D
                ? title
                : `${title} [Row ${yLabels?.[activeSliceRowIdx] ?? activeSliceRowIdx}]`
          }
          values={curveValues}
          baseValues={baseCurveValues}
          xLabels={curveLabels}
          xAxisName={numCols === 1 && numRows > 1 ? yAxisName : xAxisName}
          unit={unit}
          decimals={decimals}
          readOnly={readOnly || Boolean(conversionError)}
          onPatchPoint={(idx, nextVal) => {
            const targetR = numCols === 1 && numRows > 1 ? idx : activeSliceRowIdx;
            const targetC = numCols === 1 && numRows > 1 ? 0 : idx;
            runWithSyncConfirmation(() => {
              try {
                if (onPatchCells) {
                  observeWriteOutcome(
                    onPatchCells(
                      [{ row: targetR, col: targetC, value: nextVal }],
                      `Curve point [${targetR},${targetC}]`
                    ),
                    () => {},
                    (msg) => showToast?.(msg)
                  );
                } else {
                  const next = matrix.map((r) => [...r]);
                  if (next[targetR]?.[targetC] !== undefined) {
                    next[targetR][targetC] = nextVal;
                    observeWriteOutcome(onChangeMatrix(next), () => {}, (msg) => showToast?.(msg));
                  }
                }
              } catch (err) {
                showToast?.(formatWriteErrorMessage(err, 'Table edit failed. ROM was not modified.'));
              }
            });
          }}
        />
      </div>
    )}

    {lookupTable && lookupTable.entries.length > 0 && disableLookupArbitrary && (
      <div
        data-testid="heatmap-lookup-strip"
        className="flex flex-wrap items-center justify-between gap-2 border-b border-kiviBorder bg-kiviBg/60 px-2.5 py-1.5 text-[11px]"
      >
        <span className="font-sans text-kiviSecondary">
          Lookup Enum ({lookupTable.title || lookupTable.id}) - arbitrary entry disabled:
        </span>
        <select
          aria-label="Apply lookup entry to selection"
          data-testid="table-lookup-select"
          disabled={readOnly || Boolean(conversionError)}
          value=""
          onChange={(e) => {
            const num = parseFlexibleNumericInput(e.target.value);
            if (num === null) return;
            const val = Number(num.toFixed(decimals));
            runWithSyncConfirmation(() => {
              const edits: Array<{ row: number; col: number; value: number }> = [];
              for (let r = activeSelection.minR; r <= activeSelection.maxR; r++) {
                for (let c = activeSelection.minC; c <= activeSelection.maxC; c++) {
                  edits.push({ row: r, col: c, value: val });
                }
              }
              if (edits.length === 0) return;
              try {
                if (onPatchCells) {
                  observeWriteOutcome(
                    onPatchCells(edits, `Lookup ${title}`),
                    () => {},
                    (msg) => showToast?.(msg)
                  );
                } else {
                  const next = matrix.map((row) => [...row]);
                  for (const ed of edits) {
                    if (next[ed.row]?.[ed.col] !== undefined) next[ed.row][ed.col] = ed.value;
                  }
                  observeWriteOutcome(onChangeMatrix(next), () => {}, (msg) => showToast?.(msg));
                }
              } catch (err) {
                showToast?.(formatWriteErrorMessage(err, 'Table edit failed. ROM was not modified.'));
              }
            });
          }}
          className="h-7 rounded border border-kiviBorder bg-kiviSurface px-2 font-sans text-[11px] text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:opacity-50"
        >
          <option value="">Pick enum value for selection...</option>
          {lookupTable.entries.map((entry, idx) => (
            <option key={`${entry.input}-${idx}`} value={entry.input}>
              {entry.output} ({entry.input})
            </option>
          ))}
        </select>
      </div>
    )}

    <div
      ref={tableScrollRef}
      onScroll={(e) => {
        if (virtualizeRows) setTableScrollTop(e.currentTarget.scrollTop);
        if (virtualizeCols && setTableScrollLeft) setTableScrollLeft(e.currentTarget.scrollLeft);
      }}
      className={`relative min-w-0 overflow-auto select-none p-1 ${
        fillHeight ? 'min-h-0 flex-1' : 'max-h-[540px]'
      }`}
    >
      <table className="w-max min-w-full border-collapse text-center font-sans text-xs">
        <thead>
          <tr>
            <th
              onClick={handleSelectAll}
              title={`Click to select entire matrix [${formatShortcutCombo('Ctrl+A')}]`}
              className="sticky top-0 left-0 z-30 min-w-[68px] whitespace-nowrap border border-kiviBorder bg-kiviSurface px-2.5 py-1.5 text-[11px] text-kiviSecondary cursor-pointer hover:bg-kiviElevated hover:text-kiviInk transition-colors"
            >
              <div className="flex flex-col items-center leading-tight">
                <span className="text-[10px] text-kiviSecondary">{dispYAxisName}</span>
                <span className="text-[9px] text-kiviMuted">\ {dispXAxisName}</span>
              </div>
            </th>
            <HeatmapColumnHeaders
              dispCols={dispCols}
              dispXLabels={dispXLabels}
              dispXAxisName={dispXAxisName}
              dispSelection={dispSelection}
              editingHeader={editingHeader}
              setEditingHeader={setEditingHeader}
              headerCommittedRef={headerCommittedRef}
              canEditDispX={canEditDispX}
              handleColHeaderClick={handleColHeaderClick}
              commitAxisHeaderEdit={commitAxisHeaderEdit}
              virtualizeCols={virtualizeCols}
              virtualStartCol={virtualStartCol}
              virtualEndCol={virtualEndCol}
            />
          </tr>
        </thead>

        <tbody>
          {virtualizeRows && virtualStartRow > 0 && (
            <tr aria-hidden="true">
              <td colSpan={dispCols + 1} style={{ height: `${virtualStartRow * 28}px`, padding: 0, border: 0 }} />
            </tr>
          )}
          {dispMatrix.slice(virtualStartRow, virtualEndRow + 1).map((row, sliceIdx) => {
            const rIdx = virtualStartRow + sliceIdx;
            const yLabel = dispYLabels?.[rIdx] ?? `${rIdx}`;
            const selProps = rowSelectionProps(dispSelection, rIdx);
            const isEditingYHdr = editingHeader?.axis === 'y' && editingHeader.index === rIdx;
            return (
              <HeatmapRow
                key={rIdx}
                row={row}
                engRow={dispEngineeringMatrix?.[rIdx]}
                baseRow={dispBaseMatrix?.[rIdx]}
                rawRow={dispRawMatrix?.[rIdx]}
                previewRow={dispPreviewMatrix?.[rIdx]}
                histogramRow={dispHistogramGrid[rIdx]}
                histogramMode={histogramMode}
                dtype={dtype}
                rIdx={rIdx}
                yLabel={yLabel}
                yAxisName={dispYAxisName}
                isRowInSelection={selProps.isRowInSelection}
                selectionMinC={selProps.selectionMinC}
                selectionMaxC={selProps.selectionMaxC}
                anchorCol={dispAnchorCell?.r === rIdx ? dispAnchorCell.c : null}
                editingCol={dispEditingCell?.r === rIdx ? dispEditingCell.c : null}
                editingValue={dispEditingCell?.r === rIdx ? dispEditingCell.value : ''}
                correlatedCol={dispCorrelatedCell?.r === rIdx ? dispCorrelatedCell.c : null}
                hitTraceEnabled={hitTraceEnabled}
                hitTracer={hitTracer}
                toCanon={toCanon}
                minVal={minVal}
                maxVal={maxVal}
                palette={palette}
                displayMode={displayMode}
                decimals={decimals}
                readOnly={readOnly}
                onRowHeaderClick={handleRowHeaderClick}
                onCellMouseDown={handleCellMouseDown}
                onCellMouseEnter={handleCellMouseEnter}
                onStartEdit={handleStartEdit}
                onChangeEditingValue={handleChangeEditingValue}
                onCommitEdit={commitEdit}
                canEditYHeader={canEditDispY}
                editingYHeader={isEditingYHdr}
                editingYHeaderValue={isEditingYHdr ? editingHeader.value : ''}
                onStartEditYHeader={handleStartEditYHeader}
                onChangeYHeaderValue={handleChangeYHeaderValue}
                onCommitYHeader={handleCommitYHeader}
                onCancelYHeader={handleCancelYHeader}
                virtualizeCols={virtualizeCols}
                virtualStartCol={virtualStartCol}
                virtualEndCol={virtualEndCol}
              />
            );
          })}
          {virtualizeRows && virtualEndRow < dispRows - 1 && (
            <tr aria-hidden="true">
              <td
                colSpan={dispCols + 1}
                style={{ height: `${(dispRows - 1 - virtualEndRow) * 28}px`, padding: 0, border: 0 }}
              />
            </tr>
          )}
        </tbody>
      </table>
    </div>
  </>
  );
});
HeatmapTableBody.displayName = 'HeatmapTableBody';
