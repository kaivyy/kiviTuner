import type { DType } from '../../../types/kivi';
import type { CellDisplayMode, SelectionRange } from '../HeatmapTable';

export function serializeSelectionToTsv(
  matrix: number[][],
  sel: SelectionRange,
  decimals: number
): string {
  const rows: string[] = [];
  for (let r = sel.minR; r <= sel.maxR; r++) {
    const rowVals = matrix[r].slice(sel.minC, sel.maxC + 1);
    rows.push(rowVals.map((v) => v.toFixed(decimals)).join('\t'));
  }
  return rows.join('\n');
}

function parseClipboardGrid(text: string): number[][] {
  if (!text || text.trim() === '') return [];
  return text
    .split(/\r?\n/)
    .map((line) => line.replace(/^[ ]+|[ \t]+$/g, ''))
    .filter((line) => line.trim().length > 0)
    .map((line) =>
      line.split(/[\t, ]+/).map((cell) => {
        const trimmed = cell.trim();
        if (!trimmed) return Number.NaN;
        const n = Number(trimmed);
        return Number.isFinite(n) ? n : Number.NaN;
      })
    );
}

export function applyTsvPaste(
  matrix: number[][],
  sel: SelectionRange,
  decimals: number,
  text: string
): { next: number[][]; pastedCount: number; range: SelectionRange } | null {
  const numRows = matrix.length;
  const numCols = matrix[0]?.length ?? 0;
  const lines = parseClipboardGrid(text);
  if (lines.length === 0 || numRows === 0 || numCols === 0) return null;

  const startR = sel.minR;
  const startC = sel.minC;
  const next = matrix.map((row) => [...row]);
  let pastedCount = 0;

  for (let rOffset = 0; rOffset < lines.length; rOffset++) {
    const targetR = startR + rOffset;
    if (targetR >= numRows) break;
    for (let cOffset = 0; cOffset < lines[rOffset].length; cOffset++) {
      const targetC = startC + cOffset;
      if (targetC >= numCols) break;
      const val = lines[rOffset][cOffset];
      if (Number.isFinite(val)) {
        next[targetR][targetC] = Number(val.toFixed(decimals));
        pastedCount++;
      }
    }
  }

  if (pastedCount === 0) return null;
  const maxLineCols = lines.reduce((maxLen, row) => Math.max(maxLen, row.length), 1);
  return {
    next,
    pastedCount,
    range: {
      minR: startR,
      maxR: Math.min(numRows - 1, startR + lines.length - 1),
      minC: startC,
      maxC: Math.min(numCols - 1, startC + maxLineCols - 1),
    },
  };
}

export function applyPasteSpecial(
  matrix: number[][],
  sel: SelectionRange,
  decimals: number,
  mode: 'add' | 'multiply',
  text: string
): { next: number[][]; modifiedCount: number } | null {
  const numRows = matrix.length;
  const numCols = matrix[0]?.length ?? 0;
  const lines = parseClipboardGrid(text);
  if (lines.length === 0 || numRows === 0 || numCols === 0) return null;

  const startR = sel.minR;
  const startC = sel.minC;
  const next = matrix.map((row) => [...row]);
  let modifiedCount = 0;

  // Single number applied across entire selection
  if (
    lines.length === 1 &&
    lines[0].length === 1 &&
    Number.isFinite(lines[0][0]) &&
    (sel.maxR > sel.minR || sel.maxC > sel.minC)
  ) {
    const val = lines[0][0];
    for (let r = sel.minR; r <= sel.maxR; r++) {
      for (let c = sel.minC; c <= sel.maxC; c++) {
        const orig = matrix[r][c];
        const result = mode === 'add' ? orig + val : orig * val;
        if (Number.isFinite(result)) {
          next[r][c] = Number(result.toFixed(decimals));
          modifiedCount++;
        }
      }
    }
  } else {
    // Multi-cell grid paste
    for (let rOffset = 0; rOffset < lines.length; rOffset++) {
      const targetR = startR + rOffset;
      if (targetR >= numRows) break;
      for (let cOffset = 0; cOffset < lines[rOffset].length; cOffset++) {
        const targetC = startC + cOffset;
        if (targetC >= numCols) break;
        const clipVal = lines[rOffset][cOffset];
        if (Number.isFinite(clipVal)) {
          const orig = matrix[targetR][targetC];
          const result = mode === 'add' ? orig + clipVal : orig * clipVal;
          if (Number.isFinite(result)) {
            next[targetR][targetC] = Number(result.toFixed(decimals));
            modifiedCount++;
          }
        }
      }
    }
  }

  if (modifiedCount === 0) return null;
  return { next, modifiedCount };
}

export function formatHeatmapCellValue(
  val: number,
  r: number,
  c: number,
  displayMode: CellDisplayMode,
  decimals: number,
  baseMatrix?: number[][],
  rawVal?: number,
  dtype?: DType,
  engVal?: number | null,
  baseValOverride?: number
): string {
  switch (displayMode) {
    case 'raw_hex': {
      const src = rawVal !== undefined && Number.isFinite(rawVal) ? rawVal : val;
      if (!Number.isFinite(src)) return '--';
      if (dtype === 'f32') {
        const buf = new ArrayBuffer(4);
        const dv = new DataView(buf);
        dv.setFloat32(0, src, false);
        return `0x${dv.getUint32(0, false).toString(16).toUpperCase().padStart(8, '0')}`;
      }
      const rounded = Math.trunc(Math.round(src));
      if (dtype === 'u8' || dtype === 'i8') {
        return `0x${(rounded & 0xff).toString(16).toUpperCase().padStart(2, '0')}`;
      }
      if (dtype === 'u16' || dtype === 'i16') {
        return `0x${(rounded & 0xffff).toString(16).toUpperCase().padStart(4, '0')}`;
      }
      if (dtype === 'u32' || dtype === 'i32') {
        return `0x${(rounded >>> 0).toString(16).toUpperCase().padStart(8, '0')}`;
      }
      const masked =
        rounded < 0
          ? Math.abs(rounded) <= 128
            ? rounded & 0xff
            : rounded & 0xffff
          : rounded;
      const hex = (masked >>> 0).toString(16).toUpperCase();
      return `0x${hex.length % 2 !== 0 ? '0' + hex : hex}`;
    }
    case 'raw_dec': {
      const src = rawVal !== undefined && Number.isFinite(rawVal) ? rawVal : val;
      if (!Number.isFinite(src)) return '--';
      return dtype === 'f32' ? String(src) : `${Math.round(src)}`;
    }
    case 'delta': {
      if (engVal === null || !Number.isFinite(val)) return '--';
      const baseVal = baseValOverride !== undefined ? baseValOverride : baseMatrix?.[r]?.[c];
      const base = baseVal !== undefined && Number.isFinite(baseVal) ? baseVal : val;
      const delta = val - base;
      const sign = delta > 0 ? '+' : '';
      return `${sign}${delta.toFixed(decimals)}`;
    }
    case 'percent_delta': {
      if (engVal === null || !Number.isFinite(val)) return '--';
      const baseVal = baseValOverride !== undefined ? baseValOverride : baseMatrix?.[r]?.[c];
      const base = baseVal !== undefined && Number.isFinite(baseVal) ? baseVal : val;
      const delta = val - base;
      const pct = base !== 0 ? (delta / Math.abs(base)) * 100 : delta !== 0 ? 100 : 0;
      const sign = pct > 0 ? '+' : '';
      return `${sign}${pct.toFixed(1)}%`;
    }
    case 'engineering':
    default:
      if (engVal === null || !Number.isFinite(val)) return '--';
      return val.toFixed(decimals);
  }
}
