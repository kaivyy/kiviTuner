import test from 'node:test';
import assert from 'node:assert/strict';
import {
  WORKSPACE_SYNC_SENDER_ID,
  unwrapSyncEnvelope,
  type WorkspaceSnapshotXdfMeta,
} from '../../lib/workspaceSyncBridge.ts';

test('unwrapSyncEnvelope drops self-originated events and propagates sourceWindowId & extended xdfMeta', () => {
  const selfDrop = unwrapSyncEnvelope({
    senderId: WORKSPACE_SYNC_SENDER_ID,
    payload: { type: 'rom-updated', activeDocId: 'doc-1', revision: 3 },
  });
  assert.equal(selfDrop, null);

  const remoteXdfMeta: WorkspaceSnapshotXdfMeta = {
    headerMeta: { title: 'Extended Sync Pack', author: 'Dev' },
    lookupTables: [{ id: 'LKP1', title: 'Mode', entries: [{ input: '0', output: 'Off' }] }],
    syncGroups: [{ name: 'FuelGroup', description: 'Sync fuel', flags: 0, member_ids: ['m1'] }],
    checksums: [],
    patches: [],
    functions: [],
  };

  const remote = unwrapSyncEnvelope({
    senderId: 'remote-window-42',
    payload: {
      type: 'workspace-snapshot',
      maps: [],
      selectedMapId: null,
      diffs: [],
      xdfMeta: remoteXdfMeta,
    },
  });
  assert.ok(remote);
  assert.equal(remote.type, 'workspace-snapshot');
  assert.equal(remote.sourceWindowId, 'remote-window-42');
  if (remote.type === 'workspace-snapshot') {
    assert.equal(remote.xdfMeta?.headerMeta?.title, 'Extended Sync Pack');
    assert.equal(remote.xdfMeta?.lookupTables?.length, 1);
    assert.equal(remote.xdfMeta?.syncGroups?.length, 1);
  }
});
