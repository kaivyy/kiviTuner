import type { DType, Endian, MapDef } from '../types/kivi.ts';

export type BulkEditOp =
  | { shift_address: number }
  | { set_signed: boolean }
  | { set_little_endian: boolean }
  | { set_visibility_level: number }
  | { set_category: string };

export interface BulkEditReport {
  updated_count: number;
  skipped_read_only: number;
}

function applySignedToDType(dtype: DType, signed: boolean): DType {
  if (dtype === 'f32') return 'f32';
  if (dtype === 'u8' || dtype === 'i8') return signed ? 'i8' : 'u8';
  if (dtype === 'u16' || dtype === 'i16') return signed ? 'i16' : 'u16';
  return signed ? 'i32' : 'u32';
}

export function bulkEditMapsTs(
  maps: MapDef[],
  targetIds: string[] | null,
  op: BulkEditOp,
  forceReadOnly = false
): { maps: MapDef[]; report: BulkEditReport } {
  const idSet = targetIds ? new Set(targetIds) : null;
  let updatedCount = 0;
  let skippedReadOnly = 0;

  const nextMaps = maps.map((m) => {
    if (idSet && !idSet.has(m.id)) return m;
    if (m.read_only && !forceReadOnly) {
      skippedReadOnly += 1;
      return m;
    }
    updatedCount += 1;
    const copy: MapDef = { ...m };
    if ('shift_address' in op) {
      copy.address = Math.max(0, copy.address + op.shift_address);
      if (copy.x_axis && copy.x_axis.address > 0) {
        copy.x_axis = {
          ...copy.x_axis,
          address: Math.max(0, copy.x_axis.address + op.shift_address),
        };
      }
      if (copy.y_axis && copy.y_axis.address > 0) {
        copy.y_axis = {
          ...copy.y_axis,
          address: Math.max(0, copy.y_axis.address + op.shift_address),
        };
      }
    } else if ('set_signed' in op) {
      copy.dtype = applySignedToDType(copy.dtype, op.set_signed);
    } else if ('set_little_endian' in op) {
      const nextEndian: Endian = op.set_little_endian ? 'little' : 'big';
      copy.endian = nextEndian;
    } else if ('set_visibility_level' in op) {
      copy.vis_level = Math.max(0, Math.min(255, Math.trunc(op.set_visibility_level)));
    } else if ('set_category' in op) {
      copy.category = op.set_category.trim() || copy.category;
    }
    return copy;
  });

  return {
    maps: nextMaps,
    report: {
      updated_count: updatedCount,
      skipped_read_only: skippedReadOnly,
    },
  };
}
