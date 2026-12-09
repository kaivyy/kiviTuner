/**
 * Bridge to the hardware ECU dump/flash Tauri commands.
 *
 * Returns `null` (or an explicit desktop-required message) in browser builds
 * instead of substituting any mock transport.
 */

import { Channel, invoke } from '@tauri-apps/api/core';
import { isMissingTauriHandlerError } from './bridge/romBridge.ts';
import { isDesktopApp } from './tauriRuntime.ts';

async function invokeDesktopOrNull<T>(
  label: string,
  fn: () => Promise<T>
): Promise<T | null> {
  if (!isDesktopApp()) return null;
  try {
    return await fn();
  } catch (err) {
    console.warn(`Tauri ${label} IPC error:`, err);
    if (!isMissingTauriHandlerError(err)) {
      throw err instanceof Error ? err : new Error(String(err));
    }
    return null;
  }
}

export interface FlashDeviceDescriptor {
  id: string;
  name: string;
  kind: string;
  transport: string;
  isMock: boolean;
}

export interface DumpResultPayload {
  baseAddress: number;
  bytes: number[];
  blocksRead: number;
  size?: number;
}

export interface FlashResultPayload {
  verified: boolean;
  bytesWritten: number;
  blocksWritten: number;
}

export interface DiscoveredDriver {
  name: string;
  path: string;
  score: number;
  loadable: boolean;
  via_bridge?: boolean;
  arch_label?: string;
  reason?: string | null;
}

export interface SerialPortRow {
  port_name: string;
  description: string;
  vid: number | null;
  pid: number | null;
  is_openport2: boolean;
  adapter_hint?: string;
}

export interface AutoConnectOutcome {
  connected: boolean;
  transport: TransportChoice | null;
  device_name: string | null;
  target: string | null;
  attempts: string[];
}

export type TransportChoice =
  | 'j2534'
  | 'openport2'
  | 'serial'
  | 'elm_wifi'
  | 'kline_serial'
  | 'doip'
  | 'socketcan';

export type ElmBusProfile =
  | 'auto'
  | 'can_11bit_500k'
  | 'can_29bit_500k'
  | 'can_11bit_250k'
  | 'can_29bit_250k'
  | 'kwp_fast_init'
  | 'kwp_5baud_init'
  | 'iso9141'
  | 'j1850_pwm'
  | 'j1850_vpw'
  | 'kawasaki_kds'
  | 'suzuki_sds'
  | 'honda_kline_experimental';

export interface ElmCapabilityReport {
  adapter_banner: string;
  chip_tier: string;
  active_protocol: string;
  supports_atsh: boolean;
  supports_atcaf0: boolean;
  supports_kline_atsp5: boolean;
  supports_atbi: boolean;
  supports_st_commands: boolean;
  warnings: string[];
}

export function normalizeTransportChoice(raw: string | null): TransportChoice | null {
  if (!raw) return null;
  const lowered = raw.trim().toLowerCase();
  const compact = lowered.replace(/_/g, '');
  switch (compact) {
    case 'j2534':
      return 'j2534';
    case 'openport2':
      return 'openport2';
    case 'serial':
      return 'serial';
    case 'elmwifi':
      return 'elm_wifi';
    case 'klineserial':
      return 'kline_serial';
    case 'doip':
      return 'doip';
    case 'socketcan':
      return 'socketcan';
    default:
      return null;
  }
}

export async function bridgeListFlashDevices(): Promise<FlashDeviceDescriptor[] | null> {
  return invokeDesktopOrNull('list_flash_devices', async () => {
    const raw = await invoke<Array<Record<string, unknown>>>('list_flash_devices');
    return raw.map((d) => ({
      id: String(d.id ?? ''),
      name: String(d.name ?? ''),
      kind: String(d.kind ?? ''),
      transport: String(d.transport ?? ''),
      isMock: Boolean(d.is_mock ?? d.isMock ?? false),
    }));
  });
}

export async function bridgeListSerialPorts(): Promise<SerialPortRow[] | null> {
  return invokeDesktopOrNull('list_serial_ports', () =>
    invoke<SerialPortRow[]>('list_serial_ports')
  );
}

export async function bridgeDumpEcu(
  address: number,
  length: number,
  blockSize: number
): Promise<DumpResultPayload | null> {
  return invokeDesktopOrNull('dump_ecu', async () => {
    const raw = await invoke<Record<string, unknown>>('dump_ecu', {
      address,
      length,
      blockSize,
    });
    return {
      baseAddress: Number(raw.base_address ?? raw.baseAddress ?? 0),
      bytes: (raw.bytes as number[]) ?? [],
      blocksRead: Number(raw.blocks_read ?? raw.blocksRead ?? 0),
    };
  });
}

export async function bridgeFlashEcu(
  address: number,
  image: Uint8Array,
  blockSize: number
): Promise<FlashResultPayload | null> {
  return invokeDesktopOrNull('flash_ecu', async () => {
    const raw = await invoke<Record<string, unknown>>('flash_ecu', {
      address,
      image: Array.from(image),
      blockSize,
    });
    return {
      verified: Boolean(raw.verified),
      bytesWritten: Number(raw.bytes_written ?? raw.bytesWritten ?? 0),
      blocksWritten: Number(raw.blocks_written ?? raw.blocksWritten ?? 0),
    };
  });
}

export async function bridgeListJ2534Drivers(): Promise<DiscoveredDriver[] | null> {
  return invokeDesktopOrNull('list_j2534_drivers', () =>
    invoke<DiscoveredDriver[]>('list_j2534_drivers')
  );
}

export async function bridgeAttachJ2534Transport(path: string): Promise<string | null> {
  if (isDesktopApp()) {
    try {
      await invoke<void>('attach_j2534_transport', { path });
      return null;
    } catch (err) {
      return String(err);
    }
  }
  return 'No desktop backend available.';
}

export async function bridgeAttachOpenPort2Transport(port: string): Promise<string | null> {
  if (isDesktopApp()) {
    try {
      await invoke<void>('attach_openport2_transport', { port });
      return null;
    } catch (err) {
      return String(err);
    }
  }
  return 'No desktop backend available.';
}

export async function bridgeAttachSerialTransport(
  port: string,
  baudRate?: number,
  busProfile?: ElmBusProfile
): Promise<string | null> {
  if (isDesktopApp()) {
    try {
      await invoke<number>('attach_serial_transport', {
        port,
        baudRate: baudRate ?? null,
        busProfile: busProfile ?? null,
      });
      return null;
    } catch (err) {
      return String(err);
    }
  }
  return 'No desktop backend available.';
}

export async function bridgeAttachElmWifiTransport(
  hostPort: string,
  busProfile?: ElmBusProfile
): Promise<string | null> {
  if (isDesktopApp()) {
    try {
      await invoke<void>('attach_elm_wifi_transport', {
        hostPort,
        busProfile: busProfile ?? null,
      });
      return null;
    } catch (err) {
      return String(err);
    }
  }
  return 'No desktop backend available.';
}

export async function bridgeAttachKLineSerialTransport(
  port: string,
  baudRate?: number
): Promise<string | null> {
  if (isDesktopApp()) {
    try {
      await invoke<void>('attach_kline_serial_transport', {
        port,
        baudRate: baudRate ?? null,
      });
      return null;
    } catch (err) {
      return String(err);
    }
  }
  return 'No desktop backend available.';
}

export async function bridgeReconfigureTransportProtocol(
  protocol: string,
  baudRate: number,
  txCanId?: number,
  rxCanId?: number,
  klineNoChecksum?: boolean
): Promise<string | null> {
  if (isDesktopApp()) {
    try {
      await invoke<void>('reconfigure_transport_protocol', {
        protocol,
        baudRate,
        txCanId: txCanId ?? null,
        rxCanId: rxCanId ?? null,
        klineNoChecksum: klineNoChecksum ?? null,
      });
      return null;
    } catch (err) {
      return String(err);
    }
  }
  return 'No desktop backend available.';
}

export async function bridgeAttachDoIpTransport(
  hostPort: string,
  sourceAddr?: number,
  targetAddr?: number
): Promise<string | null> {
  if (isDesktopApp()) {
    try {
      await invoke<void>('attach_doip_transport', {
        hostPort,
        sourceAddr: sourceAddr ?? null,
        targetAddr: targetAddr ?? null,
      });
      return null;
    } catch (err) {
      return String(err);
    }
  }
  return 'No desktop backend available.';
}

export async function bridgeAttachSocketCanTransport(iface: string): Promise<string | null> {
  if (isDesktopApp()) {
    try {
      await invoke<void>('attach_socketcan_transport', { interface: iface });
      return null;
    } catch (err) {
      return String(err);
    }
  }
  return 'No desktop backend available.';
}

export async function bridgeDetachTransport(): Promise<string | null> {
  if (isDesktopApp()) {
    try {
      await invoke<void>('detach_transport');
      return null;
    } catch (err) {
      return String(err);
    }
  }
  return 'No desktop backend available.';
}

export async function bridgeSelectedTransport(): Promise<TransportChoice | null> {
  return invokeDesktopOrNull('selected_transport', async () => {
    const raw = await invoke<string | null>('selected_transport');
    return normalizeTransportChoice(raw);
  });
}

export async function bridgeAutoConnectFlashTransport(): Promise<AutoConnectOutcome | null> {
  return invokeDesktopOrNull('auto_connect_flash_transport', async () => {
    const raw = await invoke<Record<string, unknown>>('auto_connect_flash_transport');
    return {
      connected: Boolean(raw.connected),
      transport: normalizeTransportChoice(
        typeof raw.transport === 'string' ? raw.transport : null
      ),
      device_name: typeof raw.device_name === 'string' ? raw.device_name : null,
      target: typeof raw.target === 'string' ? raw.target : null,
      attempts: Array.isArray(raw.attempts) ? raw.attempts.map(String) : [],
    };
  });
}

export interface UdsDumpPayload {
  baseAddress: number;
  bytes: number[];
  blocksRead: number;
  pendingRetries: number;
  size?: number;
}

export async function bridgeDumpEcuUds23(
  address: number,
  length: number,
  blockSize: number
): Promise<UdsDumpPayload | null> {
  return invokeDesktopOrNull('dump_ecu_uds23', async () => {
    const raw = await invoke<Record<string, unknown>>('dump_ecu_uds23', {
      address,
      length,
      blockSize,
    });
    return {
      baseAddress: Number(raw.base_address ?? raw.baseAddress ?? 0),
      bytes: (raw.bytes as number[]) ?? [],
      blocksRead: Number(raw.blocks_read ?? raw.blocksRead ?? 0),
      pendingRetries: Number(raw.pending_retries ?? raw.pendingRetries ?? 0),
    };
  });
}

export type SessionProtocolChoice =
  | {
      kind: 'uds_standard';
      tx_can_id?: number | null;
      seed_key_algo_id?: string | null;
      seed_key_param?: number | null;
      security_level?: number | null;
    }
  | { kind: 'honda_keihin_k_line'; fast_baud?: boolean | null }
  | { kind: 'honda_shindengen_k_line'; fast_baud?: boolean | null }
  | {
      kind: 'ram_kernel';
      arch: string;
      ram_load_address: number;
      kernel_payload: number[];
      tx_can_id?: number | null;
    };

export interface FlashProgressEvent {
  stage: string;
  percent: number;
  bytes_done: number;
  bytes_total: number;
  message: string;
}

export interface DumpStreamPayload {
  base_address: number;
  size: number;
  blocks_read: number;
  hashes: { md5: string; sha1: string; sha256: string } | null;
  loaded_into_workspace: boolean;
  bytes: number[] | null;
}

export interface UdsDumpStreamPayload {
  base_address: number;
  size: number;
  blocks_read: number;
  pending_retries: number;
  hashes: { md5: string; sha1: string; sha256: string } | null;
  loaded_into_workspace: boolean;
  bytes: number[] | null;
}

export interface FlashSafetyContextInput {
  isKnownEcu: boolean;
  stockWrittenFirst: boolean;
  expectedRomSize?: number | null;
  checksumCorrectionEnabled?: boolean | null;
  allowUnreadableVoltage?: boolean;
  allowUnrecognizedChecksum?: boolean;
  allowPartialChecksum?: boolean;
  expectedVin?: string | null;
  preferDifferential?: boolean;
  skipBlankErase?: boolean;
  ecmProfileId?: string | null;
}

export interface FlashRecoveryJournalDto {
  target_ecm_id: string;
  target_rom_crc32: number;
  total_rom_size: number;
  active_sector_index: number;
  bytes_written: number;
  stage: string;
}

export interface FlashRecoveryStatusPayload {
  has_active_recovery: boolean;
  corrupt_journal_error: string | null;
  journal: FlashRecoveryJournalDto | null;
  backup_vault_path: string | null;
  backup_vault_count: number;
  telemetry_bus_active: boolean;
  flash_in_progress: boolean;
}

export async function bridgeConfirmFlashSafetyContext(
  input: FlashSafetyContextInput
): Promise<string | null> {
  if (!isDesktopApp()) return 'No desktop backend available.';
  try {
    await invoke<void>('confirm_flash_safety_context', {
      isKnownEcu: input.isKnownEcu,
      stockWrittenFirst: input.stockWrittenFirst,
      expectedRomSize: input.expectedRomSize ?? null,
      checksumCorrectionEnabled: input.checksumCorrectionEnabled ?? null,
      allowUnreadableVoltage: input.allowUnreadableVoltage ?? false,
      allowUnrecognizedChecksum: input.allowUnrecognizedChecksum ?? false,
      allowPartialChecksum: input.allowPartialChecksum ?? false,
      expectedVin: input.expectedVin ?? null,
      preferDifferential: input.preferDifferential ?? false,
      skipBlankErase: input.skipBlankErase ?? false,
      ecmProfileId: input.ecmProfileId ?? null,
    });
    return null;
  } catch (err) {
    return String(err);
  }
}

export async function bridgeGetFlashRecoveryStatus(): Promise<FlashRecoveryStatusPayload | null> {
  if (!isDesktopApp()) return null;
  return await invoke<FlashRecoveryStatusPayload>('get_flash_recovery_status');
}

export async function bridgeClearFlashRecoveryJournal(): Promise<boolean> {
  if (!isDesktopApp()) return false;
  await invoke<void>('clear_flash_recovery_journal');
  return true;
}

export async function bridgeConfigureFlashSession(
  protocol: SessionProtocolChoice,
  imageSize?: number | null
): Promise<string | null> {
  if (!isDesktopApp()) return 'No desktop backend available.';
  try {
    await invoke<void>('configure_flash_session', {
      protocol,
      imageSize: imageSize ?? null,
    });
    return null;
  } catch (err) {
    return String(err);
  }
}

export async function bridgeDumpEcuStream(
  address: number,
  length: number,
  blockSize: number,
  onProgress: (event: FlashProgressEvent) => void,
  loadIntoWorkspace = true
): Promise<DumpStreamPayload | null> {
  if (!isDesktopApp()) return null;
  const channel = new Channel<FlashProgressEvent>(onProgress);
  return await invoke<DumpStreamPayload>('dump_ecu_stream', {
    address,
    length,
    blockSize,
    loadIntoWorkspace,
    onProgress: channel,
  });
}

export async function bridgeDumpEcuUds23Stream(
  address: number,
  length: number,
  blockSize: number,
  onProgress: (event: FlashProgressEvent) => void,
  loadIntoWorkspace = true
): Promise<UdsDumpStreamPayload | null> {
  if (!isDesktopApp()) return null;
  const channel = new Channel<FlashProgressEvent>(onProgress);
  return await invoke<UdsDumpStreamPayload>('dump_ecu_uds23_stream', {
    address,
    length,
    blockSize,
    loadIntoWorkspace,
    onProgress: channel,
  });
}

export async function bridgeFlashEcuWorkspaceStream(
  address: number,
  blockSize: number,
  onProgress: (event: FlashProgressEvent) => void,
  expectedDocId?: string | null,
  expectedSha256?: string | null
): Promise<FlashResultPayload | null> {
  if (!isDesktopApp()) return null;
  const channel = new Channel<FlashProgressEvent>(onProgress);
  const raw = await invoke<Record<string, unknown>>('flash_ecu_workspace_stream', {
    address,
    blockSize,
    expectedDocId: expectedDocId ?? null,
    expectedSha256: expectedSha256 ?? null,
    onProgress: channel,
  });
  return {
    verified: Boolean(raw.verified ?? false),
    bytesWritten: Number(raw.bytes_written ?? raw.bytesWritten ?? 0),
    blocksWritten: Number(raw.blocks_written ?? raw.blocksWritten ?? 0),
  };
}


export * from './flashDiagBridge.ts';
