import React, { useEffect, useState } from "react";
import {
  ArrowDownLeft,
  CheckCircle2,
  FileText,
  Plus,
} from "lucide-react";
import type { StockReceiptResult } from "../../types/inventory";
import {
  StockReceiptModal,
  type ReceiptHistoryEntry,
} from "./StockReceiptModal";

interface StockReceiptScreenProps {
  history: ReceiptHistoryEntry[];
  onRecordReceipt: (entry: ReceiptHistoryEntry) => void;
  prefillProductId?: string | null;
  onClearPrefill?: () => void;
}

export const StockReceiptScreen: React.FC<StockReceiptScreenProps> = ({
  history,
  onRecordReceipt,
  prefillProductId,
  onClearPrefill,
}) => {
  const [modalOpen, setModalOpen] = useState(false);
  const [lastResult, setLastResult] = useState<StockReceiptResult | null>(null);

  useEffect(() => {
    if (prefillProductId) {
      setModalOpen(true);
    }
  }, [prefillProductId]);

  const formatRupiah = (val: number) =>
    new Intl.NumberFormat("id-ID", {
      style: "currency",
      currency: "IDR",
      maximumFractionDigits: 0,
    }).format(val);

  const handleClose = () => {
    setModalOpen(false);
    if (onClearPrefill) onClearPrefill();
  };

  const handleSuccess = (
    result: StockReceiptResult,
    entry: ReceiptHistoryEntry
  ) => {
    setLastResult(result);
    onRecordReceipt(entry);
    if (onClearPrefill) onClearPrefill();
  };

  return (
    <div className="space-y-6">
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 p-5 rounded-2xl bg-slate-900 border border-slate-800">
        <div className="flex items-start gap-3">
          <div className="p-2.5 rounded-xl bg-emerald-500/15 border border-emerald-500/20 text-emerald-400">
            <ArrowDownLeft className="w-5 h-5" />
          </div>
          <div>
            <h2 className="text-sm font-bold text-white">
              Penerimaan Barang & Pembelian Supplier
            </h2>
            <p className="text-xs text-slate-400 mt-0.5">
              Setiap penerimaan menciptakan batch FIFO baru dan otomatis menerbitkan Buku Besar Hutang (PAYABLE) untuk metode CREDIT/PARTIAL.
            </p>
          </div>
        </div>
        <button
          onClick={() => setModalOpen(true)}
          className="px-4 py-2.5 rounded-xl bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-semibold flex items-center justify-center gap-2 transition shadow-lg shadow-emerald-600/20 cursor-pointer shrink-0"
        >
          <Plus className="w-4 h-4" />
          + Terima Barang Baru
        </button>
      </div>

      {lastResult && (
        <div className="p-4 rounded-2xl bg-emerald-500/10 border border-emerald-500/30 flex items-center justify-between gap-4 text-xs">
          <div className="flex items-center gap-3 text-emerald-300">
            <CheckCircle2 className="w-5 h-5 text-emerald-400 shrink-0" />
            <div>
              <div className="font-bold">
                Penerimaan {lastResult.receipt_number} berhasil diposting!
              </div>
              <div className="text-emerald-400/80 mt-0.5">
                Total: {formatRupiah(Number(lastResult.total_amount))}
                {lastResult.ledger_id &&
                  " • Buku Besar Hutang (PAYABLE) otomatis dibuat."}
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

      {/* Session Receipts Table */}
      <div className="rounded-2xl bg-slate-900 border border-slate-800 overflow-hidden">
        <div className="px-5 py-3.5 border-b border-slate-800 flex items-center justify-between">
          <span className="text-xs font-bold text-white">
            Riwayat Penerimaan Sesi Ini ({history.length})
          </span>
        </div>
        <div className="overflow-x-auto">
          <table className="w-full text-left text-xs">
            <thead className="bg-slate-950/60 text-slate-400 font-semibold border-b border-slate-800">
              <tr>
                <th className="px-5 py-3">No. Dokumen</th>
                <th className="px-5 py-3">Lokasi</th>
                <th className="px-5 py-3">Supplier</th>
                <th className="px-5 py-3">Pembayaran</th>
                <th className="px-5 py-3 text-right">Total</th>
                <th className="px-5 py-3 text-right">Dibayar</th>
                <th className="px-5 py-3">Status Hutang</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-800/60 text-slate-300">
              {history.length === 0 ? (
                <tr>
                  <td
                    colSpan={7}
                    className="px-5 py-12 text-center text-slate-500"
                  >
                    <FileText className="w-8 h-8 mx-auto mb-2 opacity-40" />
                    Belum ada penerimaan barang yang dicatat pada sesi ini. Klik{" "}
                    <strong className="text-slate-300">+ Terima Barang Baru</strong>{" "}
                    untuk memulai.
                  </td>
                </tr>
              ) : (
                history.map((h) => (
                  <tr key={h.receipt_id} className="hover:bg-slate-800/30">
                    <td className="px-5 py-3.5 font-mono font-bold text-indigo-300">
                      {h.receipt_number}
                      <div className="text-[10px] font-sans font-normal text-slate-500">
                        {h.item_count} item •{" "}
                        {new Date(h.created_at).toLocaleTimeString("id-ID")}
                      </div>
                    </td>
                    <td className="px-5 py-3.5">{h.location_name}</td>
                    <td className="px-5 py-3.5">
                      {h.supplier_name || (
                        <span className="text-slate-500">-</span>
                      )}
                    </td>
                    <td className="px-5 py-3.5">
                      <span className="px-2 py-0.5 rounded-md bg-slate-800 text-slate-200 font-semibold text-[11px]">
                        {h.payment_type}
                      </span>
                    </td>
                    <td className="px-5 py-3.5 text-right font-bold text-white">
                      {formatRupiah(h.total_amount)}
                    </td>
                    <td className="px-5 py-3.5 text-right text-emerald-400">
                      {formatRupiah(h.paid_amount)}
                    </td>
                    <td className="px-5 py-3.5">
                      {h.ledger_id ? (
                        <span className="px-2 py-0.5 rounded-md bg-amber-500/15 border border-amber-500/30 text-amber-300 text-[11px] font-semibold">
                          PAYABLE Terbit
                        </span>
                      ) : (
                        <span className="px-2 py-0.5 rounded-md bg-emerald-500/10 text-emerald-400 text-[11px]">
                          Lunas / Non-AP
                        </span>
                      )}
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </div>

      <StockReceiptModal
        isOpen={modalOpen}
        prefillProductId={prefillProductId}
        onClose={handleClose}
        onSuccess={handleSuccess}
      />
    </div>
  );
};
