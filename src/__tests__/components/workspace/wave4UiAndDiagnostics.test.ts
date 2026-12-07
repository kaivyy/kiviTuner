import assert from 'node:assert/strict';
import { after, afterEach, before, beforeEach, test } from 'node:test';
import type { ReactNode } from 'react';
import {
  bridgeExportDiagnosticBundle,
  bridgeGetCrashDiagnosticsSummary,
} from '../../../lib/bridge/crashDiagnosticsBridge.ts';
import {
  flushAct,
  mountComponent,
  registerTsxLoaderHooks,
  setupDomEnvironment,
  type DomEnvironmentHandle,
  type MountedComponentHandle,
} from '../../../testUtils/reactDomHarness.ts';
import { installMockTauriIpc, type MockTauriIpcHandle } from '../../../testUtils/tauriTestHelpers.ts';

let ReactMod: typeof import('react');
let AboutModal: React.FC<{
  isOpen: boolean;
  onClose: () => void;
  isDesktop: boolean;
  romLabel: string;
  romSize: number;
  sha256: string | null;
  mapsCount: number;
  checksumAlgorithmName: string | null;
  standalone?: boolean;
}>;

let dom: DomEnvironmentHandle | null = null;
let mockTauri: MockTauriIpcHandle | null = null;
const activeMounts: MountedComponentHandle[] = [];

before(async () => {
  dom = setupDomEnvironment();
  registerTsxLoaderHooks();
  ReactMod = await import('react');
  AboutModal = (await import('../../../components/modals/AboutModal.tsx')).AboutModal;
});

beforeEach(() => {
  if (typeof document !== 'undefined') document.body.innerHTML = '';
});

afterEach(async () => {
  while (activeMounts.length > 0) {
    const h = activeMounts.pop();
    if (h) await h.unmount();
  }
  if (mockTauri) {
    mockTauri.restore();
    mockTauri = null;
  }
  if (typeof document !== 'undefined') document.body.innerHTML = '';
});

after(async () => {
  if (dom) {
    await dom.teardown();
    dom = null;
  }
});

async function mountTracked(el: ReactNode): Promise<MountedComponentHandle> {
  const h = await mountComponent(el);
  activeMounts.push(h);
  return h;
}

test('crashDiagnosticsBridge: returns null cleanly in browser and bubbles real desktop errors', async () => {
  assert.strictEqual(await bridgeGetCrashDiagnosticsSummary(), null);
  assert.strictEqual(await bridgeExportDiagnosticBundle(), null);

  mockTauri = installMockTauriIpc(() => {
    throw new Error('Disk permissions denied');
  });
  await assert.rejects(() => bridgeGetCrashDiagnosticsSummary(), /Disk permissions denied/);
  await assert.rejects(() => bridgeExportDiagnosticBundle(), /Disk permissions denied/);
});

test('AboutModal: renders sanitized crash count and exports PII-free diagnostic bundle', async () => {
  let exportedCalls = 0;
  mockTauri = installMockTauriIpc((cmd) => {
    if (cmd === 'get_crash_diagnostics_summary_cmd') {
      return {
        app_version: '0.1.12',
        os: 'linux',
        arch: 'x86_64',
        report_count: 2,
        max_retained_reports: 20,
        recent_reports: [
          {
            schema_version: 1,
            report_id: 'crash-001',
            timestamp_ms: 1700000000000,
            app_version: '0.1.12',
            os: 'linux',
            arch: 'x86_64',
            message: 'panic at <HOME>/tune.bin',
            location: '<HOME>/lib.rs:1:1',
          },
        ],
      };
    }
    if (cmd === 'export_diagnostic_bundle_cmd') {
      exportedCalls += 1;
      return JSON.stringify({ schema_version: 1, crashes: [] });
    }
    return null;
  });

  // Polyfill URL.createObjectURL / revokeObjectURL if missing in happy-dom
  const origCreate = URL.createObjectURL;
  const origRevoke = URL.revokeObjectURL;
  (URL as unknown as { createObjectURL?: () => string }).createObjectURL = () => 'blob:mock';
  (URL as unknown as { revokeObjectURL?: () => void }).revokeObjectURL = () => {};
  try {
    const mount = await mountTracked(
      ReactMod.createElement(AboutModal, {
        isOpen: true,
        onClose: () => {},
        isDesktop: true,
        romLabel: 'stage1.bin',
        romSize: 524288,
        sha256: 'a'.repeat(64),
        mapsCount: 12,
        checksumAlgorithmName: 'Keihin 8-bit',
        standalone: true,
      })
    );
    await flushAct(async () => {
      await new Promise((r) => setTimeout(r, 15));
    });

    const diagSection = mount.container.querySelector('[data-testid="about-diagnostics-section"]');
    assert.ok(diagSection?.textContent?.includes('Sanitized crash reports stored: 2 / 20'));

    const exportBtn = mount.container.querySelector(
      '[data-testid="btn-export-diagnostic-bundle"]'
    ) as HTMLButtonElement;
    assert.ok(exportBtn);
    await flushAct(async () => {
      exportBtn.click();
    });

    assert.strictEqual(exportedCalls, 1);
    assert.ok(
      mount.container
        .querySelector('[data-testid="about-diagnostics-status"]')
        ?.textContent?.includes('Exported PII-scrubbed diagnostic bundle')
    );
  } finally {
    (URL as unknown as { createObjectURL?: typeof URL.createObjectURL }).createObjectURL = origCreate;
    (URL as unknown as { revokeObjectURL?: typeof URL.revokeObjectURL }).revokeObjectURL = origRevoke;
  }
});
