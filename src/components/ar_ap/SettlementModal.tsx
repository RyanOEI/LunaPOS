import React, { useEffect, useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { Banknote, CheckCircle2, X } from "lucide-react";
import { api } from "../../lib/tauri";
import type { DebtReceivableLedger } from "../../types/ar_ap";
import type { PaymentMethod } from "../../types/pos";
import { formatCurrency } from "../pos/money";

interface SettlementModalProps {
  ledger: DebtReceivableLedger | null;
  currencyCode?: string;
  onClose: () => void;
  onSuccessReceipt?: (receiptText: string, paymentNumber: string) => void;
}

const PAYMENT_METHODS: { value: PaymentMethod; label: string }[] = [
  { value: "CASH", label: "Tunai (CASH)" },
  { value: "TRANSFER", label: "Transfer Bank" },
  { value: "QRIS", label: "QRIS" },
  { value: "DEBIT_CARD", label: "Kartu Debit" },
  { value: "CREDIT_CARD", label: "Kartu Kredit" },
  { value: "OTHER", label: "Lainnya" },
];

export const SettlementModal: React.FC<SettlementModalProps> = ({
  ledger,
  currencyCode = "IDR",
  onClose,
  onSuccessReceipt,
}) => {
  const fmtMoney = (val: number) => formatCurrency(val, currencyCode);
  const queryClient = useQueryClient();
  const [amount, setAmount] = useState("");
  const [method, setMethod] = useState<PaymentMethod>("CASH");
  const [referenceNumber, setReferenceNumber] = useState("");
  const [notes, setNotes] = useState("");
  const [printReceipt, setPrintReceipt] = useState(true);
  const [openDrawer, setOpenDrawer] = useState(true);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (ledger) {
      setAmount(String(Number(ledger.remaining_amount)));
      setMethod("CASH");
      setReferenceNumber("");
      setNotes("");
      setPrintReceipt(true);
      setOpenDrawer(true);
      setError(null);
    }
  }, [ledger]);

  const payMutation = useMutation({
    mutationFn: async () => {
      if (!ledger) throw new Error("Ledger tidak dipilih");
      const numericAmt = Number(amount);
      if (Number.isNaN(numericAmt) || numericAmt <= 0) {
        throw new Error("Nominal pembayaran harus lebih dari 0");
      }
      if (numericAmt > Number(ledger.remaining_amount)) {
        throw new Error("Nominal pembayaran melebihi sisa saldo");
      }
      const res = await api.arApPay(
        {
          ledger_id: ledger.id,
          amount: numericAmt,
          payment_method: method,
          reference_number: referenceNumber.trim() || null,
          notes: notes.trim() || null,
        },
        {
          printReceipt: false,
          openDrawer: method === "CASH" && openDrawer,
        }
      );

      let receiptText: string | null = null;
      if (printReceipt) {
        try {
          const r = await api.arApPrintReceipt(res.payment_id, 80);
          receiptText = r.receipt_text;
        } catch {
          // Ignore preview failure
        }
      }
      return { res, receiptText };
    },
    onSuccess: ({ res, receiptText }) => {
      queryClient.invalidateQueries({ queryKey: ["ar-ap-list"] });
      queryClient.invalidateQueries({ queryKey: ["ar-ap-kpis"] });
      queryClient.invalidateQueries({ queryKey: ["ar-ap-detail"] });
      onClose();
      if (receiptText && onSuccessReceipt) {
        onSuccessReceipt(receiptText, res.payment_number);
      }
    },
    onError: (err) => {
      setError(String(err));
    },
  });

  if (!ledger) return null;

  const remaining = Number(ledger.remaining_amount);

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-sm p-4">
      <div className="w-full max-w-lg rounded-2xl bg-slate-900 border border-slate-800 shadow-2xl overflow-hidden">
        <div className="flex items-center justify-between px-6 py-4 border-b border-slate-800 bg-slate-950/60">
          <div className="flex items-center gap-2.5">
            <div className="p-2 rounded-xl bg-emerald-600/20 text-emerald-400">
              <Banknote className="w-5 h-5" />
            </div>
            <div>
              <h3 className="text-sm font-bold text-white">
                Pembayaran / Pelunasan {ledger.ledger_type === "PAYABLE" ? "Hutang" : "Piutang"}
              </h3>
              <p className="text-xs text-slate-400 font-mono">
                {ledger.ledger_number} • {ledger.counterparty_name}
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="p-1.5 rounded-lg text-slate-400 hover:text-white hover:bg-slate-800 cursor-pointer"
          >
            <X className="w-5 h-5" />
          </button>
        </div>

        <form
          onSubmit={(e) => {
            e.preventDefault();
            setError(null);
            payMutation.mutate();
          }}
          className="p-6 space-y-4 text-xs"
        >
          <div className="grid grid-cols-3 gap-3 p-3.5 rounded-xl bg-slate-950 border border-slate-800">
            <div>
              <span className="text-slate-400">Total Tagihan</span>
              <div className="font-bold text-white mt-0.5">
                {fmtMoney(Number(ledger.total_amount))}
              </div>
            </div>
            <div>
              <span className="text-slate-400">Sudah Dibayar</span>
              <div className="font-bold text-emerald-400 mt-0.5">
                {fmtMoney(Number(ledger.paid_amount))}
              </div>
            </div>
            <div>
              <span className="text-slate-400">Sisa Saldo</span>
              <div className="font-bold text-amber-400 mt-0.5">
                {fmtMoney(remaining)}
              </div>
            </div>
          </div>

          <div>
            <div className="flex items-center justify-between mb-1">
              <label className="font-medium text-slate-300">
                Nominal Pembayaran
              </label>
              <button
                type="button"
                onClick={() => setAmount(String(remaining))}
                className="text-[11px] font-semibold text-indigo-400 hover:text-indigo-300 cursor-pointer"
              >
                Bayar Penuh ({fmtMoney(remaining)})
              </button>
            </div>
            <input
              type="number"
              min="0.01"
              max={remaining}
              step="any"
              value={amount}
              onChange={(e) => setAmount(e.target.value)}
              required
              className="w-full px-3 py-2.5 rounded-xl bg-slate-950 border border-slate-700 text-base font-bold text-white focus:outline-none focus:border-indigo-500"
            />
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div>
              <label className="block font-medium text-slate-300 mb-1">
                Metode Pembayaran
              </label>
              <select
                value={method}
                onChange={(e) => setMethod(e.target.value as PaymentMethod)}
                className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-white"
              >
                {PAYMENT_METHODS.map((m) => (
                  <option key={m.value} value={m.value}>
                    {m.label}
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label className="block font-medium text-slate-300 mb-1">
                No. Referensi
              </label>
              <input
                type="text"
                value={referenceNumber}
                onChange={(e) => setReferenceNumber(e.target.value)}
                placeholder="No. bukti transfer / kuitansi..."
                className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-white"
              />
            </div>
          </div>

          <div>
            <label className="block font-medium text-slate-300 mb-1">
              Catatan
            </label>
            <input
              type="text"
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              placeholder="Mis. Cicilan ke-1..."
              className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-white"
            />
          </div>

          <div className="flex flex-wrap items-center gap-4 pt-1">
            <label className="flex items-center gap-2 text-slate-300 cursor-pointer">
              <input
                type="checkbox"
                checked={printReceipt}
                onChange={(e) => setPrintReceipt(e.target.checked)}
                className="rounded border-slate-700 bg-slate-950 text-indigo-600"
              />
              Cetak Kwitansi Thermal
            </label>
            {method === "CASH" && (
              <label className="flex items-center gap-2 text-slate-300 cursor-pointer">
                <input
                  type="checkbox"
                  checked={openDrawer}
                  onChange={(e) => setOpenDrawer(e.target.checked)}
                  className="rounded border-slate-700 bg-slate-950 text-indigo-600"
                />
                Buka Laci Kasir (RJ11)
              </label>
            )}
          </div>

          {error && (
            <div className="p-3 rounded-xl bg-rose-500/15 border border-rose-500/30 text-rose-300">
              {error}
            </div>
          )}

          <div className="flex items-center justify-end gap-2 pt-2">
            <button
              type="button"
              onClick={onClose}
              className="px-4 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 text-slate-300 font-semibold cursor-pointer"
            >
              Batal
            </button>
            <button
              type="submit"
              disabled={payMutation.isPending}
              className="flex items-center gap-1.5 px-5 py-2 rounded-xl bg-emerald-600 hover:bg-emerald-500 text-white font-bold cursor-pointer"
            >
              <CheckCircle2 className="w-4 h-4" />
              {payMutation.isPending ? "Menyimpan..." : "Simpan Pembayaran"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
};
