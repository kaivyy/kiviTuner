import type {
  BinaryHashes,
  MapDef,
  SyncGroupDef,
  ValueLookupTableDef,
  XdfHeaderMeta,
} from '../types/kivi.ts';
import { isAxisRomWithinBounds, resolveDisplayAxisLabels } from './matrixRom.ts';
import { effectiveAxisProvenance } from './xdf/xdfHelpers.ts';

export function downloadTextFile(
  content: string,
  filename: string,
  mime = 'text/plain;charset=utf-8'
): void {
  const blob = new Blob([content], { type: mime });
  downloadBlob(blob, filename);
}

export function downloadBlob(blob: Blob, filename: string): void {
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = filename;
  link.click();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}

export async function saveRomBytesToDisk(
  bytes: Uint8Array,
  suggestedName: string,
  forcePicker = false
): Promise<{ saved: boolean; filename: string; usedPicker: boolean }> {
  const win = window as unknown as {
    showSaveFilePicker?: (opts: {
      suggestedName: string;
      types: Array<{ description: string; accept: Record<string, string[]> }>;
    }) => Promise<{
      name?: string;
      createWritable: () => Promise<{ write: (data: Blob) => Promise<void>; close: () => Promise<void> }>;
    }>;
  };
  const bufferCopy = new Uint8Array(bytes.byteLength);
  bufferCopy.set(bytes);
  const blob = new Blob([bufferCopy], { type: 'application/octet-stream' });

  if (forcePicker && typeof win.showSaveFilePicker === 'function') {
    try {
      const handle = await win.showSaveFilePicker({
        suggestedName,
        types: [
          {
            description: 'ECU Binary Image',
            accept: { 'application/octet-stream': ['.bin', '.rom', '.ori', '.mod'] },
          },
        ],
      });
      const writable = await handle.createWritable();
      await writable.write(blob);
      await writable.close();
      return { saved: true, filename: handle.name || suggestedName, usedPicker: true };
    } catch (err) {
      if ((err as { name?: string })?.name === 'AbortError') {
        return { saved: false, filename: suggestedName, usedPicker: true };
      }
    }
  }

  downloadBlob(blob, suggestedName);
  return { saved: true, filename: suggestedName, usedPicker: false };
}

function escapeCsvCell(val: string | number): string {
  const s = String(val);
  return /[",\r\n]/.test(s) ? `"${s.replace(/"/g, '""')}"` : s;
}

export function serializeMapToCsv(
  map: MapDef,
  matrix: number[][],
  baseMatrix?: number[][] | null,
  romLength?: number
): string {
  const decimals = map.scaling.decimals ?? 2;
  const { xLabels, yLabels, xAxisName, yAxisName } = resolveDisplayAxisLabels(map, romLength);
  const lines: string[] = [];

  lines.push(`# Map,${escapeCsvCell(map.name)},Address,0x${map.address.toString(16).toUpperCase()},Unit,${escapeCsvCell(map.scaling.unit || 'raw')}`);
  lines.push(
    [escapeCsvCell(`${yAxisName} \\ ${xAxisName}`), ...xLabels.map(escapeCsvCell)].join(
      ','
    )
  );
  matrix.forEach((row, r) => {
    const yVal = yLabels[r] ?? r;
    const cells = row.map((v) => v.toFixed(decimals));
    lines.push([escapeCsvCell(yVal), ...cells].join(','));
  });

  if (baseMatrix && baseMatrix.length === matrix.length) {
    lines.push('');
    lines.push('# Stock Deltas (Live - Stock)');
    matrix.forEach((row, r) => {
      const yVal = yLabels[r] ?? r;
      const deltas = row.map((v, c) => (v - (baseMatrix[r]?.[c] ?? v)).toFixed(decimals));
      lines.push([escapeCsvCell(yVal), ...deltas].join(','));
    });
  }
  return lines.join('\r\n');
}

export function buildCalibrationReportMarkdown(opts: {
  romLabel: string;
  romSize: number;
  hashes: BinaryHashes | null;
  checksumStatus: 'valid' | 'invalid' | null;
  checksumAlgorithmName: string | null;
  maps: MapDef[];
  selectedMap?: MapDef;
  activeMatrix?: number[][] | null;
  baseMatrix?: number[][] | null;
}): string {
  const lines: string[] = [
    `# kiviTuner Calibration Report`,
    ``,
    `- Generated: ${new Date().toISOString()}`,
    `- Active ROM: ${opts.romLabel}`,
    `- ROM Size: ${opts.romSize.toLocaleString()} bytes`,
    `- SHA-256: ${opts.hashes?.sha256 ?? 'unavailable'}`,
    `- MD5: ${opts.hashes?.md5 ?? 'unavailable'}`,
    `- Checksum: ${opts.checksumStatus ?? 'unverified'} (${opts.checksumAlgorithmName ?? 'auto'})`,
    `- Loaded Maps: ${opts.maps.length}`,
    ``,
    `## Defined Calibration Tables`,
    ``,
    `| Name | Category | Address | Dims | DType | Endian | Equation |`,
    `|---|---|---|---|---|---|---|`,
    ...opts.maps.map(
      (m) =>
        `| ${m.name} | ${m.category} | 0x${m.address.toString(16).toUpperCase()} | ${m.rows}x${m.cols} | ${m.dtype} | ${m.endian} | \`${m.scaling.equation}\` |`
    ),
  ];

  if (opts.selectedMap && opts.activeMatrix && opts.baseMatrix) {
    const changed: string[] = [];
    const decimals = opts.selectedMap.scaling.decimals ?? 2;
    opts.activeMatrix.forEach((row, r) => {
      row.forEach((v, c) => {
        const base = opts.baseMatrix?.[r]?.[c];
        if (base !== undefined && Math.abs(v - base) > 1e-6) {
          changed.push(`- (${r}, ${c}): ${base.toFixed(decimals)} -> ${v.toFixed(decimals)}`);
        }
      });
    });
    lines.push('', `## Active Map Deltas (${opts.selectedMap.name})`, '');
    lines.push(changed.length > 0 ? changed.join('\n') : 'No modified cells vs stock.');
  }

  return lines.join('\n');
}

function escapeXml(value: string): string {
  return value
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

export function extractKiviJsonMaps(parsed: unknown): MapDef[] {
  if (Array.isArray(parsed)) {
    return parsed as MapDef[];
  }
  if (!parsed || typeof parsed !== 'object') {
    return [];
  }
  const obj = parsed as { workspace_maps?: unknown; maps?: unknown };
  if (Array.isArray(obj.workspace_maps) && obj.workspace_maps.length > 0) {
    return obj.workspace_maps as MapDef[];
  }
  if (Array.isArray(obj.maps)) {
    const first = obj.maps[0] as { map_def?: unknown } | undefined;
    if (first && typeof first === 'object' && 'map_def' in first && first.map_def) {
      return obj.maps
        .map((entry) =>
          entry && typeof entry === 'object' && 'map_def' in entry
            ? ((entry as { map_def?: MapDef }).map_def ?? null)
            : null
        )
        .filter((m): m is MapDef => m !== null);
    }
    return obj.maps as MapDef[];
  }
  return [];
}

export function exportDefinitions(
  maps: MapDef[],
  format: 'xdf' | 'json' | 'ini' | 'kp' | 'xml',
  romSize = 0,
  xdfMeta?: {
    header?: XdfHeaderMeta;
    lookupTables?: ValueLookupTableDef[];
    syncGroups?: SyncGroupDef[];
  }
): { content: string; filename: string; mime: string } {
  if (format === 'json') {
    return {
      content: JSON.stringify(
        {
          format_id: 'kivi_native_definition',
          schemaVersion: 2,
          version: 2,
          maps,
        },
        null,
        2
      ),
      filename: 'definitions.kivi.json',
      mime: 'application/json',
    };
  }

  if (format === 'xml') {
    const lines = [
      '<roms>',
      '  <rom>',
      '    <romid>',
      '      <xmlid>KIVITUNER_ROM</xmlid>',
      '    </romid>',
    ];
    for (const m of maps) {
      const kind = m.rows > 1 && m.cols > 1 ? '3D' : m.rows <= 1 && m.cols <= 1 ? '1D' : '2D';
      const end = m.endian === 'little' ? 'little' : 'big';
      const storage =
        m.dtype === 'f32'
          ? 'float'
          : `${m.dtype.startsWith('i') ? '' : 'u'}int${m.dtype.slice(1)}`;
      lines.push(
        `    <table name="${escapeXml(m.name)}" category="${escapeXml(m.category)}" type="${kind}" storageaddress="0x${m.address.toString(16).toUpperCase()}" storagetype="${storage}" endian="${end}" sizex="${m.cols}" sizey="${m.rows}">`
      );
      lines.push(
        `      <scaling units="${escapeXml(m.scaling.unit || '')}" expression="${escapeXml(m.scaling.equation || 'X')}" format="%.${m.scaling.decimals ?? 2}f" />`
      );
      lines.push('    </table>');
    }
    lines.push('  </rom>', '</roms>');
    return {
      content: lines.join('\n'),
      filename: 'kivituner_ecu.xml',
      mime: 'application/xml;charset=utf-8',
    };
  }

  if (format === 'ini') {
    const lines = [
      '; Exported by kiviTuner',
      '[Constants]',
      ...maps.map((m) => {
        const typeToken =
          m.dtype === 'f32'
            ? 'F32'
            : m.dtype === 'u32'
              ? 'U32'
              : m.dtype === 'i32'
                ? 'S32'
                : m.dtype === 'i16'
                  ? 'S16'
                  : m.dtype === 'u16'
                    ? 'U16'
                    : m.dtype === 'i8'
                      ? 'S08'
                      : 'U08';
        const safeName = m.name.replace(/[^A-Za-z0-9_]/g, '_');
        return `  ${safeName} = array, ${typeToken}, ${m.address}, [${m.rows}x${m.cols}], "${m.scaling.unit || ''}", 1.0, 0.0, 0, 65535, ${m.scaling.decimals ?? 1}`;
      }),
    ];
    return {
      content: lines.join('\n'),
      filename: 'kivituner_export.ini',
      mime: 'text/plain;charset=utf-8',
    };
  }

  if (format === 'kp') {
    const header = 'Name;Category;Address;Rows;Cols;Bits;Signed;Float;LSBFirst;Factor;Offset;Unit';
    const rows = maps.map((m) => {
      const bits = m.dtype === 'u8' || m.dtype === 'i8' ? 8 : m.dtype === 'u16' || m.dtype === 'i16' ? 16 : 32;
      const isSigned = m.dtype.startsWith('i') ? 1 : 0;
      const isFloat = m.dtype === 'f32' ? 1 : 0;
      const lsb = m.endian === 'little' ? 1 : 0;
      return `${m.name.replace(/;/g, ',')};${m.category.replace(/;/g, ',')};0x${m.address.toString(16).toUpperCase()};${m.rows};${m.cols};${bits};${isSigned};${isFloat};${lsb};1;0;${m.scaling.unit || ''}`;
    });
    return {
      content: [header, ...rows].join('\r\n'),
      filename: 'kivituner_maps.csv',
      mime: 'text/csv;charset=utf-8',
    };
  }

  const xdfTypeFlags = (dtype: MapDef['dtype'], endian: MapDef['endian'], colMajor = false) =>
    (dtype.startsWith('i') ? 0x01 : 0) |
    (endian === 'little' ? 0x02 : 0) |
    (colMajor ? 0x04 : 0) |
    (dtype === 'f32' ? 0x10000 : 0);

  const xdfBitSize = (dtype: MapDef['dtype']) =>
    dtype === 'u8' || dtype === 'i8' ? 8 : dtype === 'u16' || dtype === 'i16' ? 16 : 32;

  const categories: string[] = [];
  const getCatMemIdx = (cat: string) => {
    const clean = cat.trim() || 'Other';
    let idx = categories.indexOf(clean);
    if (idx < 0) {
      idx = categories.length;
      categories.push(clean);
    }
    return idx + 1;
  };
  maps.forEach((m) => getCatMemIdx(m.category));

  const formatMathXml = (
    indent: string,
    equation: string,
    mathVars?: MapDef['math_vars']
  ): string[] => {
    const eq = (equation || 'X').trim() || 'X';
    if (!mathVars || mathVars.length === 0) {
      return [`${indent}<MATH equation="${escapeXml(eq)}"><VAR id="X" /></MATH>`];
    }
    const lines = [`${indent}<MATH equation="${escapeXml(eq)}">`, `${indent}  <VAR id="X" />`];
    for (const v of mathVars) {
      let attrs = `id="${escapeXml(v.id)}" type="${escapeXml(v.kind)}" flags="0x${(v.flags ?? 0).toString(16)}" sizebits="${Math.max(8, v.size_bits ?? 8)}"`;
      if (v.address !== null && v.address !== undefined) attrs += ` address="0x${v.address.toString(16)}"`;
      if (v.link_id) attrs += ` linkid="${escapeXml(v.link_id)}"`;
      lines.push(`${indent}  <VAR ${attrs} />`);
    }
    lines.push(`${indent}</MATH>`);
    return lines;
  };

  const formatAxisXml = (
    axisId: 'x' | 'y',
    ax: NonNullable<MapDef['x_axis']>,
    len: number
  ) => {
    const bits = xdfBitSize(ax.dtype);
    const flags = xdfTypeFlags(ax.dtype, ax.endian, false);
    const provenance = effectiveAxisProvenance(ax);
    const axisLen = Math.max(0, ax.length || len);
    const hasExportableRomAddress =
      (provenance === 'rom_backed' || provenance === 'inferred') &&
      ax.address > 0 &&
      axisLen > 0;
    const kiviMetaTag =
      provenance === 'rom_backed' && ax.provenance_unverified
        ? '      <KIVIMETA provenance="rom_backed" verified="false" />'
        : `      <KIVIMETA provenance="${provenance}" />`;
    const lines = [
      `    <XDFAXIS id="${axisId}">`,
      kiviMetaTag,
    ];
    if (hasExportableRomAddress) {
      lines.push(`      <embedinfo type="1" />`);
      const strides = [
        ax.major_stride_bits ? ` mmedmajorstridebits="${ax.major_stride_bits}"` : '',
        ax.minor_stride_bits ? ` mmedminorstridebits="${ax.minor_stride_bits}"` : '',
      ].join('');
      lines.push(
        `      <EMBEDDEDDATA mmedtypeflags="0x${flags.toString(16)}" mmedaddress="0x${ax.address.toString(16)}" mmedelementsizebits="${bits}"${strides} />`
      );
    }
    lines.push(`      <indexcount>${Math.max(1, ax.length || len)}</indexcount>`);
    lines.push(`      <units>${escapeXml(ax.scaling.unit || '')}</units>`);
    lines.push(`      <decimalpl>${ax.scaling.decimals ?? 0}</decimalpl>`);
    const staleRomOob =
      Boolean(ax.labels_from_rom) &&
      romSize > 0 &&
      provenance === 'rom_backed' &&
      ax.address > 0 &&
      !isAxisRomWithinBounds(ax, romSize);
    const suppressStaleLabels =
      staleRomOob ||
      (provenance === 'rom_backed' &&
        (Boolean(ax.conversion_error && ax.conversion_error.trim().length > 0) ||
          Boolean(ax.state_reason && ax.state_reason.trim().length > 0))) ||
      (Boolean(ax.labels_from_rom) && provenance !== 'rom_backed');
    const labelList = suppressStaleLabels
      ? []
      : ax.labels && ax.labels.length > 0
        ? ax.labels
        : ax.values?.map((v) => String(v)) ?? [];
    labelList.forEach((lbl, idx) => {
      lines.push(`      <LABEL index="${idx}" value="${escapeXml(lbl)}" />`);
    });
    if (ax.da_link_id && ax.da_link_id.trim()) {
      lines.push(`      <DALINK objid="${escapeXml(ax.da_link_id.trim())}" />`);
    }
    lines.push(...formatMathXml('      ', ax.scaling.equation || 'X', ax.math_vars));
    lines.push(`    </XDFAXIS>`);
    return lines.join('\n');
  };

  const itemsXml = maps
    .map((m, idx) => {
      const catMem = getCatMemIdx(m.category);
      const bits = xdfBitSize(m.dtype);
      const flags = xdfTypeFlags(m.dtype, m.endian, Boolean(m.column_major));
      const baseFlags = (m.base_flags ?? 0) | (m.read_only ? 0x02 : 0);
      const extendedMetaTags: string[] = [];
      if (baseFlags) extendedMetaTags.push(`    <baseflags>0x${baseFlags.toString(16)}</baseflags>`);
      if (m.vis_level) extendedMetaTags.push(`    <vislevel>${m.vis_level}</vislevel>`);
      const metaTags: string[] = [];
      if (m.fine_step !== null && m.fine_step !== undefined) metaTags.push(`      <finestep>${m.fine_step}</finestep>`);
      if (m.coarse_step !== null && m.coarse_step !== undefined) metaTags.push(`      <coarsestep>${m.coarse_step}</coarsestep>`);
      if (m.data_type !== null && m.data_type !== undefined) metaTags.push(`      <datatype>${m.data_type}</datatype>`);
      if (m.unit_type !== null && m.unit_type !== undefined) metaTags.push(`      <unittype>${m.unit_type}</unittype>`);
      if (m.kind === 'flag') {
        return [
          `  <XDFFLAG uniqueid="${escapeXml(m.unique_id || `0x${(0x800 + idx).toString(16)}`)}">`,
          `    <title>${escapeXml(m.name)}</title>`,
          ...extendedMetaTags,
          `    <CATEGORYMEM index="0" category="${catMem}" />`,
          `    <EMBEDDEDDATA mmedtypeflags="0x${flags.toString(16)}" mmedaddress="0x${m.address.toString(16)}" mmedelementsizebits="${bits}" />`,
          `    <mask>0x${(m.bit_mask ?? 1).toString(16)}</mask>`,
          `  </XDFFLAG>`,
        ].join('\n');
      }
      if (m.kind === 'constant') {
        const lrefLine = m.lookup_ref_id
          ? [`    <VALUELOOKUPREF id="${escapeXml(m.lookup_ref_id)}" flags="0x${(0x01 | (m.disable_arbitrary_input ? 0x04 : 0)).toString(16)}" />`]
          : [];
        return [
          `  <XDFCONSTANT uniqueid="${escapeXml(m.unique_id || `0x${(0x100 + idx).toString(16)}`)}">`,
          `    <title>${escapeXml(m.name)}</title>`,
          ...extendedMetaTags,
          ...(m.description ? [`    <description>${escapeXml(m.description)}</description>`] : []),
          `    <CATEGORYMEM index="0" category="${catMem}" />`,
          `    <EMBEDDEDDATA mmedtypeflags="0x${flags.toString(16)}" mmedaddress="0x${m.address.toString(16)}" mmedelementsizebits="${bits}" />`,
          `    <units>${escapeXml(m.scaling.unit || 'raw')}</units>`,
          `    <decimalpl>${m.scaling.decimals ?? 2}</decimalpl>`,
          ...metaTags.map((t) => t.replace('      ', '    ')),
          ...lrefLine,
          ...formatMathXml('    ', m.scaling.equation || 'X', m.math_vars),
          `  </XDFCONSTANT>`,
        ].join('\n');
      }
      const strides = [
        m.major_stride_bits ? ` mmedmajorstridebits="${m.major_stride_bits}"` : '',
        m.minor_stride_bits ? ` mmedminorstridebits="${m.minor_stride_bits}"` : '',
      ].join('');
      const parts = [
        `  <XDFTABLE uniqueid="${escapeXml(m.unique_id || `0x${m.address.toString(16)}`)}" flags="0x0">`,
        `    <title>${escapeXml(m.name)}</title>`,
        ...extendedMetaTags,
        ...(m.description ? [`    <description>${escapeXml(m.description)}</description>`] : []),
        `    <CATEGORYMEM index="0" category="${catMem}" />`,
        ...(m.da_link_id && m.da_link_id.trim()
          ? [`    <DALINK objid="${escapeXml(m.da_link_id.trim())}" />`]
          : []),
        ...(m.lookup_ref_id
          ? [`    <VALUELOOKUPREF id="${escapeXml(m.lookup_ref_id)}" flags="0x${(0x01 | (m.disable_arbitrary_input ? 0x04 : 0)).toString(16)}" />`]
          : []),
      ];
      if (m.x_axis) parts.push(formatAxisXml('x', m.x_axis, m.cols));
      if (m.y_axis) parts.push(formatAxisXml('y', m.y_axis, m.rows));
      parts.push(
        `    <XDFAXIS id="z">`,
        `      <EMBEDDEDDATA mmedtypeflags="0x${flags.toString(16)}" mmedaddress="0x${m.address.toString(16)}" mmedelementsizebits="${bits}" mmedrowcount="${m.rows}" mmedcolcount="${m.cols}"${strides} />`,
        `      <units>${escapeXml(m.scaling.unit || 'raw')}</units>`,
        `      <decimalpl>${m.scaling.decimals ?? 2}</decimalpl>`,
        ...metaTags,
        ...formatMathXml('      ', m.scaling.equation || 'X', m.math_vars),
        `    </XDFAXIS>`,
        `  </XDFTABLE>`
      );
      return parts.join('\n');
    })
    .join('\n');

  const categoryHeaderXml = categories
    .map((cat, idx) => `    <CATEGORY index="${idx}" name="${escapeXml(cat)}" />`)
    .join('\n');

  const syncGroupsXml = (xdfMeta?.syncGroups ?? [])
    .map(
      (sg) =>
        `    <SYNCGROUP name="${escapeXml(sg.name)}" flags="0x${(sg.flags ?? 0).toString(16)}">\n` +
        sg.member_ids.map((id) => `      <SYNCEDITEM ID="${escapeXml(id)}" />`).join('\n') +
        `\n    </SYNCGROUP>`
    )
    .join('\n');

  const lookupsXml = (xdfMeta?.lookupTables ?? [])
    .map(
      (lt) =>
        `  <XDFLOOKUPTABLE id="${escapeXml(lt.id)}" title="${escapeXml(lt.title || lt.id)}" flags="0x${(lt.flags ?? 0).toString(16)}">\n` +
        lt.entries.map((e) => `    <tableentry input="${escapeXml(e.input)}" output="${escapeXml(e.output)}" />`).join('\n') +
        `\n  </XDFLOOKUPTABLE>`
    )
    .join('\n');

  const hdrAttrs = [
    xdfMeta?.header?.file_version ? ` fileversion="${escapeXml(xdfMeta.header.file_version)}"` : '',
    xdfMeta?.header?.def_guid ? ` defguid="${escapeXml(xdfMeta.header.def_guid)}"` : '',
    xdfMeta?.header?.code_page ? ` codepage="${xdfMeta.header.code_page}"` : '',
  ].join('');

  const xdf = [
    `<!-- Written by kiviTuner -->`,
    `<XDFFORMAT version="1.70">`,
    `  <XDFHEADER${hdrAttrs}>`,
    `    <deftitle>${escapeXml(xdfMeta?.header?.title || 'kiviTuner Export')}</deftitle>`,
    ...(xdfMeta?.header?.author ? [`    <author>${escapeXml(xdfMeta.header.author)}</author>`] : []),
    `    <BASEOFFSET offset="${xdfMeta?.header?.base_offset ?? 0}" subtract="${xdfMeta?.header?.base_subtract ? 1 : 0}" />`,
    `    <DEFAULTS datasizeinbits="8" sigdigits="2" outputtype="1" signed="0" lsbfirst="0" float="0" />`,
    `    <REGION type="0xFFFFFFFF" startaddress="0x0" size="0x${Math.max(romSize, 0x10000).toString(16)}" regionflags="0x0" name="Binary File" desc="Exported from kiviTuner" />`,
    ...(categoryHeaderXml ? [categoryHeaderXml] : []),
    ...(syncGroupsXml ? [syncGroupsXml] : []),
    `  </XDFHEADER>`,
    ...(lookupsXml ? [lookupsXml] : []),
    itemsXml,
    `</XDFFORMAT>`,
  ].join('\n');

  return {
    content: xdf,
    filename: 'kivituner_export.xdf',
    mime: 'application/xml;charset=utf-8',
  };
}
