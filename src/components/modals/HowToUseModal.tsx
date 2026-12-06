import React, { useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import { BookOpen, ChevronLeft, ChevronRight, Lightbulb, Search, ShieldAlert, X } from 'lucide-react';
import { FloatingWindow, useFloatingWindowContext } from '../layout/FloatingWindow';
import { TOOL_WINDOW_SPECS } from '../layout/toolWindowRegistry';
import {
  filterTutorialChapters,
  getTutorialChapters,
  resolveAdjacentChapterId,
  type TutorialChapter,
  type TutorialSceneId,
} from './howToUseData.ts';
import {
  HOW_TO_USE_UI_COPY,
  persistHowToUseLanguage,
  resolveInitialHowToUseLanguage,
  type HowToUseLanguage,
  type HowToUseUiCopy,
} from './howToUseI18n.ts';
import { TutorialCutoutArt } from './TutorialCutoutArt';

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

const HowToUseBody: React.FC<{
  lang: HowToUseLanguage;
  ui: HowToUseUiCopy;
  totalChapters: number;
  searchQuery: string;
  onSearchChange: (q: string) => void;
  filteredChapters: TutorialChapter[];
  activeChapter: TutorialChapter | null;
  onSelectChapter: (id: TutorialSceneId) => void;
  activePin: number | null;
  onTogglePin: (pin: number) => void;
  contentRef: React.RefObject<HTMLDivElement>;
}> = ({
  lang,
  ui,
  totalChapters,
  searchQuery,
  onSearchChange,
  filteredChapters,
  activeChapter,
  onSelectChapter,
  activePin,
  onTogglePin,
  contentRef,
}) => {
  const { width } = useFloatingWindowContext();
  const isWide = width >= 660;
  const searchInputRef = useRef<HTMLInputElement>(null);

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
        placeholder={ui.searchPlaceholder}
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
          className="cursor-pointer absolute right-2 top-2 text-kiviMuted hover:text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent"
        >
          <X className="h-3.5 w-3.5" aria-hidden="true" />
        </button>
      )}
    </div>
  );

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
          isWide
            ? 'w-full px-2.5 py-2'
            : 'min-h-[28px] px-2 py-1'
        } ${
          selected
            ? 'border-kiviAccent bg-kiviElevated font-semibold text-kiviInk'
            : isWide
              ? 'border-transparent bg-transparent text-kiviSecondary hover:border-kiviBorder hover:bg-kiviSurface hover:text-kiviInk'
              : 'border-kiviBorder bg-kiviSurface text-kiviSecondary hover:text-kiviInk'
        }`}
      >
        <span
          className={`inline-flex shrink-0 items-center justify-center rounded text-[10px] font-bold tabular-nums ${
            isWide ? 'h-5 w-5' : 'h-4 w-4'
          } ${
            selected
              ? 'bg-kiviAccent text-kiviAccentFg'
              : 'border border-kiviBorder bg-kiviSurface text-kiviMuted'
          }`}
        >
          {ch.index}
        </span>
        <span className="min-w-0 truncate">{ch.shortTitle}</span>
      </button>
    );
  });

  return (
    <div
      data-testid="how-to-use-body"
      className={`flex min-h-0 flex-1 overflow-hidden ${isWide ? 'flex-row' : 'flex-col'}`}
    >
      {isWide ? (
        <aside className="flex w-[228px] shrink-0 flex-col border-r border-kiviBorder bg-kiviBg">
          <div className="shrink-0 space-y-1.5 border-b border-kiviBorder p-3">
            {searchBox}
            <div className="text-[10px] text-kiviMuted tabular-nums">
              {ui.matchingTopicsCount(filteredChapters.length, totalChapters)}
            </div>
          </div>
          <nav aria-label={ui.chapterListAriaLabel} className="flex-1 space-y-1 overflow-y-auto p-2.5">
            {chapterButtons}
          </nav>
        </aside>
      ) : (
        <div
          data-testid="guide-compact-nav-card"
          className="flex shrink-0 flex-col gap-2 border-b border-kiviBorder bg-kiviSurface px-3 py-2"
        >
          {searchBox}
          <nav
            aria-label={ui.chapterListAriaLabel}
            data-testid="guide-chapter-strip"
            className="flex flex-wrap items-center gap-1"
          >
            {chapterButtons}
          </nav>
        </div>
      )}

      <div ref={contentRef} className="min-w-0 flex-1 overflow-y-auto bg-kiviSurface p-4 sm:p-5">
        {!activeChapter ? (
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
          <div className="mx-auto max-w-2xl space-y-4">
            <header className="space-y-1">
              <div className="flex flex-wrap items-center justify-between gap-2 text-[10px] text-kiviMuted">
                <span className="font-semibold uppercase tracking-wider text-kiviAccent tabular-nums">
                  {ui.stepOfTotal(activeChapter.index, totalChapters)}
                </span>
                <span className="max-w-full truncate rounded border border-kiviBorder bg-kiviBg px-2 py-0.5 text-kiviSecondary">
                  {activeChapter.menuPath}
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
                    <p className="text-[10px] leading-snug text-kiviSecondary">{c.detail}</p>
                  </button>
                );
              })}
            </div>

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
                    <span>{step}</span>
                  </li>
                ))}
              </ol>
            </section>

            {activeChapter.shortcuts.length > 0 && (
              <div className="flex flex-wrap items-center gap-2 rounded-lg border border-kiviBorder bg-kiviBg px-3 py-2">
                <span className="text-[10px] font-semibold uppercase tracking-wider text-kiviMuted">
                  {ui.shortcutsHeading}
                </span>
                {activeChapter.shortcuts.map((sc) => (
                  <div key={sc.action} className="inline-flex items-center gap-1.5 rounded border border-kiviBorder bg-kiviSurface px-2 py-1 text-[10px]">
                    <span className="inline-flex items-center gap-0.5">
                      {sc.keys.map((k, kIdx) => (
                        <React.Fragment key={kIdx}>
                          <kbd className="rounded border border-kiviBorder/70 bg-kiviElevated px-1 font-sans text-[10px] font-bold text-kiviInk">
                            {k}
                          </kbd>
                          {kIdx < sc.keys.length - 1 && <span className="text-kiviMuted">+</span>}
                        </React.Fragment>
                      ))}
                    </span>
                    <span className="text-kiviSecondary">{sc.action}</span>
                  </div>
                ))}
              </div>
            )}

            <div className="flex items-start gap-2 rounded-lg border border-kiviBorder bg-kiviElevated/60 px-3 py-2.5 text-[11px] text-kiviSecondary">
              <Lightbulb className="mt-0.5 h-3.5 w-3.5 shrink-0 text-kiviWarn" aria-hidden="true" />
              <p className="leading-relaxed">
                <span className="font-semibold text-kiviInk">{ui.tipHeading} </span>
                {activeChapter.tip}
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
          </div>
        )}
      </div>
    </div>
  );
};

const HowToUseFooter: React.FC<{
  ui: HowToUseUiCopy;
  totalChapters: number;
  activeChapter: TutorialChapter | null;
  prevId: TutorialSceneId | null;
  nextId: TutorialSceneId | null;
  onSelectChapter: (id: TutorialSceneId) => void;
  onClose: () => void;
}> = ({ ui, totalChapters, activeChapter, prevId, nextId, onSelectChapter, onClose }) => {
  const { width } = useFloatingWindowContext();
  return (
    <div className="flex shrink-0 items-center justify-between gap-2 border-t border-kiviBorder bg-kiviSurface px-4 py-2 text-[11px] text-kiviMuted">
      <div className="flex items-center gap-3 tabular-nums">
        <span>{ui.chapterCounter(activeChapter ? activeChapter.index : 0, totalChapters)}</span>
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
      </div>
    </div>
  );
};

export const HowToUseModal: React.FC<HowToUseModalProps> = ({ isOpen, onClose, standalone = false }) => {
  const [lang, setLang] = useState<HowToUseLanguage>(() => resolveInitialHowToUseLanguage());
  const [searchQuery, setSearchQuery] = useState('');
  const [selectedId, setSelectedId] = useState<TutorialSceneId>('workspace');
  const [activePin, setActivePin] = useState<number | null>(1);
  const contentRef = useRef<HTMLDivElement>(null);
  const pendingScrollTopRef = useRef<number | null>(null);
  const lastChapterIdRef = useRef<TutorialSceneId | null>('workspace');

  useEffect(() => {
    if (isOpen) {
      setSearchQuery('');
      setSelectedId('workspace');
      setActivePin(1);
    }
  }, [isOpen]);

  const chapters = useMemo(() => getTutorialChapters(lang), [lang]);
  const ui = HOW_TO_USE_UI_COPY[lang];
  const filteredChapters = useMemo(() => filterTutorialChapters(chapters, searchQuery), [chapters, searchQuery]);
  const activeChapter = useMemo(
    () => (filteredChapters.length === 0 ? null : filteredChapters.find((c) => c.id === selectedId) ?? filteredChapters[0]),
    [filteredChapters, selectedId]
  );

  useEffect(() => {
    const nextChapterId = activeChapter?.id ?? null;
    if (lastChapterIdRef.current !== nextChapterId) {
      lastChapterIdRef.current = nextChapterId;
      contentRef.current?.scrollTo({ top: 0 });
    }
  }, [activeChapter?.id]);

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
    setLang(nextLang);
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
          totalChapters={chapters.length}
          activeChapter={activeChapter}
          prevId={prevId}
          nextId={nextId}
          onSelectChapter={(id) => {
            setSelectedId(id);
            setActivePin(1);
          }}
          onClose={onClose}
        />
      }
    >
      <HowToUseBody
        lang={lang}
        ui={ui}
        totalChapters={chapters.length}
        searchQuery={searchQuery}
        onSearchChange={setSearchQuery}
        filteredChapters={filteredChapters}
        activeChapter={activeChapter}
        onSelectChapter={(id) => {
          setSelectedId(id);
          setActivePin(1);
        }}
        activePin={activePin}
        onTogglePin={(pin) => setActivePin((cur) => (cur === pin ? null : pin))}
        contentRef={contentRef}
      />
    </FloatingWindow>
  );
};
