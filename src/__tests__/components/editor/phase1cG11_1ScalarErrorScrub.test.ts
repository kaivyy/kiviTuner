// G11.1-A pure unit test: `formatScalarWriteErrorMessage` path scrubbing.
//
// Split out of `phase1cG11_1ScalarConsistency.test.ts` (mounted/harness-heavy) to
// keep each file inside the project line budget. This file needs no DOM.

import { test } from 'node:test';
import assert from 'node:assert/strict';
import { formatScalarWriteErrorMessage } from '../../../components/editor/scalarFlagModel.ts';

test('G11.1-A [Pure unit]: formatScalarWriteErrorMessage scrubs all POSIX/Windows/relative/quoted/nested paths while preserving technical context', () => {
  const leakCases: Array<{ name: string; input: unknown; forbidden: string[]; mustKeep: string[] }> = [
    {
      name: 'bare POSIX path',
      input: 'Cannot open /root/ecu.bin at 0x0010 (ERR_IO_01)',
      forbidden: ['/root/ecu.bin', '/root'],
      mustKeep: ['[path]', '0x0010', 'ERR_IO_01'],
    },
    {
      name: 'single-quoted POSIX path',
      input: "Failed opening '/root/ecu.bin' for map_id=rev_limit",
      forbidden: ['/root/ecu.bin', '/root'],
      mustKeep: ["'[path]'", 'map_id=rev_limit'],
    },
    {
      name: 'key=value POSIX path',
      input: 'Write rejected: path=/tmp/a.bin offset=0x40 ERR_BOUNDS_42',
      forbidden: ['/tmp/a.bin', '/tmp'],
      mustKeep: ['path=[path]', 'offset=0x40', 'ERR_BOUNDS_42'],
    },
    {
      name: 'key=quoted POSIX path',
      input: 'file="/home/user/project/firmware.bin" write rejected at 0x1000',
      forbidden: ['/home/user/project/firmware.bin', '/home/user'],
      mustKeep: ['file="[path]"', '0x1000'],
    },
    {
      name: 'relative crates path with line/col',
      input: 'Parser rejected cell in crates/kivi-scanner/src/parser.rs:88:12 for map FUEL_MAIN',
      forbidden: ['crates/kivi-scanner', 'parser.rs'],
      mustKeep: ['[path]', 'FUEL_MAIN'],
    },
    {
      name: 'unquoted Windows path',
      input: 'ROM lock denied at C:\\Users\\User\\firmware.bin offset=0x20',
      forbidden: ['C:\\Users\\User', 'firmware.bin'],
      mustKeep: ['[path]', 'offset=0x20'],
    },
    {
      name: 'quoted Windows path with spaces',
      input: 'Cannot write "C:\\Users\\John Doe\\Desktop\\my ecu.bin" (0xDEAD)',
      forbidden: ['John Doe', 'my ecu.bin'],
      mustKeep: ['"[path]"', '0xDEAD'],
    },
    {
      name: 'parenthesized POSIX path with line:col',
      input: 'Write refused (/var/data/a.bin:12:4) code=E_RDONLY',
      forbidden: ['/var/data/a.bin', 'a.bin'],
      mustKeep: ['([path])', 'code=E_RDONLY'],
    },
    {
      name: 'UNC share path',
      input: 'Network error \\\\fileserver\\tuning\\rom.bin at 0x0200',
      forbidden: ['fileserver', 'rom.bin'],
      mustKeep: ['[path]', '0x0200'],
    },
    {
      name: 'file URI and JS stack frames',
      input: new Error(
        'Checksum mismatch at 0x03FC file:///root/secret/ecu.bin\n    at patchMap (file:///app/src/romBridge.ts:12:3)'
      ),
      forbidden: ['/root/secret', 'romBridge.ts', 'at patchMap'],
      mustKeep: ['0x03FC', '[path]'],
    },
    {
      name: 'nested Error cause chain',
      input: Object.assign(new Error('Scalar write blocked at 0x0010'), {
        cause: new Error('Permission denied on "/opt/ecu/bins/stock.bin"\n    at fsWrite (node:fs:1:1)'),
      }),
      forbidden: ['/opt/ecu', 'stock.bin', 'fsWrite'],
      mustKeep: ['Scalar write blocked at 0x0010', 'Permission denied on "[path]"'],
    },
    {
      name: 'quoted file URI containing spaces',
      input: 'Failed opening "file:///Users/John Doe/ecu.bin" at 0x10',
      forbidden: ['Users', 'John Doe', 'ecu.bin'],
      mustKeep: ['Failed opening "[path]" at 0x10'],
    },
    {
      name: 'escaped quotes inside quoted POSIX path',
      input: 'Failed opening "/root/foo\\"bar/ecu.bin" at 0x10',
      forbidden: ['/root', 'foo', 'bar', 'ecu.bin'],
      mustKeep: ['Failed opening "[path]" at 0x10'],
    },
    {
      name: 'home-relative tilde path',
      input: 'Failed opening ~/secret/ecu.bin',
      forbidden: ['~/', 'secret', 'ecu.bin'],
      mustKeep: ['Failed opening [path]'],
    },
    {
      name: 'non-allowlisted relative path with ext and line:col',
      input: 'Failed in builds/release/firmware.bin:12:4 at 0x20',
      forbidden: ['builds/', 'release', 'firmware.bin'],
      mustKeep: ['Failed in [path] at 0x20'],
    },
    {
      name: 'JSON escaped forward slashes in path',
      input: '{"path":"\\/root\\/secret\\/ecu.bin"}',
      forbidden: ['/root', 'secret', 'ecu.bin'],
      mustKeep: ['"[path]"'],
    },
    {
      name: 'unquoted POSIX path with spaces before filename slash',
      input: 'Cannot open /root/My ECU Files/test.bin at 0x10',
      forbidden: ['/root', 'My ECU Files', 'test.bin'],
      mustKeep: ['Cannot open [path] at 0x10'],
    },
    {
      name: 'two POSIX paths separated by prose and hex address',
      input: 'Cannot open /root/ecu.bin at 0x0010 and /tmp/other.bin (ERR_IO_01)',
      forbidden: ['/root', 'ecu.bin', '/tmp', 'other.bin'],
      mustKeep: ['[path] at 0x0010 and [path] (ERR_IO_01)'],
    },
    {
      name: 'unquoted Windows Program Files path with spaces',
      input: 'Cannot open C:\\Program Files (x86)\\ECU\\rom.bin (E_PERM)',
      forbidden: ['Program Files', 'ECU', 'rom.bin'],
      mustKeep: ['Cannot open [path] (E_PERM)'],
    },
  ];

  for (const tc of leakCases) {
    const out = formatScalarWriteErrorMessage(tc.input);
    for (const bad of tc.forbidden) {
      assert.equal(out.includes(bad), false, `[${tc.name}] leaked "${bad}" in "${out}"`);
    }
    for (const good of tc.mustKeep) {
      assert.ok(out.includes(good), `[${tc.name}] over-sanitized "${good}" from "${out}"`);
    }
  }

  assert.equal(
    formatScalarWriteErrorMessage({ code: 'E_LOCKED', detail: 'Read only' }),
    'E_LOCKED: Read only'
  );
  assert.equal(
    formatScalarWriteErrorMessage({ unknown: 123 }),
    'Failed to apply scalar change. ROM was not modified.'
  );

  // Legitimate ECU units, prose slashes, hex values, map IDs, addresses, and expressions must remain verbatim
  const safeMessages = [
    'Out of range for map_id=rev_limit at 0x0010..0x0012 (offset=0x40, u16/little, unit km/h, eq X / 2, raw 0x10/0x20, ERR_CLAMP_99)',
    'Cannot apply: target/actual value mismatch',
    'Unit error: src/dest buffer size',
    'Bad unit /rev/min at 0x10',
    'Out of range X/2, A/B, km/h, 0x10/0x20, X * 0.5 - 40',
  ];
  for (const msg of safeMessages) {
    assert.equal(formatScalarWriteErrorMessage(msg), msg);
  }
});
