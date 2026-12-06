import { invoke } from '@tauri-apps/api/core';
import type { MapDef } from '../types/kivi.ts';
import type { ChecksumCoverage } from './exportChecksumGuard.ts';
import {
  analyzeRomMemoryMapLocal,
  type RomMemoryMap,
} from './memoryMapLocal.ts';
import {
  verifyTablesDetailedLocal,
  type DetailedContentVerdict,
} from './pairVerifyLocal.ts';
import {
  compareIdentityDetailedLocal,
  type IdentityVerification,
} from './romIdentityLocal.ts';
import { parseKiviProjectBundleJson } from './kiviProject.ts';
import { isDesktopApp } from './bridge/romBridge.ts';
import { assembleSparseChunks } from './bridge/romMathBridge.ts';
import type { OemChecksumReport } from './bridge/ecuToolsBridge.ts';
import type { RomSessionSummary } from './bridge/windowBridge.ts';
import {
  definitionsToWorkspaceMaps,
  parseXdfFull,
  type XdfWorkspacePayload,
} from './xdfParser.ts';
import {
  BROWSER_LOCAL_FALLBACK_NOTICE,
  type AnalysisExecutionMode,
  type DefinitionCompatibilityReport,
} from './confidenceProvenanceContract.ts';
import { parseDelimitedXdfTs } from './csvXdfImport.ts';
import { extractKiviJsonMaps } from './exportHelpers.ts';
import { matchDefaultDefSignaturesTs } from './xdfChecksumPatch.ts';
import { parseAdxLocalPreview, type AdxSummary } from './workbenchBridge.ts';
import type { SignatureMatchResult } from '../types/kivi.ts';

export type SmartFileKind =
  | 'raw_binary'
  | 'hex_srec'
  | 'xdf'
  | 'csv_xdf'
  | 'a2l'
  | 'damos'
  | 'kp_pack'
  | 'ecu_xml'
  | 'ecu_ini'
  | 'ols_project'
  | 'vbf'
  | 'phf'
  | 'sgo'
  | 'frf_odx'
  | 'kivi_project'
  | 'kivi_definition_json'
  | 'datalog_csv'
  | 'adx'
  | 'unknown';

export type SmartFileCategory = 'rom' | 'definition' | 'project' | 'telemetry' | 'unknown';

export interface WorkspaceRevisions {
  workspace_revision: number;
  rom_revision: number;
  maps_revision: number;
}

export interface SmartFileInspection {
  file_name: string;
  kind: SmartFileKind;
  category: SmartFileCategory;
  confidence: number;
  byte_size: number;
  reason: string;
  verification: DetailedContentVerdict | null;
  detected_tables: number;
  summary_label: string | null;
  needs_base_address: boolean;
  identity_verification?: IdentityVerification | null;
  compatibility_report?: DefinitionCompatibilityReport | null;
  analysis_mode?: AnalysisExecutionMode;
  fallback_limitations?: string[];
}

export interface SmartImportFileInput {
  file_name: string;
  path?: string | null;
  bytes?: Uint8Array | number[] | null;
  bytes_b64?: string | null;
  force_apply?: boolean;
  base_address?: number | null;
  decryption_key_hex?: string | null;
  password?: string | null;
}

export function encodeUint8ArrayToBase64(bytes: Uint8Array): string {
  if (bytes.length === 0) return '';
  if (typeof btoa === 'function') {
    const CHUNK = 0x8000;
    let bin = '';
    for (let i = 0; i < bytes.length; i += CHUNK) {
      const slice = bytes.subarray(i, Math.min(i + CHUNK, bytes.length));
      bin += String.fromCharCode(...slice);
    }
    return btoa(bin);
  }
  return Buffer.from(bytes.buffer, bytes.byteOffset, bytes.byteLength).toString('base64');
}

function inputBytesToBase64(b: Uint8Array | number[] | null | undefined): string | null {
  if (!b) return null;
  const u8 = b instanceof Uint8Array ? b : new Uint8Array(b);
  return encodeUint8ArrayToBase64(u8);
}

export interface SmartBatchImportOutcome {
  loaded_rom: boolean;
  loaded_definitions: boolean;
  loaded_project: boolean;
  loaded_datalog: boolean;
  awaiting_confirmation: boolean;
  mismatch_file_name: string | null;
  inspections: SmartFileInspection[];
  session: RomSessionSummary;
  maps: MapDef[];
  verification: DetailedContentVerdict | null;
  warnings: string[];
  errors: string[];
  /** Browser helper field holding decoded ROM bytes when imported locally. */
  localRomBytes?: Uint8Array | null;
  /** Browser helper field holding project JSON when imported locally. */
  localProjectJson?: string | null;
  /** Browser helper field holding CSV datalog text when imported locally. */
  localDatalogCsv?: string | null;
  /** Browser helper field holding extended XDF metadata when imported locally. */
  localXdfMeta?: Omit<XdfWorkspacePayload, 'maps'> | null;
  /** Matched XDF Default Def Signature summary when supplied. */
  signature_match?: SignatureMatchResult | null;
  /** Desktop backend full XDF workspace payload (patches, checksums, functions, extended metadata). */
  xdf_details?: XdfWorkspacePayload | null;
  /** Parsed ADX telemetry acquisition definition summary when an .adx file is imported. */
  adx_document?: AdxSummary | null;
  /** Auto-linked XDF parameter -> ADX channel pairs derived from <DALINK>. */
  adx_links?: Array<[string, string]>;
  /** Set when a user-owned protected XDF container needs a password before import. */
  password_required_file_name?: string | null;
  /** Variant/OEM identity comparison summary when a ROM is active. */
  identity_verification?: IdentityVerification | null;
  /** Definition compatibility classification when an XDF was analyzed. */
  compatibility_report?: DefinitionCompatibilityReport | null;
  /** Phase 1D.3 explicit execution path disclosure (`desktop_ipc` vs `browser_local_fallback`). */
  analysis_mode?: AnalysisExecutionMode;
  fallback_limitations?: string[];
  /** Restored Blind V3 manual reviews when importing a .kiviproj via Smart Import. */
  blind_reviews?: import('./blindReviewModel.ts').BlindCandidateReviewRecord[];
  /** Restored Blind V3 generated definition draft when importing a .kiviproj. */
  generated_definition_draft?: import('./bridge/scannerV3Bridge.ts').KiviNativeDefinitionDocument | null;
}

export function extractOutcomeCompatibilityReport(
  outcome: SmartBatchImportOutcome
): DefinitionCompatibilityReport | null {
  return (
    outcome.compatibility_report ??
    outcome.xdf_details?.compatibility_report ??
    outcome.inspections.find((insp) => insp.compatibility_report)?.compatibility_report ??
    null
  );
}

export type PortMethod =
  | 'exact_offset'
  | 'migrated_high_confidence'
  | 'shift_consensus'
  | 'axis_linked'
  | 'context_signature'
  | 'unmatched';

export interface AutoPortOptions {
  min_pearson_r?: number;
  max_nrmse?: number;
  search_radius?: number;
  max_anchors?: number;
  title?: string | null;
}

export interface AutoPortEntry {
  id: string;
  name: string;
  category: string;
  kind: string;
  source_address: number;
  target_address: number | null;
  shift_bytes: number;
  pearson_r: number;
  nrmse: number;
  confidence: number;
  method: PortMethod;
  ported: boolean;
  notes: string;
}

export interface AutoPortReport {
  total_items: number;
  ported_maps: number;
  ported_constants: number;
  ported_flags: number;
  unmatched_items: number;
  consensus_shifts: Array<[number, number]>;
  exported_xdf_xml: string;
  verification: DetailedContentVerdict;
  entries: AutoPortEntry[];
}

export interface PortAcrossRomsRequest {
  source_doc_id?: string | null;
  source_rom_bytes?: number[] | null;
  source_maps?: MapDef[] | null;
  target_doc_id?: string | null;
  target_rom_bytes?: number[] | null;
  target_rom_path?: string | null;
  options?: AutoPortOptions | null;
  apply_to_workspace?: boolean;
}

export interface PortAcrossRomsOutcome {
  report: AutoPortReport;
  ported_maps: MapDef[];
  applied_to_workspace: boolean;
  maps_revision: number;
}

export interface WorkspaceSafetyOverview {
  revisions: WorkspaceRevisions;
  checksum_engines_total: number;
  checksum_matches: OemChecksumReport[];
  checksum_coverage: ChecksumCoverage;
  flasher_may_be_required: boolean;
  verification: DetailedContentVerdict | null;
  memory_map: RomMemoryMap | null;
}

export function categoryForKind(kind: SmartFileKind): SmartFileCategory {
  switch (kind) {
    case 'raw_binary':
    case 'hex_srec':
    case 'vbf':
    case 'phf':
    case 'sgo':
    case 'frf_odx':
      return 'rom';
    case 'xdf':
    case 'csv_xdf':
    case 'a2l':
    case 'damos':
    case 'kp_pack':
    case 'ecu_xml':
    case 'ecu_ini':
    case 'kivi_definition_json':
      return 'definition';
    case 'ols_project':
    case 'kivi_project':
      return 'project';
    case 'datalog_csv':
    case 'adx':
      return 'telemetry';
    case 'unknown':
      return 'unknown';
  }
}

export function formatSmartFileKindLabel(kind: SmartFileKind): string {
  switch (kind) {
    case 'raw_binary':
      return 'Raw ROM Binary';
    case 'hex_srec':
      return 'Intel HEX / Motorola S-Record';
    case 'xdf':
      return 'XDF Calibration Definition';
    case 'csv_xdf':
      return 'Delimited CSV Parameter Table';
    case 'adx':
      return 'ADX Telemetry Acquisition Definition';
    case 'a2l':
      return 'ASAP2 / A2L Definition';
    case 'damos':
      return 'DAMOS Definition';
    case 'kp_pack':
      return 'KP Map Pack';
    case 'ecu_xml':
      return 'ECU XML Definition';
    case 'ecu_ini':
      return 'ECU INI Configuration';
    case 'ols_project':
      return 'OLS Project Container';
    case 'vbf':
      return 'VBF Flash Container';
    case 'phf':
      return 'Ford PHF Calibration Container';
    case 'sgo':
      return 'SGO Flash Container';
    case 'frf_odx':
      return 'FRF / ODX Flash Archive';
    case 'kivi_project':
      return 'kiviTuner Project Bundle';
    case 'kivi_definition_json':
      return 'kiviTuner Native JSON Definition';
    case 'datalog_csv':
      return 'Telemetry Datalog CSV';
    case 'unknown':
      return 'Unknown Format';
  }
}

export function decodeUtf8OrLatin1(bytes: Uint8Array): string {
  if (bytes.length >= 2 && bytes[0] === 0xff && bytes[1] === 0xfe) {
    let out = '';
    for (let i = 2; i + 1 < bytes.length; i += 2) {
      out += String.fromCharCode(bytes[i] | (bytes[i + 1] << 8));
    }
    return out;
  }
  if (bytes.length >= 2 && bytes[0] === 0xfe && bytes[1] === 0xff) {
    let out = '';
    for (let i = 2; i + 1 < bytes.length; i += 2) {
      out += String.fromCharCode((bytes[i] << 8) | bytes[i + 1]);
    }
    return out;
  }
  try {
    return new TextDecoder('utf-8', { fatal: true }).decode(bytes);
  } catch {
    let out = '';
    for (let i = 0; i < bytes.length; i++) {
      out += String.fromCharCode(bytes[i]);
    }
    return out;
  }
}

function fileExtensionLower(fileName: string): string {
  const idx = fileName.lastIndexOf('.');
  if (idx < 0 || idx === fileName.length - 1) return '';
  return fileName.slice(idx + 1).trim().toLowerCase();
}

function looksLikeValidHexOrSrecText(text: string): 'hex' | 'srec' | null {
  const lines = text
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean)
    .slice(0, 8);
  if (lines.length === 0) return null;

  let hexLines = 0;
  for (const line of lines) {
    if (!line.startsWith(':') || line.length < 11 || (line.length - 1) % 2 !== 0) {
      hexLines = -1;
      break;
    }
    const raw = line.slice(1);
    if (!/^[0-9a-fA-F]+$/.test(raw)) {
      hexLines = -1;
      break;
    }
    let sum = 0;
    for (let i = 0; i < raw.length; i += 2) {
      sum = (sum + Number.parseInt(raw.slice(i, i + 2), 16)) & 0xff;
    }
    if (sum !== 0) {
      hexLines = -1;
      break;
    }
    hexLines += 1;
  }
  if (hexLines >= 1) return 'hex';

  let srecLines = 0;
  for (const line of lines) {
    if (!/^S[0-9][0-9a-fA-F]+$/.test(line) || line.length < 10 || (line.length - 2) % 2 !== 0) {
      srecLines = -1;
      break;
    }
    let sum = 0;
    for (let i = 2; i < line.length - 2; i += 2) {
      sum = (sum + Number.parseInt(line.slice(i, i + 2), 16)) & 0xff;
    }
    const check = Number.parseInt(line.slice(line.length - 2), 16);
    if (((~sum) & 0xff) !== check) {
      srecLines = -1;
      break;
    }
    srecLines += 1;
  }
  if (srecLines >= 1) return 'srec';
  return null;
}

/** Local decoder for Intel HEX and Motorola S-Record images (browser fallback). */
export function decodeHexOrSrecLocal(bytes: Uint8Array): {
  data: Uint8Array;
  baseAddress: number;
  warnings: string[];
} {
  const text = decodeUtf8OrLatin1(bytes);
  const chunks: Array<{ addr: number; data: number[] }> = [];
  let upperBase = 0;

  for (const rawLine of text.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line) continue;
    if (line.startsWith(':')) {
      const recLen = Number.parseInt(line.slice(1, 3), 16);
      const offset = Number.parseInt(line.slice(3, 7), 16);
      const recType = Number.parseInt(line.slice(7, 9), 16);
      if (recType === 0x00) {
        const vals: number[] = [];
        for (let i = 0; i < recLen; i++) {
          vals.push(Number.parseInt(line.slice(9 + i * 2, 11 + i * 2), 16));
        }
        chunks.push({ addr: (upperBase + offset) >>> 0, data: vals });
      } else if (recType === 0x02) {
        upperBase = (Number.parseInt(line.slice(9, 13), 16) << 4) >>> 0;
      } else if (recType === 0x04) {
        upperBase = (Number.parseInt(line.slice(9, 13), 16) << 16) >>> 0;
      } else if (recType === 0x01) {
        break;
      }
    } else if (line.startsWith('S')) {
      const kind = line[1];
      const addrBytes = kind === '1' ? 2 : kind === '2' ? 3 : kind === '3' ? 4 : 0;
      if (addrBytes === 0) continue;
      const addrEnd = 4 + addrBytes * 2;
      const addr = Number.parseInt(line.slice(4, addrEnd), 16) >>> 0;
      const vals: number[] = [];
      for (let i = addrEnd; i < line.length - 2; i += 2) {
        vals.push(Number.parseInt(line.slice(i, i + 2), 16));
      }
      chunks.push({ addr, data: vals });
    }
  }

  if (chunks.length === 0) {
    throw new Error('HEX/SREC container contained no valid data records');
  }
  const assembled = assembleSparseChunks(chunks, 0xff);
  if (assembled.data.length === 0 || assembled.baseAddress == null) {
    throw new Error('HEX/SREC container contained no valid data records');
  }
  return {
    data: assembled.data,
    baseAddress: assembled.baseAddress,
    warnings: assembled.warnings,
  };
}

export function sniffFileKindLocal(
  fileName: string,
  bytes: Uint8Array
): { kind: SmartFileKind; confidence: number; reason: string } {
  if (bytes.length === 0) {
    return { kind: 'unknown', confidence: 0, reason: 'File is empty' };
  }
  const ext = fileExtensionLower(fileName);
  const headBytes = bytes.subarray(0, Math.min(bytes.length, 16384));
  const head = decodeUtf8OrLatin1(headBytes);
  const headLower = head.toLowerCase();

  if (
    bytes.length >= 0x39 &&
    decodeUtf8OrLatin1(bytes.subarray(0, 16)) === 'SGML Object File'
  ) {
    return { kind: 'sgo', confidence: 0.99, reason: 'Matched SGML SGO container header' };
  }
  if (
    bytes.length >= 24 &&
    bytes[0] === 0x0b &&
    bytes[1] === 0 &&
    bytes[2] === 0 &&
    bytes[3] === 0 &&
    decodeUtf8OrLatin1(bytes.subarray(4, 15)) === 'WinOLS File' &&
    bytes[15] === 0
  ) {
    return { kind: 'ols_project', confidence: 0.96, reason: 'Matched OLS project binary signature' };
  }
  if (
    headLower.trimStart().startsWith('{') &&
    headLower.includes('"format_version"') &&
    headLower.includes('"original_rom_b64"')
  ) {
    return { kind: 'kivi_project', confidence: 0.99, reason: 'Matched kiviTuner project bundle' };
  }
  if (
    (headLower.trimStart().startsWith('{') || headLower.trimStart().startsWith('[')) &&
    (headLower.includes('"kivi_native_definition"') ||
      ((headLower.includes('"schemaversion"') ||
        headLower.includes('"schema_version"') ||
        headLower.includes('"version"')) &&
        (headLower.includes('"maps"') || headLower.includes('"workspace_maps"'))) ||
      (headLower.trimStart().startsWith('[') &&
        headLower.includes('"address"') &&
        headLower.includes('"rows"')))
  ) {
    return {
      kind: 'kivi_definition_json',
      confidence: 0.97,
      reason: 'Matched kiviTuner native JSON calibration definition',
    };
  }
  if (
    headLower.includes('<xdfformat') ||
    (ext !== 'adx' &&
      bytes.length >= 4 &&
      bytes[0] === 0x05 &&
      bytes[1] === 0x22 &&
      bytes[2] === 0x97 &&
      bytes[3] === 0x00)
  ) {
    return { kind: 'xdf', confidence: 0.99, reason: 'Matched XDFFORMAT calibration definition header' };
  }
  if (
    headLower.includes('<adxformat') ||
    (ext === 'adx' && bytes.length >= 4 && bytes[0] === 0x05 && bytes[1] === 0x22)
  ) {
    return { kind: 'adx', confidence: 0.98, reason: 'Matched ADX telemetry acquisition definition' };
  }
  if (
    ((headLower.includes('<rom') || headLower.includes('<ecuxml')) &&
      (headLower.includes('<table') || headLower.includes('<scaling') || headLower.includes('<romid'))) ||
    (headLower.includes('<ecus') && headLower.includes('<ecu_struct'))
  ) {
    return { kind: 'ecu_xml', confidence: 0.97, reason: 'Matched ECU XML table definition' };
  }
  if (headLower.includes('<odx') || (headLower.includes('<flash') && headLower.includes('<datablocks'))) {
    return { kind: 'frf_odx', confidence: 0.96, reason: 'Matched ODX flash container XML' };
  }
  if (headLower.includes('vbf_version') && head.includes('{')) {
    return { kind: 'vbf', confidence: 0.98, reason: 'Matched VBF flash container header' };
  }
  if (
    head.includes('ASAP2_VERSION') ||
    (head.includes('/begin MODULE') &&
      (head.includes('/begin CHARACTERISTIC') || head.includes('/begin AXIS_PTS')))
  ) {
    return { kind: 'a2l', confidence: 0.99, reason: 'Matched ASAP2 / A2L definition blocks' };
  }
  if (head.includes('/DMD') || head.includes('/SPZ') || (head.includes('/UMP') && head.includes('/ECU'))) {
    return { kind: 'damos', confidence: 0.98, reason: 'Matched DAMOS record directives' };
  }
  if (looksLikeValidHexOrSrecText(head)) {
    return { kind: 'hex_srec', confidence: 0.98, reason: 'Verified Intel HEX / Motorola S-Record frames' };
  }
  if (
    headLower.includes('[megatune]') ||
    headLower.includes('[tunerstudio]') ||
    (ext === 'ini' && (headLower.includes('[constants]') || headLower.includes('signature')))
  ) {
    return { kind: 'ecu_ini', confidence: 0.95, reason: 'Matched ECU INI configuration sections' };
  }
  if (
    (headLower.includes('objtype') && headLower.includes('zoffset')) ||
    (['csv', 'tsv', 'txt'].includes(ext) && headLower.includes('zoffsethex') && headLower.includes('name'))
  ) {
    return {
      kind: 'csv_xdf',
      confidence: 0.95,
      reason: 'Detected delimited CSV/TSV parameter table with ObjType/ZOffsetHex columns',
    };
  }
  if (['csv', 'tsv', 'log'].includes(ext)) {
    return { kind: 'datalog_csv', confidence: 0.85, reason: 'Detected delimited log file' };
  }

  switch (ext) {
    case 'adx':
      return { kind: 'adx', confidence: 0.85, reason: 'Identified ADX definition by extension' };
    case 'xdf':
      return { kind: 'xdf', confidence: 0.85, reason: 'Identified XDF definition by extension' };
    case 'a2l':
      return { kind: 'a2l', confidence: 0.85, reason: 'Identified A2L definition by extension' };
    case 'dam':
    case 'damos':
      return { kind: 'damos', confidence: 0.85, reason: 'Identified DAMOS definition by extension' };
    case 'kp':
      return { kind: 'kp_pack', confidence: 0.82, reason: 'Identified KP map pack by extension' };
    case 'ols':
      return { kind: 'ols_project', confidence: 0.82, reason: 'Identified OLS project by extension' };
    case 'kiviproj':
      return { kind: 'kivi_project', confidence: 0.88, reason: 'Identified kiviTuner project by extension' };
    case 'kividef':
      return { kind: 'kivi_definition_json', confidence: 0.86, reason: 'Identified kiviTuner native definition by extension' };
    case 'vbf':
      return { kind: 'vbf', confidence: 0.85, reason: 'Identified VBF archive by extension' };
    case 'phf':
      return { kind: 'phf', confidence: 0.85, reason: 'Identified Ford PHF container by extension' };
    case 'sgo':
      return { kind: 'sgo', confidence: 0.85, reason: 'Identified SGO archive by extension' };
    case 'frf':
    case 'odx':
    case 'pdx':
      return { kind: 'frf_odx', confidence: 0.85, reason: 'Identified FRF/ODX container by extension' };
    case 'hex':
    case 's19':
    case 's28':
    case 's37':
    case 'srec':
    case 'mot':
      return { kind: 'hex_srec', confidence: 0.8, reason: 'Identified firmware text record by extension' };
    case 'ini':
      return { kind: 'ecu_ini', confidence: 0.78, reason: 'Identified ECU INI by extension' };
    case 'xml':
      return { kind: 'ecu_xml', confidence: 0.72, reason: 'Identified XML file as ECU XML candidate' };
    default:
      return {
        kind: 'raw_binary',
        confidence: 0.9,
        reason: `Raw ROM binary payload (${bytes.length} bytes)`,
      };
  }
}

export function evaluateDefinitionSafetyGateLocal(
  rom: Uint8Array,
  parsedMaps: MapDef[],
  patches: import('../types/kivi.ts').PatchDef[] | undefined,
  fileName: string,
  title: string
): {
  verification: DetailedContentVerdict;
  identity: IdentityVerification;
  signature: SignatureMatchResult | null;
  gateReason: string | null;
} {
  const verification = verifyTablesDetailedLocal(rom, parsedMaps);
  const identity = compareIdentityDetailedLocal(rom, fileName, title);
  const signature =
    patches && patches.length > 0 ? matchDefaultDefSignaturesTs(rom, patches) : null;

  const sigFailed = Boolean(signature?.has_signatures && !signature.matched);
  const idConflict = identity.status === 'conflict';
  const contentMismatch = verification.match_level === 'mismatch';
  const unconfirmedWarning =
    verification.match_level === 'warning' &&
    identity.status !== 'confirmed' &&
    !signature?.matched;

  const reasons: string[] = [];
  if (sigFailed) {
    reasons.push('Default Def Signature check failed against loaded ROM bytes');
  }
  if (idConflict) {
    reasons.push(
      identity.conflict_detail ?? 'ECU/variant identity conflict between ROM and definition'
    );
  }
  if (contentMismatch) {
    reasons.push(`Content verification mismatch (${verification.summary})`);
  } else if (unconfirmedWarning) {
    reasons.push(
      `Content verification warning without confirmed identity/signature (${verification.summary})`
    );
  }

  return {
    verification,
    identity,
    signature,
    gateReason: reasons.length > 0 ? reasons.join('; ') : null,
  };
}

export async function bridgeInspectFileSmart(
  fileName: string,
  bytes: Uint8Array | null,
  path: string | null = null,
  activeRom: Uint8Array | null = null
): Promise<SmartFileInspection> {
  if (isDesktopApp()) {
    const res = await invoke<SmartFileInspection>('inspect_file_smart_cmd', {
      fileName,
      path,
      bytes: null,
      bytesB64: inputBytesToBase64(bytes),
    });
    return {
      ...res,
      analysis_mode: res.analysis_mode ?? 'desktop_ipc',
    };
  }
  const raw = bytes ?? new Uint8Array(0);
  const { kind, confidence, reason } = sniffFileKindLocal(fileName, raw);
  let detected_tables = 0;
  let verification: DetailedContentVerdict | null = null;
  let summary_label: string | null = null;
  let identity_verification: IdentityVerification | null = null;

  if (kind === 'xdf' && raw.length > 0) {
    try {
      const xml = decodeUtf8OrLatin1(raw);
      const defs = parseXdfFull(xml);
      const maps = definitionsToWorkspaceMaps(defs);
      detected_tables = defs.maps.length + defs.constants.length + defs.flags.length;
      summary_label = `${detected_tables} definitions`;
      if (activeRom && activeRom.length > 0) {
        if (maps.length > 0) {
          verification = verifyTablesDetailedLocal(activeRom, maps);
        }
        identity_verification = compareIdentityDetailedLocal(
          activeRom,
          fileName,
          defs.header?.title ?? ''
        );
      }
    } catch {
      // Leave unparsed count at 0 for caller warning
    }
  } else if (kind === 'csv_xdf' && raw.length > 0) {
    try {
      const csvText = decodeUtf8OrLatin1(raw);
      const defs = parseDelimitedXdfTs(csvText);
      const maps = definitionsToWorkspaceMaps(defs);
      detected_tables = defs.maps.length + defs.constants.length + defs.flags.length;
      summary_label = `${detected_tables} CSV definitions`;
      if (activeRom && activeRom.length > 0) {
        if (maps.length > 0) {
          verification = verifyTablesDetailedLocal(activeRom, maps);
        }
        identity_verification = compareIdentityDetailedLocal(
          activeRom,
          fileName,
          defs.header?.title ?? ''
        );
      }
    } catch {
      // Leave unparsed count at 0 for caller warning
    }
  }

  return {
    file_name: fileName,
    kind,
    category: categoryForKind(kind),
    confidence,
    byte_size: raw.length,
    reason,
    verification,
    detected_tables,
    summary_label,
    needs_base_address: kind === 'raw_binary',
    identity_verification,
    compatibility_report: null,
    analysis_mode: 'browser_local_fallback',
    fallback_limitations: [BROWSER_LOCAL_FALLBACK_NOTICE],
  };
}

export async function bridgeImportFilesBatchSmart(
  files: SmartImportFileInput[],
  context?: {
    activeRom?: Uint8Array | null;
    existingMaps?: MapDef[];
  }
): Promise<SmartBatchImportOutcome> {
  if (isDesktopApp()) {
    const res = await invoke<SmartBatchImportOutcome>('import_files_batch_smart_cmd', {
      files: files.map((f) => ({
        file_name: f.file_name,
        path: f.path ?? null,
        bytes: null,
        bytes_b64: f.bytes_b64 ?? inputBytesToBase64(f.bytes),
        force_apply: Boolean(f.force_apply),
        base_address: f.base_address ?? null,
        decryption_key_hex: f.decryption_key_hex ?? null,
        password: f.password ?? null,
      })),
    });
    return {
      ...res,
      analysis_mode: res.analysis_mode ?? 'desktop_ipc',
    };
  }

  // Browser local fallback with identical ordering: project -> rom -> definition -> telemetry
  const toUint8 = (b: Uint8Array | number[] | null | undefined): Uint8Array =>
    b instanceof Uint8Array ? b : b ? new Uint8Array(b) : new Uint8Array(0);

  const items = files.map((input) => {
    const raw = toUint8(input.bytes);
    const { kind, confidence, reason } = sniffFileKindLocal(input.file_name, raw);
    const category = categoryForKind(kind);
    return { input, raw, kind, category, confidence, reason };
  });

  const prio = (cat: SmartFileCategory): number => {
    if (cat === 'project') return 0;
    if (cat === 'rom') return 1;
    if (cat === 'definition') return 2;
    if (cat === 'telemetry') return 3;
    return 4;
  };
  items.sort((a, b) => prio(a.category) - prio(b.category));

  let activeRom = context?.activeRom ?? null;
  let activeMaps = context?.existingMaps ?? [];
  let loaded_rom = false;
  let loaded_definitions = false;
  let loaded_project = false;
  let loaded_datalog = false;
  let awaiting_confirmation = false;
  let mismatch_file_name: string | null = null;
  let finalVerification: DetailedContentVerdict | null = null;
  let finalIdentity: IdentityVerification | null = null;
  let localProjectJson: string | null = null;
  let localDatalogCsv: string | null = null;
  let localXdfMeta: Omit<XdfWorkspacePayload, 'maps'> | null = null;
  let signatureMatch: SignatureMatchResult | null = null;
  let adxDocument: AdxSummary | null = null;
  let adxLinks: Array<[string, string]> = [];
  const warnings: string[] = [];
  const errors: string[] = [];
  const inspections: SmartFileInspection[] = [];

  for (const item of items) {
    if (item.category === 'project') {
      if (item.kind === 'kivi_project') {
        try {
          const json = decodeUtf8OrLatin1(item.raw);
          const bundle = parseKiviProjectBundleJson(json);
          localProjectJson = json;
          activeRom = bundle.currentRom;
          activeMaps = bundle.maps;
          if (bundle.xdfMeta) {
            localXdfMeta = {
              patches: bundle.xdfMeta.xdfPatches ?? [],
              checksums: bundle.xdfMeta.xdfChecksums ?? [],
              functions: bundle.xdfMeta.xdfFunctions ?? [],
              header: bundle.xdfMeta.xdfHeaderMeta ?? undefined,
              lookup_tables: bundle.xdfMeta.xdfLookupTables ?? [],
              sync_groups: bundle.xdfMeta.xdfSyncGroups ?? [],
              includes: bundle.xdfMeta.xdfIncludes ?? [],
              merges: bundle.xdfMeta.xdfMerges ?? [],
              signature_match: bundle.xdfMeta.xdfSignatureMatch ?? null,
            };
          }
          loaded_project = true;
          loaded_rom = true;
          loaded_definitions = true;
        } catch (err) {
          errors.push(`${item.input.file_name}: ${err instanceof Error ? err.message : String(err)}`);
        }
      } else {
        errors.push(`${item.input.file_name}: OLS binary projects require the desktop app`);
      }
      inspections.push({
        file_name: item.input.file_name,
        kind: item.kind,
        category: item.category,
        confidence: item.confidence,
        byte_size: item.raw.length,
        reason: item.reason,
        verification: null,
        detected_tables: activeMaps.length,
        summary_label: null,
        needs_base_address: false,
      });
    } else if (item.category === 'rom') {
      if (item.kind === 'raw_binary') {
        activeRom = item.raw;
        loaded_rom = true;
      } else if (item.kind === 'hex_srec') {
        try {
          const decoded = decodeHexOrSrecLocal(item.raw);
          activeRom = decoded.data;
          loaded_rom = true;
          if (decoded.warnings.length > 0) {
            warnings.push(...decoded.warnings);
          }
        } catch (err) {
          errors.push(`${item.input.file_name}: ${err instanceof Error ? err.message : String(err)}`);
        }
      } else {
        errors.push(`${item.input.file_name}: ${formatSmartFileKindLabel(item.kind)} unpacking requires the desktop app`);
      }
      inspections.push({
        file_name: item.input.file_name,
        kind: item.kind,
        category: item.category,
        confidence: item.confidence,
        byte_size: item.raw.length,
        reason: item.reason,
        verification: null,
        detected_tables: 0,
        summary_label: null,
        needs_base_address: item.kind === 'raw_binary' && item.input.base_address == null,
      });
    } else if (item.category === 'definition') {
      if (item.kind === 'xdf') {
        try {
          const xml = decodeUtf8OrLatin1(item.raw);
          const defs = parseXdfFull(xml);
          const parsedMaps = definitionsToWorkspaceMaps(defs);
          let verdict: DetailedContentVerdict | null = null;
          let defIdentity: IdentityVerification | null = null;
          let gateReason: string | null = null;
          if (activeRom) {
            const evalRes = evaluateDefinitionSafetyGateLocal(
              activeRom,
              parsedMaps,
              defs.patches,
              item.input.file_name,
              defs.header?.title ?? ''
            );
            verdict = evalRes.verification;
            defIdentity = evalRes.identity;
            if (evalRes.signature?.has_signatures) signatureMatch = evalRes.signature;
            finalVerification = verdict;
            finalIdentity = defIdentity;
            gateReason = evalRes.gateReason;
          }
          if (gateReason && !item.input.force_apply) {
            awaiting_confirmation = true;
            mismatch_file_name = item.input.file_name;
            warnings.push(
              `Definition '${item.input.file_name}' requires confirmation before loading: ${gateReason}`
            );
          } else {
            if (verdict?.match_level === 'inconclusive') {
              warnings.push(
                `Definition '${item.input.file_name}' loaded with Inconclusive verification (${defIdentity?.reason ?? 'limited table evidence'})`
              );
            } else if (defIdentity?.status === 'unknown') {
              warnings.push(
                `ECU identity for '${item.input.file_name}' could not be confirmed from ROM strings (unknown, not a confirmed conflict)`
              );
            }
            activeMaps = parsedMaps;
            loaded_definitions = true;
            localXdfMeta = {
              patches: defs.patches ?? [],
              checksums: defs.checksums ?? [],
              functions: defs.functions ?? [],
              header: defs.header,
              lookup_tables: defs.lookup_tables,
              sync_groups: defs.sync_groups,
              includes: defs.includes,
              include_overrides: defs.include_overrides,
              merges: defs.merges,
              signature_match: signatureMatch,
              verification: verdict,
              identity_verification: defIdentity,
            };
          }
          inspections.push({
            file_name: item.input.file_name,
            kind: item.kind,
            category: item.category,
            confidence: item.confidence,
            byte_size: item.raw.length,
            reason: item.reason,
            verification: verdict,
            detected_tables: parsedMaps.length,
            summary_label: `${parsedMaps.length} definitions`,
            needs_base_address: false,
            identity_verification: defIdentity,
          });
        } catch (err) {
          errors.push(`${item.input.file_name}: ${err instanceof Error ? err.message : String(err)}`);
        }
      } else if (item.kind === 'csv_xdf') {
        try {
          const text = decodeUtf8OrLatin1(item.raw);
          const defs = parseDelimitedXdfTs(text);
          const parsedMaps = definitionsToWorkspaceMaps(defs);
          let verdict: DetailedContentVerdict | null = null;
          let defIdentity: IdentityVerification | null = null;
          let gateReason: string | null = null;
          if (activeRom) {
            const evalRes = evaluateDefinitionSafetyGateLocal(
              activeRom,
              parsedMaps,
              defs.patches,
              item.input.file_name,
              defs.header?.title ?? ''
            );
            verdict = evalRes.verification;
            defIdentity = evalRes.identity;
            finalVerification = verdict;
            finalIdentity = defIdentity;
            gateReason = evalRes.gateReason;
          }
          if (gateReason && !item.input.force_apply) {
            awaiting_confirmation = true;
            mismatch_file_name = item.input.file_name;
            warnings.push(
              `Definition '${item.input.file_name}' requires confirmation before loading: ${gateReason}`
            );
          } else {
            activeMaps = parsedMaps;
            loaded_definitions = true;
          }
          inspections.push({
            file_name: item.input.file_name,
            kind: item.kind,
            category: item.category,
            confidence: item.confidence,
            byte_size: item.raw.length,
            reason: item.reason,
            verification: verdict,
            detected_tables: parsedMaps.length,
            summary_label: `${parsedMaps.length} CSV definitions`,
            needs_base_address: false,
            identity_verification: defIdentity,
          });
        } catch (err) {
          errors.push(`${item.input.file_name}: ${err instanceof Error ? err.message : String(err)}`);
        }
      } else if (item.kind === 'kivi_definition_json') {
        try {
          const text = decodeUtf8OrLatin1(item.raw);
          const parsedMaps = extractKiviJsonMaps(JSON.parse(text));
          let verdict: DetailedContentVerdict | null = null;
          let defIdentity: IdentityVerification | null = null;
          let gateReason: string | null = null;
          if (activeRom) {
            const evalRes = evaluateDefinitionSafetyGateLocal(
              activeRom,
              parsedMaps,
              undefined,
              item.input.file_name,
              ''
            );
            verdict = evalRes.verification;
            defIdentity = evalRes.identity;
            finalVerification = verdict;
            finalIdentity = defIdentity;
            gateReason = evalRes.gateReason;
          }
          if (gateReason && !item.input.force_apply) {
            awaiting_confirmation = true;
            mismatch_file_name = item.input.file_name;
            warnings.push(
              `Definition '${item.input.file_name}' requires confirmation before loading: ${gateReason}`
            );
          } else {
            activeMaps = parsedMaps;
            loaded_definitions = true;
          }
          inspections.push({
            file_name: item.input.file_name,
            kind: item.kind,
            category: item.category,
            confidence: item.confidence,
            byte_size: item.raw.length,
            reason: item.reason,
            verification: verdict,
            detected_tables: parsedMaps.length,
            summary_label: `${parsedMaps.length} kivi JSON definitions`,
            needs_base_address: false,
            identity_verification: defIdentity,
          });
        } catch (err) {
          errors.push(`${item.input.file_name}: ${err instanceof Error ? err.message : String(err)}`);
        }
      } else {
        errors.push(`${item.input.file_name}: ${formatSmartFileKindLabel(item.kind)} parsing requires the desktop app`);
      }
    } else if (item.category === 'telemetry') {
      if (item.kind === 'adx') {
        try {
          const parsedAdx = parseAdxLocalPreview(item.raw);
          adxDocument = parsedAdx;
          loaded_datalog = true;
          const links: Array<[string, string]> = [];
          for (const m of activeMaps) {
            if (m.da_link_id) {
              const hit = parsedAdx.values.find(
                (v) =>
                  v.id.toLowerCase() === m.da_link_id!.toLowerCase() ||
                  v.title.toLowerCase() === m.da_link_id!.toLowerCase()
              );
              if (hit) links.push([m.id, hit.id]);
            }
            for (const ax of [m.x_axis, m.y_axis]) {
              if (ax?.da_link_id) {
                const hit = parsedAdx.values.find(
                  (v) =>
                    v.id.toLowerCase() === ax.da_link_id!.toLowerCase() ||
                    v.title.toLowerCase() === ax.da_link_id!.toLowerCase()
                );
                if (hit) links.push([`${m.id}:axis`, hit.id]);
              }
            }
          }
          adxLinks = links;
          if (links.length > 0) {
            warnings.push(
              `Auto-linked ${links.length} XDF parameter(s) to ADX '${parsedAdx.title}'`
            );
          }
          inspections.push({
            file_name: item.input.file_name,
            kind: item.kind,
            category: item.category,
            confidence: item.confidence,
            byte_size: item.raw.length,
            reason: item.reason,
            verification: null,
            detected_tables: parsedAdx.values.length,
            summary_label: `${parsedAdx.values.length} values, ${parsedAdx.commands.length} commands`,
            needs_base_address: false,
          });
        } catch (err) {
          errors.push(
            `${item.input.file_name}: ${err instanceof Error ? err.message : String(err)}`
          );
          inspections.push({
            file_name: item.input.file_name,
            kind: item.kind,
            category: item.category,
            confidence: item.confidence,
            byte_size: item.raw.length,
            reason: item.reason,
            verification: null,
            detected_tables: 0,
            summary_label: null,
            needs_base_address: false,
          });
        }
      } else {
        localDatalogCsv = decodeUtf8OrLatin1(item.raw);
        loaded_datalog = true;
        inspections.push({
          file_name: item.input.file_name,
          kind: item.kind,
          category: item.category,
          confidence: item.confidence,
          byte_size: item.raw.length,
          reason: item.reason,
          verification: null,
          detected_tables: 0,
          summary_label: null,
          needs_base_address: false,
        });
      }
    } else {
      errors.push(`Unrecognized file format: '${item.input.file_name}'`);
    }
  }

  if (!finalVerification && activeRom && activeMaps.length > 0) {
    finalVerification = verifyTablesDetailedLocal(activeRom, activeMaps);
  }

  return {
    loaded_rom,
    loaded_definitions,
    loaded_project,
    loaded_datalog,
    awaiting_confirmation,
    mismatch_file_name,
    inspections,
    session: {
      active_doc_id: null,
      loaded: Boolean(activeRom),
      size: activeRom?.length ?? 0,
      hashes: null,
      base_address: null,
      map_count: activeMaps.length,
      undo: {
        can_undo: false,
        can_redo: false,
        undo_count: 0,
        redo_count: 0,
        last_label: null,
        revision: 0,
      },
      documents: [],
    },
    maps: activeMaps,
    verification: finalVerification,
    warnings,
    errors,
    localRomBytes: loaded_rom ? activeRom : null,
    localProjectJson,
    localDatalogCsv,
    localXdfMeta,
    signature_match: signatureMatch,
    adx_document: adxDocument,
    adx_links: adxLinks,
    identity_verification: finalIdentity,
    analysis_mode: 'browser_local_fallback',
    fallback_limitations: [BROWSER_LOCAL_FALLBACK_NOTICE],
  };
}

export async function bridgeVerifyWorkspaceDefinitions(
  romData?: Uint8Array | null,
  maps: MapDef[] = []
): Promise<DetailedContentVerdict | null> {
  if (isDesktopApp()) {
    return await invoke<DetailedContentVerdict>('verify_workspace_definitions_cmd');
  }
  if (!romData || romData.length === 0) return null;
  return verifyTablesDetailedLocal(romData, maps);
}

export async function bridgeAnalyzeWorkspaceMemoryMap(
  docId?: string | null,
  romData?: Uint8Array | null,
  maps: MapDef[] = []
): Promise<RomMemoryMap | null> {
  if (isDesktopApp()) {
    return await invoke<RomMemoryMap>('analyze_workspace_memory_map_cmd', {
      docId: docId ?? null,
    });
  }
  if (!romData || romData.length === 0) return null;
  return analyzeRomMemoryMapLocal(romData, maps);
}

export async function bridgePortDefinitionsAcrossRoms(
  request: PortAcrossRomsRequest
): Promise<PortAcrossRomsOutcome | null> {
  if (!isDesktopApp()) return null;
  return await invoke<PortAcrossRomsOutcome>('port_definitions_across_roms_cmd', {
    request,
  });
}

export async function bridgeGetWorkspaceSafetyOverview(
  romData?: Uint8Array | null,
  maps: MapDef[] = []
): Promise<WorkspaceSafetyOverview | null> {
  if (isDesktopApp()) {
    return await invoke<WorkspaceSafetyOverview>('get_workspace_safety_overview_cmd');
  }
  if (!romData || romData.length === 0) return null;
  return {
    revisions: { workspace_revision: 0, rom_revision: 0, maps_revision: 0 },
    checksum_engines_total: 1,
    checksum_matches: [],
    checksum_coverage: 'unverified',
    flasher_may_be_required: false,
    verification: maps.length > 0 ? verifyTablesDetailedLocal(romData, maps) : null,
    memory_map: analyzeRomMemoryMapLocal(romData, maps),
  };
}
