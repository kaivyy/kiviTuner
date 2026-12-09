import { invoke } from '@tauri-apps/api/core';
import { isDesktopApp } from './tauriRuntime.ts';
import type { ElmCapabilityReport } from './flashBridge.ts';

export interface DtcRecord {
  code: string;
  status_mask: number;
  status_label: string;
  source: string;
  description?: string | null;
}

export interface DtcDescription {
  code: string;
  system: string;
  summary: string;
  probable_causes: string[];
  severity: string;
}

export interface ObdLivePidReading {
  pid: number;
  pid_hex: string;
  name: string;
  category: string;
  value: number;
  display: string;
  unit: string;
  raw_hex: string;
}

export interface ObdLiveSnapshot {
  protocol: string;
  tx_can_id: number;
  supported_pids: number[];
  readings: ObdLivePidReading[];
  notes: string[];
}

export interface ImReadinessMonitor {
  name: string;
  supported: boolean;
  ready: boolean;
}

export interface ImReadinessSummary {
  mil_on: boolean;
  dtc_count: number;
  compression_ignition: boolean;
  monitors: ImReadinessMonitor[];
  permanent_dtcs: DtcRecord[];
  notes: string[];
}

export interface FreezeFrameSummary {
  freeze_dtc: string | null;
  freeze_dtc_description: string | null;
  readings: ObdLivePidReading[];
  notes: string[];
}

export interface Mode06TestResult {
  mid: number;
  tid: number;
  uasid: number;
  value: number;
  min: number;
  max: number;
  passed: boolean;
  label: string;
}

export interface DiscoveredEcuModule {
  tx_can_id: number;
  rx_can_id: number;
  tx_hex: string;
  rx_hex: string;
  label: string;
  is_29bit: boolean;
  vin: string | null;
  part_number: string | null;
  sw_version: string | null;
  active_session: number | null;
  dtc_count: number | null;
}

export interface UdsDidValue {
  did: number;
  did_hex: string;
  name: string;
  raw_hex: string;
  ascii: string | null;
}

export interface UdsRoutineOutcome {
  routine_id: number;
  subfunction: number;
  acknowledged: boolean;
  response_hex: string;
  notes: string[];
}

export interface UdsIoControlOutcome {
  did: number;
  control_param: number;
  acknowledged: boolean;
  response_hex: string;
  notes: string[];
}

export type MotoProtocolFamily =
  | 'honda_kline'
  | 'yamaha_kline'
  | 'yamaha_euro5_obd'
  | 'kawasaki_kds'
  | 'suzuki_sds';

export interface MotoSensorMetric {
  key: string;
  label: string;
  value: number;
  display: string;
  unit: string;
}

export interface MotoLiveSnapshot {
  family: MotoProtocolFamily;
  protocol: string;
  ecm_id: string | null;
  matched_profile: Record<string, unknown> | null;
  sensors: MotoSensorMetric[];
  raw_hex: string;
  notes: string[];
}

export interface HondaEcmIdentity {
  ecm_id_hex: string;
  matched_profile: Record<string, unknown> | null;
  raw_hex: string;
  notes: string[];
}

export interface MotoCablePinout {
  id: string;
  brand_models: string;
  connector_type: string;
  protocol: string;
  obd16_wiring: string[];
  recommended_adapter: string;
  notes: string;
}

export interface EcuIdentitySummary {
  battery_mv: number | null;
  vin: string | null;
  cal_id: string | null;
  cvn: string | null;
  protocol: string;
  notes: string[];
}

export interface DtcReadOutcome {
  dtcs: DtcRecord[];
  protocol_used: string;
  notes: string[];
}

export interface DtcClearOutcome {
  cleared: boolean;
  protocol_used: string;
  notes: string[];
}

export type EcuResetMode = 'hard' | 'key_off_on' | 'soft';

export interface EcuResetOutcome {
  acknowledged: boolean;
  mode: EcuResetMode;
  power_down_time_secs: number | null;
  notes: string[];
}

export async function bridgeDiagReadEcuInfo(
  txCanId?: number
): Promise<EcuIdentitySummary | null> {
  if (!isDesktopApp()) return null;
  const raw = await invoke<Record<string, unknown>>('diag_read_ecu_info', {
    txCanId: txCanId ?? null,
  });
  return {
    battery_mv:
      typeof raw.battery_mv === 'number' && Number.isFinite(raw.battery_mv)
        ? raw.battery_mv
        : null,
    vin: typeof raw.vin === 'string' ? raw.vin : null,
    cal_id: typeof raw.cal_id === 'string' ? raw.cal_id : null,
    cvn: typeof raw.cvn === 'string' ? raw.cvn : null,
    protocol: String(raw.protocol ?? ''),
    notes: Array.isArray(raw.notes) ? raw.notes.map(String) : [],
  };
}

export async function bridgeDiagReadDtcs(txCanId?: number): Promise<DtcReadOutcome | null> {
  if (!isDesktopApp()) return null;
  const raw = await invoke<Record<string, unknown>>('diag_read_dtcs', {
    txCanId: txCanId ?? null,
  });
  const rawDtcs = Array.isArray(raw.dtcs) ? raw.dtcs : [];
  return {
    dtcs: rawDtcs.map((item) => {
      const rec = (item ?? {}) as Record<string, unknown>;
      return {
        code: String(rec.code ?? ''),
        status_mask: Number(rec.status_mask ?? 0),
        status_label: String(rec.status_label ?? ''),
        source: String(rec.source ?? ''),
        description: typeof rec.description === 'string' ? rec.description : null,
      };
    }),
    protocol_used: String(raw.protocol_used ?? ''),
    notes: Array.isArray(raw.notes) ? raw.notes.map(String) : [],
  };
}

export async function bridgeDiagClearDtcs(txCanId?: number): Promise<DtcClearOutcome | null> {
  if (!isDesktopApp()) return null;
  const raw = await invoke<Record<string, unknown>>('diag_clear_dtcs', {
    txCanId: txCanId ?? null,
  });
  return {
    cleared: Boolean(raw.cleared ?? false),
    protocol_used: String(raw.protocol_used ?? ''),
    notes: Array.isArray(raw.notes) ? raw.notes.map(String) : [],
  };
}

export async function bridgeDiagEcuReset(
  mode: EcuResetMode,
  txCanId?: number
): Promise<EcuResetOutcome | null> {
  if (!isDesktopApp()) return null;
  const raw = await invoke<Record<string, unknown>>('diag_ecu_reset', {
    mode,
    txCanId: txCanId ?? null,
  });
  return {
    acknowledged: Boolean(raw.acknowledged ?? false),
    mode: (raw.mode as EcuResetMode) ?? mode,
    power_down_time_secs:
      typeof raw.power_down_time_secs === 'number' && Number.isFinite(raw.power_down_time_secs)
        ? raw.power_down_time_secs
        : null,
    notes: Array.isArray(raw.notes) ? raw.notes.map(String) : [],
  };
}

export async function bridgeDiagProbeElmCapabilities(): Promise<ElmCapabilityReport | null> {
  if (!isDesktopApp()) return null;
  return await invoke<ElmCapabilityReport>('diag_probe_elm_capabilities');
}

export async function bridgeDiagSendRawCommand(
  command: string,
  allowUnsafe = false
): Promise<string | null> {
  if (!isDesktopApp()) return null;
  return await invoke<string>('diag_send_raw_command', { command, allowUnsafe });
}

export async function bridgeDiagLookupDtc(code: string): Promise<DtcDescription | null> {
  if (!isDesktopApp()) return null;
  return await invoke<DtcDescription>('diag_lookup_dtc', { code });
}

export async function bridgeDiagReadLivePids(
  txCanId?: number,
  pids?: number[]
): Promise<ObdLiveSnapshot | null> {
  if (!isDesktopApp()) return null;
  return await invoke<ObdLiveSnapshot>('diag_read_live_pids', {
    txCanId: txCanId ?? null,
    pids: pids ?? null,
  });
}

export async function bridgeDiagReadImReadiness(
  txCanId?: number
): Promise<ImReadinessSummary | null> {
  if (!isDesktopApp()) return null;
  return await invoke<ImReadinessSummary>('diag_read_im_readiness', {
    txCanId: txCanId ?? null,
  });
}

export async function bridgeDiagReadFreezeFrame(
  txCanId?: number
): Promise<FreezeFrameSummary | null> {
  if (!isDesktopApp()) return null;
  return await invoke<FreezeFrameSummary>('diag_read_freeze_frame', {
    txCanId: txCanId ?? null,
  });
}

export async function bridgeDiagReadMode06Monitors(
  txCanId?: number,
  mids?: number[]
): Promise<Mode06TestResult[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<Mode06TestResult[]>('diag_read_mode06_monitors', {
    txCanId: txCanId ?? null,
    mids: mids ?? null,
  });
}

export async function bridgeDiagScanEcuModules(
  include29bit = false
): Promise<DiscoveredEcuModule[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<DiscoveredEcuModule[]>('diag_scan_ecu_modules', { include29bit });
}

export async function bridgeDiagUdsEnterSession(
  sessionSubfunction: number,
  txCanId?: number
): Promise<string | null> {
  if (!isDesktopApp()) return null;
  return await invoke<string>('diag_uds_enter_session', {
    txCanId: txCanId ?? null,
    sessionSubfunction,
  });
}

export async function bridgeDiagUdsReadDids(
  dids?: number[],
  txCanId?: number
): Promise<UdsDidValue[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<UdsDidValue[]>('diag_uds_read_dids', {
    txCanId: txCanId ?? null,
    dids: dids ?? null,
  });
}

export async function bridgeDiagUdsRoutineControl(
  subfunction: number,
  routineId: number,
  optionRecord?: number[],
  txCanId?: number
): Promise<UdsRoutineOutcome | null> {
  if (!isDesktopApp()) return null;
  return await invoke<UdsRoutineOutcome>('diag_uds_routine_control', {
    txCanId: txCanId ?? null,
    subfunction,
    routineId,
    optionRecord: optionRecord ?? null,
  });
}

export async function bridgeDiagUdsIoControl(
  did: number,
  controlParam: number,
  controlState?: number[],
  txCanId?: number
): Promise<UdsIoControlOutcome | null> {
  if (!isDesktopApp()) return null;
  return await invoke<UdsIoControlOutcome>('diag_uds_io_control', {
    txCanId: txCanId ?? null,
    did,
    controlParam,
    controlState: controlState ?? null,
  });
}

export async function bridgeDiagUdsReturnAllIoControls(): Promise<UdsIoControlOutcome[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<UdsIoControlOutcome[]>('diag_uds_return_all_io_controls');
}

export async function bridgeDiagMotoListPinouts(): Promise<MotoCablePinout[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<MotoCablePinout[]>('diag_moto_list_pinouts');
}

export async function bridgeDiagMotoReadLiveSensors(
  family: MotoProtocolFamily
): Promise<MotoLiveSnapshot | null> {
  if (!isDesktopApp()) return null;
  return await invoke<MotoLiveSnapshot>('diag_moto_read_live_sensors', { family });
}

export async function bridgeDiagMotoReadDtcs(
  family: MotoProtocolFamily
): Promise<DtcReadOutcome | null> {
  if (!isDesktopApp()) return null;
  return await invoke<DtcReadOutcome>('diag_moto_read_dtcs', { family });
}

export async function bridgeDiagMotoClearDtcs(
  family: MotoProtocolFamily
): Promise<DtcClearOutcome | null> {
  if (!isDesktopApp()) return null;
  return await invoke<DtcClearOutcome>('diag_moto_clear_dtcs', { family });
}

export async function bridgeDiagMotoHondaEcmId(): Promise<HondaEcmIdentity | null> {
  if (!isDesktopApp()) return null;
  return await invoke<HondaEcmIdentity>('diag_moto_honda_ecm_id');
}

export type HardwareVerificationTier =
  | 'BenchVerified'
  | 'ReadOnlyVerified'
  | 'ExperimentalUntested';

export interface HardwareTargetCapability {
  id: string;
  name: string;
  category: string;
  tier: HardwareVerificationTier;
  supports_read: boolean;
  supports_write: boolean;
  requires_write_unlock: boolean;
  evidence_note: string;
}

export type BusDirection = 'Tx' | 'Rx' | 'Control' | 'Error';

export interface BusFrameRecord {
  seq: number;
  timestamp_ms: number;
  protocol: string;
  baud_rate: number;
  direction: BusDirection;
  data_hex: string;
  note: string | null;
}

export async function bridgeListHardwareVerificationMatrix(): Promise<
  HardwareTargetCapability[] | null
> {
  if (!isDesktopApp()) return null;
  return await invoke<HardwareTargetCapability[]>('list_hardware_verification_matrix');
}

export async function bridgeGetExperimentalWriteUnlock(): Promise<boolean | null> {
  if (!isDesktopApp()) return null;
  return await invoke<boolean>('get_experimental_write_unlock');
}

export async function bridgeSetExperimentalWriteUnlock(
  enabled: boolean
): Promise<boolean | null> {
  if (!isDesktopApp()) return null;
  return await invoke<boolean>('set_experimental_write_unlock', { enabled });
}

export async function bridgeGetBusFlightLog(
  limit?: number
): Promise<BusFrameRecord[] | null> {
  if (!isDesktopApp()) return null;
  return await invoke<BusFrameRecord[]>('get_bus_flight_log', {
    limit: limit ?? null,
  });
}

export async function bridgeExportBusFlightLogAsc(): Promise<string | null> {
  if (!isDesktopApp()) return null;
  return await invoke<string>('export_bus_flight_log_asc');
}

export async function bridgeExportBusFlightLogJsonl(): Promise<string | null> {
  if (!isDesktopApp()) return null;
  return await invoke<string>('export_bus_flight_log_jsonl');
}

export async function bridgeClearBusFlightLog(): Promise<number | null> {
  if (!isDesktopApp()) return null;
  return await invoke<number>('clear_bus_flight_log');
}

export interface Kw1281DtcEntry {
  vag_code: number;
  status: number;
  description: string;
}

export interface Kw1281GroupReading {
  formula: number;
  raw_a: number;
  raw_b: number;
  value: number;
  unit: string;
  display: string;
}

export interface Kw1281DecodedSummary {
  counter: number;
  title: number;
  read_only: boolean;
  ascii_id: string | null;
  dtcs: Kw1281DtcEntry[];
  readings: Kw1281GroupReading[];
}

export interface SlcanFrameDto {
  extended: boolean;
  rtr: boolean;
  id: number;
  data: number[];
  timestamp_ms: number | null;
}

export async function bridgeDiagReadLivePidsBatched(
  pids: number[],
  txCanId?: number
): Promise<ObdLiveSnapshot | null> {
  if (!isDesktopApp()) return null;
  return await invoke<ObdLiveSnapshot>('diag_read_live_pids_batched', {
    txCanId: txCanId ?? null,
    pids,
  });
}

export async function bridgeDiagDecodeKw1281Hex(
  hexStr: string
): Promise<Kw1281DecodedSummary | null> {
  if (!isDesktopApp()) return null;
  return await invoke<Kw1281DecodedSummary>('diag_decode_kw1281_hex', { hexStr });
}

export async function bridgeDiagParseSlcanLine(line: string): Promise<SlcanFrameDto | null> {
  if (!isDesktopApp()) return null;
  return await invoke<SlcanFrameDto>('diag_parse_slcan_line', { line });
}
