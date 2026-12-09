import { invoke } from '@tauri-apps/api/core';
import { isDesktopApp, isMissingTauriHandlerError } from '../tauriRuntime.ts';
import type { BinaryHashes, MapDef } from '../../types/kivi.ts';
import { computeMd5Hex, computeSha1Hex, computeSha256Hex } from '../crypto/hashes.ts';
import {
  extractMatrixFromRom,
  extractMatrixWithStatusFromRom,
  extractRawMatrixFromRom,
  writeMatrixToRom,
} from '../matrixRom.ts';
import {
  definitionsToWorkspaceMaps,
  hydrateMapsAxesFromRom,
  parseXdfFull,
  type XdfWorkspacePayload,
} from '../xdfParser.ts';
import { verifyTablesDetailedLocal } from '../pairVerifyLocal.ts';
import { compareIdentityDetailedLocal } from '../romIdentityLocal.ts';
import { matchDefaultDefSignaturesTs } from '../xdfChecksumPatch.ts';
import type { ReconcileSourceMetaInput } from '../workspaceReconcileLocal.ts';

export { isDesktopApp, isMissingTauriHandlerError };

/**
 * Loads binary bytes into engine (Tauri IPC when available, otherwise browser memory).
 */
export async function bridgeLoadBinData(
  data: Uint8Array,
  fallbackHashes?: BinaryHashes
): Promise<BinaryHashes> {
  if (isDesktopApp()) {
    try {
      return await invoke<BinaryHashes>('load_bin_raw', data);
    } catch (err) {
      if (!isMissingTauriHandlerError(err)) throw err;
      console.warn('Tauri load_bin_raw handler unavailable, falling back:', err);
    }
  }

  if (fallbackHashes) return fallbackHashes;

  return {
    md5: computeMd5Hex(data),
    sha1: computeSha1Hex(data),
    sha256: computeSha256Hex(data),
  };
}

/**
 * Parses XDF XML definition content via Tauri IPC or browser-native XDF parser.
 */
export async function bridgeParseXdf(
  xml: string,
  fallbackDefs: MapDef[] = [],
  romData: Uint8Array | null = null,
  options?: { fileName?: string; forceApply?: boolean }
): Promise<MapDef[]> {
  if (isDesktopApp()) {
    try {
      return await invoke<MapDef[]>('parse_xdf_content', { xml });
    } catch (err) {
      if (!isMissingTauriHandlerError(err)) {
        throw err instanceof Error ? err : new Error(String(err));
      }
      console.warn('Tauri parse_xdf_content handler unavailable, falling back:', err);
    }
  }
  const defs = parseXdfFull(xml);
  const parsedMaps = definitionsToWorkspaceMaps(defs);
  if (parsedMaps.length === 0 && fallbackDefs.length > 0) {
    return fallbackDefs;
  }
  if (romData && romData.length > 0 && !options?.forceApply) {
    const verification = verifyTablesDetailedLocal(romData, parsedMaps);
    const identity = compareIdentityDetailedLocal(
      romData,
      options?.fileName ?? '',
      defs.header?.title ?? ''
    );
    const sig = defs.patches?.length
      ? matchDefaultDefSignaturesTs(romData, defs.patches)
      : null;
    const unconfirmedWarn =
      verification.match_level === 'warning' &&
      identity.status !== 'confirmed' &&
      !sig?.matched;
    if (
      (sig?.has_signatures && !sig.matched) ||
      identity.status === 'conflict' ||
      verification.match_level === 'mismatch' ||
      unconfirmedWarn
    ) {
      const reasons: string[] = [];
      if (sig?.has_signatures && !sig.matched) reasons.push('Default Def Signature mismatch');
      if (identity.status === 'conflict') reasons.push(identity.conflict_detail ?? 'ECU identity conflict');
      if (verification.match_level === 'mismatch' || unconfirmedWarn) reasons.push(verification.summary);
      throw new Error(`Blocked unsafe XDF load: ${reasons.join('; ')}`);
    }
  }
  return romData ? hydrateMapsAxesFromRom(parsedMaps, romData) : parsedMaps;
}

/**
 * Loads full XDF workspace payload (maps, constants, flags, patches, checksums, functions).
 */
export async function bridgeLoadXdfWorkspace(
  xml: string,
  romData: Uint8Array | null = null,
  options?: { fileName?: string; forceApply?: boolean }
): Promise<XdfWorkspacePayload> {
  if (isDesktopApp()) {
    try {
      return await invoke<XdfWorkspacePayload>('load_xdf_workspace', {
        xmlContent: xml,
        fileName: options?.fileName ?? null,
        forceApply: options?.forceApply ?? false,
      });
    } catch (err) {
      if (!isMissingTauriHandlerError(err)) {
        throw err instanceof Error ? err : new Error(String(err));
      }
      console.warn('Tauri load_xdf_workspace handler unavailable, falling back:', err);
    }
  }
  const defs = parseXdfFull(xml);
  const rawMaps = definitionsToWorkspaceMaps(defs);
  let sig: import('../../types/kivi.ts').SignatureMatchResult | null = null;
  let verification: import('../pairVerifyLocal.ts').DetailedContentVerdict | null = null;
  let identity: import('../romIdentityLocal.ts').IdentityVerification | null = null;
  if (romData && romData.length > 0) {
    verification = verifyTablesDetailedLocal(romData, rawMaps);
    identity = compareIdentityDetailedLocal(
      romData,
      options?.fileName ?? '',
      defs.header?.title ?? ''
    );
    sig = defs.patches?.length ? matchDefaultDefSignaturesTs(romData, defs.patches) : null;
    if (!options?.forceApply) {
      const unconfirmedWarn =
        verification.match_level === 'warning' &&
        identity.status !== 'confirmed' &&
        !sig?.matched;
      const reasons: string[] = [];
      if (sig?.has_signatures && !sig.matched) {
        reasons.push('Default Def Signature check failed against loaded ROM bytes');
      }
      if (identity.status === 'conflict') {
        reasons.push(
          identity.conflict_detail ?? 'ECU/variant identity conflict between ROM and definition'
        );
      }
      if (verification.match_level === 'mismatch') {
        reasons.push(`Content verification mismatch (${verification.summary})`);
      } else if (unconfirmedWarn) {
        reasons.push(
          `Content verification warning without confirmed identity/signature (${verification.summary})`
        );
      }
      if (reasons.length > 0) {
        throw new Error(`Blocked unsafe XDF load: ${reasons.join('; ')}`);
      }
    }
  }
  return {
    maps: romData ? hydrateMapsAxesFromRom(rawMaps, romData) : rawMaps,
    patches: defs.patches ?? [],
    checksums: defs.checksums ?? [],
    functions: defs.functions ?? [],
    header: defs.header,
    lookup_tables: defs.lookup_tables,
    sync_groups: defs.sync_groups,
    includes: defs.includes,
    include_overrides: defs.include_overrides,
    merges: defs.merges,
    signature_match: sig,
    verification,
    identity_verification: identity,
  };
}

/**
 * Unloads active XDF / definition maps on desktop backend while preserving loaded ROM bytes and Blind/Custom maps.
 */
export async function bridgeUnloadWorkspaceDefinitions(): Promise<MapDef[] | null> {
  if (!isDesktopApp()) return null;
  try {
    return await invoke<MapDef[]>('unload_workspace_definitions');
  } catch (err) {
    if (!isMissingTauriHandlerError(err)) {
      throw err instanceof Error ? err : new Error(String(err));
    }
    console.warn('Tauri unload_workspace_definitions handler unavailable, falling back:', err);
    return null;
  }
}

/**
 * Resolves a workspace multi-source map conflict on the active ROM document.
 */
export async function bridgeResolveMapConflict(
  targetMapId: string,
  chosenSourceId: string,
  keepAlternate: boolean,
  fallbackMaps?: MapDef[]
): Promise<MapDef[]> {
  if (isDesktopApp()) {
    try {
      return await invoke<MapDef[]>('resolve_map_conflict_cmd', {
        targetMapId,
        chosenSourceId,
        keepAlternate,
      });
    } catch (err) {
      if (!isMissingTauriHandlerError(err)) throw err;
    }
  }
  const maps: MapDef[] = (fallbackMaps ?? []).map((m) => ({
    ...m,
    source_records: (m.source_records ?? []).map((s) => ({ ...s })),
    conflict_records: (m.conflict_records ?? []).map((c) => ({ ...c })),
    verification_stamp: m.verification_stamp
      ? {
          ...m.verification_stamp,
          stale_reasons: [...(m.verification_stamp.stale_reasons ?? [])],
          invalidated_dimensions: [...(m.verification_stamp.invalidated_dimensions ?? [])],
          history: [...(m.verification_stamp.history ?? [])],
        }
      : m.verification_stamp,
  }));
  const targetIdx = maps.findIndex((m) => m.id === targetMapId);
  if (targetIdx < 0) return maps;
  const target = maps[targetIdx];
  const otherIds = new Set(
    (target.conflict_records ?? []).map((c) => c.other_map_id).filter((id) => id !== targetMapId)
  );
  const targetHasSource = (target.source_records ?? []).some((s) => s.source_id === chosenSourceId);
  const altIdx = !targetHasSource
    ? maps.findIndex(
        (m, idx) =>
          idx !== targetIdx &&
          otherIds.has(m.id) &&
          (m.source_records ?? []).some((s) => s.source_id === chosenSourceId)
      )
    : -1;

  if (altIdx >= 0) {
    const chosen = maps[altIdx];
    const combinedSources = [...(target.source_records ?? [])].map((s) => ({
      ...s,
      is_active: false,
    }));
    for (const src of chosen.source_records ?? []) {
      const next = { ...src, is_active: src.source_id === chosenSourceId };
      const existingIdx = combinedSources.findIndex((x) => x.source_id === src.source_id);
      if (existingIdx >= 0) combinedSources[existingIdx] = next;
      else combinedSources.push(next);
    }
    const prevStamp = target.verification_stamp;
    const prevHist = prevStamp?.history ? [...prevStamp.history] : [];
    if (prevStamp && !prevStamp.stale && prevStamp.status) {
      prevHist.push({
        rom_revision: prevStamp.rom_revision,
        maps_revision: prevStamp.maps_revision,
        status: prevStamp.status,
        reason: prevStamp.reason ?? '',
        verified_at_ms: prevStamp.verified_at_ms,
      });
    }
    const updated: MapDef = {
      ...chosen,
      id: target.id,
      canonical_key: undefined,
      source_records: combinedSources,
      conflict_records: (target.conflict_records ?? []).map((c) =>
        c.other_map_id === chosen.id
          ? { ...c, resolved: true, resolved_source_id: chosenSourceId }
          : c
      ),
      verification_stamp: prevStamp
        ? {
            ...prevStamp,
            stale: true,
            status: 'stale',
            history: prevHist.slice(-10),
            stale_reasons: Array.from(
              new Set([...(prevStamp.stale_reasons ?? []), 'conflict_resolved'])
            ),
          }
        : prevStamp,
    };
    maps[targetIdx] = updated;
    if (!keepAlternate) {
      const deletedId = chosen.id;
      maps.splice(altIdx, 1);
      for (const m of maps) {
        if (m.id !== updated.id && m.conflict_records) {
          m.conflict_records = m.conflict_records.filter((c) => c.other_map_id !== deletedId);
        }
      }
    } else {
      maps[altIdx] = {
        ...maps[altIdx],
        conflict_records: (maps[altIdx].conflict_records ?? []).map((c) =>
          c.other_map_id === target.id
            ? { ...c, resolved: true, resolved_source_id: chosenSourceId }
            : c
        ),
      };
    }
    return maps;
  }

  if (!targetHasSource) {
    throw new Error(`Source '${chosenSourceId}' not found on map '${targetMapId}' or its conflicts`);
  }

  target.source_records = (target.source_records ?? []).map((s) => ({
    ...s,
    is_active: s.source_id === chosenSourceId,
  }));
  target.conflict_records = (target.conflict_records ?? []).map((c) => ({
    ...c,
    resolved: true,
    resolved_source_id: chosenSourceId,
  }));
  if (!keepAlternate && otherIds.size > 0) {
    const altSources: NonNullable<MapDef['source_records']> = [];
    for (const m of maps) {
      if (otherIds.has(m.id) && m.id !== targetMapId) {
        for (const r of m.source_records ?? []) {
          altSources.push({ ...r, is_active: false });
        }
      }
    }
    for (const r of altSources) {
      if (!(target.source_records ?? []).some((x) => x.source_id === r.source_id)) {
        target.source_records.push(r);
      }
    }
    const filtered = maps.filter((m) => m.id === targetMapId || !otherIds.has(m.id));
    for (const m of filtered) {
      if (m.id !== targetMapId && m.conflict_records) {
        m.conflict_records = m.conflict_records.filter((c) => !otherIds.has(c.other_map_id));
      }
    }
    return filtered;
  }
  if (keepAlternate && otherIds.size > 0) {
    for (const m of maps) {
      if (otherIds.has(m.id) && m.conflict_records) {
        m.conflict_records = m.conflict_records.map((c) =>
          c.other_map_id === targetMapId
            ? { ...c, resolved: true, resolved_source_id: chosenSourceId }
            : c
        );
      }
    }
  }
  return maps;
}

/**
 * Incrementally reconciles newly added maps on desktop backend against active workspace maps
 * without evicting sibling items from the same source.
 */
export async function bridgeReconcileWorkspaceMaps(
  incoming: MapDef[],
  sourceMeta?: ReconcileSourceMetaInput
): Promise<MapDef[] | null> {
  if (!isDesktopApp()) return null;
  try {
    return await invoke<MapDef[]>('reconcile_workspace_maps_cmd', {
      incoming,
      sourceId: sourceMeta?.sourceId ?? null,
      sourceName: sourceMeta?.sourceName ?? null,
      sourceFormat: sourceMeta?.sourceFormat ?? null,
      authoritative: sourceMeta?.authoritative ?? null,
    });
  } catch (err) {
    if (isMissingTauriHandlerError(err)) {
      console.warn('Tauri reconcile_workspace_maps_cmd handler unavailable, falling back:', err);
      return null;
    }
    throw err instanceof Error ? err : new Error(String(err));
  }
}

/**
 * Hydrates ROM-embedded and linked X/Y axis values & labels from the active ROM buffer.
 */
export async function bridgeHydrateWorkspaceAxes(
  maps: MapDef[],
  romData: Uint8Array | null
): Promise<MapDef[]> {
  if (isDesktopApp()) {
    try {
      return await invoke<MapDef[]>('hydrate_workspace_axes', { maps });
    } catch (err) {
      if (!isMissingTauriHandlerError(err)) {
        throw err instanceof Error ? err : new Error(String(err));
      }
      console.warn('Tauri hydrate_workspace_axes handler unavailable, falling back:', err);
    }
  }
  return romData ? hydrateMapsAxesFromRom(maps, romData) : maps;
}

/**
 * Extracts raw unscaled ROM numeric values for a given map definition.
 */
export async function bridgeExtractMapRawMatrix(
  mapDef: MapDef,
  romData: Uint8Array | null
): Promise<number[][]> {
  if (isDesktopApp()) {
    try {
      return await invoke<number[][]>('extract_map_raw_matrix', { mapDef });
    } catch (err) {
      if (!isMissingTauriHandlerError(err)) {
        throw err instanceof Error ? err : new Error(String(err));
      }
      console.warn('Tauri extract_map_raw_matrix handler unavailable, falling back:', err);
    }
  }
  return romData ? extractRawMatrixFromRom(romData, mapDef) : [];
}

const MAX_BINARY_MATRIX_CELLS = 65_536;

/**
 * Decodes `[rows:u32_le][cols:u32_le][rows*cols f64_le]` binary matrix IPC buffer.
 */
export function decodeBinaryF64Matrix(payload: ArrayBuffer | Uint8Array): number[][] | null {
  const bytes = payload instanceof Uint8Array ? payload : new Uint8Array(payload);
  if (bytes.byteLength < 8) return null;
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const rows = view.getUint32(0, true);
  const cols = view.getUint32(4, true);
  const cells = rows * cols;
  const expected = 8 + cells * 8;
  if (
    rows > MAX_BINARY_MATRIX_CELLS ||
    cols > MAX_BINARY_MATRIX_CELLS ||
    cells > MAX_BINARY_MATRIX_CELLS ||
    bytes.byteLength !== expected
  ) {
    return null;
  }
  const out: number[][] = new Array(rows);
  let offset = 8;
  for (let r = 0; r < rows; r++) {
    const row = new Array<number>(cols);
    for (let c = 0; c < cols; c++) {
      row[c] = view.getFloat64(offset, true);
      offset += 8;
    }
    out[r] = row;
  }
  return out;
}

/**
 * Decodes `KMS\x01` 2-plane binary matrix status IPC buffer (`eng` with `NaN` for failed cells + `raw` + UTF-8 error).
 */
export function decodeBinaryMatrixWithStatus(
  payload: ArrayBuffer | Uint8Array
): BridgeMatrixExtractionResult | null {
  const bytes = payload instanceof Uint8Array ? payload : new Uint8Array(payload);
  if (bytes.byteLength < 16) return null;
  if (bytes[0] !== 0x4b || bytes[1] !== 0x4d || bytes[2] !== 0x53 || bytes[3] !== 0x01) {
    return null;
  }
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const rows = view.getUint32(4, true);
  const cols = view.getUint32(8, true);
  const errLen = view.getUint32(12, true);
  const cells = rows * cols;
  if (
    rows > MAX_BINARY_MATRIX_CELLS ||
    cols > MAX_BINARY_MATRIX_CELLS ||
    cells > MAX_BINARY_MATRIX_CELLS
  ) {
    return null;
  }
  const engOffset = 16;
  const rawOffset = engOffset + cells * 8;
  const errOffset = rawOffset + cells * 8;
  if (bytes.byteLength !== errOffset + errLen) return null;

  const matrix: number[][] = new Array(rows);
  const engineeringMatrix: Array<Array<number | null>> = new Array(rows);
  const rawMatrix: number[][] = new Array(rows);
  const failedCells: Array<[number, number]> = [];
  let idx = 0;
  for (let r = 0; r < rows; r++) {
    const mRow = new Array<number>(cols);
    const engRow = new Array<number | null>(cols);
    const rRow = new Array<number>(cols);
    for (let c = 0; c < cols; c++) {
      const engVal = view.getFloat64(engOffset + idx * 8, true);
      const rawVal = view.getFloat64(rawOffset + idx * 8, true);
      rRow[c] = rawVal;
      if (Number.isFinite(engVal)) {
        mRow[c] = engVal;
        engRow[c] = engVal;
      } else {
        mRow[c] = 0;
        engRow[c] = null;
        failedCells.push([r, c]);
      }
      idx++;
    }
    matrix[r] = mRow;
    engineeringMatrix[r] = engRow;
    rawMatrix[r] = rRow;
  }

  let conversionError: string | null = null;
  if (errLen > 0) {
    conversionError = new TextDecoder().decode(bytes.subarray(errOffset, errOffset + errLen));
  }

  return {
    matrix,
    engineeringMatrix,
    rawMatrix,
    failedCells,
    conversionError,
  };
}

/**
 * Extracts 2D matrix for a given map definition from active ROM.
 */
export async function bridgeExtractMapMatrix(
  mapDef: MapDef,
  romData: Uint8Array | null
): Promise<number[][]> {
  if (isDesktopApp()) {
    if (mapDef.rows * mapDef.cols >= 64) {
      try {
        const raw = await invoke<unknown>('extract_map_matrix_f64_raw', { mapDef });
        if (raw instanceof ArrayBuffer || raw instanceof Uint8Array) {
          const decoded = decodeBinaryF64Matrix(raw);
          if (decoded) return decoded;
        }
      } catch (binErr) {
        if (!isMissingTauriHandlerError(binErr)) {
          throw binErr instanceof Error ? binErr : new Error(String(binErr));
        }
      }
    }
    try {
      return await invoke<number[][]>('extract_map_matrix', { mapDef });
    } catch (err) {
      if (!isMissingTauriHandlerError(err)) {
        throw err instanceof Error ? err : new Error(String(err));
      }
      console.warn('Tauri extract_map_matrix handler unavailable, falling back:', err);
    }
  }
  return romData ? extractMatrixFromRom(romData, mapDef) : [];
}

export interface BridgeMatrixExtractionResult {
  matrix: number[][];
  engineeringMatrix: Array<Array<number | null>>;
  rawMatrix: number[][] | null;
  failedCells: Array<[number, number]>;
  conversionError: string | null;
}

interface TauriMatrixExtractionStatusPayload {
  matrix: number[][];
  engineering_matrix: Array<Array<number | null>>;
  raw_matrix: number[][];
  failed_cells: Array<[number, number]>;
  conversion_error: string | null;
}

/**
 * Extracts 2D engineering/raw matrices plus explicit conversion/bounds status.
 * Never places raw ROM values into the engineering matrix when scaling fails.
 */
export async function bridgeExtractMapMatrixWithStatus(
  mapDef: MapDef,
  romData: Uint8Array | null,
  allMaps?: MapDef[]
): Promise<BridgeMatrixExtractionResult> {
  if (isDesktopApp()) {
    if (mapDef.rows * mapDef.cols >= 64) {
      try {
        const raw = await invoke<unknown>('extract_map_matrix_with_status_raw', { mapDef });
        if (raw instanceof ArrayBuffer || raw instanceof Uint8Array) {
          const decoded = decodeBinaryMatrixWithStatus(raw);
          if (decoded) return decoded;
        }
      } catch (binErr) {
        if (!isMissingTauriHandlerError(binErr)) {
          return {
            matrix: [],
            engineeringMatrix: [],
            rawMatrix: null,
            failedCells: [],
            conversionError:
              binErr instanceof Error
                ? binErr.message
                : typeof binErr === 'string'
                  ? binErr
                  : String(binErr),
          };
        }
      }
    }
    try {
      const payload = await invoke<TauriMatrixExtractionStatusPayload>(
        'extract_map_matrix_with_status',
        { mapDef }
      );
      if (payload && Array.isArray(payload.engineering_matrix)) {
        return {
          matrix: payload.matrix,
          engineeringMatrix: payload.engineering_matrix,
          rawMatrix: payload.raw_matrix,
          failedCells: payload.failed_cells ?? [],
          conversionError: payload.conversion_error ?? null,
        };
      }
    } catch (statusErr) {
      const statusMsg =
        statusErr instanceof Error
          ? statusErr.message
          : typeof statusErr === 'string'
            ? statusErr
            : String(statusErr);
      if (!isMissingTauriHandlerError(statusErr)) {
        return {
          matrix: [],
          engineeringMatrix: [],
          rawMatrix: null,
          failedCells: [],
          conversionError: statusMsg,
        };
      }
    }

    try {
      const matrix = await invoke<number[][]>('extract_map_matrix', { mapDef });
      return {
        matrix,
        engineeringMatrix: matrix.map((row) => row.map((v) => (Number.isFinite(v) ? v : null))),
        rawMatrix: null,
        failedCells: [],
        conversionError: null,
      };
    } catch (err) {
      const msg = err instanceof Error ? err.message : typeof err === 'string' ? err : String(err);
      if (romData && isMissingTauriHandlerError(err)) {
        return extractMatrixWithStatusFromRom(romData, mapDef, allMaps);
      }
      return {
        matrix: [],
        engineeringMatrix: [],
        rawMatrix: null,
        failedCells: [],
        conversionError: msg,
      };
    }
  }
  return romData
    ? extractMatrixWithStatusFromRom(romData, mapDef, allMaps)
    : {
        matrix: [],
        engineeringMatrix: [],
        rawMatrix: null,
        failedCells: [],
        conversionError: null,
      };
}

/**
 * Extracts original (stock baseline) 2D matrix for delta/baseline comparisons.
 */
export async function bridgeExtractOriginalMapMatrix(
  mapDef: MapDef,
  originalRomData: Uint8Array | null,
  allMaps?: MapDef[]
): Promise<number[][]> {
  if (isDesktopApp()) {
    if (mapDef.rows * mapDef.cols >= 64) {
      try {
        const raw = await invoke<unknown>('extract_original_map_matrix_f64_raw', { mapDef });
        if (raw instanceof ArrayBuffer || raw instanceof Uint8Array) {
          const decoded = decodeBinaryF64Matrix(raw);
          if (decoded) return decoded;
        }
      } catch (binErr) {
        if (!isMissingTauriHandlerError(binErr)) {
          throw binErr instanceof Error ? binErr : new Error(String(binErr));
        }
      }
    }
    try {
      return await invoke<number[][]>('extract_original_map_matrix', { mapDef });
    } catch (err) {
      if (!isMissingTauriHandlerError(err)) {
        throw err instanceof Error ? err : new Error(String(err));
      }
      console.warn('Tauri extract_original_map_matrix handler unavailable, falling back:', err);
    }
  }
  return originalRomData ? extractMatrixFromRom(originalRomData, mapDef, allMaps) : [];
}

/**
 * Writes updated 2D matrix back into ROM on desktop and returns the mutation outcome.
 */
export async function bridgeUpdateMapMatrixWithOutcome(
  mapDef: MapDef,
  matrix: number[][],
  expectedDocId?: string | null
): Promise<import('./windowBridge.ts').PatchCommitOutcome | null> {
  if (!isDesktopApp()) return null;
  const raw = await invoke('update_map_matrix', {
    mapDef,
    matrix,
    ...(expectedDocId != null ? { expectedDocId } : {}),
  });
  return (raw as import('./windowBridge.ts').PatchCommitOutcome | null) ?? null;
}

/**
 * Writes updated 2D matrix back into ROM.
 */
export async function bridgeUpdateMapMatrix(
  mapDef: MapDef,
  matrix: number[][],
  romData: Uint8Array | null,
  expectedDocId?: string | null,
  allMaps?: MapDef[]
): Promise<Uint8Array | null> {
  if (isDesktopApp()) {
    await bridgeUpdateMapMatrixWithOutcome(mapDef, matrix, expectedDocId);
    return null;
  }
  if (allMaps) {
    return romData ? writeMatrixToRom(romData, mapDef, matrix, allMaps) : null;
  }
  return romData ? writeMatrixToRom(romData, mapDef, matrix) : null;
}

/**
 * Verifies Honda Keihin checksum.
 */
export async function bridgeVerifyChecksum(romData: Uint8Array | null): Promise<boolean> {
  if (isDesktopApp()) {
    try {
      return await invoke<boolean>('verify_checksum_keihin');
    } catch (err) {
      if (!isMissingTauriHandlerError(err)) {
        throw err instanceof Error ? err : new Error(String(err));
      }
      console.warn('Tauri verify_checksum_keihin handler unavailable, falling back:', err);
    }
  }

  if (!romData || romData.length === 0) return false;
  let sum = 0;
  for (let i = 0; i < romData.length; i++) {
    sum = (sum + romData[i]) & 0xff;
  }
  return sum === 0;
}

/**
 * Fixes Honda Keihin checksum (last byte 2's complement).
 */
export async function bridgeFixChecksum(
  romData: Uint8Array | null,
  expectedDocId?: string | null
): Promise<{ ok: boolean; data?: Uint8Array }> {
  if (isDesktopApp()) {
    try {
      const ok = await invoke<boolean>('fix_checksum_keihin', {
        expectedDocId: expectedDocId ?? null,
      });
      return { ok };
    } catch (err) {
      if (!isMissingTauriHandlerError(err)) {
        throw err instanceof Error ? err : new Error(String(err));
      }
      console.warn('Tauri fix_checksum_keihin handler unavailable, falling back:', err);
    }
  }

  if (!romData || romData.length < 1024) {
    return { ok: false };
  }

  const nextRom = new Uint8Array(romData);
  let partialSum = 0;
  for (let i = 0; i < nextRom.length - 1; i++) {
    partialSum = (partialSum + nextRom[i]) & 0xff;
  }
  nextRom[nextRom.length - 1] = (0x100 - partialSum) & 0xff;
  return { ok: true, data: nextRom };
}

/**
 * A single byte-level difference between the active ROM and a reference buffer.
 */
export interface VerifyDifferencePayload {
  offset: number;
  expected_local_byte: number;
  actual_chip_byte: number;
}

/**
 * Result of comparing the active ROM buffer against a reference (e.g. a backup).
 */
export interface RomVerificationReport {
  matches: boolean;
  difference_count: number;
  differences: VerifyDifferencePayload[];
  reference_is_blank: boolean;
  active_len: number;
  reference_len: number;
}

/**
 * Compares the active ROM buffer against a reference buffer.
 *
 * Pure in-memory comparison; no hardware access. Falls back to an equivalent
 * browser-side comparison when the Tauri backend is unavailable.
 */
export async function bridgeVerifyRomAgainstReference(
  referenceData: Uint8Array | null,
  activeRom: Uint8Array | null,
  maxDifferences = 32
): Promise<RomVerificationReport | null> {
  if (isDesktopApp()) {
    try {
      return await invoke<RomVerificationReport>('verify_rom_against_reference', {
        referenceData: referenceData ? Array.from(referenceData) : [],
        maxDifferences,
      });
    } catch (err) {
      if (!isMissingTauriHandlerError(err)) {
        throw err instanceof Error ? err : new Error(String(err));
      }
      console.warn('Tauri verify_rom_against_reference handler unavailable, falling back:', err);
    }
  }

  if (!activeRom) return null;
  const reference = referenceData ?? new Uint8Array(0);
  const cmpLen = Math.min(activeRom.length, reference.length);
  const differences: VerifyDifferencePayload[] = [];

  for (let offset = 0; offset < cmpLen; offset++) {
    if (activeRom[offset] !== reference[offset]) {
      differences.push({
        offset,
        expected_local_byte: activeRom[offset],
        actual_chip_byte: reference[offset],
      });
      if (differences.length >= maxDifferences) break;
    }
  }

  if (activeRom.length !== reference.length && differences.length === 0) {
    differences.push({
      offset: cmpLen,
      expected_local_byte: activeRom[cmpLen] ?? 0,
      actual_chip_byte: reference[cmpLen] ?? 0,
    });
  }

  return {
    matches: differences.length === 0,
    difference_count: differences.length,
    differences,
    reference_is_blank: reference.every((b) => b === 0xff),
    active_len: activeRom.length,
    reference_len: reference.length,
  };
}

/**
 * A single sector entry in a differential flash plan.
 */
export interface SectorPlanEntry {
  sector_index: number;
  start_address: number;
  length: number;
  is_modified: boolean;
  modified_bytes_count: number;
}

/**
 * Result of planning which sectors differ between two ROM buffers.
 */
export interface DifferentialPlanReport {
  sectors: SectorPlanEntry[];
  total_bytes_to_flash: number;
  rom_len: number;
  modified_sector_count: number;
}

/**
 * Plans which sectors differ between `tunedData` and the active ROM (`stockRom`).
 *
 * Read-only analysis; produces no erase or write command. Falls back to an
 * equivalent browser-side planner when the Tauri backend is unavailable.
 * Returns `null` when the buffers differ in length.
 */
export async function bridgePlanDifferentialFlash(
  tunedData: Uint8Array,
  stockRom: Uint8Array | null,
  sectorSizes: number[]
): Promise<DifferentialPlanReport | null> {
  if (isDesktopApp()) {
    try {
      return await invoke<DifferentialPlanReport>('plan_differential_flash_raw', tunedData, {
        headers: {
          'x-sector-sizes': sectorSizes.join(','),
        },
      });
    } catch (err) {
      if (!isMissingTauriHandlerError(err)) {
        throw err instanceof Error ? err : new Error(String(err));
      }
      console.warn('Tauri plan_differential_flash_raw handler unavailable, falling back:', err);
    }
  }

  if (!stockRom || stockRom.length !== tunedData.length) return null;

  const sectors: SectorPlanEntry[] = [];
  let currentOffset = 0;

  for (let idx = 0; idx < sectorSizes.length; idx++) {
    if (currentOffset >= tunedData.length) break;

    const endOffset = Math.min(currentOffset + sectorSizes[idx], tunedData.length);
    let diffCount = 0;
    for (let i = currentOffset; i < endOffset; i++) {
      if (stockRom[i] !== tunedData[i]) diffCount++;
    }

    sectors.push({
      sector_index: idx,
      start_address: currentOffset,
      length: endOffset - currentOffset,
      is_modified: diffCount > 0,
      modified_bytes_count: diffCount,
    });

    currentOffset = endOffset;
  }

  const totalBytesToFlash = sectors
    .filter((s) => s.is_modified)
    .reduce((sum, s) => sum + s.length, 0);

  return {
    sectors,
    total_bytes_to_flash: totalBytesToFlash,
    rom_len: stockRom.length,
    modified_sector_count: sectors.filter((s) => s.is_modified).length,
  };
}

/**
 * A single flash block in a target description.
 */
export interface FlashBlockEntry {
  start_address: number;
  length: number;
  block_type: string;
  write_safe: boolean;
}

/**
 * Description of a NOR flash target resolved from a JEDEC id.
 */
export interface FlashTargetReport {
  jedec_id: number;
  model_name: string;
  total_size_bytes: number;
  blocks: FlashBlockEntry[];
  boot_block_count: number;
  write_safe_block_count: number;
}

/** Known-chip table mirroring `kivi_core::flash_target`. */
const FLASH_TARGETS: Record<number, { name: string; size: number; blocks: [number, number, string][] }> = {
  0x00892274: {
    name: 'Intel 28F200BX 256KiB',
    size: 262144,
    blocks: [
      [0x00000, 0x04000, 'Boot'],
      [0x04000, 0x02000, 'Parameter'],
      [0x06000, 0x02000, 'Parameter'],
      [0x08000, 0x18000, 'Calibration'],
      [0x20000, 0x20000, 'OperatingSystem'],
    ],
  },
  0x00892275: {
    name: 'Intel 28F200BX 256KiB',
    size: 262144,
    blocks: [
      [0x00000, 0x04000, 'Boot'],
      [0x04000, 0x02000, 'Parameter'],
      [0x06000, 0x02000, 'Parameter'],
      [0x08000, 0x18000, 'Calibration'],
      [0x20000, 0x20000, 'OperatingSystem'],
    ],
  },
  0x00894471: {
    name: 'Intel 28F400B 512KiB',
    size: 524288,
    blocks: [
      [0x00000, 0x04000, 'Boot'],
      [0x04000, 0x02000, 'Parameter'],
      [0x06000, 0x02000, 'Parameter'],
      [0x08000, 0x18000, 'Calibration'],
      [0x20000, 0x20000, 'OperatingSystem'],
      [0x40000, 0x20000, 'OperatingSystem'],
      [0x60000, 0x20000, 'OperatingSystem'],
    ],
  },
  0x00012258: {
    name: 'AMD Am29F400BT 512KiB Top-Boot',
    size: 524288,
    blocks: [
      [0x00000, 0x10000, 'OperatingSystem'],
      [0x10000, 0x10000, 'OperatingSystem'],
      [0x20000, 0x10000, 'OperatingSystem'],
      [0x30000, 0x10000, 'Calibration'],
      [0x70000, 0x08000, 'Parameter'],
      [0x78000, 0x04000, 'Parameter'],
      [0x7c000, 0x04000, 'Boot'],
    ],
  },
  0x000122d7: {
    name: 'AMD Am29F800BB 1024KiB Bottom-Boot',
    size: 1048576,
    blocks: [
      [0x00000, 0x04000, 'Boot'],
      [0x04000, 0x02000, 'Parameter'],
      [0x06000, 0x02000, 'Parameter'],
      [0x08000, 0x18000, 'Calibration'],
      [0x20000, 0x20000, 'OperatingSystem'],
      [0x40000, 0x40000, 'OperatingSystem'],
      [0x80000, 0x80000, 'OperatingSystem'],
    ],
  },
};

/**
 * Describes a NOR flash target from its JEDEC id.
 *
 * Read-only metadata lookup. Returns `null` for unknown ids.
 */
export async function bridgeDescribeFlashTarget(
  chipId: number
): Promise<FlashTargetReport | null> {
  if (isDesktopApp()) {
    try {
      return await invoke<FlashTargetReport>('describe_flash_target', { chipId });
    } catch (err) {
      if (!isMissingTauriHandlerError(err)) {
        throw err instanceof Error ? err : new Error(String(err));
      }
      console.warn('Tauri describe_flash_target handler unavailable, falling back:', err);
    }
  }

  const entry = FLASH_TARGETS[chipId];
  if (!entry) return null;

  const blocks: FlashBlockEntry[] = entry.blocks.map(([start, len, type]) => ({
    start_address: start,
    length: len,
    block_type: type,
    write_safe: type !== 'Boot',
  }));

  return {
    jedec_id: chipId,
    model_name: entry.name,
    total_size_bytes: entry.size,
    blocks,
    boot_block_count: blocks.filter((b) => b.block_type === 'Boot').length,
    write_safe_block_count: blocks.filter((b) => b.write_safe).length,
  };
}

/**
 * Result of a pure checksum computation.
 */

/**
 * Saves binary ROM data.
 */
export async function bridgeSaveBinData(
  romData: Uint8Array | null
): Promise<Uint8Array | null> {
  if (isDesktopApp()) {
    const buf = await invoke<ArrayBuffer>('save_bin_raw');
    return new Uint8Array(buf);
  }
  return romData;
}

/**
 * Reads the loaded ROM's base address, or `null` when unknown.
 *
 * The browser fallback returns `null`: there is no authoritative store outside
 * the desktop backend, and inventing an address would defeat the purpose.
 */
export async function bridgeGetRomBaseAddress(): Promise<number | null> {
  if (isDesktopApp()) {
    try {
      return await invoke<number | null>('get_rom_base_address');
    } catch (err) {
      if (!isMissingTauriHandlerError(err)) {
        throw err instanceof Error ? err : new Error(String(err));
      }
      console.warn('Tauri get_rom_base_address handler unavailable, falling back:', err);
    }
  }
  return null;
}

/**
 * States the loaded ROM's base address. `null` clears it back to unknown.
 *
 * Returns whether the backend accepted the value. The browser fallback cannot
 * persist it and reports `false` rather than pretending it succeeded.
 */
export async function bridgeSetRomBaseAddress(base: number | null): Promise<boolean> {
  if (isDesktopApp()) {
    try {
      await invoke('set_rom_base_address', { base });
      return true;
    } catch (err) {
      if (!isMissingTauriHandlerError(err)) {
        throw err instanceof Error ? err : new Error(String(err));
      }
      console.warn('Tauri set_rom_base_address handler unavailable, falling back:', err);
    }
  }
  return false;
}

/**
 * Parses a user-entered base address.
 *
 * Accepts an optional `0x` prefix and surrounding whitespace. Empty input means
 * "unknown" and yields `null`. Anything that is not a valid `u32` is rejected
 * with an actionable message rather than silently coerced.
 */
export function parseBaseAddressInput(
  raw: string
): { ok: true; value: number | null } | { ok: false; error: string } {
  const text = raw.trim();
  if (text === '') return { ok: true, value: null };

  const body = /^0x/i.test(text) ? text.slice(2) : text;
  if (body === '' || !/^[0-9a-fA-F]+$/.test(body)) {
    return { ok: false, error: 'Enter a hexadecimal address, or leave empty for unknown.' };
  }

  const value = parseInt(body, 16);
  if (!Number.isFinite(value) || value < 0 || value > 0xffffffff) {
    return { ok: false, error: 'Address must fit in 32 bits (0x00000000-0xFFFFFFFF).' };
  }
  return { ok: true, value };
}
