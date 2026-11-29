import type {
  ConstantDef,
  Definitions,
  FlagDef,
  MathVarDef,
  PatchDef,
  PatchEntryDef,
  ScopedEquation,
  ValueLookupEntry,
  ValueLookupTableDef,
  XdfChecksumDef,
} from '../types/kivi.ts';
import {
  applyBaseOffset,
  applyBaseOffsetCheckedTs,
  checkEncryptedXdfBytes,
  createAxisDraft,
  decodeHexBytes,
  decodeXmlEntities,
  finalizeAxis,
  MAX_AXIS_POINTS,
  MAX_TABLE_CELLS,
  normalizeChecksumBits,
  normalizeChecksumExactBits,
  normalizeUniqueId,
  parseAttributes,
  parseFloatOpt,
  parseIntXdf,
  parsePatchOp,
  parseTypeFlags,
  parseUsizeXdf,
  resolveJoinedCategory,
  type AxisDraft,
  type XdfWorkspacePayload,
} from './xdf/xdfHelpers.ts';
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

export function parseXdfBytesFull(bytes: Uint8Array): Definitions {
  checkEncryptedXdfBytes(bytes);
  const text = new TextDecoder('utf-8', { fatal: false }).decode(bytes);
  return parseXdfFull(text);
}

export function parseXdfFull(xmlContent: string): Definitions {
  const clean = xmlContent.replace(/^\uFEFF/, '');
  const firstCode = clean.trimStart().charCodeAt(0);
  if (clean.charCodeAt(0) === 0x05 || firstCode === 0x05) {
    throw new Error(
      'Encrypted XDF file: this XDF uses protected binary encoding (header 05 22 97 00) and cannot be imported without decryption'
    );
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

  type TableDraft = {
    uniqueId: string;
    flags: number;
    baseFlags: number;
    visLevel: number;
    title: string;
    category: string;
    catMems: Array<{ level: number; name: string }>;
    description: string;
    equation: string;
    axes: Record<string, AxisDraft>;
    cellEquations: ScopedEquation[];
    mathVars: MathVarDef[];
    daLinkId: string;
    lookupRefId: string | null;
    inlineLookup: ValueLookupTableDef | null;
    disableArbitraryInput: boolean;
  };
  type FuncDraft = {
    uniqueId: string;
    baseFlags: number;
    visLevel: number;
    title: string;
    description: string;
    category: string;
    catMems: Array<{ level: number; name: string }>;
    axes: Record<string, AxisDraft>;
  };
  type ConstDraft = {
    uniqueId: string;
    itemFlags: number;
    baseFlags: number;
    visLevel: number;
    title: string;
    description: string;
    category: string;
    catMems: Array<{ level: number; name: string }>;
    address: number;
    bits: number;
    flags: number;
    equation: string;
    unit: string;
    decimals: number;
    fineStep: number | null;
    coarseStep: number | null;
    dataType: number | null;
    unitType: number | null;
    daLinkId: string;
    lookupRefId: string | null;
    inlineLookup: ValueLookupTableDef | null;
    disableArbitraryInput: boolean;
    outputType: number;
    minVal: number | null;
    maxVal: number | null;
    mathVars: MathVarDef[];
  };
  type FlagDraft = {
    uniqueId: string;
    baseFlags: number;
    visLevel: number;
    title: string;
    category: string;
    catMems: Array<{ level: number; name: string }>;
    address: number;
    bits: number;
    flags: number;
    mask: number;
  };
  type PatchDraft = {
    id: string;
    flags: number;
    baseFlags: number;
    visLevel: number;
    title: string;
    category: string;
    catMems: Array<{ level: number; name: string }>;
    description: string;
    entries: PatchEntryDef[];
  };
  type ChecksumRegionDraft = {
    startAddress: number;
    endAddress: number;
    storeAddress: number;
    dataBits: number;
    sumBits: number;
    littleEndian: boolean;
    calculationMethod: string;
  };
  type ChecksumDraft = {
    id: string;
    title: string;
    pluginModuleId: string | null;
    filename: string | null;
    regions: ChecksumRegionDraft[];
    activeRegion: ChecksumRegionDraft | null;
  };
  type LookupDraft = {
    id: string;
    title: string;
    flags: number;
    entries: ValueLookupEntry[];
  };
  type SyncGroupDraft = {
    name: string;
    description: string;
    flags: number;
    memberIds: string[];
  };
  type MergeDraft = {
    file: string;
    guid: string;
    maps: Array<{ kind: number; from: string; to: string }>;
  };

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
    const addressExplicit = attrs.MMEDADDRESS !== undefined;
    const address = parseUsizeXdf(attrs.MMEDADDRESS ?? '0') ?? 0;
    const rowsExplicit = attrs.MMEDROWCOUNT !== undefined;
    const colsExplicit = attrs.MMEDCOLCOUNT !== undefined;
    const rows = parseUsizeXdf(attrs.MMEDROWCOUNT ?? '1') ?? 1;
    const cols = parseUsizeXdf(attrs.MMEDCOLCOUNT ?? '1') ?? 1;
    const bits = parseUsizeXdf(attrs.MMEDELEMENTSIZEBITS ?? '8') ?? 8;
    const flags = parseUsizeXdf(attrs.MMEDTYPEFLAGS ?? '0') ?? 0;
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
          currentChecksum.activeRegion.dataBits = normalizeChecksumBits(parseUsizeXdf(text) ?? 8);
        }
        break;
      case 'DATASIZEBITS': {
        const b = normalizeChecksumExactBits(parseUsizeXdf(text) ?? 0);
        if (currentChecksum?.activeRegion && b !== null) {
          currentChecksum.activeRegion.dataBits = b;
        }
        break;
      }
      case 'SUMSIZE':
        if (currentChecksum?.activeRegion) {
          currentChecksum.activeRegion.sumBits = normalizeChecksumBits(parseUsizeXdf(text) ?? 16);
        }
        break;
      case 'STORESIZEBITS': {
        const b = normalizeChecksumExactBits(parseUsizeXdf(text) ?? 0);
        if (currentChecksum?.activeRegion && b !== null) {
          currentChecksum.activeRegion.sumBits = b;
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
      i = end < 0 ? n : end + 3;
      continue;
    }
    if (clean.startsWith('<![CDATA[', lt)) {
      const end = clean.indexOf(']]>', lt + 9);
      const body = end < 0 ? clean.slice(lt + 9) : clean.slice(lt + 9, end);
      handleText(body);
      i = end < 0 ? n : end + 3;
      continue;
    }
    if (clean.startsWith('<?', lt) || clean.startsWith('<!', lt)) {
      const gt = clean.indexOf('>', lt + 2);
      i = gt < 0 ? n : gt + 1;
      continue;
    }

    const gt = clean.indexOf('>', lt + 1);
    if (gt < 0) break;
    const rawTag = clean.slice(lt + 1, gt).trim();
    i = gt + 1;
    if (!rawTag) continue;

    const isEnd = rawTag.startsWith('/');
    const selfClosing = !isEnd && rawTag.endsWith('/');
    const body = (isEnd ? rawTag.slice(1) : selfClosing ? rawTag.slice(0, -1) : rawTag).trim();
    const spaceIdx = body.search(/\s/);
    const tag = (spaceIdx < 0 ? body : body.slice(0, spaceIdx)).toUpperCase();
    const attrs = spaceIdx < 0 || isEnd ? {} : parseAttributes(body.slice(spaceIdx + 1));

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
          currentAxis = createAxisDraft((attrs.ID ?? '').trim().toLowerCase());
          currentAxis.baseFlags = parseUsizeXdf(attrs.BASEFLAGS ?? '0') ?? 0;
          currentAxis.visLevel = Math.min(255, parseUsizeXdf(attrs.VISLEVEL ?? '0') ?? 0);
          break;
        case 'EMBEDINFO':
          if (currentAxis) {
            if (attrs.TYPE !== undefined) currentAxis.embedType = parseUsizeXdf(attrs.TYPE);
            if (attrs.LINKOBJID !== undefined) currentAxis.linkObjId = normalizeUniqueId(attrs.LINKOBJID);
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
            bits: 8,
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
          currentFlag = {
            uniqueId: normalizeUniqueId(attrs.UNIQUEID ?? ''),
            baseFlags: parseUsizeXdf(attrs.BASEFLAGS ?? attrs.FLAGS ?? '0') ?? 0,
            visLevel: Math.min(255, parseUsizeXdf(attrs.VISLEVEL ?? '0') ?? 0),
            title: '',
            category: '',
            catMems: [],
            address: 0,
            bits: 8,
            flags: 0,
            mask: 1,
          };
          break;
        case 'XDFPATCH':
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
            const exactDataBits =
              attrs.DATASIZEBITS !== undefined
                ? normalizeChecksumExactBits(parseUsizeXdf(attrs.DATASIZEBITS) ?? 0)
                : null;
            const exactSumBits =
              (attrs.STORESIZEBITS ?? attrs.SUMSIZEBITS) !== undefined
                ? normalizeChecksumExactBits(parseUsizeXdf(attrs.STORESIZEBITS ?? attrs.SUMSIZEBITS ?? '0') ?? 0)
                : null;
            const reg: ChecksumRegionDraft = {
              startAddress: parseUsizeXdf(attrs.DATASTART ?? attrs.STARTADDRESS ?? '0') ?? 0,
              endAddress: parseUsizeXdf(attrs.DATAEND ?? attrs.ENDADDRESS ?? '0') ?? 0,
              storeAddress: parseUsizeXdf(attrs.STOREADDRESS ?? '0') ?? 0,
              dataBits:
                exactDataBits ??
                (attrs.DATASIZE !== undefined ? normalizeChecksumBits(parseUsizeXdf(attrs.DATASIZE) ?? 8) : 8),
              sumBits:
                exactSumBits ??
                (attrs.SUMSIZE !== undefined ? normalizeChecksumBits(parseUsizeXdf(attrs.SUMSIZE) ?? 16) : 16),
              littleEndian: fAttr !== undefined && ((parseUsizeXdf(fAttr) ?? 0) & 0x02) !== 0,
              calculationMethod: (attrs.CALCULATIONMETHOD ?? '').trim(),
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
        }
        currentAxis = null;
      } else if (tag === 'XDFFUNCTION' && currentFunc) {
        const id = currentFunc.uniqueId || `func_${(defs.functions?.length ?? 0) + 1}`;
        defs.functions?.push({
          id,
          unique_id: id,
          name: currentFunc.title.trim() || `Function_${id}`,
          category: resolveJoinedCategory(currentFunc.catMems, currentFunc.category),
          x_axis: currentFunc.axes.x
            ? finalizeAxis(currentFunc.axes.x, Math.max(1, currentFunc.axes.x.cols, currentFunc.axes.x.rows), baseOffset, baseSubtract)
            : { address: 0, length: 0, dtype: 'u8', endian: 'big', scaling: { equation: 'X', unit: '', decimals: 2 } },
          y_axis: currentFunc.axes.y
            ? finalizeAxis(currentFunc.axes.y, Math.max(1, currentFunc.axes.y.rows, currentFunc.axes.y.cols), baseOffset, baseSubtract)
            : { address: 0, length: 0, dtype: 'u8', endian: 'big', scaling: { equation: 'X', unit: '', decimals: 2 } },
          base_flags: currentFunc.baseFlags,
          description: currentFunc.description.trim(),
          read_only: (currentFunc.baseFlags & 0x02) !== 0,
          vis_level: currentFunc.visLevel,
        });
        currentFunc = null;
      } else if (tag === 'XDFTABLE' && currentTable) {
        const z = currentTable.axes.z;
        if (z && (z.hasEmbeddedData || z.address !== 0)) {
          const { dtype, endian, columnMajor } = parseTypeFlags(z.flags, z.bits);
          const xRaw = currentTable.axes.x;
          const yRaw = currentTable.axes.y;
          const yLen = yRaw
            ? (yRaw.indexcount ??
              (yRaw.rows > 1 ? yRaw.rows : yRaw.cols > 1 ? yRaw.cols : yRaw.labels.length > 0 ? yRaw.labels.length : null))
            : null;
          const xLen = xRaw
            ? (xRaw.indexcount ??
              (xRaw.cols > 1 ? xRaw.cols : xRaw.rows > 1 ? xRaw.rows : xRaw.labels.length > 0 ? xRaw.labels.length : null))
            : null;
          let rows = Math.max(1, z.rowsExplicit ? z.rows : (z.indexcount ?? yLen ?? z.rows));
          let cols = Math.max(1, z.colsExplicit ? z.cols : (z.indexcount ?? xLen ?? z.cols));
          if (rows * cols > MAX_TABLE_CELLS) {
            rows = Math.min(rows, MAX_TABLE_CELLS);
            cols = Math.max(1, Math.floor(MAX_TABLE_CELLS / rows));
          }
          const addr = applyBaseOffset(z.address, baseOffset, baseSubtract);
          const shouldEmit = (ax?: AxisDraft) =>
            Boolean(ax && (ax.hasEmbeddedData || ax.labels.length > 0 || ax.linkObjId || ax.daLinkId || (ax.embedType !== null && [1, 2, 3].includes(ax.embedType))));
          const useLowRange = (currentTable.flags & 0x10) !== 0;
          const useHighRange = (currentTable.flags & 0x20) !== 0;
          const baseId = `map_${addr.toString(16)}`;
          const uniqueId = currentTable.uniqueId || null;
          const collided = defs.maps.some((m) => m.id === baseId);
          const id = collided ? `${baseId}_${uniqueId ?? defs.maps.length + 1}` : baseId;
          const readOnly = (currentTable.baseFlags & 0x02) !== 0 || (z.baseFlags & 0x02) !== 0;

          defs.maps.push({
            id,
            name: currentTable.title.trim() || `Table_0x${z.address.toString(16).toUpperCase()}`,
            category: resolveJoinedCategory(currentTable.catMems, currentTable.category),
            address: addr,
            rows,
            cols,
            dtype,
            endian,
            column_major: columnMajor,
            major_stride_bits: z.majorStrideBits === z.bits ? 0 : z.majorStrideBits,
            minor_stride_bits: z.minorStrideBits === z.bits ? 0 : z.minorStrideBits,
            scaling: {
              equation: z.equation || currentTable.equation,
              unit: z.unit,
              decimals: z.decimals,
            },
            x_axis: shouldEmit(xRaw) && xRaw ? finalizeAxis(xRaw, cols, baseOffset, baseSubtract) : null,
            y_axis: shouldEmit(yRaw) && yRaw ? finalizeAxis(yRaw, rows, baseOffset, baseSubtract) : null,
            description: currentTable.description.trim(),
            unique_id: currentTable.uniqueId || null,
            kind: 'table',
            bit_mask: null,
            output_type: z.outputType,
            min_val: z.minVal,
            max_val: z.maxVal,
            use_low_range: useLowRange,
            use_high_range: useHighRange,
            cell_equations: currentTable.cellEquations,
            math_vars: currentTable.mathVars,
            da_link_id: currentTable.daLinkId || null,
            origin: 'definition',
            base_flags: currentTable.baseFlags,
            read_only: readOnly,
            vis_level: currentTable.visLevel || z.visLevel,
            fine_step: z.fineStep,
            coarse_step: z.coarseStep,
            data_type: z.dataType,
            unit_type: z.unitType,
            lookup_ref_id: currentTable.lookupRefId,
            inline_lookup: currentTable.inlineLookup,
            disable_arbitrary_input: currentTable.disableArbitraryInput,
          });
        }
        currentTable = null;
      } else if (tag === 'XDFCONSTANT' && currentConst) {
        const { dtype, endian } = parseTypeFlags(currentConst.flags, currentConst.bits);
        const addr = applyBaseOffset(currentConst.address, baseOffset, baseSubtract);
        defs.constants.push({
          id: `const_${addr.toString(16)}`,
          name: currentConst.title.trim() || `Constant_0x${currentConst.address.toString(16).toUpperCase()}`,
          category: resolveJoinedCategory(currentConst.catMems, currentConst.category),
          address: addr,
          dtype,
          endian,
          scaling: {
            equation: currentConst.equation,
            unit: currentConst.unit,
            decimals: currentConst.decimals,
          },
          unique_id: currentConst.uniqueId || null,
          description: currentConst.description.trim(),
          base_flags: currentConst.baseFlags,
          read_only: (currentConst.baseFlags & 0x02) !== 0,
          vis_level: currentConst.visLevel,
          fine_step: currentConst.fineStep,
          coarse_step: currentConst.coarseStep,
          data_type: currentConst.dataType,
          unit_type: currentConst.unitType,
          da_link_id: currentConst.daLinkId || null,
          lookup_ref_id: currentConst.lookupRefId,
          inline_lookup: currentConst.inlineLookup,
          disable_arbitrary_input: currentConst.disableArbitraryInput,
          output_type: currentConst.outputType,
          min_val: currentConst.minVal,
          max_val: currentConst.maxVal,
          use_low_range: (currentConst.itemFlags & 0x10) !== 0,
          use_high_range: (currentConst.itemFlags & 0x20) !== 0,
          math_vars: currentConst.mathVars,
        });
        currentConst = null;
      } else if (tag === 'XDFFLAG' && currentFlag) {
        const { dtype, endian } = parseTypeFlags(currentFlag.flags, currentFlag.bits);
        const addr = applyBaseOffset(currentFlag.address, baseOffset, baseSubtract);
        defs.flags.push({
          id: `flag_${addr.toString(16)}_${currentFlag.mask.toString(16)}`,
          name: currentFlag.title.trim() || `Flag_0x${currentFlag.address.toString(16).toUpperCase()}`,
          category: resolveJoinedCategory(currentFlag.catMems, currentFlag.category),
          address: addr,
          dtype,
          mask: currentFlag.mask,
          endian,
          unique_id: currentFlag.uniqueId || null,
          base_flags: currentFlag.baseFlags,
          read_only: (currentFlag.baseFlags & 0x02) !== 0,
          vis_level: currentFlag.visLevel,
        });
        currentFlag = null;
      } else if (tag === 'REGION' && currentChecksum) {
        if (currentChecksum.activeRegion) {
          currentChecksum.regions.push(currentChecksum.activeRegion);
          currentChecksum.activeRegion = null;
        }
      } else if (tag === 'XDFPATCH' && currentPatch) {
        const id = currentPatch.id.trim() || `patch_${(defs.patches?.length ?? 0) + 1}`;
        defs.patches?.push({
          id,
          name: currentPatch.title.trim() || `Patch_${id}`,
          category: resolveJoinedCategory(currentPatch.catMems, currentPatch.category),
          description: currentPatch.description.trim(),
          entries: currentPatch.entries.map((e) => ({
            ...e,
            address: applyBaseOffset(e.address, baseOffset, baseSubtract),
          })),
          flags: currentPatch.flags,
          base_flags: currentPatch.baseFlags,
          read_only: (currentPatch.baseFlags & 0x02) !== 0,
          vis_level: currentPatch.visLevel,
          is_default_signature: (currentPatch.flags & 0x01) !== 0,
        });
        currentPatch = null;
      } else if (tag === 'XDFCHECKSUM' && currentChecksum) {
        const baseId = currentChecksum.id.trim() || `checksum_${(defs.checksums?.length ?? 0) + 1}`;
        const baseTitle = currentChecksum.title.trim() || `Checksum_${baseId}`;
        const sub = baseSubtract !== 0;
        const regions =
          currentChecksum.regions.length > 0
            ? currentChecksum.regions
            : [
                {
                  startAddress: 0,
                  endAddress: 0,
                  storeAddress: 0,
                  dataBits: 8,
                  sumBits: 16,
                  littleEndian: false,
                  calculationMethod: '',
                },
              ];
        regions.forEach((reg, idx) => {
          const regionId = regions.length > 1 ? `${baseId}#${idx + 1}` : baseId;
          const regionName = regions.length > 1 ? `${baseTitle} [${idx + 1}]` : baseTitle;
          defs.checksums?.push({
            id: regionId,
            name: regionName,
            start_address: applyBaseOffsetCheckedTs(reg.startAddress, baseOffset, sub),
            end_address: applyBaseOffsetCheckedTs(reg.endAddress, baseOffset, sub),
            store_address: applyBaseOffsetCheckedTs(reg.storeAddress, baseOffset, sub),
            data_bits: reg.dataBits || 8,
            sum_bits: reg.sumBits || 16,
            little_endian: reg.littleEndian,
            calculation_method: reg.calculationMethod,
            plugin_module_id: currentChecksum!.pluginModuleId,
            filename: currentChecksum!.filename,
          });
        });
        currentChecksum = null;
      }
    };

    if (!isEnd) processStart();
    if (isEnd || selfClosing) processEnd();
  }

  resolveLinkedAxes(defs);
  return defs;
}

