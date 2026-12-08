import type {
  HowToUseLanguage,
  HowToUseUiCopy,
  TutorialSceneStrings,
} from './howToUseTypes.ts';

export const HOW_TO_USE_LANG_STORAGE_KEY = 'kivituner-howto-lang';

export const HOW_TO_USE_UI_COPY: Record<HowToUseLanguage, HowToUseUiCopy> = {
  en: {
    windowTitle: 'How to Use kiviTuner',
    windowBadge: 'Interactive Guide',
    closeLabel: 'Close How to Use window',
    switcherGroupLabel: 'Guide language switcher',
    langNameEn: 'English',
    langNameId: 'Indonesia',
    switchToEnAria: 'Switch How to Use guide language to English',
    switchToIdAria: 'Switch How to Use guide language to Indonesian',
    modeGroupLabel: 'Guide section switcher',
    modeGuideLabel: 'Guide (8)',
    modeGlossaryLabel: 'Glossary',
    searchLabel: 'Search kiviTuner guide topics and terms',
    searchPlaceholder: 'Search workflows or terms (Conflict, A2L, CRC, Heuristic, Memory Map, Workbench)...',
    glossarySearchPlaceholder: 'Search terms (Conflict, A2L, CRC, Heuristic, SREC, Seed-Key)...',
    clearSearchLabel: 'Clear guide search',
    chapterListAriaLabel: 'Guide chapter list',
    glossaryCategoryAriaLabel: 'Glossary category filters',
    matchingTopicsCount: (matched, total) => `${matched} of ${total} topics`,
    glossaryCountLabel: (matched, total) => `${matched} of ${total} terms`,
    glossaryAllCategory: 'All Terms',
    glossaryCategories: {
      formats: 'Formats & Defs',
      reverse: 'Reverse & Scan',
      editing: 'Tables & Checksum',
      ecu: 'Telemetry & Flash',
    },
    glossaryWherePrefix: 'Found in:',
    glossaryOpenChapterButton: (index, shortTitle) => `Open Ch ${index}: ${shortTitle}`,
    glossaryEmptyTitle: (query) => `No glossary terms matching "${query}"`,
    glossaryEmptyHint: 'Try terms such as Conflict, A2L, CRC, SREC, Heuristic, Memory Map, or Seed-Key.',
    topicNotFoundTitle: (query) => `No guide chapters matching "${query}"`,
    topicNotFoundHint: 'Try keywords such as ROM, Blind V3, Provenance, Checksum, Multi-ROM, Seed-Key, or UDS.',
    resetSearchButton: 'Reset Search',
    stepOfTotal: (index, total) => `Chapter ${index} of ${total}`,
    workflowStepsHeading: 'Workflow Steps',
    shortcutsHeading: 'Shortcuts:',
    tipHeading: 'Practical Note:',
    chapterTermsHeading: 'Key Terms in This Chapter',
    openInGlossaryLabel: 'Open in Glossary',
    matchingTermsHeading: (count) => `Matching Glossary Terms (${count})`,
    viewAllInGlossaryButton: 'View all in Glossary',
    backToGuideButton: 'Back to Guide',
    loadingGuideLabel: 'Loading guide chapter...',
    loadingGlossaryLabel: 'Loading technical glossary...',
    safetyBannerHeading: 'Safety & Verification Boundaries:',
    safetyBannerItems: [
      'ECU Identity distinguishes Confirmed, Unknown, and Conflict honestly',
      '12 Seed-Key engines remain bench/simulated only (blocked on live ECU)',
      'AFR Auto-Tune Apply is blocked across all compatibility grades',
    ],
    chapterCounter: (index, total) => `Chapter ${index} / ${total}`,
    escLabel: 'Esc',
    closeKeyLabel: 'Close',
    prevButton: 'Previous',
    nextButton: 'Next',
    doneButton: 'Done',
  },
  id: {
    windowTitle: 'Cara Menggunakan kiviTuner',
    windowBadge: 'Panduan Interaktif',
    closeLabel: 'Tutup jendela Panduan',
    switcherGroupLabel: 'Pengalih bahasa panduan',
    langNameEn: 'English',
    langNameId: 'Indonesia',
    switchToEnAria: 'Ubah bahasa panduan ke Bahasa Inggris',
    switchToIdAria: 'Ubah bahasa panduan ke Bahasa Indonesia',
    modeGroupLabel: 'Pengalih bagian panduan',
    modeGuideLabel: 'Panduan (8)',
    modeGlossaryLabel: 'Kamus Istilah',
    searchLabel: 'Cari topik panduan dan istilah kiviTuner',
    searchPlaceholder: 'Cari panduan atau istilah (Conflict, A2L, CRC, Heuristic, Memory Map, Workbench)...',
    glossarySearchPlaceholder: 'Cari istilah (Conflict, A2L, CRC, Heuristic, SREC, Seed-Key)...',
    clearSearchLabel: 'Hapus pencarian panduan',
    chapterListAriaLabel: 'Daftar bab panduan',
    glossaryCategoryAriaLabel: 'Filter kategori kamus istilah',
    matchingTopicsCount: (matched, total) => `${matched} dari ${total} topik`,
    glossaryCountLabel: (matched, total) => `${matched} dari ${total} istilah`,
    glossaryAllCategory: 'Semua Istilah',
    glossaryCategories: {
      formats: 'Format & Definisi',
      reverse: 'Reverse & Scan',
      editing: 'Tabel & Checksum',
      ecu: 'Telemetry & Flash',
    },
    glossaryWherePrefix: 'Muncul di:',
    glossaryOpenChapterButton: (index, shortTitle) => `Buka Bab ${index}: ${shortTitle}`,
    glossaryEmptyTitle: (query) => `Istilah "${query}" tidak ditemukan`,
    glossaryEmptyHint: 'Coba kata kunci seperti Conflict, A2L, CRC, SREC, Heuristic, Memory Map, atau Seed-Key.',
    topicNotFoundTitle: (query) => `Topik "${query}" tidak ditemukan`,
    topicNotFoundHint: 'Coba kata kunci seperti ROM, Blind V3, Provenance, Checksum, Multi-ROM, Seed-Key, atau UDS.',
    resetSearchButton: 'Reset Pencarian',
    stepOfTotal: (index, total) => `Langkah ${index} dari ${total}`,
    workflowStepsHeading: 'Urutan Penggunaan',
    shortcutsHeading: 'Pintasan:',
    tipHeading: 'Catatan Praktis:',
    chapterTermsHeading: 'Istilah Kunci di Bab Ini',
    openInGlossaryLabel: 'Buka di Kamus',
    matchingTermsHeading: (count) => `Definisi Istilah Terkait (${count})`,
    viewAllInGlossaryButton: 'Lihat Semua di Kamus',
    backToGuideButton: 'Kembali ke Panduan',
    loadingGuideLabel: 'Memuat isi panduan...',
    loadingGlossaryLabel: 'Memuat kamus istilah...',
    safetyBannerHeading: 'Batas Keamanan & Verifikasi:',
    safetyBannerItems: [
      'Identitas ECU membedakan Confirmed, Unknown, dan Conflict secara jujur',
      '12 algoritma Seed-Key masih mode bench/simulasi (diblokir untuk ECU live)',
      'Tombol Apply AFR Auto-Tune dikunci di seluruh compatibility grade',
    ],
    chapterCounter: (index, total) => `Bab ${index} / ${total}`,
    escLabel: 'Esc',
    closeKeyLabel: 'Tutup',
    prevButton: 'Sebelumnya',
    nextButton: 'Berikutnya',
    doneButton: 'Selesai',
  },
};

export const TUTORIAL_SCENE_STRINGS: Record<HowToUseLanguage, TutorialSceneStrings> = {
  en: {
    explorerSearchPlaceholder: 'Filter map name or offset...',
    explorerAddTitle: '+ ADD DEFINITION',
    explorerReviewTitle: 'REVIEW SCAN CANDIDATES',
    explorerReviewLine1: 'Click amber items in Explorer',
    explorerReviewLine2: 'to jump to the ROM offset,',
    explorerReviewLine3: 'then choose Promote Map.',
    tablesCurveHint: '1D Curve: Stock (dashed)',
    scalarEditSync: 'Decimal / Hex / Binary stay synced',
    scalarUndoHint: 'Undo (Ctrl+Z) / Redo (Ctrl+Y) ready',
    hexClickCluster1: 'Click a delta cluster row',
    hexClickCluster2: 'to jump directly in Hex.',
    diffExtractHint: 'Extract changed blocks into a new map',
    diffSaveSafeHint: 'Ctrl+Shift+S keeps your stock file untouched',
    telemetryLayoutHint: '0.0 px locked cockpit layout during sweep',
    telemetryDtcHint: 'Read, clear DTCs, & confirmed ECU reset',
    telemetryFloatHint: 'Drag, Pin to top, 8-edge Resize window',
  },
  id: {
    explorerSearchPlaceholder: 'Cari nama map atau offset...',
    explorerAddTitle: '+ TAMBAH DEFINISI',
    explorerReviewTitle: 'TINJAU KANDIDAT SCAN',
    explorerReviewLine1: 'Klik item amber di Explorer',
    explorerReviewLine2: 'untuk lompat ke offset ROM,',
    explorerReviewLine3: 'lalu pilih Promote Map.',
    tablesCurveHint: '1D Curve: Stock (putus)',
    scalarEditSync: 'Edit Decimal / Hex / Binary sinkron',
    scalarUndoHint: 'Undo (Ctrl+Z) / Redo (Ctrl+Y) tersedia',
    hexClickCluster1: 'Klik baris klaster untuk',
    hexClickCluster2: 'melompat ke offset Hex.',
    diffExtractHint: 'Ekstrak blok diff langsung ke peta baru',
    diffSaveSafeHint: 'Ctrl+Shift+S menjaga file stok tetap aman',
    telemetryLayoutHint: 'Layout terkunci stabil 0.0px saat sweep',
    telemetryDtcHint: 'Baca, hapus DTC, & reset ECU terkonfirmasi',
    telemetryFloatHint: 'Geser bebas, Pin ke atas, Resize 8 sisi',
  },
};

export function resolveInitialHowToUseLanguage(): HowToUseLanguage {
  try {
    const saved =
      typeof localStorage !== 'undefined'
        ? localStorage.getItem(HOW_TO_USE_LANG_STORAGE_KEY)
        : null;
    if (saved === 'en' || saved === 'id') {
      return saved;
    }
    if (typeof navigator !== 'undefined' && typeof navigator.language === 'string') {
      return navigator.language.toLowerCase().startsWith('id') ? 'id' : 'en';
    }
  } catch {
    // Storage/navigator may be unavailable in restricted sandboxes.
  }
  return 'en';
}

export function persistHowToUseLanguage(lang: HowToUseLanguage): void {
  try {
    if (typeof localStorage !== 'undefined') {
      localStorage.setItem(HOW_TO_USE_LANG_STORAGE_KEY, lang);
    }
  } catch {
    // Non-fatal in private browsing or test DOM without persistence.
  }
}
