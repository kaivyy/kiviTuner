import React, { useCallback, useEffect, useId, useRef, useState } from 'react';
import {
  Activity,
  AlertTriangle,
  BatteryCharging,
  BatteryWarning,
  Clock,
  Droplets,
  Flame,
  Gauge,
  ShieldAlert,
  Snowflake,
  Thermometer,
  WifiOff,
  Wind,
  Zap,
} from 'lucide-react';
import type { TelemetryFrame } from '../../lib/tauriBridge';
import { evaluateSpring, prefersReducedMotion } from '../../lib/motion';
import { useTelemetryStore } from '../../stores/useTelemetryStore';
import { useFloatingWindowContext } from '../layout/FloatingWindow';
import {
  CLUSTER_MAX_RPM,
  CLUSTER_REDLINE_RPM,
  OUTER_BEZEL_ARC_PATH,
  SHIFT_LIGHT_END_RPM,
  SHIFT_LIGHT_START_RPM,
  STATIC_SHIFT_LIGHTS,
  STATIC_TACH_SEGMENTS,
  classifyAfr,
  computeAfrMarkerPercent,
  computeFlankArcPath,
  computeFlankTrackPath,
  computeTachScaleLabels,
  formatGearLabel,
  type SemanticZone,
} from './supercarClusterModel';

export interface SupercarClusterProps {
  latestFrame?: TelemetryFrame | null;
  history?: TelemetryFrame[];
}

type ClusterMode = 'cluster' | 'track';

const ZONE_TOKEN_COLOR: Record<SemanticZone, string> = {
  ok: 'var(--kivi-ok)',
  accent: 'var(--kivi-accent)',
  warn: 'var(--kivi-warn)',
  danger: 'var(--kivi-danger)',
};

const TACH_SCALE_LABELS = computeTachScaleLabels();
const LEFT_FLANK_TRACK = computeFlankTrackPath('left');
const RIGHT_FLANK_TRACK = computeFlankTrackPath('right');

const SHIFT_PILL_BASE =
  'inline-flex h-5 w-[54px] shrink-0 items-center justify-center gap-1 whitespace-nowrap rounded border px-1.5 text-[9px] font-bold tracking-wider transition-opacity';
const SHIFT_PILL_ON = `${SHIFT_PILL_BASE} opacity-100 border-kiviRed/60 bg-kiviRed/15 text-kiviRed`;
const SHIFT_PILL_OFF = `${SHIFT_PILL_BASE} pointer-events-none opacity-0 border-transparent bg-transparent text-transparent`;

const SHIFT_LED_ACTIVE: Record<'ok' | 'warn' | 'danger', string> = {
  ok: 'bg-kiviGreen border-kiviGreen/70',
  warn: 'bg-kiviWarn border-kiviWarn/70',
  danger: 'bg-kiviRed border-kiviRed/80',
};

const MAP_BOOST_BASE =
  'inline-flex h-4 w-[46px] shrink-0 items-center justify-center rounded px-1 text-[9px] font-bold leading-none whitespace-nowrap transition-opacity';

const sparkRpmScratch: string[] = [];
const sparkAfrScratch: string[] = [];

function buildSparklinePoints(
  hist: readonly TelemetryFrame[]
): { rpm: string; area: string; afr: string } {
  if (hist.length < 2) return { rpm: '', area: '', afr: '' };
  const denom = Math.max(hist.length - 1, 1);
  sparkRpmScratch.length = hist.length;
  sparkAfrScratch.length = hist.length;
  for (let i = 0; i < hist.length; i++) {
    const f = hist[i];
    const x = ((i / denom) * 480).toFixed(1);
    const rClamped = Math.min(CLUSTER_MAX_RPM, Math.max(0, f.rpm));
    const ry = (44 - (rClamped / CLUSTER_MAX_RPM) * 40).toFixed(1);
    sparkRpmScratch[i] = `${x},${ry}`;
    const aClamped = Math.min(20, Math.max(10, f.afr));
    const ay = (44 - ((aClamped - 10) / 10) * 40).toFixed(1);
    sparkAfrScratch[i] = `${x},${ay}`;
  }
  const rpm = sparkRpmScratch.join(' ');
  return {
    rpm,
    area: `0,44 ${rpm} 480,44`,
    afr: sparkAfrScratch.join(' '),
  };
}

/**
 * Ferrari SF90 / Lamborghini Revuelto / BMW M inspired supercar telemetry cluster.
 * Uses direct DOM/SVG ref painting driven by store subscriptions and a self-stopping
 * rAF spring so live 20 Hz telemetry triggers zero React commits.
 */
export const SupercarCluster: React.FC<SupercarClusterProps> = React.memo(
  ({ latestFrame: latestFrameProp, history: historyProp }) => {
    const { width } = useFloatingWindowContext();
    const [mode, setMode] = useState<ClusterMode>('cluster');
    const scopeGradId = useId().replace(/:/g, '');

    const isWideCockpit = width >= 820;
    const isCompact = width < 440;

    // Initial snapshot for SSR / initial paint without subscribing React to 20 Hz telemetry.
    const initialStoreSnap = useTelemetryStore.getState();
    const initialFrame =
      latestFrameProp !== undefined ? latestFrameProp : initialStoreSnap.latestFrame;
    const initialHistory =
      historyProp !== undefined ? historyProp : initialStoreSnap.getHistorySnapshot();

    const frameRef = useRef<TelemetryFrame | null>(initialFrame);
    const historyRef = useRef<TelemetryFrame[]>(initialHistory);
    const smoothedRpmRef = useRef<number>(initialFrame?.rpm ?? 0);
    const targetRpmRef = useRef<number>(initialFrame?.rpm ?? 0);
    const peakRpmRef = useRef<number>(
      initialHistory.reduce((acc, f) => Math.max(acc, f.rpm), initialFrame?.rpm ?? 0)
    );
    const rafIdRef = useRef<number | null>(null);

    // Direct DOM/SVG refs for zero-re-render gauge and wing updates
    const shiftAlertRef = useRef<HTMLSpanElement | null>(null);
    const shiftLedRefs = useRef<Array<HTMLDivElement | null>>([]);
    const arcSegRefs = useRef<Array<SVGPathElement | null>>([]);
    const arcLeftFlankRef = useRef<SVGPathElement | null>(null);
    const arcRightFlankRef = useRef<SVGPathElement | null>(null);
    const arcRpmTextRef = useRef<SVGTextElement | null>(null);
    const arcGearTextRef = useRef<SVGTextElement | null>(null);
    const arcSpeedTextRef = useRef<SVGTextElement | null>(null);
    const arcTpsTextRef = useRef<SVGTextElement | null>(null);

    const trackRpmTextRef = useRef<HTMLSpanElement | null>(null);
    const trackSpeedTextRef = useRef<HTMLDivElement | null>(null);
    const trackGearTextRef = useRef<HTMLDivElement | null>(null);
    const trackBarRefs = useRef<Array<HTMLDivElement | null>>([]);

    const tpsValRef = useRef<HTMLSpanElement | null>(null);
    const tpsBarRef = useRef<HTMLDivElement | null>(null);
    const mapBoostBadgeRef = useRef<HTMLSpanElement | null>(null);
    const mapValRef = useRef<HTMLSpanElement | null>(null);
    const pwValRef = useRef<HTMLSpanElement | null>(null);
    const afrBadgeRef = useRef<HTMLSpanElement | null>(null);
    const afrValRef = useRef<HTMLSpanElement | null>(null);
    const afrMarkerRef = useRef<HTMLDivElement | null>(null);
    const ignValRef = useRef<HTMLSpanElement | null>(null);
    const battCardRef = useRef<HTMLDivElement | null>(null);
    const battValRef = useRef<HTMLDivElement | null>(null);
    const ectCardRef = useRef<HTMLDivElement | null>(null);
    const ectValRef = useRef<HTMLDivElement | null>(null);
    const iatValRef = useRef<HTMLSpanElement | null>(null);
    const peakRpmValRef = useRef<HTMLSpanElement | null>(null);
    const annunciatorRefs = useRef<Array<HTMLDivElement | null>>([]);
    const lastShiftLitCountRef = useRef<number>(-1);
    const lastShiftAlertRef = useRef<boolean | null>(null);
    const lastTachLitCountRef = useRef<number>(-1);
    const lastTrackLitCountRef = useRef<number>(-1);
    const lastFormattedRpmRef = useRef<string>('');

    const trendDepthRef = useRef<HTMLSpanElement | null>(null);
    const trendAwaitTextRef = useRef<SVGTextElement | null>(null);
    const trendAreaPolyRef = useRef<SVGPolygonElement | null>(null);
    const trendRpmPolyRef = useRef<SVGPolylineElement | null>(null);
    const trendAfrPolyRef = useRef<SVGPolylineElement | null>(null);

    const paintRpmDom = useCallback((displayRpm: number, hasFrame: boolean) => {
      if (typeof document !== 'undefined' && document.hidden) return;
      const effRpm = hasFrame ? displayRpm : 0;
      const clamped = Math.max(0, Math.min(CLUSTER_MAX_RPM, effRpm));
      const isShiftAlert = clamped >= CLUSTER_REDLINE_RPM;
      const rpmPercent = Math.min(100, Math.max(0, (clamped / CLUSTER_MAX_RPM) * 100));
      const span = SHIFT_LIGHT_END_RPM - SHIFT_LIGHT_START_RPM;
      const shiftAlertChanged = lastShiftAlertRef.current !== isShiftAlert;

      if (shiftAlertChanged && shiftAlertRef.current) {
        shiftAlertRef.current.setAttribute('aria-hidden', String(!isShiftAlert));
        shiftAlertRef.current.className = isShiftAlert ? SHIFT_PILL_ON : SHIFT_PILL_OFF;
      }

      let nextShiftLit = 0;
      if (clamped > 0) {
        for (let i = 0; i < STATIC_SHIFT_LIGHTS.length; i++) {
          const threshold = Math.round(
            SHIFT_LIGHT_START_RPM + (i / (STATIC_SHIFT_LIGHTS.length - 1)) * span
          );
          if (clamped >= threshold) nextShiftLit = i + 1;
        }
      }
      const prevShiftLit = lastShiftLitCountRef.current;
      if (prevShiftLit !== nextShiftLit || shiftAlertChanged) {
        const start = prevShiftLit < 0 || shiftAlertChanged ? 0 : Math.min(prevShiftLit, nextShiftLit);
        const end =
          prevShiftLit < 0 || shiftAlertChanged
            ? STATIC_SHIFT_LIGHTS.length
            : Math.max(prevShiftLit, nextShiftLit);
        for (let i = start; i < end; i++) {
          const el = shiftLedRefs.current[i];
          if (!el) continue;
          const led = STATIC_SHIFT_LIGHTS[i];
          const active = i < nextShiftLit;
          el.className = `h-2 -skew-x-12 rounded-[2px] border transition-colors ${
            active
              ? `${SHIFT_LED_ACTIVE[led.zone]} ${isShiftAlert && led.zone === 'danger' ? 'animate-pulse' : ''}`
              : 'border-kiviBorder/60 bg-kiviElevated/70'
          }`;
        }
        lastShiftLitCountRef.current = nextShiftLit;
      }

      const formattedRpm = Math.round(effRpm).toLocaleString();
      const rpmTextChanged = lastFormattedRpmRef.current !== formattedRpm;
      if (arcRpmTextRef.current && (rpmTextChanged || shiftAlertChanged)) {
        if (rpmTextChanged) arcRpmTextRef.current.textContent = formattedRpm;
        if (shiftAlertChanged) {
          arcRpmTextRef.current.setAttribute(
            'fill',
            isShiftAlert ? 'var(--kivi-danger)' : 'var(--kivi-ink)'
          );
        }
      }

      const nextTachLit =
        clamped > 0
          ? Math.min(
              STATIC_TACH_SEGMENTS.length,
              Math.ceil((clamped / CLUSTER_MAX_RPM) * STATIC_TACH_SEGMENTS.length - 1e-9)
            )
          : 0;
      const prevTachLit = lastTachLitCountRef.current;
      if (prevTachLit !== nextTachLit) {
        const start = prevTachLit < 0 ? 0 : Math.min(prevTachLit, nextTachLit);
        const end =
          prevTachLit < 0
            ? STATIC_TACH_SEGMENTS.length
            : Math.max(prevTachLit, nextTachLit);
        for (let i = start; i < end; i++) {
          const segEl = arcSegRefs.current[i];
          if (!segEl) continue;
          const seg = STATIC_TACH_SEGMENTS[i];
          const active = i < nextTachLit;
          segEl.setAttribute('fill', active ? ZONE_TOKEN_COLOR[seg.zone] : 'var(--kivi-elevated)');
          segEl.setAttribute(
            'fill-opacity',
            active ? '0.96' : seg.zone === 'danger' ? '0.45' : '0.72'
          );
        }
        lastTachLitCountRef.current = nextTachLit;
      }

      if (trackRpmTextRef.current && (rpmTextChanged || shiftAlertChanged)) {
        if (rpmTextChanged) trackRpmTextRef.current.textContent = formattedRpm;
        trackRpmTextRef.current.className = `inline-block min-w-[6ch] whitespace-nowrap font-bold tabular-nums ${
          isCompact ? 'text-2xl' : 'text-3xl'
        } ${isShiftAlert ? 'text-kiviRed' : 'text-kiviInk'}`;
      }

      const nextTrackLit =
        effRpm > 0 ? Math.min(24, Math.floor((rpmPercent * 24) / 100 + 1e-9) + 1) : 0;
      const prevTrackLit = lastTrackLitCountRef.current;
      if (prevTrackLit !== nextTrackLit) {
        const start = prevTrackLit < 0 ? 0 : Math.min(prevTrackLit, nextTrackLit);
        const end = prevTrackLit < 0 ? 24 : Math.max(prevTrackLit, nextTrackLit);
        for (let idx = start; idx < end; idx++) {
          const barEl = trackBarRefs.current[idx];
          if (!barEl) continue;
          const frac = (idx + 1) / 24;
          const active = idx < nextTrackLit;
          const isRed = frac >= CLUSTER_REDLINE_RPM / CLUSTER_MAX_RPM;
          const isWarn = !isRed && frac >= 0.7;
          const bg = active
            ? isRed
              ? 'bg-kiviRed'
              : isWarn
                ? 'bg-kiviWarn'
                : 'bg-kiviAccent'
            : 'bg-kiviElevated';
          barEl.className = `h-5 rounded-[1px] ${bg}`;
        }
        lastTrackLitCountRef.current = nextTrackLit;
      }

      lastShiftAlertRef.current = isShiftAlert;
      lastFormattedRpmRef.current = formattedRpm;
    }, [isCompact]);

    const paintFrameDom = useCallback(
      (frame: TelemetryFrame | null, hist: readonly TelemetryFrame[], peakRpm: number) => {
        if (typeof document !== 'undefined' && document.hidden) return;
        const speed = frame?.speed_kph ?? 0;
        const tps = frame?.tps ?? 0;
        const afr = frame?.afr ?? 14.7;
        const mapKpa = frame?.map_kpa ?? 0;
        const volts = frame?.battery_volts ?? 0;
        const ect = frame?.ect_c ?? 0;
        const iat = frame?.iat_c ?? 0;
        const ignDeg = frame?.ignition_advance_deg ?? 0;
        const pwMs = frame?.injector_pulse_width_ms ?? 0;
        const gearText = formatGearLabel(frame?.gear);
        const tpsPercent = Math.min(100, Math.max(0, tps));
        const mapPercent = Math.min(100, Math.max(0, (mapKpa / 250) * 100));
        const isBoost = Boolean(frame && mapKpa > 105);
        const isLowVoltage = Boolean(frame && volts < 11.8);
        const isOverheating = Boolean(frame && ect >= 105);
        const afrStatus = frame ? classifyAfr(afr) : null;
        const afrMarkerPct = computeAfrMarkerPercent(afr);

        if (arcLeftFlankRef.current) {
          const leftD = computeFlankArcPath(tpsPercent, 'left');
          arcLeftFlankRef.current.setAttribute('d', leftD);
          arcLeftFlankRef.current.style.display = leftD ? '' : 'none';
        }
        if (arcRightFlankRef.current) {
          const rightD = computeFlankArcPath(mapPercent, 'right');
          arcRightFlankRef.current.setAttribute('d', rightD);
          arcRightFlankRef.current.setAttribute(
            'fill',
            isBoost ? 'var(--kivi-warn)' : 'var(--kivi-ok)'
          );
          arcRightFlankRef.current.style.display = rightD ? '' : 'none';
        }
        if (arcGearTextRef.current) arcGearTextRef.current.textContent = gearText;
        if (arcSpeedTextRef.current) {
          arcSpeedTextRef.current.textContent = frame ? String(Math.round(speed)) : '--';
        }
        if (arcTpsTextRef.current) {
          arcTpsTextRef.current.textContent = frame ? `${tps.toFixed(0)}%` : '--';
        }
        if (trackSpeedTextRef.current) {
          trackSpeedTextRef.current.textContent = frame ? String(Math.round(speed)) : '--';
        }
        if (trackGearTextRef.current) trackGearTextRef.current.textContent = gearText;

        if (tpsValRef.current) tpsValRef.current.textContent = frame ? `${tps.toFixed(1)}%` : '--';
        if (tpsBarRef.current) tpsBarRef.current.style.width = `${tpsPercent}%`;
        if (mapBoostBadgeRef.current) {
          mapBoostBadgeRef.current.setAttribute('aria-hidden', String(!isBoost));
          mapBoostBadgeRef.current.className = `${MAP_BOOST_BASE} ${
            isBoost ? 'opacity-100 bg-kiviWarn/15 text-kiviWarn' : 'pointer-events-none opacity-0 text-transparent'
          }`;
        }
        if (mapValRef.current) mapValRef.current.textContent = frame ? mapKpa.toFixed(1) : '--';
        if (pwValRef.current) pwValRef.current.textContent = frame ? pwMs.toFixed(2) : '--';

        if (afrBadgeRef.current) {
          const afrTone =
            afrStatus === 'rich'
              ? 'border-kiviAccent/40 bg-kiviAccent/10 text-kiviAccent'
              : afrStatus === 'lean'
                ? 'border-kiviRed/40 bg-kiviRed/10 text-kiviRed'
                : afrStatus === 'stoich'
                  ? 'border-kiviGreen/40 bg-kiviGreen/10 text-kiviGreen'
                  : 'border-kiviBorder bg-kiviBg text-kiviMuted';
          afrBadgeRef.current.className = `inline-flex h-4 w-[46px] shrink-0 items-center justify-center rounded border px-1 text-[9px] font-bold leading-none whitespace-nowrap ${afrTone}`;
          afrBadgeRef.current.textContent =
            afrStatus === 'rich'
              ? 'RICH'
              : afrStatus === 'lean'
                ? 'LEAN'
                : afrStatus === 'stoich'
                  ? 'STOICH'
                  : '--';
        }
        if (afrValRef.current) afrValRef.current.textContent = frame ? afr.toFixed(2) : '--';
        if (afrMarkerRef.current) {
          afrMarkerRef.current.style.display = frame ? '' : 'none';
          afrMarkerRef.current.style.left = `${afrMarkerPct}%`;
        }
        if (ignValRef.current) ignValRef.current.textContent = frame ? ignDeg.toFixed(1) : '--';

        if (battCardRef.current) {
          battCardRef.current.className = `flex min-h-[54px] flex-col justify-between rounded-lg border p-2 ${
            isLowVoltage
              ? 'border-kiviRed/50 bg-kiviRed/10 text-kiviRed'
              : 'border-kiviBorder bg-kiviSurface text-kiviInk'
          }`;
        }
        if (battValRef.current) battValRef.current.textContent = frame ? `${volts.toFixed(2)}V` : '--';

        if (ectCardRef.current) {
          ectCardRef.current.className = `flex min-h-[54px] flex-col justify-between rounded-lg border p-2 ${
            isOverheating
              ? 'border-kiviRed/50 bg-kiviRed/10 text-kiviRed'
              : 'border-kiviBorder bg-kiviSurface text-kiviInk'
          }`;
        }
        if (ectValRef.current) ectValRef.current.textContent = frame ? `${ect.toFixed(1)}°C` : '--';
        if (iatValRef.current) iatValRef.current.textContent = frame ? `${iat.toFixed(1)}°C` : '--';
        if (peakRpmValRef.current) {
          peakRpmValRef.current.textContent =
            hist.length > 0 || frame ? Math.round(peakRpm).toLocaleString() : '--';
        }

        const annStates: Array<{ active: boolean; tone: 'warn' | 'danger' }> = [
          { active: Boolean(frame?.status_flags.check_engine_light), tone: 'warn' },
          { active: Boolean(frame?.status_flags.limp_mode), tone: 'warn' },
          { active: Boolean(frame?.status_flags.low_voltage || isLowVoltage), tone: 'danger' },
          { active: Boolean(frame?.status_flags.overheating || isOverheating), tone: 'danger' },
          { active: Boolean(frame?.status_flags.stale_sample), tone: 'warn' },
          { active: Boolean(frame?.status_flags.communication_fault), tone: 'danger' },
        ];
        for (let i = 0; i < annStates.length; i++) {
          const el = annunciatorRefs.current[i];
          if (!el) continue;
          const { active, tone } = annStates[i];
          el.className = `flex h-7 items-center justify-center gap-1 whitespace-nowrap rounded border px-2 font-semibold transition-colors ${
            active
              ? tone === 'danger'
                ? 'border-kiviRed/50 bg-kiviRed/15 text-kiviRed'
                : 'border-kiviWarn/50 bg-kiviWarn/15 text-kiviWarn'
              : 'border-kiviBorder/50 bg-kiviBg text-kiviMuted'
          }`;
        }

        const pts = buildSparklinePoints(hist);
        if (trendDepthRef.current) trendDepthRef.current.textContent = `Depth: ${hist.length}/100`;
        if (trendAwaitTextRef.current) {
          trendAwaitTextRef.current.style.display = pts.rpm ? 'none' : '';
        }
        if (trendAreaPolyRef.current) {
          trendAreaPolyRef.current.setAttribute('points', pts.area);
          trendAreaPolyRef.current.style.display = pts.area ? '' : 'none';
        }
        if (trendRpmPolyRef.current) {
          trendRpmPolyRef.current.setAttribute('points', pts.rpm);
          trendRpmPolyRef.current.style.display = pts.rpm ? '' : 'none';
        }
        if (trendAfrPolyRef.current) {
          trendAfrPolyRef.current.setAttribute('points', pts.afr);
          trendAfrPolyRef.current.style.display = pts.afr ? '' : 'none';
        }
      },
      []
    );

    const scheduleSpringTo = useCallback(
      (nextRpm: number, hasFrame: boolean) => {
        if (rafIdRef.current !== null) {
          cancelAnimationFrame(rafIdRef.current);
          rafIdRef.current = null;
        }
        targetRpmRef.current = nextRpm;
        if (typeof document !== 'undefined' && document.hidden) {
          smoothedRpmRef.current = nextRpm;
          return;
        }
        if (
          !hasFrame ||
          prefersReducedMotion() ||
          typeof requestAnimationFrame !== 'function' ||
          Math.abs(nextRpm - smoothedRpmRef.current) < 4
        ) {
          smoothedRpmRef.current = nextRpm;
          paintRpmDom(nextRpm, hasFrame);
          return;
        }
        const startVal = smoothedRpmRef.current;
        const startTime = performance.now();
        const spec = { stiffness: 360, damping: 32, mass: 1, restEpsilon: 1.5 };
        const tick = (now: number) => {
          if (typeof document !== 'undefined' && document.hidden) {
            rafIdRef.current = null;
            return;
          }
          const res = evaluateSpring(now - startTime, startVal, nextRpm, 0, spec);
          smoothedRpmRef.current = res.value;
          paintRpmDom(res.value, Boolean(frameRef.current));
          if (!res.settled) {
            rafIdRef.current = requestAnimationFrame(tick);
          } else {
            rafIdRef.current = null;
          }
        };
        rafIdRef.current = requestAnimationFrame(tick);
      },
      [paintRpmDom]
    );

    const handleTelemetryUpdate = useCallback(
      (nextFrame: TelemetryFrame | null, nextHist: TelemetryFrame[]) => {
        frameRef.current = nextFrame;
        historyRef.current = nextHist;
        if (nextHist.length === 0 && !nextFrame) {
          peakRpmRef.current = 0;
        } else {
          const latestRpm = nextFrame?.rpm ?? 0;
          if (latestRpm > peakRpmRef.current) peakRpmRef.current = latestRpm;
          else if (nextHist.length === 0) peakRpmRef.current = latestRpm;
        }
        paintFrameDom(nextFrame, nextHist, peakRpmRef.current);
        scheduleSpringTo(nextFrame?.rpm ?? 0, Boolean(nextFrame));
      },
      [paintFrameDom, scheduleSpringTo]
    );

    // Sync explicit test props when provided
    useEffect(() => {
      if (latestFrameProp === undefined && historyProp === undefined) return;
      const nextFrame = latestFrameProp ?? null;
      const nextHist = historyProp ?? [];
      peakRpmRef.current = nextHist.reduce((acc, f) => Math.max(acc, f.rpm), nextFrame?.rpm ?? 0);
      handleTelemetryUpdate(nextFrame, nextHist);
    }, [latestFrameProp, historyProp, handleTelemetryUpdate]);

    // Subscribe imperatively to store updates when no explicit telemetry props are passed
    useEffect(() => {
      if (latestFrameProp !== undefined || historyProp !== undefined) return;
      const snap = useTelemetryStore.getState();
      const hist = snap.getHistorySnapshot();
      peakRpmRef.current = hist.reduce((acc, f) => Math.max(acc, f.rpm), snap.latestFrame?.rpm ?? 0);
      handleTelemetryUpdate(snap.latestFrame, hist);
      return useTelemetryStore.subscribe((state, prev) => {
        if (state.latestFrame !== prev.latestFrame || state.historyVersion !== prev.historyVersion) {
          handleTelemetryUpdate(state.latestFrame, state.getHistorySnapshot());
        }
      });
    }, [latestFrameProp, historyProp, handleTelemetryUpdate]);

    // Repaint newly mounted DOM refs cleanly when mode, breakpoint, or tab visibility changes
    useEffect(() => {
      const repaintAll = () => {
        lastShiftLitCountRef.current = -1;
        lastShiftAlertRef.current = null;
        lastTachLitCountRef.current = -1;
        lastTrackLitCountRef.current = -1;
        lastFormattedRpmRef.current = '';
        paintFrameDom(frameRef.current, historyRef.current, peakRpmRef.current);
        paintRpmDom(smoothedRpmRef.current, Boolean(frameRef.current));
      };
      repaintAll();

      if (typeof document === 'undefined') return undefined;
      const handleVisibility = () => {
        if (document.hidden) {
          if (rafIdRef.current !== null) {
            cancelAnimationFrame(rafIdRef.current);
            rafIdRef.current = null;
          }
          smoothedRpmRef.current = targetRpmRef.current;
          return;
        }
        smoothedRpmRef.current = targetRpmRef.current;
        repaintAll();
      };
      document.addEventListener('visibilitychange', handleVisibility);
      return () => {
        document.removeEventListener('visibilitychange', handleVisibility);
      };
    }, [mode, isWideCockpit, isCompact, paintFrameDom, paintRpmDom]);

    useEffect(() => {
      return () => {
        if (rafIdRef.current !== null) cancelAnimationFrame(rafIdRef.current);
      };
    }, []);

    const latestFrame = frameRef.current;
    const history = historyRef.current;
    const rpm = latestFrame ? smoothedRpmRef.current : 0;
    const speed = latestFrame?.speed_kph ?? 0;
    const tps = latestFrame?.tps ?? 0;
    const afr = latestFrame?.afr ?? 14.7;
    const mapKpa = latestFrame?.map_kpa ?? 0;
    const volts = latestFrame?.battery_volts ?? 0;
    const ect = latestFrame?.ect_c ?? 0;
    const iat = latestFrame?.iat_c ?? 0;
    const ignDeg = latestFrame?.ignition_advance_deg ?? 0;
    const pwMs = latestFrame?.injector_pulse_width_ms ?? 0;

    const gearText = formatGearLabel(latestFrame?.gear);
    const isShiftAlert = rpm >= CLUSTER_REDLINE_RPM;
    const rpmPercent = Math.min(100, Math.max(0, (rpm / CLUSTER_MAX_RPM) * 100));
    const tpsPercent = Math.min(100, Math.max(0, tps));
    const mapPercent = Math.min(100, Math.max(0, (mapKpa / 250) * 100));
    const afrMarkerPct = computeAfrMarkerPercent(afr);
    const afrStatus = latestFrame ? classifyAfr(afr) : null;
    const leftFlankActive = computeFlankArcPath(tpsPercent, 'left');
    const rightFlankActive = computeFlankArcPath(mapPercent, 'right');
    const isLowVoltage = Boolean(latestFrame && volts < 11.8);
    const isOverheating = Boolean(latestFrame && ect >= 105);
    const isBoost = Boolean(latestFrame && mapKpa > 105);
    const peakRpm = peakRpmRef.current;
    const initSpark = buildSparklinePoints(history);

    const annunciators = [
      {
        label: 'CEL (MIL)',
        active: Boolean(latestFrame?.status_flags.check_engine_light),
        tone: 'warn' as const,
        Icon: AlertTriangle,
      },
      {
        label: 'LIMP MODE',
        active: Boolean(latestFrame?.status_flags.limp_mode),
        tone: 'warn' as const,
        Icon: ShieldAlert,
      },
      {
        label: 'LOW VOLT',
        active: Boolean(latestFrame?.status_flags.low_voltage || isLowVoltage),
        tone: 'danger' as const,
        Icon: BatteryWarning,
      },
      {
        label: 'OVERHEAT',
        active: Boolean(latestFrame?.status_flags.overheating || isOverheating),
        tone: 'danger' as const,
        Icon: Flame,
      },
      {
        label: 'STALE',
        active: Boolean(latestFrame?.status_flags.stale_sample),
        tone: 'warn' as const,
        Icon: Clock,
      },
      {
        label: 'COMM FAULT',
        active: Boolean(latestFrame?.status_flags.communication_fault),
        tone: 'danger' as const,
        Icon: WifiOff,
      },
    ];

    const renderHeroGauge = () => (
      <div
        data-testid="supercar-hero-gauge"
        className="relative flex flex-col items-center justify-between rounded-lg border border-kiviBorder/70 bg-kiviSurface px-3 py-2.5"
      >
        {/* Top Instrument Mode & Shift Alert Row */}
        <div className="flex w-full items-center justify-between gap-2 pb-2">
          <div className="flex items-center gap-1.5 min-w-0">
            <Gauge className="h-3.5 w-3.5 shrink-0 text-kiviAccent" />
            <span className="truncate text-[10px] font-semibold uppercase tracking-widest text-kiviSecondary">
              Engine Speed (RPM)
            </span>
          </div>

          <div className="flex shrink-0 items-center gap-1.5">
            <span
              ref={shiftAlertRef}
              aria-hidden={!isShiftAlert}
              className={isShiftAlert ? SHIFT_PILL_ON : SHIFT_PILL_OFF}
            >
              <Zap className="h-2.5 w-2.5 shrink-0" />
              <span>SHIFT</span>
            </span>
            <div
              role="group"
              aria-label="Cluster display mode"
              className="flex rounded border border-kiviBorder bg-kiviBg p-0.5 text-[9px] font-semibold"
            >
              <button
                type="button"
                onClick={() => setMode('cluster')}
                className={`rounded px-1.5 py-0.5 transition-colors ${
                  mode === 'cluster'
                    ? 'bg-kiviAccent text-kiviAccentFg'
                    : 'text-kiviMuted hover:text-kiviInk'
                }`}
              >
                ARC
              </button>
              <button
                type="button"
                onClick={() => setMode('track')}
                className={`rounded px-1.5 py-0.5 transition-colors ${
                  mode === 'track'
                    ? 'bg-kiviAccent text-kiviAccentFg'
                    : 'text-kiviMuted hover:text-kiviInk'
                }`}
              >
                TRACK
              </button>
            </div>
          </div>
        </div>

        {/* BMW M / Ferrari Sequential LED Shift Light Bar */}
        <div
          data-testid="shift-light-bar"
          aria-label="Sequential shift light indicator"
          className="mb-2 grid w-full grid-cols-16 gap-1 px-1"
          style={{ gridTemplateColumns: `repeat(${STATIC_SHIFT_LIGHTS.length}, minmax(0, 1fr))` }}
        >
          {STATIC_SHIFT_LIGHTS.map((led, idx) => {
            const ledActive = rpm >= led.thresholdRpm && rpm > 0;
            return (
              <div
                key={led.index}
                ref={(el) => {
                  shiftLedRefs.current[idx] = el;
                }}
                title={`${led.thresholdRpm} RPM`}
                className={`h-2 -skew-x-12 rounded-[2px] border transition-colors ${
                  ledActive
                    ? `${SHIFT_LED_ACTIVE[led.zone]} ${isShiftAlert && led.zone === 'danger' ? 'animate-pulse' : ''}`
                    : 'border-kiviBorder/60 bg-kiviElevated/70'
                }`}
              />
            );
          })}
        </div>

        {mode === 'cluster' ? (
          <div className="relative w-full max-w-[360px]">
            <svg
              viewBox="0 0 360 226"
              className="w-full h-auto select-none"
              aria-label="Digital tachometer arc gauge"
            >
              {/* Open structural bezel horseshoe (-215°..+35°), zero bottom bleed */}
              <path d={OUTER_BEZEL_ARC_PATH} fill="var(--kivi-border)" fillOpacity="0.6" />

              {/* Mirrored Flank Wings: TPS (Left) & MAP Boost (Right) */}
              <path d={LEFT_FLANK_TRACK} fill="var(--kivi-elevated)" fillOpacity="0.9" />
              <path
                ref={arcLeftFlankRef}
                d={leftFlankActive || undefined}
                fill="var(--kivi-accent)"
                style={{ display: leftFlankActive ? undefined : 'none' }}
              />

              <path d={RIGHT_FLANK_TRACK} fill="var(--kivi-elevated)" fillOpacity="0.9" />
              <path
                ref={arcRightFlankRef}
                d={rightFlankActive || undefined}
                fill={isBoost ? 'var(--kivi-warn)' : 'var(--kivi-ok)'}
                style={{ display: rightFlankActive ? undefined : 'none' }}
              />

              <text
                x="46"
                y="196"
                textAnchor="middle"
                fill="var(--kivi-muted)"
                fontSize="8.5"
                fontWeight="600"
              >
                TPS
              </text>
              <text
                x="314"
                y="196"
                textAnchor="middle"
                fill="var(--kivi-muted)"
                fontSize="8.5"
                fontWeight="600"
              >
                MAP
              </text>

              {/* 36 Angular Rev Segments */}
              {STATIC_TACH_SEGMENTS.map((seg, idx) => {
                const segActive = rpm > (idx / STATIC_TACH_SEGMENTS.length) * CLUSTER_MAX_RPM && rpm > 0;
                return (
                  <path
                    key={seg.index}
                    ref={(el) => {
                      arcSegRefs.current[idx] = el;
                    }}
                    d={seg.path}
                    fill={segActive ? ZONE_TOKEN_COLOR[seg.zone] : 'var(--kivi-elevated)'}
                    fillOpacity={segActive ? 0.96 : seg.zone === 'danger' ? 0.45 : 0.72}
                  />
                );
              })}

              {/* Numbered RPM Scale */}
              {TACH_SCALE_LABELS.map((tick) => (
                <text
                  key={tick.rpmThousands}
                  x={tick.x}
                  y={tick.y + 3}
                  textAnchor="middle"
                  fill={tick.isRedline ? 'var(--kivi-danger)' : 'var(--kivi-muted)'}
                  fontSize="10"
                  fontWeight={tick.isRedline ? '700' : '600'}
                >
                  {tick.rpmThousands}
                </text>
              ))}

              {/* Center Telemetry Hub */}
              <text
                x="180"
                y="102"
                textAnchor="middle"
                fill="var(--kivi-muted)"
                fontSize="8.5"
                letterSpacing="1.6"
              >
                x1000 RPM
              </text>
              <text
                ref={arcRpmTextRef}
                x="180"
                y="131"
                textAnchor="middle"
                fill={isShiftAlert ? 'var(--kivi-danger)' : 'var(--kivi-ink)'}
                fontSize="30"
                fontWeight="700"
                style={{ fontVariantNumeric: 'tabular-nums' }}
              >
                {Math.round(rpm).toLocaleString()}
              </text>

              {/* Lower-Center Gear Core Box + Lower Cockpit Speed & Throttle Pods */}
              <polygon
                points="154,145 206,145 213,158 206,186 154,186 147,158"
                fill="var(--kivi-bg)"
                stroke="var(--kivi-accent)"
                strokeOpacity="0.65"
                strokeWidth="1.25"
              />
              <text
                x="180"
                y="156"
                textAnchor="middle"
                fill="var(--kivi-muted)"
                fontSize="7.5"
                letterSpacing="1.2"
              >
                GEAR
              </text>
              <text
                ref={arcGearTextRef}
                x="180"
                y="179"
                textAnchor="middle"
                fill="var(--kivi-accent)"
                fontSize="20"
                fontWeight="700"
                style={{ fontVariantNumeric: 'tabular-nums' }}
              >
                {gearText}
              </text>

              <rect
                x="88"
                y="193"
                width="66"
                height="28"
                rx="5"
                fill="var(--kivi-bg)"
                stroke="var(--kivi-border)"
                strokeOpacity="0.8"
                strokeWidth="1"
              />
              <text
                x="121"
                y="203"
                textAnchor="middle"
                fill="var(--kivi-muted)"
                fontSize="7"
                letterSpacing="1"
              >
                KM/H
              </text>
              <text
                ref={arcSpeedTextRef}
                x="121"
                y="216"
                textAnchor="middle"
                fill="var(--kivi-ink)"
                fontSize="12.5"
                fontWeight="700"
                style={{ fontVariantNumeric: 'tabular-nums' }}
              >
                {latestFrame ? Math.round(speed) : '--'}
              </text>

              <rect
                x="206"
                y="193"
                width="66"
                height="28"
                rx="5"
                fill="var(--kivi-bg)"
                stroke="var(--kivi-border)"
                strokeOpacity="0.8"
                strokeWidth="1"
              />
              <text
                x="239"
                y="203"
                textAnchor="middle"
                fill="var(--kivi-muted)"
                fontSize="7"
                letterSpacing="1"
              >
                THROTTLE
              </text>
              <text
                ref={arcTpsTextRef}
                x="239"
                y="216"
                textAnchor="middle"
                fill="var(--kivi-ink)"
                fontSize="12.5"
                fontWeight="700"
                style={{ fontVariantNumeric: 'tabular-nums' }}
              >
                {latestFrame ? `${tps.toFixed(0)}%` : '--'}
              </text>
            </svg>
          </div>
        ) : (
          /* TRACK LINEAR MODE (BMW M HUD / Corsa Strip) */
          <div className="flex min-h-[156px] w-full flex-col justify-between gap-2.5 py-1">
            <div className="flex min-w-0 items-center justify-between gap-2">
              <div className="min-w-0">
                <div className="truncate text-[10px] uppercase tracking-widest text-kiviMuted">
                  Track Tachometer
                </div>
                <div className="flex items-baseline gap-1.5">
                  <span
                    ref={trackRpmTextRef}
                    className={`inline-block min-w-[6ch] whitespace-nowrap font-bold tabular-nums ${
                      isCompact ? 'text-2xl' : 'text-3xl'
                    } ${isShiftAlert ? 'text-kiviRed' : 'text-kiviInk'}`}
                  >
                    {Math.round(rpm).toLocaleString()}
                  </span>
                  <span className="shrink-0 text-xs text-kiviMuted">RPM</span>
                </div>
              </div>

              <div className="flex shrink-0 items-center gap-2">
                <div className="w-[58px] shrink-0 whitespace-nowrap rounded border border-kiviBorder bg-kiviBg px-2 py-1 text-center tabular-nums">
                  <div className="text-[9px] text-kiviMuted">KM/H</div>
                  <div ref={trackSpeedTextRef} className="text-base font-bold tabular-nums text-kiviInk">
                    {latestFrame ? Math.round(speed) : '--'}
                  </div>
                </div>
                <div className="w-[50px] shrink-0 whitespace-nowrap rounded border border-kiviAccent/50 bg-kiviAccent/10 px-2 py-1 text-center tabular-nums">
                  <div className="text-[9px] text-kiviAccent">GEAR</div>
                  <div ref={trackGearTextRef} className="text-base font-bold tabular-nums text-kiviAccent">
                    {gearText}
                  </div>
                </div>
              </div>
            </div>

            <div
              className="grid grid-cols-24 gap-0.5 rounded border border-kiviBorder bg-kiviBg p-1"
              style={{ gridTemplateColumns: 'repeat(24, minmax(0, 1fr))' }}
            >
              {Array.from({ length: 24 }, (_, idx) => {
                const frac = (idx + 1) / 24;
                const active = rpmPercent >= (idx / 24) * 100 && rpm > 0;
                const isRed = frac >= CLUSTER_REDLINE_RPM / CLUSTER_MAX_RPM;
                const isWarn = !isRed && frac >= 0.7;
                const bg = active
                  ? isRed
                    ? 'bg-kiviRed'
                    : isWarn
                      ? 'bg-kiviWarn'
                      : 'bg-kiviAccent'
                  : 'bg-kiviElevated';
                return (
                  <div
                    key={idx}
                    ref={(el) => {
                      trackBarRefs.current[idx] = el;
                    }}
                    className={`h-5 rounded-[1px] ${bg}`}
                  />
                );
              })}
            </div>
            <div className="flex justify-between text-[9px] text-kiviMuted tabular-nums">
              <span>0</span>
              <span>3,000</span>
              <span>6,000</span>
              <span>9,000</span>
              <span className="font-bold text-kiviRed">10,000+</span>
              <span>12,000</span>
            </div>
          </div>
        )}
      </div>
    );

    const renderLeftWingPods = () => (
      <div className={isWideCockpit ? 'grid h-full grid-rows-3 gap-2' : 'flex flex-col gap-2'}>
        <div
          data-testid="telemetry-card-tps"
          className="flex min-h-[68px] flex-col justify-between rounded-lg border border-kiviBorder bg-kiviSurface p-2.5"
        >
          <div className="flex items-center justify-between gap-2 text-[11px]">
            <span className="flex min-w-0 items-center gap-1.5 text-kiviMuted">
              <Activity className="h-3.5 w-3.5 shrink-0 text-kiviAccent" />
              <span className="truncate whitespace-nowrap">Throttle (TPS)</span>
            </span>
            <span
              ref={tpsValRef}
              className="w-[46px] shrink-0 text-right font-bold tabular-nums whitespace-nowrap text-kiviInk"
            >
              {latestFrame ? `${tps.toFixed(1)}%` : '--'}
            </span>
          </div>
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-kiviBg border border-kiviBorder/80">
            <div
              ref={tpsBarRef}
              className="h-full bg-kiviAccent transition-all duration-75"
              style={{ width: `${tpsPercent}%` }}
            />
          </div>
        </div>

        <div
          data-testid="telemetry-card-map"
          className="flex min-h-[68px] flex-col justify-between rounded-lg border border-kiviBorder bg-kiviSurface p-2.5"
        >
          <div className="flex h-4 items-center justify-between gap-2 text-[11px] text-kiviMuted">
            <span className="flex min-w-0 items-center gap-1.5">
              <Wind className="h-3.5 w-3.5 shrink-0 text-kiviAccent" />
              <span className="truncate whitespace-nowrap">MAP Pressure</span>
            </span>
            <span
              ref={mapBoostBadgeRef}
              aria-hidden={!isBoost}
              className={`${MAP_BOOST_BASE} ${
                isBoost ? 'opacity-100 bg-kiviWarn/15 text-kiviWarn' : 'pointer-events-none opacity-0 text-transparent'
              }`}
            >
              BOOST
            </span>
          </div>
          <div className="mt-1 flex items-baseline justify-between gap-2 whitespace-nowrap">
            <span ref={mapValRef} className="text-lg font-bold tabular-nums text-kiviInk">
              {latestFrame ? mapKpa.toFixed(1) : '--'}
            </span>
            <span className="shrink-0 text-[10px] text-kiviMuted">kPa</span>
          </div>
        </div>

        <div
          data-testid="telemetry-card-pw"
          className="flex min-h-[68px] flex-col justify-between rounded-lg border border-kiviBorder bg-kiviSurface p-2.5"
        >
          <span className="flex min-w-0 items-center gap-1.5 text-[11px] text-kiviMuted">
            <Droplets className="h-3.5 w-3.5 shrink-0 text-kiviAccent" />
            <span className="truncate whitespace-nowrap">Injector PW</span>
          </span>
          <div className="mt-1 flex items-baseline justify-between gap-2 whitespace-nowrap">
            <span ref={pwValRef} className="text-lg font-bold tabular-nums text-kiviInk">
              {latestFrame ? pwMs.toFixed(2) : '--'}
            </span>
            <span className="shrink-0 text-[10px] text-kiviMuted">ms</span>
          </div>
        </div>
      </div>
    );

    const renderRightWingPods = () => {
      const afrBadgeTone =
        afrStatus === 'rich'
          ? 'border-kiviAccent/40 bg-kiviAccent/10 text-kiviAccent'
          : afrStatus === 'lean'
            ? 'border-kiviRed/40 bg-kiviRed/10 text-kiviRed'
            : afrStatus === 'stoich'
              ? 'border-kiviGreen/40 bg-kiviGreen/10 text-kiviGreen'
              : 'border-kiviBorder bg-kiviBg text-kiviMuted';
      const afrBadgeText =
        afrStatus === 'rich'
          ? 'RICH'
          : afrStatus === 'lean'
            ? 'LEAN'
            : afrStatus === 'stoich'
              ? 'STOICH'
              : '--';

      return (
        <div className={isWideCockpit ? 'grid h-full grid-rows-3 gap-2' : 'flex flex-col gap-2'}>
          <div
            data-testid="telemetry-card-afr"
            className="flex min-h-[68px] flex-col justify-between rounded-lg border border-kiviBorder bg-kiviSurface p-2.5"
          >
            <div className="flex h-4 items-center justify-between gap-1.5 text-[11px]">
              <span className="flex min-w-0 items-center gap-1.5 text-kiviMuted">
                <Flame className="h-3.5 w-3.5 shrink-0 text-kiviWarn" />
                <span className="truncate whitespace-nowrap">Air/Fuel</span>
              </span>
              <div className="flex shrink-0 items-center gap-1">
                <span
                  ref={afrBadgeRef}
                  className={`inline-flex h-4 w-[46px] shrink-0 items-center justify-center rounded border px-1 text-[9px] font-bold leading-none whitespace-nowrap ${afrBadgeTone}`}
                >
                  {afrBadgeText}
                </span>
                <span
                  ref={afrValRef}
                  className="w-[40px] shrink-0 text-right font-bold tabular-nums whitespace-nowrap text-kiviInk"
                >
                  {latestFrame ? afr.toFixed(2) : '--'}
                </span>
              </div>
            </div>
            <div className="relative h-1.5 w-full rounded-full bg-kiviBg border border-kiviBorder/80">
              <div
                className="absolute top-0 bottom-0 left-[44%] w-[6%] rounded-full bg-kiviGreen/40"
                aria-hidden="true"
              />
              <div
                ref={afrMarkerRef}
                className="absolute -top-0.5 h-2.5 w-1.5 -translate-x-1/2 rounded-sm bg-kiviInk"
                style={{ left: `${afrMarkerPct}%`, display: latestFrame ? undefined : 'none' }}
              />
            </div>
            <div className="flex justify-between text-[9px] text-kiviMuted tabular-nums">
              <span>10.0</span>
              <span>14.7</span>
              <span>20.0</span>
            </div>
          </div>

          <div
            data-testid="telemetry-card-ign"
            className="flex min-h-[68px] flex-col justify-between rounded-lg border border-kiviBorder bg-kiviSurface p-2.5"
          >
            <span className="flex min-w-0 items-center gap-1.5 text-[11px] text-kiviMuted">
              <Zap className="h-3.5 w-3.5 shrink-0 text-kiviAccent" />
              <span className="truncate whitespace-nowrap">Ignition Adv</span>
            </span>
            <div className="mt-1 flex items-baseline justify-between gap-2 whitespace-nowrap">
              <span ref={ignValRef} className="text-lg font-bold tabular-nums text-kiviInk">
                {latestFrame ? ignDeg.toFixed(1) : '--'}
              </span>
              <span className="shrink-0 text-[10px] text-kiviMuted">deg BTDC</span>
            </div>
          </div>

          <div className="grid grid-cols-2 gap-2">
            <div
              ref={battCardRef}
              data-testid="telemetry-card-batt"
              className={`flex min-h-[54px] flex-col justify-between rounded-lg border p-2 ${
                isLowVoltage
                  ? 'border-kiviRed/50 bg-kiviRed/10 text-kiviRed'
                  : 'border-kiviBorder bg-kiviSurface text-kiviInk'
              }`}
            >
              <span className="flex items-center gap-1 text-[10px] text-kiviMuted">
                <BatteryCharging className="h-3 w-3 shrink-0 text-kiviGreen" />
                <span className="truncate whitespace-nowrap">BATT</span>
              </span>
              <div ref={battValRef} className="mt-0.5 text-sm font-bold tabular-nums whitespace-nowrap">
                {latestFrame ? `${volts.toFixed(2)}V` : '--'}
              </div>
            </div>

            <div
              ref={ectCardRef}
              data-testid="telemetry-card-ect"
              className={`flex min-h-[54px] flex-col justify-between rounded-lg border p-2 ${
                isOverheating
                  ? 'border-kiviRed/50 bg-kiviRed/10 text-kiviRed'
                  : 'border-kiviBorder bg-kiviSurface text-kiviInk'
              }`}
            >
              <span className="flex items-center gap-1 text-[10px] text-kiviMuted">
                <Thermometer className="h-3 w-3 shrink-0 text-kiviWarn" />
                <span className="truncate whitespace-nowrap">ECT</span>
              </span>
              <div ref={ectValRef} className="mt-0.5 text-sm font-bold tabular-nums whitespace-nowrap">
                {latestFrame ? `${ect.toFixed(1)}°C` : '--'}
              </div>
            </div>
          </div>
        </div>
      );
    };

    return (
      <div className="space-y-3 font-sans">
        {isWideCockpit ? (
          <div className="grid grid-cols-[216px_minmax(340px,1fr)_216px] items-stretch gap-3">
            {renderLeftWingPods()}
            {renderHeroGauge()}
            {renderRightWingPods()}
          </div>
        ) : (
          <div className="space-y-2.5">
            {renderHeroGauge()}
            <div
              className={`grid gap-2 ${
                isCompact
                  ? 'grid-cols-1'
                  : 'grid-cols-[repeat(auto-fit,minmax(160px,1fr))]'
              }`}
            >
              {renderLeftWingPods()}
              {renderRightWingPods()}
            </div>
          </div>
        )}

        {/* Secondary Thermal & Peak Summary Strip */}
        <div className="grid grid-cols-[repeat(auto-fit,minmax(150px,1fr))] gap-2">
          <div
            data-testid="telemetry-card-iat"
            className="flex min-h-[34px] items-center justify-between gap-2 rounded-lg border border-kiviBorder bg-kiviSurface px-2.5 py-1.5 text-[11px]"
          >
            <span className="flex min-w-0 items-center gap-1.5 text-kiviMuted">
              <Snowflake className="h-3.5 w-3.5 shrink-0 text-kiviAccent" />
              <span className="truncate whitespace-nowrap">Intake (IAT)</span>
            </span>
            <span
              ref={iatValRef}
              className="min-w-[54px] shrink-0 text-right font-bold tabular-nums whitespace-nowrap text-kiviInk"
            >
              {latestFrame ? `${iat.toFixed(1)}°C` : '--'}
            </span>
          </div>

          <div
            data-testid="telemetry-card-peak-rpm"
            className="flex min-h-[34px] items-center justify-between gap-2 rounded-lg border border-kiviBorder bg-kiviSurface px-2.5 py-1.5 text-[11px]"
          >
            <span className="flex min-w-0 items-center gap-1.5 text-kiviMuted">
              <Gauge className="h-3.5 w-3.5 shrink-0 text-kiviWarn" />
              <span className="truncate whitespace-nowrap">Peak RPM</span>
            </span>
            <span
              ref={peakRpmValRef}
              className="min-w-[54px] shrink-0 text-right font-bold tabular-nums whitespace-nowrap text-kiviInk"
            >
              {history.length > 0 || latestFrame ? Math.round(peakRpm).toLocaleString() : '--'}
            </span>
          </div>
        </div>

        {/* Diagnostic Status Annunciator (Icon + Text always paired) */}
        <div
          data-testid="telemetry-card-annunciator"
          className="rounded-lg border border-kiviBorder bg-kiviSurface/60 p-2.5"
        >
          <div className="mb-1.5 text-[10px] font-semibold uppercase tracking-wider text-kiviMuted">
            Diagnostic Status Annunciator
          </div>
          <div className="grid grid-cols-[repeat(auto-fit,minmax(102px,1fr))] gap-1.5 text-[10px]">
            {annunciators.map(({ label, active, tone, Icon }, idx) => (
              <div
                key={label}
                ref={(el) => {
                  annunciatorRefs.current[idx] = el;
                }}
                className={`flex h-7 items-center justify-center gap-1 whitespace-nowrap rounded border px-2 font-semibold transition-colors ${
                  active
                    ? tone === 'danger'
                      ? 'border-kiviRed/50 bg-kiviRed/15 text-kiviRed'
                      : 'border-kiviWarn/50 bg-kiviWarn/15 text-kiviWarn'
                    : 'border-kiviBorder/50 bg-kiviBg text-kiviMuted'
                }`}
              >
                <Icon className="h-3 w-3 shrink-0" />
                <span className="truncate whitespace-nowrap">{label}</span>
              </div>
            ))}
          </div>
        </div>

        {/* Oscilloscope Live Trend Buffer */}
        <div
          data-testid="telemetry-card-trend-buffer"
          className="rounded-lg border border-kiviBorder bg-kiviSurface/80 p-2.5 space-y-1.5"
        >
          <div className="flex items-center justify-between gap-2 text-[11px]">
            <span className="truncate font-medium text-kiviSecondary">
              Live Trend Buffer (Last 100 Frames)
            </span>
            <div className="flex shrink-0 items-center gap-2.5 text-[10px]">
              <span className="flex items-center gap-1 whitespace-nowrap text-kiviAccent">
                <span className="inline-block h-1.5 w-1.5 shrink-0 rounded-full bg-kiviAccent" />
                RPM
              </span>
              <span className="flex items-center gap-1 whitespace-nowrap text-kiviGreen">
                <span className="inline-block h-1.5 w-1.5 shrink-0 rounded-full bg-kiviGreen" />
                AFR
              </span>
              <span
                ref={trendDepthRef}
                className="w-[80px] shrink-0 text-right tabular-nums whitespace-nowrap text-kiviMuted"
              >
                Depth: {history.length}/100
              </span>
            </div>
          </div>

          <div className="relative h-14 w-full overflow-hidden rounded border border-kiviBorder/80 bg-kiviBg">
            <svg className="h-full w-full" viewBox="0 0 480 44" preserveAspectRatio="none">
              <defs>
                <linearGradient id={scopeGradId} x1="0" y1="0" x2="0" y2="1">
                  <stop offset="0%" stopColor="var(--kivi-accent)" stopOpacity="0.28" />
                  <stop offset="100%" stopColor="var(--kivi-accent)" stopOpacity="0.02" />
                </linearGradient>
              </defs>
              <line
                x1="0"
                y1="22"
                x2="480"
                y2="22"
                stroke="var(--kivi-border)"
                strokeDasharray="3 3"
                strokeWidth="0.6"
              />
              <text
                ref={trendAwaitTextRef}
                x="240"
                y="26"
                textAnchor="middle"
                fill="var(--kivi-muted)"
                fontSize="10"
                style={{ display: initSpark.rpm ? 'none' : undefined }}
              >
                Awaiting telemetry stream...
              </text>
              <polygon
                ref={trendAreaPolyRef}
                fill={`url(#${scopeGradId})`}
                points={initSpark.area}
                style={{ display: initSpark.area ? undefined : 'none' }}
              />
              <polyline
                ref={trendRpmPolyRef}
                fill="none"
                stroke="var(--kivi-accent)"
                strokeWidth="1.6"
                strokeLinecap="round"
                strokeLinejoin="round"
                points={initSpark.rpm}
                style={{ display: initSpark.rpm ? undefined : 'none' }}
              />
              <polyline
                ref={trendAfrPolyRef}
                fill="none"
                stroke="var(--kivi-ok)"
                strokeWidth="1.1"
                strokeDasharray="2.5 2.5"
                points={initSpark.afr}
                style={{ display: initSpark.afr ? undefined : 'none' }}
              />
            </svg>
          </div>
        </div>
      </div>
    );
  }
);
SupercarCluster.displayName = 'SupercarCluster';
