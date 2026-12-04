import type { DType, Endian, MapDef } from '../types/kivi.ts';
import type { Definitions } from './xdfParser.ts';

function detectDelimiter(content: string): string {
  const first = content.split(/\r?\n/).find((l) => l.trim().length > 0) ?? '';
  const counts: Array<[string, number]> = [
    ['\t', (first.match(/\t/g) ?? []).length],
    ['|', (first.match(/\|/g) ?? []).length],
    [';', (first.match(/;/g) ?? []).length],
    [',', (first.match(/,/g) ?? []).length],
  ];
  counts.sort((a, b) => b[1] - a[1]);
  return counts[0][1] > 0 ? counts[0][0] : ',';
}

function splitDelimitedRow(line: string, delim: string): string[] {
  const out: string[] = [];
  let cur = '';
  let inQuotes = false;
  for (let i = 0; i < line.length; i++) {
    const ch = line[i];
    if (ch === '"') {
      if (inQuotes && line[i + 1] === '"') {
        cur += '"';
        i += 1;
      } else {
        inQuotes = !inQuotes;
      }
    } else if (ch === delim && !inQuotes) {
      out.push(cur.trim());
      cur = '';
    } else {
      cur += ch;
    }
  }
  out.push(cur.trim());
  return out;
}

function parseNum(raw: string, forceHex = false): number | null {
  const s = raw.trim();
  if (!s) return null;
  if (s.startsWith('0x') || s.startsWith('0X') || s.startsWith('$') || forceHex) {
    const clean = s.replace(/^(0x|0X|\$)/, '');
    const n = Number.parseInt(clean, 16);
    return Number.isFinite(n) ? n : null;
  }
  const n = Number.parseInt(s, 10);
  return Number.isFinite(n) ? n : null;
}

function parseBool(raw: string): boolean {
  return /^(1|true|yes|on|y)$/i.test(raw.trim());
}

function toDType(bits: number, signed: boolean, isFloat: boolean): DType {
  if (isFloat && bits === 32) return 'f32';
  if (bits === 16) return signed ? 'i16' : 'u16';
  if (bits === 32) return signed ? 'i32' : 'u32';
  return signed ? 'i8' : 'u8';
}

function buildColMap(headers: string[]): Record<string, number> {
  const map: Record<string, number> = {};
  headers.forEach((h, idx) => {
    const k = h.trim().toLowerCase();
    if (k) map[k] = idx;
  });
  return map;
}

function col(cols: string[], map: Record<string, number>, key: string): string {
  const idx = map[key.toLowerCase()];
  return idx !== undefined ? (cols[idx] ?? '').trim() : '';
}

function colAny(cols: string[], map: Record<string, number>, ...keys: string[]): string {
  for (const key of keys) {
    const v = col(cols, map, key);
    if (v) return v;
  }
  return '';
}

function parseAxis(
  cols: string[],
  map: Record<string, number>,
  prefix: 'X' | 'Y',
  defaultLen: number
) {
  const addrHex = parseNum(col(cols, map, `${prefix}OffsetHex`), true);
  const addrInt = parseNum(col(cols, map, `${prefix}OffsetInt`));
  const address = addrHex ?? addrInt;
  const unit = col(cols, map, `${prefix}Units`);
  const eq = col(cols, map, `${prefix}Equation`) || 'X';
  if (address === null && !unit && eq === 'X') return undefined;

  const bits = parseNum(colAny(cols, map, `${prefix}SizeInBits`, `${prefix}Size`)) || 8;
  const signed = parseBool(col(cols, map, `${prefix}Signed`));
  const isFloat = parseBool(col(cols, map, `${prefix}FloatingPt`));
  const endian: Endian = parseBool(col(cols, map, `${prefix}LSBFirst`)) ? 'little' : 'big';
  const decimals = Math.max(
    0,
    Math.min(8, parseNum(colAny(cols, map, `${prefix}Precision`, `${prefix}SigDig`)) ?? 2)
  );
  const dtype = toDType(bits, signed, isFloat);
  const validAddr = address !== null && address > 0;
  return {
    address: Math.max(0, address ?? 0),
    length: Math.max(1, defaultLen),
    dtype,
    endian,
    scaling: { equation: eq, unit, decimals },
    values: [] as number[],
    source: validAddr ? ('internal_pure' as const) : ('external' as const),
    provenance: validAddr ? ('rom_backed' as const) : ('missing' as const),
  };
}

export function parseDelimitedXdfTs(content: string, delimiter?: string): Definitions {
  const delim = delimiter || detectDelimiter(content);
  const functions: NonNullable<Definitions['functions']> = [];
  const defs: Definitions = {
    maps: [],
    constants: [],
    flags: [],
    patches: [],
    checksums: [],
    functions,
  };
  let colMap: Record<string, number> | null = null;

  for (const rawLine of content.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line || line.startsWith('#') || line.startsWith('//')) continue;
    const cols = splitDelimitedRow(line, delim);
    if (cols.length === 0) continue;

    if (!colMap) {
      if (cols.some((c) => /^(objtype|name)$/i.test(c))) {
        colMap = buildColMap(cols);
        continue;
      }
      throw new Error("CSV XDF missing header row with 'ObjType' or 'Name'");
    }

    const objRaw = col(cols, colMap, 'ObjType');
    if (
      objRaw === '0' &&
      cols.some((c) => /^(name|title|objtype)$/i.test(c) || /offset/i.test(c))
    ) {
      colMap = buildColMap(cols);
      continue;
    }

    const objType = parseNum(objRaw) ?? 5;
    const isScalar = objType === 5;
    const name =
      colAny(cols, colMap, 'Name', 'Title') ||
      `Param_${defs.maps.length + defs.constants.length + defs.flags.length + 1}`;
    const description = col(cols, colMap, 'Description');
    const category = col(cols, colMap, 'Category') || 'Imported CSV';
    const address =
      parseNum(
        isScalar ? colAny(cols, colMap, 'ZOffsetHex', 'XOffsetHex') : col(cols, colMap, 'ZOffsetHex'),
        true
      ) ??
      parseNum(
        isScalar ? colAny(cols, colMap, 'ZOffsetInt', 'XOffsetInt') : col(cols, colMap, 'ZOffsetInt')
      ) ??
      0;
    const bits =
      parseNum(
        isScalar
          ? colAny(cols, colMap, 'ZSizeInBits', 'ZSize', 'XSizeInBits', 'XSize')
          : colAny(cols, colMap, 'ZSizeInBits', 'ZSize')
      ) || 8;
    const signed = parseBool(
      isScalar ? colAny(cols, colMap, 'ZSigned', 'XSigned') : col(cols, colMap, 'ZSigned')
    );
    const isFloat = parseBool(
      isScalar
        ? colAny(cols, colMap, 'ZFloatingPt', 'XFloatingPt')
        : col(cols, colMap, 'ZFloatingPt')
    );
    const endian: Endian = parseBool(
      isScalar ? colAny(cols, colMap, 'ZLSBFirst', 'XLSBFirst') : col(cols, colMap, 'ZLSBFirst')
    )
      ? 'little'
      : 'big';
    const eq =
      (isScalar ? colAny(cols, colMap, 'ZEquation', 'XEquation') : col(cols, colMap, 'ZEquation')) ||
      'X';
    const unit = isScalar
      ? colAny(cols, colMap, 'ZUnits', 'XUnits')
      : col(cols, colMap, 'ZUnits');
    const decimals = Math.max(
      0,
      Math.min(
        8,
        parseNum(
          isScalar
            ? colAny(cols, colMap, 'ZPrecision', 'ZSigDig', 'XPrecision', 'XSigDig')
            : colAny(cols, colMap, 'ZPrecision', 'ZSigDig')
        ) ?? 2
      )
    );
    const dtype = toDType(bits, signed, isFloat);

    if (objType === 5) {
      defs.constants.push({
        id: `csv-const-${defs.constants.length + 1}`,
        name,
        category,
        address,
        dtype,
        endian,
        scaling: { equation: eq, unit, decimals },
        description,
      });
    } else if (objType === 6) {
      const bitMaskRaw = parseNum(colAny(cols, colMap, 'BitMask', 'BitMaskHex'), true);
      const bitNumRaw = parseNum(col(cols, colMap, 'BitNumber'));
      const bitMask =
        bitMaskRaw ??
        parseNum(col(cols, colMap, 'BitMaskInt')) ??
        (bitNumRaw !== null && bitNumRaw >= 0 && bitNumRaw < 32 ? 1 << bitNumRaw : 1);
      defs.flags.push({
        id: `csv-flag-${defs.flags.length + 1}`,
        name,
        category,
        address,
        dtype,
        mask: bitMask,
        endian,
      });
    } else if (objType === 8) {
      const len = Math.max(1, parseNum(colAny(cols, colMap, 'ColCount', 'ZCols')) ?? 1);
      const xAxis = parseAxis(cols, colMap, 'X', len) ?? {
        address,
        length: len,
        dtype,
        endian,
        scaling: { equation: eq, unit, decimals },
        values: [],
        source: address > 0 ? ('internal_pure' as const) : ('external' as const),
        provenance: address > 0 ? ('rom_backed' as const) : ('missing' as const),
      };
      const yAxis = parseAxis(cols, colMap, 'Y', len) ?? {
        address: 0,
        length: len,
        dtype,
        endian,
        scaling: { equation: 'X', unit: '', decimals: 2 },
        values: [],
        source: 'external' as const,
        provenance: 'missing' as const,
      };
      functions.push({
        id: `csv-fn-${functions.length + 1}`,
        unique_id: `0xF${(functions.length + 1).toString(16)}`,
        name,
        category,
        x_axis: xAxis,
        y_axis: yAxis,
        description,
      });
    } else if (objType === 7) {
      const rows = Math.max(1, parseNum(colAny(cols, colMap, 'RowCount', 'ZRows')) ?? 1);
      const colsCount = Math.max(1, parseNum(colAny(cols, colMap, 'ColCount', 'ZCols')) ?? 1);
      const mapDef: MapDef = {
        id: `csv-map-${defs.maps.length + 1}`,
        name,
        category,
        address,
        rows,
        cols: colsCount,
        dtype,
        endian,
        scaling: { equation: eq, unit, decimals },
        x_axis: parseAxis(cols, colMap, 'X', colsCount),
        y_axis: parseAxis(cols, colMap, 'Y', rows),
        description,
        kind: 'table',
      };
      defs.maps.push(mapDef);
    }
  }

  return defs;
}
