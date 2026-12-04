import React, { useEffect, useState } from 'react';
import { Layers, ShieldAlert } from 'lucide-react';
import {
  bridgeGetEcuCapabilityMatrix,
  summariseProfileCapabilities,
  type CapabilityState,
  type EcuCapabilityMatrix,
} from '../../../lib/bridge/ecuCapabilitiesBridge';

function stateBadgeClass(state: CapabilityState): string {
  switch (state) {
    case 'offline_ready':
      return 'border-kiviGreen/40 bg-kiviGreen/10 text-kiviGreen';
    case 'partial':
      return 'border-kiviWarn/40 bg-kiviWarn/10 text-kiviWarn';
    case 'simulated_only':
      return 'border-kiviAccent/40 bg-kiviAccent/10 text-kiviAccent';
    case 'blocked_hardware_unavailable':
      return 'border-kiviRed/40 bg-kiviRed/10 text-kiviRed';
    case 'unsupported':
      return 'border-kiviBorder bg-kiviBg text-kiviMuted';
  }
}

function stateLabel(state: CapabilityState): string {
  switch (state) {
    case 'offline_ready':
      return 'READY';
    case 'partial':
      return 'PARTIAL';
    case 'simulated_only':
      return 'SIM ONLY';
    case 'blocked_hardware_unavailable':
      return 'BLOCKED (NO HW)';
    case 'unsupported':
      return 'UNSUPPORTED';
  }
}

export const EcuCapabilitiesPanel: React.FC = () => {
  const [matrix, setMatrix] = useState<EcuCapabilityMatrix | null>(null);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [query, setQuery] = useState('');
  const [expandedFamily, setExpandedFamily] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    setLoadError(null);
    void bridgeGetEcuCapabilityMatrix()
      .then((res) => {
        if (active) setMatrix(res);
      })
      .catch((err) => {
        if (active) {
          setLoadError(err instanceof Error ? err.message : String(err));
        }
      });
    return () => {
      active = false;
    };
  }, []);

  if (loadError) {
    return (
      <section
        data-testid="ecu-capabilities-error"
        className="rounded border border-kiviRed/40 bg-kiviRed/10 p-3 text-xs text-kiviRed"
      >
        Failed to load ECU capability matrix: {loadError}
      </section>
    );
  }

  if (!matrix) return null;

  const q = query.trim().toLowerCase();
  const profiles = matrix.profiles.filter(
    (p) =>
      !q ||
      p.manufacturer.toLowerCase().includes(q) ||
      p.family.toLowerCase().includes(q) ||
      p.platforms.some((plat) => plat.toLowerCase().includes(q))
  );

  return (
    <section
      data-testid="ecu-capabilities-matrix"
      className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-3"
    >
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex items-center gap-1.5 font-semibold text-kiviInk">
          <Layers className="h-3.5 w-3.5 text-kiviAccent" />
          <span>12-Domain Multi-ECU Capability Compatibility Matrix</span>
        </div>
        <div className="flex items-center gap-2">
          <span className="inline-flex items-center gap-1 rounded border border-kiviRed/40 bg-kiviRed/10 px-2 py-0.5 font-sans text-[10px] text-kiviRed">
            <ShieldAlert className="h-3 w-3" />
            <span>Live ECU Flashing: BLOCKED - HARDWARE UNAVAILABLE</span>
          </span>
          <input
            type="text"
            aria-label="Filter ECU capabilities"
            placeholder="Filter OEM / ECU / platform..."
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            className="w-48 rounded border border-kiviBorder bg-kiviBg px-2 py-0.5 text-[11px] text-kiviInk"
          />
        </div>
      </div>

      <div className="max-h-72 overflow-y-auto rounded border border-kiviBorder bg-kiviBg">
        {profiles.map((profile) => {
          const counts = summariseProfileCapabilities(profile);
          const isOpen = expandedFamily === profile.family;
          return (
            <div key={`${profile.manufacturer}-${profile.family}`} className="border-b border-kiviBorder/60 last:border-b-0">
              <button
                type="button"
                onClick={() => setExpandedFamily(isOpen ? null : profile.family)}
                className="flex w-full flex-wrap items-center justify-between gap-2 px-2.5 py-1.5 text-left hover:bg-kiviSurface"
              >
                <div className="flex flex-wrap items-center gap-2">
                  <span className="font-sans text-[10px] font-semibold text-kiviAccent">
                    {profile.manufacturer}
                  </span>
                  <span className="font-medium text-kiviInk">{profile.family}</span>
                  <span className="text-[10px] text-kiviMuted">
                    ({profile.platforms.slice(0, 3).join(', ')})
                  </span>
                </div>
                <div className="flex items-center gap-1 font-sans text-[9px] tabular-nums">
                  <span className="rounded border border-kiviGreen/40 bg-kiviGreen/10 px-1.5 py-0.5 text-kiviGreen">
                    {counts.offlineReady} Ready
                  </span>
                  {counts.partial > 0 && (
                    <span className="rounded border border-kiviWarn/40 bg-kiviWarn/10 px-1.5 py-0.5 text-kiviWarn">
                      {counts.partial} Partial
                    </span>
                  )}
                  <span className="rounded border border-kiviRed/40 bg-kiviRed/10 px-1.5 py-0.5 text-kiviRed">
                    {counts.blocked + counts.unsupported} Blocked/Off
                  </span>
                </div>
              </button>

              {isOpen && (
                <div className="grid grid-cols-1 gap-1.5 border-t border-kiviBorder bg-kiviSurface/60 p-2 md:grid-cols-2 lg:grid-cols-3">
                  {profile.domains.map((dom) => (
                    <div
                      key={dom.domain}
                      className="rounded border border-kiviBorder bg-kiviBg p-1.5 text-[10px]"
                    >
                      <div className="flex items-center justify-between gap-1">
                        <span className="font-medium text-kiviInk">{dom.label}</span>
                        <span
                          className={`rounded border px-1 py-0.2 font-sans text-[9px] ${stateBadgeClass(
                            dom.state
                          )}`}
                        >
                          {stateLabel(dom.state)}
                        </span>
                      </div>
                      <div className="mt-0.5 text-kiviSecondary">{dom.summary}</div>
                    </div>
                  ))}
                </div>
              )}
            </div>
          );
        })}
      </div>
    </section>
  );
};
