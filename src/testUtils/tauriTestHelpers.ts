export interface TauriIpcCall {
  cmd: string;
  args: Record<string, unknown>;
}

export interface MockTauriIpcHandle {
  calls: TauriIpcCall[];
  restore: () => void;
}

export interface Deferred<T> {
  promise: Promise<T>;
  resolve: (value: T | PromiseLike<T>) => void;
  reject: (reason?: unknown) => void;
}

/** Creates an externally controllable Promise for async race/cancellation tests. */
export function createDeferred<T = void>(): Deferred<T> {
  let resolve!: (value: T | PromiseLike<T>) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

/**
 * Drains queued Promise microtasks deterministically across several ticks
 * without relying on wall-clock `setTimeout` delays.
 */
export async function flushMicrotasks(turns = 8): Promise<void> {
  for (let i = 0; i < turns; i += 1) {
    await Promise.resolve();
  }
}

/**
 * Installs a typed mock `window.__TAURI_INTERNALS__` bridge for Desktop-mode
 * tests without importing DOM/esbuild harnesses.
 */
export function installMockTauriIpc(
  handler: (cmd: string, args: Record<string, unknown>) => unknown
): MockTauriIpcHandle {
  const calls: TauriIpcCall[] = [];
  const winRecord = globalThis.window as unknown as Record<string, unknown> | undefined;
  const gRecord = globalThis as unknown as Record<string, unknown>;
  const hadIsTauri = Object.prototype.hasOwnProperty.call(gRecord, 'isTauri');
  const prevIsTauri = gRecord.isTauri;
  const prevInternals = winRecord ? winRecord.__TAURI_INTERNALS__ : undefined;

  gRecord.isTauri = true;
  if (winRecord) {
    winRecord.__TAURI_INTERNALS__ = {
      transformCallback: () => 1,
      invoke: async (cmd: string, args: Record<string, unknown> = {}) => {
        calls.push({ cmd, args });
        return await handler(cmd, args);
      },
    };
  }

  return {
    calls,
    restore() {
      if (!hadIsTauri) {
        Reflect.deleteProperty(gRecord, 'isTauri');
      } else {
        gRecord.isTauri = prevIsTauri;
      }
      if (winRecord) {
        if (prevInternals === undefined) {
          Reflect.deleteProperty(winRecord, '__TAURI_INTERNALS__');
        } else {
          winRecord.__TAURI_INTERNALS__ = prevInternals;
        }
      }
    },
  };
}

/**
 * Installs a mock Desktop `__TAURI_INTERNALS__` bridge for the duration of
 * `fn`, ensuring restoration and microtask draining afterward.
 */
export async function withMockTauriDesktop<T>(
  handler: (
    cmd: string,
    args: Record<string, unknown>,
    calls: TauriIpcCall[]
  ) => Promise<unknown> | unknown,
  fn: (calls: TauriIpcCall[]) => Promise<T>
): Promise<T> {
  const gRecord = globalThis as unknown as Record<string, unknown>;
  const hadWindow = Object.prototype.hasOwnProperty.call(gRecord, 'window');
  if (!gRecord.window || typeof gRecord.window !== 'object') {
    gRecord.window = {};
  }
  let activeCalls: TauriIpcCall[] = [];
  const handle = installMockTauriIpc((cmd, args) => handler(cmd, args, activeCalls));
  activeCalls = handle.calls;
  try {
    return await fn(handle.calls);
  } finally {
    await flushMicrotasks();
    handle.restore();
    if (!hadWindow && Object.prototype.hasOwnProperty.call(gRecord, 'window')) {
      Reflect.deleteProperty(gRecord, 'window');
    }
  }
}
