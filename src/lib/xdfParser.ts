import type {
  ConstantDef,
  Definitions,
  FlagDef,
  MathVarDef,
  PatchDef,
  PatchEntryDef,
  ValueLookupTableDef,
  XdfChecksumDef,
} from '../types/kivi.ts';
import {
  applyBaseOffset,
  checkEncryptedXdfBytes,
  createAxisDraft,
  decodeHexBytes,
  decodeXmlEntities,
  MAX_AXIS_POINTS,
  normalizeChecksumByteOrBitSizeStrict,
  normalizeChecksumExactBits,
  normalizeUniqueId,
  parseAttributes,
  parseFloatOpt,
  parseIntXdf,
  parsePatchOp,
  parseUsizeXdf,
  recordAxisKiviMeta,
  type AxisDraft,
  type XdfWorkspacePayload,
} from './xdf/xdfHelpers.ts';
import {
  pushFinalizedChecksum,
  pushFinalizedConst,
  pushFinalizedFlag,
  pushFinalizedFunction,
  pushFinalizedPatch,
  pushFinalizedTable,
  type ChecksumDraft,
  type ChecksumRegionDraft,
  type ConstDraft,
  type FlagDraft,
  type FuncDraft,
  type LookupDraft,
  type MergeDraft,
  type PatchDraft,
  type SyncGroupDraft,
  type TableDraft,
} from './xdf/xdfFinalizers.ts';
import {
  isLegacyXdfV111,
  parseLegacyXdfV111,
} from './xdf/xdfLegacyV111.ts';
import {
  definitionsToWorkspaceMaps,
  findSyncGroupPeersTs,
  hydrateMapsAxesFromRom,
  resolveLinkedAxes,
  resolveLookupTableForMap,
  resolveWritableSyncPeers,
} from './xdf/xdfHydrate.ts';

export type {
  ConstantDef,
  Definitions,
  FlagDef,
  PatchDef,
  PatchEntryDef,
  XdfChecksumDef,
  XdfWorkspacePayload,
};
export {
  MAX_TABLE_CELLS,
  MAX_AXIS_POINTS,
  MAX_LINK_DEPTH,
} from './xdf/xdfHelpers.ts';
export { checkEncryptedXdfBytes } from './xdf/xdfHelpers.ts';
export {
  hydrateMapsAxesFromRom,
  definitionsToWorkspaceMaps,
  findSyncGroupPeersTs,
  resolveLookupTableForMap,
  resolveWritableSyncPeers,
};

export function decodeXdfBytes(bytes: Uint8Array): string {
  if (bytes.length >= 3 && bytes[0] === 0xef && bytes[1] === 0xbb && bytes[2] === 0xbf) {
    return decodeXdfBytes(bytes.subarray(3));
  }
  if (bytes.length >= 2 && bytes[0] === 0xff && bytes[1] === 0xfe) {
    return new TextDecoder('utf-16le', { fatal: false }).decode(bytes.subarray(2));
  }
  if (bytes.length >= 2 && bytes[0] === 0xfe && bytes[1] === 0xff) {
    return new TextDecoder('utf-16be', { fatal: false }).decode(bytes.subarray(2));
  }
  try {
    return new TextDecoder('utf-8', { fatal: true }).decode(bytes);
  } catch {
    return new TextDecoder('windows-1252', { fatal: false }).decode(bytes);
  }
}

export function parseXdfBytesFull(bytes: Uint8Array): Definitions {
  checkEncryptedXdfBytes(bytes);
  const text = decodeXdfBytes(bytes);
  return parseXdfFull(text);
}

function findXmlTagEnd(src: string, fromIdx: number): number {
  let quote: '"' | "'" | null = null;
  for (let j = fromIdx; j < src.length; j++) {
    const ch = src[j];
    if (quote !== null) {
      if (ch === quote) quote = null;
      continue;
    }
    if (ch === '"' || ch === "'") {
      quote = ch;
    } else if (ch === '>') {
      return j;
    }
  }
  return -1;
}

export function parseXdfFull(xmlContent: string): Definitions {
  const clean = xmlContent.replace(/^\uFEFF/, '');
  const trimmedClean = clean.trimStart();
  const firstCode = trimmedClean.charCodeAt(0);
  if (clean.charCodeAt(0) === 0x05 || firstCode === 0x05) {
    throw new Error(
      'Encrypted XDF file: this XDF uses protected binary encoding (header 05 22 97 00) and cannot be imported without decryption'
    );
  }
  if (isLegacyXdfV111(trimmedClean)) {
    return parseLegacyXdfV111(clean);
  }

  const headerCategories = new Map<number, string>();
  const defs: Definitions = {
    maps: [],
    constants: [],
    flags: [],
    patches: [],
    checksums: [],
    functions: [],
    header: {
      title: '',
      description: '',
      author: '',
      base_offset: 0,
      base_subtract: false,
    },
    lookup_tables: [],
    sync_groups: [],
    includes: [],
    include_overrides: [],
    merges: [],
  };

  let baseOffset = 0;
  let baseSubtract = 0;
  let inXdfHeader = false;
  let defaultBits = 8;

  let currentTable: TableDraft | null = null;
  let currentFunc: FuncDraft | null = null;
  let currentAxis: AxisDraft | null = null;
  let currentConst: ConstDraft | null = null;
  let currentFlag: FlagDraft | null = null;
  let currentPatch: PatchDraft | null = null;
  let currentChecksum: ChecksumDraft | null = null;
  let currentLookup: LookupDraft | null = null;
  let currentSyncGroup: SyncGroupDraft | null = null;
  let currentMerge: MergeDraft | null = null;
  let currentLabel: { idx: number; val: string } | null = null;
  let inTableMath = false;
  let textTarget: string | null = null;
  const openTags: string[] = [];

  const clearAxisScopedState = () => {
    currentAxis = null;
    currentLabel = null;
    inTableMath = false;
    textTarget = null;
  };

  const hasOpenItem = () =>
    currentTable !== null ||
    currentFunc !== null ||
    currentConst !== null ||
    currentFlag !== null ||
    currentPatch !== null ||
    currentChecksum !== null;

  const pushCategoryMem = (isMem: boolean, attrs: Record<string, string>) => {
    const level = isMem ? (parseUsizeXdf(attrs.INDEX ?? '0') ?? 0) : 0;
    const rawCat = isMem
      ? parseUsizeXdf(attrs.CATEGORY ?? attrs.INDEX ?? '')
      : parseUsizeXdf(attrs.INDEX ?? attrs.CATEGORY ?? '');
    if (rawCat === null) return;
    const lookupIdx = isMem
      ? !headerCategories.has(0) && headerCategories.has(rawCat)
        ? rawCat
        : rawCat > 0
          ? rawCat - 1
          : 0
      : rawCat;
    const catName = headerCategories.get(lookupIdx);
    if (!catName) return;
    if (currentTable) currentTable.catMems.push({ level, name: catName });
    else if (currentFunc) currentFunc.catMems.push({ level, name: catName });
    else if (currentConst) currentConst.catMems.push({ level, name: catName });
    else if (currentFlag) currentFlag.catMems.push({ level, name: catName });
    else if (currentPatch) currentPatch.catMems.push({ level, name: catName });
  };

  const handleEmbedded = (attrs: Record<string, string>) => {
    const rawAddr = attrs.MMEDADDRESS ?? attrs.ADDRESS;
    const addressExplicit = rawAddr !== undefined;
    const address = parseUsizeXdf(rawAddr ?? '0') ?? 0;
    const rawRows = attrs.MMEDROWCOUNT ?? attrs.ROWCOUNT;
    const rawCols = attrs.MMEDCOLCOUNT ?? attrs.COLCOUNT;
    const rowsExplicit = rawRows !== undefined;
    const colsExplicit = rawCols !== undefined;
    const rows = parseUsizeXdf(rawRows ?? '1') ?? 1;
    const cols = parseUsizeXdf(rawCols ?? '1') ?? 1;
    const rawBits = attrs.MMEDELEMENTSIZEBITS ?? attrs.DATASIZEINBITS ?? attrs.SIZEBITS;
    const bits = rawBits !== undefined ? (parseUsizeXdf(rawBits) ?? defaultBits) : defaultBits;
    const flags =
      parseUsizeXdf(attrs.MMEDTYPEFLAGS ?? attrs.TYPEFLAGS ?? attrs.FLAGS ?? '0') ?? 0;
    const majorStrideBits = parseIntXdf(attrs.MMEDMAJORSTRIDEBITS ?? '0') ?? 0;
    const minorStrideBits = parseIntXdf(attrs.MMEDMINORSTRIDEBITS ?? '0') ?? 0;

    if (currentAxis) {
      currentAxis.address = address;
      currentAxis.addressExplicit = addressExplicit;
      currentAxis.rows = rows;
      currentAxis.cols = cols;
      currentAxis.rowsExplicit = rowsExplicit;
      currentAxis.colsExplicit = colsExplicit;
      currentAxis.bits = bits;
      currentAxis.flags = flags;
      currentAxis.majorStrideBits = majorStrideBits;
      currentAxis.minorStrideBits = minorStrideBits;
      currentAxis.hasEmbeddedData = true;
    } else if (currentConst) {
      currentConst.address = address;
      currentConst.bits = bits;
      currentConst.flags = flags;
    } else if (currentFlag) {
      currentFlag.address = address;
      currentFlag.bits = bits;
      currentFlag.flags = flags;
      if (attrs.MASK !== undefined) {
        currentFlag.mask = parseUsizeXdf(attrs.MASK) ?? 1;
      }
    }
  };

  const handleMath = (attrs: Record<string, string>) => {
    const equation = (attrs.EQUATION ?? '').trim();
    if (!equation) return;
    const rowOpt = attrs.ROW !== undefined ? parseUsizeXdf(attrs.ROW) : null;
    const colOpt = attrs.COL !== undefined ? parseUsizeXdf(attrs.COL) : null;
    if ((rowOpt !== null || colOpt !== null) && currentTable) {
      currentTable.cellEquations.push({
        row: rowOpt !== null ? Math.max(0, rowOpt - 1) : null,
        col: colOpt !== null ? Math.max(0, colOpt - 1) : null,
        equation,
      });
      return;
    }
    if (currentAxis) currentAxis.equation = equation;
    else if (currentConst) currentConst.equation = equation;
    else if (currentTable) currentTable.equation = equation;
  };

  const handleVar = (attrs: Record<string, string>) => {
    if (!inTableMath) return;
    const id = (attrs.ID ?? '').trim().toUpperCase();
    if (!id || id === 'X') return;
    const kind = (attrs.TYPE ?? 'this').trim().toLowerCase();
    const rawAddr = attrs.ADDRESS ?? attrs.MMEDADDRESS;
    const address =
      rawAddr !== undefined
        ? applyBaseOffset(parseUsizeXdf(rawAddr) ?? 0, baseOffset, baseSubtract)
        : null;
    const sizeBits = Math.max(
      8,
      Math.min(
        32,
        parseUsizeXdf(
          attrs.SIZEINBITS ?? attrs.SIZEBITS ?? attrs.DATASIZEINBITS ?? attrs.MMEDELEMENTSIZEBITS ?? '8'
        ) ?? 8
      )
    );
    const flags = parseUsizeXdf(attrs.FLAGS ?? attrs.MMEDTYPEFLAGS ?? '0') ?? 0;
    const linkNorm = normalizeUniqueId(attrs.LINKOBJID ?? attrs.LINKID ?? '');
    const mathVar: MathVarDef = {
      id,
      kind,
      address,
      size_bits: sizeBits,
      flags,
      link_id: linkNorm || null,
    };
    const targetList =
      currentAxis && currentAxis.id.toLowerCase() !== 'z'
        ? currentAxis.mathVars
        : currentConst
          ? currentConst.mathVars
          : currentTable
            ? currentTable.mathVars
            : currentAxis?.mathVars;
    if (targetList && !targetList.some((v) => v.id === id)) {
      targetList.push(mathVar);
    }
  };

  const handleText = (rawText: string) => {
    const text = decodeXmlEntities(rawText).trim();
    if (currentLabel) {
      if (!currentLabel.val && text) currentLabel.val = text;
      return;
    }
    if (!textTarget || !text) return;
    switch (textTarget) {
      case 'BASEOFFSET': {
        const v = parseIntXdf(text);
        if (v !== null) {
          baseOffset = v;
          if (defs.header) defs.header.base_offset = v;
        }
        break;
      }
      case 'FILEVERSION':
        if (inXdfHeader && defs.header && text.trim()) defs.header.file_version = text.trim();
        break;
      case 'DEFGUID':
        if (inXdfHeader && defs.header && text.trim()) defs.header.def_guid = text.trim();
        break;
      case 'OPENPASSWORD':
        if (inXdfHeader && defs.header && text.trim()) defs.header.has_open_password = true;
        break;
      case 'MODIFYPASSWORD':
        if (inXdfHeader && defs.header && text.trim()) defs.header.has_modify_password = true;
        break;
      case 'TITLE':
        if (currentLookup) currentLookup.title += text;
        else if (currentTable) currentTable.title += text;
        else if (currentFunc) currentFunc.title += text;
        else if (currentConst) currentConst.title += text;
        else if (currentFlag) currentFlag.title += text;
        else if (currentPatch) currentPatch.title += text;
        else if (currentChecksum) currentChecksum.title += text;
        else if (inXdfHeader && defs.header) defs.header.title = (defs.header.title ?? '') + text;
        break;
      case 'DEFTITLE':
        if (inXdfHeader && defs.header) defs.header.title = (defs.header.title ?? '') + text;
        break;
      case 'AUTHOR':
        if (inXdfHeader && defs.header) defs.header.author = (defs.header.author ?? '') + text;
        break;
      case 'CATEGORY':
        if (currentTable) currentTable.category = text;
        else if (currentFunc) currentFunc.category = text;
        else if (currentConst) currentConst.category = text;
        else if (currentFlag) currentFlag.category = text;
        else if (currentPatch) currentPatch.category = text;
        break;
      case 'DESCRIPTION':
        if (currentSyncGroup) currentSyncGroup.description += text;
        else if (currentPatch) currentPatch.description += text;
        else if (currentFunc) currentFunc.description += text;
        else if (currentConst) currentConst.description += text;
        else if (currentTable) currentTable.description += text;
        else if (inXdfHeader && defs.header) defs.header.description = (defs.header.description ?? '') + text;
        break;
      case 'UNITS':
        if (currentAxis) currentAxis.unit += text;
        else if (currentConst) currentConst.unit += text;
        break;
      case 'DECIMALPL': {
        const d = Math.min(10, parseUsizeXdf(text) ?? 2);
        if (currentAxis) currentAxis.decimals = d;
        else if (currentConst) currentConst.decimals = d;
        break;
      }
      case 'INDEXCOUNT':
        if (currentAxis) {
          const cnt = Math.min(MAX_AXIS_POINTS, parseUsizeXdf(text) ?? 1);
          currentAxis.indexcount = cnt;
          if (currentAxis.cols <= 1 && currentAxis.rows <= 1) currentAxis.cols = cnt;
        }
        break;
      case 'OUTPUTTYPE':
        if (currentAxis) currentAxis.outputType = Math.min(255, parseUsizeXdf(text) ?? 1);
        else if (currentConst) currentConst.outputType = Math.min(255, parseUsizeXdf(text) ?? 1);
        break;
      case 'MIN':
        if (currentAxis) currentAxis.minVal = parseFloatOpt(text);
        else if (currentConst) currentConst.minVal = parseFloatOpt(text);
        break;
      case 'MAX':
        if (currentAxis) currentAxis.maxVal = parseFloatOpt(text);
        else if (currentConst) currentConst.maxVal = parseFloatOpt(text);
        break;
      case 'FINESTEP':
        if (currentAxis) currentAxis.fineStep = parseFloatOpt(text);
        else if (currentConst) currentConst.fineStep = parseFloatOpt(text);
        break;
      case 'COARSESTEP':
        if (currentAxis) currentAxis.coarseStep = parseFloatOpt(text);
        else if (currentConst) currentConst.coarseStep = parseFloatOpt(text);
        break;
      case 'DATATYPE':
        if (currentAxis) currentAxis.dataType = parseUsizeXdf(text);
        else if (currentConst) currentConst.dataType = parseUsizeXdf(text);
        break;
      case 'UNITTYPE':
        if (currentAxis) currentAxis.unitType = parseUsizeXdf(text);
        else if (currentConst) currentConst.unitType = parseUsizeXdf(text);
        break;
      case 'BASEFLAGS': {
        const bf = parseUsizeXdf(text) ?? 0;
        if (currentAxis) currentAxis.baseFlags = bf;
        else if (currentTable) currentTable.baseFlags = bf;
        else if (currentFunc) currentFunc.baseFlags = bf;
        else if (currentConst) currentConst.baseFlags = bf;
        else if (currentFlag) currentFlag.baseFlags = bf;
        else if (currentPatch) currentPatch.baseFlags = bf;
        break;
      }
      case 'VISLEVEL': {
        const vl = Math.min(255, parseUsizeXdf(text) ?? 0);
        if (currentAxis) currentAxis.visLevel = vl;
        else if (currentTable) currentTable.visLevel = vl;
        else if (currentFunc) currentFunc.visLevel = vl;
        else if (currentConst) currentConst.visLevel = vl;
        else if (currentFlag) currentFlag.visLevel = vl;
        else if (currentPatch) currentPatch.visLevel = vl;
        break;
      }
      case 'MASK':
        if (currentFlag) currentFlag.mask = parseUsizeXdf(text) ?? 1;
        break;
      case 'DATASTART':
        if (currentChecksum?.activeRegion) {
          currentChecksum.activeRegion.startAddress = parseUsizeXdf(text) ?? 0;
        }
        break;
      case 'DATAEND':
        if (currentChecksum?.activeRegion) {
          currentChecksum.activeRegion.endAddress = parseUsizeXdf(text) ?? 0;
        }
        break;
      case 'STOREADDRESS':
        if (currentChecksum?.activeRegion) {
          currentChecksum.activeRegion.storeAddress = parseUsizeXdf(text) ?? 0;
        }
        break;
      case 'DATASIZE':
        if (currentChecksum?.activeRegion) {
          const parsed = parseUsizeXdf(text);
          const bits = parsed !== null ? normalizeChecksumByteOrBitSizeStrict(parsed) : null;
          if (bits !== null) {
            currentChecksum.activeRegion.dataBits = bits;
          } else if (!currentChecksum.activeRegion.invalidWidth) {
            currentChecksum.activeRegion.invalidWidth = `unsupported datasize '${text}'`;
          }
        }
        break;
      case 'DATASIZEBITS': {
        if (currentChecksum?.activeRegion) {
          const parsed = parseUsizeXdf(text);
          const b = parsed !== null ? normalizeChecksumExactBits(parsed) : null;
          if (b !== null) {
            currentChecksum.activeRegion.dataBits = b;
          } else if (!currentChecksum.activeRegion.invalidWidth) {
            currentChecksum.activeRegion.invalidWidth = `unsupported datasizebits '${text}'`;
          }
        }
        break;
      }
      case 'SUMSIZE':
        if (currentChecksum?.activeRegion) {
          const parsed = parseUsizeXdf(text);
          const bits = parsed !== null ? normalizeChecksumByteOrBitSizeStrict(parsed) : null;
          if (bits !== null) {
            currentChecksum.activeRegion.sumBits = bits;
          } else if (!currentChecksum.activeRegion.invalidWidth) {
            currentChecksum.activeRegion.invalidWidth = `unsupported sumsize '${text}'`;
          }
        }
        break;
      case 'STORESIZEBITS': {
        if (currentChecksum?.activeRegion) {
          const parsed = parseUsizeXdf(text);
          const b = parsed !== null ? normalizeChecksumExactBits(parsed) : null;
          if (b !== null) {
            currentChecksum.activeRegion.sumBits = b;
          } else if (!currentChecksum.activeRegion.invalidWidth) {
            currentChecksum.activeRegion.invalidWidth = `unsupported storesizebits '${text}'`;
          }
        }
        break;
      }
      case 'CHECKSUMFLAGS':
        if (currentChecksum?.activeRegion && ((parseIntXdf(text) ?? 0) & 0x02) !== 0) {
          currentChecksum.activeRegion.littleEndian = true;
        }
        break;
      case 'CALCMETHOD':
        if (currentChecksum?.activeRegion) {
          currentChecksum.activeRegion.calculationMethod = text;
        }
        break;
      case 'PLUGINMODULEID':
        if (currentChecksum) {
          const v = text.trim();
          if (v) currentChecksum.pluginModuleId = v;
        }
        break;
      case 'FILENAME':
        if (currentChecksum) {
          const v = text.trim();
          if (v) currentChecksum.filename = v;
        }
        break;
    }
  };

  let i = 0;
  const n = clean.length;
  while (i < n) {
    const lt = clean.indexOf('<', i);
    if (lt < 0) {
      if (i < n) handleText(clean.slice(i));
      break;
    }
    if (lt > i) {
      handleText(clean.slice(i, lt));
    }
    if (clean.startsWith('<!--', lt)) {
      const end = clean.indexOf('-->', lt + 4);
      if (end < 0) {
        throw new Error('XML parsing error: unterminated XML comment');
      }
      i = end + 3;
      continue;
    }
    if (clean.startsWith('<![CDATA[', lt)) {
      const end = clean.indexOf(']]>', lt + 9);
      if (end < 0) {
        throw new Error('XML parsing error: unterminated CDATA section');
      }
      const body = clean.slice(lt + 9, end);
      handleText(body);
      i = end + 3;
      continue;
    }
    if (clean.startsWith('<?', lt) || clean.startsWith('<!', lt)) {
      const gt = findXmlTagEnd(clean, lt + 2);
      if (gt < 0) {
        throw new Error('XML parsing error: unterminated XML declaration or directive');
      }
      i = gt + 1;
      continue;
    }

    const gt = findXmlTagEnd(clean, lt + 1);
    if (gt < 0) {
      throw new Error('XML parsing error: unterminated XML tag or unclosed attribute quote');
    }
    const rawTag = clean.slice(lt + 1, gt).trim();
    i = gt + 1;
    if (!rawTag) continue;

    const isEnd = rawTag.startsWith('/');
    const selfClosing = !isEnd && rawTag.endsWith('/');
    const body = (isEnd ? rawTag.slice(1) : selfClosing ? rawTag.slice(0, -1) : rawTag).trim();
    const spaceIdx = body.search(/\s/);
    const tag = (spaceIdx < 0 ? body : body.slice(0, spaceIdx)).toUpperCase();
    const rawAttrText = spaceIdx < 0 || isEnd ? '' : body.slice(spaceIdx + 1);
    const attrs = rawAttrText ? parseAttributes(rawAttrText) : {};

    const processStart = () => {
      switch (tag) {
        case 'XDFHEADER':
          inXdfHeader = !selfClosing;
          if (defs.header) {
            if (attrs.FILEVERSION) defs.header.file_version = attrs.FILEVERSION;
            if (attrs.DEFGUID) defs.header.def_guid = attrs.DEFGUID;
            if (attrs.CODEPAGE) defs.header.code_page = parseUsizeXdf(attrs.CODEPAGE);
            if (attrs.OPENPASSWORD) defs.header.has_open_password = true;
            if (attrs.MODIFYPASSWORD || attrs.EDITPASSWORD) defs.header.has_modify_password = true;
          }
          break;
        case 'DEFAULTS':
          if (inXdfHeader) {
            const rawDefault = attrs.DATASIZEINBITS ?? attrs.SIZEBITS ?? attrs.MMEDELEMENTSIZEBITS;
            const parsedDefault = rawDefault !== undefined ? parseUsizeXdf(rawDefault) : null;
            if (parsedDefault === 8 || parsedDefault === 16 || parsedDefault === 32) {
              defaultBits = parsedDefault;
            }
          }
          break;
        case 'BASEOFFSET': {
          if (attrs.OFFSET !== undefined) baseOffset = parseIntXdf(attrs.OFFSET) ?? 0;
          else if (!selfClosing) textTarget = 'BASEOFFSET';
          if (attrs.SUBTRACT !== undefined) baseSubtract = parseIntXdf(attrs.SUBTRACT) ?? 0;
          if (defs.header) {
            defs.header.base_offset = baseOffset;
            defs.header.base_subtract = baseSubtract !== 0;
          }
          break;
        }
        case 'INCLUDE':
          if (attrs.PATH) {
            defs.includes?.push({
              path: attrs.PATH,
              flags: parseUsizeXdf(attrs.FLAGS ?? '0') ?? 0,
            });
          }
          break;
        case 'INCLUDEOVERRIDE':
          if (attrs.PATH || attrs.ID || attrs.SRCID) {
            defs.include_overrides?.push({
              path: attrs.PATH ?? '',
              id: normalizeUniqueId(attrs.ID ?? ''),
              source_id: normalizeUniqueId(attrs.SRCID ?? ''),
            });
          }
          break;
        case 'SYNCGROUP':
          currentSyncGroup = {
            name: attrs.NAME ?? '',
            description: attrs.DESC ?? attrs.DESCRIPTION ?? '',
            flags: parseUsizeXdf(attrs.FLAGS ?? '0') ?? 0,
            memberIds: [],
          };
          break;
        case 'SYNCEDITEM': {
          const itemId = normalizeUniqueId(attrs.ID ?? attrs.UNIQUEID ?? '');
          if (currentSyncGroup && itemId && !currentSyncGroup.memberIds.includes(itemId)) {
            currentSyncGroup.memberIds.push(itemId);
          }
          break;
        }
        case 'MERGE':
          currentMerge = {
            file: attrs.FILE ?? '',
            guid: attrs.GUID ?? '',
            maps: [],
          };
          break;
        case 'MAP':
          if (currentMerge) {
            currentMerge.maps.push({
              kind: parseUsizeXdf(attrs.KIND ?? '0') ?? 0,
              from: normalizeUniqueId(attrs.FROM ?? ''),
              to: normalizeUniqueId(attrs.TO ?? ''),
            });
          }
          break;
        case 'XDFLOOKUPTABLE':
          currentLookup = {
            id: normalizeUniqueId(attrs.ID ?? attrs.UNIQUEID ?? ''),
            title: attrs.TITLE ?? '',
            flags: parseUsizeXdf(attrs.FLAGS ?? '0') ?? 0,
            entries: [],
          };
          break;
        case 'TABLEENTRY':
        case 'ROW':
          if (currentLookup) {
            currentLookup.entries.push({
              input: attrs.VAL ?? attrs.INPUT ?? attrs.INDEX ?? '',
              output: attrs.TEXT ?? attrs.OUTPUT ?? attrs.VALUE ?? '',
            });
          }
          break;
        case 'VALUELOOKUPREF': {
          const lref = normalizeUniqueId(attrs.ID ?? attrs.LOOKUPID ?? '');
          const lflags = parseUsizeXdf(attrs.FLAGS ?? '0') ?? 0;
          const dis = (lflags & 0x04) !== 0;
          if (currentConst) {
            if (lref) currentConst.lookupRefId = lref;
            currentConst.disableArbitraryInput = currentConst.disableArbitraryInput || dis;
          } else if (currentTable) {
            if (lref) currentTable.lookupRefId = lref;
            currentTable.disableArbitraryInput = currentTable.disableArbitraryInput || dis;
          }
          break;
        }
        case 'CATEGORY': {
          const idxOpt = attrs.INDEX !== undefined ? parseUsizeXdf(attrs.INDEX) : null;
          if (idxOpt !== null && attrs.NAME !== undefined) {
            headerCategories.set(idxOpt, attrs.NAME);
          } else if (!selfClosing) {
            textTarget = 'CATEGORY';
          }
          break;
        }
        case 'CATEGORYINDEX':
        case 'CATEGORYMEM':
          pushCategoryMem(tag === 'CATEGORYMEM', attrs);
          break;
        case 'XDFTABLE':
          if (currentAxis !== null) {
            clearAxisScopedState();
            throw new Error('XML parsing error: unclosed <XDFAXIS> before <XDFTABLE>');
          }
          if (hasOpenItem()) {
            clearAxisScopedState();
            throw new Error('XML parsing error: nested or unclosed item container before <XDFTABLE>');
          }
          clearAxisScopedState();
          currentTable = {
            uniqueId: normalizeUniqueId(attrs.UNIQUEID ?? ''),
            flags: parseUsizeXdf(attrs.FLAGS ?? '0') ?? 0,
            baseFlags: parseUsizeXdf(attrs.BASEFLAGS ?? attrs.FLAGS ?? '0') ?? 0,
            visLevel: Math.min(255, parseUsizeXdf(attrs.VISLEVEL ?? '0') ?? 0),
            title: '',
            category: '',
            catMems: [],
            description: '',
            equation: 'X',
            axes: {},
            cellEquations: [],
            mathVars: [],
            daLinkId: '',
            lookupRefId: null,
            inlineLookup: null,
            disableArbitraryInput: false,
          };
          break;
        case 'XDFFUNCTION':
          if (currentAxis !== null) {
            clearAxisScopedState();
            throw new Error('XML parsing error: unclosed <XDFAXIS> before <XDFFUNCTION>');
          }
          if (hasOpenItem()) {
            clearAxisScopedState();
            throw new Error('XML parsing error: nested or unclosed item container before <XDFFUNCTION>');
          }
          clearAxisScopedState();
          currentFunc = {
            uniqueId: normalizeUniqueId(attrs.UNIQUEID ?? ''),
            baseFlags: parseUsizeXdf(attrs.BASEFLAGS ?? attrs.FLAGS ?? '0') ?? 0,
            visLevel: Math.min(255, parseUsizeXdf(attrs.VISLEVEL ?? '0') ?? 0),
            title: '',
            description: '',
            category: '',
            catMems: [],
            axes: {},
          };
          break;
        case 'XDFAXIS':
          if (currentAxis !== null) {
            clearAxisScopedState();
            throw new Error('XML parsing error: malformed nested or unclosed <XDFAXIS>');
          }
          if (!currentTable && !currentFunc && !currentConst) {
            clearAxisScopedState();
            throw new Error(
              'XML parsing error: <XDFAXIS> outside <XDFTABLE>, <XDFFUNCTION>, or <XDFCONSTANT>'
            );
          }
          currentAxis = createAxisDraft((attrs.ID ?? '').trim().toLowerCase(), defaultBits);
          currentAxis.baseFlags = parseUsizeXdf(attrs.BASEFLAGS ?? '0') ?? 0;
          currentAxis.visLevel = Math.min(255, parseUsizeXdf(attrs.VISLEVEL ?? '0') ?? 0);
          break;
        case 'EMBEDINFO':
          if (currentAxis) {
            const rawType = attrs.TYPE ?? attrs._TYPE;
            if (rawType !== undefined) currentAxis.embedType = parseUsizeXdf(rawType);
            if (attrs.LINKOBJID !== undefined) currentAxis.linkObjId = normalizeUniqueId(attrs.LINKOBJID);
          }
          break;
        case 'KIVIMETA':
          if (currentAxis) {
            recordAxisKiviMeta(currentAxis, attrs, rawAttrText);
          }
          break;
        case 'DALINK': {
          const rawDa =
            attrs.OBJID ?? attrs.LINKOBJID ?? attrs.ID ?? '';
          const normDa = rawDa.trim()
            ? normalizeUniqueId(rawDa.trim())
            : (attrs.INDEX ?? '').trim();
          if (normDa) {
            if (currentConst) currentConst.daLinkId = normDa;
            else if (currentAxis) currentAxis.daLinkId = normDa;
            else if (currentTable) currentTable.daLinkId = normDa;
          }
          break;
        }
        case 'EMBEDDEDDATA':
          handleEmbedded(attrs);
          break;
        case 'LABEL':
          if (currentAxis) {
            const lbl = {
              idx: parseUsizeXdf(attrs.INDEX ?? '0') ?? 0,
              val: attrs.VALUE ?? '',
            };
            if (selfClosing) currentAxis.labels.push(lbl);
            else currentLabel = lbl;
          }
          break;
        case 'MATH':
          if (!selfClosing && (currentTable || currentAxis || currentConst)) inTableMath = true;
          handleMath(attrs);
          break;
        case 'VAR':
          handleVar(attrs);
          break;
        case 'XDFCONSTANT':
          if (currentAxis !== null) {
            clearAxisScopedState();
            throw new Error('XML parsing error: unclosed <XDFAXIS> before <XDFCONSTANT>');
          }
          if (hasOpenItem()) {
            clearAxisScopedState();
            throw new Error('XML parsing error: nested or unclosed item container before <XDFCONSTANT>');
          }
          clearAxisScopedState();
          currentConst = {
            uniqueId: normalizeUniqueId(attrs.UNIQUEID ?? ''),
            itemFlags: parseUsizeXdf(attrs.FLAGS ?? '0') ?? 0,
            baseFlags: parseUsizeXdf(attrs.BASEFLAGS ?? attrs.FLAGS ?? '0') ?? 0,
            visLevel: Math.min(255, parseUsizeXdf(attrs.VISLEVEL ?? '0') ?? 0),
            title: '',
            description: '',
            category: '',
            catMems: [],
            address: 0,
            bits: defaultBits,
            flags: 0,
            equation: 'X',
            unit: '',
            decimals: 2,
            fineStep: null,
            coarseStep: null,
            dataType: null,
            unitType: null,
            daLinkId: '',
            lookupRefId: null,
            inlineLookup: null,
            disableArbitraryInput: false,
            outputType: 1,
            minVal: null,
            maxVal: null,
            mathVars: [],
          };
          break;
        case 'XDFFLAG':
          if (currentAxis !== null) {
            clearAxisScopedState();
            throw new Error('XML parsing error: unclosed <XDFAXIS> before <XDFFLAG>');
          }
          if (hasOpenItem()) {
            clearAxisScopedState();
            throw new Error('XML parsing error: nested or unclosed item container before <XDFFLAG>');
          }
          currentFlag = {
            uniqueId: normalizeUniqueId(attrs.UNIQUEID ?? ''),
            baseFlags: parseUsizeXdf(attrs.BASEFLAGS ?? attrs.FLAGS ?? '0') ?? 0,
            visLevel: Math.min(255, parseUsizeXdf(attrs.VISLEVEL ?? '0') ?? 0),
            title: '',
            category: '',
            catMems: [],
            address: 0,
            bits: defaultBits,
            flags: 0,
            mask: 1,
          };
          break;
        case 'XDFPATCH':
          if (currentAxis !== null) {
            clearAxisScopedState();
            throw new Error('XML parsing error: unclosed <XDFAXIS> before <XDFPATCH>');
          }
          if (hasOpenItem()) {
            clearAxisScopedState();
            throw new Error('XML parsing error: nested or unclosed item container before <XDFPATCH>');
          }
          currentPatch = {
            id: attrs.UNIQUEID ?? '',
            flags: parseUsizeXdf(attrs.FLAGS ?? '0') ?? 0,
            baseFlags: parseUsizeXdf(attrs.BASEFLAGS ?? '0') ?? 0,
            visLevel: Math.min(255, parseUsizeXdf(attrs.VISLEVEL ?? '0') ?? 0),
            title: '',
            category: '',
            catMems: [],
            description: '',
            entries: [],
          };
          break;
        case 'XDFPATCHENTRY':
          if (currentPatch) {
            const addr = parseUsizeXdf(attrs.ADDRESS ?? attrs.MMEDADDRESS ?? '0') ?? 0;
            const patchData = decodeHexBytes(attrs.PATCHDATA ?? '');
            const baseData = decodeHexBytes(attrs.BASEDATA ?? '');
            if (attrs.ADDRESS !== undefined || attrs.MMEDADDRESS !== undefined || patchData.length > 0) {
              currentPatch.entries.push({
                name: (attrs.NAME ?? '').trim() || `Entry ${currentPatch.entries.length + 1}`,
                address: addr,
                patch_data: patchData,
                base_data: baseData,
                op: parsePatchOp(attrs.OP ?? attrs.OPERATION),
              });
            }
          }
          break;
        case 'XDFCHECKSUM':
          if (currentAxis !== null) {
            clearAxisScopedState();
            throw new Error('XML parsing error: unclosed <XDFAXIS> before <XDFCHECKSUM>');
          }
          if (hasOpenItem()) {
            clearAxisScopedState();
            throw new Error('XML parsing error: nested or unclosed item container before <XDFCHECKSUM>');
          }
          currentChecksum = {
            id: attrs.UNIQUEID ?? '',
            title: '',
            pluginModuleId: attrs.PLUGINMODULEID ?? null,
            filename: attrs.FILENAME ?? null,
            regions: [],
            activeRegion: null,
          };
          break;
        case 'REGION':
          if (currentChecksum) {
            const fAttr = attrs.MMEDTYPEFLAGS ?? attrs.FLAGS;
            let invalidWidth: string | null = null;
            let dataBits = 8;
            let sumBits = 16;

            if (attrs.DATASIZEBITS !== undefined) {
              const b = normalizeChecksumExactBits(parseUsizeXdf(attrs.DATASIZEBITS) ?? 0);
              if (b !== null) dataBits = b;
              else invalidWidth = `unsupported datasizebits '${attrs.DATASIZEBITS}'`;
            } else if (attrs.DATASIZE !== undefined) {
              const parsed = parseUsizeXdf(attrs.DATASIZE);
              const b = parsed !== null ? normalizeChecksumByteOrBitSizeStrict(parsed) : null;
              if (b !== null) dataBits = b;
              else invalidWidth = `unsupported datasize '${attrs.DATASIZE}'`;
            }

            const rawStoreBits = attrs.STORESIZEBITS ?? attrs.SUMSIZEBITS;
            if (rawStoreBits !== undefined) {
              const b = normalizeChecksumExactBits(parseUsizeXdf(rawStoreBits) ?? 0);
              if (b !== null) sumBits = b;
              else invalidWidth = invalidWidth ?? `unsupported storesizebits '${rawStoreBits}'`;
            } else if (attrs.SUMSIZE !== undefined) {
              const parsed = parseUsizeXdf(attrs.SUMSIZE);
              const b = parsed !== null ? normalizeChecksumByteOrBitSizeStrict(parsed) : null;
              if (b !== null) sumBits = b;
              else invalidWidth = invalidWidth ?? `unsupported sumsize '${attrs.SUMSIZE}'`;
            }

            const reg: ChecksumRegionDraft = {
              startAddress: parseUsizeXdf(attrs.DATASTART ?? attrs.STARTADDRESS ?? '0') ?? 0,
              endAddress: parseUsizeXdf(attrs.DATAEND ?? attrs.ENDADDRESS ?? '0') ?? 0,
              storeAddress: parseUsizeXdf(attrs.STOREADDRESS ?? '0') ?? 0,
              dataBits,
              sumBits,
              littleEndian: fAttr !== undefined && ((parseUsizeXdf(fAttr) ?? 0) & 0x02) !== 0,
              calculationMethod: (attrs.CALCULATIONMETHOD ?? '').trim(),
              invalidWidth,
            };
            if (selfClosing) {
              currentChecksum.regions.push(reg);
            } else {
              currentChecksum.activeRegion = reg;
            }
          }
          break;
        case 'FILEVERSION': if (inXdfHeader && !selfClosing) textTarget = 'FILEVERSION'; break;
        case 'DEFGUID': if (inXdfHeader && !selfClosing) textTarget = 'DEFGUID'; break;
        case 'OPENPASSWORD': if (inXdfHeader && !selfClosing) textTarget = 'OPENPASSWORD'; break;
        case 'MODIFYPASSWORD':
        case 'EDITPASSWORD': if (inXdfHeader && !selfClosing) textTarget = 'MODIFYPASSWORD'; break;
        case 'TITLE': if (!selfClosing) textTarget = 'TITLE'; break;
        case 'DEFTITLE': if (!selfClosing) textTarget = 'DEFTITLE'; break;
        case 'AUTHOR': if (!selfClosing) textTarget = 'AUTHOR'; break;
        case 'DESCRIPTION': if (!selfClosing) textTarget = 'DESCRIPTION'; break;
        case 'UNITS': if (!selfClosing) textTarget = 'UNITS'; break;
        case 'DECIMALPL': if (!selfClosing) textTarget = 'DECIMALPL'; break;
        case 'INDEXCOUNT': if (!selfClosing) textTarget = 'INDEXCOUNT'; break;
        case 'OUTPUTTYPE': if (!selfClosing) textTarget = 'OUTPUTTYPE'; break;
        case 'MIN':
        case 'RANGELOW': if (!selfClosing) textTarget = 'MIN'; break;
        case 'MAX':
        case 'RANGEHIGH': if (!selfClosing) textTarget = 'MAX'; break;
        case 'FINESTEP': if (!selfClosing) textTarget = 'FINESTEP'; break;
        case 'COARSESTEP': if (!selfClosing) textTarget = 'COARSESTEP'; break;
        case 'DATATYPE': if (!selfClosing) textTarget = 'DATATYPE'; break;
        case 'UNITTYPE': if (!selfClosing) textTarget = 'UNITTYPE'; break;
        case 'BASEFLAGS': if (!selfClosing) textTarget = 'BASEFLAGS'; break;
        case 'VISLEVEL': if (!selfClosing) textTarget = 'VISLEVEL'; break;
        case 'MASK': if (!selfClosing) textTarget = 'MASK'; break;
        case 'DATASTART':
        case 'STARTADDRESS': if (!selfClosing && currentChecksum?.activeRegion) textTarget = 'DATASTART'; break;
        case 'DATAEND':
        case 'ENDADDRESS': if (!selfClosing && currentChecksum?.activeRegion) textTarget = 'DATAEND'; break;
        case 'STOREADDRESS': if (!selfClosing && currentChecksum?.activeRegion) textTarget = 'STOREADDRESS'; break;
        case 'DATASIZE': if (!selfClosing && currentChecksum?.activeRegion) textTarget = 'DATASIZE'; break;
        case 'DATASIZEBITS': if (!selfClosing && currentChecksum?.activeRegion) textTarget = 'DATASIZEBITS'; break;
        case 'SUMSIZE': if (!selfClosing && currentChecksum?.activeRegion) textTarget = 'SUMSIZE'; break;
        case 'STORESIZEBITS':
        case 'SUMSIZEBITS': if (!selfClosing && currentChecksum?.activeRegion) textTarget = 'STORESIZEBITS'; break;
        case 'FLAGS':
        case 'MMEDTYPEFLAGS': if (!selfClosing && currentChecksum?.activeRegion) textTarget = 'CHECKSUMFLAGS'; break;
        case 'CALCULATIONMETHOD': if (!selfClosing && currentChecksum?.activeRegion) textTarget = 'CALCMETHOD'; break;
        case 'PLUGINMODULEID': if (!selfClosing && currentChecksum) textTarget = 'PLUGINMODULEID'; break;
        case 'FILENAME': if (!selfClosing && currentChecksum) textTarget = 'FILENAME'; break;
      }
    };

    const processEnd = () => {
      if (tag === 'BASEOFFSET') {
        if (defs.header) {
          defs.header.base_offset = baseOffset;
          defs.header.base_subtract = baseSubtract !== 0;
        }
        textTarget = null;
      } else if (
        tag === 'FILEVERSION' || tag === 'DEFGUID' || tag === 'OPENPASSWORD' ||
        tag === 'MODIFYPASSWORD' || tag === 'EDITPASSWORD' ||
        tag === 'TITLE' || tag === 'DEFTITLE' || tag === 'AUTHOR' ||
        tag === 'CATEGORY' || tag === 'DESCRIPTION' ||
        tag === 'UNITS' || tag === 'DECIMALPL' || tag === 'INDEXCOUNT' || tag === 'OUTPUTTYPE' ||
        tag === 'MIN' || tag === 'RANGELOW' || tag === 'MAX' || tag === 'RANGEHIGH' ||
        tag === 'FINESTEP' || tag === 'COARSESTEP' || tag === 'DATATYPE' || tag === 'UNITTYPE' ||
        tag === 'BASEFLAGS' || tag === 'VISLEVEL' ||
        tag === 'MASK' || tag === 'DATASTART' || tag === 'STARTADDRESS' || tag === 'DATAEND' ||
        tag === 'ENDADDRESS' || tag === 'STOREADDRESS' || tag === 'DATASIZE' || tag === 'DATASIZEBITS' ||
        tag === 'SUMSIZE' || tag === 'STORESIZEBITS' || tag === 'SUMSIZEBITS' ||
        tag === 'FLAGS' || tag === 'MMEDTYPEFLAGS' || tag === 'CALCULATIONMETHOD' ||
        tag === 'PLUGINMODULEID' || tag === 'FILENAME'
      ) {
        textTarget = null;
      } else if (tag === 'XDFHEADER') {
        inXdfHeader = false;
      } else if (tag === 'SYNCGROUP' && currentSyncGroup) {
        defs.sync_groups?.push({
          name: currentSyncGroup.name.trim() || `SyncGroup_${(defs.sync_groups?.length ?? 0) + 1}`,
          description: currentSyncGroup.description.trim(),
          flags: currentSyncGroup.flags,
          member_ids: currentSyncGroup.memberIds,
        });
        currentSyncGroup = null;
      } else if (tag === 'MERGE' && currentMerge) {
        defs.merges?.push(currentMerge);
        currentMerge = null;
      } else if (tag === 'XDFLOOKUPTABLE' && currentLookup) {
        const lid = currentLookup.id || `lkp_${(defs.lookup_tables?.length ?? 0) + 1}`;
        const tbl: ValueLookupTableDef = {
          id: lid,
          title: currentLookup.title.trim(),
          flags: currentLookup.flags,
          entries: currentLookup.entries,
        };
        if (currentConst) {
          currentConst.disableArbitraryInput =
            currentConst.disableArbitraryInput || (tbl.flags! & 0x04) !== 0;
          currentConst.inlineLookup = tbl;
        } else if (currentTable) {
          currentTable.disableArbitraryInput =
            currentTable.disableArbitraryInput || (tbl.flags! & 0x04) !== 0;
          currentTable.inlineLookup = tbl;
        } else {
          defs.lookup_tables?.push(tbl);
        }
        currentLookup = null;
      } else if (tag === 'LABEL') {
        if (currentLabel && currentAxis) currentAxis.labels.push(currentLabel);
        currentLabel = null;
      } else if (tag === 'MATH') {
        inTableMath = false;
      } else if (tag === 'XDFAXIS') {
        if (currentAxis) {
          if (currentTable) currentTable.axes[currentAxis.id] = currentAxis;
          else if (currentFunc) currentFunc.axes[currentAxis.id] = currentAxis;
          else if (currentConst && (currentAxis.id === '' || currentAxis.id === 'z')) {
            if (currentAxis.hasEmbeddedData) {
              if (currentAxis.addressExplicit || currentConst.address === 0) {
                currentConst.address = currentAxis.address;
              }
              currentConst.bits = currentAxis.bits;
              currentConst.flags = currentAxis.flags;
            } else if (currentConst.bits === 8 && currentAxis.bits !== 8) {
              currentConst.bits = currentAxis.bits;
            }
            if (currentAxis.equation && (currentAxis.equation !== 'X' || currentConst.equation === 'X')) {
              currentConst.equation = currentAxis.equation;
            }
            if (currentAxis.unit && !currentConst.unit) {
              currentConst.unit = currentAxis.unit;
            }
            if (currentAxis.decimals !== 2 && currentConst.decimals === 2) {
              currentConst.decimals = currentAxis.decimals;
            }
            if (currentAxis.outputType !== 1 && currentConst.outputType === 1) {
              currentConst.outputType = currentAxis.outputType;
            }
            if (currentAxis.minVal !== null && currentConst.minVal === null) {
              currentConst.minVal = currentAxis.minVal;
            }
            if (currentAxis.maxVal !== null && currentConst.maxVal === null) {
              currentConst.maxVal = currentAxis.maxVal;
            }
            if (currentAxis.fineStep !== null && currentConst.fineStep === null) {
              currentConst.fineStep = currentAxis.fineStep;
            }
            if (currentAxis.coarseStep !== null && currentConst.coarseStep === null) {
              currentConst.coarseStep = currentAxis.coarseStep;
            }
            if (currentAxis.dataType !== null && currentConst.dataType === null) {
              currentConst.dataType = currentAxis.dataType;
            }
            if (currentAxis.unitType !== null && currentConst.unitType === null) {
              currentConst.unitType = currentAxis.unitType;
            }
            for (const mv of currentAxis.mathVars) {
              if (!currentConst.mathVars.some((existing) => existing.id === mv.id)) {
                currentConst.mathVars.push(mv);
              }
            }
            if (currentAxis.daLinkId && !currentConst.daLinkId) {
              currentConst.daLinkId = currentAxis.daLinkId;
            }
            if (currentAxis.baseFlags !== 0) {
              currentConst.baseFlags |= currentAxis.baseFlags;
            }
            if (currentAxis.visLevel !== 0 && currentConst.visLevel === 0) {
              currentConst.visLevel = currentAxis.visLevel;
            }
          }
        }
        clearAxisScopedState();
      } else if (tag === 'XDFFUNCTION' && currentFunc) {
        if (currentAxis !== null) {
          clearAxisScopedState();
          throw new Error('XML parsing error: unclosed <XDFAXIS> before </XDFFUNCTION>');
        }
        pushFinalizedFunction(defs, currentFunc, baseOffset, baseSubtract);
        currentFunc = null;
        clearAxisScopedState();
      } else if (tag === 'XDFTABLE' && currentTable) {
        if (currentAxis !== null) {
          clearAxisScopedState();
          throw new Error('XML parsing error: unclosed <XDFAXIS> before </XDFTABLE>');
        }
        pushFinalizedTable(defs, currentTable, baseOffset, baseSubtract);
        currentTable = null;
        clearAxisScopedState();
      } else if (tag === 'XDFCONSTANT' && currentConst) {
        if (currentAxis !== null) {
          clearAxisScopedState();
          throw new Error('XML parsing error: unclosed <XDFAXIS> before </XDFCONSTANT>');
        }
        pushFinalizedConst(defs, currentConst, baseOffset, baseSubtract);
        currentConst = null;
        clearAxisScopedState();
      } else if (tag === 'XDFFLAG' && currentFlag) {
        pushFinalizedFlag(defs, currentFlag, baseOffset, baseSubtract);
        currentFlag = null;
      } else if (tag === 'REGION' && currentChecksum) {
        if (currentChecksum.activeRegion) {
          currentChecksum.regions.push(currentChecksum.activeRegion);
          currentChecksum.activeRegion = null;
        }
      } else if (tag === 'XDFPATCH' && currentPatch) {
        pushFinalizedPatch(defs, currentPatch, baseOffset, baseSubtract);
        currentPatch = null;
      } else if (tag === 'XDFCHECKSUM' && currentChecksum) {
        pushFinalizedChecksum(defs, currentChecksum, baseOffset, baseSubtract);
        currentChecksum = null;
      }
    };

    if (!isEnd) {
      if (!selfClosing) {
        openTags.push(tag);
      }
      processStart();
    }
    if (isEnd) {
      const expected = openTags.pop();
      if (expected !== tag) {
        clearAxisScopedState();
        throw new Error(
          `XML parsing error: mismatched closing tag </${tag}> (expected ${expected ? `</${expected}>` : 'none'})`
        );
      }
    }
    if (isEnd || selfClosing) processEnd();
  }

  if (openTags.length > 0) {
    clearAxisScopedState();
    throw new Error(
      `XML parsing error: unclosed <${openTags[openTags.length - 1]}> tag at end of document`
    );
  }
  if (currentAxis !== null || hasOpenItem()) {
    clearAxisScopedState();
    throw new Error('XML parsing error: unclosed XDF container or axis at end of document');
  }

  resolveLinkedAxes(defs);
  return defs;
}

