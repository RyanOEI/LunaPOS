import React, { useState } from "react";
import {
  ArrowUpRight,
  CheckCircle2,
  FileText,
  Plus,
} from "lucide-react";
import type { StockIssueResult } from "../../types/inventory";
import { StockIssueModal, type IssueHistoryEntry } from "./StockIssueModal";

interface StockIssueScreenProps {
  history: IssueHistoryEntry[];
  onRecordIssue: (entry: IssueHistoryEntry) => void;
}

export const StockIssueScreen: React.FC<StockIssueScreenProps> = ({
  history,
  onRecordIssue,
}) => {
  const [modalOpen, setModalOpen] = useState(false);
  const [lastResult, setLastResult] = useState<StockIssueResult | null>(null);

  const formatRupiah = (val: number) =>
    new Intl.NumberFormat("id-ID", {
      style: "currency",
      currency: "IDR",
      maximumFractionDigits: 0,
    }).format(val);

  return (
    <div className="space-y-6">
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 p-5 rounded-2xl bg-slate-900 border border-slate-800">
        <div className="flex items-start gap-3">
          <div className="p-2.5 rounded-xl bg-rose-500/15 border border-rose-500/20 text-rose-400">
            <ArrowUpRight className="w-5 h-5" />
          </div>
          <div>
            <h2 className="text-sm font-bold text-white">
              Pengeluaran Stok Non-POS
            </h2>
            <p className="text-xs text-slate-400 mt-0.5">
              Catat barang rusak, basi, sampel promosi, atau pemakaian operasional dengan pemotongan batch FIFO dan perhitungan HPP otomatis.
            </p>
          </div>
        </div>
        <button
          onClick={() => setModalOpen(true)}
          className="px-4 py-2.5 rounded-xl bg-rose-600 hover:bg-rose-500 text-white text-xs font-semibold flex items-center justify-center gap-2 transition shadow-lg shadow-rose-600/20 cursor-pointer shrink-0"
        >
          <Plus className="w-4 h-4" />
          + Catat Pengeluaran
        </button>
      </div>

      {lastResult && (
        <div className="p-4 rounded-2xl bg-emerald-500/10 border border-emerald-500/30 flex items-center justify-between gap-4 text-xs">
          <div className="flex items-center gap-3 text-emerald-300">
            <CheckCircle2 className="w-5 h-5 text-emerald-400 shrink-0" />
            <div>
              <div className="font-bold">
                Pengeluaran {lastResult.issue_number} berhasil diposting!
              </div>
              <div className="text-emerald-400/80 mt-0.5">
                Total Nilai HPP FIFO terpotong:{" "}
                {formatRupiah(Number(lastResult.total_cost_fifo))}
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
            Riwayat Pengeluaran Sesi Ini ({history.length})
          </span>
        </div>
        <div className="overflow-x-auto">
          <table className="w-full text-left text-xs">
            <thead className="bg-slate-950/60 text-slate-400 font-semibold border-b border-slate-800">
              <tr>
                <th className="px-5 py-3">No. Dokumen</th>
                <th className="px-5 py-3">Lokasi</th>
                <th className="px-5 py-3">Alasan</th>
                <th className="px-5 py-3 text-right">Total HPP FIFO</th>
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
                    Belum ada pengeluaran non-POS yang dicatat pada sesi ini.
                  </td>
                </tr>
              ) : (
                history.map((h) => (
                  <tr key={h.issue_id} className="hover:bg-slate-800/30">
                    <td className="px-5 py-3.5 font-mono font-bold text-rose-300">
                      {h.issue_number}
                      <div className="text-[10px] font-sans font-normal text-slate-500">
                        {h.item_count} item •{" "}
                        {new Date(h.created_at).toLocaleTimeString("id-ID")}
                      </div>
                    </td>
                    <td className="px-5 py-3.5">{h.location_name}</td>
                    <td className="px-5 py-3.5">{h.reason}</td>
                    <td className="px-5 py-3.5 text-right font-bold text-amber-300">
                      {formatRupiah(h.total_cost_fifo)}
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </div>

      <StockIssueModal
        isOpen={modalOpen}
        onClose={() => setModalOpen(false)}
        onSuccess={(res, entry) => {
          setLastResult(res);
          onRecordIssue(entry);
        }}
      />
    </div>
  );
};
