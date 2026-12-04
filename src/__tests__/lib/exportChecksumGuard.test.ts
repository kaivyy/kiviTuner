import test from 'node:test';
import assert from 'node:assert/strict';
import {
  areOemReportsCoLayered,
  assessExportChecksum,
  combineXdfWithOemRisk,
  orderOemRepairIds,
  reconcileOemReports,
  resolveExportSaveDecision,
  summarizeOemReports,
} from '../../lib/exportChecksumGuard.ts';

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

test('reconcileOemReports suppresses VAG ME7 multipoint subset and keeps co-layered Bosch pairs', () => {
  const me7 = {
    algorithm_id: 'vag_me7xx_crc',
    algorithm_name: 'VAG ME7.x CRC32',
    all_ok: true,
    coverage: 'full' as const,
    flasher_may_be_required: false,
  };
  const mp = {
    algorithm_id: 'bosch_multipoint',
    algorithm_name: 'Bosch Multipoint Table',
    all_ok: false,
    coverage: 'partial' as const,
    flasher_may_be_required: true,
  };
  const med17 = {
    algorithm_id: 'bosch_tricore_med17_auto',
    algorithm_name: 'Bosch TriCore MED17/EDC17 Auto',
    all_ok: true,
    coverage: 'partial' as const,
    flasher_may_be_required: true,
    notes: ['RSA-1024 e=3 verification: 2/2 VALID (Key #25)'],
  };
  const ms43 = {
    algorithm_id: 'bmw_ms43',
    algorithm_name: 'BMW Siemens MS43',
    all_ok: false,
    coverage: 'full' as const,
    flasher_may_be_required: false,
  };

  const me7Reconciled = reconcileOemReports([me7, mp]);
  assert.equal(me7Reconciled.length, 1);
  assert.equal(me7Reconciled[0].algorithm_id, 'vag_me7xx_crc');

  const dualBosch = summarizeOemReports([med17, mp]);
  assert.ok(dualBosch);
  assert.equal(dualBosch.reports.length, 2);
  assert.equal(dualBosch.coLayered, true);
  assert.equal(dualBosch.allOk, false);
  assert.equal(dualBosch.primary.algorithm_id, 'bosch_multipoint');
  assert.equal(dualBosch.coverage, 'partial');
  assert.equal(dualBosch.flasherMayBeRequired, true);
  assert.match(dualBosch.notice, /RSA-1024 e=3 verification: 2\/2 VALID/);

  assert.equal(areOemReportsCoLayered([mp, med17]), true);
  assert.equal(areOemReportsCoLayered([ms43, mp]), false);
  assert.deepEqual(
    orderOemRepairIds(['bosch_tricore_med17_auto', 'bosch_multipoint']),
    ['bosch_multipoint', 'bosch_tricore_med17_auto']
  );
});

test('combineXdfWithOemRisk preserves RSA/TPROT confirmation guard even when all XDF checksums pass', () => {
  const med17Summary = summarizeOemReports([
    {
      algorithm_id: 'bosch_tricore_med17_auto',
      algorithm_name: 'Bosch TriCore MED17/EDC17 Auto',
      all_ok: true,
      coverage: 'partial',
      flasher_may_be_required: true,
      notes: ['RSA-1024 e=3 signature blocks present (read-only; flasher required for TPROT)'],
    },
  ]);

  const combined = combineXdfWithOemRisk({
    xdfOkCount: 2,
    xdfTotalCount: 2,
    oemSummary: med17Summary,
  });
  assert.equal(combined.status, 'valid');
  assert.equal(combined.coverage, 'partial');
  assert.equal(combined.flasherMayBeRequired, true);
  assert.match(combined.notice, /All 2 XDF checksum\(s\) valid/);
  assert.match(combined.notice, /RSA-1024/);

  const exportDecision = resolveExportSaveDecision(
    true,
    assessExportChecksum({
      checksumStatus: combined.status,
      checksumAlgorithmName: 'XDF Checksum (2)',
      checksumNotice: combined.notice,
      checksumCoverage: combined.coverage,
      flasherMayBeRequired: combined.flasherMayBeRequired,
      xdfChecksumCount: 2,
      undoCount: 1,
    })
  );
  assert.deepEqual(exportDecision, {
    canSaveDirect: false,
    requiresGuardModal: true,
  });

  // If OEM also reports a stale un-repaired region alongside valid XDF checksums, block direct save
  const staleOem = summarizeOemReports([
    {
      algorithm_id: 'bosch_tricore_med17_auto',
      algorithm_name: 'Bosch TriCore MED17/EDC17 Auto',
      all_ok: false,
      coverage: 'partial',
      flasher_may_be_required: true,
    },
  ]);
  const combinedInvalid = combineXdfWithOemRisk({
    xdfOkCount: 1,
    xdfTotalCount: 1,
    oemSummary: staleOem,
  });
  assert.equal(combinedInvalid.status, 'invalid');
  assert.match(combinedInvalid.notice, /OEM check failed/);
});
