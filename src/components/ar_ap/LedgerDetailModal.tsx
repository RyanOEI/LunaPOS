import React, { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import { History, Printer, X } from "lucide-react";
import { api } from "../../lib/tauri";
import type { DebtReceivableLedgerDetail } from "../../types/ar_ap";
import { formatCurrency } from "../pos/money";

interface LedgerDetailModalProps {
  ledgerId: string | null;
  currencyCode?: string;
  onClose: () => void;
}

export const LedgerDetailModal: React.FC<LedgerDetailModalProps> = ({
  ledgerId,
  currencyCode = "IDR",
  onClose,
}) => {
  const fmtMoney = (val: number) => formatCurrency(val, currencyCode);
  const [receiptPreview, setReceiptPreview] = useState<string | null>(null);
  const [printStatus, setPrintStatus] = useState<string | null>(null);

  const { data, isLoading } = useQuery<DebtReceivableLedgerDetail>({
    queryKey: ["ar-ap-detail", ledgerId],
    queryFn: () => api.arApGet(ledgerId!),
    enabled: !!ledgerId,
  });

  if (!ledgerId) return null;

  const handlePrintPayment = async (paymentId: string) => {
    try {
      const res = await api.arApPrintReceipt(paymentId, null);
      setReceiptPreview(res.receipt_text);
      setPrintStatus(res.message);
    } catch (e) {
      setPrintStatus(String(e));
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-sm p-4">
      <div className="w-full max-w-2xl rounded-2xl bg-slate-900 border border-slate-800 shadow-2xl overflow-hidden max-h-[88vh] flex flex-col">
        <div className="flex items-center justify-between px-6 py-4 border-b border-slate-800 bg-slate-950/60">
          <div className="flex items-center gap-2.5">
            <div className="p-2 rounded-xl bg-indigo-600/20 text-indigo-400">
              <History className="w-5 h-5" />
            </div>
            <div>
              <h3 className="text-sm font-bold text-white">
                Detail &amp; Riwayat Cicilan
              </h3>
              {data && (
                <p className="text-xs text-slate-400 font-mono">
                  {data.ledger.ledger_number} • {data.ledger.counterparty_name}
                </p>
              )}
            </div>
          </div>
          <button
            type="button"
            onClick={() => {
              setReceiptPreview(null);
              setPrintStatus(null);
              onClose();
            }}
            className="p-1.5 rounded-lg text-slate-400 hover:text-white hover:bg-slate-800 cursor-pointer"
          >
            <X className="w-5 h-5" />
          </button>
        </div>

        <div className="p-6 overflow-y-auto space-y-4 text-xs">
          {isLoading || !data ? (
            <div className="py-8 text-center text-slate-400">
              Memuat detail ledger...
            </div>
          ) : (
            <>
              <div className="grid grid-cols-2 sm:grid-cols-4 gap-3 p-4 rounded-xl bg-slate-950 border border-slate-800">
                <div>
                  <span className="text-slate-400">Jenis / Ref</span>
                  <div className="font-semibold text-white mt-0.5">
                    {data.ledger.ledger_type} ({data.ledger.reference_type})
                  </div>
                </div>
                <div>
                  <span className="text-slate-400">Total Tagihan</span>
                  <div className="font-bold text-white mt-0.5">
                    {fmtMoney(Number(data.ledger.total_amount))}
                  </div>
                </div>
                <div>
                  <span className="text-slate-400">Total Terbayar</span>
                  <div className="font-bold text-emerald-400 mt-0.5">
                    {fmtMoney(Number(data.ledger.paid_amount))}
                  </div>
                </div>
                <div>
                  <span className="text-slate-400">Sisa Saldo</span>
                  <div className="font-bold text-amber-400 mt-0.5">
                    {fmtMoney(Number(data.ledger.remaining_amount))}
                  </div>
                </div>
              </div>

              {data.ledger.notes && (
                <div className="p-3 rounded-xl bg-slate-950/60 border border-slate-800 text-slate-300">
                  Catatan: {data.ledger.notes}
                </div>
              )}

              <div>
                <h4 className="font-semibold text-slate-300 mb-2">
                  Riwayat Pembayaran ({data.payments.length})
                </h4>
                {data.payments.length === 0 ? (
                  <div className="p-6 text-center rounded-xl border border-dashed border-slate-800 text-slate-500">
                    Belum ada riwayat cicilan tercatat pada tabel pembayaran AR/AP.
                  </div>
                ) : (
                  <div className="rounded-xl border border-slate-800 overflow-hidden divide-y divide-slate-800">
                    {data.payments.map((p) => (
                      <div
                        key={p.id}
                        className="p-3.5 bg-slate-950/50 flex items-center justify-between gap-3"
                      >
                        <div>
                          <div className="flex items-center gap-2">
                            <span className="font-mono font-bold text-white">
                              {p.payment_number}
                            </span>
                            <span className="px-2 py-0.5 rounded bg-slate-800 text-[10px] font-semibold text-indigo-300">
                              {p.payment_method}
                            </span>
                          </div>
                          <div className="text-[11px] text-slate-400 mt-0.5">
                            {new Date(p.payment_date).toLocaleString("id-ID")}
                            {p.reference_number
                              ? ` • Ref: ${p.reference_number}`
                              : ""}
                            {p.notes ? ` • ${p.notes}` : ""}
                          </div>
                        </div>
                        <div className="flex items-center gap-3">
                          <span className="font-mono font-bold text-emerald-400 text-sm">
                            {fmtMoney(Number(p.amount))}
                          </span>
                          <button
                            type="button"
                            onClick={() => handlePrintPayment(p.id)}
                            className="p-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-indigo-300 cursor-pointer"
                            title="Cetak Kwitansi"
                          >
                            <Printer className="w-4 h-4" />
                          </button>
                        </div>
                      </div>
                    ))}
                  </div>
                )}
              </div>

              {printStatus && (
                <div className="p-2.5 rounded-xl bg-indigo-500/15 border border-indigo-500/30 text-indigo-300">
                  {printStatus}
                </div>
              )}

              {receiptPreview && (
                <pre className="p-4 rounded-xl bg-white text-slate-900 font-mono text-[11px] whitespace-pre overflow-x-auto">
                  {receiptPreview}
                </pre>
              )}
            </>
          )}
        </div>
      </div>
    </div>
  );
};
