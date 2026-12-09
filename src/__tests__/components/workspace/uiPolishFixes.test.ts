import { after, afterEach, before, beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import {
  flushAct,
  mountComponent,
  registerTsxLoaderHooks,
  setupDomEnvironment,
  type DomEnvironmentHandle,
  type MountedComponentHandle,
} from '../../../testUtils/reactDomHarness.ts';
import type { DifferentialFlashPreviewProps } from '../../../components/toolkit/DifferentialFlashPreview.tsx';
import type { KiviMenuBarProps } from '../../../components/layout/KiviMenuBar.tsx';
import type { WorkspaceTabBarProps } from '../../../components/workspace/WorkspaceTabBar.tsx';
import type { FloatingWindowProps } from '../../../components/layout/FloatingWindow.tsx';
import type { SplitResizeHandleProps } from '../../../components/layout/SplitResizeHandle.tsx';
import type { DockDrawerAsideProps } from '../../../components/workspace/DockDrawerAside.tsx';

let ReactMod: typeof import('react');
let DifferentialFlashPreview: React.FC<DifferentialFlashPreviewProps>;
let KiviMenuBar: React.FC<KiviMenuBarProps>;
let WorkspaceTabBar: React.FC<WorkspaceTabBarProps>;
let FloatingWindow: React.FC<FloatingWindowProps>;
let SplitResizeHandle: React.FC<SplitResizeHandleProps>;
let DockDrawerAside: React.FC<DockDrawerAsideProps>;
let useAnimatedPresence: typeof import('../../../hooks/useAnimatedPresence.ts').useAnimatedPresence;
let dom: DomEnvironmentHandle | null = null;
const mounts: MountedComponentHandle[] = [];

async function sleepAct(ms = 20): Promise<void> {
  await flushAct(
    () =>
      new Promise<void>((resolve) => {
        setTimeout(resolve, ms);
      })
  );
}

before(async () => {
  dom = setupDomEnvironment();
  registerTsxLoaderHooks();
  ReactMod = await import('react');
  ({ DifferentialFlashPreview } = await import(
    '../../../components/toolkit/DifferentialFlashPreview.tsx'
  ));
  ({ KiviMenuBar } = await import('../../../components/layout/KiviMenuBar.tsx'));
  ({ WorkspaceTabBar } = await import('../../../components/workspace/WorkspaceTabBar.tsx'));
  ({ FloatingWindow } = await import('../../../components/layout/FloatingWindow.tsx'));
  ({ SplitResizeHandle } = await import('../../../components/layout/SplitResizeHandle.tsx'));
  ({ DockDrawerAside } = await import('../../../components/workspace/DockDrawerAside.tsx'));
  ({ useAnimatedPresence } = await import('../../../hooks/useAnimatedPresence.ts'));
});

beforeEach(() => {
  if (typeof document !== 'undefined') {
    document.body.innerHTML = '';
  }
});

afterEach(async () => {
  while (mounts.length > 0) {
    const h = mounts.pop();
    if (h) await h.unmount();
  }
  if (typeof document !== 'undefined') {
    document.body.innerHTML = '';
  }
});

after(async () => {
  if (dom) {
    await dom.teardown();
    dom = null;
  }
});

test('DifferentialFlashPreview expandable body provides bounded vertical scroll instead of clipping', async () => {
  const m = await mountComponent(
    ReactMod.createElement(DifferentialFlashPreview, {
      baseRom: new Uint8Array(256),
    })
  );
  mounts.push(m);

  assert.equal(m.container.querySelector('[data-testid="differential-flash-preview-body"]'), null);
  const toggleBtn = m.container.querySelector(
    '[data-testid="btn-toggle-diff-preview"]'
  ) as HTMLButtonElement;
  assert.ok(toggleBtn);
  await flushAct(() => {
    toggleBtn.click();
  });

  const body = m.container.querySelector(
    '[data-testid="differential-flash-preview-body"]'
  ) as HTMLElement | null;
  assert.ok(body, 'Expanded Differential Sector panel should render scrollable body');
  assert.match(body.className, /\boverflow-y-auto\b/);
  assert.match(body.className, /\bmax-h-\[/);
});

test('Top menubar, WorkspaceTabBar, and FloatingWindow titlebar render seamlessly without border-b', async () => {
  const menuMount = await mountComponent(ReactMod.createElement(KiviMenuBar, {}));
  mounts.push(menuMount);
  const menuEl = menuMount.container.querySelector('[data-testid="main-window-menubar"]') as HTMLElement;
  assert.ok(menuEl);
  assert.doesNotMatch(menuEl.className, /\bborder-b\b/);

  const tabMount = await mountComponent(
    ReactMod.createElement(WorkspaceTabBar, {
      romDocuments: [
        {
          id: 'doc-1',
          label: 'stock.bin',
          file_path: null,
          loaded: true,
          size: 524288,
          sha256: 'abc',
          md5: 'def',
          base_address: null,
          map_count: 0,
          is_active: true,
          undo: {
            can_undo: false,
            can_redo: false,
            undo_count: 0,
            redo_count: 0,
            last_label: null,
            revision: 0,
          },
        },
      ],
      activeDocId: 'doc-1',
      onSwitchRomDocument: () => {},
      onCloseRomDocument: () => {},
      onOpenRomDocument: () => {},
      tabs: [],
      activeTabId: null,
      splitTabId: null,
      onActivateTab: () => {},
      onCloseTab: () => {},
      onTogglePinTab: () => {},
      onToggleSplitView: () => {},
      onOpenCommandPalette: () => {},
    })
  );
  mounts.push(tabMount);
  const tabRoot = tabMount.container.firstElementChild as HTMLElement;
  assert.ok(tabRoot);
  assert.doesNotMatch(tabRoot.className, /\bborder-b\b/);
  const romStrip = tabRoot.firstElementChild as HTMLElement;
  assert.ok(romStrip);
  assert.doesNotMatch(romStrip.className, /\bborder-b\b/);

  let emptyStripOpenClicks = 0;
  const emptyTabMount = await mountComponent(
    ReactMod.createElement(WorkspaceTabBar, {
      romDocuments: [],
      activeDocId: null,
      onSwitchRomDocument: () => {},
      onCloseRomDocument: () => {},
      onOpenRomDocument: () => {
        emptyStripOpenClicks += 1;
      },
      tabs: [],
      activeTabId: null,
      splitTabId: null,
      onActivateTab: () => {},
      onCloseTab: () => {},
      onTogglePinTab: () => {},
      onToggleSplitView: () => {},
      onOpenCommandPalette: () => {},
    })
  );
  mounts.push(emptyTabMount);
  const emptyRomStrip = emptyTabMount.container.querySelector('[data-testid="workspace-rom-strip"]');
  const emptyHint = emptyTabMount.container.querySelector('[data-testid="multi-rom-empty-hint"]');
  const openBtn = emptyTabMount.container.querySelector('[data-testid="multi-rom-open-btn"]') as HTMLButtonElement | null;
  assert.ok(emptyRomStrip, 'Multi-ROM strip must stay rendered even before any ROM loads');
  assert.ok(emptyHint);
  assert.ok(openBtn, 'Multi-ROM Open ROM trigger button must remain directly clickable');
  await flushAct(async () => {
    openBtn.click();
  });
  assert.equal(emptyStripOpenClicks, 1);

  const winMount = await mountComponent(
    ReactMod.createElement(FloatingWindow, {
      windowId: 'diff',
      title: 'Binary ROM Difference Analyzer',
      isOpen: true,
      onClose: () => {},
      defaultWidth: 800,
      defaultHeight: 600,
      children: ReactMod.createElement('div', null, 'body'),
    })
  );
  mounts.push(winMount);
  const titlebar = winMount.container.querySelector('[data-testid="window-titlebar-diff"]') as HTMLElement;
  assert.ok(titlebar);
  assert.doesNotMatch(titlebar.className, /\bborder-b\b/);
});

test('DockDrawerAside & SplitResizeHandle coordinate smooth entering, open, swap, and closing transitions', async () => {
  const asideMount = await mountComponent(
    ReactMod.createElement(DockDrawerAside, {
      side: 'right',
      animState: 'closing',
      desktopWidth: 280,
      isResizing: false,
      suppressAnimation: false,
      collapsePreview: false,
      mobileWidthClass: 'w-[min(85vw,16rem)]',
      testId: 'drawer-inspector',
      children: ReactMod.createElement('div', null, 'Inspector content'),
    })
  );
  mounts.push(asideMount);

  const asideEl = asideMount.container.querySelector('[data-testid="drawer-inspector"]') as HTMLElement;
  assert.equal(asideEl.getAttribute('data-dock-side'), 'right');
  assert.equal(asideEl.getAttribute('data-dock-phase'), 'closing');
  assert.equal(asideEl.getAttribute('data-dock-instant'), 'false');
  assert.doesNotMatch(asideEl.className, /\btransition-opacity\b/);

  await asideMount.rerender(
    ReactMod.createElement(DockDrawerAside, {
      side: 'right',
      animState: 'swap',
      desktopWidth: 280,
      isResizing: false,
      suppressAnimation: false,
      collapsePreview: false,
      mobileWidthClass: 'w-[min(85vw,16rem)]',
      testId: 'drawer-inspector',
      children: ReactMod.createElement('div', null, 'Inspector content'),
    })
  );
  assert.equal(asideEl.getAttribute('data-dock-phase'), 'open');
  const innerEl = asideEl.firstElementChild as HTMLElement;
  assert.match(innerEl.className, /\bkivi-anim-fade-in\b/);

  const handleMount = await mountComponent(
    ReactMod.createElement(SplitResizeHandle, {
      orientation: 'vertical',
      ariaLabel: 'Resize drawer',
      testId: 'resize-handle-right-dock',
      onDragMove: () => {},
      collapsed: true,
    })
  );
  mounts.push(handleMount);
  const handleEl = handleMount.container.querySelector('[data-testid="resize-handle-right-dock"]') as HTMLElement;
  assert.match(handleEl.className, /\bw-0\b/);
  assert.match(handleEl.className, /\bopacity-0\b/);
  assert.match(handleEl.className, /\bpointer-events-none\b/);
});

test('useAnimatedPresence starts closing synchronously without 1-frame open lag and cancels unmount on reopen', async () => {
  const winObj = dom!.window as unknown as { matchMedia: Window['matchMedia'] };
  const globalObj = globalThis as unknown as { matchMedia: Window['matchMedia'] };
  const origWinMatchMedia = winObj.matchMedia;
  const origGlobalMatchMedia = globalObj.matchMedia;
  const noReducedMotion = ((query: string) => ({
    matches: false,
    media: query,
    onchange: null,
    addListener() {},
    removeListener() {},
    addEventListener() {},
    removeEventListener() {},
    dispatchEvent() {
      return false;
    },
  })) as unknown as Window['matchMedia'];
  winObj.matchMedia = noReducedMotion;
  globalObj.matchMedia = noReducedMotion;

  try {
    const Harness: React.FC<{ isOpen: boolean }> = ({ isOpen }) => {
      const p = useAnimatedPresence(isOpen, 80, true);
      return ReactMod.createElement('div', {
        'data-testid': 'presence-probe',
        'data-mounted': String(p.mounted),
        'data-state': p.state,
      });
    };

    const m = await mountComponent(ReactMod.createElement(Harness, { isOpen: false }));
    mounts.push(m);
    const readProbe = () => {
      const el = m.container.querySelector('[data-testid="presence-probe"]')!;
      return {
        mounted: el.getAttribute('data-mounted'),
        state: el.getAttribute('data-state'),
      };
    };

    assert.deepEqual(readProbe(), { mounted: 'false', state: 'closing' });

    await m.rerender(ReactMod.createElement(Harness, { isOpen: true }));
    await sleepAct(55);
    assert.deepEqual(readProbe(), { mounted: 'true', state: 'open' });

    // Closing transitions state to 'closing' immediately while staying mounted until exitMs.
    await m.rerender(ReactMod.createElement(Harness, { isOpen: false }));
    assert.deepEqual(readProbe(), { mounted: 'true', state: 'closing' });

    // Reopening mid-close cancels unmount and stays mounted in 'open'.
    await sleepAct(25);
    await m.rerender(ReactMod.createElement(Harness, { isOpen: true }));
    await sleepAct(90);
    assert.deepEqual(readProbe(), { mounted: 'true', state: 'open' });

    // Letting close finish unmounts cleanly.
    await m.rerender(ReactMod.createElement(Harness, { isOpen: false }));
    assert.deepEqual(readProbe(), { mounted: 'true', state: 'closing' });
    await sleepAct(120);
    assert.deepEqual(readProbe(), { mounted: 'false', state: 'closing' });
  } finally {
    winObj.matchMedia = origWinMatchMedia;
    globalObj.matchMedia = origGlobalMatchMedia;
  }
});
