export type HowToUseLanguage = 'en' | 'id';

export type TutorialSceneId =
  | 'workspace'
  | 'explorer'
  | 'tables'
  | 'scalar-flag'
  | 'hex-reverse'
  | 'diff-checksum'
  | 'telemetry-ecu'
  | 'diag-moto-uds';

export type GlossaryCategory = 'formats' | 'reverse' | 'editing' | 'ecu';

export interface TutorialCallout {
  pin: number;
  label: string;
  detail: string;
}

export interface TutorialShortcut {
  keys: string[];
  action: string;
}

export interface TutorialChapter {
  id: TutorialSceneId;
  index: number;
  shortTitle: string;
  title: string;
  subtitle: string;
  menuPath: string;
  figureCaption: string;
  figureAriaLabel: string;
  shortcuts: TutorialShortcut[];
  callouts: TutorialCallout[];
  steps: string[];
  tip: string;
  keywords: string[];
  termIds?: readonly string[];
}

export interface GlossaryEntry {
  id: string;
  term: string;
  uiLabel: string;
  category: GlossaryCategory;
  summary: string;
  whereInApp: string;
  relatedChapterId: TutorialSceneId;
  aliases: readonly string[];
}

export interface HowToUseUiCopy {
  windowTitle: string;
  windowBadge: string;
  closeLabel: string;
  switcherGroupLabel: string;
  langNameEn: string;
  langNameId: string;
  switchToEnAria: string;
  switchToIdAria: string;
  modeGroupLabel: string;
  modeGuideLabel: string;
  modeGlossaryLabel: string;
  searchLabel: string;
  searchPlaceholder: string;
  glossarySearchPlaceholder: string;
  clearSearchLabel: string;
  chapterListAriaLabel: string;
  glossaryCategoryAriaLabel: string;
  matchingTopicsCount: (matched: number, total: number) => string;
  glossaryCountLabel: (matched: number, total: number) => string;
  glossaryAllCategory: string;
  glossaryCategories: Record<GlossaryCategory, string>;
  glossaryWherePrefix: string;
  glossaryOpenChapterButton: (index: number, shortTitle: string) => string;
  glossaryEmptyTitle: (query: string) => string;
  glossaryEmptyHint: string;
  topicNotFoundTitle: (query: string) => string;
  topicNotFoundHint: string;
  resetSearchButton: string;
  stepOfTotal: (index: number, total: number) => string;
  workflowStepsHeading: string;
  shortcutsHeading: string;
  tipHeading: string;
  chapterTermsHeading: string;
  openInGlossaryLabel: string;
  matchingTermsHeading: (count: number) => string;
  viewAllInGlossaryButton: string;
  backToGuideButton: string;
  loadingGuideLabel: string;
  loadingGlossaryLabel: string;
  safetyBannerHeading: string;
  safetyBannerItems: readonly string[];
  chapterCounter: (index: number, total: number) => string;
  escLabel: string;
  closeKeyLabel: string;
  prevButton: string;
  nextButton: string;
  doneButton: string;
}

export interface TutorialSceneStrings {
  explorerSearchPlaceholder: string;
  explorerAddTitle: string;
  explorerReviewTitle: string;
  explorerReviewLine1: string;
  explorerReviewLine2: string;
  explorerReviewLine3: string;
  tablesCurveHint: string;
  scalarEditSync: string;
  scalarUndoHint: string;
  hexClickCluster1: string;
  hexClickCluster2: string;
  diffExtractHint: string;
  diffSaveSafeHint: string;
  telemetryLayoutHint: string;
  telemetryDtcHint: string;
  telemetryFloatHint: string;
}
