import assert from 'node:assert/strict';
import { afterEach, before, beforeEach, test } from 'node:test';
import {
  TUTORIAL_CHAPTERS,
  filterTutorialChapters,
  getTutorialChapters,
} from '../../../components/modals/howToUseData.ts';
import {
  HOW_TO_USE_LANG_STORAGE_KEY,
  HOW_TO_USE_UI_COPY,
  TUTORIAL_CHAPTERS_EN,
  TUTORIAL_SCENE_STRINGS,
  resolveInitialHowToUseLanguage,
} from '../../../components/modals/howToUseI18n.ts';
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

test('howToUseI18n: EN and ID chapter dictionaries have full structural parity and clean copy', () => {
  assert.equal(TUTORIAL_CHAPTERS_EN.length, TUTORIAL_CHAPTERS.length);
  assert.equal(TUTORIAL_CHAPTERS_EN.length, 8);

  for (let i = 0; i < TUTORIAL_CHAPTERS_EN.length; i++) {
    const enCh = TUTORIAL_CHAPTERS_EN[i];
    const idCh = TUTORIAL_CHAPTERS[i];
    assert.equal(enCh.id, idCh.id);
    assert.equal(enCh.index, idCh.index);
    assert.equal(enCh.callouts.length, idCh.callouts.length);
    assert.ok(enCh.steps.length >= 4, `${enCh.id} EN needs full workflow steps`);
    assert.ok(idCh.steps.length >= 4, `${idCh.id} ID needs full workflow steps`);

    for (const langCh of [enCh, idCh]) {
      const texts = [
        langCh.shortTitle,
        langCh.title,
        langCh.subtitle,
        langCh.menuPath,
        langCh.figureCaption,
        langCh.figureAriaLabel,
        langCh.tip,
        ...langCh.steps,
        ...langCh.callouts.flatMap((c) => [c.label, c.detail]),
        ...langCh.shortcuts.map((s) => s.action),
        ...langCh.keywords,
      ];
      for (const txt of texts) {
        assert.ok(!txt.includes('\u2014'), `em dash forbidden: "${txt}"`);
        assert.ok(!EMOJI_RE.test(txt), `emoji forbidden: "${txt}"`);
        assert.ok(!PROPRIETARY_BRAND_RE.test(txt), `brand forbidden: "${txt}"`);
        assert.ok(!EXTERNAL_VERSION_RE.test(txt), `v5/v6 forbidden: "${txt}"`);
      }
    }
  }

  for (const lang of ['en', 'id'] as const) {
    const ui = HOW_TO_USE_UI_COPY[lang];
    const scene = TUTORIAL_SCENE_STRINGS[lang];
    const allUiStrings = [
      ui.windowTitle,
      ui.windowBadge,
      ui.closeLabel,
      ui.searchPlaceholder,
      ui.topicNotFoundHint,
      ui.resetSearchButton,
      ui.workflowStepsHeading,
      ui.tipHeading,
      ui.safetyBannerHeading,
      ...ui.safetyBannerItems,
      ui.prevButton,
      ui.nextButton,
      ui.doneButton,
      ...Object.values(scene),
    ];
    for (const s of allUiStrings) {
      assert.ok(s.trim().length > 0);
      assert.ok(!s.includes('\u2014'), `em dash forbidden in UI copy (${lang}): "${s}"`);
      assert.ok(!EMOJI_RE.test(s), `emoji forbidden in UI copy (${lang}): "${s}"`);
      assert.ok(!PROPRIETARY_BRAND_RE.test(s), `brand forbidden in UI copy (${lang}): "${s}"`);
    }
  }

  // English search covers core workflows cleanly
  assert.ok(filterTutorialChapters(getTutorialChapters('en'), 'Seed-Key').some((c) => c.id === 'telemetry-ecu'));
  assert.ok(filterTutorialChapters(getTutorialChapters('en'), 'Blind V3').some((c) => c.id === 'explorer'));
  assert.ok(filterTutorialChapters(getTutorialChapters('en'), 'Ostrich').some((c) => c.id === 'diff-checksum'));
});

test('HowToUseModal: SVG flag language switcher toggles EN <-> ID, persists selection, and preserves active chapter', async () => {
  env.window.localStorage.setItem(HOW_TO_USE_LANG_STORAGE_KEY, 'en');
  assert.equal(resolveInitialHowToUseLanguage(), 'en');

  const mounted = await mountComponent(
    ReactMod.createElement(HowToUseModal, {
      isOpen: true,
      standalone: true,
      onClose: () => {},
    })
  );
  mounts.push(mounted);

  const enBtn = mounted.container.querySelector('[data-testid="howto-lang-en"]') as HTMLButtonElement;
  const idBtn = mounted.container.querySelector('[data-testid="howto-lang-id"]') as HTMLButtonElement;
  assert.ok(enBtn && idBtn, 'both EN and ID switcher buttons must mount');
  assert.equal(enBtn.getAttribute('aria-pressed'), 'true');
  assert.equal(idBtn.getAttribute('aria-pressed'), 'false');
  assert.ok(enBtn.querySelector('svg'), 'EN button must render crisp inline SVG flag');
  assert.ok(idBtn.querySelector('svg'), 'ID button must render crisp inline SVG flag');
  assert.ok(!EMOJI_RE.test(mounted.container.textContent ?? ''), 'no raw Unicode emojis allowed in rendered DOM');

  // Switch to Chapter 5 (hex-reverse) before toggling language
  const ch5Btn = mounted.container.querySelector('[data-testid="guide-chapter-hex-reverse"]') as HTMLButtonElement;
  assert.ok(ch5Btn);
  await flushAct(async () => {
    ch5Btn.click();
  });
  assert.ok(mounted.container.textContent?.includes('Workflow Steps'));

  // Toggle to Indonesian: must stay on Chapter 5 (hex-reverse), persist key, update chrome & banner
  await flushAct(async () => {
    idBtn.click();
  });
  assert.equal(idBtn.getAttribute('aria-pressed'), 'true');
  assert.equal(enBtn.getAttribute('aria-pressed'), 'false');
  assert.equal(env.window.localStorage.getItem(HOW_TO_USE_LANG_STORAGE_KEY), 'id');
  assert.ok(mounted.container.textContent?.includes('Urutan Penggunaan'));
  assert.ok(mounted.container.textContent?.includes('Cara Menggunakan kiviTuner'));
  assert.ok(mounted.container.querySelector('[data-testid="howto-safety-banner"]')?.textContent?.includes('Seed-Key'));
  assert.equal(
    mounted.container.querySelector('[data-testid="guide-chapter-hex-reverse"]')?.getAttribute('aria-current'),
    'step'
  );
});
