import React from "react";

interface JsonDiffViewerProps {
  oldValues?: Record<string, unknown> | null;
  newValues?: Record<string, unknown> | null;
  metadata?: Record<string, unknown> | null;
}

function stableJson(val: unknown): string {
  if (val === undefined) return "undefined";
  try {
    return JSON.stringify(val);
  } catch {
    return String(val);
  }
}

export const JsonDiffViewer: React.FC<JsonDiffViewerProps> = ({
  oldValues,
  newValues,
  metadata,
}) => {
  const oldObj = oldValues ?? {};
  const newObj = newValues ?? {};
  const keys = Array.from(
    new Set([...Object.keys(oldObj), ...Object.keys(newObj)])
  ).sort();

  return (
    <div className="space-y-3">
      {keys.length > 0 ? (
        <div className="grid grid-cols-1 lg:grid-cols-2 gap-3">
          <div className="rounded-xl bg-slate-900 border border-slate-800 overflow-hidden">
            <div className="px-3 py-2 border-b border-slate-800 text-[11px] font-semibold uppercase tracking-wider text-rose-400 bg-rose-950/20">
              Nilai Lama (Old Values)
            </div>
            <div className="p-3 space-y-1.5 font-mono text-[11px] max-h-64 overflow-y-auto">
              {!oldValues ? (
                <div className="text-slate-500 italic">Tidak ada (CREATE / aksi baru)</div>
              ) : (
                keys.map((k) => {
                  const hasOld = Object.prototype.hasOwnProperty.call(oldObj, k);
                  if (!hasOld) return null;
                  const changed =
                    Object.prototype.hasOwnProperty.call(newObj, k) &&
                    stableJson(oldObj[k]) !== stableJson(newObj[k]);
                  const removed = !Object.prototype.hasOwnProperty.call(newObj, k);
                  return (
                    <div
                      key={k}
                      className={`px-2 py-1 rounded ${
                        changed || removed
                          ? "bg-rose-500/15 text-rose-200 border border-rose-500/30"
                          : "text-slate-400"
                      }`}
                    >
                      <span className="text-slate-300 font-semibold">{k}:</span>{" "}
                      <span className="break-all">
                        {JSON.stringify(oldObj[k], null, 2)}
                      </span>
                    </div>
                  );
                })
              )}
            </div>
          </div>

          <div className="rounded-xl bg-slate-900 border border-slate-800 overflow-hidden">
            <div className="px-3 py-2 border-b border-slate-800 text-[11px] font-semibold uppercase tracking-wider text-emerald-400 bg-emerald-950/20">
              Nilai Baru (New Values)
            </div>
            <div className="p-3 space-y-1.5 font-mono text-[11px] max-h-64 overflow-y-auto">
              {!newValues ? (
                <div className="text-slate-500 italic">Tidak ada</div>
              ) : (
                keys.map((k) => {
                  const hasNew = Object.prototype.hasOwnProperty.call(newObj, k);
                  if (!hasNew) return null;
                  const changed =
                    Object.prototype.hasOwnProperty.call(oldObj, k) &&
                    stableJson(oldObj[k]) !== stableJson(newObj[k]);
                  const added =
                    Boolean(oldValues) &&
                    !Object.prototype.hasOwnProperty.call(oldObj, k);
                  return (
                    <div
                      key={k}
                      className={`px-2 py-1 rounded ${
                        changed || added
                          ? "bg-emerald-500/15 text-emerald-200 border border-emerald-500/30"
                          : "text-slate-400"
                      }`}
                    >
                      <span className="text-slate-300 font-semibold">{k}:</span>{" "}
                      <span className="break-all">
                        {JSON.stringify(newObj[k], null, 2)}
                      </span>
                    </div>
                  );
                })
              )}
            </div>
          </div>
        </div>
      ) : (
        <div className="text-xs text-slate-500 italic">
          Tidak ada payload perubahan JSON.
        </div>
      )}

      {metadata && Object.keys(metadata).length > 0 && (
        <div className="rounded-xl bg-slate-900 border border-slate-800 p-3">
          <div className="text-[11px] font-semibold uppercase tracking-wider text-slate-400 mb-1.5">
            Metadata
          </div>
          <pre className="text-[11px] font-mono text-slate-300 whitespace-pre-wrap break-all">
            {JSON.stringify(metadata, null, 2)}
          </pre>
        </div>
      )}
    </div>
  );
};
