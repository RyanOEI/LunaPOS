import React, { useState } from "react";
import { CheckCircle2, FileText, Plus, Sliders } from "lucide-react";
import type { StockAdjustmentResult } from "../../types/inventory";
import {
  StockAdjustmentModal,
  type AdjustmentHistoryEntry,
} from "./StockAdjustmentModal";

interface StockAdjustmentScreenProps {
  history: AdjustmentHistoryEntry[];
  onRecordAdjustment: (entry: AdjustmentHistoryEntry) => void;
}

export const StockAdjustmentScreen: React.FC<StockAdjustmentScreenProps> = ({
  history,
  onRecordAdjustment,
}) => {
  const [modalOpen, setModalOpen] = useState(false);
  const [lastResult, setLastResult] = useState<StockAdjustmentResult | null>(
    null
  );

  return (
    <div className="space-y-6">
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 p-5 rounded-2xl bg-slate-900 border border-slate-800">
        <div className="flex items-start gap-3">
          <div className="p-2.5 rounded-xl bg-amber-500/15 border border-amber-500/20 text-amber-400">
            <Sliders className="w-5 h-5" />
          </div>
          <div>
            <h2 className="text-sm font-bold text-white">
              Penyesuaian Stok & Stock Opname
            </h2>
            <p className="text-xs text-slate-400 mt-0.5">
              Sesuaikan selisih stok fisik: IN menambah batch baru dengan HPP dasar, OUT memotong batch tertentu atau otomatis via FIFO.
            </p>
          </div>
        </div>
        <button
          onClick={() => setModalOpen(true)}
          className="px-4 py-2.5 rounded-xl bg-amber-600 hover:bg-amber-500 text-white text-xs font-semibold flex items-center justify-center gap-2 transition shadow-lg shadow-amber-600/20 cursor-pointer shrink-0"
        >
          <Plus className="w-4 h-4" />
          + Penyesuaian / Stock Opname
        </button>
      </div>

      {lastResult && (
        <div className="p-4 rounded-2xl bg-emerald-500/10 border border-emerald-500/30 flex items-center justify-between gap-4 text-xs">
          <div className="flex items-center gap-3 text-emerald-300">
            <CheckCircle2 className="w-5 h-5 text-emerald-400 shrink-0" />
            <div>
              <div className="font-bold">
                Penyesuaian {lastResult.adjustment_number} berhasil diposting!
              </div>
              <div className="text-emerald-400/80 mt-0.5">
                Mutasi stok dan pergerakan batch telah tercatat dalam transaksi atomik.
              </div>
            </div>
          </div>
          <button
            onClick={() => setLastResult(null)}
            className="text-emerald-300 hover:text-white text-xs underline cursor-pointer"
          >
            Tutup
          </button>
        </div>
      )}

      <div className="rounded-2xl bg-slate-900 border border-slate-800 overflow-hidden">
        <div className="px-5 py-3.5 border-b border-slate-800">
          <span className="text-xs font-bold text-white">
            Riwayat Penyesuaian Sesi Ini ({history.length})
          </span>
        </div>
        <div className="overflow-x-auto">
          <table className="w-full text-left text-xs">
            <thead className="bg-slate-950/60 text-slate-400 font-semibold border-b border-slate-800">
              <tr>
                <th className="px-5 py-3">No. Dokumen</th>
                <th className="px-5 py-3">Lokasi</th>
                <th className="px-5 py-3">Alasan</th>
                <th className="px-5 py-3">Ringkasan Arah</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-800/60 text-slate-300">
              {history.length === 0 ? (
                <tr>
                  <td
                    colSpan={4}
                    className="px-5 py-12 text-center text-slate-500"
                  >
                    <FileText className="w-8 h-8 mx-auto mb-2 opacity-40" />
                    Belum ada penyesuaian stok yang dicatat pada sesi ini.
                  </td>
                </tr>
              ) : (
                history.map((h) => (
                  <tr key={h.adjustment_id} className="hover:bg-slate-800/30">
                    <td className="px-5 py-3.5 font-mono font-bold text-amber-300">
                      {h.adjustment_number}
                      <div className="text-[10px] font-sans font-normal text-slate-500">
                        {new Date(h.created_at).toLocaleTimeString("id-ID")}
                      </div>
                    </td>
                    <td className="px-5 py-3.5">{h.location_name}</td>
                    <td className="px-5 py-3.5">{h.reason}</td>
                    <td className="px-5 py-3.5">
                      <div className="flex items-center gap-2">
                        {h.in_count > 0 && (
                          <span className="px-2 py-0.5 rounded-md bg-emerald-500/15 text-emerald-300 text-[11px] font-semibold">
                            +{h.in_count} IN
                          </span>
                        )}
                        {h.out_count > 0 && (
                          <span className="px-2 py-0.5 rounded-md bg-rose-500/15 text-rose-300 text-[11px] font-semibold">
                            -{h.out_count} OUT
                          </span>
                        )}
                      </div>
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </div>

      <StockAdjustmentModal
        isOpen={modalOpen}
        onClose={() => setModalOpen(false)}
        onSuccess={(res, entry) => {
          setLastResult(res);
          onRecordAdjustment(entry);
        }}
      />
    </div>
  );
};
