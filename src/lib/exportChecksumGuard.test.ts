import test from 'node:test';
import assert from 'node:assert/strict';
import { assessExportChecksum, resolveExportSaveDecision } from './exportChecksumGuard.ts';

test('assessExportChecksum distinguishes valid, partial, invalid, and unchecked export states', () => {
  const valid = assessExportChecksum({
    checksumStatus: 'valid',
    checksumAlgorithmName: 'Keihin 8-bit',
    checksumNotice: 'Checksum OK',
    checksumCoverage: 'full',
    xdfChecksumCount: 0,
    undoCount: 2,
  });
  assert.equal(valid.state, 'valid');
  assert.equal(valid.coverage, 'full');
  assert.equal(valid.requiresConfirmation, false);
  assert.equal(valid.exportNoticeTone, 'success');
  assert.match(valid.exportNoticeMessage('tune.bin'), /VALID: Keihin 8-bit/);

  const partial = assessExportChecksum({
    checksumStatus: 'valid',
    checksumAlgorithmName: 'Siemens MS45',
    checksumNotice: null,
    checksumCoverage: 'partial',
    flasherMayBeRequired: true,
    xdfChecksumCount: 0,
    undoCount: 1,
  });
  assert.equal(partial.state, 'partial');
  assert.equal(partial.coverage, 'partial');
  assert.equal(partial.requiresConfirmation, true);
  assert.equal(partial.exportNoticeTone, 'warning');
  assert.match(partial.exportNoticeMessage('tune.bin'), /PARSIAL/);

  const invalid = assessExportChecksum({
    checksumStatus: 'invalid',
    checksumAlgorithmName: 'CRC-32',
    checksumNotice: null,
    xdfChecksumCount: 1,
    undoCount: 1,
  });
  assert.equal(invalid.state, 'invalid');
  assert.equal(invalid.requiresConfirmation, true);
  assert.equal(invalid.exportNoticeTone, 'warning');
  assert.match(invalid.exportNoticeMessage('tune.bin'), /INVALID/);

  const unchecked = assessExportChecksum({
    checksumStatus: null,
    checksumAlgorithmName: null,
    checksumNotice: null,
    xdfChecksumCount: 1,
    undoCount: 3,
  });
  assert.equal(unchecked.state, 'unchecked');
  assert.equal(unchecked.coverage, 'unverified');
  assert.equal(unchecked.requiresConfirmation, true);
  assert.equal(unchecked.exportNoticeTone, 'warning');
  assert.match(unchecked.detail, /3 langkah edit/);
  assert.match(unchecked.exportNoticeMessage('tune.bin'), /BELUM DICEK/);

  assert.deepEqual(resolveExportSaveDecision(false, valid), {
    canSaveDirect: false,
    requiresGuardModal: false,
  });
  assert.deepEqual(resolveExportSaveDecision(true, valid), {
    canSaveDirect: true,
    requiresGuardModal: false,
  });
  assert.deepEqual(resolveExportSaveDecision(true, partial), {
    canSaveDirect: false,
    requiresGuardModal: true,
  });
  assert.deepEqual(resolveExportSaveDecision(true, invalid), {
    canSaveDirect: false,
    requiresGuardModal: true,
  });
});
