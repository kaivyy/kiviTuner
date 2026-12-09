import React from 'react';
import {
  bridgeImportOlsProject,
  type DefinitionImportSummary,
  type EcuIniSummary,
  type OlsProjectSummary,
} from '../../../lib/bridge/ecuToolsBridge';
import type { AdxSummary } from '../../../lib/workbenchBridge';
import { isDesktopApp } from '../../../lib/tauriRuntime';
import { hydrateMapsAxesFromRom } from '../../../lib/xdfParser';
import { useMapStore } from '../../../stores/useMapStore';
import type { MapDef } from '../../../types/kivi';

export interface DefinitionsExtraSummariesProps {
  rom: Uint8Array | null;
  csvXdfMaps: MapDef[] | null;
  adxSummary: AdxSummary | null;
  extraDefSummary: DefinitionImportSummary | null;
  iniSummary: EcuIniSummary | null;
  olsSummary: OlsProjectSummary | null;
  selectedOlsVersion: number;
  setSelectedOlsVersion: (version: number) => void;
  binaryFileBytes: Uint8Array | null;
  extraBusy: boolean;
  activeDocId: string | null;
  opSeqRef: React.MutableRefObject<number>;
  romEpochRef: React.MutableRefObject<{ activeDocId: string | null; romRevision: number }>;
  setExtraBusy: (busy: boolean) => void;
  setExtraError: (err: string | null) => void;
  onAddMaps: (newMaps: MapDef[], selectFirst?: boolean) => void;
  onInfo: (msg: string) => void;
}

export const DefinitionsExtraSummaries: React.FC<DefinitionsExtraSummariesProps> = ({
  rom,
  csvXdfMaps,
  adxSummary,
  extraDefSummary,
  iniSummary,
  olsSummary,
  selectedOlsVersion,
  setSelectedOlsVersion,
  binaryFileBytes,
  extraBusy,
  activeDocId,
  opSeqRef,
  romEpochRef,
  setExtraBusy,
  setExtraError,
  onAddMaps,
  onInfo,
}) => {
  return (
    <>
      {csvXdfMaps && (
        <div
          data-testid="csv-xdf-summary"
          className="flex flex-wrap items-center justify-between gap-2 rounded border border-kiviBorder bg-kiviSurface p-3 text-[11px] text-kiviSecondary"
        >
          <span>CSV / TSV XDF Parsed: {csvXdfMaps.length} parameter definition(s)</span>
          {csvXdfMaps.length > 0 && (
            <button
              type="button"
              onClick={() => {
                const finalMaps =
                  !isDesktopApp() && rom ? hydrateMapsAxesFromRom(csvXdfMaps, rom) : csvXdfMaps;
                onAddMaps(finalMaps, true);
                onInfo(`Imported ${finalMaps.length} CSV/TSV definition(s).`);
              }}
              className="rounded border border-kiviAccent/40 bg-kiviAccent/15 px-2.5 py-1 text-kiviAccent"
            >
              Import CSV Maps ({csvXdfMaps.length})
            </button>
          )}
        </div>
      )}

      {adxSummary && (
        <div
          data-testid="adx-summary-card"
          className="space-y-1.5 rounded border border-kiviBorder bg-kiviSurface p-3 font-sans text-[10px] text-kiviSecondary"
        >
          <div className="flex flex-wrap items-center justify-between gap-2 font-sans text-xs font-semibold text-kiviInk">
            <span>{adxSummary.title}</span>
            <span>Baud: {adxSummary.baud || 'Default'}</span>
          </div>
          <div>
            Commands: {adxSummary.commands.length} | Values: {adxSummary.values.length} | Bitmasks:{' '}
            {adxSummary.bitmasks.length} | Lookups: {adxSummary.lookup_tables.length} | Trackers:{' '}
            {adxSummary.state_trackers.length} | DTC Tables: {adxSummary.trouble_code_tables.length}
          </div>
          {adxSummary.values.length > 0 && (
            <div className="max-h-36 overflow-y-auto rounded border border-kiviBorder bg-kiviBg p-2">
              {adxSummary.values.slice(0, 40).map((v) => (
                <div key={v.id} className="truncate">
                  {v.title} ({v.id}) {v.units ? `[${v.units}]` : ''}
                </div>
              ))}
            </div>
          )}
        </div>
      )}

      {extraDefSummary && (
        <div className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-3">
          <div className="flex items-center justify-between text-kiviSecondary">
            <span>
              {extraDefSummary.format} ({extraDefSummary.label}): {extraDefSummary.table_count} tables,{' '}
              {extraDefSummary.constant_count} constants, {extraDefSummary.flag_count} flags
            </span>
            {extraDefSummary.maps.length > 0 && (
              <button
                type="button"
                onClick={() => {
                  onAddMaps(extraDefSummary.maps, true);
                  onInfo(`Imported ${extraDefSummary.maps.length} maps.`);
                }}
                className="rounded border border-kiviAccent/40 bg-kiviAccent/15 px-2.5 py-1 text-kiviAccent"
              >
                Import Maps ({extraDefSummary.maps.length})
              </button>
            )}
          </div>
        </div>
      )}

      {iniSummary && (
        <div className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-3">
          <div className="flex items-center justify-between text-kiviSecondary">
            <span>
              ECU INI ({iniSummary.signature || 'unnamed'}): {iniSummary.table_count} tables,{' '}
              {iniSummary.constant_count} constants, pages [{iniSummary.page_sizes.join(', ')}]
            </span>
            {iniSummary.maps.length > 0 && (
              <button
                type="button"
                onClick={() => {
                  onAddMaps(iniSummary.maps, true);
                  onInfo(`Imported ${iniSummary.maps.length} ECU INI tables.`);
                }}
                className="rounded border border-kiviAccent/40 bg-kiviAccent/15 px-2.5 py-1 text-kiviAccent"
              >
                Import Tables ({iniSummary.maps.length})
              </button>
            )}
          </div>
        </div>
      )}

      {olsSummary && (
        <div className="space-y-2 rounded border border-kiviBorder bg-kiviSurface p-3 font-sans text-[10px] text-kiviSecondary">
          <div>
            OLS v{olsSummary.format_version} | {olsSummary.make} {olsSummary.model} | ECU:{' '}
            {olsSummary.ecu_name} | HW: {olsSummary.hw_number} | SW: {olsSummary.sw_number}
          </div>
          <div className="flex flex-wrap items-center justify-between gap-2">
            <span>
              Versions: {olsSummary.versions.length} | Maps: {olsSummary.maps.length}
            </span>
            <div className="flex flex-wrap items-center gap-1.5">
              {olsSummary.versions.length > 0 && (
                <select
                  aria-label="OLS Version"
                  value={selectedOlsVersion}
                  onChange={(e) => setSelectedOlsVersion(Number(e.target.value) || 0)}
                  className="rounded border border-kiviBorder bg-kiviBg px-2 py-1 text-[10px] text-kiviInk"
                >
                  {olsSummary.versions.map((v) => (
                    <option key={v.index} value={v.index}>
                      {v.name} (0x{v.base_address.toString(16).toUpperCase()}, {v.byte_len} B)
                    </option>
                  ))}
                </select>
              )}
              {(olsSummary.map_defs?.length ?? 0) > 0 && (
                <button
                  type="button"
                  disabled={extraBusy}
                  onClick={() => {
                    const defs = olsSummary.map_defs ?? [];
                    onAddMaps(defs, true);
                    onInfo(`Imported ${defs.length} .ols map(s) into sidebar.`);
                  }}
                  className="rounded border border-kiviAccent/40 bg-kiviAccent/15 px-2.5 py-1 text-kiviAccent disabled:opacity-40"
                >
                  Import .ols Maps ({olsSummary.map_defs?.length ?? 0})
                </button>
              )}
              {binaryFileBytes && olsSummary.versions.length > 0 && (
                <button
                  type="button"
                  disabled={extraBusy}
                  onClick={() =>
                    void (async () => {
                      const seq = ++opSeqRef.current;
                      const expectedDoc = activeDocId;
                      setExtraBusy(true);
                      setExtraError(null);
                      try {
                        const res = await bridgeImportOlsProject(
                          binaryFileBytes,
                          selectedOlsVersion,
                          true,
                          true
                        );
                        if (seq !== opSeqRef.current || romEpochRef.current.activeDocId !== expectedDoc) {
                          return;
                        }
                        if (!res) {
                          setExtraError('Requires the kiviTuner desktop application.');
                          return;
                        }
                        await useMapStore.getState().refreshRomSession();
                        if (seq !== opSeqRef.current) return;
                        if (res.maps.length > 0 && !useMapStore.getState().selectedMapId) {
                          useMapStore.getState().selectMap(res.maps[0].id);
                        }
                        onInfo(
                          `Loaded OLS ROM (${res.loaded_rom_len ?? 0} B) & ${res.maps.length} map(s).`
                        );
                      } catch (err) {
                        if (seq !== opSeqRef.current) return;
                        setExtraError(err instanceof Error ? err.message : String(err));
                      } finally {
                        if (seq === opSeqRef.current) setExtraBusy(false);
                      }
                    })()
                  }
                  className="rounded border border-kiviGreen/40 bg-kiviGreen/15 px-2.5 py-1 text-kiviGreen disabled:opacity-40"
                >
                  Load Version ROM + Maps
                </button>
              )}
            </div>
          </div>
        </div>
      )}
    </>
  );
};
