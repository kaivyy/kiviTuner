import type { DiffRegion, MapDef } from '../../types/kivi.ts';

type SearchNode =
  | { type: 'term'; value: string }
  | { type: 'not'; child: SearchNode }
  | { type: 'and'; left: SearchNode; right: SearchNode }
  | { type: 'or'; left: SearchNode; right: SearchNode };

interface SearchToken {
  kind: 'lparen' | 'rparen' | 'and' | 'or' | 'not' | 'term';
  value: string;
}

function tokenizeSearchQuery(query: string): SearchToken[] {
  const tokens: SearchToken[] = [];
  let i = 0;
  const n = query.length;
  while (i < n) {
    const ch = query[i];
    if (/\s/.test(ch)) {
      i += 1;
      continue;
    }
    if (ch === '(') {
      tokens.push({ kind: 'lparen', value: '(' });
      i += 1;
      continue;
    }
    if (ch === ')') {
      tokens.push({ kind: 'rparen', value: ')' });
      i += 1;
      continue;
    }
    if (ch === '-' && i + 1 < n && !/\s/.test(query[i + 1])) {
      tokens.push({ kind: 'not', value: '-' });
      i += 1;
      continue;
    }
    if (ch === '"' || ch === "'") {
      const quote = ch;
      i += 1;
      let buf = '';
      while (i < n && query[i] !== quote) {
        buf += query[i];
        i += 1;
      }
      if (i < n && query[i] === quote) i += 1;
      if (buf.length > 0) tokens.push({ kind: 'term', value: buf });
      continue;
    }
    let word = '';
    while (i < n && !/[\s()]/.test(query[i])) {
      word += query[i];
      i += 1;
    }
    if (word === 'AND' || word === '&&') {
      tokens.push({ kind: 'and', value: word });
    } else if (word === 'OR' || word === '||') {
      tokens.push({ kind: 'or', value: word });
    } else if (word === 'NOT' || word === '!') {
      tokens.push({ kind: 'not', value: word });
    } else if (word.length > 0) {
      tokens.push({ kind: 'term', value: word });
    }
  }
  return tokens;
}

class SearchParser {
  private pos = 0;
  private readonly tokens: SearchToken[];

  constructor(tokens: SearchToken[]) {
    this.tokens = tokens;
  }

  private peek(): SearchToken | undefined {
    return this.tokens[this.pos];
  }

  private next(): SearchToken | undefined {
    return this.tokens[this.pos++];
  }

  parse(): SearchNode | null {
    if (this.tokens.length === 0) return null;
    return this.parseOr();
  }

  private parseOr(): SearchNode | null {
    let left = this.parseAnd();
    if (!left) return null;
    while (this.peek()?.kind === 'or') {
      this.next();
      const right = this.parseAnd();
      if (!right) break;
      left = { type: 'or', left, right };
    }
    return left;
  }

  private parseAnd(): SearchNode | null {
    let left = this.parseUnary();
    if (!left) return null;
    while (true) {
      const p = this.peek();
      if (!p || p.kind === 'rparen' || p.kind === 'or') break;
      if (p.kind === 'and') this.next();
      const right = this.parseUnary();
      if (!right) break;
      left = { type: 'and', left, right };
    }
    return left;
  }

  private parseUnary(): SearchNode | null {
    if (this.peek()?.kind === 'not') {
      this.next();
      const child = this.parseUnary();
      return child ? { type: 'not', child } : null;
    }
    return this.parsePrimary();
  }

  private parsePrimary(): SearchNode | null {
    const t = this.peek();
    if (!t) return null;
    if (t.kind === 'lparen') {
      this.next();
      const inner = this.parseOr();
      if (this.peek()?.kind === 'rparen') this.next();
      return inner;
    }
    if (t.kind === 'term') {
      this.next();
      return { type: 'term', value: t.value };
    }
    // Recover gracefully on stray operator tokens
    this.next();
    return this.parsePrimary();
  }
}

export interface SearchableItem {
  name: string;
  category?: string;
  description?: string;
  address?: number;
  kind?: string;
  unit?: string;
  uniqueId?: string;
  source?: string;
  status?: string;
}

function evalNode(node: SearchNode, item: SearchableItem, haystackLower: string): boolean {
  switch (node.type) {
    case 'not':
      return !evalNode(node.child, item, haystackLower);
    case 'and':
      return evalNode(node.left, item, haystackLower) && evalNode(node.right, item, haystackLower);
    case 'or':
      return evalNode(node.left, item, haystackLower) || evalNode(node.right, item, haystackLower);
    case 'term': {
      const raw = node.value;
      const lower = raw.toLowerCase();
      const colonIdx = lower.indexOf(':');
      if (colonIdx > 0) {
        const prefix = lower.slice(0, colonIdx);
        const val = lower.slice(colonIdx + 1);
        if (prefix === 'cat' || prefix === 'category') {
          return (item.category ?? '').toLowerCase().includes(val);
        }
        if (prefix === 'kind' || prefix === 'type') {
          return (item.kind ?? '').toLowerCase().includes(val);
        }
        if (prefix === 'unit') {
          return (item.unit ?? '').toLowerCase().includes(val);
        }
        if (prefix === 'addr' || prefix === 'address') {
          if (item.address === undefined) return false;
          const rawHex = item.address.toString(16).toLowerCase();
          return `0x${rawHex}`.includes(val) || `0x${rawHex.padStart(6, '0')}`.includes(val);
        }
        if (prefix === 'source' || prefix === 'src') {
          return (item.source ?? '').toLowerCase().includes(val);
        }
        if (prefix === 'status' || prefix === 'state') {
          return (item.status ?? '').toLowerCase().includes(val);
        }
      }
      return haystackLower.includes(lower);
    }
  }
}

interface CachedMapSearchEntry {
  item: SearchableItem;
  haystackLower: string;
}

const mapSearchCache = new WeakMap<MapDef, CachedMapSearchEntry>();

function buildHaystackLower(item: SearchableItem): string {
  const addrHex =
    item.address !== undefined
      ? `0x${item.address.toString(16)} 0x${item.address.toString(16).padStart(6, '0')}`
      : '';
  return [
    item.name,
    item.category ?? '',
    item.description ?? '',
    addrHex,
    item.unit ?? '',
    item.kind ?? '',
    item.uniqueId ?? '',
    item.source ?? '',
    item.status ?? '',
  ]
    .join(' ')
    .toLowerCase();
}

export function getCachedMapSearchEntry(m: MapDef): CachedMapSearchEntry {
  const hit = mapSearchCache.get(m);
  if (hit) return hit;
  const item = mapToSearchableItem(m);
  const entry = { item, haystackLower: buildHaystackLower(item) };
  mapSearchCache.set(m, entry);
  return entry;
}

export function buildSearchPredicate(query: string): (item: SearchableItem) => boolean {
  const trimmed = query.trim();
  if (!trimmed) return () => true;
  const ast = new SearchParser(tokenizeSearchQuery(trimmed)).parse();
  if (!ast) return () => true;

  // Fast path: plain single-term substring query avoids recursive AST evaluation per row.
  if (ast.type === 'term' && !ast.value.includes(':')) {
    const needle = ast.value.toLowerCase();
    return (item: SearchableItem) => buildHaystackLower(item).includes(needle);
  }

  return (item: SearchableItem) => evalNode(ast, item, buildHaystackLower(item));
}

/** Fast cached search predicate directly evaluating pre-normalized MapDef haystacks. */
export function buildMapDefSearchPredicate(
  query: string,
  mode: 'simple' | 'advanced' = 'advanced'
): (map: MapDef) => boolean {
  const trimmed = query.trim();
  if (!trimmed) return () => true;
  if (mode === 'simple') {
    const terms = trimmed.toLowerCase().split(/\s+/).filter(Boolean);
    return (map: MapDef) => {
      const { haystackLower } = getCachedMapSearchEntry(map);
      return terms.every((term) => haystackLower.includes(term));
    };
  }
  const ast = new SearchParser(tokenizeSearchQuery(trimmed)).parse();
  if (!ast) return () => true;

  if (ast.type === 'term' && !ast.value.includes(':')) {
    const needle = ast.value.toLowerCase();
    return (map: MapDef) => getCachedMapSearchEntry(map).haystackLower.includes(needle);
  }

  return (map: MapDef) => {
    const cached = getCachedMapSearchEntry(map);
    return evalNode(ast, cached.item, cached.haystackLower);
  };
}

export function mapToSearchableItem(m: MapDef): SearchableItem {
  const rows = Math.max(1, m.rows ?? 1);
  const cols = Math.max(1, m.cols ?? 1);
  const geomKind = rows === 1 && cols === 1 ? '1x1 scalar' : rows === 1 || cols === 1 ? '1d' : '2d';
  const kindTokens = Array.from(new Set([geomKind, m.kind].filter(Boolean))).join(' ');
  const sourceFormats = (m.source_records ?? []).map((s) => s.source_format);
  const origin = m.origin ?? 'definition';
  const sourceAliases: string[] = [];
  if (origin === 'definition') sourceAliases.push('defs');
  if (
    origin === 'blind_v3' ||
    origin === 'blind_scan' ||
    origin === 'blind_draft' ||
    origin === 'zero_xdf'
  ) {
    sourceAliases.push('blind');
  }
  const sourceTokens = Array.from(
    new Set([origin, ...sourceAliases, ...sourceFormats].filter(Boolean))
  ).join(' ');
  const statusTokens: string[] = [];
  if (
    origin === 'blind_v3' ||
    origin === 'blind_scan' ||
    origin === 'blind_draft' ||
    origin === 'zero_xdf'
  ) {
    statusTokens.push('blind_draft', 'draft');
  }
  const hasConflict = (m.conflict_records ?? []).some((c) => !c.resolved);
  if (hasConflict) statusTokens.push('conflict');
  if (m.verification_stamp?.stale) statusTokens.push('stale');
  if (m.verification_stamp?.status) statusTokens.push(m.verification_stamp.status);
  if (
    m.verification_stamp &&
    !m.verification_stamp.stale &&
    !hasConflict &&
    m.verification_stamp.status !== 'axis_invalid' &&
    m.verification_stamp.status !== 'out_of_range'
  ) {
    statusTokens.push('verified');
  }
  if (m.read_only) statusTokens.push('readonly');

  return {
    name: m.name,
    category: m.category,
    description: m.description,
    address: m.address,
    kind: kindTokens,
    unit: m.scaling?.unit,
    uniqueId: m.unique_id ?? undefined,
    source: sourceTokens,
    status: statusTokens.join(' '),
  };
}

export function diffRegionToSearchableItem(region: DiffRegion): SearchableItem {
  const kind =
    region.classification.type === 'Table2D'
      ? '2d'
      : region.classification.type === 'Axis1D'
        ? '1d'
        : region.classification.type === 'Scalar'
          ? 'scalar'
          : 'raw';
  return {
    name: `Region ${region.id} 0x${region.start_addr.toString(16)}`,
    category: region.classification.type,
    kind,
    description: `${region.byte_len}B ${region.changed_byte_count} changed delta ${region.max_abs_delta}`,
    address: region.start_addr,
  };
}
