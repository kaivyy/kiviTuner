import React from 'react';
import {
  HEX_COLUMN_PRESETS,
  type HexNumberFormat,
  type HexWordMode,
  type MarkedRange,
} from './hexdumpModel';
import type { HexCreateMapHint } from './HexdumpView';

export interface HexdumpToolbarProps {
  jumpText: string;
  setJumpText: React.Dispatch<React.SetStateAction<string>>;
  handleJump: () => void;
  wordMode: HexWordMode;
  setWordMode: React.Dispatch<React.SetStateAction<HexWordMode>>;
  signedMode: boolean;
  setSignedMode: React.Dispatch<React.SetStateAction<boolean>>;
  numFormat: HexNumberFormat;
  setNumFormat: React.Dispatch<React.SetStateAction<HexNumberFormat>>;
  factorText: string;
  setFactorText: React.Dispatch<React.SetStateAction<string>>;
  offsetText: string;
  setOffsetText: React.Dispatch<React.SetStateAction<string>>;
  bytesPerRow: number;
  setBytesPerRow: React.Dispatch<React.SetStateAction<number>>;
  stepColumns: (delta: number) => void;
  showDiffHighlight: boolean;
  setShowDiffHighlight: React.Dispatch<React.SetStateAction<boolean>>;
  marks: MarkedRange[];
  jumpPotentialMark: (dir: 'next' | 'prev') => void;
  searchText: string;
  setSearchText: React.Dispatch<React.SetStateAction<string>>;
  handleSearch: () => Promise<void>;
  searchHits: number[];
  searchHitIdx: number;
  cycleHit: (delta: number) => void;
  searchMessage: string | null;
  onCreateMapFromHex?: (
    startAddress: number,
    byteLength: number,
    hint?: HexCreateMapHint
  ) => void;
  activeMark: MarkedRange | null;
  currentCreateHint: () => HexCreateMapHint;
  selectionRange: { start: number; end: number } | null;
  selStart: number;
  selEnd: number;
  cursorOffset: number;
  jumpToOffset: (offset: number) => void;
  currentRow: number;
  pageRows: number;
  effectiveBytesPerRow: number;
}

export const HexdumpToolbar: React.FC<HexdumpToolbarProps> = ({
  jumpText,
  setJumpText,
  handleJump,
  wordMode,
  setWordMode,
  signedMode,
  setSignedMode,
  numFormat,
  setNumFormat,
  factorText,
  setFactorText,
  offsetText,
  setOffsetText,
  bytesPerRow,
  setBytesPerRow,
  stepColumns,
  showDiffHighlight,
  setShowDiffHighlight,
  marks,
  jumpPotentialMark,
  searchText,
  setSearchText,
  handleSearch,
  searchHits,
  searchHitIdx,
  cycleHit,
  searchMessage,
  onCreateMapFromHex,
  activeMark,
  currentCreateHint,
  selectionRange,
  selStart,
  selEnd,
  cursorOffset,
  jumpToOffset,
  currentRow,
  pageRows,
  effectiveBytesPerRow,
}) => (
  <div className="flex flex-wrap items-center gap-2 border-b border-kiviBorder/50 bg-kiviSurface px-3 py-1.5">
    <span className="shrink-0 whitespace-nowrap text-kiviMuted">Offset</span>
    <input
      type="text"
      aria-label="Jump to address"
      value={jumpText}
      onChange={(e) => setJumpText(e.target.value)}
      onKeyDown={(e) => {
        if (e.key === 'Enter') handleJump();
      }}
      className="w-24 shrink-0 rounded border border-kiviBorder/70 bg-kiviBg px-1.5 py-0.5 text-kiviInk tabular-nums focus-visible:outline-2 focus-visible:outline-kiviAccent"
    />
    <button
      type="button"
      onClick={handleJump}
      className="shrink-0 whitespace-nowrap rounded border border-kiviBorder/70 bg-kiviElevated px-2 py-0.5 text-kiviSecondary hover:text-kiviInk"
    >
      Go
    </button>

    {/* Hex View Controls: 8/16/32/F32, Signed, Factor/Offset, Hex/Dec, Columns (W/M), Diff */}
    <div
      role="group"
      aria-label="Hex word width"
      className="flex shrink-0 items-center rounded border border-kiviBorder bg-kiviBg p-0.5 text-[10px]"
    >
      <button
        type="button"
        onClick={() => setWordMode('8bit')}
        className={`rounded px-1.5 py-0.5 transition-colors ${
          wordMode === '8bit' ? 'bg-kiviAccent font-semibold text-kiviAccentFg' : 'text-kiviSecondary hover:text-kiviInk'
        }`}
      >
        8b
      </button>
      <button
        type="button"
        onClick={() => setWordMode('16bit')}
        className={`rounded px-1.5 py-0.5 transition-colors ${
          wordMode === '16bit' ? 'bg-kiviAccent font-semibold text-kiviAccentFg' : 'text-kiviSecondary hover:text-kiviInk'
        }`}
      >
        16b
      </button>
      <button
        type="button"
        data-testid="hex-mode-32bit"
        onClick={() => setWordMode('32bit')}
        className={`rounded px-1.5 py-0.5 transition-colors ${
          wordMode === '32bit' ? 'bg-kiviAccent font-semibold text-kiviAccentFg' : 'text-kiviSecondary hover:text-kiviInk'
        }`}
      >
        32b
      </button>
      <button
        type="button"
        data-testid="hex-mode-f32"
        onClick={() => {
          setWordMode('f32');
          setNumFormat('dec');
        }}
        className={`rounded px-1.5 py-0.5 transition-colors ${
          wordMode === 'f32' ? 'bg-kiviAccent font-semibold text-kiviAccentFg' : 'text-kiviSecondary hover:text-kiviInk'
        }`}
      >
        F32
      </button>
    </div>

    <button
      type="button"
      aria-label="Toggle signed values"
      aria-pressed={signedMode}
      data-testid="hex-signed-toggle"
      onClick={() => setSignedMode((v) => !v)}
      disabled={wordMode === 'f32'}
      title="Interpret integer cells as signed (±)"
      className={`shrink-0 rounded border px-1.5 py-0.5 text-[10px] font-semibold transition-colors disabled:opacity-40 ${
        signedMode && wordMode !== 'f32'
          ? 'border-kiviAccent/30 bg-kiviAccent/12 text-kiviAccent'
          : 'border-kiviBorder bg-kiviBg text-kiviSecondary hover:text-kiviInk'
      }`}
    >
      &plusmn;
    </button>

    <div
      role="group"
      aria-label="Hex number base"
      className="flex shrink-0 items-center rounded border border-kiviBorder bg-kiviBg p-0.5 text-[10px]"
    >
      <button
        type="button"
        onClick={() => setNumFormat('hex')}
        className={`rounded px-1.5 py-0.5 transition-colors ${
          numFormat === 'hex' ? 'bg-kiviAccent font-semibold text-kiviAccentFg' : 'text-kiviSecondary hover:text-kiviInk'
        }`}
      >
        Hex
      </button>
      <button
        type="button"
        onClick={() => setNumFormat('dec')}
        className={`rounded px-1.5 py-0.5 transition-colors ${
          numFormat === 'dec' ? 'bg-kiviAccent font-semibold text-kiviAccentFg' : 'text-kiviSecondary hover:text-kiviInk'
        }`}
      >
        Dec
      </button>
    </div>

    <div className="flex shrink-0 items-center gap-1 rounded border border-kiviBorder bg-kiviBg px-1.5 py-0.5 text-[10px]">
      <span className="text-kiviMuted">&times;</span>
      <input
        type="text"
        aria-label="Hex scale factor"
        data-testid="hex-factor-input"
        value={factorText}
        onChange={(e) => setFactorText(e.target.value)}
        title="Live display & edit scaling factor (X * Factor + Offset)"
        className="w-10 bg-transparent text-center text-kiviInk tabular-nums focus-visible:outline-2 focus-visible:outline-kiviAccent rounded-sm"
      />
      <span className="text-kiviMuted">+</span>
      <input
        type="text"
        aria-label="Hex scale offset"
        data-testid="hex-offset-input"
        value={offsetText}
        onChange={(e) => setOffsetText(e.target.value)}
        title="Live display & edit scaling offset"
        className="w-10 bg-transparent text-center text-kiviInk tabular-nums focus-visible:outline-2 focus-visible:outline-kiviAccent rounded-sm"
      />
    </div>

    <div className="flex shrink-0 items-center gap-0.5 rounded border border-kiviBorder bg-kiviBg px-1 py-0.5 text-[10px]">
      <button
        type="button"
        aria-label="Narrow columns (W)"
        title="Decrease columns [W]"
        onClick={() => stepColumns(-1)}
        className="rounded px-1 text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk"
      >
        -
      </button>
      <select
        aria-label="Bytes per row"
        value={bytesPerRow}
        onChange={(e) => setBytesPerRow(Number.parseInt(e.target.value, 10))}
        className="cursor-pointer bg-transparent text-center font-semibold text-kiviInk tabular-nums focus-visible:ring-2 focus-visible:ring-kiviAccent"
        title="Bytes per row (W/M keys)"
      >
        {!HEX_COLUMN_PRESETS.includes(bytesPerRow as (typeof HEX_COLUMN_PRESETS)[number]) && (
          <option value={bytesPerRow} className="bg-kiviSurface text-kiviInk">
            {bytesPerRow}B
          </option>
        )}
        {HEX_COLUMN_PRESETS.map((n) => (
          <option key={n} value={n} className="bg-kiviSurface text-kiviInk">
            {n}B
          </option>
        ))}
      </select>
      <button
        type="button"
        aria-label="Widen columns (M)"
        title="Increase columns [M]"
        onClick={() => stepColumns(1)}
        className="rounded px-1 text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk"
      >
        +
      </button>
    </div>

    <button
      type="button"
      aria-pressed={showDiffHighlight}
      onClick={() => setShowDiffHighlight((v) => !v)}
      className={`shrink-0 whitespace-nowrap rounded border px-1.5 py-0.5 text-[10px] font-medium transition-colors ${
        showDiffHighlight
          ? 'border-kiviGreen/30 bg-kiviGreen/12 text-kiviGreen'
          : 'border-kiviBorder bg-kiviBg text-kiviMuted hover:text-kiviInk'
      }`}
      title="Highlight bytes modified vs Stock Base ROM"
    >
      Diff
    </button>

    {marks.length > 0 && (
      <div className="flex shrink-0 items-center gap-1 rounded border border-kiviWarn/40 bg-kiviWarn/10 px-1.5 py-0.5 text-[10px] text-kiviWarn">
        <button
          type="button"
          aria-label="Previous potential map"
          title="Previous potential map [Shift+F]"
          onClick={() => jumpPotentialMark('prev')}
          className="rounded px-1 hover:bg-kiviWarn/20"
        >
          &lsaquo;
        </button>
        <span className="whitespace-nowrap font-semibold tabular-nums">
          Maps ({marks.length})
        </span>
        <button
          type="button"
          aria-label="Next potential map"
          title="Next potential map [F]"
          onClick={() => jumpPotentialMark('next')}
          className="rounded px-1 hover:bg-kiviWarn/20"
        >
          &rsaquo;
        </button>
      </div>
    )}

    <input
      type="text"
      aria-label="Search hex, wildcard ??, or ASCII"
      placeholder='Search DE ?? 10 or "ASC"'
      value={searchText}
      onChange={(e) => setSearchText(e.target.value)}
      onKeyDown={(e) => {
        if (e.key === 'Enter') void handleSearch();
      }}
      className="min-w-0 flex-1 rounded border border-kiviBorder/70 bg-kiviBg px-2 py-0.5 text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent sm:w-36 sm:flex-none"
    />
    <button
      type="button"
      onClick={() => void handleSearch()}
      className="min-w-[52px] shrink-0 whitespace-nowrap rounded border border-kiviBorder bg-kiviBg px-2 py-0.5 text-center text-kiviInk hover:border-kiviBorderStrong hover:bg-kiviElevated"
    >
      Find
    </button>
    {searchHits.length > 0 && (
      <div className="flex items-center gap-1">
        <button
          type="button"
          onClick={() => cycleHit(-1)}
          aria-label="Previous search match"
          className="rounded border border-kiviBorder px-1.5 py-0.5 text-kiviSecondary hover:bg-kiviElevated"
        >
          &lsaquo;
        </button>
        <span className="text-[10px] text-kiviSecondary tabular-nums">
          {searchHitIdx + 1}/{searchHits.length}
        </span>
        <button
          type="button"
          onClick={() => cycleHit(1)}
          aria-label="Next search match"
          className="rounded border border-kiviBorder px-1.5 py-0.5 text-kiviSecondary hover:bg-kiviElevated"
        >
          &rsaquo;
        </button>
      </div>
    )}
    {searchMessage && <span className="text-[10px] text-kiviMuted">{searchMessage}</span>}

    <div className="ml-auto flex shrink-0 items-center gap-1.5">
      {onCreateMapFromHex && activeMark && (
        <button
          type="button"
          onClick={() =>
            onCreateMapFromHex(
              activeMark.start,
              Math.max(1, activeMark.end - activeMark.start),
              currentCreateHint()
            )
          }
          className="shrink-0 whitespace-nowrap rounded border border-kiviWarn/50 bg-kiviWarn/15 px-2 py-0.5 text-[10px] font-semibold text-kiviWarn hover:bg-kiviWarn/25"
          title={`Promote potential map ${activeMark.name ?? ''} to table definition`}
        >
          Promote Map
        </button>
      )}
      {onCreateMapFromHex && (
        <button
          type="button"
          data-testid="hex-create-map-btn"
          onClick={() => {
            const start = selectionRange ? selStart : cursorOffset;
            const len = selectionRange ? selEnd - selStart + 1 : 64;
            onCreateMapFromHex(start, len, currentCreateHint());
          }}
          className="shrink-0 whitespace-nowrap rounded border border-kiviBorder bg-kiviBg px-2 py-0.5 text-[10px] font-semibold text-kiviInk hover:border-kiviBorderStrong hover:bg-kiviElevated"
          title="Create calibration map definition starting at cursor/selection [K]"
        >
          Create Map (K) ({selectionRange ? `${selEnd - selStart + 1}B` : `0x${cursorOffset.toString(16).toUpperCase()}`})
        </button>
      )}
      <button
        type="button"
        aria-label="Previous page"
        onClick={() => jumpToOffset(Math.max(0, (currentRow - pageRows) * effectiveBytesPerRow))}
        className="shrink-0 whitespace-nowrap rounded border border-kiviBorder px-2 py-0.5 text-kiviSecondary hover:bg-kiviElevated"
      >
        &lsaquo;
      </button>
      <button
        type="button"
        aria-label="Next page"
        onClick={() => jumpToOffset((currentRow + pageRows) * effectiveBytesPerRow)}
        className="shrink-0 whitespace-nowrap rounded border border-kiviBorder px-2 py-0.5 text-kiviSecondary hover:bg-kiviElevated"
      >
        &rsaquo;
      </button>
    </div>
  </div>
);
