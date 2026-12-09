import { after, afterEach, before, beforeEach, test } from 'node:test';
import assert from 'node:assert/strict';
import type { ReactNode } from 'react';
import {
  flushAct,
  mountComponent,
  registerTsxLoaderHooks,
  setupDomEnvironment,
  type DomEnvironmentHandle,
  type MountedComponentHandle,
} from '../../../testUtils/reactDomHarness.ts';
import type { WindowTrafficLightsProps } from '../../../components/layout/WindowTrafficLights.tsx';
import type { KiviMenuBarProps } from '../../../components/layout/KiviMenuBar.tsx';
import type { FloatingWindowProps } from '../../../components/layout/FloatingWindow.tsx';

let ReactMod: typeof import('react');
let WindowTrafficLights: React.FC<WindowTrafficLightsProps>;
let KiviMenuBar: React.FC<KiviMenuBarProps>;
let FloatingWindow: React.FC<FloatingWindowProps>;
let dom: DomEnvironmentHandle | null = null;
const mounts: MountedComponentHandle[] = [];

before(async () => {
  dom = setupDomEnvironment();
  registerTsxLoaderHooks();
  ReactMod = await import('react');
  ({ WindowTrafficLights } = await import('../../../components/layout/WindowTrafficLights.tsx'));
  ({ KiviMenuBar } = await import('../../../components/layout/KiviMenuBar.tsx'));
  ({ FloatingWindow } = await import('../../../components/layout/FloatingWindow.tsx'));
});

beforeEach(() => {
  if (typeof document !== 'undefined') {
    document.body.innerHTML = '';
  }
});

afterEach(async () => {
  while (mounts.length > 0) {
    const handle = mounts.pop();
    if (handle) await handle.unmount();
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

async function withMockNavigator(
  opts: { platform: string; userAgent: string; userAgentDataPlatform?: string },
  fn: () => Promise<void>
): Promise<void> {
  const prevPlatform = Object.getOwnPropertyDescriptor(navigator, 'platform');
  const prevUA = Object.getOwnPropertyDescriptor(navigator, 'userAgent');
  const prevUAData = Object.getOwnPropertyDescriptor(navigator, 'userAgentData');

  Object.defineProperty(navigator, 'platform', {
    configurable: true,
    value: opts.platform,
  });
  Object.defineProperty(navigator, 'userAgent', {
    configurable: true,
    value: opts.userAgent,
  });
  Object.defineProperty(navigator, 'userAgentData', {
    configurable: true,
    value:
      opts.userAgentDataPlatform !== undefined
        ? { platform: opts.userAgentDataPlatform }
        : undefined,
  });

  try {
    await fn();
  } finally {
    if (prevPlatform) Object.defineProperty(navigator, 'platform', prevPlatform);
    else delete (navigator as unknown as Record<string, unknown>).platform;

    if (prevUA) Object.defineProperty(navigator, 'userAgent', prevUA);
    else delete (navigator as unknown as Record<string, unknown>).userAgent;

    if (prevUAData) Object.defineProperty(navigator, 'userAgentData', prevUAData);
    else delete (navigator as unknown as Record<string, unknown>).userAgentData;
  }
}

test('WindowTrafficLights macOS variant renders enlarged traffic lights in Close -> Minimize -> Maximize order and stops dblclick', async () => {
  const events: string[] = [];
  let parentDblClicks = 0;

  const mounted = await mountComponent(
    ReactMod.createElement(
      'div',
      {
        onDoubleClick: () => {
          parentDblClicks += 1;
        },
      },
      ReactMod.createElement(WindowTrafficLights, {
        variant: 'macos',
        onClose: () => events.push('close'),
        onMinimize: () => events.push('minimize'),
        onToggleMaximize: () => events.push('maximize'),
      })
    )
  );
  mounts.push(mounted);

  const group = mounted.container.querySelector('[data-window-controls-variant="macos"]');
  assert.ok(group, 'macOS window controls group should mount');

  const buttons = Array.from(group.querySelectorAll('button[data-window-control]'));
  assert.deepEqual(
    buttons.map((b) => b.getAttribute('data-window-control')),
    ['close', 'minimize', 'maximize']
  );

  // Larger 21x22px hit target wrapping enlarged 13x13px visual traffic light dot
  assert.equal(buttons[0].className.includes('h-[22px]'), true);
  assert.equal(buttons[0].className.includes('w-[21px]'), true);
  const dot = buttons[0].querySelector('span');
  assert.ok(dot);
  assert.equal(dot.className.includes('h-[13px]'), true);
  assert.equal(dot.className.includes('w-[13px]'), true);

  await flushAct(async () => {
    buttons[0].dispatchEvent(new window.MouseEvent('click', { bubbles: true }));
    buttons[1].dispatchEvent(new window.MouseEvent('click', { bubbles: true }));
    buttons[2].dispatchEvent(new window.MouseEvent('click', { bubbles: true }));
    buttons[2].dispatchEvent(new window.MouseEvent('dblclick', { bubbles: true }));
  });

  assert.deepEqual(events, ['close', 'minimize', 'maximize']);
  assert.equal(parentDblClicks, 0, 'dblclick on window controls must not bubble to parent titlebar');
});

test('WindowTrafficLights Windows variant renders background-free icons in Minimize -> Maximize/Restore -> Close order', async () => {
  const calls: string[] = [];

  const mounted = await mountComponent(
    ReactMod.createElement(WindowTrafficLights, {
      variant: 'windows',
      isMaximized: false,
      onClose: () => calls.push('close'),
      onMinimize: () => calls.push('minimize'),
      onToggleMaximize: () => calls.push('maximize'),
    })
  );
  mounts.push(mounted);

  const group = mounted.container.querySelector('[data-window-controls-variant="windows"]');
  assert.ok(group, 'Windows window controls group should mount');

  const buttons = Array.from(group.querySelectorAll('button[data-window-control]'));
  assert.deepEqual(
    buttons.map((b) => b.getAttribute('data-window-control')),
    ['minimize', 'maximize', 'close']
  );

  for (const btn of buttons) {
    assert.equal(btn.className.includes('bg-transparent'), true);
    assert.equal(btn.className.includes('hover:bg-transparent'), true);
    assert.equal(btn.className.includes('active:bg-transparent'), true);
    assert.equal(
      btn.className.split(/\s+/).some((cls) => /^(?:hover:|active:|focus:)?bg-(?!transparent$)/.test(cls)),
      false,
      `Windows button should have zero background fill, got: ${btn.className}`
    );
    assert.equal(btn.className.includes('h-8 w-8'), true);
  }

  // Unmaximized renders single square <rect> without restore overlapping <path>
  const maxBtnUnmax = buttons[1];
  assert.equal(maxBtnUnmax.getAttribute('aria-label'), 'Maximize window');
  assert.equal(maxBtnUnmax.querySelectorAll('svg rect').length, 1);
  assert.equal(maxBtnUnmax.querySelectorAll('svg path').length, 0);

  await flushAct(async () => {
    buttons[0].dispatchEvent(new window.MouseEvent('click', { bubbles: true }));
    buttons[1].dispatchEvent(new window.MouseEvent('click', { bubbles: true }));
    buttons[2].dispatchEvent(new window.MouseEvent('click', { bubbles: true }));
  });
  assert.deepEqual(calls, ['minimize', 'maximize', 'close']);

  await mounted.rerender(
    ReactMod.createElement(WindowTrafficLights, {
      variant: 'windows',
      isMaximized: true,
      onClose: () => {},
      onMinimize: () => {},
      onToggleMaximize: () => {},
    }) as ReactNode
  );

  const maxBtnRestored = mounted.container.querySelector(
    'button[data-window-control="maximize"]'
  ) as HTMLElement;
  assert.equal(maxBtnRestored.getAttribute('aria-label'), 'Restore window');
  assert.equal(maxBtnRestored.querySelectorAll('svg rect').length, 1);
  assert.equal(maxBtnRestored.querySelectorAll('svg path').length, 1);
});

test('KiviMenuBar auto-detects OS placement: right background-free icons on Windows, left traffic lights on macOS & Linux', async () => {
  await withMockNavigator(
    {
      platform: 'Win32',
      userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)',
      userAgentDataPlatform: 'Windows',
    },
    async () => {
      const m = await mountComponent(ReactMod.createElement(KiviMenuBar, {}));
      mounts.push(m);
      const controls = m.container.querySelector('[data-window-controls-variant="windows"]');
      const brand = m.container.querySelector('img[alt="kiviTuner"]');
      assert.ok(controls, 'Windows KiviMenuBar should render windows controls variant');
      assert.ok(brand);
      const pos = brand.compareDocumentPosition(controls);
      assert.equal((pos & Node.DOCUMENT_POSITION_FOLLOWING) !== 0, true);
      await m.unmount();
      mounts.pop();
    }
  );

  for (const host of [
    { name: 'macOS', platform: 'MacIntel', userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X)' },
    { name: 'Linux', platform: 'Linux x86_64', userAgent: 'Mozilla/5.0 (X11; Linux x86_64)' },
  ]) {
    await withMockNavigator(host, async () => {
      const m = await mountComponent(ReactMod.createElement(KiviMenuBar, {}));
      mounts.push(m);
      const controls = m.container.querySelector('[data-window-controls-variant="macos"]');
      const brand = m.container.querySelector('img[alt="kiviTuner"]');
      assert.ok(controls, `${host.name} KiviMenuBar should render macos traffic-light variant`);
      assert.ok(brand);
      const pos = brand.compareDocumentPosition(controls);
      assert.equal((pos & Node.DOCUMENT_POSITION_PRECEDING) !== 0, true);
      await m.unmount();
      mounts.pop();
    });
  }
});

test('FloatingWindow auto-detects OS placement and toggles Maximize/Restore cleanly without dblclick leakage', async () => {
  await withMockNavigator(
    {
      platform: 'Win32',
      userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)',
      userAgentDataPlatform: 'Windows',
    },
    async () => {
      const m = await mountComponent(
        ReactMod.createElement(FloatingWindow, {
          windowId: 'win-controls-test',
          isOpen: true,
          onClose: () => {},
          title: 'Calibration Map',
          children: ReactMod.createElement('div', null, 'Body'),
        })
      );
      mounts.push(m);

      const controls = m.container.querySelector('[data-window-controls-variant="windows"]');
      const heading = m.container.querySelector('h2');
      assert.ok(controls, 'Windows FloatingWindow should render windows variant');
      assert.ok(heading);
      assert.equal(
        (heading.compareDocumentPosition(controls) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0,
        true
      );

      const maxBtn = controls.querySelector('button[data-window-control="maximize"]') as HTMLElement;
      assert.equal(maxBtn.getAttribute('aria-label'), 'Maximize window');

      await flushAct(async () => {
        maxBtn.dispatchEvent(new window.MouseEvent('click', { bubbles: true }));
      });
      assert.equal(maxBtn.getAttribute('aria-label'), 'Restore window');

      // Double-click on the button must NOT bubble into titlebar onDoubleClick and flip state back
      await flushAct(async () => {
        maxBtn.dispatchEvent(new window.MouseEvent('dblclick', { bubbles: true }));
      });
      assert.equal(maxBtn.getAttribute('aria-label'), 'Restore window');

      await m.unmount();
      mounts.pop();
    }
  );

  for (const host of [
    { name: 'macOS', platform: 'MacIntel', userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X)' },
    { name: 'Linux', platform: 'Linux x86_64', userAgent: 'Mozilla/5.0 (X11; Linux x86_64)' },
  ]) {
    await withMockNavigator(host, async () => {
      const m = await mountComponent(
        ReactMod.createElement(FloatingWindow, {
          windowId: `test-${host.name.toLowerCase()}`,
          isOpen: true,
          onClose: () => {},
          title: 'Diagnostics',
          children: ReactMod.createElement('div', null, 'Body'),
        })
      );
      mounts.push(m);

      const controls = m.container.querySelector('[data-window-controls-variant="macos"]');
      const heading = m.container.querySelector('h2');
      assert.ok(controls, `${host.name} FloatingWindow should render macos traffic-light variant`);
      assert.ok(heading);
      assert.equal(
        (heading.compareDocumentPosition(controls) & Node.DOCUMENT_POSITION_PRECEDING) !== 0,
        true
      );

      await m.unmount();
      mounts.pop();
    });
  }
});

test('useDesktopWindowFrame(false) preserves existing data-kivi-desktop attribute on root document', async () => {
  const { useDesktopWindowFrame } = await import('../../../hooks/useDesktopWindowFrame.ts');
  document.documentElement.dataset.kiviDesktop = 'true';

  const SecondaryConsumer = () => {
    const rounded = useDesktopWindowFrame(false);
    return ReactMod.createElement('div', { 'data-rounded': String(rounded) });
  };

  try {
    const m = await mountComponent(ReactMod.createElement(SecondaryConsumer));
    mounts.push(m);
    assert.equal(document.documentElement.dataset.kiviDesktop, 'true');
    assert.equal(
      (m.container.firstElementChild as HTMLElement)?.getAttribute('data-rounded'),
      'false'
    );
    await m.unmount();
    mounts.pop();
    assert.equal(document.documentElement.dataset.kiviDesktop, 'true');
  } finally {
    delete document.documentElement.dataset.kiviDesktop;
  }
});

test('getDesktopWindowCornerClass returns borderless rounded corners across macOS, Windows, and Linux', async () => {
  const { getDesktopWindowCornerClass } = await import('../../../hooks/useDesktopWindowFrame.ts');

  for (const host of [
    {
      name: 'macOS',
      platform: 'MacIntel',
      userAgent: 'Mozilla/5.0 (Macintosh; Intel Mac OS X)',
      expected: 'rounded-2xl',
    },
    {
      name: 'Linux',
      platform: 'Linux x86_64',
      userAgent: 'Mozilla/5.0 (X11; Linux x86_64)',
      expected: 'rounded-2xl',
    },
    {
      name: 'Windows',
      platform: 'Win32',
      userAgent: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64)',
      userAgentDataPlatform: 'Windows',
      expected: 'rounded-lg',
    },
  ]) {
    await withMockNavigator(host, async () => {
      const cls = getDesktopWindowCornerClass(true);
      assert.equal(cls, host.expected, `${host.name} should use borderless corner class`);
      assert.equal(/\bborder\b/.test(cls), false, `${host.name} desktop frame must not include border`);
      assert.equal(getDesktopWindowCornerClass(false), '');
    });
  }
});
