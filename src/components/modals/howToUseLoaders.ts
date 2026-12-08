import {
  getCachedGlossaryEntries,
  getCachedTutorialChapters,
} from './howToUseRegistry.ts';
import type {
  GlossaryEntry,
  HowToUseLanguage,
  TutorialChapter,
} from './howToUseTypes.ts';

const pendingChapters: Partial<
  Record<HowToUseLanguage, Promise<readonly TutorialChapter[]>>
> = {};
const pendingGlossary: Partial<
  Record<HowToUseLanguage, Promise<readonly GlossaryEntry[]>>
> = {};

/**
 * Loads only the requested language chapter chunk on demand and caches it.
 */
export async function loadTutorialChapters(
  lang: HowToUseLanguage
): Promise<readonly TutorialChapter[]> {
  const cached = getCachedTutorialChapters(lang);
  if (cached) return cached;

  const existing = pendingChapters[lang];
  if (existing) return existing;

  const task = (
    lang === 'id'
      ? import('./howToUseChaptersId.ts').then((m) => m.TUTORIAL_CHAPTERS_ID)
      : import('./howToUseChaptersEn.ts').then((m) => m.TUTORIAL_CHAPTERS_EN)
  ).finally(() => {
    delete pendingChapters[lang];
  });

  pendingChapters[lang] = task;
  return task;
}

/**
 * Loads only the requested language technical glossary chunk on demand and caches it.
 */
export async function loadGlossaryEntries(
  lang: HowToUseLanguage
): Promise<readonly GlossaryEntry[]> {
  const cached = getCachedGlossaryEntries(lang);
  if (cached) return cached;

  const existing = pendingGlossary[lang];
  if (existing) return existing;

  const task = (
    lang === 'id'
      ? import('./howToUseGlossaryId.ts').then((m) => m.GLOSSARY_ENTRIES_ID)
      : import('./howToUseGlossaryEn.ts').then((m) => m.GLOSSARY_ENTRIES_EN)
  ).finally(() => {
    delete pendingGlossary[lang];
  });

  pendingGlossary[lang] = task;
  return task;
}
