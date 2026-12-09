import React, { useEffect, useMemo, useRef, useState } from 'react';
import { Binary, Check, Grid, Lock, Minus, Plus, RotateCcw, Settings2, Sliders, ToggleLeft } from 'lucide-react';
import type { MapDef, ValueLookupTableDef } from '../../types/kivi';
import { resolveWritableSyncPeers } from '../../lib/xdfParser';
import { useMapStore } from '../../stores/useMapStore';
import { validateCellCommitValue } from './heatmap/heatmapEditorModel';
import type { MapMatrixPendingSync } from '../../hooks/useMapMatrix';
import { observeWriteOutcome, type HeatmapWriteOutcome } from './heatmap/useHeatmapActions';
import {
  canMutateScalarOrFlagBits,
  decodeBitmask,
  dtypeBitWidth,
  formatRawRepresentations,
  formatScalarWriteErrorMessage,
  isBitmaskFlagMap,
  parseFlexibleNumericInput,
  toggleBitValue,
  toggleMaskBits,
  unsignedBitsToDtypeRaw,
} from './scalarFlagModel';

function encodeKeyStr(value: string | null | undefined): string {
  if (value === undefined) return 'u';
  if (value === null) return 'n';
  return `s:${value.length}:${value}`;
}

function encodeKeyNullableNum(value: number | null | undefined): string {
  if (value === null || value === undefined) return 'n';
  if (!Number.isFinite(value)) return `x:${String(value)}`;
  return `f:${Object.is(value, -0) ? 0 : value}`;
}

function encodeKeyOptBool(value: boolean | undefined): string {
  if (value === undefined) return 'u';
  return value ? '1' : '0';
}

export interface ScalarFlagEditorProps {
  mapDef: MapDef;
  value: number;
  baseValue?: number | null;
  rawValue?: number | null;
  readOnly?: boolean;
  conversionError?: string | null;
  diagnosticNotice?: string | null;
  pendingValueSync?: MapMatrixPendingSync;
  fineStep?: number | null;
  coarseStep?: number | null;
  lookupTable?: ValueLookupTableDef | null;
  disableArbitraryInput?: boolean;
  onCommitValue: (nextValue: number) => HeatmapWriteOutcome;
  onCommitRawValue?: (nextRaw: number) => HeatmapWriteOutcome;
  onRevert?: () => HeatmapWriteOutcome;
  onEditProperties?: () => void;
  onSwitchToGrid: () => void;
}

/**
 * Dedicated 1x1 Scalar Constant & Bitmask Flag Editor.
 * Displays synchronized scaled values and true raw ROM bytes/bitmasks without scaling drift.
 */
export const ScalarFlagEditor: React.FC<ScalarFlagEditorProps> = ({
  mapDef,
  value,
  baseValue = null,
  rawValue = null,
  readOnly = false,
  conversionError = null,
  diagnosticNotice = null,
  pendingValueSync = 'none',
  fineStep = null,
  coarseStep = null,
  lookupTable = null,
  disableArbitraryInput = false,
  onCommitValue,
  onCommitRawValue,
  onRevert,
  onEditProperties,
  onSwitchToGrid,
}) => {
  const decimals = mapDef.scaling.decimals ?? 2;
  const unit = mapDef.scaling.unit || 'raw';
  const flagWidth = dtypeBitWidth(mapDef.dtype);
  const preferFlags = isBitmaskFlagMap(mapDef);
  const effectiveReadOnly = Boolean(readOnly || mapDef.read_only);
  const hasConversionError = Boolean(conversionError);
  const hasValidEng = Number.isFinite(value) && !hasConversionError;
  const hasLookup = Boolean(lookupTable && lookupTable.entries.length > 0);
  const effectiveDisableArbitraryInput = Boolean(
    disableArbitraryInput || mapDef.disable_arbitrary_input
  );
  const normalizedLookupRefId = mapDef.lookup_ref_id?.trim() ? mapDef.lookup_ref_id.trim() : null;
  const canFlipBits = canMutateScalarOrFlagBits({
    readOnly: effectiveReadOnly,
    disableArbitraryInput: effectiveDisableArbitraryInput,
    hasLookup,
  });
  const lookupOnlyLocked = !canFlipBits;
  const engineeringLocked = lookupOnlyLocked || hasConversionError;
  const hasExplicitMask =
    mapDef.bit_mask !== null && mapDef.bit_mask !== undefined && mapDef.bit_mask !== 0;
  const hasFiniteRaw = rawValue !== null && rawValue !== undefined && Number.isFinite(rawValue);
  const effectiveRaw = hasFiniteRaw ? rawValue : hasConversionError ? Number.NaN : value;
  const hasRawBytes = Number.isFinite(effectiveRaw);
  const rawFormats = hasRawBytes
    ? formatRawRepresentations(effectiveRaw, mapDef.dtype)
    : { hex: '--', dec: '--', bin: '--' };
  const defaultFine = decimals > 0 ? Number((1 / Math.pow(10, Math.min(2, decimals))).toFixed(2)) : 1;
  const stepSize = fineStep && fineStep > 0 ? fineStep : mapDef.fine_step && mapDef.fine_step > 0 ? mapDef.fine_step : defaultFine;
  const coarseDelta = coarseStep && coarseStep > 0 ? coarseStep : mapDef.coarse_step && mapDef.coarse_step > 0 ? mapDef.coarse_step : stepSize * 10;

  const activeDocId = useMapStore((s) => s.activeDocId);
  const romRevision = useMapStore((s) => s.romRevision);
  const mapsRevision = useMapStore((s) => s.mapsRevision);
  const xdfSyncGroups = useMapStore((s) => s.xdfSyncGroups);
  const workspaceMaps = useMapStore((s) => s.maps);
  const promptBeforeSyncGroup = useMapStore((s) => s.promptBeforeSyncGroup);
  const setPromptBeforeSyncGroup = useMapStore((s) => s.setPromptBeforeSyncGroup);

  const syncPeerInfo = useMemo(
    () =>
      resolveWritableSyncPeers(
        xdfSyncGroups,
        workspaceMaps,
        mapDef.id,
        mapDef.unique_id,
        mapDef.rows,
        mapDef.cols
      ),
    [xdfSyncGroups, workspaceMaps, mapDef.id, mapDef.unique_id, mapDef.rows, mapDef.cols]
  );

  const authoritativeDraft = hasValidEng ? value.toFixed(decimals) : '';
  const authoritativeRawHex = hasRawBytes ? rawFormats.hex : '';
  const authoritativeValueKey = `${authoritativeDraft}|${authoritativeRawHex}`;
  const mapDefinitionIdentity = [
    encodeKeyNullableNum(mapDef.address),
    encodeKeyStr(mapDef.dtype),
    encodeKeyStr(mapDef.endian),
    encodeKeyNullableNum(mapDef.bit_mask),
    effectiveReadOnly ? '1' : '0',
    effectiveDisableArbitraryInput ? '1' : '0',
    encodeKeyStr(normalizedLookupRefId),
    encodeKeyStr(lookupTable?.id ?? null),
    encodeKeyNullableNum(mapDef.min_val),
    encodeKeyNullableNum(mapDef.max_val),
    encodeKeyOptBool(mapDef.use_low_range),
    encodeKeyOptBool(mapDef.use_high_range),
    encodeKeyStr(mapDef.scaling.equation),
    encodeKeyNullableNum(decimals),
    encodeKeyStr(unit),
  ].join('|');
  const definitionKey = `${mapDefinitionIdentity}|${encodeKeyStr(
    hasConversionError ? (conversionError ?? 'err') : null
  )}`;

  const isMountedRef = useRef(true);
  const writeOpSeqRef = useRef(0);
  const latestAuthDraftRef = useRef(authoritativeDraft);
  const latestAuthRawHexRef = useRef(authoritativeRawHex);
  const latestRomRevisionRef = useRef(romRevision);
  const latestMapsRevisionRef = useRef(mapsRevision);
  const latestDefIdentityRef = useRef(mapDefinitionIdentity);
  const prevDefIdentityRef = useRef(mapDefinitionIdentity);
  const latestDefinitionKeyRef = useRef(definitionKey);
  const latestPendingSyncRef = useRef(pendingValueSync);
  const errorContextRef = useRef<{
    romRevision: number;
    mapsRevision: number;
    draft: string | null;
    rawHex: string | null;
    definitionKey: string;
    pendingSync: MapMatrixPendingSync;
  } | null>(null);
  latestAuthDraftRef.current = authoritativeDraft;
  latestAuthRawHexRef.current = authoritativeRawHex;
  latestRomRevisionRef.current = romRevision;
  latestMapsRevisionRef.current = mapsRevision;
  latestDefIdentityRef.current = mapDefinitionIdentity;
  latestDefinitionKeyRef.current = definitionKey;
  latestPendingSyncRef.current = pendingValueSync;

  const [syncConfirmed, setSyncConfirmed] = useState(false);
  const [pendingAction, setPendingAction] = useState<(() => void) | null>(null);
  const [writeErrorState, setWriteErrorState] = useState<{ seq: number; message: string } | null>(null);
  const writeError = writeErrorState?.message ?? null;
  const [draft, setDraft] = useState(() => authoritativeDraft);
  const [rawHexDraft, setRawHexDraft] = useState(() => authoritativeRawHex);
  const [showBitmaskPanel, setShowBitmaskPanel] = useState<boolean>(preferFlags || flagWidth <= 16);

  useEffect(() => {
    isMountedRef.current = true;
    return () => {
      isMountedRef.current = false;
      writeOpSeqRef.current += 1;
    };
  }, []);

  useEffect(() => {
    writeOpSeqRef.current += 1;
    prevDefIdentityRef.current = mapDefinitionIdentity;
    errorContextRef.current = null;
    setSyncConfirmed(false);
    setPendingAction(null);
    setWriteErrorState(null);
  }, [mapDef.id, activeDocId]);

  useEffect(() => {
    if (prevDefIdentityRef.current === mapDefinitionIdentity) return;
    prevDefIdentityRef.current = mapDefinitionIdentity;
    writeOpSeqRef.current += 1;
    errorContextRef.current = null;
    setPendingAction(null);
    setWriteErrorState(null);
  }, [mapDefinitionIdentity]);

  useEffect(() => {
    const errCtx = errorContextRef.current;
    if (!errCtx || !writeErrorState) return;
    // Anchor on the first committed post-failure render so any synchronous rollback
    // from useMapStore / useMapMatrix has already restored authoritative props.
    if (errCtx.draft === null) {
      errCtx.romRevision = Math.max(errCtx.romRevision, romRevision);
      errCtx.mapsRevision = Math.max(errCtx.mapsRevision, mapsRevision);
      errCtx.draft = authoritativeDraft;
      errCtx.rawHex = authoritativeRawHex;
      errCtx.definitionKey = definitionKey;
      errCtx.pendingSync = pendingValueSync;
      setDraft(authoritativeDraft);
      setRawHexDraft(authoritativeRawHex);
      return;
    }
    // Same ROM & map-definition revision (e.g. delayed secondary async re-extraction settling
    // rawMatrix after an overlapping Write A success + Write B failure): keep anchor current.
    if (romRevision === errCtx.romRevision && mapsRevision === errCtx.mapsRevision) {
      errCtx.draft = authoritativeDraft;
      errCtx.rawHex = authoritativeRawHex;
      errCtx.definitionKey = definitionKey;
      errCtx.pendingSync = pendingValueSync;
      return;
    }
    // If an overlapping sibling or non-material edit superseded and cancelled the prior extract(N),
    // extract(N+1) brings the deferred half of this scalar's state current without changing the
    // confirmed representation; refresh the anchor instead of clearing an active Write B error.
    if (definitionKey === errCtx.definitionKey) {
      if (errCtx.pendingSync === 'raw' && authoritativeDraft === errCtx.draft) {
        errCtx.romRevision = romRevision;
        errCtx.mapsRevision = mapsRevision;
        errCtx.rawHex = authoritativeRawHex;
        errCtx.pendingSync = pendingValueSync;
        return;
      }
      if (errCtx.pendingSync === 'engineering' && authoritativeRawHex === errCtx.rawHex) {
        errCtx.romRevision = romRevision;
        errCtx.mapsRevision = mapsRevision;
        errCtx.draft = authoritativeDraft;
        errCtx.pendingSync = pendingValueSync;
        return;
      }
    }
    const valueChanged = authoritativeDraft !== errCtx.draft || authoritativeRawHex !== errCtx.rawHex;
    const romChangedThisScalar = romRevision > errCtx.romRevision && valueChanged;
    const defChangedThisScalar =
      mapsRevision > errCtx.mapsRevision && (definitionKey !== errCtx.definitionKey || valueChanged);
    if (romChangedThisScalar || defChangedThisScalar) {
      errorContextRef.current = null;
      setWriteErrorState(null);
    }
  }, [
    writeErrorState,
    romRevision,
    mapsRevision,
    authoritativeValueKey,
    definitionKey,
    pendingValueSync,
    authoritativeDraft,
    authoritativeRawHex,
    mapDef.id,
    activeDocId,
  ]);

  useEffect(() => {
    setDraft(hasValidEng ? value.toFixed(decimals) : '');
  }, [value, decimals, mapDef.id, activeDocId, hasValidEng]);

  useEffect(() => {
    setRawHexDraft(hasRawBytes ? rawFormats.hex : '');
  }, [rawFormats.hex, mapDef.id, activeDocId, hasRawBytes]);

  useEffect(() => {
    setShowBitmaskPanel(isBitmaskFlagMap(mapDef) || dtypeBitWidth(mapDef.dtype) <= 16);
  }, [mapDef]);

  const bitItems = decodeBitmask(effectiveRaw, flagWidth);
  const activeBitsCount = bitItems.filter((b) => b.enabled).length;

  const maskFlagActive = hasExplicitMask && hasRawBytes
    ? (BigInt.asUintN(flagWidth, BigInt(Math.trunc(effectiveRaw))) &
        BigInt.asUintN(flagWidth, BigInt(mapDef.bit_mask! >>> 0))) !== 0n
    : false;

  const delta =
    hasValidEng && baseValue !== null && baseValue !== undefined && Number.isFinite(baseValue)
      ? value - baseValue
      : null;
  const pctDelta =
    delta !== null && baseValue !== null && baseValue !== undefined && Math.abs(baseValue) > 1e-9
      ? (delta / Math.abs(baseValue)) * 100
      : null;

  const runWithSyncConfirm = (fn: () => void) => {
    if (effectiveReadOnly) return;
    if (syncPeerInfo.count > 0 && promptBeforeSyncGroup && !syncConfirmed) {
      setPendingAction(() => fn);
      return;
    }
    fn();
  };

  const runObservedWrite = (fn: () => HeatmapWriteOutcome) => {
    const seq = ++writeOpSeqRef.current;
    const startedDefIdentity = latestDefIdentityRef.current;
    const handleFailure = (err: unknown) => {
      if (
        !isMountedRef.current ||
        seq !== writeOpSeqRef.current ||
        latestDefIdentityRef.current !== startedDefIdentity
      ) {
        return;
      }
      console.error('Scalar operation failed:', err);
      const storeState = useMapStore.getState();
      errorContextRef.current = {
        romRevision: Math.max(latestRomRevisionRef.current, storeState.romRevision),
        mapsRevision: Math.max(latestMapsRevisionRef.current, storeState.mapsRevision),
        draft: null,
        rawHex: null,
        definitionKey: latestDefinitionKeyRef.current,
        pendingSync: latestPendingSyncRef.current,
      };
      setWriteErrorState({ seq, message: formatScalarWriteErrorMessage(err) });
      setDraft(latestAuthDraftRef.current);
      setRawHexDraft(latestAuthRawHexRef.current);
    };
    let outcome: HeatmapWriteOutcome;
    try {
      outcome = fn();
    } catch (err) {
      handleFailure(err);
      return;
    }
    observeWriteOutcome(
      outcome,
      () => {
        if (
          !isMountedRef.current ||
          seq !== writeOpSeqRef.current ||
          latestDefIdentityRef.current !== startedDefIdentity
        ) {
          return;
        }
        errorContextRef.current = null;
        setWriteErrorState(null);
      },
      (msg, rawErr) => handleFailure(rawErr ?? msg)
    );
  };

  const commitScaledGuarded = (nextValue: number) => {
    const validated = validateCellCommitValue(nextValue, {
      minVal: mapDef.min_val,
      maxVal: mapDef.max_val,
      useLowRange: mapDef.use_low_range,
      useHighRange: mapDef.use_high_range,
      disableArbitraryInput: effectiveDisableArbitraryInput,
      lookupEntries: lookupTable?.entries,
    });
    if (!validated.accepted) return;
    runWithSyncConfirm(() => runObservedWrite(() => onCommitValue(Number(validated.value.toFixed(decimals)))));
  };

  const commitRawOrScaled = (nextRaw: number) => {
    runWithSyncConfirm(() =>
      runObservedWrite(() => (onCommitRawValue ? onCommitRawValue(nextRaw) : onCommitValue(nextRaw)))
    );
  };

  const handleApplyInput = (e: React.FormEvent) => {
    e.preventDefault();
    if (engineeringLocked) return;
    const parsed = parseFlexibleNumericInput(draft);
    if (parsed === null) return;
    commitScaledGuarded(Number(parsed.toFixed(decimals)));
  };

  const handleApplyRawHex = (e: React.FormEvent) => {
    e.preventDefault();
    if (lookupOnlyLocked) return;
    const clean = rawHexDraft.trim().replace(/^0x/i, '');
    if (!/^[0-9a-fA-F]+$/.test(clean)) return;
    const hexBig = BigInt(`0x${clean}`);
    const bits = mapDef.dtype === 'f32' ? 32 : flagWidth;
    const maxUint = (1n << BigInt(bits)) - 1n;
    if (hexBig > maxUint) {
      const seq = ++writeOpSeqRef.current;
      errorContextRef.current = {
        romRevision,
        mapsRevision,
        draft: authoritativeDraft,
        rawHex: authoritativeRawHex,
        definitionKey,
        pendingSync: pendingValueSync,
      };
      setWriteErrorState({
        seq,
        message: `Raw hex 0x${clean.toUpperCase()} exceeds ${bits}-bit ${mapDef.dtype.toUpperCase()} width (max 0x${maxUint.toString(16).toUpperCase()}).`,
      });
      return;
    }
    if (mapDef.dtype === 'f32') {
      const buf = new ArrayBuffer(4);
      const dv = new DataView(buf);
      dv.setUint32(0, Number(hexBig), false);
      const fVal = dv.getFloat32(0, false);
      if (Number.isFinite(fVal)) commitRawOrScaled(fVal);
      return;
    }
    const isSigned = mapDef.dtype.startsWith('i');
    const signedVal = isSigned ? Number(BigInt.asIntN(bits, hexBig)) : Number(hexBig);
    commitRawOrScaled(signedVal);
  };

  const matchedLookupEntry = useMemo(() => {
    if (!lookupTable) return null;
    return (
      lookupTable.entries.find((entry) => {
        const num = parseFlexibleNumericInput(entry.input);
        return num !== null && Math.abs(num - value) < 1e-4;
      }) ?? null
    );
  }, [lookupTable, value]);

  return (
    <div
      data-testid="scalar-flag-editor"
      className="flex flex-1 flex-col gap-3 rounded-md border border-kiviBorder/60 bg-kiviSurface p-4 font-sans"
    >
      {/* Header Strip */}
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-kiviBorder/50 pb-3">
        <div className="flex min-w-0 items-center gap-2">
          {preferFlags ? (
            <ToggleLeft className="h-4 w-4 shrink-0 text-kiviAccent" />
          ) : (
            <Sliders className="h-4 w-4 shrink-0 text-kiviAccent" />
          )}
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <h3 className="truncate text-sm font-semibold text-kiviInk">{mapDef.name}</h3>
              <span className="rounded border border-kiviBorder bg-kiviBg px-2 py-0.5 text-[10px] text-kiviSecondary">
                {preferFlags ? '1x1 Bitmask Flag' : '1x1 Scalar Constant'}
              </span>
              <span className="rounded border border-kiviAccent/40 bg-kiviAccent/10 px-2 py-0.5 text-[10px] font-semibold text-kiviAccent">
                {unit}
              </span>
              {effectiveReadOnly && (
                <span
                  data-testid="scalar-readonly-badge"
                  className="inline-flex items-center gap-1 rounded border border-kiviWarn/50 bg-kiviWarn/15 px-2 py-0.5 text-[10px] font-semibold text-kiviWarn"
                >
                  <Lock className="h-3 w-3 shrink-0" />
                  <span>Read-Only</span>
                </span>
              )}
              {hasConversionError && (
                <span
                  data-testid="scalar-conversion-error-badge"
                  className="rounded border border-amber-500/40 bg-amber-500/10 px-2 py-0.5 text-[10px] font-semibold text-amber-600 dark:text-amber-200"
                >
                  Engineering unavailable
                </span>
              )}
              {syncPeerInfo.count > 0 && (
                <span
                  title={`Sync groups: ${syncPeerInfo.names.join(', ')}`}
                  className="rounded border border-kiviAccent/40 bg-kiviAccent/10 px-2 py-0.5 text-[10px] font-semibold text-kiviAccent"
                >
                  Sync: {syncPeerInfo.count}
                </span>
              )}
            </div>
            <div className="mt-0.5 flex flex-wrap items-center gap-3 text-[11px] text-kiviMuted tabular-nums">
              <span>Offset: 0x{mapDef.address.toString(16).toUpperCase().padStart(6, '0')}</span>
              <span>Type: {mapDef.dtype.toUpperCase()} ({mapDef.endian})</span>
              <span>Eq: {mapDef.scaling.equation || 'X'}</span>
              <span>Step: {stepSize} / {coarseDelta}</span>
            </div>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-1.5 text-xs">
          {onRevert && (
            <button
              type="button"
              disabled={effectiveReadOnly || baseValue === null}
              onClick={() => runWithSyncConfirm(() => runObservedWrite(() => onRevert()))}
              className="inline-flex items-center gap-1 rounded border border-kiviWarn/40 bg-kiviWarn/10 px-2.5 py-1 text-[11px] font-medium text-kiviWarn transition-colors hover:bg-kiviWarn/20 disabled:opacity-40"
            >
              <RotateCcw className="h-3.5 w-3.5 shrink-0" />
              <span>Revert Stock</span>
            </button>
          )}
          {onEditProperties && (
            <button
              type="button"
              onClick={onEditProperties}
              className="inline-flex items-center gap-1 rounded border border-kiviBorder/70 bg-kiviBg px-2.5 py-1 text-[11px] text-kiviSecondary transition-colors hover:border-kiviAccent hover:text-kiviInk"
            >
              <Settings2 className="h-3.5 w-3.5 shrink-0" />
              <span>Properties</span>
            </button>
          )}
          <button
            type="button"
            onClick={onSwitchToGrid}
            className="inline-flex items-center gap-1 rounded border border-kiviBorder/70 bg-kiviElevated px-2.5 py-1 text-[11px] text-kiviInk transition-colors hover:border-kiviAccent"
          >
            <Grid className="h-3.5 w-3.5 shrink-0 text-kiviAccent" />
            <span>Grid View</span>
          </button>
        </div>
      </div>

      {diagnosticNotice && (
        <div
          data-testid="scalar-diagnostic-notice"
          role="status"
          className="rounded border border-amber-500/40 bg-amber-500/10 px-2.5 py-1.5 text-[11px] font-medium text-amber-600 dark:text-amber-200"
        >
          {diagnosticNotice}
        </div>
      )}

      {writeError && (
        <div
          data-testid="scalar-write-error"
          role="alert"
          className="rounded border border-red-500/50 bg-red-500/10 px-2.5 py-1.5 text-[11px] font-medium text-red-600 dark:text-red-300"
        >
          {writeError}
        </div>
      )}

      {pendingAction && (
        <div
          data-testid="scalar-sync-confirm-banner"
          className="flex flex-wrap items-center justify-between gap-2 rounded-lg border border-kiviAccent/50 bg-kiviAccent/10 px-3 py-2 text-[11px] text-kiviInk"
        >
          <span>
            Editing synced group ({syncPeerInfo.names.join(', ')}) updates {syncPeerInfo.count} peer parameter(s).
          </span>
          <div className="flex flex-wrap items-center gap-1.5">
            <button
              type="button"
              onClick={() => {
                const fn = pendingAction;
                setSyncConfirmed(true);
                setPendingAction(null);
                fn();
              }}
              className="rounded bg-kiviAccent px-2.5 py-1 font-semibold text-kiviAccentFg"
            >
              Confirm & Sync
            </button>
            <button
              type="button"
              onClick={() => {
                const fn = pendingAction;
                setPromptBeforeSyncGroup(false);
                setSyncConfirmed(true);
                setPendingAction(null);
                fn();
              }}
              className="rounded border border-kiviAccent/50 bg-kiviSurface px-2 py-1 text-kiviAccent hover:bg-kiviElevated"
            >
              Always Auto-Sync
            </button>
            <button
              type="button"
              onClick={() => setPendingAction(null)}
              className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 text-kiviSecondary hover:text-kiviInk"
            >
              Cancel
            </button>
          </div>
        </div>
      )}

      {/* Dedicated XDF Flag Mask Banner */}
      {hasExplicitMask && (
        <div className="flex flex-wrap items-center justify-between gap-3 rounded-lg border border-kiviAccent/40 bg-kiviBg px-3.5 py-2.5">
          <div className="flex items-center gap-2.5">
            <ToggleLeft className="h-4 w-4 text-kiviAccent" />
            <div>
              <div className="text-xs font-semibold text-kiviInk">
                Flag Mask Switch: 0x{(mapDef.bit_mask! >>> 0).toString(16).toUpperCase().padStart(flagWidth / 4, '0')}
              </div>
              <div className="text-[10px] text-kiviMuted">
                Modifies only the masked bit(s) while preserving all surrounding bits at this offset.
              </div>
            </div>
          </div>
          <button
            type="button"
            disabled={lookupOnlyLocked || !hasRawBytes}
            aria-pressed={maskFlagActive}
            data-testid="flag-mask-toggle"
            onClick={() => {
              const nextRawBits = toggleMaskBits(effectiveRaw, mapDef.bit_mask!, flagWidth);
              commitRawOrScaled(unsignedBitsToDtypeRaw(nextRawBits, mapDef.dtype));
            }}
            className={`inline-flex items-center gap-2 rounded-md border px-3 py-1.5 text-xs font-semibold transition-colors disabled:opacity-40 ${
              maskFlagActive
                ? 'border-kiviGreen/70 bg-kiviGreen/20 text-kiviGreen'
                : 'border-kiviBorder bg-kiviSurface text-kiviSecondary hover:text-kiviInk'
            }`}
          >
            <span>{maskFlagActive ? 'FLAG SET (ON)' : 'FLAG CLEAR (OFF)'}</span>
          </button>
        </div>
      )}

      {/* Main 2-Column Cockpits: Calibrated Scalar + Bitmask Flags */}
      <div className="grid grid-cols-1 gap-3 xl:grid-cols-2">
        {/* Left: Calibrated Scalar Editor */}
        <section className="flex flex-col justify-between gap-3 rounded-lg border border-kiviBorder bg-kiviBg p-3.5">
          <div className="flex items-center justify-between gap-2">
            <span className="text-[11px] font-semibold uppercase tracking-wider text-kiviSecondary">
              Calibrated Parameter Value
            </span>
            <span className="text-[10px] text-kiviMuted tabular-nums">
              {decimals} dec | {unit}
            </span>
          </div>

          {hasLookup && lookupTable && (
            <div className="space-y-1">
              <div className="flex items-center justify-between gap-2 text-[10px] text-kiviSecondary">
                <span>Lookup: {lookupTable.title || lookupTable.id}</span>
                {lookupOnlyLocked && !effectiveReadOnly && (
                  <span className="rounded border border-kiviWarn/40 bg-kiviWarn/10 px-1.5 py-0.5 font-semibold text-kiviWarn">
                    Lookup Only
                  </span>
                )}
              </div>
              <select
                aria-label="Lookup value option"
                data-testid="scalar-lookup-select"
                disabled={effectiveReadOnly || hasConversionError}
                value={matchedLookupEntry && hasValidEng ? matchedLookupEntry.input : ''}
                onChange={(e) => {
                  const num = parseFlexibleNumericInput(e.target.value);
                  if (num !== null) {
                    commitScaledGuarded(Number(num.toFixed(decimals)));
                  }
                }}
                className="h-9 w-full rounded border border-kiviBorder/70 bg-kiviSurface px-2.5 font-sans text-xs text-kiviInk focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:opacity-50"
              >
                {(!matchedLookupEntry || !hasValidEng) && (
                  <option value="">
                    {hasValidEng ? `-- Custom value (${value.toFixed(decimals)}) --` : '-- Engineering unavailable --'}
                  </option>
                )}
                {lookupTable.entries.map((entry, idx) => (
                  <option key={`${entry.input}-${idx}`} value={entry.input}>
                    {entry.output} ({entry.input})
                  </option>
                ))}
              </select>
            </div>
          )}

          <form onSubmit={handleApplyInput} className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              disabled={engineeringLocked || !hasValidEng}
              aria-label="Decrement scalar value"
              title={`Decrement (-${stepSize}, Shift for -${coarseDelta})`}
              onClick={(e) =>
                commitScaledGuarded(
                  Number((value - (e.shiftKey ? coarseDelta : stepSize)).toFixed(decimals))
                )
              }
              className="flex h-9 w-9 shrink-0 items-center justify-center rounded border border-kiviBorder/70 bg-kiviSurface text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk disabled:opacity-40"
            >
              <Minus className="h-3.5 w-3.5 text-kiviRed" />
            </button>

            <input
              type="number"
              step="any"
              disabled={engineeringLocked}
              placeholder={hasConversionError ? 'Unavailable' : undefined}
              aria-label="Scalar parameter value"
              value={draft}
              onChange={(e) => setDraft(e.target.value)}
              className="h-9 min-w-[140px] flex-1 rounded border border-kiviBorder/70 bg-kiviSurface px-3 text-base font-bold text-kiviInk tabular-nums focus:border-kiviAccent focus-visible:ring-2 focus-visible:ring-kiviAccent disabled:opacity-50"
            />

            <button
              type="button"
              disabled={engineeringLocked || !hasValidEng}
              aria-label="Increment scalar value"
              title={`Increment (+${stepSize}, Shift for +${coarseDelta})`}
              onClick={(e) =>
                commitScaledGuarded(
                  Number((value + (e.shiftKey ? coarseDelta : stepSize)).toFixed(decimals))
                )
              }
              className="flex h-9 w-9 shrink-0 items-center justify-center rounded border border-kiviBorder/70 bg-kiviSurface text-kiviSecondary hover:bg-kiviElevated hover:text-kiviInk disabled:opacity-40"
            >
              <Plus className="h-3.5 w-3.5 text-kiviGreen" />
            </button>

            <button
              type="submit"
              disabled={engineeringLocked}
              className="inline-flex h-9 items-center gap-1.5 rounded bg-kiviAccent px-3 text-xs font-semibold text-kiviAccentFg transition-opacity hover:opacity-90 disabled:opacity-40"
            >
              <Check className="h-3.5 w-3.5 shrink-0" />
              <span>Apply</span>
            </button>
          </form>

          {/* True Raw ROM HEX / DEC / BIN & Direct Raw Hex Writer */}
          <div className="grid grid-cols-3 gap-2 text-[11px] tabular-nums">
            <form onSubmit={handleApplyRawHex} className="rounded border border-kiviBorder bg-kiviSurface px-2 py-1">
              <span className="block text-[9px] uppercase text-kiviMuted">Raw Hex</span>
              <div className="mt-0.5 flex items-center gap-1">
                <input
                  type="text"
                  disabled={lookupOnlyLocked || !hasRawBytes}
                  aria-label="Raw hex byte value"
                  value={rawHexDraft}
                  onChange={(e) => setRawHexDraft(e.target.value)}
                  className="w-full min-w-0 rounded-sm bg-transparent font-sans font-semibold text-kiviAccent focus-visible:outline-2 focus-visible:outline-kiviAccent disabled:opacity-50"
                />
                {onCommitRawValue && (
                  <button
                    type="submit"
                    disabled={lookupOnlyLocked || !hasRawBytes}
                    className="shrink-0 rounded bg-kiviAccent/15 px-1 py-0.5 text-[9px] font-semibold text-kiviAccent hover:bg-kiviAccent/25 disabled:opacity-40"
                  >
                    Set
                  </button>
                )}
              </div>
            </form>
            <div className="rounded border border-kiviBorder bg-kiviSurface px-2.5 py-1.5">
              <span className="block text-[9px] uppercase text-kiviMuted">Raw Dec</span>
              <span className="font-semibold text-kiviInk">{rawFormats.dec}</span>
            </div>
            <div className="rounded border border-kiviBorder bg-kiviSurface px-2.5 py-1.5">
              <span className="block text-[9px] uppercase text-kiviMuted">Binary</span>
              <span className="block truncate font-semibold text-kiviSecondary" title={rawFormats.bin}>
                {rawFormats.bin}
              </span>
            </div>
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-kiviBorder/70 pt-2 text-[11px] tabular-nums">
            <span className="text-kiviMuted">
              Stock Baseline:{' '}
              <strong className="text-kiviSecondary">
                {!hasConversionError && baseValue !== null && baseValue !== undefined && Number.isFinite(baseValue)
                  ? `${baseValue.toFixed(decimals)} ${unit}`
                  : 'Unavailable'}
              </strong>
            </span>
            <span
              className={`font-semibold ${
                delta === null || Math.abs(delta) < 1e-9
                  ? 'text-kiviMuted'
                  : delta > 0
                    ? 'text-kiviGreen'
                    : 'text-kiviWarn'
              }`}
            >
              Delta:{' '}
              {delta !== null
                ? `${delta >= 0 ? '+' : ''}${delta.toFixed(decimals)}${
                    pctDelta !== null ? ` (${pctDelta >= 0 ? '+' : ''}${pctDelta.toFixed(1)}%)` : ''
                  }`
                : '--'}
            </span>
          </div>
        </section>

        {/* Right: Bitmask Flag Switchboard */}
        <section className="flex flex-col justify-between gap-2.5 rounded-lg border border-kiviBorder bg-kiviBg p-3.5">
          <div className="flex items-center justify-between gap-2">
            <span className="flex items-center gap-1.5 text-[11px] font-semibold uppercase tracking-wider text-kiviSecondary">
              <Binary className="h-3.5 w-3.5 text-kiviAccent" />
              <span>Bitmask Switches ({flagWidth}-Bit)</span>
            </span>
            <div className="flex items-center gap-2">
              <span className="rounded border border-kiviBorder bg-kiviSurface px-2 py-0.5 text-[10px] text-kiviMuted tabular-nums">
                {activeBitsCount}/{flagWidth} ON
              </span>
              {flagWidth > 16 && (
                <button
                  type="button"
                  onClick={() => setShowBitmaskPanel((v) => !v)}
                  className="text-[10px] text-kiviAccent hover:underline"
                >
                  {showBitmaskPanel ? 'Hide bits' : 'Show bits'}
                </button>
              )}
            </div>
          </div>

          {showBitmaskPanel ? (
            <div className="grid max-h-[260px] grid-cols-2 gap-1.5 overflow-y-auto sm:grid-cols-4">
              {bitItems.map((item) => (
                <button
                  key={item.bit}
                  type="button"
                  disabled={lookupOnlyLocked || !hasRawBytes}
                  aria-pressed={item.enabled}
                  aria-label={`Bit ${item.bit} (${item.maskHex})`}
                  onClick={() => {
                    const nextIntBits = toggleBitValue(effectiveRaw, item.bit, flagWidth);
                    commitRawOrScaled(unsignedBitsToDtypeRaw(nextIntBits, mapDef.dtype));
                  }}
                  className={`flex items-center justify-between rounded border px-2.5 py-2 text-[11px] transition-colors disabled:opacity-40 ${
                    item.enabled
                      ? 'border-kiviGreen/60 bg-kiviGreen/15 text-kiviGreen'
                      : 'border-kiviBorder bg-kiviSurface text-kiviSecondary hover:border-kiviBorder/70 hover:text-kiviInk'
                  }`}
                >
                  <span className="text-left leading-tight">
                    <span className="block font-semibold">Bit {item.bit}</span>
                    <span className="block text-[9px] text-kiviMuted">{item.maskHex}</span>
                  </span>
                  <span
                    className={`rounded px-1.5 py-0.5 text-[9px] font-bold ${
                      item.enabled
                        ? 'bg-kiviGreen text-kiviAccentFg'
                        : 'border border-kiviBorder bg-kiviBg text-kiviMuted'
                    }`}
                  >
                    {item.enabled ? 'ON' : 'OFF'}
                  </span>
                </button>
              ))}
            </div>
          ) : (
            <div className="flex flex-1 items-center justify-center rounded border border-dashed border-kiviBorder p-4 text-center text-[11px] text-kiviMuted">
              32-bit floating / integer constant. Use the numeric control or click Show bits above.
            </div>
          )}
        </section>
      </div>
    </div>
  );
};
