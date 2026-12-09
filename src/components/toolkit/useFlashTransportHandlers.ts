import React, { useCallback } from 'react';
import {
  runAttachDoIp,
  runAttachElmWifi,
  runAttachJ2534,
  runAttachKLineSerial,
  runAttachOpenPort2,
  runAttachSerialConfigured,
  runAttachSocketCan,
  runAutoConnectTransport,
  runClearDtcs,
  runDetachTransport,
  runEcuReset,
  parseOptionalCanId,
  runProbeElmCapabilities,
  runReadDtcs,
  runReadEcuInfo,
  runReconfigureTransport,
  summariseDtcRead,
  summariseEcuInfo,
  type DtcClearOutcome,
  type DtcReadOutcome,
  type EcuIdentitySummary,
  type EcuResetMode,
  type EcuResetOutcome,
  type ElmBusProfile,
  type ElmCapabilityReport,
  type FlashState,
  type TransportChoice,
} from './flashController';
import { type FlashLogLevel } from './flashPresets';

export interface UseFlashTransportHandlersParams {
  serialPort: string;
  setSerialPort: React.Dispatch<React.SetStateAction<string>>;
  elmBaudRate: number | undefined;
  elmBusProfile: ElmBusProfile;
  elmWifiEndpoint: string;
  klineBaudRate: number;
  doipHost: string;
  canIface: string;
  autoConnecting: boolean;
  setAutoConnecting: React.Dispatch<React.SetStateAction<boolean>>;
  busyRef: React.MutableRefObject<boolean>;
  setTransport: React.Dispatch<React.SetStateAction<TransportChoice | null>>;
  setTransportError: React.Dispatch<React.SetStateAction<string | null>>;
  setElmCapabilities: React.Dispatch<React.SetStateAction<FlashState<ElmCapabilityReport> | null>>;
  setPanelTab: React.Dispatch<React.SetStateAction<'flash' | 'diagnostics'>>;
  setActiveOp: React.Dispatch<React.SetStateAction<'idle' | 'dump' | 'uds23' | 'flash' | 'diag'>>;
  setEcuInfoState: React.Dispatch<React.SetStateAction<FlashState<EcuIdentitySummary> | null>>;
  setDtcReadState: React.Dispatch<React.SetStateAction<FlashState<DtcReadOutcome> | null>>;
  setDtcClearState: React.Dispatch<React.SetStateAction<FlashState<DtcClearOutcome> | null>>;
  setEcuResetState: React.Dispatch<React.SetStateAction<FlashState<EcuResetOutcome> | null>>;
  pushLog: (level: FlashLogLevel, message: string) => void;
  refreshDevices: () => Promise<void>;
}

export function useFlashTransportHandlers({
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
}: UseFlashTransportHandlersParams) {
  const attachOpenPort2 = useCallback(
    async (overridePort?: string) => {
      if (busyRef.current) {
        pushLog('warn', 'Cannot attach transport while an ECU operation is in progress.');
        return;
      }
      const targetPort = overridePort ?? serialPort;
      if (overridePort) setSerialPort(overridePort);
      const s = await runAttachOpenPort2(targetPort);
      setTransport(s.choice);
      setTransportError(s.error);
      pushLog(
        s.error ? 'error' : 'ok',
        s.error ? `OpenPort 2.0 attach failed: ${s.error}` : `Attached OpenPort 2.0 on ${targetPort}.`
      );
      await refreshDevices();
    },
    [busyRef, serialPort, setSerialPort, setTransport, setTransportError, refreshDevices, pushLog]
  );

  const attachJ2534 = useCallback(
    async (path: string) => {
      if (busyRef.current) {
        pushLog('warn', 'Cannot attach transport while an ECU operation is in progress.');
        return;
      }
      const s = await runAttachJ2534(path);
      setTransport(s.choice);
      setTransportError(s.error);
      pushLog(
        s.error ? 'error' : 'ok',
        s.error ? `J2534 attach failed: ${s.error}` : `Attached J2534 driver: ${path}.`
      );
      await refreshDevices();
    },
    [busyRef, setTransport, setTransportError, refreshDevices, pushLog]
  );

  const attachSerial = useCallback(
    async (overridePort?: string) => {
      if (busyRef.current) {
        pushLog('warn', 'Cannot attach transport while an ECU operation is in progress.');
        return;
      }
      const targetPort = overridePort ?? serialPort;
      if (overridePort) setSerialPort(overridePort);
      setElmCapabilities(null);
      const s = await runAttachSerialConfigured(targetPort, elmBaudRate, elmBusProfile);
      setTransport(s.choice);
      setTransportError(s.error);
      pushLog(
        s.error ? 'error' : 'ok',
        s.error
          ? `Serial attach failed: ${s.error}`
          : `Attached ELM327 serial adapter on ${targetPort} (profile: ${elmBusProfile}, baud: ${elmBaudRate ?? 'auto'}).`
      );
      if (!s.error && s.choice === 'serial') {
        setPanelTab('diagnostics');
        pushLog('info', 'Switched to Diagnostics (ELM327 / OBD) tab for read-only ELM327 mode.');
      }
      await refreshDevices();
    },
    [busyRef, serialPort, setSerialPort, setElmCapabilities, elmBaudRate, elmBusProfile, setTransport, setTransportError, setPanelTab, refreshDevices, pushLog]
  );

  const attachElmWifi = useCallback(async () => {
    if (busyRef.current) {
      pushLog('warn', 'Cannot attach transport while an ECU operation is in progress.');
      return;
    }
    setElmCapabilities(null);
    const s = await runAttachElmWifi(elmWifiEndpoint, elmBusProfile);
    setTransport(s.choice);
    setTransportError(s.error);
    pushLog(
      s.error ? 'error' : 'ok',
      s.error
        ? `ELM327 Wi-Fi attach failed: ${s.error}`
        : `Attached ELM327 Wi-Fi adapter at ${elmWifiEndpoint} (profile: ${elmBusProfile}).`
    );
    if (!s.error && s.choice === 'elm_wifi') {
      setPanelTab('diagnostics');
    }
    await refreshDevices();
  }, [busyRef, setElmCapabilities, elmWifiEndpoint, elmBusProfile, setTransport, setTransportError, setPanelTab, refreshDevices, pushLog]);

  const attachKLineSerial = useCallback(
    async (overridePort?: string) => {
      if (busyRef.current) {
        pushLog('warn', 'Cannot attach transport while an ECU operation is in progress.');
        return;
      }
      const targetPort = overridePort ?? serialPort;
      if (overridePort) setSerialPort(overridePort);
      setElmCapabilities(null);
      const s = await runAttachKLineSerial(targetPort, klineBaudRate);
      setTransport(s.choice);
      setTransportError(s.error);
      pushLog(
        s.error ? 'error' : 'ok',
        s.error
          ? `Raw K-Line attach failed: ${s.error}`
          : `Attached Raw K-Line USB cable on ${targetPort} @ ${klineBaudRate} bps.`
      );
      await refreshDevices();
    },
    [busyRef, serialPort, setSerialPort, setElmCapabilities, klineBaudRate, setTransport, setTransportError, refreshDevices, pushLog]
  );

  const handleProbeElmCapabilities = useCallback(async () => {
    if (busyRef.current) {
      pushLog('warn', 'Cannot probe adapter while an ECU operation is in progress.');
      return;
    }
    const res = await runProbeElmCapabilities();
    setElmCapabilities(res);
    if (res.kind === 'ok') {
      pushLog(
        'info',
        `ELM probe: ${res.data.adapter_banner} [${res.data.chip_tier}] (ATSH:${res.data.supports_atsh}, CAF0:${res.data.supports_atcaf0}, KWP5:${res.data.supports_kline_atsp5}).`
      );
    } else {
      pushLog('warn', `ELM probe: ${res.message}`);
    }
  }, [busyRef, setElmCapabilities, pushLog]);

  const handleReconfigureTransport = useCallback(
    async (
      protocol: string,
      baudRate: number,
      txCanIdHex: string,
      rxCanIdHex: string,
      klineNoChecksum: boolean
    ) => {
      if (busyRef.current) {
        pushLog('warn', 'Cannot reconfigure transport while an ECU operation is in progress.');
        return;
      }
      const tx = parseOptionalCanId(txCanIdHex, 'TX');
      if (tx.error) {
        setTransportError(tx.error);
        pushLog('error', tx.error);
        return;
      }
      const rx = parseOptionalCanId(rxCanIdHex, 'RX');
      if (rx.error) {
        setTransportError(rx.error);
        pushLog('error', rx.error);
        return;
      }
      const err = await runReconfigureTransport(
        protocol,
        baudRate,
        tx.id,
        rx.id,
        klineNoChecksum
      );
      setTransportError(err);
      pushLog(
        err ? 'error' : 'ok',
        err
          ? `Protocol override failed: ${err}`
          : `Reconfigured channel to ${protocol} @ ${baudRate} bps.`
      );
      await refreshDevices();
    },
    [busyRef, setTransportError, pushLog, refreshDevices]
  );

  const handleAutoConnect = useCallback(async () => {
    if (busyRef.current || autoConnecting) return;
    setAutoConnecting(true);
    pushLog(
      'info',
      'Starting auto-detection of OpenPort 2.0, J2534 (.dll/.so/.dylib), SocketCAN & ELM327 cables...'
    );
    try {
      const res = await runAutoConnectTransport();
      if (res.kind === 'no-backend') {
        setTransportError(res.message);
        pushLog('warn', res.message);
        return;
      }
      if (res.kind === 'error') {
        setTransportError(res.message);
        pushLog('error', `Auto-detect failed: ${res.message}`);
        return;
      }
      for (const note of res.data.attempts) {
        pushLog(res.data.connected ? 'info' : 'warn', note);
      }
      setTransport(res.data.transport);
      if (res.data.connected) {
        setTransportError(null);
        if (res.data.target && (res.data.transport === 'openport2' || res.data.transport === 'serial')) {
          setSerialPort(res.data.target);
        }
        pushLog(
          'ok',
          `Auto-connected: ${res.data.device_name ?? res.data.transport ?? 'hardware device'}.`
        );
        if (res.data.transport === 'serial') {
          setPanelTab('diagnostics');
          pushLog('info', 'Detected ELM327 serial adapter; opened Diagnostics (ELM327 / OBD) tab.');
        }
      } else {
        setTransportError(
          res.data.attempts[0] ?? 'No compatible hardware cable or J2534 library found.'
        );
      }
      await refreshDevices();
    } finally {
      setAutoConnecting(false);
    }
  }, [busyRef, autoConnecting, setAutoConnecting, setTransportError, setTransport, setSerialPort, setPanelTab, pushLog, refreshDevices]);

  const attachDoIp = useCallback(async () => {
    if (busyRef.current) {
      pushLog('warn', 'Cannot attach transport while an ECU operation is in progress.');
      return;
    }
    const s = await runAttachDoIp(doipHost);
    setTransport(s.choice);
    setTransportError(s.error);
    pushLog(
      s.error ? 'error' : 'ok',
      s.error ? `DoIP attach failed: ${s.error}` : `Attached DoIP gateway ${doipHost}.`
    );
    await refreshDevices();
  }, [busyRef, doipHost, setTransport, setTransportError, refreshDevices, pushLog]);

  const attachSocketCan = useCallback(async () => {
    if (busyRef.current) {
      pushLog('warn', 'Cannot attach transport while an ECU operation is in progress.');
      return;
    }
    const s = await runAttachSocketCan(canIface);
    setTransport(s.choice);
    setTransportError(s.error);
    pushLog(
      s.error ? 'error' : 'ok',
      s.error ? `SocketCAN attach failed: ${s.error}` : `Attached SocketCAN interface ${canIface}.`
    );
    await refreshDevices();
  }, [busyRef, canIface, setTransport, setTransportError, refreshDevices, pushLog]);

  const detachTransport = useCallback(async () => {
    if (busyRef.current) {
      pushLog('warn', 'Cannot detach transport while an ECU operation is in progress.');
      return;
    }
    const s = await runDetachTransport();
    setTransport(s.choice);
    setTransportError(s.error);
    setEcuInfoState(null);
    setDtcReadState(null);
    setDtcClearState(null);
    setEcuResetState(null);
    pushLog(s.error ? 'warn' : 'info', s.error ? `Detach error: ${s.error}` : 'Transport detached.');
    await refreshDevices();
  }, [busyRef, setTransport, setTransportError, setEcuInfoState, setDtcReadState, setDtcClearState, setEcuResetState, refreshDevices, pushLog]);

  const runDiagnosticAction = useCallback(
    async <T,>(
      startMsg: string,
      action: () => Promise<FlashState<T>>,
      setResult: React.Dispatch<React.SetStateAction<FlashState<T> | null>>,
      summariseOk: (data: T) => string
    ) => {
      if (busyRef.current) return;
      busyRef.current = true;
      setActiveOp('diag');
      pushLog('info', startMsg);
      try {
        const res = await action();
        setResult(res);
        if (res.kind === 'ok') {
          pushLog('ok', summariseOk(res.data));
        } else {
          pushLog(res.kind === 'no-backend' ? 'warn' : 'error', res.message);
        }
      } catch (err) {
        const msg = String(err);
        setResult({ kind: 'error', message: msg });
        pushLog('error', msg);
      } finally {
        busyRef.current = false;
        setActiveOp('idle');
      }
    },
    [busyRef, setActiveOp, pushLog]
  );

  const handleReadEcuInfo = useCallback(
    (txCanId?: number) => {
      void runDiagnosticAction(
        'Scanning battery voltage & ECU identity...',
        () => runReadEcuInfo(undefined, txCanId),
        setEcuInfoState,
        summariseEcuInfo
      );
    },
    [runDiagnosticAction, setEcuInfoState]
  );

  const handleReadDtcs = useCallback(
    (txCanId?: number) => {
      void runDiagnosticAction(
        'Reading fault codes (DTCs) via UDS 0x19 / OBD Mode 03...',
        () => runReadDtcs(undefined, txCanId),
        setDtcReadState,
        summariseDtcRead
      );
    },
    [runDiagnosticAction, setDtcReadState]
  );

  const handleClearDtcs = useCallback(
    (txCanId?: number) => {
      void runDiagnosticAction(
        'Clearing stored/pending DTCs (UDS 0x14 / OBD Mode 04)...',
        () => runClearDtcs(undefined, txCanId),
        setDtcClearState,
        (res) => `DTCs cleared via ${res.protocol_used}.`
      );
    },
    [runDiagnosticAction, setDtcClearState]
  );

  const handleEcuReset = useCallback(
    (mode: EcuResetMode, txCanId?: number) => {
      void runDiagnosticAction(
        `Sending UDS 0x11 ECU Reset (${mode})...`,
        () => runEcuReset(mode, undefined, txCanId),
        setEcuResetState,
        (res) => `ECU reset (${res.mode}) acknowledged.`
      );
    },
    [runDiagnosticAction, setEcuResetState]
  );

  return {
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
  };
}
