import type {
  GlossaryEntry,
  HowToUseLanguage,
  TutorialChapter,
} from './howToUseTypes.ts';

const chaptersCache: Partial<Record<HowToUseLanguage, readonly TutorialChapter[]>> = {};
const glossaryCache: Partial<Record<HowToUseLanguage, readonly GlossaryEntry[]>> = {};

export function registerTutorialChapters(
  lang: HowToUseLanguage,
  chapters: readonly TutorialChapter[]
): void {
  chaptersCache[lang] = chapters;
}

export function getCachedTutorialChapters(
  lang: HowToUseLanguage
): readonly TutorialChapter[] | null {
  return chaptersCache[lang] ?? null;
}

export function registerGlossaryEntries(
  lang: HowToUseLanguage,
  entries: readonly GlossaryEntry[]
): void {
  glossaryCache[lang] = entries;
}

export function getCachedGlossaryEntries(
  lang: HowToUseLanguage
): readonly GlossaryEntry[] | null {
  return glossaryCache[lang] ?? null;
}
