import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { DiffRegion } from './tauriBridge.ts';
import { isDesktopApp } from './tauriRuntime.ts';
import type {
  FunctionDef,
  MapDef,
  SignatureMatchResult,
  SyncGroupDef,
  ValueLookupTableDef,
  XdfHeaderMeta,
  XdfIncludeDef,
  XdfMergeDef,
} from '../types/kivi.ts';
import type { PatchDef, XdfChecksumDef } from './xdfParser.ts';

const WORKSPACE_SYNC_EVENT = 'kivituner:workspace-sync';
const WORKSPACE_SYNC_CHANNEL = 'kivituner-workspace-sync';
export const WORKSPACE_SYNC_SENDER_ID =
  typeof crypto !== 'undefined' && typeof crypto.randomUUID === 'function'
    ? crypto.randomUUID()
    : `win-${Math.random().toString(36).slice(2)}`;
const SENDER_ID = WORKSPACE_SYNC_SENDER_ID;

export interface WorkspaceSnapshotXdfMeta {
  headerMeta?: XdfHeaderMeta | null;
  lookupTables?: ValueLookupTableDef[];
  syncGroups?: SyncGroupDef[];
  checksums?: XdfChecksumDef[];
  patches?: PatchDef[];
  functions?: FunctionDef[];
  includes?: XdfIncludeDef[];
  merges?: XdfMergeDef[];
  signatureMatch?: SignatureMatchResult | null;
}

export type WorkspaceSyncEvent =
  | { type: 'add-maps'; maps: MapDef[]; selectFirst?: boolean; sourceWindowId?: string }
  | { type: 'select-map'; mapId: string; sourceWindowId?: string }
  | { type: 'update-map-scaling'; mapId: string; equation: string; sourceWindowId?: string }
  | { type: 'jump-waveform'; startAddr: number; endAddr: number; sourceWindowId?: string }
  | { type: 'diffs-updated'; diffs: DiffRegion[]; sourceWindowId?: string }
  | { type: 'flush-session'; sourceWindowId?: string }
  | {
      type: 'rom-updated';
      checksumOk?: boolean;
      activeDocId?: string | null;
      revision?: number;
      sourceWindowId?: string;
    }
  | { type: 'request-snapshot'; sourceWindowId?: string }
  | {
      type: 'workspace-snapshot';
      maps: MapDef[];
      selectedMapId: string | null;
      diffs: DiffRegion[];
      xdfMeta?: WorkspaceSnapshotXdfMeta;
      sourceWindowId?: string;
    };

interface SyncEnvelope {
  senderId: string;
  payload: WorkspaceSyncEvent;
}

export function unwrapSyncEnvelope(
  raw: unknown,
  localWindowId: string = SENDER_ID
): WorkspaceSyncEvent | null {
  if (!raw || typeof raw !== 'object') return null;
  const obj = raw as Record<string, unknown>;
  if (typeof obj.senderId === 'string' && obj.payload && typeof obj.payload === 'object') {
    if (obj.senderId === localWindowId) return null;
    const payload = obj.payload as Record<string, unknown>;
    if (typeof payload.sourceWindowId === 'string' && payload.sourceWindowId === localWindowId) {
      return null;
    }
    return typeof payload.type === 'string'
      ? ({ ...(payload as unknown as WorkspaceSyncEvent), sourceWindowId: (payload.sourceWindowId as string | undefined) ?? obj.senderId })
      : null;
  }
  if (typeof obj.sourceWindowId === 'string' && obj.sourceWindowId === localWindowId) {
    return null;
  }
  return typeof obj.type === 'string' ? (raw as WorkspaceSyncEvent) : null;
}

export async function emitWorkspaceSyncEvent(event: WorkspaceSyncEvent): Promise<void> {
  const payloadWithOrigin: WorkspaceSyncEvent = event.sourceWindowId
    ? event
    : { ...event, sourceWindowId: SENDER_ID };
  const envelope: SyncEnvelope = { senderId: SENDER_ID, payload: payloadWithOrigin };

  if (isDesktopApp()) {
    try {
      await invoke('broadcast_workspace_event', { event: envelope });
    } catch {
      // Ignore if backend listener is tearing down.
    }
    return;
  }

  if (typeof window !== 'undefined' && typeof BroadcastChannel !== 'undefined') {
    try {
      const ch = new BroadcastChannel(WORKSPACE_SYNC_CHANNEL);
      ch.postMessage(envelope);
      ch.close();
    } catch {
      // Ignore BroadcastChannel errors in restricted webviews.
    }
  }
}

export function subscribeWorkspaceSyncEvents(
  handler: (event: WorkspaceSyncEvent) => void,
  onReady?: () => void
): () => void {
  let active = true;
  let unlistenTauri: (() => void) | null = null;
  let channel: BroadcastChannel | null = null;

  if (isDesktopApp()) {
    void listen<unknown>(WORKSPACE_SYNC_EVENT, (ev) => {
      if (!active) return;
      const parsed = unwrapSyncEnvelope(ev?.payload);
      if (parsed) handler(parsed);
    })
      .then((unsub) => {
        if (!active) {
          unsub();
        } else {
          unlistenTauri = unsub;
          onReady?.();
        }
      })
      .catch(() => {});
  } else if (typeof window !== 'undefined' && typeof BroadcastChannel !== 'undefined') {
    try {
      channel = new BroadcastChannel(WORKSPACE_SYNC_CHANNEL);
      channel.onmessage = (msg) => {
        if (!active) return;
        const parsed = unwrapSyncEnvelope(msg?.data);
        if (parsed) handler(parsed);
      };
      onReady?.();
    } catch {
      channel = null;
    }
  }

  return () => {
    active = false;
    if (channel) {
      try {
        channel.close();
      } catch {
        // Ignore close error.
      }
    }
    if (unlistenTauri) {
      unlistenTauri();
    }
  };
}
