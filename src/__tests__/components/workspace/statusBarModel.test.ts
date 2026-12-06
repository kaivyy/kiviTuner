import test from 'node:test';
import assert from 'node:assert/strict';
import {
  formatCompactRomSize,
  formatLayoutPresetLabel,
} from '../../../components/workspace/statusBarModel.ts';

test('formatCompactRomSize formats bytes, KiB, and MiB adaptively without losing whole MiB alignment', () => {
  assert.equal(formatCompactRomSize(0), '0 B');
  assert.equal(formatCompactRomSize(512), '512 B');
  assert.equal(formatCompactRomSize(262144), '256 KiB');
  assert.equal(formatCompactRomSize(1048576), '1 MiB');
  assert.equal(formatCompactRomSize(2097152), '2 MiB');
  assert.equal(formatCompactRomSize(1572864), '1.5 MiB');
});

test('formatLayoutPresetLabel translates internal preset ids into compact user labels', () => {
  assert.equal(formatLayoutPresetLabel('standard'), '2D Table');
  assert.equal(formatLayoutPresetLabel('split_3d'), 'Split 3D');
  assert.equal(formatLayoutPresetLabel('full_3d'), '3D View');
  assert.equal(formatLayoutPresetLabel('split_waveform'), 'Split Wave');
  assert.equal(formatLayoutPresetLabel('full_waveform'), 'Waveform');
  assert.equal(formatLayoutPresetLabel('memory_map'), 'Memory Map');
});
