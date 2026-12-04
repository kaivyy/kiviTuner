import test from 'node:test';
import assert from 'node:assert/strict';
import {
  APP_VERSION,
  bridgeCheckForUpdate,
  bridgeExitForInstaller,
  isNewerVersion,
  parseSemverTuple,
} from '../../lib/updaterBridge.ts';

test('parseSemverTuple and isNewerVersion compare versions accurately', () => {
  assert.deepEqual(parseSemverTuple('v0.2.1'), [0, 2, 1, false]);
  assert.deepEqual(parseSemverTuple('1.0.0-beta.2'), [1, 0, 0, true]);
  assert.equal(isNewerVersion('0.1.0', 'v0.1.1'), true);
  assert.equal(isNewerVersion('0.1.0', '0.2.0'), true);
  assert.equal(isNewerVersion('0.2.0', '0.2.0'), false);
  assert.equal(isNewerVersion('0.3.0', 'v0.2.9'), false);
  assert.equal(isNewerVersion('0.2.0-rc.1', '0.2.0'), true);
});

test('bridgeCheckForUpdate parses desktop IPC update metadata cleanly', async () => {
  const info = await bridgeCheckForUpdate({
    isDesktop: () => true,
    invokeFn: (async () => ({
      update_available: true,
      current_version: '0.1.0',
      latest_version: '0.2.0',
      release_name: 'kiviTuner v0.2.0',
      release_notes: 'UI fixes and updater support',
      published_at: '2026-11-28T00:00:00Z',
      release_url: 'https://github.com/kaivyy/kiviTuner/releases/tag/v0.2.0',
      asset_name: 'kiviTuner_0.2.0_amd64.AppImage',
      asset_url: 'https://github.com/kaivyy/kiviTuner/releases/download/v0.2.0/kiviTuner_0.2.0_amd64.AppImage',
      asset_size: 42_000_000,
      sha256_url: 'https://github.com/kaivyy/kiviTuner/releases/download/v0.2.0/SHA256SUMS.txt',
      signed_updater_ready: false,
    })) as unknown as typeof import('@tauri-apps/api/core').invoke,
  });

  assert.equal(info.updateAvailable, true);
  assert.equal(info.latestVersion, '0.2.0');
  assert.equal(info.assetName, 'kiviTuner_0.2.0_amd64.AppImage');
});

test('bridgeCheckForUpdate handles web preview release JSON fallback cleanly', async () => {
  const info = await bridgeCheckForUpdate({
    isDesktop: () => false,
    fetchFn: (async () =>
      ({
        ok: true,
        status: 200,
        json: async () => ({
          tag_name: 'v9.9.9',
          name: 'kiviTuner v9.9.9',
          body: 'Release notes',
          html_url: 'https://github.com/kaivyy/kiviTuner/releases/tag/v9.9.9',
          draft: false,
          prerelease: false,
        }),
      }) as Response) as typeof fetch,
  });

  assert.equal(info.currentVersion, APP_VERSION);
  assert.equal(info.updateAvailable, true);
  assert.equal(info.latestVersion, '9.9.9');
});

test('bridgeExitForInstaller calls exit_for_installer and falls back strictly to exitProcess without restart_app', async () => {
  const calls: string[] = [];
  await bridgeExitForInstaller({
    desktop: true,
    invokeFn: async (cmd) => {
      calls.push(`invoke:${cmd}`);
      return null;
    },
    exitFn: async (code) => {
      calls.push(`exit:${code}`);
    },
  });
  assert.deepEqual(calls, ['invoke:exit_for_installer']);

  const fallbackCalls: string[] = [];
  await bridgeExitForInstaller({
    desktop: true,
    invokeFn: async (cmd) => {
      fallbackCalls.push(`invoke:${cmd}`);
      throw new Error('ipc unavailable');
    },
    exitFn: async (code) => {
      fallbackCalls.push(`exit:${code}`);
    },
  });
  assert.deepEqual(fallbackCalls, ['invoke:exit_for_installer', 'exit:0']);
  assert.equal(fallbackCalls.includes('invoke:restart_app'), false);

  const webCalls: string[] = [];
  await bridgeExitForInstaller({
    desktop: false,
    invokeFn: async (cmd) => {
      webCalls.push(`invoke:${cmd}`);
    },
    exitFn: async (code) => {
      webCalls.push(`exit:${code}`);
    },
  });
  assert.deepEqual(webCalls, []);
});
