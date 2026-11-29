import type { SessionMetadata, TelemetryFrame } from '../../types/telemetry.ts';
import { flagsFromHex, flagsToHex } from './datalogCsv.ts';

function escapeXml(value: string): string {
  return value
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/[\r\n]+/g, ' ');
}

function unescapeXml(value: string): string {
  return value
    .replace(/&quot;/g, '"')
    .replace(/&gt;/g, '>')
    .replace(/&lt;/g, '<')
    .replace(/&amp;/g, '&');
}

function readTagText(xml: string, tag: string): string | null {
  const open = `<${tag}>`;
  const close = `</${tag}>`;
  const start = xml.indexOf(open);
  if (start === -1) return null;
  const end = xml.indexOf(close, start + open.length);
  if (end === -1) return null;
  return unescapeXml(xml.slice(start + open.length, end).trim());
}

function parseXmlAttrs(raw: string): Record<string, string> {
  const attrs: Record<string, string> = {};
  const attrPattern = /([a-zA-Z_][a-zA-Z0-9_-]*)\s*=\s*"([^"]*)"/g;
  let match: RegExpExecArray | null = attrPattern.exec(raw);
  while (match !== null) {
    attrs[match[1].toLowerCase()] = unescapeXml(match[2]);
    match = attrPattern.exec(raw);
  }
  return attrs;
}

function parseFinite(raw: string | undefined, name: string, row: number): number {
  if (raw === undefined) {
    throw new Error(`XDL frame ${row} missing attribute '${name}'`);
  }
  const n = Number(raw);
  if (!Number.isFinite(n)) {
    throw new Error(`XDL frame ${row} invalid number for '${name}': ${raw}`);
  }
  return n;
}

export function serializeDatalogSessionToXdl(session: {
  metadata: SessionMetadata;
  frames: TelemetryFrame[];
}): string {
  const m = session.metadata;
  const lines: string[] = [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<XDLFORMAT version="1.0">',
    '  <XDLHEADER>',
    `    <session_id>${escapeXml(m.session_id)}</session_id>`,
    `    <started_at>${escapeXml(m.started_at_iso)}</started_at>`,
  ];
  if (m.ended_at_iso) {
    lines.push(`    <ended_at>${escapeXml(m.ended_at_iso)}</ended_at>`);
  }
  lines.push(`    <sample_rate_hz>${m.sample_rate_hz.toFixed(2)}</sample_rate_hz>`);
  lines.push(`    <notes>${escapeXml(m.notes)}</notes>`);
  if (m.ecu_identity) {
    const e = m.ecu_identity;
    lines.push(
      `    <ECU id="${escapeXml(e.ecu_id)}" vin="${escapeXml(e.vin ?? '')}" sw="${escapeXml(
        e.software_version
      )}" hw="${escapeXml(e.hardware_version)}" proto="${escapeXml(
        e.protocol_name
      )}" simulated="${String(e.is_simulated)}" />`
    );
  }
  lines.push('  </XDLHEADER>', '  <FRAMES>');
  for (const f of session.frames) {
    lines.push(
      `    <FRAME ts="${f.timestamp_ms}" seq="${f.sequence}" rpm="${f.rpm.toFixed(2)}" tps="${f.tps.toFixed(
        2
      )}" map="${f.map_kpa.toFixed(2)}" ect="${f.ect_c.toFixed(2)}" iat="${f.iat_c.toFixed(
        2
      )}" vbatt="${f.battery_volts.toFixed(3)}" ign="${f.ignition_advance_deg.toFixed(
        2
      )}" pw="${f.injector_pulse_width_ms.toFixed(3)}" afr="${f.afr.toFixed(3)}" spd="${f.speed_kph.toFixed(
        2
      )}" gear="${f.gear}" flags="${flagsToHex(f.status_flags)}" />`
    );
  }
  lines.push('  </FRAMES>', '</XDLFORMAT>');
  return lines.join('\n') + '\n';
}

export function parseDatalogSessionFromXdl(xdl: string): {
  metadata: SessionMetadata;
  frames: TelemetryFrame[];
} {
  if (!xdl.includes('<XDLFORMAT')) {
    throw new Error('Unsupported XDL document: missing <XDLFORMAT> root element');
  }

  const frames: TelemetryFrame[] = [];
  const frameTagRegex = /<FRAME\s+([^>]*?)\/>/g;
  let match: RegExpExecArray | null = frameTagRegex.exec(xdl);
  while (match !== null) {
    const row = frames.length + 1;
    const a = parseXmlAttrs(match[1]);
    frames.push({
      timestamp_ms: parseFinite(a.ts, 'ts', row),
      sequence: parseFinite(a.seq, 'seq', row),
      is_simulated: false,
      rpm: parseFinite(a.rpm, 'rpm', row),
      tps: parseFinite(a.tps, 'tps', row),
      map_kpa: parseFinite(a.map, 'map', row),
      ect_c: parseFinite(a.ect, 'ect', row),
      iat_c: parseFinite(a.iat, 'iat', row),
      battery_volts: parseFinite(a.vbatt, 'vbatt', row),
      ignition_advance_deg: parseFinite(a.ign, 'ign', row),
      injector_pulse_width_ms: parseFinite(a.pw, 'pw', row),
      afr: parseFinite(a.afr, 'afr', row),
      speed_kph: parseFinite(a.spd, 'spd', row),
      gear: parseFinite(a.gear, 'gear', row),
      status_flags: flagsFromHex(a.flags ?? '0x00'),
    });
    match = frameTagRegex.exec(xdl);
  }

  let ecuIdentity: SessionMetadata['ecu_identity'] = null;
  const ecuMatch = /<ECU\s+([^>]*?)\/>/.exec(xdl);
  if (ecuMatch) {
    const a = parseXmlAttrs(ecuMatch[1]);
    ecuIdentity = {
      ecu_id: a.id ?? '',
      vin: a.vin ? a.vin : null,
      software_version: a.sw ?? '',
      hardware_version: a.hw ?? '',
      protocol_name: a.proto ?? '',
      is_simulated: a.simulated === 'true',
    };
  }

  const rateRaw = Number(readTagText(xdl, 'sample_rate_hz') ?? '20');
  const metadata: SessionMetadata = {
    session_id: readTagText(xdl, 'session_id') ?? `ses-${Date.now()}`,
    schema_version: 1,
    started_at_iso: readTagText(xdl, 'started_at') ?? new Date().toISOString(),
    ended_at_iso: readTagText(xdl, 'ended_at'),
    ecu_identity: ecuIdentity,
    sample_rate_hz: Number.isFinite(rateRaw) && rateRaw > 0 ? rateRaw : 20.0,
    total_samples_recorded: frames.length,
    dropped_samples_count: 0,
    notes: readTagText(xdl, 'notes') ?? '',
  };

  return { metadata, frames };
}
