import type { LayoutPreset } from '../../App';

export function formatCompactRomSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  if (bytes >= 1024 * 1024) {
    const mib = bytes / (1024 * 1024);
    return Number.isInteger(mib) ? `${mib} MiB` : `${mib.toFixed(1)} MiB`;
  }
  if (bytes >= 1024) {
    return `${Math.round(bytes / 1024)} KiB`;
  }
  return `${Math.round(bytes)} B`;
}

export function formatLayoutPresetLabel(preset: LayoutPreset | string): string {
  switch (preset) {
    case 'standard':
      return '2D Table';
    case 'split_3d':
      return 'Split 3D';
    case 'full_3d':
      return '3D View';
    case 'split_waveform':
      return 'Split Wave';
    case 'full_waveform':
      return 'Waveform';
    case 'memory_map':
      return 'Memory Map';
    default:
      return String(preset);
  }
}
