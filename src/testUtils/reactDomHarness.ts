import { AssertionError } from 'node:assert/strict';
import { readFileSync, statSync } from 'node:fs';
import { registerHooks } from 'node:module';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { inspect } from 'node:util';
import { transformSync } from 'esbuild';
import { Window } from 'happy-dom';
import type { ReactNode } from 'react';
import {
  flushMicrotasks,
  installMockTauriIpc,
  type MockTauriIpcHandle,
  type TauriIpcCall,
} from './tauriTestHelpers.ts';

const HARNESS_DIR = path.dirname(fileURLToPath(import.meta.url));
const SRC_ROOT = path.resolve(HARNESS_DIR, '..');
const CANDIDATE_EXTS = ['', '.tsx', '.ts', '.jsx', '.js', '/index.tsx', '/index.ts', '/index.js'];

let hooksRegistered = false;

function resolveRelativeSourceFile(parentFilePath: string, specifier: string): string | null {
  const base = path.resolve(path.dirname(parentFilePath), specifier);
  for (const ext of CANDIDATE_EXTS) {
    const candidate = `${base}${ext}`;
    try {
      if (statSync(candidate).isFile()) {
        return candidate;
      }
    } catch {
      // Try next extension candidate.
    }
  }
  return null;
}

/**
 * Registers Node ESM module hooks so React `.tsx` components, extensionless Vite
 * imports under `src/`, and `.css` imports execute cleanly inside `node --test`
 * while preserving exact canonical URL identity across store singletons.
 */
export function registerTsxLoaderHooks(): void {
  if (hooksRegistered) return;
  hooksRegistered = true;

  registerHooks({
    resolve(specifier, context, nextResolve) {
      if (
        context.parentURL?.startsWith('file://') &&
        (specifier.startsWith('./') || specifier.startsWith('../'))
      ) {
        const parentPath = fileURLToPath(context.parentURL);
        if (parentPath.startsWith(SRC_ROOT)) {
          const resolved = resolveRelativeSourceFile(parentPath, specifier);
          if (resolved) {
            return {
              shortCircuit: true,
              url: pathToFileURL(resolved).href,
            };
          }
        }
      }
      return nextResolve(specifier, context);
    },
    load(url, context, nextLoad) {
      if (url.startsWith('file://')) {
        const filePath = fileURLToPath(url);
        if (filePath.endsWith('.css')) {
          return {
            format: 'module',
            shortCircuit: true,
            source: 'export default {};',
          };
        }
        if (filePath.endsWith('.tsx')) {
          const raw = readFileSync(filePath, 'utf8');
          const transformed = transformSync(raw, {
            loader: 'tsx',
            jsx: 'automatic',
            format: 'esm',
            target: 'node22',
            sourcefile: filePath,
          });
          return {
            format: 'module',
            shortCircuit: true,
            source: transformed.code,
          };
        }
      }
      return nextLoad(url, context);
    },
  });
}

function summarizeDomElement(el: Element): string {
  const tag = el.tagName ?? el.nodeName ?? 'ELEMENT';
  const idPart = el.id ? `#${el.id}` : '';
  const testId = el.getAttribute?.('data-testid');
  const testIdPart = testId ? `[data-testid="${testId}"]` : '';
  const snippet = String(el.textContent ?? '').replace(/\s+/g, ' ').trim().slice(0, 80);
  return `<${tag}${idPart}${testIdPart}>${snippet ? `("${snippet}")` : ''}`;
}

/**
 * Returns trimmed text content for a selector without leaking live DOM nodes into assertions.
 */
export function queryText(container: ParentNode, selector: string): string | null {
  return container.querySelector(selector)?.textContent?.trim() ?? null;
}

/**
 * Asserts no element matches `selector`, formatting a short primitive string instead of passing
 * a live `happy-dom` `Node` into `node:assert` (whose deep `inspect` traverses cyclic Window/Fiber
 * Symbol properties and exhausts RAM).
 */
export function assertElementAbsent(container: ParentNode, selector: string, message?: string): void {
  const el = container.querySelector(selector);
  if (!el) return;
  const actual = summarizeDomElement(el);
  throw new AssertionError({
    message: message ?? `Expected element matching "${selector}" to be absent, found ${actual}`,
    actual,
    expected: null,
    operator: 'strictEqual',
  });
}

export interface CanvasDrawLog {
  getContextCalls: number;
  fills: number;
  strokes: number;
  fillTexts: string[];
  clear: () => void;
}

export interface DomEnvironmentHandle {
  window: Window;
  canvasLog: CanvasDrawLog;
  teardown: () => Promise<void>;
}

interface GlobalSnapshotEntry {
  key: string;
  hadOwn: boolean;
  descriptor: PropertyDescriptor | undefined;
}

function createTypedCanvas2dStub(log: CanvasDrawLog): Record<string, unknown> {
  return {
    fillStyle: '#000000',
    strokeStyle: '#000000',
    lineWidth: 1,
    font: '10px sans-serif',
    textAlign: 'left',
    textBaseline: 'alphabetic',
    save() {},
    restore() {},
    scale() {},
    beginPath() {},
    closePath() {},
    moveTo() {},
    lineTo() {},
    arc() {},
    clearRect() {},
    setLineDash() {},
    fillRect() {
      log.fills += 1;
    },
    fill() {
      log.fills += 1;
    },
    stroke() {
      log.strokes += 1;
    },
    fillText(text: string) {
      log.fillTexts.push(String(text));
    },
  };
}

class MockResizeObserver implements ResizeObserver {
  private readonly callback: ResizeObserverCallback;
  constructor(callback: ResizeObserverCallback) {
    this.callback = callback;
  }
  observe(target: Element): void {
    const entry = {
      target,
      contentRect: {
        x: 0,
        y: 0,
        width: 960,
        height: 540,
        top: 0,
        right: 960,
        bottom: 540,
        left: 0,
        toJSON() {
          return this;
        },
      },
      borderBoxSize: [],
      contentBoxSize: [],
      devicePixelContentBoxSize: [],
    } as unknown as ResizeObserverEntry;
    this.callback([entry], this);
  }
  unobserve(): void {}
  disconnect(): void {}
}

/**
 * Installs an isolated `happy-dom` Window onto `globalThis` with only the 2D canvas
 * rendering boundary mocked cleanly for React 18 component integration tests.
 */
export function setupDomEnvironment(): DomEnvironmentHandle {
  const win = new Window({
    url: 'http://localhost:1420/',
    settings: {
      enableCSSFileLoading: false,
      enableJavaScriptEvaluation: false,
      disableJavaScriptFileLoading: true,
      enableImageFileLoading: false,
      timer: { preventTimerLoops: true },
    },
  });
  const formatDomNodeForInspect = function (this: {
    nodeName?: string;
    id?: string;
    textContent?: string | null;
  }): string {
    const tag = this.nodeName ?? 'Node';
    const idPart = this.id ? `#${this.id}` : '';
    const snippet = String(this.textContent ?? '').replace(/\s+/g, ' ').trim().slice(0, 80);
    return `<${tag}${idPart}>${snippet ? `("${snippet}")` : ''}`;
  };
  Object.defineProperty(win.Node.prototype, inspect.custom, {
    configurable: true,
    writable: true,
    value: formatDomNodeForInspect,
  });
  Object.defineProperty(win, inspect.custom, {
    configurable: true,
    writable: true,
    value: () => '[HappyDOMWindow]',
  });
  const snapshots: GlobalSnapshotEntry[] = [];

  const setGlobalProp = (key: string, value: unknown) => {
    const descriptor = Object.getOwnPropertyDescriptor(globalThis, key);
    snapshots.push({
      key,
      hadOwn: Object.prototype.hasOwnProperty.call(globalThis, key),
      descriptor,
    });
    Object.defineProperty(globalThis, key, {
      configurable: true,
      writable: true,
      enumerable: true,
      value,
    });
  };

  let nextRafId = 1;
  const rafTimers = new Map<number, ReturnType<typeof setTimeout>>();
  const rafFn = (cb: FrameRequestCallback): number => {
    const id = nextRafId++;
    const handle = setTimeout(() => {
      rafTimers.delete(id);
      cb(performance.now());
    }, 0);
    rafTimers.set(id, handle);
    return id;
  };
  const cancelRafFn = (id: number): void => {
    const handle = rafTimers.get(id);
    if (handle !== undefined) {
      clearTimeout(handle);
      rafTimers.delete(id);
    }
  };

  const canvasLog: CanvasDrawLog = {
    getContextCalls: 0,
    fills: 0,
    strokes: 0,
    fillTexts: [],
    clear() {
      this.getContextCalls = 0;
      this.fills = 0;
      this.strokes = 0;
      this.fillTexts.length = 0;
    },
  };

  const getContextBoundary = function (this: unknown, contextId: string) {
    if (contextId === '2d') {
      canvasLog.getContextCalls += 1;
      return createTypedCanvas2dStub(canvasLog);
    }
    return null;
  };

  Object.defineProperty(win.HTMLCanvasElement.prototype, 'getContext', {
    configurable: true,
    writable: true,
    value: getContextBoundary,
  });

  if (!win.HTMLElement.prototype.scrollIntoView) {
    win.HTMLElement.prototype.scrollIntoView = () => {};
  }
  if (!win.HTMLElement.prototype.scrollTo) {
    win.HTMLElement.prototype.scrollTo = () => {};
  }

  const reducedMotionMatchMedia = (query: string) => ({
    matches: /prefers-reduced-motion/i.test(query),
    media: query,
    onchange: null,
    addListener() {},
    removeListener() {},
    addEventListener() {},
    removeEventListener() {},
    dispatchEvent() {
      return false;
    },
  });

  const globalsToBind: Array<[string, unknown]> = [
    ['window', win],
    ['self', win],
    ['document', win.document],
    ['navigator', win.navigator],
    ['location', win.location],
    ['HTMLElement', win.HTMLElement],
    ['HTMLInputElement', win.HTMLInputElement],
    ['HTMLSelectElement', win.HTMLSelectElement],
    ['HTMLCanvasElement', win.HTMLCanvasElement],
    ['SVGElement', win.SVGElement],
    ['Element', win.Element],
    ['Node', win.Node],
    ['Event', win.Event],
    ['MouseEvent', win.MouseEvent],
    ['KeyboardEvent', win.KeyboardEvent],
    ['PointerEvent', win.PointerEvent],
    ['FocusEvent', win.FocusEvent],
    ['InputEvent', win.InputEvent],
    ['CustomEvent', win.CustomEvent],
    ['DOMRect', win.DOMRect],
    ['getComputedStyle', win.getComputedStyle.bind(win)],
    ['localStorage', win.localStorage],
    ['sessionStorage', win.sessionStorage],
    ['matchMedia', reducedMotionMatchMedia],
    ['ResizeObserver', MockResizeObserver],
    ['requestAnimationFrame', rafFn],
    ['cancelAnimationFrame', cancelRafFn],
    ['IS_REACT_ACT_ENVIRONMENT', true],
  ];

  for (const [k, v] of globalsToBind) {
    setGlobalProp(k, v);
  }
  Object.defineProperty(win, 'matchMedia', {
    configurable: true,
    writable: true,
    value: reducedMotionMatchMedia,
  });
  Object.defineProperty(win, 'ResizeObserver', {
    configurable: true,
    writable: true,
    value: MockResizeObserver,
  });
  Object.defineProperty(win, 'requestAnimationFrame', {
    configurable: true,
    writable: true,
    value: rafFn,
  });
  Object.defineProperty(win, 'cancelAnimationFrame', {
    configurable: true,
    writable: true,
    value: cancelRafFn,
  });

  return {
    window: win,
    canvasLog,
    async teardown() {
      for (const timer of rafTimers.values()) {
        clearTimeout(timer);
      }
      rafTimers.clear();
      await win.happyDOM.close();
      for (let i = snapshots.length - 1; i >= 0; i--) {
        const snap = snapshots[i];
        if (!snap.hadOwn) {
          Reflect.deleteProperty(globalThis, snap.key);
        } else if (snap.descriptor) {
          Object.defineProperty(globalThis, snap.key, snap.descriptor);
        }
      }
    },
  };
}

export interface MountedComponentHandle {
  container: HTMLElement;
  rerender: (next: ReactNode) => Promise<void>;
  unmount: () => Promise<void>;
}

interface ReactDomTestModules {
  act: (cb: () => void | Promise<void>) => Promise<void>;
  createRoot: (container: Element) => {
    render: (node: ReactNode) => void;
    unmount: () => void;
  };
}

async function loadReactDomModules(): Promise<ReactDomTestModules> {
  const reactMod = (await import('react')) as unknown as {
    act?: (cb: () => void | Promise<void>) => Promise<void>;
  };
  const reactDomClientMod = (await import('react-dom/client')) as unknown as {
    createRoot: (container: Element) => {
      render: (node: ReactNode) => void;
      unmount: () => void;
    };
  };
  if (!reactMod.act) {
    throw new Error('React.act is unavailable in this React version');
  }
  return {
    act: reactMod.act,
    createRoot: reactDomClientMod.createRoot,
  };
}

/**
 * Mounts a real React element into a `happy-dom` container using `react-dom/client`
 * wrapped in `React.act`, tracking active mounts for guaranteed cleanup.
 */
export async function mountComponent(element: ReactNode): Promise<MountedComponentHandle> {
  const { act, createRoot } = await loadReactDomModules();
  const container = document.createElement('div');
  document.body.appendChild(container);
  const root = createRoot(container);

  await act(async () => {
    root.render(element);
  });

  let unmounted = false;
  return {
    container,
    async rerender(next: ReactNode) {
      await act(async () => {
        root.render(next);
      });
    },
    async unmount() {
      if (unmounted) return;
      unmounted = true;
      await act(async () => {
        root.unmount();
      });
      container.innerHTML = '';
      container.remove();
    },
  };
}

export async function flushAct(fn?: () => void | Promise<void>): Promise<void> {
  const { act } = await loadReactDomModules();
  await act(async () => {
    if (fn) await fn();
  });
}

export { flushMicrotasks, installMockTauriIpc, type MockTauriIpcHandle, type TauriIpcCall };
