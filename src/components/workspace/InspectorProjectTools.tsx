import React, { useEffect, useRef, useState } from 'react';
import { Bookmark, FileText, RotateCcw } from 'lucide-react';
import { isDesktopApp } from '../../lib/bridge/romBridge';
import {
  bridgeCreateSavepoint,
  bridgeExportTuningReport,
  bridgeListMapAnnotations,
  bridgeListSavepoints,
  bridgeSetMapAnnotation,
  type MapAnnotationRecord,
  type SavepointMeta,
} from '../../lib/bridge/projectBridge';
import { downloadTextFile } from '../../lib/exportHelpers';
import { useMapStore } from '../../stores/useMapStore';

interface InspectorSavepointsSectionProps {
  romLoaded: boolean;
  romLabel?: string;
  activeDocId: string | null;
  romRevision: number;
}

export const InspectorSavepointsSection: React.FC<InspectorSavepointsSectionProps> = ({
  romLoaded,
  romLabel,
  activeDocId,
  romRevision,
}) => {
  const restoreSavepoint = useMapStore((s) => s.restoreSavepoint);
  const [savepoints, setSavepoints] = useState<SavepointMeta[]>([]);
  const [label, setLabel] = useState('');
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState<string | null>(null);
  const opSeqRef = useRef(0);
  const listSeqRef = useRef(0);
  const desktop = isDesktopApp();

  useEffect(() => {
    opSeqRef.current += 1;
    setBusy(false);
    setStatus(null);
  }, [desktop, romLoaded, activeDocId]);

  useEffect(() => {
    if (!desktop || !romLoaded) {
      setSavepoints([]);
      return;
    }
    const seq = ++listSeqRef.current;
    void bridgeListSavepoints()
      .then((rows) => {
        if (seq === listSeqRef.current && rows) setSavepoints(rows);
      })
      .catch((err) => {
        if (seq === listSeqRef.current) {
          setStatus(err instanceof Error ? err.message : String(err));
        }
      });
  }, [desktop, romLoaded, activeDocId, romRevision]);

  const handleCreate = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!desktop || !romLoaded || busy) return;
    const seq = ++opSeqRef.current;
    setBusy(true);
    setStatus(null);
    try {
      const created = await bridgeCreateSavepoint(label.trim() || undefined, activeDocId);
      if (seq !== opSeqRef.current) return;
      if (created) {
        setLabel('');
        const nextList = await bridgeListSavepoints();
        if (seq === opSeqRef.current && nextList) setSavepoints(nextList);
        setStatus(`Saved "${created.label}"`);
      }
    } catch (err) {
      if (seq === opSeqRef.current) setStatus(err instanceof Error ? err.message : String(err));
    } finally {
      if (seq === opSeqRef.current) setBusy(false);
    }
  };

  const handleRestore = async (sp: SavepointMeta) => {
    if (!desktop || !romLoaded || busy) return;
    const seq = ++opSeqRef.current;
    setBusy(true);
    setStatus(null);
    try {
      const ok = await restoreSavepoint(sp.id);
      if (seq === opSeqRef.current) {
        setStatus(ok ? `Restored "${sp.label}"` : 'Could not restore savepoint.');
      }
    } catch (err) {
      if (seq === opSeqRef.current) setStatus(err instanceof Error ? err.message : String(err));
    } finally {
      if (seq === opSeqRef.current) setBusy(false);
    }
  };

  const handleExportHtmlReport = async () => {
    if (!desktop || !romLoaded || busy) return;
    setBusy(true);
    setStatus(null);
    try {
      const html = await bridgeExportTuningReport('html', {
        baseLabel: 'Stock Baseline',
        tunedLabel: romLabel ?? 'Tuned ROM',
        title: 'kiviTuner Calibration Comparison Report',
      });
      if (html) {
        downloadTextFile(html, 'kivituner_calibration_report.html', 'text/html;charset=utf-8');
        setStatus('Exported kivituner_calibration_report.html');
      }
    } catch (err) {
      setStatus(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="mt-2 space-y-1.5 border-t border-kiviBorder/60 pt-2">
      <div className="flex items-center justify-between text-[11px] font-semibold uppercase tracking-wide text-kiviSecondary">
        <span className="flex items-center gap-1">
          <Bookmark className="h-3 w-3 text-kiviAccent" />
          <span>Quick Savepoints</span>
        </span>
        {desktop && (
          <button
            type="button"
            data-testid="btn-export-html-report"
            disabled={!romLoaded || busy}
            onClick={() => void handleExportHtmlReport()}
            className="flex items-center gap-1 rounded border border-kiviBorder px-1.5 py-0.5 text-[11px] font-medium normal-case text-kiviInk hover:border-kiviAccent disabled:opacity-40"
          >
            <FileText className="h-3 w-3 text-kiviAccent" />
            <span>HTML Report</span>
          </button>
        )}
      </div>

      {!desktop ? (
        <p className="text-[11px] text-kiviMuted">
          Savepoints and HTML diff reports require the desktop application.
        </p>
      ) : romLoaded ? (
        <>
          <form onSubmit={(e) => void handleCreate(e)} className="flex items-center gap-1">
            <input
              type="text"
              data-testid="savepoint-label-input"
              value={label}
              onChange={(e) => setLabel(e.target.value)}
              placeholder="Savepoint label..."
              className="min-w-0 flex-1 rounded border border-kiviBorder bg-kiviSurface px-2 py-1 text-[11px] text-kiviInk placeholder:text-kiviMuted focus-visible:outline-2 focus-visible:outline-kiviAccent"
            />
            <button
              type="submit"
              data-testid="btn-create-savepoint"
              disabled={busy}
              className="shrink-0 rounded border border-kiviAccent/40 bg-kiviAccent/15 px-2 py-1 text-[11px] font-semibold text-kiviAccent disabled:opacity-40"
            >
              Savepoint
            </button>
          </form>

          {savepoints.length > 0 && (
            <div className="max-h-24 space-y-1 overflow-y-auto pr-0.5">
              {savepoints.map((sp) => (
                <div
                  key={sp.id}
                  className="flex items-center justify-between gap-1 rounded border border-kiviBorder/60 bg-kiviSurface px-2 py-1 text-[11px]"
                >
                  <div className="min-w-0 flex-1">
                    <div className="truncate font-medium text-kiviInk">{sp.label}</div>
                    <div className="font-sans text-[11px] text-kiviMuted tabular-nums">
                      {sp.rom_sha256.slice(0, 8)} · {(sp.byte_len / 1024).toFixed(0)} KB
                    </div>
                  </div>
                  <button
                    type="button"
                    data-testid={`btn-restore-savepoint-${sp.id}`}
                    disabled={busy}
                    onClick={() => void handleRestore(sp)}
                    className="flex shrink-0 items-center gap-0.5 rounded border border-kiviBorder px-1.5 py-0.5 text-[11px] text-kiviInk hover:border-kiviAccent disabled:opacity-40"
                  >
                    <RotateCcw className="h-3 w-3" />
                    <span>Restore</span>
                  </button>
                </div>
              ))}
            </div>
          )}

          {status && <p className="text-[11px] text-kiviMuted">{status}</p>}
        </>
      ) : (
        <p className="text-[11px] text-kiviMuted">Load a ROM to create savepoints.</p>
      )}
    </div>
  );
};

interface InspectorMapAnnotationSectionProps {
  activeDocId: string | null;
  mapId: string;
  mapName: string;
}

export const InspectorMapAnnotationSection: React.FC<InspectorMapAnnotationSectionProps> = ({
  activeDocId,
  mapId,
  mapName,
}) => {
  const [annotations, setAnnotations] = useState<MapAnnotationRecord[]>([]);
  const [draft, setDraft] = useState('');
  const [busy, setBusy] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const desktop = isDesktopApp();
  const reqSeqRef = useRef(0);

  useEffect(() => {
    const seq = ++reqSeqRef.current;
    setBusy(false);
    setNotice(null);
    if (!desktop) {
      setAnnotations([]);
      setDraft('');
      return;
    }
    void bridgeListMapAnnotations()
      .then((rows) => {
        if (seq !== reqSeqRef.current || !rows) return;
        setAnnotations(rows);
        const current = rows.find((r) => r.map_id === mapId);
        setDraft(current?.note ?? '');
      })
      .catch((err) => {
        if (seq === reqSeqRef.current) setNotice(err instanceof Error ? err.message : String(err));
      });
  }, [desktop, activeDocId, mapId]);

  const savedEntry = annotations.find((a) => a.map_id === mapId);

  const handleSave = async () => {
    if (!desktop || busy) return;
    const seq = ++reqSeqRef.current;
    setBusy(true);
    setNotice(null);
    try {
      const updated = await bridgeSetMapAnnotation(mapId, draft.trim());
      if (seq !== reqSeqRef.current) return;
      if (updated) {
        setAnnotations(updated);
        setNotice(`Saved note for ${mapName}.`);
      }
    } catch (err) {
      if (seq === reqSeqRef.current) setNotice(err instanceof Error ? err.message : String(err));
    } finally {
      if (seq === reqSeqRef.current) setBusy(false);
    }
  };

  return (
    <div className="mt-2.5 space-y-1.5 border-t border-kiviBorder pt-2">
      <div className="flex items-center justify-between text-[11px] font-semibold uppercase tracking-wide text-kiviSecondary">
        <span>Map Annotation</span>
        {savedEntry && (
          <span className="font-sans text-[11px] font-normal normal-case text-kiviMuted">
            {savedEntry.author}
          </span>
        )}
      </div>
      {!desktop ? (
        <p className="text-[11px] text-kiviMuted">
          Map notes are stored in the desktop workspace.
        </p>
      ) : (
        <>
          <textarea
            rows={2}
            data-testid="map-annotation-input"
            aria-label={`Map note for ${mapName}`}
            value={draft}
            onChange={(e) => setDraft(e.target.value)}
            placeholder="Record tuning notes, lambda targets, or dyno observations..."
            className="w-full resize-none rounded border border-kiviBorder bg-kiviSurface px-2 py-1 text-[11px] text-kiviInk placeholder:text-kiviMuted focus-visible:outline-2 focus-visible:outline-kiviAccent"
          />
          <div className="flex items-center justify-between gap-2">
            <button
              type="button"
              data-testid="btn-save-map-annotation"
              disabled={busy}
              onClick={() => void handleSave()}
              className="rounded border border-kiviAccent/40 bg-kiviAccent/15 px-2 py-0.5 text-[11px] font-medium text-kiviAccent hover:bg-kiviAccent/25 disabled:opacity-40"
            >
              Save Note
            </button>
            {notice && <span className="truncate text-[11px] text-kiviMuted">{notice}</span>}
          </div>
        </>
      )}
    </div>
  );
};
