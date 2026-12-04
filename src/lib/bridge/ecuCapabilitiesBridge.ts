import { invoke } from '@tauri-apps/api/core';
import { isDesktopApp, isMissingTauriHandlerError } from './romBridge.ts';

export type CapabilityState =
  | 'offline_ready'
  | 'simulated_only'
  | 'blocked_hardware_unavailable'
  | 'partial'
  | 'unsupported';

export interface DomainCapability {
  domain: string;
  label: string;
  state: CapabilityState;
  summary: string;
}

export interface EcuCapabilityProfile {
  manufacturer: string;
  family: string;
  platforms: string[];
  domains: DomainCapability[];
}

export interface EcuCapabilityMatrix {
  domain_keys: string[];
  profiles: EcuCapabilityProfile[];
}

export interface CapabilitySummaryCounts {
  offlineReady: number;
  partial: number;
  simulatedOnly: number;
  blocked: number;
  unsupported: number;
}

export const ECU_CAPABILITY_DOMAINS: Array<{ key: string; label: string }> = [
  { key: 'ecu_identification', label: 'ECU Fingerprint & ID' },
  { key: 'definition_parsing', label: 'Definition Parsing' },
  { key: 'firmware_containers', label: 'Firmware Containers' },
  { key: 'address_translation', label: 'Address Translation' },
  { key: 'map_discovery', label: 'Map & Axis Discovery' },
  { key: 'calibration_math', label: 'Calibration Math' },
  { key: 'checksum_verification', label: 'Checksum Verify/Repair' },
  { key: 'dtc_analysis', label: 'DTC Table Decode' },
  { key: 'telemetry_datalogging', label: 'Telemetry & ADX' },
  { key: 'diagnostic_protocols', label: 'Diagnostic Protocols' },
  { key: 'hardware_transport', label: 'Hardware Transports' },
  { key: 'flash_read_write', label: 'Live Flash Read/Write' },
];

type DomainTuple = [CapabilityState, string];

function makeProfile(
  manufacturer: string,
  family: string,
  platforms: string[],
  states: [
    DomainTuple,
    DomainTuple,
    DomainTuple,
    DomainTuple,
    DomainTuple,
    DomainTuple,
    DomainTuple,
    DomainTuple,
    DomainTuple,
    DomainTuple,
    DomainTuple,
    DomainTuple,
  ]
): EcuCapabilityProfile {
  return {
    manufacturer,
    family,
    platforms,
    domains: ECU_CAPABILITY_DOMAINS.map((meta, idx) => ({
      domain: meta.key,
      label: meta.label,
      state: states[idx][0],
      summary: states[idx][1],
    })),
  };
}

/**
 * Mirrors the native 12-domain capability compatibility matrix when running in
 * browser/offline preview mode without making fabricated hardware claims.
 */
export function buildFallbackEcuCapabilityMatrix(): EcuCapabilityMatrix {
  return {
    domain_keys: ECU_CAPABILITY_DOMAINS.map((d) => d.key),
    profiles: [
      makeProfile('Bosch', 'ME7 / MED7 (C166 / C167)', ['VAG 1.8T/2.7T', 'Porsche', 'Volvo', 'PSA'], [
        ['offline_ready', 'HW/SW signature + C166 opcode/DPP detection'],
        ['offline_ready', 'XDF XML, A2L, DAMOS, OLS, KP pack'],
        ['offline_ready', 'Raw BIN, Intel HEX, SGO, ODX'],
        ['offline_ready', 'C166 DPP0-3 & BaseOffset translation'],
        ['offline_ready', 'Heuristic, axis-anchored & C166 xref scanner'],
        ['offline_ready', 'Extended equations, 3D surface, coupled resample'],
        ['offline_ready', 'ME7.1/ME7.5 16-bit page & multipoint CRC'],
        ['offline_ready', 'VAG/OBD DTC table + switch candidate scan'],
        ['offline_ready', 'ADX XML, ME7Logger CSV, OBD PID decode'],
        ['partial', 'KWP2000 & UDS frame codecs tested offline'],
        ['blocked_hardware_unavailable', 'OpenPort2/J2534/FTDI implemented; no hardware bench'],
        ['blocked_hardware_unavailable', 'BLOCKED - HARDWARE UNAVAILABLE'],
      ]),
      makeProfile('Bosch', 'EDC15P / EDC15VM+ (C167)', ['VAG TDI PD/VP', 'BMW DDE4'], [
        ['offline_ready', '0281 / 038906 / V4.1 fingerprint + C166 ISA hint'],
        ['offline_ready', 'XDF XML, DAMOS, OLS, KP, CSV'],
        ['offline_ready', 'Raw BIN, Intel HEX, SREC'],
        ['offline_ready', 'Flat + C167 segmented addressing'],
        ['offline_ready', 'Periodic table & torque/IQ axis scanner'],
        ['offline_ready', 'Extended math, smooth, 3D mesh, diff/compare'],
        ['offline_ready', 'EDC15 29F400/29F800 checksum verify/repair'],
        ['offline_ready', 'VAG TDI DTC table + switch pair scan'],
        ['offline_ready', 'ADX XML & CSV log import'],
        ['partial', 'Read-only KW1281/KWP2000 offline frame codecs'],
        ['blocked_hardware_unavailable', 'K-Line & J2534 drivers awaiting physical interface'],
        ['blocked_hardware_unavailable', 'BLOCKED - HARDWARE UNAVAILABLE'],
      ]),
      makeProfile('Bosch', 'EDC16 / MED9 (MPC5xx)', ['VAG TDI CR/PD', 'BMW EDC16C31/35', 'MB EDC16'], [
        ['offline_ready', 'EDC16/MED9 marker + MPC5xx ROM size classification'],
        ['offline_ready', 'XDF XML, A2L, DAMOS, OLS, KP'],
        ['offline_ready', 'Raw BIN, SGO, FRF/ODX (key required)'],
        ['offline_ready', 'BaseOffset & segment-aware address mapping'],
        ['offline_ready', '16-bit big/little-endian map & axis scanner'],
        ['offline_ready', 'Full 2D/3D/formula & cross-ROM auto-port'],
        ['offline_ready', 'MPC5xx EDC16/MED9 block & RSA/CRC checks'],
        ['offline_ready', 'P-code & VAG manufacturer DTC matrix scan'],
        ['offline_ready', 'UDS/OBD Mode 01 & CSV telemetry'],
        ['partial', 'ISO-TP + UDS 0x22/0x2E/0x27 seed-key codecs'],
        ['blocked_hardware_unavailable', 'SocketCAN/J2534 offline verified; no bench tool'],
        ['blocked_hardware_unavailable', 'BLOCKED - HARDWARE UNAVAILABLE'],
      ]),
      makeProfile('Bosch', 'EDC17 / MED17 (TriCore TC17xx)', ['VAG/BMW/MB/PSA TriCore'], [
        ['offline_ready', 'TC17xx signature + flash block layout fingerprint'],
        ['offline_ready', 'A2L, DAMOS, OLS, KP, XDF XML'],
        ['offline_ready', 'BIN, SGO, FRF/ODX (decryption key required)'],
        ['offline_ready', '0x80000000/0xA0000000 TriCore physical -> BIN'],
        ['offline_ready', 'Heuristic + signature-assisted descriptor discovery'],
        ['offline_ready', 'Full calibration solver & compare'],
        ['partial', 'CRC-32C & TriCore TPROT block specs (some variants flasher-signed)'],
        ['offline_ready', '32-bit TriCore DTC path + switch tables'],
        ['offline_ready', 'UDS DIDs & CSV telemetry logging'],
        ['partial', 'ISO-TP, DoIP & UDS security codec offline'],
        ['blocked_hardware_unavailable', 'DoIP / J2534 / SocketCAN await physical ECU'],
        ['blocked_hardware_unavailable', 'BLOCKED - HARDWARE UNAVAILABLE'],
      ]),
      makeProfile('Siemens / Continental', 'MS41 / MS42 / MS43 / MS45, Simos, EMS2000, PPD1, SID80x, Simtec56', ['BMW E36/E46', 'VAG Simos/PPD', 'PSA SID80x', 'Mini EMS2000', 'Opel Simtec56'], [
        ['offline_ready', 'BMW cal ID & Simos/EMS2K/PPD/SID80x/Simtec56 fingerprint'],
        ['offline_ready', 'XDF XML, ECU XML, OLS, KP'],
        ['offline_ready', 'Raw BIN, BMW SP-Daten container, SGO/FRF'],
        ['offline_ready', 'MS4x partial vs full 512K calibration offset'],
        ['offline_ready', 'Map quality scorer & similarity clone matcher'],
        ['offline_ready', 'All matrix/curve/constant/flag operations'],
        ['offline_ready', 'MS41/MS42/MS43/MS45 & Simos checksum engines'],
        ['offline_ready', 'BMW/OBD DTC dictionary + switch table scan'],
        ['offline_ready', 'ADX DS2/KWP & CSV datalogger'],
        ['partial', 'DS2/KWP/TP2.0/UDS protocol state machines'],
        ['blocked_hardware_unavailable', 'INPA/K-Line/J2534 transport awaits hardware'],
        ['blocked_hardware_unavailable', 'BLOCKED - HARDWARE UNAVAILABLE'],
      ]),
      makeProfile('Denso', 'SH7055 / SH7058 / SH7059 / SH725xx / 68HC16Y5 / RH850', ['Subaru', 'Toyota', 'Mazda', 'Suzuki/Yamaha Moto'], [
        ['offline_ready', '5AA5A55A SuperH, 279700- HC16Y5 & 32990 RH850 fingerprint'],
        ['offline_ready', 'ECU XML, XDF XML, CSV'],
        ['offline_ready', 'Raw BIN, SREC'],
        ['offline_ready', 'Descriptor pointer & ROM base translation'],
        ['offline_ready', 'Denso SH descriptor map table auto-extractor'],
        ['offline_ready', 'Float32/U16/U8 math & coupled axis resampling'],
        ['offline_ready', 'Subaru/Denso SH705x & Suzuki SH checksums'],
        ['offline_ready', 'Subaru/Denso 4-digit P-code table scanner'],
        ['offline_ready', 'SSM/UDS PID polling & CSV log replay'],
        ['partial', 'SSM2 & Honda/Suzuki/Yamaha K-Line codecs'],
        ['blocked_hardware_unavailable', 'OpenPort2/K-Line/J2534 awaits physical ECU'],
        ['blocked_hardware_unavailable', 'BLOCKED - HARDWARE UNAVAILABLE'],
      ]),
      makeProfile('Hitachi', 'SH705x / SH72543R / SH72546 / M32R', ['Nissan / Infiniti', 'Subaru NA', 'Renault'], [
        ['offline_ready', 'Hitachi M32R / SH / SH72546 (DEA030-/23710-) identification'],
        ['offline_ready', 'XDF XML, ECU XML, A2L'],
        ['offline_ready', 'Raw BIN'],
        ['offline_ready', 'SH/M32R flat + BaseOffset translation'],
        ['offline_ready', 'Heuristic & cross-ROM map auto-porting'],
        ['offline_ready', 'Extended equations & 3D surface interpolation'],
        ['offline_ready', 'Nissan Hitachi & generic CRC/sum engines'],
        ['offline_ready', 'SAE J2012 P/U/C/B DTC scanner'],
        ['offline_ready', 'ADX & CSV log analyzer'],
        ['partial', 'Nissan K-Line / CAN UDS offline codecs'],
        ['blocked_hardware_unavailable', 'J2534/SocketCAN awaiting bench hardware'],
        ['blocked_hardware_unavailable', 'BLOCKED - HARDWARE UNAVAILABLE'],
      ]),
      makeProfile('Mitsubishi', 'MH8104 / MH8106 / MH830x', ['Mitsubishi Evo/Colt', 'Yamaha/Arctic Cat'], [
        ['offline_ready', 'MH8xxx RAM/ROM vector & size fingerprint'],
        ['offline_ready', 'ECU XML, XDF XML'],
        ['offline_ready', 'Raw BIN, SREC'],
        ['offline_ready', 'SH2A / M32R flat flash addressing'],
        ['offline_ready', 'Axis-anchored table & limiter scanner'],
        ['offline_ready', 'Matrix diff, scale & thermal math solver'],
        ['offline_ready', 'Mitsubishi MH810x/Evo additive/XOR checksums'],
        ['offline_ready', 'Standard P-code DTC table scan'],
        ['offline_ready', 'MUT-III/OBD CSV & ADX scripts'],
        ['partial', 'Bootloader & CAN UDS framing codecs'],
        ['blocked_hardware_unavailable', 'OpenPort2 CDC driver awaits physical cable'],
        ['blocked_hardware_unavailable', 'BLOCKED - HARDWARE UNAVAILABLE'],
      ]),
      makeProfile('Keihin', 'Honda PGM-FI MPC55xx / SH7058', ['Honda Moto', 'Kawasaki/KTM/Ducati'], [
        ['offline_ready', 'Honda 38770-xxx & KEIHIN string fingerprint'],
        ['offline_ready', 'XDF XML, ECU XML, CSV'],
        ['offline_ready', 'Raw BIN, HEX/SREC'],
        ['offline_ready', 'Motorola/SH calibration block offsets'],
        ['offline_ready', 'Bike moto DB write-range & table heuristics'],
        ['offline_ready', 'Fuel/Ignition/TPS interpolation & copy-cell'],
        ['partial', 'Honda Keihin 8/16/32-bit block checksums'],
        ['offline_ready', 'Honda PGM-FI blink/UDS fault dictionary'],
        ['offline_ready', 'K-Line Honda PGM-FI & CSV log playback'],
        ['partial', 'Honda K-Line frame codec tested offline'],
        ['blocked_hardware_unavailable', 'K-Line USB-UART awaits physical harness'],
        ['blocked_hardware_unavailable', 'BLOCKED - HARDWARE UNAVAILABLE'],
      ]),
      makeProfile('GM / Delco', 'P01 / P59 / E38 / E39 / E67 / E92', ['GM LS1/LS3/LT1/LT4'], [
        ['offline_ready', 'Delco size + marker + E92 RLE identification'],
        ['offline_ready', 'XDF XML, CAX/CSV, ECU XML'],
        ['offline_ready', 'Raw BIN, GM E92 RLE stream'],
        ['offline_ready', 'Calibration segment & OS base offsets'],
        ['offline_ready', 'VE/Spark table heuristic & auto-port'],
        ['offline_ready', 'Airflow, VE, Spark & injector scaling math'],
        ['offline_ready', 'Delco OS/Cal CRC16/CRC32 & VPW checksums'],
        ['offline_ready', 'GM P-code status matrix scan'],
        ['offline_ready', 'VPW/CAN Mode 22 PID & ADX telemetry'],
        ['partial', 'GM seed-key tables + UDS/GMLAN codecs'],
        ['blocked_hardware_unavailable', 'J2534/CAN transport awaits physical tool'],
        ['blocked_hardware_unavailable', 'BLOCKED - HARDWARE UNAVAILABLE'],
      ]),
      makeProfile('Ford', 'EEC-V / VBF / PHF PowerPC & MPC', ['Ford Falcon/Mustang/Focus', 'Mazda', 'JLR'], [
        ['offline_ready', 'Ford VID block & PHF/VBF header parser'],
        ['offline_ready', 'XDF XML, Strategy CSV, ECU XML'],
        ['offline_ready', 'VBF, binary PHF, BIN, HEX'],
        ['offline_ready', 'Multi-segment physical address & VID layout'],
        ['offline_ready', 'Signature + table period scanner'],
        ['offline_ready', 'Extended calibration math & VID block editor'],
        ['offline_ready', 'Ford CRC-16/32 & PHF record/ROM checksums'],
        ['offline_ready', 'OBD-II & Ford SCP/CAN DTC decoder'],
        ['offline_ready', 'UDS DID & CSV datalog import'],
        ['partial', 'ISO-TP / UDS seed-key / Feistel format01'],
        ['blocked_hardware_unavailable', 'J2534/ELM327 awaits physical vehicle interface'],
        ['blocked_hardware_unavailable', 'BLOCKED - HARDWARE UNAVAILABLE'],
      ]),
      makeProfile('Magneti Marelli', 'IAW 1AP / 1AV / 4LV (M68K) / MJD 6JF', ['VW/Seat 1.4 16V IAW4LV', 'PSA/Fiat IAW 1AP/1AV', 'Fiat/Opel 1.3 MJD6JF'], [
        ['offline_ready', 'IAW 1AP/1AV/MJD6JF + 16-bit byte-swapped M68K IAW4LV decode'],
        ['offline_ready', 'XDF XML, ECU XML, OLS, KP, CSV'],
        ['offline_ready', 'Raw BIN, Intel HEX, SREC'],
        ['offline_ready', 'M68K 68332 / MPC555 big-endian & byte-swapped addressing'],
        ['offline_ready', 'Heuristic curve/table & axis-anchored map scanner'],
        ['offline_ready', 'Extended 1D/2D/3D math, smooth & binary diff'],
        ['partial', 'XDF checksum plugins & generic CRC32/sum engines'],
        ['offline_ready', 'SAE J2012 & ISO KWP fault table scan'],
        ['offline_ready', 'OBD-II Mode 01/03/07 & CSV log import'],
        ['partial', 'KWP2000/ISO-TP frame codecs tested offline'],
        ['blocked_hardware_unavailable', 'K-Line / CAN J2534 awaits physical interface'],
        ['blocked_hardware_unavailable', 'BLOCKED - HARDWARE UNAVAILABLE'],
      ]),
      makeProfile('Delphi / Delco', 'Multec & Multec S (HSFI)', ['Opel / Vauxhall Z14XE / Z16XE', 'GM Legacy Multec'], [
        ['offline_ready', 'DELCO0100 / MULTEC / MULTEC S & part-number identification'],
        ['offline_ready', 'XDF XML, ECU XML, CSV'],
        ['offline_ready', 'Raw BIN, Intel HEX, SREC'],
        ['offline_ready', 'Motorola / HSFI flat & BaseOffset addressing'],
        ['offline_ready', 'Heuristic table & spark/VE candidate discovery'],
        ['offline_ready', 'Extended 2D/3D calibration math & cross-ROM compare'],
        ['partial', 'XDF checksum plugins & generic CRC16/sum engines'],
        ['offline_ready', 'SAE J2012 P-code dictionary & table scan'],
        ['offline_ready', 'OBD-II live PID & CSV log playback'],
        ['partial', 'KW2000/CAN UDS codecs tested offline'],
        ['blocked_hardware_unavailable', 'K-Line / J2534 awaits physical adapter'],
        ['blocked_hardware_unavailable', 'BLOCKED - HARDWARE UNAVAILABLE'],
      ]),
      makeProfile('Legacy & Embedded MCU', 'MCS-51 / MCS-96 / M68K / ARM Cortex-M & Cortex-R', ['Bosch M1.x/M2.x/LH', 'Ford EEC-IV', 'M68K', 'ARM Cortex-M/R ECUs'], [
        ['offline_ready', 'MCS-51/96, M68K, SuperH, TriCore & ARM Cortex-M/R vector detection'],
        ['offline_ready', 'XDF XML, ECU INI, ECU XML, CSV'],
        ['offline_ready', 'Raw BIN, Intel HEX, S19'],
        ['offline_ready', 'Flat 16-bit & banked EPROM addressing'],
        ['offline_ready', 'Direct DPTR/reg-imm16 code xref + curve scan'],
        ['offline_ready', 'All 1D/2D/3D/bitmask calibration math'],
        ['offline_ready', 'XDF 8/16/32-bit additive/XOR/CRC plugins'],
        ['offline_ready', 'ALDL / early OBDI blink codes in ADX'],
        ['offline_ready', 'ADX scriptable serial/ALDL stream + Ostrich'],
        ['partial', 'ALDL 160/8192 baud & serial ADX framing'],
        ['simulated_only', 'Ostrich 2.0 protocol codec implemented; socket/USB unverified offline'],
        ['unsupported', 'UV-EPROM/OTP requires external programmer or Ostrich emulator'],
      ]),
    ],
  };
}

export function summariseProfileCapabilities(profile: EcuCapabilityProfile): CapabilitySummaryCounts {
  const counts: CapabilitySummaryCounts = {
    offlineReady: 0,
    partial: 0,
    simulatedOnly: 0,
    blocked: 0,
    unsupported: 0,
  };
  for (const dom of profile.domains) {
    if (dom.state === 'offline_ready') counts.offlineReady++;
    else if (dom.state === 'partial') counts.partial++;
    else if (dom.state === 'simulated_only') counts.simulatedOnly++;
    else if (dom.state === 'blocked_hardware_unavailable') counts.blocked++;
    else counts.unsupported++;
  }
  return counts;
}

export async function bridgeGetEcuCapabilityMatrix(): Promise<EcuCapabilityMatrix> {
  if (isDesktopApp()) {
    try {
      return await invoke<EcuCapabilityMatrix>('get_ecu_capability_matrix_cmd');
    } catch (err) {
      if (!isMissingTauriHandlerError(err)) {
        throw err instanceof Error ? err : new Error(String(err));
      }
      console.warn('Tauri get_ecu_capability_matrix_cmd handler unavailable, falling back:', err);
    }
  }
  return buildFallbackEcuCapabilityMatrix();
}
