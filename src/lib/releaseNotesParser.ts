export type ReleaseNotesBlock =
  | { type: 'heading'; level: 1 | 2 | 3; text: string }
  | { type: 'paragraph'; text: string }
  | { type: 'callout'; text: string }
  | { type: 'summary'; text: string }
  | { type: 'list'; items: Array<{ text: string; indent: number }> }
  | { type: 'table'; headers: string[]; rows: string[][] }
  | { type: 'divider' };

export type ReleaseInlineToken =
  | { kind: 'text' | 'bold' | 'italic' | 'code'; text: string }
  | { kind: 'link'; text: string; href: string };

function decodeHtmlEntities(input: string): string {
  return input
    .replace(/&amp;/g, '&')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'");
}

function isDividerLine(trimmed: string): boolean {
  return /^(?:-{3,}|\*{3,}|_{3,})$/.test(trimmed);
}

function isTableSeparatorRow(trimmed: string): boolean {
  if (!trimmed.includes('|')) return false;
  const cells = splitTableRow(trimmed);
  return cells.length > 0 && cells.every((c) => /^:?-{2,}:?$/.test(c.trim()));
}

function splitTableRow(trimmed: string): string[] {
  const inner = trimmed.replace(/^\|/, '').replace(/\|$/, '');
  return inner.split('|').map((cell) => cell.trim());
}

/** Parses GitHub / Changelog Markdown into clean structured UI blocks. */
export function parseReleaseNotesBlocks(markdown: string): ReleaseNotesBlock[] {
  const lines = markdown.replace(/\r\n/g, '\n').split('\n');
  const blocks: ReleaseNotesBlock[] = [];
  let idx = 0;

  const pushDivider = () => {
    if (blocks.length > 0 && blocks[blocks.length - 1].type !== 'divider') {
      blocks.push({ type: 'divider' });
    }
  };

  while (idx < lines.length) {
    const raw = lines[idx];
    const trimmed = raw.trim();

    if (!trimmed) {
      idx += 1;
      continue;
    }

    if (trimmed === '<details>' || trimmed === '</details>') {
      idx += 1;
      continue;
    }

    const summaryMatch = trimmed.match(/^<summary>([\s\S]*?)<\/summary>$/i);
    if (summaryMatch) {
      blocks.push({ type: 'summary', text: summaryMatch[1].trim() });
      idx += 1;
      continue;
    }

    if (isDividerLine(trimmed)) {
      pushDivider();
      idx += 1;
      continue;
    }

    const headingMatch = trimmed.match(/^(#{1,6})\s+(.+)$/);
    if (headingMatch) {
      const levelRaw = headingMatch[1].length;
      const level: 1 | 2 | 3 = levelRaw === 1 ? 1 : levelRaw === 2 ? 2 : 3;
      blocks.push({ type: 'heading', level, text: headingMatch[2].trim() });
      idx += 1;
      continue;
    }

    if (trimmed.startsWith('>')) {
      const quoteLines: string[] = [];
      while (idx < lines.length && lines[idx].trim().startsWith('>')) {
        quoteLines.push(lines[idx].trim().replace(/^>\s?/, ''));
        idx += 1;
      }
      const joined = quoteLines.join(' ').trim();
      if (joined) blocks.push({ type: 'callout', text: joined });
      continue;
    }

    if (
      trimmed.startsWith('|') &&
      idx + 1 < lines.length &&
      isTableSeparatorRow(lines[idx + 1].trim())
    ) {
      const headers = splitTableRow(trimmed);
      idx += 2;
      const rows: string[][] = [];
      while (idx < lines.length && lines[idx].trim().startsWith('|')) {
        rows.push(splitTableRow(lines[idx].trim()));
        idx += 1;
      }
      blocks.push({ type: 'table', headers, rows });
      continue;
    }

    const listMatch = raw.match(/^(\s*)(?:[-*+]|\d+\.)\s+(.+)$/);
    if (listMatch) {
      const items: Array<{ text: string; indent: number }> = [];
      while (idx < lines.length) {
        const m = lines[idx].match(/^(\s*)(?:[-*+]|\d+\.)\s+(.+)$/);
        if (!m) break;
        const indent = m[1].length >= 2 ? 1 : 0;
        items.push({ text: m[2].trim(), indent });
        idx += 1;
      }
      blocks.push({ type: 'list', items });
      continue;
    }

    const paraLines: string[] = [];
    while (idx < lines.length) {
      const cur = lines[idx];
      const curTrim = cur.trim();
      if (
        !curTrim ||
        curTrim === '<details>' ||
        curTrim === '</details>' ||
        /^<summary>/i.test(curTrim) ||
        isDividerLine(curTrim) ||
        /^#{1,6}\s+/.test(curTrim) ||
        curTrim.startsWith('>') ||
        /^(\s*)(?:[-*+]|\d+\.)\s+/.test(cur) ||
        (curTrim.startsWith('|') &&
          idx + 1 < lines.length &&
          isTableSeparatorRow(lines[idx + 1].trim()))
      ) {
        break;
      }
      paraLines.push(curTrim);
      idx += 1;
    }
    const text = paraLines.join(' ').trim();
    if (text) blocks.push({ type: 'paragraph', text });
  }

  while (blocks.length > 0 && blocks[blocks.length - 1].type === 'divider') {
    blocks.pop();
  }
  return blocks;
}

const INLINE_PATTERN =
  /\[([^\]\n]+)\]\((https?:\/\/[^\s)]+)\)|`([^`\n]+)`|\*\*\*([^*\n]+)\*\*\*|\*\*([^*\n]+)\*\*|__([^_\n]+)__|\*([^*\n]+)\*|(https?:\/\/[^\s<>()]+)/g;

/** Parses bold, italic, inline code, and safe external links cleanly without raw markers. */
export function parseReleaseInlineTokens(raw: string): ReleaseInlineToken[] {
  const clean = decodeHtmlEntities(raw).replace(/<\/?(?:details|summary)>/gi, '');
  const tokens: ReleaseInlineToken[] = [];
  let lastIndex = 0;

  INLINE_PATTERN.lastIndex = 0;
  let match: RegExpExecArray | null;
  while ((match = INLINE_PATTERN.exec(clean)) !== null) {
    if (match.index > lastIndex) {
      const plain = stripOrphanDelimiters(clean.slice(lastIndex, match.index));
      if (plain) tokens.push({ kind: 'text', text: plain });
    }
    if (match[1] !== undefined && match[2] !== undefined) {
      tokens.push({
        kind: 'link',
        text: stripOrphanDelimiters(match[1]),
        href: match[2],
      });
    } else if (match[3] !== undefined) {
      tokens.push({ kind: 'code', text: match[3] });
    } else if (match[4] !== undefined || match[5] !== undefined || match[6] !== undefined) {
      const inner = match[4] ?? match[5] ?? match[6] ?? '';
      const sub = parseBoldInnerTokens(inner, 'bold');
      tokens.push(...sub);
    } else if (match[7] !== undefined) {
      const sub = parseBoldInnerTokens(match[7], 'italic');
      tokens.push(...sub);
    } else if (match[8] !== undefined) {
      const rawUrl = match[8];
      const url = rawUrl.replace(/[.,;:!?]+$/, '');
      const trailing = rawUrl.slice(url.length);
      if (url) tokens.push({ kind: 'link', text: url, href: url });
      if (trailing) tokens.push({ kind: 'text', text: trailing });
    }
    lastIndex = INLINE_PATTERN.lastIndex;
  }

  if (lastIndex < clean.length) {
    const tail = stripOrphanDelimiters(clean.slice(lastIndex));
    if (tail) tokens.push({ kind: 'text', text: tail });
  }

  return tokens;
}

const SUB_INLINE_PATTERN = /\[([^\]\n]+)\]\((https?:\/\/[^\s)]+)\)|`([^`\n]+)`/g;

function parseBoldInnerTokens(
  text: string,
  baseKind: 'bold' | 'italic'
): ReleaseInlineToken[] {
  const out: ReleaseInlineToken[] = [];
  let last = 0;
  SUB_INLINE_PATTERN.lastIndex = 0;
  let m: RegExpExecArray | null;
  while ((m = SUB_INLINE_PATTERN.exec(text)) !== null) {
    if (m.index > last) {
      out.push({ kind: baseKind, text: text.slice(last, m.index) });
    }
    if (m[1] !== undefined && m[2] !== undefined) {
      out.push({ kind: 'link', text: m[1], href: m[2] });
    } else if (m[3] !== undefined) {
      out.push({ kind: 'code', text: m[3] });
    }
    last = SUB_INLINE_PATTERN.lastIndex;
  }
  if (last < text.length) {
    out.push({ kind: baseKind, text: text.slice(last) });
  }
  return out;
}

function stripOrphanDelimiters(text: string): string {
  return text.replace(/\*{2,}/g, '').replace(/^#{1,6}\s+/, '');
}
