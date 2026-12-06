export type MapExplorerEmptyStateKind =
  | 'restoring'
  | 'loading_definitions'
  | 'scanning'
  | 'scan_failed'
  | 'filtered_empty'
  | 'no_rom'
  | 'scan_zero_results'
  | 'rom_no_definitions';

export type MapExplorerEmptyActionKind =
  | 'reset_filters'
  | 'smart_open'
  | 'import_definition'
  | 'run_scan'
  | 'retry_scan';

export interface MapExplorerEmptyAction {
  kind: MapExplorerEmptyActionKind;
  label: string;
}

export interface MapExplorerEmptyStateInput {
  hasRom: boolean;
  mapsCount: number;
  visibleCount?: number;
  hasActiveFilters: boolean;
  query: string;
  isRestoringSession?: boolean;
  isLoadingDefinitions?: boolean;
  isScanning?: boolean;
  scanProgressMessage?: string | null;
  scanProgressPercent?: number | null;
  scanError?: string | null;
  hasScannedRom?: boolean;
}

export interface MapExplorerEmptyStateDescriptor {
  kind: MapExplorerEmptyStateKind;
  title: string;
  description: string;
  primaryAction: MapExplorerEmptyAction | null;
  secondaryAction: MapExplorerEmptyAction | null;
}

function summarizeFilterCriteria(query: string, hasActiveFilters: boolean, mapsCount: number): string {
  const trimmed = query.trim();
  if (trimmed && hasActiveFilters) {
    return `0 of ${mapsCount} maps match "${trimmed}" and active filters.`;
  }
  if (trimmed) {
    return `0 of ${mapsCount} maps match "${trimmed}".`;
  }
  return `0 of ${mapsCount} maps match active filters.`;
}

function sanitizeScanError(rawError: string): string {
  const oneLine = rawError.replace(/\s+/g, ' ').trim();
  if (oneLine.length <= 160) return oneLine;
  return `${oneLine.slice(0, 157)}...`;
}

export function resolveMapExplorerEmptyState(
  input: MapExplorerEmptyStateInput
): MapExplorerEmptyStateDescriptor {
  const {
    hasRom,
    mapsCount,
    hasActiveFilters,
    query,
    isRestoringSession = false,
    isLoadingDefinitions = false,
    isScanning = false,
    scanProgressMessage = null,
    scanProgressPercent = null,
    scanError = null,
    hasScannedRom = false,
  } = input;

  if (isRestoringSession && !hasRom && mapsCount === 0) {
    return {
      kind: 'restoring',
      title: 'Restoring workspace',
      description: 'Reopening your previous ROM session and calibration maps.',
      primaryAction: null,
      secondaryAction: null,
    };
  }

  if (isLoadingDefinitions) {
    return {
      kind: 'loading_definitions',
      title: 'Loading definitions',
      description: 'Reading definition file and reconciling table addresses.',
      primaryAction: null,
      secondaryAction: null,
    };
  }

  if (isScanning) {
    const pctText =
      scanProgressPercent != null && Number.isFinite(scanProgressPercent)
        ? ` (${Math.round(scanProgressPercent)}%)`
        : '';
    return {
      kind: 'scanning',
      title: `Scanning ROM${pctText}`,
      description:
        scanProgressMessage?.trim() || 'Inspecting binary regions for candidate maps and axes.',
      primaryAction: null,
      secondaryAction: null,
    };
  }

  if (mapsCount > 0) {
    return {
      kind: 'filtered_empty',
      title: 'No matching maps',
      description: summarizeFilterCriteria(query, hasActiveFilters, mapsCount),
      primaryAction: { kind: 'reset_filters', label: 'Reset Filters' },
      secondaryAction: null,
    };
  }

  if (scanError && scanError.trim().length > 0) {
    return {
      kind: 'scan_failed',
      title: 'Auto-Scan failed',
      description: sanitizeScanError(scanError),
      primaryAction: { kind: 'retry_scan', label: 'Retry Auto-Scan' },
      secondaryAction: { kind: 'import_definition', label: 'Import Definition' },
    };
  }

  if (!hasRom) {
    return {
      kind: 'no_rom',
      title: 'No ROM opened',
      description: 'Open a binary ROM or definition bundle to inspect calibration tables.',
      primaryAction: { kind: 'smart_open', label: 'Open ROM or Files' },
      secondaryAction: { kind: 'import_definition', label: 'Import Definition' },
    };
  }

  if (hasScannedRom) {
    return {
      kind: 'scan_zero_results',
      title: 'No maps detected by scan',
      description:
        'Heuristic scan finished with 0 maps. Import an XDF/A2L/INI file or adjust Scanner settings.',
      primaryAction: { kind: 'import_definition', label: 'Import Definition' },
      secondaryAction: { kind: 'retry_scan', label: 'Retry Auto-Scan' },
    };
  }

  return {
    kind: 'rom_no_definitions',
    title: 'No definitions loaded for this ROM',
    description:
      'Import an XDF, A2L, or INI definition file, or run Auto-Scan to locate candidate maps.',
    primaryAction: { kind: 'import_definition', label: 'Import Definition' },
    secondaryAction: { kind: 'run_scan', label: 'Run Auto-Scan' },
  };
}
