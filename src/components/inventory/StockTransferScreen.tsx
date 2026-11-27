import React, { useState } from "react";
import {
  ArrowLeftRight,
  ArrowRight,
  CheckCircle2,
  FileText,
  Plus,
} from "lucide-react";
import type { StockTransferResult } from "../../types/inventory";
import {
  StockTransferModal,
  type TransferHistoryEntry,
} from "./StockTransferModal";

interface StockTransferScreenProps {
  history: TransferHistoryEntry[];
  onRecordTransfer: (entry: TransferHistoryEntry) => void;
}

export const StockTransferScreen: React.FC<StockTransferScreenProps> = ({
  history,
  onRecordTransfer,
}) => {
  const [modalOpen, setModalOpen] = useState(false);
  const [lastResult, setLastResult] = useState<StockTransferResult | null>(
    null
  );

  return (
    <div className="space-y-6">
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 p-5 rounded-2xl bg-slate-900 border border-slate-800">
        <div className="flex items-start gap-3">
          <div className="p-2.5 rounded-xl bg-indigo-500/15 border border-indigo-500/20 text-indigo-400">
            <ArrowLeftRight className="w-5 h-5" />
          </div>
          <div>
            <h2 className="text-sm font-bold text-white">
              Transfer Stok Antar Lokasi
            </h2>
            <p className="text-xs text-slate-400 mt-0.5">
              Mutasi stok antar gudang via FIFO yang menjaga keaslian tanggal diterima, tanggal kadaluwarsa, dan HPP batch sumber.
            </p>
          </div>
        </div>
        <button
          onClick={() => setModalOpen(true)}
          className="px-4 py-2.5 rounded-xl bg-indigo-600 hover:bg-indigo-500 text-white text-xs font-semibold flex items-center justify-center gap-2 transition shadow-lg shadow-indigo-600/20 cursor-pointer shrink-0"
        >
          <Plus className="w-4 h-4" />
          + Transfer Stok Antar Gudang
        </button>
      </div>

      {lastResult && (
        <div className="p-4 rounded-2xl bg-emerald-500/10 border border-emerald-500/30 flex items-center justify-between gap-4 text-xs">
          <div className="flex items-center gap-3 text-emerald-300">
            <CheckCircle2 className="w-5 h-5 text-emerald-400 shrink-0" />
            <div>
              <div className="font-bold">
                Transfer {lastResult.transfer_number} berhasil diposting!
              </div>
              <div className="text-emerald-400/80 mt-0.5">
                Pergerakan TRANSFER_OUT &amp; TRANSFER_IN serta batch tujuan telah dibuat.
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
            Riwayat Transfer Sesi Ini ({history.length})
          </span>
        </div>
        <div className="overflow-x-auto">
          <table className="w-full text-left text-xs">
            <thead className="bg-slate-950/60 text-slate-400 font-semibold border-b border-slate-800">
              <tr>
                <th className="px-5 py-3">No. Dokumen</th>
                <th className="px-5 py-3">Rute Mutasi</th>
                <th className="px-5 py-3 text-right">Jumlah Baris Item</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-800/60 text-slate-300">
              {history.length === 0 ? (
                <tr>
                  <td
                    colSpan={3}
                    className="px-5 py-12 text-center text-slate-500"
                  >
                    <FileText className="w-8 h-8 mx-auto mb-2 opacity-40" />
                    Belum ada transfer stok antar lokasi pada sesi ini.
                  </td>
                </tr>
              ) : (
                history.map((h) => (
                  <tr key={h.transfer_id} className="hover:bg-slate-800/30">
                    <td className="px-5 py-3.5 font-mono font-bold text-indigo-300">
                      {h.transfer_number}
                      <div className="text-[10px] font-sans font-normal text-slate-500">
                        {new Date(h.created_at).toLocaleTimeString("id-ID")}
                      </div>
                    </td>
                    <td className="px-5 py-3.5">
                      <div className="inline-flex items-center gap-2">
                        <span className="px-2.5 py-1 rounded-md bg-rose-500/10 text-rose-300 border border-rose-500/20 font-medium">
                          {h.from_location_name}
                        </span>
                        <ArrowRight className="w-3.5 h-3.5 text-slate-500" />
                        <span className="px-2.5 py-1 rounded-md bg-emerald-500/10 text-emerald-300 border border-emerald-500/20 font-medium">
                          {h.to_location_name}
                        </span>
                      </div>
                    </td>
                    <td className="px-5 py-3.5 text-right font-semibold text-white">
                      {h.item_count} item
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </div>

      <StockTransferModal
        isOpen={modalOpen}
        onClose={() => setModalOpen(false)}
        onSuccess={(res, entry) => {
          setLastResult(res);
          onRecordTransfer(entry);
        }}
      />
    </div>
  );
};
