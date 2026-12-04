import test from 'node:test';
import assert from 'node:assert/strict';
import { withMockTauriDesktop } from '../../testUtils/tauriTestHelpers.ts';
import { useMapStore } from '../../stores/useMapStore.ts';
import { bridgeGetEcuCapabilityMatrix } from '../../lib/bridge/ecuCapabilitiesBridge.ts';

test('AUD-P2-01: verifyChecksum sets unchecked null state and NEVER falls back to verify_checksum_keihin when OEM detection rejects', async () => {
  useMapStore.getState().reset();
  const keihinSample = new Uint8Array([0x10, 0x20, 0x30, 0xa0]); // sums to 0x100 == 0 mod 256

  await withMockTauriDesktop(
    async (cmd) => {
      if (cmd === 'auto_detect_oem_checksums_cmd') {
        throw new Error('OEM checksum IPC connection failed');
      }
      if (cmd === 'verify_checksum_keihin') {
        throw new Error('verify_checksum_keihin must NOT be invoked on OEM error');
      }
      return null;
    },
    async (calls) => {
      useMapStore.setState({
        romLoaded: true,
        activeDocId: 'doc-oem-err',
        romData: keihinSample,
        checksumStatus: 'valid',
        checksumAlgorithmId: 'keihin_8bit',
        checksumAlgorithmName: 'Keihin 8-bit',
        checksumCoverage: 'full',
      });

      const ok = await useMapStore.getState().verifyChecksum();
      assert.equal(ok, false);

      const st = useMapStore.getState();
      assert.equal(st.checksumStatus, null, 'checksumStatus must reset to null (unchecked) on OEM error');
      assert.equal(st.checksumCoverage, 'unverified');
      assert.equal(st.flasherMayBeRequired, false);
      assert.match(st.checksumNotice ?? '', /OEM checksum IPC connection failed/);
      assert.equal(
        calls.filter((c) => c.cmd === 'verify_checksum_keihin').length,
        0,
        'verify_checksum_keihin must never run after OEM failure'
      );
    }
  );

  useMapStore.getState().reset();
});

test('AUD-P2-01: verifyChecksum with XDF checksums surfaces OEM detection error instead of hiding behind valid XDF state', async () => {
  useMapStore.getState().reset();
  const rom = new Uint8Array(64);

  await withMockTauriDesktop(
    async (cmd) => {
      if (cmd === 'verify_xdf_checksums_cmd') {
        return [
          {
            id: 'cs1',
            name: 'Cal Sum16',
            start_address: 0,
            end_address: 31,
            store_address: 32,
            stored: 0,
            computed: 0,
            width_bits: 16,
            ok: true,
          },
        ];
      }
      if (cmd === 'auto_detect_oem_checksums_cmd') {
        throw new Error('OEM RSA block scanner fault');
      }
      return null;
    },
    async (calls) => {
      useMapStore.setState({
        romLoaded: true,
        activeDocId: 'doc-xdf-oem-err',
        romData: rom,
        checksumStatus: 'valid',
        xdfChecksums: [
          {
            id: 'cs1',
            name: 'Cal Sum16',
            start_address: 0,
            end_address: 31,
            store_address: 32,
            data_bits: 8,
            sum_bits: 16,
            little_endian: false,
            calculation_method: 'SUM',
          },
        ],
      });

      const ok = await useMapStore.getState().verifyChecksum();
      assert.equal(ok, false);
      const st = useMapStore.getState();
      assert.equal(st.checksumStatus, null);
      assert.equal(st.checksumCoverage, 'unverified');
      assert.match(st.checksumNotice ?? '', /OEM RSA block scanner fault/);
      assert.equal(calls.filter((c) => c.cmd === 'verify_checksum_keihin').length, 0);
    }
  );

  useMapStore.getState().reset();
});

test('AUD-P2-01: desktop verifyChecksum refuses implicit Keihin 8-bit sum check when OEM detectors return Ok([]) for non-Keihin ROM', async () => {
  useMapStore.getState().reset();
  // Even though sum % 256 === 0, this is an unidentified 64-byte non-Keihin image
  const nonKeihinRom = new Uint8Array(64);

  await withMockTauriDesktop(
    async (cmd) => {
      if (cmd === 'auto_detect_oem_checksums_cmd') {
        return [];
      }
      if (cmd === 'verify_checksum_keihin') {
        throw new Error('verify_checksum_keihin must not run without Keihin heuristics on desktop');
      }
      return null;
    },
    async (calls) => {
      useMapStore.setState({
        romLoaded: true,
        activeDocId: 'doc-non-keihin',
        romData: nonKeihinRom,
        checksumAlgorithmId: null,
        checksumAlgorithmName: null,
        checksumStatus: null,
      });

      const ok = await useMapStore.getState().verifyChecksum();
      assert.equal(ok, false);
      const st = useMapStore.getState();
      assert.equal(st.checksumStatus, null);
      assert.equal(st.checksumCoverage, 'unverified');
      assert.equal(calls.filter((c) => c.cmd === 'verify_checksum_keihin').length, 0);
    }
  );

  useMapStore.getState().reset();
});

test('AUD-P2-01: desktop verifyChecksum still runs verify_checksum_keihin when OEM returns Ok([]) AND Keihin heuristic matches', async () => {
  useMapStore.getState().reset();
  const rom = new Uint8Array(64);
  const tag = new TextEncoder().encode('38770-K64-N04');
  rom.set(tag, 4);

  await withMockTauriDesktop(
    async (cmd) => {
      if (cmd === 'auto_detect_oem_checksums_cmd') {
        return [];
      }
      if (cmd === 'verify_checksum_keihin') {
        return true;
      }
      return null;
    },
    async (calls) => {
      useMapStore.setState({
        romLoaded: true,
        activeDocId: 'doc-keihin-heuristic',
        romData: rom,
        checksumAlgorithmId: null,
        checksumStatus: null,
      });

      const ok = await useMapStore.getState().verifyChecksum();
      assert.equal(ok, true);
      const st = useMapStore.getState();
      assert.equal(st.checksumStatus, 'valid');
      assert.equal(st.checksumAlgorithmId, 'keihin_8bit');
      assert.equal(calls.filter((c) => c.cmd === 'verify_checksum_keihin').length, 1);
    }
  );

  useMapStore.getState().reset();
});

test('AUD-P2-01: fixChecksum aborts without calling fix_checksum_keihin when OEM detection rejects', async () => {
  useMapStore.getState().reset();
  const rom = new Uint8Array(1024);

  await withMockTauriDesktop(
    async (cmd) => {
      if (cmd === 'auto_detect_oem_checksums_cmd') {
        throw new Error('Backend checksum service unreachable');
      }
      if (cmd === 'fix_checksum_keihin') {
        throw new Error('fix_checksum_keihin must NEVER be called when OEM detect rejects');
      }
      return null;
    },
    async (calls) => {
      useMapStore.setState({
        romLoaded: true,
        activeDocId: 'doc-fix-err',
        romData: rom,
        checksumAlgorithmId: 'keihin_8bit',
        checksumAlgorithmName: 'Keihin 8-bit',
        checksumStatus: 'invalid',
      });

      const ok = await useMapStore.getState().fixChecksum();
      assert.equal(ok, false);
      const st = useMapStore.getState();
      assert.equal(st.checksumStatus, null);
      assert.equal(st.checksumCoverage, 'unverified');
      assert.match(st.checksumNotice ?? '', /Backend checksum service unreachable/);
      assert.equal(calls.filter((c) => c.cmd === 'fix_checksum_keihin').length, 0);
    }
  );

  useMapStore.getState().reset();
});

test('bridgeGetEcuCapabilityMatrix rethrows real desktop IPC faults and falls back only on missing handler', async () => {
  await withMockTauriDesktop(
    async (cmd) => {
      throw new Error(`Desktop IPC fault: ${cmd}`);
    },
    async () => {
      await assert.rejects(
        () => bridgeGetEcuCapabilityMatrix(),
        /Desktop IPC fault: get_ecu_capability_matrix_cmd/
      );
    }
  );

  await withMockTauriDesktop(
    async (cmd) => {
      throw new Error(`Command ${cmd} not found`);
    },
    async () => {
      const matrix = await bridgeGetEcuCapabilityMatrix();
      assert.ok(matrix.profiles.length > 0);
    }
  );
});
