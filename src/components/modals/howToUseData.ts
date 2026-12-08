import { TUTORIAL_CHAPTERS_EN } from './howToUseChaptersEn.ts';
import { TUTORIAL_CHAPTERS_ID } from './howToUseChaptersId.ts';
import type { HowToUseLanguage, TutorialChapter } from './howToUseTypes.ts';

/**
 * Backwards-compatible barrel re-exporting structured tutorial chapters, search helpers,
 * and types. Note: HowToUseModal loads language chunks dynamically via howToUseLoaders.ts
 * so only the active language is bundled per chunk.
 */
export type {
  GlossaryCategory,
  GlossaryEntry,
  HowToUseLanguage,
  TutorialCallout,
  TutorialChapter,
  TutorialSceneId,
  TutorialShortcut,
} from './howToUseTypes.ts';

export { TUTORIAL_CHAPTERS_ID as TUTORIAL_CHAPTERS } from './howToUseChaptersId.ts';
export {
  filterGlossaryEntries,
  filterTutorialChapters,
  resolveAdjacentChapterId,
} from './howToUseSearch.ts';

/** Returns all 8 workflow guide chapters in the selected language. */
export function getTutorialChapters(lang: HowToUseLanguage): readonly TutorialChapter[] {
  return lang === 'id' ? TUTORIAL_CHAPTERS_ID : TUTORIAL_CHAPTERS_EN;
}
