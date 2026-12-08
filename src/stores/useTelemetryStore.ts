import { create } from 'zustand';
import type {
  ConnectionState,
  EcuIdentity,
  TelemetryFrame,
  DriverDescriptor,
  SessionMetadata,
  DatalogRecorderStatus,
  PlaybackStatus,
  TelemetrySourceType,
} from '../types/telemetry.ts';
import {
  bridgeListDrivers,
  bridgeConnectEcu,
  bridgeDisconnectEcu,
  bridgeSubscribeTelemetry,
  bridgeSubscribeEcuStatus,
  bridgeStartDatalogRecording,
  bridgeStopDatalogRecording,
  bridgeGetDatalogStatus,
  bridgeExportDatalogCsv,
  bridgeExportDatalogXdl,
  bridgeLoadDatalogPlayback,
  bridgeStartDatalogPlayback,
  bridgePauseDatalogPlayback,
  bridgeSeekDatalogPlayback,
  bridgeSetPlaybackSpeed,
  bridgeSetPlaybackLoop,
  bridgeStopDatalogPlayback,
  bridgeUnloadDatalogPlayback,
  bridgeGetPlaybackStatus,
  bridgeSubscribeDatalogStatus,
  bridgeSubscribePlaybackStatus,
} from '../lib/tauriBridge.ts';

export class TelemetryRingBuffer {
  private readonly capacity: number;
  private readonly buf: Array<TelemetryFrame | undefined>;
  private head = 0;
  private count = 0;

  constructor(capacity: number = 100) {
    this.capacity = Math.max(1, capacity);
    this.buf = new Array<TelemetryFrame | undefined>(this.capacity);
  }

  push(frame: TelemetryFrame): void {
    if (this.count < this.capacity) {
      const tail = (this.head + this.count) % this.capacity;
      this.buf[tail] = frame;
      this.count += 1;
    } else {
      this.buf[this.head] = frame;
      this.head = (this.head + 1) % this.capacity;
    }
  }

  clear(): void {
    this.buf.fill(undefined);
    this.head = 0;
    this.count = 0;
  }

  get length(): number {
    return this.count;
  }

  latest(): TelemetryFrame | null {
    if (this.count === 0) return null;
    const idx = (this.head + this.count - 1) % this.capacity;
    return this.buf[idx] ?? null;
  }

  toArray(): TelemetryFrame[] {
    if (this.count === 0) return [];
    const out = new Array<TelemetryFrame>(this.count);
    for (let i = 0; i < this.count; i++) {
      out[i] = this.buf[(this.head + i) % this.capacity]!;
    }
    return out;
  }
}

export interface TelemetryState {
  connectionState: ConnectionState;
  identity: EcuIdentity | null;
  latestFrame: TelemetryFrame | null;
  selectedDriverId: string;
  isPanelOpen: boolean;
  history: TelemetryFrame[];
  historyVersion: number;
  getHistorySnapshot: () => TelemetryFrame[];
  availableDrivers: DriverDescriptor[];

  // Datalogger recording & playback state slices
  telemetrySource: TelemetrySourceType;
  sourceEpoch: number;
  recordingStatus: DatalogRecorderStatus;
  playbackStatus: PlaybackStatus | null;
  playbackSession: SessionMetadata | null;
  isRecording: boolean;
  isPlaybackActive: boolean;

  // Actions
  fetchDrivers: () => Promise<DriverDescriptor[]>;
  selectDriver: (driverId: string) => void;
  connect: (driverId?: string) => Promise<void>;
  disconnect: () => Promise<void>;
  togglePanel: (open?: boolean) => void;
  clearHistory: () => void;
  reset: () => void;

  startRecording: (notes?: string) => Promise<void>;
  stopRecording: () => Promise<SessionMetadata | null>;
  exportDatalogCsv: () => Promise<string>;
  exportDatalogXdl: () => Promise<string>;
  importDatalogCsv: (csvContent: string) => Promise<SessionMetadata>;
  startPlayback: () => Promise<void>;
  pausePlayback: () => Promise<void>;
  seekPlayback: (targetMs: number) => Promise<void>;
  setPlaybackSpeed: (speed: number) => Promise<void>;
  setPlaybackLoop: (loopEnabled: boolean) => Promise<void>;
  stopPlayback: () => Promise<void>;
  unloadPlayback: () => Promise<void>;
  setTelemetrySource: (source: TelemetrySourceType) => void;
}

/**
 * Returns `true` only when the app window is hidden and no live telemetry,
 * recording, or datalog playback stream is active.
 */
export function shouldTrimFrontendCachesOnIdle(
  hidden: boolean,
  telemetry: Pick<TelemetryState, 'connectionState' | 'isRecording' | 'isPlaybackActive'>
): boolean {
  if (!hidden) return false;
  if (telemetry.connectionState.state !== 'Disconnected') return false;
  if (telemetry.isRecording || telemetry.isPlaybackActive) return false;
  return true;
}

let unlistenTelemetry: (() => void) | null = null;
let unlistenStatus: (() => void) | null = null;
let unlistenDatalogStatus: (() => void) | null = null;
let unlistenPlaybackStatus: (() => void) | null = null;
let connectionEpoch = 0;
let sourceEpoch = 0;
const historyRing = new TelemetryRingBuffer(100);

function bumpConnectionEpoch(): number {
  connectionEpoch++;
  return connectionEpoch;
}

function bumpEpoch(): number {
  sourceEpoch++;
  try {
    useTelemetryStore.setState({ sourceEpoch });
  } catch {
    // If called before store initialization
  }
  return sourceEpoch;
}

function cleanupSubscriptions() {
  bumpConnectionEpoch();
  bumpEpoch();
  if (unlistenTelemetry) {
    unlistenTelemetry();
    unlistenTelemetry = null;
  }
  if (unlistenStatus) {
    unlistenStatus();
    unlistenStatus = null;
  }
  if (unlistenDatalogStatus) {
    unlistenDatalogStatus();
    unlistenDatalogStatus = null;
  }
  if (unlistenPlaybackStatus) {
    unlistenPlaybackStatus();
    unlistenPlaybackStatus = null;
  }
}

function pushIncomingTelemetryFrame(
  expectedSource: 'live' | 'playback',
  expectedEpoch: number,
  frame: TelemetryFrame
) {
  if (expectedEpoch !== sourceEpoch) return;
  if (useTelemetryStore.getState().telemetrySource !== expectedSource) return;
  historyRing.push(frame);
  useTelemetryStore.setState((state) => ({
    latestFrame: frame,
    historyVersion: state.historyVersion + 1,
  }));
}

function subscribeLiveTelemetry() {
  if (unlistenTelemetry) {
    unlistenTelemetry();
    unlistenTelemetry = null;
  }
  const currentEpoch = sourceEpoch;
  unlistenTelemetry = bridgeSubscribeTelemetry((frame) => {
    pushIncomingTelemetryFrame('live', currentEpoch, frame);
  });
}

function subscribePlaybackTelemetry() {
  if (unlistenTelemetry) {
    unlistenTelemetry();
    unlistenTelemetry = null;
  }
  const currentEpoch = sourceEpoch;
  unlistenTelemetry = bridgeSubscribeTelemetry((frame) => {
    pushIncomingTelemetryFrame('playback', currentEpoch, frame);
  });
}

const initialRecordingStatus: DatalogRecorderStatus = {
  state: { state: 'Idle' },
  elapsed_ms: 0,
  sample_count: 0,
  dropped_count: 0,
};

const initialState = {
  connectionState: { state: 'Disconnected' } as ConnectionState,
  identity: null as EcuIdentity | null,
  latestFrame: null as TelemetryFrame | null,
  selectedDriverId: '',
  isPanelOpen: false,
  history: [] as TelemetryFrame[],
  historyVersion: 0,
  availableDrivers: [] as DriverDescriptor[],
  telemetrySource: 'none' as TelemetrySourceType,
  sourceEpoch: 0,
  recordingStatus: initialRecordingStatus,
  playbackStatus: null as PlaybackStatus | null,
  playbackSession: null as SessionMetadata | null,
  isRecording: false,
  isPlaybackActive: false,
};

export const useTelemetryStore = create<TelemetryState>((set, get) => ({
  ...initialState,

  getHistorySnapshot: () => {
    if (historyRing.length > 0) {
      return historyRing.toArray();
    }
    return get().history;
  },

  fetchDrivers: async () => {
    try {
      const drivers = await bridgeListDrivers();
      set({ availableDrivers: drivers });
      if (drivers.length > 0 && !get().selectedDriverId) {
        set({ selectedDriverId: drivers[0].id });
      }
      return drivers;
    } catch (err) {
      console.warn('Failed to fetch ECU drivers:', err);
      return [];
    }
  },

  selectDriver: (driverId: string) => {
    set({ selectedDriverId: driverId });
  },

  connect: async (driverId?: string) => {
    cleanupSubscriptions();
    const currentConnEpoch = bumpConnectionEpoch();
    bumpEpoch();

    const targetDriver = driverId || get().selectedDriverId;
    if (!targetDriver) {
      const message = 'No hardware ECU driver selected.';
      set({
        identity: null,
        telemetrySource: 'none',
        connectionState: { state: 'Faulted', details: { error: message } },
      });
      throw new Error(message);
    }
    set({
      selectedDriverId: targetDriver,
      telemetrySource: 'live',
      connectionState: { state: 'Connecting', details: { attempt: 1 } },
    });

    // Wire up status listener
    unlistenStatus = bridgeSubscribeEcuStatus((status) => {
      if (currentConnEpoch !== connectionEpoch) return;
      set((state) => {
        let identity = state.identity;
        if (status.state === 'Connected') {
          identity = status.details.identity;
        } else if (status.state === 'Disconnected') {
          identity = null;
        }
        return { connectionState: status, identity };
      });
    });

    // Wire up telemetry frame listener (20 Hz high-frequency pipeline)
    subscribeLiveTelemetry();

    // Wire up datalog recorder status listener
    unlistenDatalogStatus = bridgeSubscribeDatalogStatus((status) => {
      if (currentConnEpoch !== connectionEpoch) return;
      set({
        recordingStatus: status,
        isRecording: status.state.state === 'Recording',
      });
    });

    try {
      const identity = await bridgeConnectEcu(targetDriver);
      if (currentConnEpoch !== connectionEpoch) return;
      set({
        identity,
        connectionState: { state: 'Connected', details: { identity } },
      });
    } catch (err) {
      if (currentConnEpoch !== connectionEpoch) {
        throw err;
      }
      cleanupSubscriptions();
      const message = err instanceof Error ? err.message : String(err);
      set({
        identity: null,
        telemetrySource: 'none',
        connectionState: { state: 'Faulted', details: { error: message } },
      });
      throw err;
    }
  },

  disconnect: async () => {
    cleanupSubscriptions();
    const currentEpoch = sourceEpoch;
    try {
      await bridgeDisconnectEcu();
    } finally {
      if (currentEpoch === sourceEpoch) {
        set({
          connectionState: { state: 'Disconnected' },
          identity: null,
          telemetrySource: 'none',
          isRecording: false,
        });
      }
    }
  },

  togglePanel: (open?: boolean) => {
    set((state) => ({
      isPanelOpen: open !== undefined ? open : !state.isPanelOpen,
    }));
  },

  clearHistory: () => {
    historyRing.clear();
    set((state) => ({ history: [], historyVersion: state.historyVersion + 1 }));
  },

  reset: () => {
    cleanupSubscriptions();
    historyRing.clear();
    set({ ...initialState });
  },

  startRecording: async (notes?: string) => {
    await bridgeStartDatalogRecording(notes);
    const status = await bridgeGetDatalogStatus();
    set({
      recordingStatus: status,
      isRecording: status.state.state === 'Recording',
    });
  },

  stopRecording: async () => {
    const session = await bridgeStopDatalogRecording();
    const status = await bridgeGetDatalogStatus();
    set({
      recordingStatus: status,
      isRecording: false,
    });
    return session;
  },

  exportDatalogCsv: async () => {
    return await bridgeExportDatalogCsv();
  },

  exportDatalogXdl: async () => {
    return await bridgeExportDatalogXdl();
  },

  importDatalogCsv: async (csvContent: string) => {
    if (unlistenPlaybackStatus) {
      unlistenPlaybackStatus();
      unlistenPlaybackStatus = null;
    }
    const currentEpoch = bumpEpoch();

    const metadata = await bridgeLoadDatalogPlayback(csvContent);
    if (currentEpoch !== sourceEpoch) return metadata;
    const status = await bridgeGetPlaybackStatus();
    if (currentEpoch !== sourceEpoch) return metadata;

    unlistenPlaybackStatus = bridgeSubscribePlaybackStatus((newStatus) => {
      if (currentEpoch !== sourceEpoch) return;
      set({
        playbackStatus: newStatus,
        isPlaybackActive: newStatus.state === 'Playing',
      });
    });

    subscribePlaybackTelemetry();

    historyRing.clear();
    set({
      telemetrySource: 'playback',
      playbackSession: metadata,
      playbackStatus: status,
      isPlaybackActive: false,
      history: [],
      historyVersion: 0,
    });

    return metadata;
  },

  startPlayback: async () => {
    await bridgeStartDatalogPlayback();
    const status = await bridgeGetPlaybackStatus();
    set({
      playbackStatus: status,
      isPlaybackActive: true,
      telemetrySource: 'playback',
    });
  },

  pausePlayback: async () => {
    await bridgePauseDatalogPlayback();
    const status = await bridgeGetPlaybackStatus();
    set({
      playbackStatus: status,
      isPlaybackActive: false,
    });
  },

  seekPlayback: async (targetMs: number) => {
    await bridgeSeekDatalogPlayback(targetMs);
    const status = await bridgeGetPlaybackStatus();
    set({ playbackStatus: status });
  },

  setPlaybackSpeed: async (speed: number) => {
    await bridgeSetPlaybackSpeed(speed);
    const status = await bridgeGetPlaybackStatus();
    set({ playbackStatus: status });
  },

  setPlaybackLoop: async (loopEnabled: boolean) => {
    await bridgeSetPlaybackLoop(loopEnabled);
    const status = await bridgeGetPlaybackStatus();
    set({ playbackStatus: status });
  },

  stopPlayback: async () => {
    await bridgeStopDatalogPlayback();
    const status = await bridgeGetPlaybackStatus();
    set({
      playbackStatus: status,
      isPlaybackActive: false,
    });
  },

  unloadPlayback: async () => {
    const prevEpoch = sourceEpoch;
    await bridgeUnloadDatalogPlayback();
    if (unlistenPlaybackStatus) {
      unlistenPlaybackStatus();
      unlistenPlaybackStatus = null;
    }
    if (get().connectionState.state === 'Connected' && prevEpoch === sourceEpoch) {
      set({
        playbackStatus: null,
        playbackSession: null,
        isPlaybackActive: false,
        telemetrySource: 'live',
      });
      subscribeLiveTelemetry();
    } else if (get().connectionState.state !== 'Connected') {
      bumpEpoch();
      if (unlistenTelemetry) {
        unlistenTelemetry();
        unlistenTelemetry = null;
      }
      set({
        playbackStatus: null,
        playbackSession: null,
        isPlaybackActive: false,
        telemetrySource: 'none',
      });
    } else {
      set({
        playbackStatus: null,
        playbackSession: null,
        isPlaybackActive: false,
      });
    }
  },

  setTelemetrySource: (source: TelemetrySourceType) => {
    bumpEpoch();
    set({ telemetrySource: source });

    if (source === 'live') {
      if (get().connectionState.state === 'Connected') {
        subscribeLiveTelemetry();
      } else {
        if (unlistenTelemetry) {
          unlistenTelemetry();
          unlistenTelemetry = null;
        }
      }
    } else if (source === 'playback') {
      if (get().playbackSession) {
        subscribePlaybackTelemetry();
      } else {
        if (unlistenTelemetry) {
          unlistenTelemetry();
          unlistenTelemetry = null;
        }
      }
    } else if (source === 'none') {
      if (unlistenTelemetry) {
        unlistenTelemetry();
        unlistenTelemetry = null;
      }
    }
  },
}));
