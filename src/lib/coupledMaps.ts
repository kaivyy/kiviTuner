import type { MapDef } from '../types/kivi.ts';
import type { CellWriteInput } from './bridge/windowBridge.ts';
import { extractMatrixFromRom, writeCellsToRom } from './matrixRom.ts';

export type CouplingMode = 'absolute' | 'delta' | 'percent';

export interface CoupledLink {
  id: string;
  masterMapId: string;
  slaveMapId: string;
  mode: CouplingMode;
}

export interface CoupledSlaveTarget {
  mapDef: MapDef;
  mode: CouplingMode;
}

export function isEligibleCoupledSlave(master: MapDef, candidate: MapDef): boolean {
  if (candidate.id === master.id) return false;
  if (candidate.kind === 'flag') return false;
  return candidate.rows === master.rows && candidate.cols === master.cols;
}

export function getLinkedSlavesForMaster(
  links: CoupledLink[],
  masterMapId: string,
  maps: MapDef[]
): Array<{ link: CoupledLink; target: MapDef }> {
  const byId = new Map(maps.map((m) => [m.id, m]));
  const master = byId.get(masterMapId);
  if (!master) return [];
  const out: Array<{ link: CoupledLink; target: MapDef }> = [];
  for (const link of links) {
    if (link.masterMapId !== masterMapId) continue;
    const target = byId.get(link.slaveMapId);
    if (target && isEligibleCoupledSlave(master, target)) {
      out.push({ link, target });
    }
  }
  return out;
}

export function getIncomingMastersForMap(links: CoupledLink[], slaveMapId: string): CoupledLink[] {
  return links.filter((l) => l.slaveMapId === slaveMapId);
}

/**
 * Pure mirror of `kivi_defs::twin_maps::apply_synchronized_edit` across a batch of edits.
 */
export function computeCoupledSlaveMatrix(
  masterBefore: number[][],
  slaveBefore: number[][],
  edits: CellWriteInput[],
  mode: CouplingMode
): { nextMaster: number[][]; nextSlave: number[][]; slaveEdits: CellWriteInput[] } {
  const rows = masterBefore.length;
  const cols = masterBefore[0]?.length ?? 0;
  if (slaveBefore.length !== rows || (slaveBefore[0]?.length ?? 0) !== cols) {
    throw new Error('Coupled map dimensions do not match');
  }

  const nextMaster = masterBefore.map((r) => [...r]);
  const nextSlave = slaveBefore.map((r) => [...r]);
  const editedCoords = new Map<string, CellWriteInput>();

  for (const edit of edits) {
    if (edit.row < 0 || edit.row >= rows || edit.col < 0 || edit.col >= cols) {
      throw new Error(`Cell (${edit.row},${edit.col}) out of bounds`);
    }
    const oldM = nextMaster[edit.row][edit.col];
    const oldS = nextSlave[edit.row][edit.col];
    const newM = edit.value;
    let newS = newM;
    if (mode === 'absolute') {
      newS = newM;
    } else if (mode === 'delta') {
      newS = oldS + (newM - oldM);
    } else if (mode === 'percent') {
      if (Math.abs(oldM) < 1e-9) {
        newS = oldS + (newM - oldM);
      } else {
        const pct = (newM - oldM) / oldM;
        newS = oldS * (1 + pct);
      }
    }
    nextMaster[edit.row][edit.col] = newM;
    nextSlave[edit.row][edit.col] = newS;
    editedCoords.set(`${edit.row}:${edit.col}`, { row: edit.row, col: edit.col, value: newS });
  }

  return {
    nextMaster,
    nextSlave,
    slaveEdits: Array.from(editedCoords.values()),
  };
}

/**
 * Applies a batch of edits to the master map and all linked slave maps on a ROM buffer,
 * returning the updated ROM image in a single atomic clone.
 */
export function applyCoupledWritesToRom(
  romData: Uint8Array,
  masterMap: MapDef,
  edits: CellWriteInput[],
  targets: CoupledSlaveTarget[],
  allMaps: MapDef[] = []
): Uint8Array {
  if (edits.length === 0) return romData;
  const masterBefore = extractMatrixFromRom(romData, masterMap, allMaps);
  const slaveEditSets: Array<{ mapDef: MapDef; edits: CellWriteInput[] }> = [];

  for (const target of targets) {
    const slaveBefore = extractMatrixFromRom(romData, target.mapDef, allMaps);
    const { slaveEdits } = computeCoupledSlaveMatrix(
      masterBefore,
      slaveBefore,
      edits,
      target.mode
    );
    slaveEditSets.push({ mapDef: target.mapDef, edits: slaveEdits });
  }

  let nextRom = writeCellsToRom(romData, masterMap, edits, allMaps);
  for (const item of slaveEditSets) {
    if (item.edits.length > 0) {
      nextRom = writeCellsToRom(nextRom, item.mapDef, item.edits, allMaps);
    }
  }
  return nextRom;
}

/**
 * Computes diffs between `masterBefore` and `masterAfter` and propagates matching
 * edits onto coupled slave maps inside `targetRom` (when master was already written).
 */
export function propagateMasterMatrixDiffToSlavesRom(
  prevRom: Uint8Array,
  masterUpdatedRom: Uint8Array,
  masterMap: MapDef,
  targets: CoupledSlaveTarget[],
  allMaps: MapDef[] = []
): Uint8Array {
  if (targets.length === 0) return masterUpdatedRom;
  const masterBefore = extractMatrixFromRom(prevRom, masterMap, allMaps);
  const masterAfter = extractMatrixFromRom(masterUpdatedRom, masterMap, allMaps);
  const edits: CellWriteInput[] = [];
  for (let r = 0; r < masterBefore.length; r++) {
    for (let c = 0; c < masterBefore[r].length; c++) {
      if (Math.abs(masterBefore[r][c] - masterAfter[r][c]) > 1e-12) {
        edits.push({ row: r, col: c, value: masterAfter[r][c] });
      }
    }
  }
  if (edits.length === 0) return masterUpdatedRom;
  let out = masterUpdatedRom;
  for (const target of targets) {
    const slaveBefore = extractMatrixFromRom(prevRom, target.mapDef, allMaps);
    const { slaveEdits } = computeCoupledSlaveMatrix(
      masterBefore,
      slaveBefore,
      edits,
      target.mode
    );
    if (slaveEdits.length > 0) {
      out = writeCellsToRom(out, target.mapDef, slaveEdits, allMaps);
    }
  }
  return out;
}
