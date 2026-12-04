import { afterEach, describe, it } from 'node:test';
import assert from 'node:assert/strict';
import {
  bridgeComputeOemSeedKey,
  bridgeListSeedKeyAlgorithms,
  getSeedKeyUiContract,
  parseSeedKeyAlgoIndex,
} from '../../../lib/bridge/ecuToolsBridge.ts';
import {
  installMockTauriIpc,
  setupDomEnvironment,
  type DomEnvironmentHandle,
  type MockTauriIpcHandle,
} from '../../../testUtils/reactDomHarness.ts';

let dom: DomEnvironmentHandle | null = null;
let ipc: MockTauriIpcHandle | null = null;

afterEach(async () => {
  if (ipc) {
    ipc.restore();
    ipc = null;
  }
  if (dom) {
    await dom.teardown();
    dom = null;
  }
});

describe('ecuToolsBridge Seed-Key IPC and strict parsers', () => {
  it('returns null gracefully in browser/non-desktop preview mode', async () => {
    const algos = await bridgeListSeedKeyAlgorithms();
    const res = await bridgeComputeOemSeedKey('gm_vpw', '1234', 1);
    assert.equal(algos, null);
    assert.equal(res, null);
  });

  it('parses decimal and 0x-hex algorithm indices strictly without falling back to 0', () => {
    assert.equal(parseSeedKeyAlgoIndex('0'), 0);
    assert.equal(parseSeedKeyAlgoIndex(' 251 '), 251);
    assert.equal(parseSeedKeyAlgoIndex('0xFB'), 251);
    assert.equal(parseSeedKeyAlgoIndex('0Xfd'), 253);
    assert.equal(parseSeedKeyAlgoIndex('65535'), 65535);

    for (const invalid of ['', '   ', 'abc', '12abc', '-1', '+1', '1.5', '0x', '0xZZ', '70000']) {
      assert.throws(
        () => parseSeedKeyAlgoIndex(invalid),
        /required|Invalid|between 0 and 65535/,
        `expected '${invalid}' to throw instead of silently defaulting`
      );
    }
  });

  it('exposes accurate per-algorithm UI contracts for Seed-Key calculator inputs', () => {
    assert.equal(getSeedKeyUiContract('gm_vpw').defaultAlgoIndex, '1');
    assert.equal(getSeedKeyUiContract('saab_trionic8').defaultAlgoIndex, '0xFB');
    assert.equal(getSeedKeyUiContract('bosch_edc16').defaultAlgoIndex, '0');
    assert.equal(getSeedKeyUiContract('denso_ram_kernel').extraRequired, true);
    assert.equal(getSeedKeyUiContract('vag_sa2').extraRequired, true);
    assert.equal(getSeedKeyUiContract('honda_shindengen_rom').extraRequired, false);
  });

  it('sends document/revision bindings over compute_oem_seed_key_cmd without raw ROM bytes', async () => {
    dom = setupDomEnvironment();
    ipc = installMockTauriIpc((cmd, args) => {
      if (cmd === 'list_seed_key_algorithms_cmd') {
        return [
          {
            id: 'honda_shindengen_rom',
            name: 'Honda Shindengen Write Key (from ROM signature)',
            family: 'Honda Moto',
            key_bits: 16,
            verified_for_live_hardware: false,
            requires_rom: true,
            notes: 'Backend ROM read',
          },
        ];
      }
      if (cmd === 'compute_oem_seed_key_cmd') {
        return {
          algorithm_id: args.algorithmId,
          key_hex: '42AB',
          key_bytes: [0x42, 0xab],
        };
      }
      throw new Error(`Unexpected IPC command: ${cmd}`);
    });

    const algos = await bridgeListSeedKeyAlgorithms();
    assert.equal(algos?.length, 1);
    assert.equal(algos?.[0].requires_rom, true);

    const out = await bridgeComputeOemSeedKey(
      'honda_shindengen_rom',
      '1234',
      0,
      '   ',
      { expectedDocId: 'rom-2', expectedRomRevision: 7 }
    );
    assert.deepEqual(out, {
      algorithm_id: 'honda_shindengen_rom',
      key_hex: '42AB',
      key_bytes: [0x42, 0xab],
    });

    const call = ipc.calls.find((c) => c.cmd === 'compute_oem_seed_key_cmd');
    assert.ok(call);
    assert.deepEqual(call.args, {
      algorithmId: 'honda_shindengen_rom',
      seedHex: '1234',
      algoIndex: 0,
      extraHex: null,
      expectedDocId: 'rom-2',
      expectedRomRevision: 7,
    });
    assert.equal('romBytes' in call.args, false);
    assert.equal('extraBytes' in call.args, false);
  });

  it('rejects out-of-range algoIndex before invoking backend IPC', async () => {
    dom = setupDomEnvironment();
    ipc = installMockTauriIpc(() => ({ algorithm_id: 'gm_vpw', key_hex: '0000', key_bytes: [0, 0] }));
    await assert.rejects(
      () => bridgeComputeOemSeedKey('gm_vpw', '1234', -1),
      /between|0\.\.65535|integer/i
    );
    await assert.rejects(
      () => bridgeComputeOemSeedKey('gm_vpw', '1234', 70000),
      /0\.\.65535/
    );
    assert.equal(ipc.calls.length, 0);
  });
});
