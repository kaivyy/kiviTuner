import React, { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import {
  ArrowRight,
  BookOpen,
  ChevronLeft,
  ChevronRight,
  Library,
  Lightbulb,
  Search,
  ShieldAlert,
  Tag,
  X,
} from 'lucide-react';
import { FloatingWindow, useFloatingWindowContext } from '../layout/FloatingWindow';
import { TOOL_WINDOW_SPECS } from '../layout/toolWindowRegistry';
import {
  formatShortcutKeys,
  formatShortcutText,
  isMacOS,
  shouldJoinShortcutWithPlus,
} from '../../lib/keyboardPlatform.ts';
import {
  HOW_TO_USE_UI_COPY,
  persistHowToUseLanguage,
  resolveInitialHowToUseLanguage,
} from './howToUseChrome.ts';
import { loadGlossaryEntries, loadTutorialChapters } from './howToUseLoaders.ts';
import {
  getCachedGlossaryEntries,
  getCachedTutorialChapters,
} from './howToUseRegistry.ts';
import {
  createChapterSearchMatcher,
  createGlossarySearchMatcher,
  resolveAdjacentChapterId,
} from './howToUseSearch.ts';
import type {
  GlossaryCategory,
  GlossaryEntry,
  HowToUseLanguage,
  HowToUseUiCopy,
  TutorialChapter,
  TutorialSceneId,
} from './howToUseTypes.ts';
import { TutorialCutoutArt } from './TutorialCutoutArt';

type GuideViewMode = 'guide' | 'glossary';
type GlossaryFilterCategory = GlossaryCategory | 'all';

const GLOSSARY_CATEGORIES: readonly GlossaryFilterCategory[] = [
  'all',
  'formats',
  'reverse',
  'editing',
  'ecu',
];

const CHIP_FALLBACK_LABELS: Readonly<Record<string, string>> = {
  'rom-bin': 'ROM / BIN',
  'xdf-a2l-damos': 'XDF / A2L / DAMOS',
  'srec-hex-vbf': 'SREC / HEX / VBF',
  conflict: 'Conflict',
  'canonical-key': 'Canonical Key',
  'provenance-grade': 'Provenance',
  stale: 'Stale',
  vislevel: 'VisLevel',
  'read-only': 'Read-Only',
  heuristic: 'Heuristic',
  'blind-v3': 'Blind Auto V3',
  'memory-map': 'Memory Map',
  'high-entropy': 'High Entropy',
  'code-xref': 'Code XREF',
  'waveform-pitch': 'Waveform Pitch',
  endianness: 'Endianness LE/BE',
  'change-ledger': 'Change Ledger',
  'calibration-workbench': 'Workbench (6 Tabs)',
  'scalar-bitmask': 'Scalar & Bitmask',
  'value-lookup': 'Value Lookup',
  'sync-group': 'Sync Group',
  'fine-coarse-lsb': 'Fine / Coarse / LSB',
  'smooth-interp': 'Smooth & Interp',
  'axis-rescale': 'Axis Rescale',
  'delta-base': 'Delta vs Base',
  'checksum-crc': 'Checksum & CRC',
  'rsa-tprot': 'RSA / TPROT',
  'similarity-migration': 'Similar & Migration',
  'engineering-toolkit': 'Toolkit (12 Calc)',
  'ostrich-2': 'Ostrich 2.0',
  'arc-track': 'ARC / TRACK',
  'afr-tps-map': 'AFR / TPS / MAP',
  'obd-pid-dtc': 'OBD PID / DTC',
  'uds-services': 'UDS 0x10..0x31',
  'seed-key': 'Seed-Key',
  'protocol-firewall': 'Protocol Firewall',
  'differential-jedec': 'Diff JEDEC',
  'write-boundary-bsl': 'Write-Boundary / BSL',
  'kline-j2534-doip': 'J2534 / K-Line / ELM',
  'virtual-simulator': 'Bench Simulator',
};

const UkFlagIcon: React.FC = () => (
  <svg
    viewBox="0 0 24 16"
    width={14}
    height={10}
    aria-hidden="true"
    className="shrink-0 rounded-[2px] border border-kiviBorder/60"
  >
    <rect width={24} height={16} fill="#012169" />
    <path d="M0 0 L24 16 M24 0 L0 16" stroke="#FFFFFF" strokeWidth={3} />
    <path d="M0 0 L24 16 M24 0 L0 16" stroke="#C8102E" strokeWidth={1.5} />
    <path d="M12 0 V16 M0 8 H24" stroke="#FFFFFF" strokeWidth={4.5} />
    <path d="M12 0 V16 M0 8 H24" stroke="#C8102E" strokeWidth={2.5} />
  </svg>
);

const IdFlagIcon: React.FC = () => (
  <svg
    viewBox="0 0 24 16"
    width={14}
    height={10}
    aria-hidden="true"
    className="shrink-0 rounded-[2px] border border-kiviBorder/60"
  >
    <rect width={24} height={8} y={0} fill="#CE1126" />
    <rect width={24} height={8} y={8} fill="#FFFFFF" />
  </svg>
);

export interface HowToUseModalProps {
  isOpen: boolean;
  onClose: () => void;
  standalone?: boolean;
}

const GlossaryInlineMatches: React.FC<{
  ui: HowToUseUiCopy;
  matches: readonly GlossaryEntry[];
  chapterById: ReadonlyMap<TutorialSceneId, TutorialChapter>;
  onJumpToChapter: (chapterId: TutorialSceneId) => void;
  onOpenGlossarySearch: () => void;
  mac: boolean;
}> = ({ ui, matches, chapterById, onJumpToChapter, onOpenGlossarySearch, mac }) => {
  const preview = matches.slice(0, 4);
  return (
    <section
      data-testid="guide-inline-glossary-matches"
      className="space-y-2 rounded-lg border border-kiviAccent/40 bg-kiviBg p-3"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="inline-flex items-center gap-1.5 text-[11px] font-bold text-kiviInk">
          <Library className="h-3.5 w-3.5 text-kiviAccent" aria-hidden="true" />
          <span>{ui.matchingTermsHeading(matches.length)}</span>
        </span>
        <button
          type="button"
          onClick={onOpenGlossarySearch}
          className="cursor-pointer rounded border border-kiviBorder bg-kiviElevated px-2 py-0.5 text-[10px] font-semibold text-kiviAccent hover:border-kiviAccent focus-visible:outline-2 focus-visible:outline-kiviAccent"
        >
          {ui.viewAllInGlossaryButton}
        </button>
      </div>
      <div className="grid grid-cols-1 gap-2 sm:grid-cols-2">
        {preview.map((entry) => {
          const linked = chapterById.get(entry.relatedChapterId);
          return (
            <div
              key={entry.id}
              className="flex flex-col justify-between gap-1.5 rounded-md border border-kiviBorder bg-kiviSurface p-2.5"
            >
              <div className="space-y-1">
                <div className="flex items-baseline justify-between gap-2">
                  <span className="text-[11px] font-bold text-kiviInk">{entry.term}</span>
                  <span className="shrink-0 font-mono text-[9.5px] text-kiviMuted">
                    {formatShortcutText(entry.uiLabel, mac)}
                  </span>
                </div>
                <p className="text-[10.5px] leading-snug text-kiviSecondary">{entry.summary}</p>
              </div>
              {linked && (
                <button
                  type="button"
                  onClick={() => onJumpToChapter(linked.id)}
                  className="inline-flex w-fit cursor-pointer items-center gap-1 text-[10px] font-semibold text-kiviAccent hover:underline focus-visible:outline-2 focus-visible:outline-kiviAccent"
                >
                  <span>{ui.glossaryOpenChapterButton(linked.index, linked.shortTitle)}</span>
                  <ArrowRight className="h-3 w-3" aria-hidden="true" />
                </button>
              )}
            </div>
          );
        })}
      </div>
    </section>
  );
};

const ChapterKeyTermsBar: React.FC<{
  ui: HowToUseUiCopy;
  termIds: readonly string[];
  expandedTermId: string | null;
  glossaryById: ReadonlyMap<string, GlossaryEntry>;
  onToggleTerm: (termId: string) => void;
  onOpenTermInGlossary: (term: string) => void;
  mac: boolean;
}> = ({
  ui,
  termIds,
  expandedTermId,
  glossaryById,
  onToggleTerm,
  onOpenTermInGlossary,
  mac,
}) => {
  if (termIds.length === 0) return null;
  const activeEntry = expandedTermId ? glossaryById.get(expandedTermId) ?? null : null;

  return (
    <section
      data-testid="chapter-key-terms"
      className="space-y-2 rounded-lg border border-kiviBorder bg-kiviBg px-3 py-2.5"
    >
      <div className="flex flex-wrap items-center gap-1.5">
        <span className="mr-1 inline-flex items-center gap-1 text-[10px] font-semibold uppercase tracking-wider text-kiviMuted">
          <Tag className="h-3 w-3" aria-hidden="true" />
          <span>{ui.chapterTermsHeading}:</span>
        </span>
        {termIds.map((termId) => {
          const entry = glossaryById.get(termId);
          const label = entry?.term ?? CHIP_FALLBACK_LABELS[termId] ?? termId;
          const active = expandedTermId === termId;
          return (
            <button
              key={termId}
              type="button"
              data-testid={`chapter-term-chip-${termId}`}
              aria-expanded={active}
              onClick={() => onToggleTerm(termId)}
              className={`cursor-pointer rounded border px-2 py-0.5 text-[10px] transition-colors focus-visible:outline-2 focus-visible:outline-kiviAccent ${
                active
                  ? 'border-kiviAccent bg-kiviAccent font-semibold text-kiviAccentFg'
                  : 'border-kiviBorder bg-kiviSurface text-kiviSecondary hover:border-kiviAccent hover:text-kiviInk'
              }`}
            >
              {label}
            </button>
          );
        })}
      </div>

      {expandedTermId && (
        <div
          data-testid="chapter-term-preview"
          className="rounded-md border border-kiviBorder bg-kiviSurface px-3 py-2 text-[11px]"
        >
          {activeEntry ? (
            <div className="space-y-1">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <div className="flex flex-wrap items-center gap-2">
                  <span className="font-bold text-kiviInk">{activeEntry.term}</span>
                  <span className="rounded border border-kiviBorder bg-kiviBg px-1.5 py-0.5 font-mono text-[9.5px] text-kiviSecondary">
                    {formatShortcutText(activeEntry.uiLabel, mac)}
                  </span>
                </div>
                <button
                  type="button"
                  onClick={() => onOpenTermInGlossary(activeEntry.term)}
                  className="inline-flex cursor-pointer items-center gap-1 text-[10px] font-semibold text-kiviAccent hover:underline focus-visible:outline-2 focus-visible:outline-kiviAccent"
                >
                  <span>{ui.openInGlossaryLabel}</span>
                  <ArrowRight className="h-3 w-3" aria-hidden="true" />
                </button>
              </div>
              <p className="leading-relaxed text-kiviSecondary">{activeEntry.summary}</p>
              <p className="text-[10px] text-kiviMuted">
                <span className="font-semibold text-kiviSecondary">{ui.glossaryWherePrefix} </span>
                {formatShortcutText(activeEntry.whereInApp, mac)}
              </p>
            </div>
          ) : (
            <p className="text-[10.5px] text-kiviMuted">{ui.loadingGlossaryLabel}</p>
          )}
        </div>
      )}
    </section>
  );
};

const GlossaryView: React.FC<{
  ui: HowToUseUiCopy;
  searchQuery: string;
  entries: readonly GlossaryEntry[] | null;
  filteredEntries: readonly GlossaryEntry[];
  chapterById: ReadonlyMap<TutorialSceneId, TutorialChapter>;
  onResetSearch: () => void;
  onJumpToChapter: (chapterId: TutorialSceneId) => void;
  mac: boolean;
}> = ({
  ui,
  searchQuery,
  entries,
  filteredEntries,
  chapterById,
  onResetSearch,
  onJumpToChapter,
  mac,
}) => {
  if (!entries) {
    return (
      <div className="flex h-full items-center justify-center py-12 text-xs text-kiviMuted">
        {ui.loadingGlossaryLabel}
      </div>
    );
  }

  if (filteredEntries.length === 0) {
    return (
      <div className="flex h-full flex-col items-center justify-center gap-3 py-10 text-center">
        <Library className="h-7 w-7 text-kiviMuted" aria-hidden="true" />
        <div className="space-y-1">
          <p className="text-xs font-semibold text-kiviInk">{ui.glossaryEmptyTitle(searchQuery)}</p>
          <p className="text-[11px] text-kiviMuted">{ui.glossaryEmptyHint}</p>
        </div>
        <button
          type="button"
          data-testid="guide-reset-search"
          onClick={onResetSearch}
          className="min-h-[40px] cursor-pointer rounded-md border border-kiviBorder/70 bg-kiviElevated px-3 py-1.5 text-[11px] font-semibold text-kiviInk hover:border-kiviAccent focus-visible:outline-2 focus-visible:outline-kiviAccent sm:min-h-0"
        >
          {ui.resetSearchButton}
        </button>
      </div>
    );
  }

  return (
    <div className="mx-auto max-w-2xl space-y-2.5">
      {filteredEntries.map((entry) => {
        const linked = chapterById.get(entry.relatedChapterId);
        return (
          <article
            key={entry.id}
            data-testid={`glossary-card-${entry.id}`}
            className="space-y-1.5 rounded-lg border border-kiviBorder bg-kiviBg p-3"
          >
            <div className="flex flex-wrap items-center justify-between gap-2">
              <div className="flex flex-wrap items-center gap-2">
                <h3 className="text-xs font-bold text-kiviInk">{entry.term}</h3>
                <span className="rounded border border-kiviBorder bg-kiviSurface px-1.5 py-0.5 font-mono text-[9.5px] text-kiviSecondary">
                  {formatShortcutText(entry.uiLabel, mac)}
                </span>
              </div>
              <span className="rounded bg-kiviElevated px-1.5 py-0.5 text-[9.5px] font-semibold text-kiviMuted">
                {ui.glossaryCategories[entry.category]}
              </span>
            </div>
            <p className="text-[11px] leading-relaxed text-kiviSecondary">{entry.summary}</p>
            <div className="flex flex-wrap items-center justify-between gap-2 border-t border-kiviBorder/60 pt-1.5 text-[10px]">
              <span className="text-kiviMuted">
                <span className="font-semibold text-kiviSecondary">{ui.glossaryWherePrefix} </span>
                {formatShortcutText(entry.whereInApp, mac)}
              </span>
              {linked && (
                <button
                  type="button"
                  data-testid={`glossary-jump-${entry.id}`}
                  onClick={() => onJumpToChapter(linked.id)}
                  className="inline-flex cursor-pointer items-center gap-1 rounded border border-kiviBorder bg-kiviSurface px-2 py-0.5 font-semibold text-kiviAccent hover:border-kiviAccent focus-visible:outline-2 focus-visible:outline-kiviAccent"
                >
                  <span>{ui.glossaryOpenChapterButton(linked.index, linked.shortTitle)}</span>
                  <ArrowRight className="h-3 w-3" aria-hidden="true" />
                </button>
              )}
            </div>
          </article>
        );
      })}
    </div>
  );
};

const HowToUseBody: React.FC<{
  lang: HowToUseLanguage;
  ui: HowToUseUiCopy;
  viewMode: GuideViewMode;
  onChangeViewMode: (mode: GuideViewMode) => void;
  totalChapters: number;
  searchQuery: string;
  onSearchChange: (q: string) => void;
  filteredChapters: TutorialChapter[];
  activeChapter: TutorialChapter | null;
  onSelectChapter: (id: TutorialSceneId) => void;
  activePin: number | null;
  onTogglePin: (pin: number) => void;
  glossary: readonly GlossaryEntry[] | null;
  glossaryCategory: GlossaryFilterCategory;
  onSelectGlossaryCategory: (cat: GlossaryFilterCategory) => void;
  filteredGlossary: readonly GlossaryEntry[];
  chapterById: ReadonlyMap<TutorialSceneId, TutorialChapter>;
  glossaryById: ReadonlyMap<string, GlossaryEntry>;
  expandedTermId: string | null;
  onToggleTerm: (termId: string) => void;
  onJumpToChapterFromGlossary: (chapterId: TutorialSceneId) => void;
  onOpenGlossarySearch: (query?: string) => void;
  contentRef: React.RefObject<HTMLDivElement>;
}> = ({
  lang,
  ui,
  viewMode,
  onChangeViewMode,
  totalChapters,
  searchQuery,
  onSearchChange,
  filteredChapters,
  activeChapter,
  onSelectChapter,
  activePin,
  onTogglePin,
  glossary,
  glossaryCategory,
  onSelectGlossaryCategory,
  filteredGlossary,
  chapterById,
  glossaryById,
  expandedTermId,
  onToggleTerm,
  onJumpToChapterFromGlossary,
  onOpenGlossarySearch,
  contentRef,
}) => {
  const { width } = useFloatingWindowContext();
  const isWide = width >= 660;
  const searchInputRef = useRef<HTMLInputElement>(null);
  const mac = isMacOS();

  const modeSwitcher = (
    <div
      role="group"
      aria-label={ui.modeGroupLabel}
      className="grid grid-cols-2 gap-1 rounded-md border border-kiviBorder bg-kiviBg p-0.5 text-[10.5px]"
    >
      <button
        type="button"
        data-testid="guide-mode-chapters"
        aria-pressed={viewMode === 'guide'}
        onClick={() => onChangeViewMode('guide')}
        className={`inline-flex cursor-pointer items-center justify-center gap-1 rounded px-2 py-1 transition-colors focus-visible:outline-2 focus-visible:outline-kiviAccent ${
          viewMode === 'guide'
            ? 'bg-kiviAccent font-semibold text-kiviAccentFg'
            : 'text-kiviSecondary hover:text-kiviInk'
        }`}
      >
        <BookOpen className="h-3 w-3 shrink-0" aria-hidden="true" />
        <span className="truncate">{ui.modeGuideLabel}</span>
      </button>
      <button
        type="button"
        data-testid="guide-mode-glossary"
        aria-pressed={viewMode === 'glossary'}
        onClick={() => onChangeViewMode('glossary')}
        className={`inline-flex cursor-pointer items-center justify-center gap-1 rounded px-2 py-1 transition-colors focus-visible:outline-2 focus-visible:outline-kiviAccent ${
          viewMode === 'glossary'
            ? 'bg-kiviAccent font-semibold text-kiviAccentFg'
            : 'text-kiviSecondary hover:text-kiviInk'
        }`}
      >
        <Library className="h-3 w-3 shrink-0" aria-hidden="true" />
        <span className="truncate">{ui.modeGlossaryLabel}</span>
      </button>
    </div>
  );

  const searchBox = (
    <div className="relative">
      <label htmlFor="guide-search" className="sr-only">
        {ui.searchLabel}
      </label>
      <Search className="pointer-events-none absolute left-2.5 top-2.5 h-3.5 w-3.5 text-kiviMuted" aria-hidden="true" />
      <input
        ref={searchInputRef}
        id="guide-search"
        data-testid="guide-search-input"
        type="text"
        value={searchQuery}
        onChange={(e) => onSearchChange(e.target.value)}
        placeholder={viewMode === 'glossary' ? ui.glossarySearchPlaceholder : ui.searchPlaceholder}
        className="w-full rounded-md border border-kiviBorder/70 bg-kiviBg py-1.5 pl-8 pr-7 text-[11px] text-kiviInk placeholder:text-kiviMuted focus:border-kiviAccent focus-visible:outline-2 focus-visible:outline-kiviAccent"
      />
      {searchQuery && (
        <button
          type="button"
          onClick={() => {
            onSearchChange('');
            searchInputRef.current?.focus();
          }}
          aria-label={ui.clearSearchLabel}
          className="absolute right-2 top-2 cursor-pointer text-kiviMuted hover:text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent"
        >
          <X className="h-3.5 w-3.5" aria-hidden="true" />
        </button>
      )}
    </div>
  );

  const categoryCounts = useMemo(() => {
    const counts: Record<GlossaryFilterCategory, number> = {
      all: glossary?.length ?? 0,
      formats: 0,
      reverse: 0,
      editing: 0,
      ecu: 0,
    };
    if (glossary) {
      for (const item of glossary) {
        counts[item.category] += 1;
      }
    }
    return counts;
  }, [glossary]);

  const chapterButtons = filteredChapters.map((ch) => {
    const selected = activeChapter?.id === ch.id;
    return (
      <button
        key={ch.id}
        type="button"
        data-testid={`guide-chapter-${ch.id}`}
        aria-current={selected ? 'step' : undefined}
        onClick={() => onSelectChapter(ch.id)}
        className={`flex max-w-full cursor-pointer items-center gap-1.5 rounded-lg border text-left text-[11px] transition-colors focus-visible:outline-2 focus-visible:outline-kiviAccent ${
          isWide ? 'w-full px-2.5 py-2' : 'min-h-[28px] px-2 py-1'
        } ${
          selected
            ? 'border-kiviAccent bg-kiviElevated font-semibold text-kiviInk'
            : isWide
              ? 'border-transparent bg-transparent text-kiviSecondary hover:border-kiviBorder hover:bg-kiviElevated hover:text-kiviInk'
              : 'border-kiviBorder bg-kiviBg text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk'
        }`}
      >
        <span
          className={`inline-flex shrink-0 items-center justify-center rounded text-[10px] font-bold tabular-nums ${
            isWide ? 'h-5 w-5' : 'h-4 w-4'
          } ${
            selected
              ? 'bg-kiviAccent text-kiviAccentFg'
              : 'border border-kiviBorder bg-kiviBg text-kiviMuted'
          }`}
        >
          {ch.index}
        </span>
        <span className="min-w-0 truncate">{ch.shortTitle}</span>
      </button>
    );
  });

  const glossaryCategoryButtons = GLOSSARY_CATEGORIES.map((cat) => {
    const selected = glossaryCategory === cat;
    const label = cat === 'all' ? ui.glossaryAllCategory : ui.glossaryCategories[cat];
    return (
      <button
        key={cat}
        type="button"
        data-testid={`glossary-category-${cat}`}
        aria-pressed={selected}
        onClick={() => onSelectGlossaryCategory(cat)}
        className={`flex max-w-full cursor-pointer items-center justify-between gap-2 rounded-lg border text-left text-[11px] transition-colors focus-visible:outline-2 focus-visible:outline-kiviAccent ${
          isWide ? 'w-full px-2.5 py-2' : 'min-h-[28px] px-2 py-1'
        } ${
          selected
            ? 'border-kiviAccent bg-kiviElevated font-semibold text-kiviInk'
            : isWide
              ? 'border-transparent bg-transparent text-kiviSecondary hover:border-kiviBorder hover:bg-kiviElevated hover:text-kiviInk'
              : 'border-kiviBorder bg-kiviBg text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk'
        }`}
      >
        <span className="min-w-0 truncate">{label}</span>
        {glossary && (
          <span className="shrink-0 font-mono text-[10px] text-kiviMuted tabular-nums">
            {categoryCounts[cat]}
          </span>
        )}
      </button>
    );
  });

  const showInlineGlossaryMatches =
    viewMode === 'guide' && searchQuery.trim().length >= 2 && filteredGlossary.length > 0;

  return (
    <div
      data-testid="how-to-use-body"
      className={`flex min-h-0 flex-1 overflow-hidden ${isWide ? 'flex-row' : 'flex-col'}`}
    >
      {isWide ? (
        <aside data-testid="guide-sidebar" className="flex w-[228px] shrink-0 flex-col bg-kiviSurface">
          <div className="shrink-0 space-y-2 px-3 pt-3 pb-2">
            {modeSwitcher}
            {searchBox}
            <div className="text-[10px] text-kiviMuted tabular-nums">
              {viewMode === 'glossary'
                ? ui.glossaryCountLabel(filteredGlossary.length, glossary?.length ?? 0)
                : ui.matchingTopicsCount(filteredChapters.length, totalChapters)}
            </div>
          </div>
          <nav
            aria-label={viewMode === 'glossary' ? ui.glossaryCategoryAriaLabel : ui.chapterListAriaLabel}
            className="flex-1 space-y-1 overflow-y-auto p-2.5"
          >
            {viewMode === 'glossary' ? glossaryCategoryButtons : chapterButtons}
          </nav>
        </aside>
      ) : (
        <div
          data-testid="guide-compact-nav-card"
          className="flex shrink-0 flex-col gap-2 bg-kiviSurface px-3 py-2"
        >
          <div className="flex flex-wrap items-center gap-2">
            <div className="min-w-[168px] flex-1">{modeSwitcher}</div>
            <div className="min-w-[180px] flex-[2]">{searchBox}</div>
          </div>
          <nav
            aria-label={viewMode === 'glossary' ? ui.glossaryCategoryAriaLabel : ui.chapterListAriaLabel}
            data-testid="guide-chapter-strip"
            className="flex flex-wrap items-center gap-1"
          >
            {viewMode === 'glossary' ? glossaryCategoryButtons : chapterButtons}
          </nav>
        </div>
      )}

      <div ref={contentRef} className="min-w-0 flex-1 overflow-y-auto bg-kiviSurface p-4 sm:p-5">
        {viewMode === 'glossary' ? (
          <GlossaryView
            ui={ui}
            searchQuery={searchQuery}
            entries={glossary}
            filteredEntries={filteredGlossary}
            chapterById={chapterById}
            onResetSearch={() => {
              onSearchChange('');
              onSelectGlossaryCategory('all');
            }}
            onJumpToChapter={onJumpToChapterFromGlossary}
            mac={mac}
          />
        ) : (
          <div className="mx-auto max-w-2xl space-y-4">
            {showInlineGlossaryMatches && (
              <GlossaryInlineMatches
                ui={ui}
                matches={filteredGlossary}
                chapterById={chapterById}
                onJumpToChapter={onJumpToChapterFromGlossary}
                onOpenGlossarySearch={() => onOpenGlossarySearch()}
                mac={mac}
              />
            )}

            {totalChapters === 0 ? (
              <div className="flex h-full items-center justify-center py-12 text-xs text-kiviMuted">
                {ui.loadingGuideLabel}
              </div>
            ) : !activeChapter ? (
              <div className="flex h-full flex-col items-center justify-center gap-3 py-10 text-center">
                <BookOpen className="h-7 w-7 text-kiviMuted" aria-hidden="true" />
                <div className="space-y-1">
                  <p className="text-xs font-semibold text-kiviInk">{ui.topicNotFoundTitle(searchQuery)}</p>
                  <p className="text-[11px] text-kiviMuted">{ui.topicNotFoundHint}</p>
                </div>
                <button
                  type="button"
                  data-testid="guide-reset-search"
                  onClick={() => onSearchChange('')}
                  className="min-h-[40px] cursor-pointer rounded-md border border-kiviBorder/70 bg-kiviElevated px-3 py-1.5 text-[11px] font-semibold text-kiviInk hover:border-kiviAccent focus-visible:outline-2 focus-visible:outline-kiviAccent sm:min-h-0"
                >
                  {ui.resetSearchButton}
                </button>
              </div>
            ) : (
              <>
                <header className="space-y-1">
                  <div className="flex flex-wrap items-center justify-between gap-2 text-[10px] text-kiviMuted">
                    <span className="font-semibold uppercase tracking-wider text-kiviAccent tabular-nums">
                      {ui.stepOfTotal(activeChapter.index, totalChapters)}
                    </span>
                    <span className="max-w-full truncate rounded border border-kiviBorder bg-kiviBg px-2 py-0.5 text-kiviSecondary">
                      {formatShortcutText(activeChapter.menuPath, mac)}
                    </span>
                  </div>
                  <h3 className="text-sm font-bold text-kiviInk sm:text-base">{activeChapter.title}</h3>
                  <p className="text-[11px] leading-relaxed text-kiviSecondary">{activeChapter.subtitle}</p>
                </header>

                <figure className="overflow-hidden rounded-lg border border-kiviBorder bg-kiviBg">
                  <div className="aspect-[560/270] w-full">
                    <TutorialCutoutArt
                      sceneId={activeChapter.id}
                      lang={lang}
                      ariaLabel={activeChapter.figureAriaLabel}
                      activePin={activePin}
                      onSelectPin={onTogglePin}
                    />
                  </div>
                  <figcaption className="border-t border-kiviBorder bg-kiviElevated/50 px-3 py-1.5 text-[10px] text-kiviMuted">
                    {activeChapter.figureCaption}
                  </figcaption>
                </figure>

                <div className="grid grid-cols-1 gap-2 sm:grid-cols-3">
                  {activeChapter.callouts.map((c) => {
                    const pressed = activePin === c.pin;
                    return (
                      <button
                        key={c.pin}
                        type="button"
                        data-testid={`guide-callout-pin-${c.pin}`}
                        aria-pressed={pressed}
                        onClick={() => onTogglePin(c.pin)}
                        className={`flex min-h-[44px] cursor-pointer flex-col items-start gap-1 rounded-lg border p-2.5 text-left transition-colors focus-visible:outline-2 focus-visible:outline-kiviAccent ${
                          pressed
                            ? 'border-kiviAccent bg-kiviElevated'
                            : 'border-kiviBorder bg-kiviBg hover:border-kiviBorder/70'
                        }`}
                      >
                        <div className="flex w-full items-center gap-1.5">
                          <span
                            className={`inline-flex h-4 w-4 shrink-0 items-center justify-center rounded-full text-[10px] font-bold tabular-nums ${
                              pressed
                                ? 'bg-kiviAccent text-kiviAccentFg'
                                : 'border border-kiviBorder/70 bg-kiviSurface text-kiviInk'
                            }`}
                          >
                            {c.pin}
                          </span>
                          <span className="min-w-0 text-[11px] font-semibold leading-tight text-kiviInk">{c.label}</span>
                        </div>
                        <p className="text-[10px] leading-snug text-kiviSecondary">
                          {formatShortcutText(c.detail, mac)}
                        </p>
                      </button>
                    );
                  })}
                </div>

                {activeChapter.termIds && activeChapter.termIds.length > 0 && (
                  <ChapterKeyTermsBar
                    ui={ui}
                    termIds={activeChapter.termIds}
                    expandedTermId={expandedTermId}
                    glossaryById={glossaryById}
                    onToggleTerm={onToggleTerm}
                    onOpenTermInGlossary={(term) => onOpenGlossarySearch(term)}
                    mac={mac}
                  />
                )}

                <section className="space-y-2 rounded-lg border border-kiviBorder bg-kiviBg p-3.5">
                  <h4 className="text-[11px] font-bold uppercase tracking-wider text-kiviSecondary">
                    {ui.workflowStepsHeading}
                  </h4>
                  <ol className="space-y-2">
                    {activeChapter.steps.map((step, i) => (
                      <li key={i} className="flex items-start gap-2.5 text-[11px] leading-relaxed text-kiviInk">
                        <span className="mt-0.5 inline-flex h-4 w-4 shrink-0 items-center justify-center rounded bg-kiviElevated text-[10px] font-bold text-kiviSecondary tabular-nums">
                          {i + 1}
                        </span>
                        <span>{formatShortcutText(step, mac)}</span>
                      </li>
                    ))}
                  </ol>
                </section>

                {activeChapter.shortcuts.length > 0 && (
                  <div className="flex flex-wrap items-center gap-2 rounded-lg border border-kiviBorder bg-kiviBg px-3 py-2">
                    <span className="text-[10px] font-semibold uppercase tracking-wider text-kiviMuted">
                      {ui.shortcutsHeading}
                    </span>
                    {activeChapter.shortcuts.map((sc) => {
                      const displayKeys = formatShortcutKeys(sc.keys, mac);
                      const joinWithPlus = shouldJoinShortcutWithPlus(displayKeys, mac);
                      return (
                        <div key={sc.action} className="inline-flex items-center gap-1.5 rounded border border-kiviBorder bg-kiviSurface px-2 py-1 text-[10px]">
                          <span className="inline-flex items-center gap-0.5">
                            {displayKeys.map((k, kIdx) => (
                              <React.Fragment key={kIdx}>
                                <kbd className="rounded border border-kiviBorder/70 bg-kiviElevated px-1 font-sans text-[10px] font-bold text-kiviInk">
                                  {k}
                                </kbd>
                                {joinWithPlus && kIdx < displayKeys.length - 1 && (
                                  <span className="text-kiviMuted">+</span>
                                )}
                              </React.Fragment>
                            ))}
                          </span>
                          <span className="text-kiviSecondary">{sc.action}</span>
                        </div>
                      );
                    })}
                  </div>
                )}

                <div className="flex items-start gap-2 rounded-lg border border-kiviBorder bg-kiviElevated/60 px-3 py-2.5 text-[11px] text-kiviSecondary">
                  <Lightbulb className="mt-0.5 h-3.5 w-3.5 shrink-0 text-kiviWarn" aria-hidden="true" />
                  <p className="leading-relaxed">
                    <span className="font-semibold text-kiviInk">{ui.tipHeading} </span>
                    {formatShortcutText(activeChapter.tip, mac)}
                  </p>
                </div>

                <div
                  data-testid="howto-safety-banner"
                  className="flex items-start gap-2 rounded-lg border border-kiviWarn/40 bg-kiviWarn/10 px-3 py-2 text-[10.5px] text-kiviInk"
                >
                  <ShieldAlert className="mt-0.5 h-3.5 w-3.5 shrink-0 text-kiviWarn" aria-hidden="true" />
                  <div className="space-y-0.5">
                    <div className="font-semibold text-kiviWarn">{ui.safetyBannerHeading}</div>
                    <ul className="list-disc pl-4 text-kiviSecondary">
                      {ui.safetyBannerItems.map((item) => (
                        <li key={item}>{item}</li>
                      ))}
                    </ul>
                  </div>
                </div>
              </>
            )}
          </div>
        )}
      </div>
    </div>
  );
};

const HowToUseFooter: React.FC<{
  ui: HowToUseUiCopy;
  viewMode: GuideViewMode;
  totalChapters: number;
  activeChapter: TutorialChapter | null;
  prevId: TutorialSceneId | null;
  nextId: TutorialSceneId | null;
  glossaryMatched: number;
  glossaryTotal: number;
  onSelectChapter: (id: TutorialSceneId) => void;
  onBackToGuide: () => void;
  onClose: () => void;
}> = ({
  ui,
  viewMode,
  totalChapters,
  activeChapter,
  prevId,
  nextId,
  glossaryMatched,
  glossaryTotal,
  onSelectChapter,
  onBackToGuide,
  onClose,
}) => {
  const { width } = useFloatingWindowContext();
  return (
    <div className="flex shrink-0 items-center justify-between gap-2 border-t border-kiviBorder bg-kiviSurface px-4 py-2 text-[11px] text-kiviMuted">
      <div className="flex items-center gap-3 tabular-nums">
        <span>
          {viewMode === 'glossary'
            ? ui.glossaryCountLabel(glossaryMatched, glossaryTotal)
            : ui.chapterCounter(activeChapter ? activeChapter.index : 0, totalChapters)}
        </span>
        {width >= 520 && (
          <span className="inline-flex items-center gap-1.5">
            <kbd className="rounded border border-kiviBorder/70 bg-kiviElevated px-1.5 py-0.5 text-[10px] text-kiviSecondary">
              {ui.escLabel}
            </kbd>
            <span>{ui.closeKeyLabel}</span>
          </span>
        )}
      </div>
      <div className="flex items-center gap-2">
        {viewMode === 'glossary' ? (
          <>
            <button
              type="button"
              onClick={onBackToGuide}
              className="inline-flex min-h-[44px] cursor-pointer items-center gap-1 rounded-md border border-kiviBorder/70 bg-kiviElevated px-3 py-1 text-[11px] font-medium text-kiviInk transition-colors hover:border-kiviAccent focus-visible:outline-2 focus-visible:outline-kiviAccent sm:min-h-[30px]"
            >
              <ChevronLeft className="h-3.5 w-3.5" aria-hidden="true" />
              <span>{ui.backToGuideButton}</span>
            </button>
            <button
              type="button"
              onClick={onClose}
              className="inline-flex min-h-[44px] cursor-pointer items-center gap-1 rounded-md border border-kiviAccent bg-kiviAccent px-3 py-1 text-[11px] font-semibold text-kiviAccentFg transition-opacity hover:opacity-90 focus-visible:outline-2 focus-visible:outline-kiviAccent sm:min-h-[30px]"
            >
              <span>{ui.doneButton}</span>
            </button>
          </>
        ) : (
          <>
            <button
              type="button"
              data-testid="guide-prev-btn"
              disabled={!prevId}
              onClick={() => prevId && onSelectChapter(prevId)}
              className="inline-flex min-h-[44px] cursor-pointer items-center gap-1 rounded-md border border-kiviBorder/70 bg-kiviElevated px-3 py-1 text-[11px] font-medium text-kiviInk transition-colors hover:border-kiviAccent focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:opacity-40 sm:min-h-[30px]"
            >
              <ChevronLeft className="h-3.5 w-3.5" aria-hidden="true" />
              <span>{ui.prevButton}</span>
            </button>
            <button
              type="button"
              data-testid="guide-next-btn"
              onClick={() => (nextId ? onSelectChapter(nextId) : onClose())}
              className="inline-flex min-h-[44px] cursor-pointer items-center gap-1 rounded-md border border-kiviAccent bg-kiviAccent px-3 py-1 text-[11px] font-semibold text-kiviAccentFg transition-opacity hover:opacity-90 focus-visible:outline-2 focus-visible:outline-kiviAccent sm:min-h-[30px]"
            >
              <span>{nextId ? ui.nextButton : ui.doneButton}</span>
              {nextId && <ChevronRight className="h-3.5 w-3.5" aria-hidden="true" />}
            </button>
          </>
        )}
      </div>
    </div>
  );
};

export const HowToUseModal: React.FC<HowToUseModalProps> = ({ isOpen, onClose, standalone = false }) => {
  const [lang, setLang] = useState<HowToUseLanguage>(() => resolveInitialHowToUseLanguage());
  const [viewMode, setViewMode] = useState<GuideViewMode>('guide');
  const [searchQuery, setSearchQuery] = useState('');
  const [selectedId, setSelectedId] = useState<TutorialSceneId>('workspace');
  const [activePin, setActivePin] = useState<number | null>(1);
  const [glossaryCategory, setGlossaryCategory] = useState<GlossaryFilterCategory>('all');
  const [expandedTermId, setExpandedTermId] = useState<string | null>(null);
  const [chapters, setChapters] = useState<readonly TutorialChapter[]>(
    () => getCachedTutorialChapters(lang) ?? []
  );
  const [glossary, setGlossary] = useState<readonly GlossaryEntry[] | null>(() =>
    getCachedGlossaryEntries(lang)
  );
  const contentRef = useRef<HTMLDivElement>(null);
  const pendingScrollTopRef = useRef<number | null>(null);
  const lastViewKeyRef = useRef<string>('guide:workspace');

  useEffect(() => {
    if (isOpen) {
      setViewMode('guide');
      setSearchQuery('');
      setSelectedId('workspace');
      setActivePin(1);
      setGlossaryCategory('all');
      setExpandedTermId(null);
    }
  }, [isOpen]);

  const activeWindow = isOpen || standalone;

  useEffect(() => {
    if (!activeWindow) return;
    const cached = getCachedTutorialChapters(lang);
    if (cached) {
      setChapters(cached);
      return;
    }
    let cancelled = false;
    void loadTutorialChapters(lang).then((loaded) => {
      if (!cancelled) setChapters(loaded);
    });
    return () => {
      cancelled = true;
    };
  }, [activeWindow, lang]);

  const needsGlossary =
    activeWindow &&
    (viewMode === 'glossary' || searchQuery.trim().length >= 2 || expandedTermId !== null);

  useEffect(() => {
    if (!needsGlossary) return;
    const cached = getCachedGlossaryEntries(lang);
    if (cached) {
      setGlossary(cached);
      return;
    }
    let cancelled = false;
    void loadGlossaryEntries(lang).then((loaded) => {
      if (!cancelled) setGlossary(loaded);
    });
    return () => {
      cancelled = true;
    };
  }, [needsGlossary, lang]);

  const ui = HOW_TO_USE_UI_COPY[lang];
  const chapterMatcher = useMemo(() => createChapterSearchMatcher(chapters), [chapters]);
  const filteredChapters = useMemo(
    () => chapterMatcher(searchQuery),
    [chapterMatcher, searchQuery]
  );
  const activeChapter = useMemo(
    () =>
      filteredChapters.length === 0
        ? null
        : filteredChapters.find((c) => c.id === selectedId) ?? filteredChapters[0],
    [filteredChapters, selectedId]
  );

  const glossaryMatcher = useMemo(
    () => (glossary ? createGlossarySearchMatcher(glossary) : null),
    [glossary]
  );
  const filteredGlossary = useMemo(() => {
    if (!glossaryMatcher) return [];
    const activeCat = viewMode === 'glossary' ? glossaryCategory : 'all';
    return glossaryMatcher(searchQuery, activeCat);
  }, [glossaryMatcher, searchQuery, viewMode, glossaryCategory]);

  const chapterById = useMemo(
    () => new Map<TutorialSceneId, TutorialChapter>(chapters.map((ch) => [ch.id, ch])),
    [chapters]
  );

  const glossaryById = useMemo(
    () => new Map<string, GlossaryEntry>((glossary ?? []).map((entry) => [entry.id, entry])),
    [glossary]
  );

  const viewKey = `${viewMode}:${activeChapter?.id ?? 'none'}`;
  useEffect(() => {
    if (lastViewKeyRef.current !== viewKey) {
      lastViewKeyRef.current = viewKey;
      contentRef.current?.scrollTo({ top: 0 });
    }
  }, [viewKey]);

  useLayoutEffect(() => {
    if (pendingScrollTopRef.current !== null && contentRef.current) {
      contentRef.current.scrollTop = pendingScrollTopRef.current;
      pendingScrollTopRef.current = null;
    }
  }, [lang]);

  const handleSelectLanguage = (nextLang: HowToUseLanguage) => {
    if (nextLang === lang) return;
    pendingScrollTopRef.current = contentRef.current?.scrollTop ?? null;
    persistHowToUseLanguage(nextLang);
    const cachedCh = getCachedTutorialChapters(nextLang);
    if (cachedCh) setChapters(cachedCh);
    const cachedGl = getCachedGlossaryEntries(nextLang);
    if (cachedGl) setGlossary(cachedGl);
    setLang(nextLang);
  };

  const handleSelectChapter = (id: TutorialSceneId) => {
    setSelectedId(id);
    setActivePin(1);
    setExpandedTermId(null);
  };

  const handleJumpToChapterFromGlossary = (chapterId: TutorialSceneId) => {
    setViewMode('guide');
    setSearchQuery('');
    setSelectedId(chapterId);
    setActivePin(1);
    setExpandedTermId(null);
  };

  const handleOpenGlossarySearch = (query?: string) => {
    setViewMode('glossary');
    setGlossaryCategory('all');
    if (typeof query === 'string') {
      setSearchQuery(query);
    }
  };

  const navList = filteredChapters.length > 0 ? filteredChapters : chapters;
  const prevId = activeChapter ? resolveAdjacentChapterId(navList, activeChapter.id, -1) : null;
  const nextId = activeChapter ? resolveAdjacentChapterId(navList, activeChapter.id, 1) : null;
  const spec = TOOL_WINDOW_SPECS.guide;

  const languageSwitcher = (
    <div
      data-testid="howto-lang-switcher"
      role="group"
      aria-label={ui.switcherGroupLabel}
      className="mr-1 inline-flex shrink-0 items-center rounded-md border border-kiviBorder bg-kiviBg p-0.5 text-[10px]"
    >
      <button
        type="button"
        data-testid="howto-lang-en"
        aria-pressed={lang === 'en'}
        aria-label={ui.switchToEnAria}
        onClick={() => handleSelectLanguage('en')}
        className={`inline-flex cursor-pointer items-center gap-1 rounded px-1.5 py-0.5 transition-colors focus-visible:outline-2 focus-visible:outline-kiviAccent ${
          lang === 'en'
            ? 'bg-kiviAccent font-semibold text-kiviAccentFg'
            : 'text-kiviSecondary hover:text-kiviInk'
        }`}
      >
        <UkFlagIcon />
        <span className="hidden sm:inline">{ui.langNameEn}</span>
        <span className="sm:hidden">EN</span>
      </button>
      <button
        type="button"
        data-testid="howto-lang-id"
        aria-pressed={lang === 'id'}
        aria-label={ui.switchToIdAria}
        onClick={() => handleSelectLanguage('id')}
        className={`inline-flex cursor-pointer items-center gap-1 rounded px-1.5 py-0.5 transition-colors focus-visible:outline-2 focus-visible:outline-kiviAccent ${
          lang === 'id'
            ? 'bg-kiviAccent font-semibold text-kiviAccentFg'
            : 'text-kiviSecondary hover:text-kiviInk'
        }`}
      >
        <IdFlagIcon />
        <span className="hidden sm:inline">{ui.langNameId}</span>
        <span className="sm:hidden">ID</span>
      </button>
    </div>
  );

  return (
    <FloatingWindow
      windowId="guide"
      isOpen={isOpen}
      onClose={onClose}
      title={ui.windowTitle}
      titleId="how-to-use-modal-title"
      badge={ui.windowBadge}
      icon={<BookOpen className="h-4 w-4" aria-hidden="true" />}
      headerActions={languageSwitcher}
      titlebarTone="surface"
      defaultWidth={spec.width}
      defaultHeight={spec.height}
      minWidth={spec.minWidth}
      minHeight={spec.minHeight}
      dock={spec.dock}
      standalone={standalone}
      popoutToolId="guide"
      closeLabel={ui.closeLabel}
      footer={
        <HowToUseFooter
          ui={ui}
          viewMode={viewMode}
          totalChapters={chapters.length}
          activeChapter={activeChapter}
          prevId={prevId}
          nextId={nextId}
          glossaryMatched={filteredGlossary.length}
          glossaryTotal={glossary?.length ?? 0}
          onSelectChapter={handleSelectChapter}
          onBackToGuide={() => setViewMode('guide')}
          onClose={onClose}
        />
      }
    >
      <HowToUseBody
        lang={lang}
        ui={ui}
        viewMode={viewMode}
        onChangeViewMode={setViewMode}
        totalChapters={chapters.length}
        searchQuery={searchQuery}
        onSearchChange={setSearchQuery}
        filteredChapters={filteredChapters}
        activeChapter={activeChapter}
        onSelectChapter={handleSelectChapter}
        activePin={activePin}
        onTogglePin={(pin) => setActivePin((cur) => (cur === pin ? null : pin))}
        glossary={glossary}
        glossaryCategory={glossaryCategory}
        onSelectGlossaryCategory={setGlossaryCategory}
        filteredGlossary={filteredGlossary}
        chapterById={chapterById}
        glossaryById={glossaryById}
        expandedTermId={expandedTermId}
        onToggleTerm={(termId) => setExpandedTermId((cur) => (cur === termId ? null : termId))}
        onJumpToChapterFromGlossary={handleJumpToChapterFromGlossary}
        onOpenGlossarySearch={handleOpenGlossarySearch}
        contentRef={contentRef}
      />
    </FloatingWindow>
  );
};
