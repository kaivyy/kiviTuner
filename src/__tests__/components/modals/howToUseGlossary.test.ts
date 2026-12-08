import assert from 'node:assert/strict';
import { afterEach, before, beforeEach, test } from 'node:test';
import {
  TUTORIAL_CHAPTERS,
} from '../../../components/modals/howToUseData.ts';
import {
  HOW_TO_USE_LANG_STORAGE_KEY,
  HOW_TO_USE_UI_COPY,
  TUTORIAL_CHAPTERS_EN,
} from '../../../components/modals/howToUseI18n.ts';
import { GLOSSARY_ENTRIES_ID } from '../../../components/modals/howToUseGlossaryId.ts';
import { GLOSSARY_ENTRIES_EN } from '../../../components/modals/howToUseGlossaryEn.ts';
import { filterGlossaryEntries } from '../../../components/modals/howToUseSearch.ts';
import {
  flushAct,
  mountComponent,
  registerTsxLoaderHooks,
  setupDomEnvironment,
  type DomEnvironmentHandle,
  type MountedComponentHandle,
} from '../../../testUtils/reactDomHarness.ts';
import type { HowToUseModalProps } from '../../../components/modals/HowToUseModal.tsx';

const EMOJI_RE = /[\u{1F300}-\u{1FAFF}\u{2600}-\u{27BF}]/u;
const PROPRIETARY_BRAND_RE =
  /\b(winols|tunerpro|tunerstudio|pcmflash|romraider|ecuflash|haltech|motec|mmcflash|alientech|hptuners|efilive|dimsport|swiftec|bflash|cmdflash|bootmod3)\b/i;
const EXTERNAL_VERSION_RE = /\b(v5|v6)\b/i;

let ReactMod: typeof import('react');
let HowToUseModal: React.FC<HowToUseModalProps>;
let env: DomEnvironmentHandle;
const mounts: MountedComponentHandle[] = [];

function setReactInputValue(input: HTMLInputElement, value: string): void {
  const proto = Object.getPrototypeOf(input);
  const setter = Object.getOwnPropertyDescriptor(proto, 'value')?.set;
  if (setter) {
    setter.call(input, value);
  } else {
    input.value = value;
  }
  input.dispatchEvent(new window.Event('input', { bubbles: true }));
  input.dispatchEvent(new window.Event('change', { bubbles: true }));
}

before(async () => {
  await registerTsxLoaderHooks();
  ({ default: ReactMod } = await import('react'));
  ({ HowToUseModal } = await import('../../../components/modals/HowToUseModal.tsx'));
});

beforeEach(() => {
  env = setupDomEnvironment();
  env.window.localStorage.clear();
});

afterEach(async () => {
  while (mounts.length > 0) {
    await mounts.pop()?.unmount();
  }
  await env.teardown();
});

test('howToUseGlossary: EN and ID glossaries have full parity, valid chapter links, and clean copy', () => {
  assert.ok(GLOSSARY_ENTRIES_ID.length >= 35, 'ID glossary should document at least 35 terms');
  assert.equal(GLOSSARY_ENTRIES_EN.length, GLOSSARY_ENTRIES_ID.length);

  const validChapterIds = new Set(TUTORIAL_CHAPTERS.map((c) => c.id));
  const idSet = new Set(GLOSSARY_ENTRIES_ID.map((e) => e.id));

  for (let i = 0; i < GLOSSARY_ENTRIES_ID.length; i++) {
    const idEntry = GLOSSARY_ENTRIES_ID[i];
    const enEntry = GLOSSARY_ENTRIES_EN[i];
    assert.equal(enEntry.id, idEntry.id, `glossary order mismatch at index ${i}`);
    assert.equal(enEntry.category, idEntry.category, `category mismatch for ${idEntry.id}`);
    assert.equal(
      enEntry.relatedChapterId,
      idEntry.relatedChapterId,
      `relatedChapterId mismatch for ${idEntry.id}`
    );
    assert.ok(
      validChapterIds.has(idEntry.relatedChapterId),
      `invalid chapter link on ${idEntry.id}: ${idEntry.relatedChapterId}`
    );

    for (const entry of [idEntry, enEntry]) {
      const texts = [
        entry.term,
        entry.uiLabel,
        entry.summary,
        entry.whereInApp,
        ...entry.aliases,
      ];
      for (const txt of texts) {
        assert.ok(txt.trim().length > 0, `empty text in glossary entry ${entry.id}`);
        assert.ok(!txt.includes('\u2014'), `em dash forbidden: "${txt}"`);
        assert.ok(!EMOJI_RE.test(txt), `emoji forbidden: "${txt}"`);
        assert.ok(!PROPRIETARY_BRAND_RE.test(txt), `brand forbidden: "${txt}"`);
        assert.ok(!EXTERNAL_VERSION_RE.test(txt), `v5/v6 forbidden: "${txt}"`);
      }
    }
  }

  for (let i = 0; i < TUTORIAL_CHAPTERS.length; i++) {
    const idCh = TUTORIAL_CHAPTERS[i];
    const enCh = TUTORIAL_CHAPTERS_EN[i];
    assert.deepEqual(enCh.termIds, idCh.termIds, `termIds mismatch on chapter ${idCh.id}`);
    assert.ok((idCh.termIds?.length ?? 0) >= 4, `chapter ${idCh.id} should link >= 4 glossary terms`);
    for (const termId of idCh.termIds ?? []) {
      assert.ok(idSet.has(termId), `unknown termId "${termId}" referenced in chapter ${idCh.id}`);
    }
  }

  for (const lang of ['en', 'id'] as const) {
    const ui = HOW_TO_USE_UI_COPY[lang];
    const extraUiStrings = [
      ui.modeGuideLabel,
      ui.modeGlossaryLabel,
      ui.glossarySearchPlaceholder,
      ui.glossaryAllCategory,
      ui.glossaryWherePrefix,
      ui.glossaryEmptyHint,
      ui.chapterTermsHeading,
      ui.openInGlossaryLabel,
      ui.viewAllInGlossaryButton,
      ui.backToGuideButton,
      ui.loadingGuideLabel,
      ui.loadingGlossaryLabel,
      ...Object.values(ui.glossaryCategories),
    ];
    for (const s of extraUiStrings) {
      assert.ok(s.trim().length > 0);
      assert.ok(!s.includes('\u2014'), `em dash forbidden in UI copy (${lang}): "${s}"`);
      assert.ok(!EMOJI_RE.test(s), `emoji forbidden in UI copy (${lang}): "${s}"`);
      assert.ok(!PROPRIETARY_BRAND_RE.test(s), `brand forbidden in UI copy (${lang}): "${s}"`);
    }
  }
});

test('filterGlossaryEntries resolves user jargon across EN and ID cleanly', () => {
  const queries = [
    ['conflict', 'conflict'],
    ['a2l', 'xdf-a2l-damos'],
    ['crc', 'checksum-crc'],
    ['arc', 'arc-track'],
    ['srec', 'srec-hex-vbf'],
    ['heuristic', 'heuristic'],
    ['memory map', 'memory-map'],
    ['calibration workbench', 'calibration-workbench'],
    ['provenance', 'provenance-grade'],
    ['stale', 'stale'],
    ['firewall', 'protocol-firewall'],
    ['seed-key', 'seed-key'],
    ['jedec', 'differential-jedec'],
    ['entropy', 'high-entropy'],
    ['endian', 'endianness'],
  ] as const;

  for (const entries of [GLOSSARY_ENTRIES_ID, GLOSSARY_ENTRIES_EN]) {
    for (const [q, expectedId] of queries) {
      const matched = filterGlossaryEntries(entries, q);
      assert.ok(
        matched.some((e) => e.id === expectedId),
        `expected query "${q}" to match glossary entry "${expectedId}"`
      );
    }
  }
});

test('HowToUseModal: Glossary tab, category filters, EN/ID switching, inline search & chapter key-term chips work interactively', async () => {
  env.window.localStorage.setItem(HOW_TO_USE_LANG_STORAGE_KEY, 'en');

  const mounted = await mountComponent(
    ReactMod.createElement(HowToUseModal, {
      isOpen: true,
      standalone: true,
      onClose: () => {},
    })
  );
  mounts.push(mounted);

  // 1. Expand a key-term chip inside Chapter 1
  const romChip = mounted.container.querySelector('[data-testid="chapter-term-chip-rom-bin"]') as HTMLButtonElement;
  assert.ok(romChip, 'Chapter 1 should render key-term chip for rom-bin');
  await flushAct(async () => {
    romChip.click();
  });
  const termPreview = mounted.container.querySelector('[data-testid="chapter-term-preview"]');
  assert.ok(termPreview?.textContent?.includes('ECU memory'), 'chip click must expand plain-language term preview');

  // 2. Typing jargon in guide search surfaces inline glossary matches
  const searchInput = mounted.container.querySelector('[data-testid="guide-search-input"]') as HTMLInputElement;
  assert.ok(searchInput);
  await flushAct(async () => {
    setReactInputValue(searchInput, 'entropy');
  });
  const inlineMatches = mounted.container.querySelector('[data-testid="guide-inline-glossary-matches"]');
  assert.ok(inlineMatches?.textContent?.includes('High Entropy'));

  // 3. Clear search, switch to Glossary mode, filter by Reverse & Scan, switch EN -> ID, then jump to Chapter 2
  await flushAct(async () => {
    setReactInputValue(searchInput, '');
  });
  const glossaryBtn = mounted.container.querySelector('[data-testid="guide-mode-glossary"]') as HTMLButtonElement;
  await flushAct(async () => {
    glossaryBtn.click();
  });
  assert.equal(glossaryBtn.getAttribute('aria-pressed'), 'true');
  assert.ok(mounted.container.querySelector('[data-testid="glossary-card-conflict"]'));

  const reverseCatBtn = mounted.container.querySelector('[data-testid="glossary-category-reverse"]') as HTMLButtonElement;
  await flushAct(async () => {
    reverseCatBtn.click();
  });
  assert.ok(mounted.container.querySelector('[data-testid="glossary-card-heuristic"]'));
  assert.equal(mounted.container.querySelector('[data-testid="glossary-card-conflict"]'), null);

  const idLangBtn = mounted.container.querySelector('[data-testid="howto-lang-id"]') as HTMLButtonElement;
  await flushAct(async () => {
    idLangBtn.click();
  });
  assert.ok(
    mounted.container.querySelector('[data-testid="glossary-card-heuristic"]')?.textContent?.includes('Pemindai Heuristik')
  );

  const jumpBtn = mounted.container.querySelector('[data-testid="glossary-jump-heuristic"]') as HTMLButtonElement;
  assert.ok(jumpBtn);
  await flushAct(async () => {
    jumpBtn.click();
  });
  assert.equal(
    mounted.container.querySelector('[data-testid="guide-chapter-explorer"]')?.getAttribute('aria-current'),
    'step'
  );
  assert.equal(
    mounted.container.querySelector('[data-testid="guide-mode-chapters"]')?.getAttribute('aria-pressed'),
    'true'
  );
});
