/**
 * ECU dump & flash panel.
 *
 * ## What this is
 *
 * Moves ROM images to and from a connected ECU over J2534, Tactrix OpenPort 2.0,
 * ELM327 serial, DoIP, or SocketCAN. Beginners can pick an ECU or ROM size
 * preset without typing raw hex addresses, while advanced users can expand the
 * manual hex range controls at any time.
 *
 * ## Safety posture
 *
 * - Device risk and hardware warnings are always visible.
 * - Motorcycle ECU presets enforce writable vs protected bootloader ranges.
 * - Flashing requires typing an explicit confirmation word and passing safety checks.
 * - Browser builds have no hardware path; every bridge returns `null` cleanly.
 */

import React, { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { HorizontalScrollStrip } from '../layout/HorizontalScrollStrip';
import { isVirtualSimulatorStreamActive } from '../telemetry/telemetryPanelModel';
import { useTelemetryStore } from '../../stores/useTelemetryStore';
import {
  HardDriveDownload,
  Plug,
  Wrench,
} from 'lucide-react';
import {
  transportCanFlash,
  runDumpEcu,
  runFlashEcu,
  runListFlashDevices,
  runListSerialPorts,
  runDumpUds23,
  runListJ2534Drivers,
  runSelectedTransport,
  summariseFlashResult,
  summariseUdsDump,
  type DiscoveredDriverView,
  type DtcClearOutcome,
  type DtcReadOutcome,
  type EcuIdentitySummary,
  type EcuResetOutcome,
  type ElmBusProfile,
  type ElmCapabilityReport,
  type FlashDeviceView,
  type FlashState,
  type SerialPortView,
  type TransportChoice,
} from './flashController';
import { FlashTransportSection } from './FlashTransportSection';
import { FlashSafetyFlightCard } from './FlashSafetyFlightCard';
import { FlashDiagnosticsSection } from './FlashDiagnosticsSection';
import { FlashReadWriteTab } from './FlashReadWriteTab';
import { useFlashTransportHandlers } from './useFlashTransportHandlers';
import { FloatingWindow } from '../layout/FloatingWindow';
import { TOOL_WINDOW_SPECS } from '../layout/toolWindowRegistry';
import {
  bridgeClearFlashRecoveryJournal,
  bridgeConfirmFlashSafetyContext,
  bridgeConfigureFlashSession,
  bridgeDumpEcuStream,
  bridgeDumpEcuUds23Stream,
  bridgeFlashEcuWorkspaceStream,
  bridgeGetFlashRecoveryStatus,
  type DumpResultPayload,
  type FlashProgressEvent,
  type FlashRecoveryStatusPayload,
  type FlashResultPayload,
  type SessionProtocolChoice,
  type UdsDumpPayload,
} from '../../lib/flashBridge';
import type { FlashExtendedSafetyUi } from './FlashSafetyChecklist';
import {
  bridgeCheckMotoWriteBoundaries,
  bridgeListMotoEcuProfiles,
  type MotoEcuProfile,
} from '../../lib/bridge/ecuToolsBridge';
import { isDesktopApp } from '../../lib/tauriRuntime';
import { useMapStore } from '../../stores/useMapStore';
import { FlashActivityLog } from './FlashActivityLog';
import {
  appendFlashLog,
  FALLBACK_MOTO_PROFILES,
  formatByteSize,
  formatHexAddr,
  inferRecommendedProtocol,
  parseHexOrDec,
  STANDARD_ROM_PRESETS,
  validateMotoWriteRange,
  type FlashLogEntry,
  type FlashLogLevel,
} from './flashPresets';

export interface FlashPanelProps {
  isOpen: boolean;
  onClose: () => void;
  rom: Uint8Array | null;
  onDumped: (bytes: Uint8Array, baseAddress: number) => void;
  standalone?: boolean;
  initialTab?: FlashPanelTab;
}

const CONFIRM_WORD = 'FLASH';
const MOTO_PRESET_PREFIX = 'moto:';
type ActiveOperation = 'idle' | 'dump' | 'uds23' | 'flash' | 'diag';
type FlashPanelTab = 'flash' | 'diagnostics';

interface ProgressMilestoneState {
  lastStage: string;
  lastBucket: number;
}

export const FlashPanel: React.FC<FlashPanelProps> = ({
  isOpen,
  onClose,
  rom,
  onDumped,
  standalone = false,
  initialTab,
}) => {
  const romLoaded = useMapStore((s) => s.romLoaded);
  const romSize = useMapStore((s) => s.romSize);
  const activeDocId = useMapStore((s) => s.activeDocId);
  const romRevision = useMapStore((s) => s.romRevision);
  const hashes = useMapStore((s) => s.hashes);
  const refreshRomSession = useMapStore((s) => s.refreshRomSession);
  const hasRom = romLoaded || rom !== null;
  const activeRomBytes = rom?.length ?? romSize;

  const [devices, setDevices] = useState<FlashDeviceView[] | null>(null);
  const [deviceState, setDeviceState] = useState<FlashState<FlashDeviceView[]> | null>(null);

  const [motoProfiles, setMotoProfiles] = useState<MotoEcuProfile[]>(() => [
    ...FALLBACK_MOTO_PROFILES,
  ]);
  const [selectedPresetId, setSelectedPresetId] = useState<string>('std_64k');
  const [advancedRangeOpen, setAdvancedRangeOpen] = useState(false);

  const [startAddr, setStartAddr] = useState('0x0000');
  const [readLen, setReadLen] = useState('0x10000');
  const [blockSize, setBlockSize] = useState('0x100');

  const [drivers, setDrivers] = useState<FlashState<DiscoveredDriverView[]> | null>(null);
  const [serialPorts, setSerialPorts] = useState<SerialPortView[]>([]);
  const [transport, setTransport] = useState<TransportChoice | null>(null);
  const [transportError, setTransportError] = useState<string | null>(null);
  const [serialPort, setSerialPort] = useState('/dev/ttyUSB0');
  const serialPortRef = useRef(serialPort);
  serialPortRef.current = serialPort;
  const busyRef = useRef(false);
  const boundarySeqRef = useRef(0);
  const milestoneRef = useRef<ProgressMilestoneState>({ lastStage: '', lastBucket: -1 });
  const prevDocRevRef = useRef(`${activeDocId ?? ''}|${romRevision}`);

  const [doipHost, setDoipHost] = useState('192.168.0.10:13400');
  const [canIface, setCanIface] = useState('can0');
  const [elmBaudRate, setElmBaudRate] = useState<number | undefined>(undefined);
  const [elmBusProfile, setElmBusProfile] = useState<ElmBusProfile>('auto');
  const [elmWifiEndpoint, setElmWifiEndpoint] = useState('192.168.0.10:35000');
  const [klineBaudRate, setKlineBaudRate] = useState<number>(10400);
  const [elmCapabilities, setElmCapabilities] = useState<FlashState<ElmCapabilityReport> | null>(
    null
  );
  const [dumpState, setDumpState] = useState<FlashState<DumpResultPayload> | null>(null);
  const [udsDumpState, setUdsDumpState] = useState<FlashState<UdsDumpPayload> | null>(null);
  const [flashState, setFlashState] = useState<FlashState<FlashResultPayload> | null>(null);
  const [confirmText, setConfirmText] = useState('');
  const [safetyKnownEcu, setSafetyKnownEcu] = useState(false);
  const [safetyStockBackup, setSafetyStockBackup] = useState(false);
  const [safetyChecksumEnabled, setSafetyChecksumEnabled] = useState(true);
  const [safetyContextError, setSafetyContextError] = useState<string | null>(null);
  const [extendedSafety, setExtendedSafety] = useState<FlashExtendedSafetyUi>({
    allowUnreadableVoltage: false,
    allowUnrecognizedChecksum: false,
    allowPartialChecksum: false,
    expectedVin: '',
    preferDifferential: false,
    skipBlankErase: false,
  });
  const [recoveryStatus, setRecoveryStatus] = useState<FlashRecoveryStatusPayload | null>(null);
  const [protocolKind, setProtocolKind] = useState<SessionProtocolChoice['kind']>('uds_standard');
  const [klineFastBaud, setKlineFastBaud] = useState(true);
  const [sessionStatus, setSessionStatus] = useState<string | null>(null);
  const [streamProgress, setStreamProgress] = useState<FlashProgressEvent | null>(null);
  const [activeOp, setActiveOp] = useState<ActiveOperation>('idle');
  const [panelTab, setPanelTab] = useState<FlashPanelTab>('flash');
  const [autoConnecting, setAutoConnecting] = useState(false);
  const [logs, setLogs] = useState<FlashLogEntry[]>([]);
  const [remoteBoundaryError, setRemoteBoundaryError] = useState<string | null>(null);
  const [ecuInfoState, setEcuInfoState] = useState<FlashState<EcuIdentitySummary> | null>(null);
  const [dtcReadState, setDtcReadState] = useState<FlashState<DtcReadOutcome> | null>(null);
  const [dtcClearState, setDtcClearState] = useState<FlashState<DtcClearOutcome> | null>(null);
  const [ecuResetState, setEcuResetState] = useState<FlashState<EcuResetOutcome> | null>(null);

  const pushLog = useCallback((level: FlashLogLevel, message: string) => {
    setLogs((prev) => appendFlashLog(prev, level, message));
  }, []);

  const recordStreamProgress = useCallback(
    (ev: FlashProgressEvent) => {
      setStreamProgress(ev);
      const bucket = Math.floor(Math.max(0, Math.min(100, ev.percent)) / 25);
      const prev = milestoneRef.current;
      if (ev.stage !== prev.lastStage || bucket > prev.lastBucket || ev.percent >= 100) {
        milestoneRef.current = { lastStage: ev.stage, lastBucket: bucket };
        pushLog('info', `[${ev.stage.toUpperCase()} ${ev.percent}%] ${ev.message}`);
      }
    },
    [pushLog]
  );

  const refreshDevices = useCallback(async () => {
    const [state, driverState, ports, selected, profiles, recStatus] = await Promise.all([
      runListFlashDevices(),
      runListJ2534Drivers(),
      runListSerialPorts(),
      runSelectedTransport(),
      bridgeListMotoEcuProfiles().catch((err) => {
        console.warn('Moto ECU profiles unavailable:', err);
        return null;
      }),
      bridgeGetFlashRecoveryStatus().catch(() => null),
    ]);
    setRecoveryStatus(recStatus);
    setDeviceState(state);
    setDevices(state.kind === 'ok' ? state.data : null);
    setDrivers(driverState);
    if (ports.kind === 'ok') {
      setSerialPorts(ports.data);
      if (ports.data.length > 0 && serialPortRef.current === '/dev/ttyUSB0') {
        setSerialPort(ports.data[0].port_name);
      }
    }
    setTransport(selected);
    if (profiles && profiles.length > 0) {
      setMotoProfiles(profiles);
    }
  }, []);

  useEffect(() => {
    if (isOpen) {
      if (initialTab) setPanelTab(initialTab);
      void refreshDevices();
    }
  }, [isOpen, initialTab, refreshDevices]);

  const parsedStart = useMemo(() => parseHexOrDec(startAddr), [startAddr]);
  const parsedLen = useMemo(() => parseHexOrDec(readLen), [readLen]);
  const parsedBlock = useMemo(() => parseHexOrDec(blockSize), [blockSize]);

  const rangeValid =
    Number.isInteger(parsedStart) &&
    parsedStart >= 0 &&
    parsedStart <= 0xffffffff &&
    Number.isInteger(parsedLen) &&
    parsedLen > 0 &&
    Number.isInteger(parsedBlock) &&
    parsedBlock > 0;

  const selectedMotoProfile = useMemo(() => {
    if (!selectedPresetId.startsWith(MOTO_PRESET_PREFIX)) return null;
    const id = selectedPresetId.slice(MOTO_PRESET_PREFIX.length);
    return motoProfiles.find((p) => p.id === id) ?? null;
  }, [selectedPresetId, motoProfiles]);

  useEffect(() => {
    if (!isOpen || !selectedMotoProfile || !hasRom || activeRomBytes <= 0 || !isDesktopApp()) {
      setRemoteBoundaryError(null);
      return;
    }
    if (!Number.isInteger(parsedStart) || parsedStart < 0) {
      setRemoteBoundaryError(null);
      return;
    }
    const seq = ++boundarySeqRef.current;
    void bridgeCheckMotoWriteBoundaries(selectedMotoProfile.id, parsedStart, activeRomBytes).then(
      (err) => {
        if (boundarySeqRef.current === seq) {
          setRemoteBoundaryError(err);
        }
      }
    );
  }, [isOpen, selectedMotoProfile, hasRom, activeRomBytes, parsedStart]);

  const localBoundary = useMemo(() => {
    if (!selectedMotoProfile || !hasRom || activeRomBytes <= 0) return null;
    if (!Number.isInteger(parsedStart) || parsedStart < 0) {
      return { ok: false, reason: 'Start address must be a valid non-negative integer.' };
    }
    return validateMotoWriteRange(selectedMotoProfile, parsedStart, activeRomBytes);
  }, [selectedMotoProfile, hasRom, activeRomBytes, parsedStart]);

  const writeBoundaryError =
    hasRom && selectedMotoProfile
      ? remoteBoundaryError ?? (localBoundary && !localBoundary.ok ? localBoundary.reason : null)
      : null;

  const handleSelectPreset = useCallback(
    (nextId: string) => {
      setSelectedPresetId(nextId);
      if (nextId === 'custom') {
        setAdvancedRangeOpen(true);
        pushLog('info', 'Switched range mode to Custom manual hex entry.');
        return;
      }
      if (nextId === 'active_rom' && activeRomBytes > 0) {
        const lenHex = formatHexAddr(activeRomBytes, 4);
        setStartAddr('0x0000');
        setReadLen(lenHex);
        setBlockSize('0x100');
        pushLog(
          'info',
          `Preset set to Active Editor ROM (${formatByteSize(activeRomBytes)}, range 0x0000..=${formatHexAddr(activeRomBytes - 1, 4)}).`
        );
        return;
      }
      const std = STANDARD_ROM_PRESETS.find((p) => p.id === nextId);
      if (std) {
        setStartAddr(formatHexAddr(std.startAddress, 4));
        setReadLen(formatHexAddr(std.sizeBytes, 4));
        setBlockSize(formatHexAddr(std.blockSize, 3));
        setProtocolKind(std.protocol);
        pushLog('info', `Preset applied: ${std.label}.`);
        return;
      }
      if (nextId.startsWith(MOTO_PRESET_PREFIX)) {
        const profile = motoProfiles.find((p) => p.id === nextId.slice(MOTO_PRESET_PREFIX.length));
        if (profile) {
          const recommendedProto = inferRecommendedProtocol(profile);
          setStartAddr('0x00000');
          setReadLen(formatHexAddr(profile.rom_size_bytes, 5));
          setBlockSize('0x100');
          setProtocolKind(recommendedProto);
          pushLog(
            'info',
            `ECU preset applied: ${profile.make} ${profile.model} (${formatByteSize(profile.rom_size_bytes)}, safe write ${formatHexAddr(profile.writable_start, 5)}..=${formatHexAddr(profile.writable_end_incl, 5)}, protocol ${recommendedProto}).`
          );
        }
      }
    },
    [activeRomBytes, motoProfiles, pushLog]
  );

  const applyManualField = useCallback(
    (setter: (val: string) => void, value: string) => {
      setter(value);
      if (!selectedPresetId.startsWith(MOTO_PRESET_PREFIX)) {
        setSelectedPresetId('custom');
      }
    },
    [selectedPresetId]
  );

  const {
    attachOpenPort2,
    attachJ2534,
    attachSerial,
    attachElmWifi,
    attachKLineSerial,
    handleProbeElmCapabilities,
    handleReconfigureTransport,
    handleAutoConnect,
    attachDoIp,
    attachSocketCan,
    detachTransport,
    handleReadEcuInfo,
    handleReadDtcs,
    handleClearDtcs,
    handleEcuReset,
  } = useFlashTransportHandlers({
    serialPort,
    setSerialPort,
    elmBaudRate,
    elmBusProfile,
    elmWifiEndpoint,
    klineBaudRate,
    doipHost,
    canIface,
    autoConnecting,
    setAutoConnecting,
    busyRef,
    setTransport,
    setTransportError,
    setElmCapabilities,
    setPanelTab,
    setActiveOp,
    setEcuInfoState,
    setDtcReadState,
    setDtcClearState,
    setEcuResetState,
    pushLog,
    refreshDevices,
  });

  const handleConfigureSession = useCallback(async () => {
    if (busyRef.current) {
      pushLog('warn', 'Cannot reconfigure flash session while an ECU operation is in progress.');
      return;
    }
    const choice: SessionProtocolChoice =
      protocolKind === 'honda_keihin_k_line'
        ? { kind: 'honda_keihin_k_line', fast_baud: klineFastBaud }
        : protocolKind === 'honda_shindengen_k_line'
          ? { kind: 'honda_shindengen_k_line', fast_baud: klineFastBaud }
          : protocolKind === 'ram_kernel'
            ? { kind: 'ram_kernel', arch: 'sh7058', ram_load_address: 0xffff8000, kernel_payload: [] }
            : { kind: 'uds_standard' };
    const err = await bridgeConfigureFlashSession(choice, activeRomBytes || undefined);
    const statusText = err ? `Session config: ${err}` : `Session configured: ${protocolKind}`;
    setSessionStatus(statusText);
    pushLog(err ? 'warn' : 'ok', statusText);
  }, [protocolKind, klineFastBaud, activeRomBytes, pushLog]);

  const handleDump = useCallback(async () => {
    const tState = useTelemetryStore.getState();
    if (
      isVirtualSimulatorStreamActive({
        telemetrySource: tState.telemetrySource,
        connectionState: tState.connectionState.state,
        selectedDriverId: tState.selectedDriverId,
        identity: tState.identity,
        latestFrame: tState.latestFrame,
      })
    ) {
      pushLog('error', 'Blocked: disconnect Virtual Bench Simulator before physical ECU read.');
      return;
    }
    if (busyRef.current) return;
    busyRef.current = true;
    setActiveOp('dump');
    milestoneRef.current = { lastStage: '', lastBucket: -1 };
    const address = parseHexOrDec(startAddr);
    const length = parseHexOrDec(readLen);
    const block = parseHexOrDec(blockSize);
    pushLog(
      'info',
      `Starting kernel ECU read: ${formatByteSize(length)} @ ${formatHexAddr(address, 5)} (block ${formatByteSize(block)}).`
    );
    setStreamProgress({
      stage: 'reading',
      percent: 5,
      bytes_done: 0,
      bytes_total: Number.isFinite(length) && length > 0 ? length : 0,
      message: `Connecting kernel to read @ ${formatHexAddr(address, 5)}...`,
    });
    try {
      const streamed = await bridgeDumpEcuStream(
        address,
        length,
        block,
        recordStreamProgress,
        true
      );
      if (streamed) {
        if (streamed.loaded_into_workspace) {
          await refreshRomSession();
          void useMapStore.getState().verifyChecksum();
          void useMapStore.getState().refreshSafetyOverview();
        } else if (streamed.bytes) {
          await onDumped(new Uint8Array(streamed.bytes), streamed.base_address);
        }
        setDumpState({
          kind: 'ok',
          data: {
            baseAddress: streamed.base_address,
            bytes: [],
            blocksRead: streamed.blocks_read,
            size: streamed.size,
          },
        });
        const hashNote = streamed.hashes ? `, SHA-256 ${streamed.hashes.sha256.slice(0, 12)}...` : '';
        pushLog(
          'ok',
          `Read completed: ${formatByteSize(streamed.size)} in ${streamed.blocks_read} blocks${hashNote}.`
        );
        return;
      }
      const state = await runDumpEcu(undefined, address, length, block);
      if (state.kind === 'ok') {
        const dumpedLen = state.data.bytes.length;
        await onDumped(new Uint8Array(state.data.bytes), state.data.baseAddress);
        setDumpState({
          kind: 'ok',
          data: {
            baseAddress: state.data.baseAddress,
            bytes: [],
            blocksRead: state.data.blocksRead,
            size: dumpedLen,
          },
        });
        setStreamProgress({
          stage: 'complete',
          percent: 100,
          bytes_done: dumpedLen,
          bytes_total: dumpedLen,
          message: `Dump finished (${state.data.blocksRead} blocks)`,
        });
        pushLog(
          'ok',
          `Read completed: ${formatByteSize(dumpedLen)} in ${state.data.blocksRead} blocks.`
        );
      } else {
        setDumpState(state);
        setStreamProgress(null);
        pushLog(state.kind === 'no-backend' ? 'warn' : 'error', state.message);
      }
    } catch (err) {
      setStreamProgress(null);
      const msg = String(err);
      setDumpState({ kind: 'error', message: msg });
      pushLog('error', `ECU read failed: ${msg}`);
    } finally {
      busyRef.current = false;
      setActiveOp('idle');
      if (isDesktopApp()) {
        void bridgeGetFlashRecoveryStatus().then(setRecoveryStatus).catch(() => {});
      }
    }
  }, [startAddr, readLen, blockSize, onDumped, refreshRomSession, pushLog, recordStreamProgress]);

  const handleDumpUds23 = useCallback(async () => {
    const tState = useTelemetryStore.getState();
    if (
      isVirtualSimulatorStreamActive({
        telemetrySource: tState.telemetrySource,
        connectionState: tState.connectionState.state,
        selectedDriverId: tState.selectedDriverId,
        identity: tState.identity,
        latestFrame: tState.latestFrame,
      })
    ) {
      pushLog('error', 'Blocked: disconnect Virtual Bench Simulator before UDS 0x23 read.');
      return;
    }
    if (busyRef.current) return;
    busyRef.current = true;
    setActiveOp('uds23');
    milestoneRef.current = { lastStage: '', lastBucket: -1 };
    const address = parseHexOrDec(startAddr);
    const length = parseHexOrDec(readLen);
    const block = parseHexOrDec(blockSize);
    pushLog(
      'info',
      `Starting UDS 0x23 read: ${formatByteSize(length)} @ ${formatHexAddr(address, 5)} (block ${formatByteSize(block)}).`
    );
    setStreamProgress({
      stage: 'reading',
      percent: 5,
      bytes_done: 0,
      bytes_total: Number.isFinite(length) && length > 0 ? length : 0,
      message: `Requesting UDS 0x23 ReadMemoryByAddress @ ${formatHexAddr(address, 5)}...`,
    });
    try {
      const streamed = await bridgeDumpEcuUds23Stream(
        address,
        length,
        block,
        recordStreamProgress,
        true
      );
      if (streamed) {
        if (streamed.loaded_into_workspace) {
          await refreshRomSession();
          void useMapStore.getState().verifyChecksum();
          void useMapStore.getState().refreshSafetyOverview();
        } else if (streamed.bytes) {
          await onDumped(new Uint8Array(streamed.bytes), streamed.base_address);
        }
        setUdsDumpState({
          kind: 'ok',
          data: {
            baseAddress: streamed.base_address,
            bytes: [],
            blocksRead: streamed.blocks_read,
            pendingRetries: streamed.pending_retries,
            size: streamed.size,
          },
        });
        const hashNote = streamed.hashes ? `, SHA-256 ${streamed.hashes.sha256.slice(0, 12)}...` : '';
        pushLog(
          'ok',
          `UDS 0x23 read completed: ${formatByteSize(streamed.size)} in ${streamed.blocks_read} blocks (${streamed.pending_retries} retries)${hashNote}.`
        );
        return;
      }
      const state = await runDumpUds23(undefined, address, length, block);
      if (state.kind === 'ok') {
        const dumpedLen = state.data.bytes.length;
        const summaryMsg = summariseUdsDump(state.data);
        await onDumped(new Uint8Array(state.data.bytes), state.data.baseAddress);
        setUdsDumpState({
          kind: 'ok',
          data: {
            baseAddress: state.data.baseAddress,
            bytes: [],
            blocksRead: state.data.blocksRead,
            pendingRetries: state.data.pendingRetries,
            size: dumpedLen,
          },
        });
        setStreamProgress({
          stage: 'complete',
          percent: 100,
          bytes_done: dumpedLen,
          bytes_total: dumpedLen,
          message: summaryMsg,
        });
        pushLog('ok', summaryMsg);
      } else {
        setUdsDumpState(state);
        setStreamProgress(null);
        pushLog(state.kind === 'no-backend' ? 'warn' : 'error', state.message);
      }
    } catch (err) {
      setStreamProgress(null);
      const msg = String(err);
      setUdsDumpState({ kind: 'error', message: msg });
      pushLog('error', `UDS 0x23 read failed: ${msg}`);
    } finally {
      busyRef.current = false;
      setActiveOp('idle');
      if (isDesktopApp()) {
        void bridgeGetFlashRecoveryStatus().then(setRecoveryStatus).catch(() => {});
      }
    }
  }, [startAddr, readLen, blockSize, onDumped, refreshRomSession, pushLog, recordStreamProgress]);

  const syncSafetyContext = useCallback(
    async (known: boolean, stock: boolean, checksum: boolean): Promise<boolean> => {
      setSafetyKnownEcu(known);
      setSafetyStockBackup(stock);
      setSafetyChecksumEnabled(checksum);
      if (!isDesktopApp()) {
        setSafetyContextError(null);
        return true;
      }
      const err = await bridgeConfirmFlashSafetyContext({
        isKnownEcu: known,
        stockWrittenFirst: stock,
        expectedRomSize: selectedMotoProfile?.rom_size_bytes ?? null,
        checksumCorrectionEnabled: checksum,
        allowUnreadableVoltage: extendedSafety.allowUnreadableVoltage,
        allowUnrecognizedChecksum: extendedSafety.allowUnrecognizedChecksum,
        allowPartialChecksum: extendedSafety.allowPartialChecksum,
        expectedVin: extendedSafety.expectedVin.trim() || null,
        preferDifferential: extendedSafety.preferDifferential,
        skipBlankErase: extendedSafety.skipBlankErase,
        ecmProfileId: selectedMotoProfile?.id ?? null,
      });
      setSafetyContextError(err);
      if (err) {
        pushLog('warn', `Flash safety confirmation: ${err}`);
        return false;
      }
      pushLog(
        'info',
        `Flash safety context updated (knownEcu=${known}, stockBaseline=${stock}, checksumGuard=${checksum}).`
      );
      return true;
    },
    [activeRomBytes, extendedSafety, selectedMotoProfile, pushLog]
  );

  const handleClearRecoveryJournal = useCallback(async () => {
    try {
      const ok = await bridgeClearFlashRecoveryJournal();
      if (ok) {
        pushLog('info', 'Cleared flash recovery journal state.');
        const nextStatus = await bridgeGetFlashRecoveryStatus().catch(() => null);
        setRecoveryStatus(nextStatus);
      }
    } catch (err) {
      pushLog('warn', `Failed clearing recovery journal: ${String(err)}`);
    }
  }, [pushLog]);

  const handleFlash = useCallback(async () => {
    const tState = useTelemetryStore.getState();
    if (
      isVirtualSimulatorStreamActive({
        telemetrySource: tState.telemetrySource,
        connectionState: tState.connectionState.state,
        selectedDriverId: tState.selectedDriverId,
        identity: tState.identity,
        latestFrame: tState.latestFrame,
      })
    ) {
      pushLog('error', 'Blocked: disconnect Virtual Bench Simulator before physical ECU flash.');
      return;
    }
    if (
      !hasRom ||
      busyRef.current ||
      writeBoundaryError ||
      !safetyKnownEcu ||
      !safetyStockBackup ||
      confirmText.trim() !== CONFIRM_WORD ||
      !transportCanFlash(transport)
    ) {
      return;
    }
    busyRef.current = true;
    setActiveOp('flash');
    milestoneRef.current = { lastStage: '', lastBucket: -1 };
    const address = parseHexOrDec(startAddr);
    const block = parseHexOrDec(blockSize);
    pushLog(
      'warn',
      `Starting ECU write: ${formatByteSize(activeRomBytes)} @ ${formatHexAddr(address, 5)} (block ${formatByteSize(block)}). Do not interrupt power.`
    );
    try {
      if (isDesktopApp()) {
        const safetyErr = await bridgeConfirmFlashSafetyContext({
          isKnownEcu: safetyKnownEcu,
          stockWrittenFirst: safetyStockBackup,
          expectedRomSize: selectedMotoProfile?.rom_size_bytes ?? null,
          checksumCorrectionEnabled: safetyChecksumEnabled,
          allowUnreadableVoltage: extendedSafety.allowUnreadableVoltage,
          allowUnrecognizedChecksum: extendedSafety.allowUnrecognizedChecksum,
          allowPartialChecksum: extendedSafety.allowPartialChecksum,
          expectedVin: extendedSafety.expectedVin.trim() || null,
          preferDifferential: extendedSafety.preferDifferential,
          skipBlankErase: extendedSafety.skipBlankErase,
          ecmProfileId: selectedMotoProfile?.id ?? null,
        });
        if (safetyErr) {
          setSafetyContextError(safetyErr);
          setFlashState({ kind: 'error', message: safetyErr });
          pushLog('error', `Pre-flash safety gate blocked write: ${safetyErr}`);
          return;
        }
        setSafetyContextError(null);
      }
      if (isDesktopApp() && romLoaded) {
        setStreamProgress({
          stage: 'preparing',
          percent: 5,
          bytes_done: 0,
          bytes_total: romSize,
          message: 'Preparing active workspace ROM for flash...',
        });
        const outcome = await bridgeFlashEcuWorkspaceStream(
          address,
          block,
          recordStreamProgress,
          activeDocId,
          hashes?.sha256 ?? null
        );
        if (outcome) {
          setFlashState({ kind: 'ok', data: outcome });
          setConfirmText('');
          pushLog(outcome.verified ? 'ok' : 'error', summariseFlashResult(outcome));
          await refreshRomSession();
          void useMapStore.getState().verifyChecksum();
          return;
        }
      }
      if (!rom) {
        const state = await runFlashEcu(undefined, address, new Uint8Array(0), block);
        setFlashState(state);
        setStreamProgress(null);
        pushLog('error', state.kind === 'error' ? state.message : 'No writable ROM buffer.');
        return;
      }
      const state = await runFlashEcu(undefined, address, rom, block);
      setFlashState(state);
      if (state.kind === 'ok') {
        setConfirmText('');
        setStreamProgress({
          stage: 'complete',
          percent: 100,
          bytes_done: state.data.bytesWritten,
          bytes_total: state.data.bytesWritten,
          message: summariseFlashResult(state.data),
        });
        pushLog(state.data.verified ? 'ok' : 'error', summariseFlashResult(state.data));
      } else {
        setStreamProgress(null);
        pushLog(state.kind === 'no-backend' ? 'warn' : 'error', state.message);
      }
    } catch (err) {
      setStreamProgress(null);
      const msg = String(err);
      setFlashState({ kind: 'error', message: msg });
      pushLog('error', `ECU flash failed: ${msg}`);
    } finally {
      busyRef.current = false;
      setActiveOp('idle');
      if (isDesktopApp()) {
        void bridgeGetFlashRecoveryStatus().then(setRecoveryStatus).catch(() => {});
      }
    }
  }, [
    hasRom,
    writeBoundaryError,
    safetyKnownEcu,
    safetyStockBackup,
    safetyChecksumEnabled,
    extendedSafety,
    selectedMotoProfile,
    startAddr,
    blockSize,
    activeRomBytes,
    activeDocId,
    hashes?.sha256,
    confirmText,
    transport,
    rom,
    romLoaded,
    romSize,
    refreshRomSession,
    pushLog,
    recordStreamProgress,
  ]);

  useEffect(() => {
    const key = `${activeDocId ?? ''}|${romRevision}`;
    if (key !== prevDocRevRef.current) {
      prevDocRevRef.current = key;
      setConfirmText('');
      setSafetyKnownEcu(false);
      setSafetyStockBackup(false);
    }
  }, [activeDocId, romRevision]);

  const handleCloseSafe = useCallback(() => {
    if (busyRef.current) {
      pushLog(
        'warn',
        'Blocked closing ECU Read & Flash while a hardware operation is still in progress.'
      );
      return;
    }
    onClose();
  }, [onClose, pushLog]);

  const telemetryConnectionState = useTelemetryStore((s) => s.connectionState);
  const telemetrySource = useTelemetryStore((s) => s.telemetrySource);
  const telemetryIdentity = useTelemetryStore((s) => s.identity);
  const telemetryFrame = useTelemetryStore((s) => s.latestFrame);
  const telemetryDriverId = useTelemetryStore((s) => s.selectedDriverId);

  if (!isOpen) return null;

  const isBusy = activeOp !== 'idle';
  const activeDevice = devices && devices.length > 0 ? devices[0] : null;
  const isSimulatorBlocked = isVirtualSimulatorStreamActive({
    telemetrySource,
    connectionState: telemetryConnectionState.state,
    selectedDriverId: telemetryDriverId,
    identity: telemetryIdentity,
    latestFrame: telemetryFrame,
  });
  const isBusBlocked =
    isSimulatorBlocked ||
    Boolean(recoveryStatus?.telemetry_bus_active) ||
    telemetryConnectionState.state === 'Connected';
  const computedEnd =
    Number.isInteger(parsedStart) && Number.isInteger(parsedLen) && parsedLen > 0
      ? parsedStart + parsedLen - 1
      : null;

  const flashEndValid =
    activeRomBytes <= 0 ||
    (Number.isInteger(parsedStart) && parsedStart + activeRomBytes - 1 <= 0xffffffff);

  const canFlash =
    !isBusy &&
    !isSimulatorBlocked &&
    !isBusBlocked &&
    transportCanFlash(transport) &&
    activeDevice !== null &&
    hasRom &&
    safetyKnownEcu &&
    safetyStockBackup &&
    confirmText.trim() === CONFIRM_WORD &&
    Number.isInteger(parsedStart) &&
    parsedStart >= 0 &&
    parsedStart <= 0xffffffff &&
    (computedEnd === null || computedEnd <= 0xffffffff) &&
    flashEndValid &&
    Number.isInteger(parsedBlock) &&
    parsedBlock > 0 &&
    writeBoundaryError === null;

  return (
    <FloatingWindow
      windowId="flash"
      isOpen={isOpen}
      onClose={handleCloseSafe}
      title="ECU Read & Flash"
      titleId="flash-panel-title"
      badge="hardware path"
      icon={<Plug className="h-4 w-4" />}
      defaultWidth={TOOL_WINDOW_SPECS.flash.width}
      defaultHeight={TOOL_WINDOW_SPECS.flash.height}
      minWidth={TOOL_WINDOW_SPECS.flash.minWidth}
      minHeight={TOOL_WINDOW_SPECS.flash.minHeight}
      dock={TOOL_WINDOW_SPECS.flash.dock}
      standalone={standalone}
      popoutToolId="flash"
      closeLabel="Close ECU read and flash panel"
    >
      <div className="flex-1 space-y-4 overflow-y-auto p-4">
          <FlashTransportSection
            isBusy={isBusy}
            autoConnecting={autoConnecting}
            transport={transport}
            transportError={transportError}
            deviceState={deviceState}
            activeDevice={activeDevice}
            drivers={drivers}
            serialPorts={serialPorts}
            serialPort={serialPort}
            onChangeSerialPort={setSerialPort}
            elmBaudRate={elmBaudRate}
            onChangeElmBaudRate={setElmBaudRate}
            elmBusProfile={elmBusProfile}
            onChangeElmBusProfile={setElmBusProfile}
            elmWifiEndpoint={elmWifiEndpoint}
            onChangeElmWifiEndpoint={setElmWifiEndpoint}
            klineBaudRate={klineBaudRate}
            onChangeKlineBaudRate={setKlineBaudRate}
            elmCapabilities={elmCapabilities}
            onProbeElmCapabilities={() => void handleProbeElmCapabilities()}
            doipHost={doipHost}
            onChangeDoipHost={setDoipHost}
            canIface={canIface}
            onChangeCanIface={setCanIface}
            onAutoConnect={() => void handleAutoConnect()}
            onRefresh={() => void refreshDevices()}
            onDetach={() => void detachTransport()}
            onAttachOpenPort2={(port) => void attachOpenPort2(port)}
            onAttachSerial={(port) => void attachSerial(port)}
            onAttachElmWifi={() => void attachElmWifi()}
            onAttachKLineSerial={(port) => void attachKLineSerial(port)}
            onReconfigureTransport={(p, b, tx, rx, noCs) =>
              void handleReconfigureTransport(p, b, tx, rx, noCs)
            }
            onAttachJ2534={(path) => void attachJ2534(path)}
            onAttachDoIp={() => void attachDoIp()}
            onAttachSocketCan={() => void attachSocketCan()}
          />

          <FlashSafetyFlightCard onLog={pushLog} />

          {/* Mode Tabs ---------------------------------------------------- */}
          <HorizontalScrollStrip
            role="tablist"
            ariaLabel="ECU Flash and Diagnostics modes"
            stripTestId="flash-mode-tab-strip"
            depKey={panelTab}
            activeSelector='[aria-selected="true"]'
            className="min-h-[44px] rounded-lg border border-kiviBorder bg-kiviBg/70 px-1.5 py-1"
            stripClassName="gap-1.5"
            arrowSize="xs"
            scrollLeftLabel="Scroll mode tabs left"
            scrollRightLabel="Scroll mode tabs right"
          >
            <button
              type="button"
              role="tab"
              aria-selected={panelTab === 'flash'}
              onClick={() => setPanelTab('flash')}
              className={`inline-flex h-7 min-w-fit flex-1 shrink-0 items-center justify-center gap-1.5 whitespace-nowrap rounded-md px-3 font-sans text-[11px] font-medium transition-colors focus-visible:ring-2 focus-visible:ring-kiviAccent ${
                panelTab === 'flash'
                  ? 'bg-kiviAccent/20 text-kiviAccent'
                  : 'text-kiviMuted hover:bg-kiviElevated hover:text-kiviInk'
              }`}
            >
              <HardDriveDownload className="h-3.5 w-3.5 shrink-0" />
              <span>Read &amp; Flash ROM</span>
            </button>
            <button
              type="button"
              role="tab"
              aria-selected={panelTab === 'diagnostics'}
              onClick={() => setPanelTab('diagnostics')}
              className={`inline-flex h-7 min-w-fit flex-1 shrink-0 items-center justify-center gap-1.5 whitespace-nowrap rounded-md px-3 font-sans text-[11px] font-medium transition-colors focus-visible:ring-2 focus-visible:ring-kiviAccent ${
                panelTab === 'diagnostics'
                  ? 'bg-kiviAccent/20 text-kiviAccent'
                  : 'text-kiviMuted hover:bg-kiviElevated hover:text-kiviInk'
              }`}
            >
              <Wrench className="h-3.5 w-3.5 shrink-0" />
              <span>Diagnostics (ELM327 / OBD)</span>
            </button>
          </HorizontalScrollStrip>

          {panelTab === 'flash' ? (
            <FlashReadWriteTab
              hasRom={hasRom}
              activeRomBytes={activeRomBytes}
              selectedPresetId={selectedPresetId}
              handleSelectPreset={handleSelectPreset}
              motoProfiles={motoProfiles}
              selectedMotoProfile={selectedMotoProfile}
              parsedStart={parsedStart}
              parsedLen={parsedLen}
              parsedBlock={parsedBlock}
              computedEnd={computedEnd}
              rangeValid={rangeValid}
              advancedRangeOpen={advancedRangeOpen}
              setAdvancedRangeOpen={setAdvancedRangeOpen}
              startAddr={startAddr}
              setStartAddr={setStartAddr}
              readLen={readLen}
              setReadLen={setReadLen}
              blockSize={blockSize}
              setBlockSize={setBlockSize}
              applyManualField={applyManualField}
              protocolKind={protocolKind}
              setProtocolKind={setProtocolKind}
              klineFastBaud={klineFastBaud}
              setKlineFastBaud={setKlineFastBaud}
              sessionStatus={sessionStatus}
              handleConfigureSession={handleConfigureSession}
              isBusy={isBusy}
              isSimulatorBlocked={isSimulatorBlocked}
              isBusBlocked={isBusBlocked}
              recoveryStatus={recoveryStatus}
              onClearRecoveryJournal={handleClearRecoveryJournal}
              activeOp={activeOp}
              handleDump={handleDump}
              handleDumpUds23={handleDumpUds23}
              dumpState={dumpState}
              udsDumpState={udsDumpState}
              writeBoundaryError={writeBoundaryError}
              safetyKnownEcu={safetyKnownEcu}
              safetyStockBackup={safetyStockBackup}
              safetyChecksumEnabled={safetyChecksumEnabled}
              safetyContextError={safetyContextError}
              syncSafetyContext={syncSafetyContext}
              extendedSafety={extendedSafety}
              onUpdateExtendedSafety={setExtendedSafety}
              confirmText={confirmText}
              setConfirmText={setConfirmText}
              canFlash={canFlash}
              handleFlash={handleFlash}
              flashState={flashState}
              pushLog={pushLog}
            />
          ) : (
            <FlashDiagnosticsSection
              isBusy={isBusy}
              hasDevice={activeDevice !== null}
              transport={transport}
              ecuInfoState={ecuInfoState}
              dtcReadState={dtcReadState}
              dtcClearState={dtcClearState}
              ecuResetState={ecuResetState}
              elmCapabilities={elmCapabilities}
              onReadEcuInfo={handleReadEcuInfo}
              onReadDtcs={handleReadDtcs}
              onClearDtcs={handleClearDtcs}
              onEcuReset={handleEcuReset}
              onProbeElmCapabilities={() => void handleProbeElmCapabilities()}
              onLog={pushLog}
            />
          )}

          {/* Transfer Progress & Activity Log ----------------------------- */}
          <FlashActivityLog
            isBusy={isBusy}
            activeStage={streamProgress?.stage ?? null}
            progress={streamProgress}
            logs={logs}
            onClearLogs={() => setLogs([])}
          />
        </div>
    </FloatingWindow>
  );
};
