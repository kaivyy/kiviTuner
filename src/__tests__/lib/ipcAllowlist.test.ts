import assert from 'node:assert/strict';
import { readdirSync, readFileSync, statSync } from 'node:fs';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const REPO_ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', '..', '..');

function walkFiles(dir: string, exts: ReadonlySet<string>): string[] {
  const out: string[] = [];
  for (const entry of readdirSync(dir)) {
    const full = path.join(dir, entry);
    const st = statSync(full);
    if (st.isDirectory()) {
      out.push(...walkFiles(full, exts));
    } else if (exts.has(path.extname(full))) {
      out.push(full);
    }
  }
  return out;
}

/**
 * Safety-gated or platform-contract commands explicitly excluded from direct
 * unguarded UI button wiring. Adding any new entry requires documented review.
 */
const INTENTIONALLY_ISOLATED_COMMANDS = new Set<string>([
  'ostrich_write_range_cmd',
]);

/**
 * Pure TypeScript fallback/parity bridges retained exclusively for automated
 * unit/contract regression tests while desktop uses consolidated commands.
 */
const TEST_PINNED_PARITY_BRIDGES = new Set<string>([
  'bridgeImportDatalogCsv',
  'bridgeScanDensoInterleaved',
  'bridgeScanRomCurves',
  'bridgeGetConnectionStatus',
  'bridgeGetLatestTelemetry',
  'bridgeInspectFileSmart',
  'bridgeWindowStartDragging',
  'bridgeParseXdf',
  'bridgeCompareRomBinaries',
  'bridgeBlindAutomap',
  'bridgeSaveBinRaw',
]);

test('CI IPC parity gate: every registered Tauri command has a non-test src/ caller or explicit safety allowlist', () => {
  const libPath = path.join(REPO_ROOT, 'src-tauri', 'src', 'lib.rs');
  const libText = readFileSync(libPath, 'utf8');
  const match = libText.match(/tauri::generate_handler!\[([\s\S]*?)\]/);
  assert.ok(match, 'tauri::generate_handler![...] block not found in src-tauri/src/lib.rs');

  const registeredCmds = match[1]
    .split(',')
    .map((line) => line.replace(/\/\/.*$/gm, '').trim())
    .filter((entry) => entry.length > 0)
    .map((entry) => entry.split('::').pop() ?? entry);

  assert.ok(registeredCmds.length > 200, `Expected >200 registered commands, found ${registeredCmds.length}`);

  const srcDir = path.join(REPO_ROOT, 'src');
  const prodFiles = walkFiles(srcDir, new Set(['.ts', '.tsx'])).filter(
    (p) => !p.includes(`${path.sep}__tests__${path.sep}`) && !p.includes(`${path.sep}testUtils${path.sep}`)
  );
  const prodCorpus = prodFiles.map((p) => readFileSync(p, 'utf8')).join('\n');

  const unreferenced = registeredCmds.filter(
    (cmd) =>
      !prodCorpus.includes(`'${cmd}'`) &&
      !prodCorpus.includes(`"${cmd}"`) &&
      !INTENTIONALLY_ISOLATED_COMMANDS.has(cmd)
  );

  assert.deepStrictEqual(
    unreferenced,
    [],
    `Found unreferenced Tauri commands outside allowlist: ${unreferenced.join(', ')}`
  );
});

test('CI bridge gate: every exported bridge* wrapper in src/lib has a production caller or test-pinned allowlist entry', () => {
  const srcDir = path.join(REPO_ROOT, 'src');
  const libDir = path.join(srcDir, 'lib');
  const libFiles = walkFiles(libDir, new Set(['.ts']));
  const prodFiles = walkFiles(srcDir, new Set(['.ts', '.tsx'])).filter(
    (p) => !p.includes(`${path.sep}__tests__${path.sep}`) && !p.includes(`${path.sep}testUtils${path.sep}`)
  );
  const fileContents = new Map<string, string>(prodFiles.map((p) => [p, readFileSync(p, 'utf8')]));

  const orphanBridges: string[] = [];
  for (const libFile of libFiles) {
    const content = fileContents.get(libFile) ?? readFileSync(libFile, 'utf8');
    const regex = /export\s+(?:async\s+)?function\s+(bridge[A-Za-z0-9_]+)/g;
    let m: RegExpExecArray | null;
    while ((m = regex.exec(content)) !== null) {
      const fnName = m[1];
      if (TEST_PINNED_PARITY_BRIDGES.has(fnName)) continue;
      const fnWordRegex = new RegExp(`\\b${fnName}\\b`);
      const usedElsewhere = prodFiles.some(
        (otherFile) => otherFile !== libFile && fnWordRegex.test(fileContents.get(otherFile) ?? '')
      );
      if (!usedElsewhere) {
        orphanBridges.push(`${fnName} (${path.relative(REPO_ROOT, libFile)})`);
      }
    }
  }

  assert.deepStrictEqual(
    orphanBridges,
    [],
    `Found orphaned bridge* exports without production callers: ${orphanBridges.join(', ')}`
  );
});
