import type {
  GlossaryCategory,
  GlossaryEntry,
  TutorialChapter,
  TutorialSceneId,
} from './howToUseTypes.ts';

function tokenizeQuery(query: string): string[] {
  return query
    .trim()
    .toLowerCase()
    .split(/\s+/)
    .filter(Boolean);
}

function buildChapterHaystack(ch: TutorialChapter): string {
  return [
    ch.shortTitle,
    ch.title,
    ch.subtitle,
    ch.menuPath,
    ch.tip,
    ...ch.keywords,
    ...ch.steps,
    ...ch.callouts.map((c) => `${c.label} ${c.detail}`),
  ]
    .join(' ')
    .toLowerCase();
}

function buildGlossaryHaystack(entry: GlossaryEntry): string {
  return [
    entry.term,
    entry.uiLabel,
    entry.summary,
    entry.whereInApp,
    ...entry.aliases,
  ]
    .join(' ')
    .toLowerCase();
}

/**
 * Pre-indexes chapter haystacks once so typing in search does not rebuild strings every keystroke.
 */
export function createChapterSearchMatcher(
  chapters: readonly TutorialChapter[]
): (query: string) => TutorialChapter[] {
  const indexed = chapters.map((chapter) => ({
    chapter,
    haystack: buildChapterHaystack(chapter),
  }));

  return (query: string): TutorialChapter[] => {
    const tokens = tokenizeQuery(query);
    if (tokens.length === 0) return [...chapters];
    return indexed
      .filter((item) => tokens.every((tok) => item.haystack.includes(tok)))
      .map((item) => item.chapter);
  };
}

/**
 * Filters tutorial chapters across title, subtitle, menu path, steps, tip, and keywords
 * (supports multi-term space-separated matching).
 */
export function filterTutorialChapters(
  chapters: readonly TutorialChapter[],
  query: string
): TutorialChapter[] {
  const tokens = tokenizeQuery(query);
  if (tokens.length === 0) return [...chapters];

  return chapters.filter((ch) => {
    const haystack = buildChapterHaystack(ch);
    return tokens.every((tok) => haystack.includes(tok));
  });
}

/**
 * Pre-indexes glossary haystacks once for fast multi-token and category filtering.
 */
export function createGlossarySearchMatcher(
  entries: readonly GlossaryEntry[]
): (query: string, category?: GlossaryCategory | 'all') => GlossaryEntry[] {
  const indexed = entries.map((entry) => ({
    entry,
    haystack: buildGlossaryHaystack(entry),
  }));

  return (query: string, category: GlossaryCategory | 'all' = 'all'): GlossaryEntry[] => {
    const tokens = tokenizeQuery(query);
    return indexed
      .filter(({ entry, haystack }) => {
        if (category !== 'all' && entry.category !== category) {
          return false;
        }
        return tokens.length === 0 || tokens.every((tok) => haystack.includes(tok));
      })
      .map((item) => item.entry);
  };
}

/**
 * Filters glossary entries by optional category and multi-term search query.
 */
export function filterGlossaryEntries(
  entries: readonly GlossaryEntry[],
  query: string,
  category: GlossaryCategory | 'all' = 'all'
): GlossaryEntry[] {
  const tokens = tokenizeQuery(query);
  return entries.filter((entry) => {
    if (category !== 'all' && entry.category !== category) {
      return false;
    }
    if (tokens.length === 0) return true;
    const haystack = buildGlossaryHaystack(entry);
    return tokens.every((tok) => haystack.includes(tok));
  });
}

/** Resolves previous or next chapter ID within the provided ordered list. */
export function resolveAdjacentChapterId(
  chapters: readonly TutorialChapter[],
  currentId: TutorialSceneId,
  delta: -1 | 1
): TutorialSceneId | null {
  const idx = chapters.findIndex((c) => c.id === currentId);
  if (idx < 0) return null;
  const next = chapters[idx + delta];
  return next ? next.id : null;
}
