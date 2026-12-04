import test from 'node:test';
import assert from 'node:assert/strict';
import {
  parseReleaseNotesBlocks,
  parseReleaseInlineTokens,
  type ReleaseNotesBlock,
} from '../../lib/releaseNotesParser.ts';

function flattenInlineText(text: string): string {
  return parseReleaseInlineTokens(text)
    .map((t) => t.text)
    .join('');
}

test('parseReleaseNotesBlocks strips markdown markers into clean structured UI blocks', () => {
  const sample = [
    '# kiviTuner v0.1.4',
    '',
    '**Cross-Platform ECU Calibration &amp; Flashing Workbench**',
    '',
    '> **Baseline & License Notice:** Starting with **`v0.1.4`**, licensed under **`GPL-3.0-or-later`**.',
    '',
    '---',
    '***',
    '',
    '### Discovery, Blind Auto V3 & ECU Architecture',
    '- **Dynamic Uncapped Blind Auto V3:** Removed hard table caps (`max_tables: None`).',
    '  - Nested item with ***strong emphasis*** and [CHANGELOG](https://github.com/kaivyy/kiviTuner/blob/main/CHANGELOG.md).',
    '',
    '| Platform | Installer / Package | Notes |',
    '|---|---|---|',
    '| **Windows (x64)** | `kiviTuner_0.1.4_x64-setup.exe` *(NSIS)* | Unsigned installer |',
    '',
    '<details>',
    '<summary>Baseline History Summarized from v0.1.0 – v0.1.3</summary>',
    '- **v0.1.0:** Core workbench.',
    '</details>',
  ].join('\n');

  const blocks = parseReleaseNotesBlocks(sample);

  assert.equal(blocks[0].type, 'heading');
  if (blocks[0].type === 'heading') {
    assert.equal(blocks[0].level, 1);
    assert.equal(flattenInlineText(blocks[0].text), 'kiviTuner v0.1.4');
  }

  assert.equal(blocks[1].type, 'paragraph');
  if (blocks[1].type === 'paragraph') {
    assert.equal(
      flattenInlineText(blocks[1].text),
      'Cross-Platform ECU Calibration & Flashing Workbench'
    );
  }

  assert.equal(blocks[2].type, 'callout');
  assert.equal(blocks[3].type, 'divider');
  // Adjacent dividers (--- followed by ***) collapse cleanly rather than repeating
  assert.equal(blocks[4].type, 'heading');
  if (blocks[4].type === 'heading') {
    assert.equal(flattenInlineText(blocks[4].text), 'Discovery, Blind Auto V3 & ECU Architecture');
  }

  const listBlock = blocks.find((b): b is Extract<ReleaseNotesBlock, { type: 'list' }> => b.type === 'list');
  assert.ok(listBlock);
  assert.equal(listBlock.items.length, 2);
  assert.equal(listBlock.items[0].indent, 0);
  assert.equal(listBlock.items[1].indent, 1);

  const tableBlock = blocks.find((b): b is Extract<ReleaseNotesBlock, { type: 'table' }> => b.type === 'table');
  assert.ok(tableBlock);
  assert.deepEqual(tableBlock.headers, ['Platform', 'Installer / Package', 'Notes']);
  assert.equal(tableBlock.rows.length, 1);
  assert.equal(flattenInlineText(tableBlock.rows[0][1]), 'kiviTuner_0.1.4_x64-setup.exe (NSIS)');

  // Confirm zero raw HTML tags or stray ### / *** / ** markers survive flattening
  const serialized = JSON.stringify(
    blocks.map((b) => {
      if (b.type === 'heading' || b.type === 'paragraph' || b.type === 'callout' || b.type === 'summary') {
        return flattenInlineText(b.text);
      }
      if (b.type === 'list') return b.items.map((it) => flattenInlineText(it.text)).join(' ');
      if (b.type === 'table') {
        return [
          ...b.headers.map(flattenInlineText),
          ...b.rows.flat().map(flattenInlineText),
        ].join(' ');
      }
      return '';
    })
  );
  assert.equal(serialized.includes('###'), false);
  assert.equal(serialized.includes('***'), false);
  assert.equal(serialized.includes('**'), false);
  assert.equal(serialized.includes('<details>'), false);
  assert.equal(serialized.includes('<summary>'), false);
});

test('parseReleaseInlineTokens decodes inline bold, italic, code, and safe https links', () => {
  const tokens = parseReleaseInlineTokens(
    'See ***Important*** **Guide** *(NSIS)* `v0.1.4` at [Release](https://github.com/kaivyy/kiviTuner).'
  );
  assert.ok(tokens.some((t) => t.kind === 'bold' && t.text === 'Important'));
  assert.ok(tokens.some((t) => t.kind === 'bold' && t.text === 'Guide'));
  assert.ok(tokens.some((t) => t.kind === 'italic' && t.text === '(NSIS)'));
  assert.ok(tokens.some((t) => t.kind === 'code' && t.text === 'v0.1.4'));
  assert.ok(
    tokens.some(
      (t) =>
        t.kind === 'link' &&
        t.text === 'Release' &&
        t.href === 'https://github.com/kaivyy/kiviTuner'
    )
  );

  // Reject unsafe javascript: links cleanly
  const unsafe = parseReleaseInlineTokens('[Click](javascript:alert(1))');
  assert.equal(unsafe.some((t) => t.kind === 'link'), false);

  // Nested **`code`** and **[link](url)** stay clean without raw backticks or asterisks
  const nested = parseReleaseInlineTokens('Using **`GPL-3.0-or-later`** in **[Changelog](https://github.com/kaivyy/kiviTuner)**');
  assert.ok(nested.some((t) => t.kind === 'code' && t.text === 'GPL-3.0-or-later'));
  assert.ok(nested.some((t) => t.kind === 'link' && t.text === 'Changelog'));
  assert.equal(nested.some((t) => t.text.includes('`') || t.text.includes('*')), false);

  // Bare https URLs (like GitHub's Full Changelog line) also become clean clickable links without trailing period
  const bare = parseReleaseInlineTokens(
    '**Full Changelog:** https://github.com/kaivyy/kiviTuner/compare/v0.1.4...v0.1.5.'
  );
  assert.ok(
    bare.some(
      (t) =>
        t.kind === 'link' &&
        t.href === 'https://github.com/kaivyy/kiviTuner/compare/v0.1.4...v0.1.5' &&
        t.text === 'https://github.com/kaivyy/kiviTuner/compare/v0.1.4...v0.1.5'
    )
  );
  assert.ok(bare.some((t) => t.kind === 'text' && t.text === '.'));
});
