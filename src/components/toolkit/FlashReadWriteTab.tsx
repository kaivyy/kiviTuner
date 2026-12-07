import React from 'react';
import {
  ChevronDown,
  ChevronRight,
  HardDriveDownload,
  HardDriveUpload,
  Loader2,
  ShieldAlert,
} from 'lucide-react';
import type { MotoEcuProfile } from '../../lib/bridge/ecuToolsBridge';
import type {
  DumpResultPayload,
  FlashResultPayload,
  SessionProtocolChoice,
  UdsDumpPayload,
} from '../../lib/flashBridge';
import {
  summariseFlashResult,
  summariseUdsDump,
  type FlashState,
} from './flashController';
import {
  formatByteSize,
  formatHexAddr,
  STANDARD_ROM_PRESETS,
  type FlashLogLevel,
} from './flashPresets';
import type { FlashRecoveryStatusPayload } from '../../lib/flashBridge';
import { FlashSafetyChecklist, type FlashExtendedSafetyUi } from './FlashSafetyChecklist';
import { DifferentialFlashPreview } from './DifferentialFlashPreview';

const MOTO_PRESET_PREFIX = 'moto:';
const CONFIRM_WORD = 'FLASH';

const Field: React.FC<{
  label: string;
  hint?: string;
  value: string;
  onChange: (v: string) => void;
  ariaLabel: string;
}> = ({ label, hint, value, onChange, ariaLabel }) => (
  <label className="flex items-center justify-between gap-2 text-[11px] text-kiviMuted">
    <span className="flex items-center gap-1.5">
      <span>{label}</span>
      {hint && <span className="font-sans text-[10px] text-kiviSecondary">{hint}</span>}
    </span>
    <input
      type="text"
      inputMode="text"
      aria-label={ariaLabel}
      value={value}
      onChange={(e) => onChange(e.target.value)}
      className="w-32 rounded border border-kiviBorder bg-kiviSurface px-1.5 py-0.5 font-sans text-kiviInk"
    />
  </label>
);

function StateLine<T>({
  state,
  render,
}: {
  state: FlashState<T> | null;
  render: (d: T) => React.ReactNode;
}) {
  if (!state) return <p className="text-[11px] text-kiviMuted">No operation run yet.</p>;
  if (state.kind === 'no-backend') return <p className="text-[11px] text-kiviWarn">{state.message}</p>;
  if (state.kind === 'error') return <p className="text-[11px] text-kiviRed">{state.message}</p>;
  return <div className="text-[11px] text-kiviInk">{render(state.data)}</div>;
}

export interface FlashReadWriteTabProps {
  hasRom: boolean;
  activeRomBytes: number;
  selectedPresetId: string;
  handleSelectPreset: (nextId: string) => void;
  motoProfiles: MotoEcuProfile[];
  selectedMotoProfile: MotoEcuProfile | null;
  parsedStart: number;
  parsedLen: number;
  parsedBlock: number;
  computedEnd: number | null;
  rangeValid: boolean;
  advancedRangeOpen: boolean;
  setAdvancedRangeOpen: React.Dispatch<React.SetStateAction<boolean>>;
  startAddr: string;
  setStartAddr: React.Dispatch<React.SetStateAction<string>>;
  readLen: string;
  setReadLen: React.Dispatch<React.SetStateAction<string>>;
  blockSize: string;
  setBlockSize: React.Dispatch<React.SetStateAction<string>>;
  applyManualField: (setter: (val: string) => void, value: string) => void;
  protocolKind: SessionProtocolChoice['kind'];
  setProtocolKind: React.Dispatch<React.SetStateAction<SessionProtocolChoice['kind']>>;
  klineFastBaud: boolean;
  setKlineFastBaud: React.Dispatch<React.SetStateAction<boolean>>;
  sessionStatus: string | null;
  handleConfigureSession: () => Promise<void>;
  isBusy: boolean;
  isSimulatorBlocked?: boolean;
  isBusBlocked?: boolean;
  recoveryStatus?: FlashRecoveryStatusPayload | null;
  onClearRecoveryJournal?: () => Promise<void>;
  activeOp: 'idle' | 'dump' | 'uds23' | 'flash' | 'diag';
  handleDump: () => Promise<void>;
  handleDumpUds23: () => Promise<void>;
  dumpState: FlashState<DumpResultPayload> | null;
  udsDumpState: FlashState<UdsDumpPayload> | null;
  writeBoundaryError: string | null;
  safetyKnownEcu: boolean;
  safetyStockBackup: boolean;
  safetyChecksumEnabled: boolean;
  safetyContextError: string | null;
  syncSafetyContext: (known: boolean, stock: boolean, checksum: boolean) => Promise<boolean>;
  extendedSafety?: FlashExtendedSafetyUi;
  onUpdateExtendedSafety?: (next: FlashExtendedSafetyUi) => void;
  confirmText: string;
  setConfirmText: React.Dispatch<React.SetStateAction<string>>;
  canFlash: boolean;
  handleFlash: () => Promise<void>;
  flashState: FlashState<FlashResultPayload> | null;
  pushLog: (level: FlashLogLevel, message: string) => void;
}

export const FlashReadWriteTab: React.FC<FlashReadWriteTabProps> = ({
  hasRom,
  activeRomBytes,
  selectedPresetId,
  handleSelectPreset,
  motoProfiles,
  selectedMotoProfile,
  parsedStart,
  parsedLen,
  parsedBlock,
  computedEnd,
  rangeValid,
  advancedRangeOpen,
  setAdvancedRangeOpen,
  startAddr,
  setStartAddr,
  readLen,
  setReadLen,
  blockSize,
  setBlockSize,
  applyManualField,
  protocolKind,
  setProtocolKind,
  klineFastBaud,
  setKlineFastBaud,
  sessionStatus,
  handleConfigureSession,
  isBusy,
  isSimulatorBlocked = false,
  isBusBlocked = false,
  recoveryStatus = null,
  onClearRecoveryJournal,
  activeOp,
  handleDump,
  handleDumpUds23,
  dumpState,
  udsDumpState,
  writeBoundaryError,
  safetyKnownEcu,
  safetyStockBackup,
  safetyChecksumEnabled,
  safetyContextError,
  syncSafetyContext,
  extendedSafety,
  onUpdateExtendedSafety,
  confirmText,
  setConfirmText,
  canFlash,
  handleFlash,
  flashState,
  pushLog,
}) => (
  <>
    {recoveryStatus?.has_active_recovery && (
      <div
        data-testid="flash-recovery-journal-banner"
        role="alert"
        className="flex flex-wrap items-center justify-between gap-2 rounded border border-kiviRed/50 bg-kiviRed/10 px-3 py-2 text-[11px] text-kiviInk"
      >
        <div className="min-w-0 flex-1 space-y-0.5">
          <div className="font-semibold text-kiviRed">Interrupted Flash Recovery Journal Detected</div>
          <div className="text-[10px] text-kiviSecondary">
            {recoveryStatus.corrupt_journal_error
              ? `Corrupt journal error: ${recoveryStatus.corrupt_journal_error}`
              : recoveryStatus.journal
              ? `Target ${recoveryStatus.journal.target_ecm_id} | Stage ${recoveryStatus.journal.stage} | Written ${recoveryStatus.journal.bytes_written} / ${recoveryStatus.journal.total_rom_size} B`
              : 'Pending incomplete flash session.'}
          </div>
        </div>
        {onClearRecoveryJournal && (
          <button
            type="button"
            disabled={isBusy}
            onClick={() => void onClearRecoveryJournal()}
            className="min-h-[30px] shrink-0 cursor-pointer rounded border border-kiviRed/50 bg-kiviSurface px-2.5 py-1 text-[10px] font-semibold text-kiviRed hover:bg-kiviElevated focus-visible:outline-2 focus-visible:outline-kiviRed disabled:opacity-50"
          >
            Clear Recovery Journal
          </button>
        )}
      </div>
    )}

    {/* ECU / ROM Target & Range ------------------------------------ */}
    <section className="space-y-2.5 rounded-lg border border-kiviBorder bg-kiviBg/50 p-3">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div>
          <h3 className="text-[11px] font-semibold uppercase tracking-wide text-kiviMuted">
            ECU / ROM Target &amp; Range
          </h3>
          <p className="text-[10px] text-kiviMuted">
            Pick a vehicle or size preset to auto-fill flash memory boundaries safely.
          </p>
        </div>
        {recoveryStatus && (
          <span
            data-testid="flash-backup-vault-badge"
            className="rounded border border-kiviBorder bg-kiviSurface px-2 py-0.5 text-[10px] tabular-nums text-kiviSecondary"
          >
            Vault backups: {recoveryStatus.backup_vault_count}
          </span>
        )}
        <select
          aria-label="ECU or ROM size preset"
          value={selectedPresetId}
          onChange={(e) => handleSelectPreset(e.target.value)}
          className="w-full rounded border border-kiviBorder/70 bg-kiviSurface px-2 py-1 text-[11px] text-kiviInk sm:w-72"
        >
          {hasRom && activeRomBytes > 0 && (
            <optgroup label="Active Editor ROM">
              <option value="active_rom">
                Match Loaded ROM ({formatByteSize(activeRomBytes)})
              </option>
            </optgroup>
          )}
          <optgroup label="Standard ROM Sizes">
            {STANDARD_ROM_PRESETS.map((p) => (
              <option key={p.id} value={p.id}>
                {p.label}
              </option>
            ))}
          </optgroup>
          <optgroup label="Motorcycle ECU Profiles (Bootloader Guarded)">
            {motoProfiles.map((m) => (
              <option key={m.id} value={`${MOTO_PRESET_PREFIX}${m.id}`}>
                {m.make} {m.model} ({formatByteSize(m.rom_size_bytes)}) [{m.part_number}]
              </option>
            ))}
          </optgroup>
          <optgroup label="Manual">
            <option value="custom">Custom (Manual Hex Range)</option>
          </optgroup>
        </select>
      </div>

      <div className="grid grid-cols-2 gap-2 rounded border border-kiviBorder bg-kiviSurface px-2.5 py-1.5 font-sans text-[10px] sm:grid-cols-4">
        <div>
          <span className="block text-kiviMuted">Start</span>
          <span className="text-kiviInk">
            {Number.isInteger(parsedStart) && parsedStart >= 0
              ? formatHexAddr(parsedStart, 5)
              : 'invalid'}
          </span>
        </div>
        <div>
          <span className="block text-kiviMuted">Length</span>
          <span className="text-kiviInk tabular-nums">
            {Number.isInteger(parsedLen) && parsedLen > 0
              ? `${formatByteSize(parsedLen)} (${formatHexAddr(parsedLen, 4)})`
              : 'invalid'}
          </span>
        </div>
        <div>
          <span className="block text-kiviMuted">End</span>
          <span className="text-kiviInk">
            {computedEnd !== null ? formatHexAddr(computedEnd, 5) : 'invalid'}
          </span>
        </div>
        <div>
          <span className="block text-kiviMuted">Block</span>
          <span className="text-kiviInk tabular-nums">
            {Number.isInteger(parsedBlock) && parsedBlock > 0
              ? `${formatByteSize(parsedBlock)} (${formatHexAddr(parsedBlock, 2)})`
              : 'invalid'}
          </span>
        </div>
      </div>

      {selectedMotoProfile && (
        <div className="space-y-1.5 rounded border border-kiviAccent/30 bg-kiviAccent/5 p-2.5 text-[11px]">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-1.5 font-semibold text-kiviInk">
              <ShieldAlert className="h-3.5 w-3.5 text-kiviAccent" />
              <span>
                {selectedMotoProfile.make} {selectedMotoProfile.model}
              </span>
            </div>
            <span className="font-sans text-[10px] text-kiviMuted">
              {selectedMotoProfile.mcu} | {selectedMotoProfile.part_number}
            </span>
          </div>
          <div className="grid grid-cols-1 gap-1 font-sans text-[10px] text-kiviSecondary sm:grid-cols-2">
            <span>
              Read full ROM: 0x00000..={formatHexAddr(selectedMotoProfile.rom_size_bytes - 1, 5)}
            </span>
            <span className="text-kiviGreen">
              Safe write window: {formatHexAddr(selectedMotoProfile.writable_start, 5)}..=
              {formatHexAddr(selectedMotoProfile.writable_end_incl, 5)}
            </span>
            <span className="text-kiviWarn sm:col-span-2">
              Protected bootloader:{' '}
              {selectedMotoProfile.protected_ranges
                .map(([s, e]) => `${formatHexAddr(s, 5)}..=${formatHexAddr(e, 5)}`)
                .join(', ')}
              {selectedMotoProfile.checksum_offset !== null
                ? ` | Checksum @ ${formatHexAddr(selectedMotoProfile.checksum_offset, 5)}`
                : ''}
            </span>
          </div>
          <div className="flex flex-wrap gap-2 pt-0.5">
            <button
              type="button"
              onClick={() => {
                setStartAddr('0x00000');
                setReadLen(formatHexAddr(selectedMotoProfile.rom_size_bytes, 5));
                pushLog('info', 'Range set to full ROM read (including protected bootloader).');
              }}
              className="rounded border border-kiviBorder/70 bg-kiviSurface px-2 py-0.5 text-[10px] text-kiviSecondary hover:bg-kiviElevated"
            >
              Use Full Read Range
            </button>
            <button
              type="button"
              onClick={() => {
                const safeLen =
                  selectedMotoProfile.writable_end_incl - selectedMotoProfile.writable_start + 1;
                setStartAddr(formatHexAddr(selectedMotoProfile.writable_start, 5));
                setReadLen(formatHexAddr(safeLen, 5));
                pushLog(
                  'info',
                  `Range set to writable window ${formatHexAddr(selectedMotoProfile.writable_start, 5)}..=${formatHexAddr(selectedMotoProfile.writable_end_incl, 5)} (${formatByteSize(safeLen)}).`
                );
              }}
              className="rounded border border-kiviAccent/40 bg-kiviSurface px-2 py-0.5 text-[10px] text-kiviAccent hover:bg-kiviAccent/10"
            >
              Use Safe Write Window
            </button>
          </div>
        </div>
      )}

      <div>
        <button
          type="button"
          aria-expanded={advancedRangeOpen || !rangeValid}
          onClick={() => setAdvancedRangeOpen((v) => !v)}
          className="flex items-center gap-1 text-[11px] font-medium text-kiviSecondary hover:text-kiviInk"
        >
          {advancedRangeOpen || !rangeValid ? (
            <ChevronDown className="h-3.5 w-3.5" />
          ) : (
            <ChevronRight className="h-3.5 w-3.5" />
          )}
          <span>Advanced: Manual Hex Range</span>
        </button>

        {(advancedRangeOpen || !rangeValid) && (
          <div className="mt-2 space-y-1.5 rounded border border-kiviBorder bg-kiviSurface p-2.5">
            <Field
              label="Start address"
              hint="hex 0x... or dec"
              value={startAddr}
              onChange={(v) => applyManualField(setStartAddr, v)}
              ariaLabel="Flash start address"
            />
            <Field
              label="Length (bytes)"
              hint={Number.isInteger(parsedLen) && parsedLen > 0 ? `= ${formatByteSize(parsedLen)}` : undefined}
              value={readLen}
              onChange={(v) => applyManualField(setReadLen, v)}
              ariaLabel="Flash read length"
            />
            <Field
              label="Block size"
              hint={Number.isInteger(parsedBlock) && parsedBlock > 0 ? `= ${formatByteSize(parsedBlock)}` : undefined}
              value={blockSize}
              onChange={(v) => applyManualField(setBlockSize, v)}
              ariaLabel="Flash block size"
            />
            {!rangeValid && (
              <p className="text-[10px] text-kiviRed">
                Enter valid non-negative Start address and positive Length / Block size.
              </p>
            )}
          </div>
        )}
      </div>
    </section>

    {/* Session Protocol --------------------------------------------- */}
    <section className="space-y-2">
      <h3 className="text-[11px] font-semibold uppercase tracking-wide text-kiviMuted">
        Kernel &amp; Session Protocol
      </h3>
      <div className="flex flex-wrap items-center gap-2 text-[11px]">
        <select
          aria-label="ECU kernel session protocol"
          value={protocolKind}
          onChange={(e) => setProtocolKind(e.target.value as SessionProtocolChoice['kind'])}
          className="rounded border border-kiviBorder/70 bg-kiviBg px-2 py-1 text-kiviInk"
        >
          <option value="uds_standard">ISO 14229 UDS Standard</option>
          <option value="honda_keihin_k_line">Honda Keihin K-Line</option>
          <option value="honda_shindengen_k_line">Honda Shindengen K-Line</option>
          <option value="ram_kernel">RAM Resident Kernel</option>
        </select>
        {(protocolKind === 'honda_keihin_k_line' ||
          protocolKind === 'honda_shindengen_k_line') && (
          <label className="flex items-center gap-1 text-kiviSecondary">
            <input
              type="checkbox"
              checked={klineFastBaud}
              onChange={(e) => setKlineFastBaud(e.target.checked)}
            />
            <span>Fast K-Line Baud</span>
          </label>
        )}
        <button
          type="button"
          disabled={isBusy}
          onClick={() => void handleConfigureSession()}
          className="rounded border border-kiviAccent/40 bg-kiviAccent/15 px-2.5 py-1 text-kiviAccent hover:bg-kiviAccent/25 disabled:cursor-not-allowed disabled:opacity-50"
        >
          Configure Session
        </button>
        {sessionStatus && (
          <span className="font-sans text-[10px] text-kiviSecondary">{sessionStatus}</span>
        )}
      </div>
    </section>

    {/* Simulator isolation guard ----------------------------------- */}
    {isSimulatorBlocked && (
      <div
        data-testid="flash-simulator-blocked-banner"
        role="alert"
        className="rounded border border-kiviWarn/50 bg-kiviWarn/10 px-3 py-2 text-[11px] text-kiviWarn"
      >
        Physical ECU Read &amp; Flash operations are blocked while the Virtual Bench Simulator stream is connected. Disconnect the simulator in Telemetry before hardware I/O.
      </div>
    )}
    {isBusBlocked && !isSimulatorBlocked && (
      <div
        data-testid="flash-telemetry-interlock-banner"
        role="alert"
        className="rounded border border-kiviWarn/50 bg-kiviWarn/10 px-3 py-2 text-[11px] text-kiviWarn"
      >
        Telemetry Bus Interlock active: disconnect live OBD/serial telemetry streaming before ECU read or flash I/O.
      </div>
    )}

    {/* Dump --------------------------------------------------------- */}
    <section className="space-y-2">
      <h3 className="text-[11px] font-semibold uppercase tracking-wide text-kiviMuted">
        Read from ECU
      </h3>
      <button
        type="button"
        disabled={isBusy || isSimulatorBlocked || isBusBlocked || !rangeValid}
        onClick={() => void handleDump()}
        className="inline-flex cursor-pointer items-center gap-2 rounded bg-kiviAccent/20 px-3 py-1.5 text-[11px] text-kiviAccent hover:bg-kiviAccent/30 disabled:cursor-not-allowed disabled:opacity-50"
      >
        {activeOp === 'dump' ? (
          <Loader2 className="h-3.5 w-3.5 animate-spin" />
        ) : (
          <HardDriveDownload className="h-3.5 w-3.5" />
        )}
        <span>{activeOp === 'dump' ? 'Reading ECU...' : 'Read into editor'}</span>
      </button>
      <StateLine
        state={dumpState}
        render={(d) => (
          <span>
            Read {d.size ?? d.bytes.length} bytes from {formatHexAddr(d.baseAddress, 8)} in {d.blocksRead}{' '}
            blocks. The kernel was shut down afterwards.
          </span>
        )}
      />

      <div className="mt-2 border-t border-kiviBorder pt-2">
        <button
          type="button"
          disabled={isBusy || isSimulatorBlocked || isBusBlocked || !rangeValid}
          onClick={() => void handleDumpUds23()}
          className="inline-flex cursor-pointer items-center gap-2 rounded bg-kiviGreen/15 px-3 py-1.5 text-[11px] text-kiviGreen hover:bg-kiviGreen/25 disabled:cursor-not-allowed disabled:opacity-50"
        >
          {activeOp === 'uds23' ? (
            <Loader2 className="h-3.5 w-3.5 animate-spin" />
          ) : (
            <HardDriveDownload className="h-3.5 w-3.5" />
          )}
          <span>
            {activeOp === 'uds23' ? 'Reading UDS 0x23...' : 'Read via UDS 0x23 (no kernel)'}
          </span>
        </button>
        <p className="mt-1 text-[10px] text-kiviMuted">
          Works with a J2534 interface or an ELM327: no vendor kernel, no dongle. Not every ECU
          answers 0x23; if it refuses, use Read into editor above.
        </p>
        <StateLine
          state={udsDumpState}
          render={(d) => <span className="text-kiviGreen">{summariseUdsDump(d)}</span>}
        />
      </div>
    </section>

    {/* Flash -------------------------------------------------------- */}
    <section className="space-y-2">
      <h3 className="text-[11px] font-semibold uppercase tracking-wide text-kiviMuted">
        Write to ECU
      </h3>
      <p className="text-[11px] text-kiviMuted">
        {hasRom
          ? `Active workspace holds ${formatByteSize(activeRomBytes)} (${activeRomBytes.toLocaleString()} bytes). It will be written from ${Number.isInteger(parsedStart) && parsedStart >= 0 ? formatHexAddr(parsedStart, 5) : 'start address'} and verified.`
          : 'Load a ROM in the editor first. Nothing can be written without an image.'}
      </p>
      {writeBoundaryError && (
        <div className="space-y-1.5 rounded border border-kiviRed/40 bg-kiviRed/10 p-2 text-[11px] text-kiviRed">
          <p>{writeBoundaryError}</p>
          {selectedMotoProfile && parsedStart !== selectedMotoProfile.writable_start && (
            <button
              type="button"
              onClick={() => {
                setStartAddr(formatHexAddr(selectedMotoProfile.writable_start, 5));
                pushLog(
                  'info',
                  `Adjusted Start address to ${formatHexAddr(selectedMotoProfile.writable_start, 5)} to avoid bootloader.`
                );
              }}
              className="rounded border border-kiviRed/50 bg-kiviSurface px-2 py-0.5 text-[10px] font-medium text-kiviRed hover:bg-kiviElevated"
            >
              Set Start to Safe Write ({formatHexAddr(selectedMotoProfile.writable_start, 5)})
            </button>
          )}
        </div>
      )}
      <FlashSafetyChecklist
        knownEcu={safetyKnownEcu}
        stockBackup={safetyStockBackup}
        checksumEnabled={safetyChecksumEnabled}
        error={safetyContextError}
        onUpdate={(known, stock, checksum) => {
          void syncSafetyContext(known, stock, checksum);
        }}
        extended={extendedSafety}
        onUpdateExtended={onUpdateExtendedSafety}
      />
      <label className="flex items-center justify-between gap-2 text-[11px] text-kiviMuted">
        <span>
          Type <code className="rounded bg-kiviElevated px-1 font-sans">{CONFIRM_WORD}</code> to
          enable
        </span>
        <input
          type="text"
          aria-label="Flash confirmation word"
          value={confirmText}
          onChange={(e) => setConfirmText(e.target.value)}
          className="w-28 rounded border border-kiviBorder bg-kiviSurface px-1.5 py-0.5 font-sans text-kiviInk"
        />
      </label>
      <button
        type="button"
        disabled={!canFlash || isSimulatorBlocked || isBusBlocked}
        onClick={() => void handleFlash()}
        className={`inline-flex min-w-[164px] shrink-0 items-center justify-center gap-2 whitespace-nowrap rounded px-3 py-1.5 text-[11px] ${
          canFlash
            ? 'bg-kiviRed/15 text-kiviRed hover:bg-kiviRed/25'
            : 'cursor-not-allowed bg-kiviElevated text-kiviMuted'
        }`}
      >
        {activeOp === 'flash' ? (
          <Loader2 className="h-3.5 w-3.5 animate-spin" />
        ) : (
          <HardDriveUpload className="h-3.5 w-3.5" />
        )}
        <span>{activeOp === 'flash' ? 'Flashing & Verifying...' : 'Write and verify'}</span>
      </button>
      <StateLine
        state={flashState}
        render={(d) => (
          <span className={d.verified ? 'text-kiviGreen' : 'text-kiviRed'}>
            {summariseFlashResult(d)}
          </span>
        )}
      />
    </section>

    <DifferentialFlashPreview />
  </>
);
