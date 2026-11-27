import React, { useEffect, useState } from "react";
import {
  Banknote,
  CreditCard,
  Plus,
  QrCode,
  Receipt,
  Trash2,
  UserCheck,
  X,
} from "lucide-react";
import type { PaymentMethod, PosPaymentInput } from "../../types/pos";
import { addMoney, formatCurrency, roundMoney, subMoney, toCents } from "./money";

export type PaymentTabMode = "SINGLE" | "SPLIT" | "CREDIT";

interface PaymentModalProps {
  isOpen: boolean;
  onClose: () => void;
  subtotal: number;
  invoiceDiscount: number;
  taxRatePercent: number;
  taxAmount: number;
  grandTotal: number;
  initialCustomerName: string;
  initialCustomerPhone: string;
  initialNotes: string;
  isSubmitting: boolean;
  error: string | null;
  currencyCode?: string;
  onConfirm: (payload: {
    customerName: string;
    customerPhone: string;
    dueDate: string | null;
    notes: string;
    payments: PosPaymentInput[];
  }) => void;
}

const PAYMENT_METHODS: { value: PaymentMethod; label: string }[] = [
  { value: "CASH", label: "Tunai (CASH)" },
  { value: "QRIS", label: "QRIS" },
  { value: "TRANSFER", label: "Transfer Bank" },
  { value: "DEBIT_CARD", label: "Kartu Debit" },
  { value: "CREDIT_CARD", label: "Kartu Kredit" },
  { value: "OTHER", label: "Lainnya" },
];

export const PaymentModal: React.FC<PaymentModalProps> = ({
  isOpen,
  onClose,
  subtotal,
  invoiceDiscount,
  taxRatePercent,
  taxAmount,
  grandTotal,
  initialCustomerName,
  initialCustomerPhone,
  initialNotes,
  isSubmitting,
  error,
  currencyCode = "IDR",
  onConfirm,
}) => {
  const fmtMoney = (val: number) => formatCurrency(val, currencyCode);
  const [mode, setMode] = useState<PaymentTabMode>("SINGLE");
  const [singleMethod, setSingleMethod] = useState<PaymentMethod>("CASH");
  const [singleAmount, setSingleAmount] = useState<string>(
    String(roundMoney(grandTotal))
  );
  const [singleRef, setSingleRef] = useState<string>("");

  const [splitLegs, setSplitLegs] = useState<
    { id: string; method: PaymentMethod; amount: string; ref: string }[]
  >([
    {
      id: "leg-1",
      method: "CASH",
      amount: String(roundMoney(grandTotal)),
      ref: "",
    },
  ]);

  const [creditType, setCreditType] = useState<"UNPAID" | "PARTIAL">("UNPAID");
  const [dpMethod, setDpMethod] = useState<PaymentMethod>("CASH");
  const [dpAmount, setDpAmount] = useState<string>("0");
  const [dpRef, setDpRef] = useState<string>("");

  const [customerName, setCustomerName] = useState(initialCustomerName);
  const [customerPhone, setCustomerPhone] = useState(initialCustomerPhone);
  const [dueDate, setDueDate] = useState<string>(() => {
    const d = new Date();
    d.setDate(d.getDate() + 14);
    return d.toISOString().slice(0, 10);
  });
  const [notes, setNotes] = useState(initialNotes);
  const [localError, setLocalError] = useState<string | null>(null);

  useEffect(() => {
    if (isOpen) {
      setMode("SINGLE");
      setSingleMethod("CASH");
      setSingleAmount(String(grandTotal));
      setSingleRef("");
      setSplitLegs([
        {
          id: `leg-${Date.now()}`,
          method: "CASH",
          amount: String(grandTotal),
          ref: "",
        },
      ]);
      setCreditType("UNPAID");
      setDpMethod("CASH");
      setDpAmount("0");
      setDpRef("");
      setCustomerName(initialCustomerName);
      setCustomerPhone(initialCustomerPhone);
      setNotes(initialNotes);
      setLocalError(null);
    }
  }, [isOpen, grandTotal, initialCustomerName, initialCustomerPhone, initialNotes]);

  if (!isOpen) return null;

  const grandTotalRounded = roundMoney(grandTotal);
  const grandTotalCents = toCents(grandTotalRounded);

  const singleNumeric = Math.max(0, roundMoney(singleAmount || 0));
  const singleNumericCents = toCents(singleNumeric);
  const singleChange =
    singleMethod === "CASH"
      ? Math.max(0, subMoney(singleNumeric, grandTotalRounded))
      : 0;

  const splitTotal = splitLegs.reduce(
    (acc, l) => addMoney(acc, Math.max(0, roundMoney(l.amount || 0))),
    0
  );
  const splitTotalCents = toCents(splitTotal);
  const splitCash = splitLegs
    .filter((l) => l.method === "CASH")
    .reduce(
      (acc, l) => addMoney(acc, Math.max(0, roundMoney(l.amount || 0))),
      0
    );
  const splitCashCents = toCents(splitCash);
  const splitDiff = subMoney(splitTotal, grandTotalRounded);
  const splitDiffCents = splitTotalCents - grandTotalCents;

  const handleAddSplitLeg = () => {
    const remaining = Math.max(0, subMoney(grandTotalRounded, splitTotal));
    setSplitLegs((prev) => [
      ...prev,
      {
        id: `leg-${Date.now()}-${Math.random()}`,
        method: "QRIS",
        amount: String(remaining),
        ref: "",
      },
    ]);
  };

  const handleSubmit = (e: React.FormEvent) => {
    e.preventDefault();
    setLocalError(null);

    if (mode === "SINGLE") {
      if (grandTotalCents > 0n && singleNumericCents < grandTotalCents) {
        setLocalError(
          "Nominal bayar kurang dari Grand Total. Gunakan mode Piutang untuk pembayaran sebagian."
        );
        return;
      }
      if (singleMethod !== "CASH" && singleNumericCents > grandTotalCents) {
        setLocalError(
          "Pembayaran non-tunai tidak boleh melebihi Grand Total."
        );
        return;
      }
      const payments: PosPaymentInput[] =
        singleNumericCents > 0n
          ? [
              {
                payment_method: singleMethod,
                amount: singleNumeric,
                reference_number: singleRef.trim() || null,
              },
            ]
          : [];
      onConfirm({
        customerName,
        customerPhone,
        dueDate: null,
        notes,
        payments,
      });
      return;
    }

    if (mode === "SPLIT") {
      const validLegs = splitLegs
        .map((l) => ({
          payment_method: l.method,
          amount: roundMoney(l.amount || 0),
          reference_number: l.ref.trim() || null,
        }))
        .filter((l) => toCents(l.amount) > 0n);

      if (grandTotalCents > 0n && splitTotalCents < grandTotalCents) {
        setLocalError(
          "Total split payment masih kurang dari Grand Total."
        );
        return;
      }
      if (splitDiffCents > splitCashCents) {
        setLocalError(
          "Kelebihan pembayaran melebihi nominal Tunai (CASH). Non-tunai tidak dapat memberi kembalian."
        );
        return;
      }
      onConfirm({
        customerName,
        customerPhone,
        dueDate: null,
        notes,
        payments: validLegs,
      });
      return;
    }

    // CREDIT / PIUTANG
    if (!customerName.trim()) {
      setLocalError(
        "Nama pelanggan wajib diisi untuk transaksi Piutang (UNPAID / PARTIAL)."
      );
      return;
    }
    const dpVal = creditType === "PARTIAL" ? roundMoney(dpAmount || 0) : 0;
    const dpValCents = toCents(dpVal);
    if (
      creditType === "PARTIAL" &&
      (dpValCents <= 0n || dpValCents >= grandTotalCents)
    ) {
      setLocalError(
        "Uang muka (DP) harus lebih dari 0 dan kurang dari Grand Total."
      );
      return;
    }
    const payments: PosPaymentInput[] =
      creditType === "PARTIAL"
        ? [
            {
              payment_method: dpMethod,
              amount: dpVal,
              reference_number: dpRef.trim() || null,
            },
          ]
        : [];
    onConfirm({
      customerName,
      customerPhone,
      dueDate: dueDate || null,
      notes,
      payments,
    });
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-sm p-4">
      <div className="w-full max-w-2xl rounded-2xl bg-slate-900 border border-slate-800 shadow-2xl overflow-hidden max-h-[92vh] flex flex-col">
        {/* Header */}
        <div className="flex items-center justify-between px-6 py-4 border-b border-slate-800 bg-slate-950/60">
          <div className="flex items-center gap-2.5">
            <div className="p-2 rounded-xl bg-indigo-600/20 text-indigo-400">
              <Receipt className="w-5 h-5" />
            </div>
            <div>
              <h3 className="text-base font-bold text-white">
                Pembayaran &amp; Checkout
              </h3>
              <p className="text-xs text-slate-400">
                Pilih metode pembayaran tunggal, split, atau piutang pelanggan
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

        <form onSubmit={handleSubmit} className="overflow-y-auto p-6 space-y-5">
          {/* Totals Banner */}
          <div className="p-4 rounded-xl bg-slate-950 border border-slate-800 grid grid-cols-2 sm:grid-cols-4 gap-3 text-xs">
            <div>
              <span className="text-slate-400">Subtotal</span>
              <div className="font-semibold text-white mt-0.5">
                {fmtMoney(subtotal)}
              </div>
            </div>
            <div>
              <span className="text-slate-400">Diskon Faktur</span>
              <div className="font-semibold text-amber-400 mt-0.5">
                -{fmtMoney(invoiceDiscount)}
              </div>
            </div>
            <div>
              <span className="text-slate-400">PPN ({taxRatePercent}%)</span>
              <div className="font-semibold text-slate-200 mt-0.5">
                {fmtMoney(taxAmount)}
              </div>
            </div>
            <div>
              <span className="text-slate-400">Grand Total</span>
              <div className="text-base font-bold text-emerald-400 mt-0.5">
                {fmtMoney(grandTotal)}
              </div>
            </div>
          </div>

          {/* Mode Tabs */}
          <div className="grid grid-cols-3 gap-2 p-1 rounded-xl bg-slate-950 border border-slate-800">
            <button
              type="button"
              onClick={() => setMode("SINGLE")}
              className={`flex items-center justify-center gap-1.5 py-2 rounded-lg text-xs font-semibold transition cursor-pointer ${
                mode === "SINGLE"
                  ? "bg-indigo-600 text-white"
                  : "text-slate-400 hover:text-white"
              }`}
            >
              <Banknote className="w-4 h-4" />
              Tunai / Non-Tunai
            </button>
            <button
              type="button"
              onClick={() => setMode("SPLIT")}
              className={`flex items-center justify-center gap-1.5 py-2 rounded-lg text-xs font-semibold transition cursor-pointer ${
                mode === "SPLIT"
                  ? "bg-indigo-600 text-white"
                  : "text-slate-400 hover:text-white"
              }`}
            >
              <CreditCard className="w-4 h-4" />
              Split Payment
            </button>
            <button
              type="button"
              onClick={() => setMode("CREDIT")}
              className={`flex items-center justify-center gap-1.5 py-2 rounded-lg text-xs font-semibold transition cursor-pointer ${
                mode === "CREDIT"
                  ? "bg-amber-600 text-white"
                  : "text-slate-400 hover:text-white"
              }`}
            >
              <UserCheck className="w-4 h-4" />
              Piutang / Kredit
            </button>
          </div>

          {/* Mode Body */}
          {mode === "SINGLE" && (
            <div className="space-y-4">
              <div className="grid grid-cols-3 sm:grid-cols-6 gap-2">
                {PAYMENT_METHODS.map((m) => (
                  <button
                    key={m.value}
                    type="button"
                    onClick={() => {
                      setSingleMethod(m.value);
                      if (m.value !== "CASH") {
                        setSingleAmount(String(grandTotal));
                      }
                    }}
                    className={`px-2 py-2 rounded-xl border text-[11px] font-semibold transition cursor-pointer ${
                      singleMethod === m.value
                        ? "bg-indigo-600/20 border-indigo-500 text-indigo-300"
                        : "bg-slate-950 border-slate-800 text-slate-400 hover:border-slate-700"
                    }`}
                  >
                    {m.value === "CASH"
                      ? "Tunai"
                      : m.value === "DEBIT_CARD"
                      ? "Debit"
                      : m.value === "CREDIT_CARD"
                      ? "Kredit"
                      : m.value}
                  </button>
                ))}
              </div>

              {singleMethod === "CASH" && (
                <div className="flex flex-wrap gap-2">
                  {[
                    { label: "Uang Pas", val: grandTotal },
                    { label: "Rp 10.000", val: 10000 },
                    { label: "Rp 20.000", val: 20000 },
                    { label: "Rp 50.000", val: 50000 },
                    { label: "Rp 100.000", val: 100000 },
                    { label: "Rp 200.000", val: 200000 },
                  ].map((q) => (
                    <button
                      key={q.label}
                      type="button"
                      onClick={() => setSingleAmount(String(q.val))}
                      className="px-3 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-xs font-semibold text-slate-200 border border-slate-700 cursor-pointer"
                    >
                      {q.label}
                    </button>
                  ))}
                </div>
              )}

              <div className="grid grid-cols-1 sm:grid-cols-2 gap-4">
                <div>
                  <label className="block text-xs font-medium text-slate-300 mb-1">
                    Nominal Dibayar
                  </label>
                  <input
                    type="number"
                    min="0"
                    step="any"
                    value={singleAmount}
                    onChange={(e) => setSingleAmount(e.target.value)}
                    autoFocus
                    className="w-full px-3 py-2.5 rounded-xl bg-slate-950 border border-slate-700 text-lg font-bold text-white focus:outline-none focus:border-indigo-500"
                  />
                </div>
                {singleMethod === "CASH" ? (
                  <div className="p-3 rounded-xl bg-emerald-950/30 border border-emerald-500/30 flex flex-col justify-center">
                    <span className="text-[11px] text-emerald-300 font-medium">
                      Kembalian
                    </span>
                    <span className="text-xl font-bold text-emerald-400">
                      {fmtMoney(singleChange)}
                    </span>
                  </div>
                ) : (
                  <div>
                    <label className="block text-xs font-medium text-slate-300 mb-1">
                      Nomor Referensi / Approval
                    </label>
                    <input
                      type="text"
                      value={singleRef}
                      onChange={(e) => setSingleRef(e.target.value)}
                      placeholder="Opsional (mis. QR-123 / EDC)"
                      className="w-full px-3 py-2.5 rounded-xl bg-slate-950 border border-slate-700 text-sm text-white focus:outline-none focus:border-indigo-500"
                    />
                  </div>
                )}
              </div>
            </div>
          )}

          {mode === "SPLIT" && (
            <div className="space-y-3">
              {splitLegs.map((leg) => (
                <div
                  key={leg.id}
                  className="grid grid-cols-12 gap-2 items-center bg-slate-950 p-2.5 rounded-xl border border-slate-800"
                >
                  <select
                    value={leg.method}
                    onChange={(e) =>
                      setSplitLegs((prev) =>
                        prev.map((x) =>
                          x.id === leg.id
                            ? { ...x, method: e.target.value as PaymentMethod }
                            : x
                        )
                      )
                    }
                    className="col-span-4 px-2.5 py-2 rounded-lg bg-slate-900 border border-slate-700 text-xs text-white"
                  >
                    {PAYMENT_METHODS.map((m) => (
                      <option key={m.value} value={m.value}>
                        {m.label}
                      </option>
                    ))}
                  </select>
                  <input
                    type="number"
                    min="0"
                    step="any"
                    value={leg.amount}
                    onChange={(e) =>
                      setSplitLegs((prev) =>
                        prev.map((x) =>
                          x.id === leg.id ? { ...x, amount: e.target.value } : x
                        )
                      )
                    }
                    placeholder="Nominal"
                    className="col-span-4 px-2.5 py-2 rounded-lg bg-slate-900 border border-slate-700 text-xs font-semibold text-white"
                  />
                  <input
                    type="text"
                    value={leg.ref}
                    onChange={(e) =>
                      setSplitLegs((prev) =>
                        prev.map((x) =>
                          x.id === leg.id ? { ...x, ref: e.target.value } : x
                        )
                      )
                    }
                    placeholder="Ref (opsional)"
                    className="col-span-3 px-2.5 py-2 rounded-lg bg-slate-900 border border-slate-700 text-xs text-slate-300"
                  />
                  <button
                    type="button"
                    disabled={splitLegs.length <= 1}
                    onClick={() =>
                      setSplitLegs((prev) => prev.filter((x) => x.id !== leg.id))
                    }
                    className="col-span-1 flex justify-center p-1.5 text-rose-400 hover:bg-rose-500/20 rounded-lg disabled:opacity-30 cursor-pointer"
                  >
                    <Trash2 className="w-4 h-4" />
                  </button>
                </div>
              ))}

              <div className="flex items-center justify-between">
                <button
                  type="button"
                  onClick={handleAddSplitLeg}
                  className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-xs font-semibold text-indigo-300 cursor-pointer"
                >
                  <Plus className="w-3.5 h-3.5" />
                  Tambah Metode
                </button>
                <div className="text-xs text-right">
                  <span className="text-slate-400 mr-2">
                    Total Terinput: {fmtMoney(splitTotal)}
                  </span>
                  {splitDiff < 0 ? (
                    <span className="font-bold text-rose-400">
                      Kurang {fmtMoney(Math.abs(splitDiff))}
                    </span>
                  ) : (
                    <span className="font-bold text-emerald-400">
                      Kembalian {fmtMoney(splitDiff)}
                    </span>
                  )}
                </div>
              </div>
            </div>
          )}

          {mode === "CREDIT" && (
            <div className="space-y-4 p-4 rounded-xl bg-amber-950/20 border border-amber-500/30">
              <div className="flex gap-2">
                <button
                  type="button"
                  onClick={() => setCreditType("UNPAID")}
                  className={`flex-1 py-2 rounded-lg text-xs font-semibold border cursor-pointer ${
                    creditType === "UNPAID"
                      ? "bg-amber-600 border-amber-500 text-white"
                      : "bg-slate-950 border-slate-800 text-slate-400"
                  }`}
                >
                  Belum Bayar (UNPAID / Rp 0)
                </button>
                <button
                  type="button"
                  onClick={() => setCreditType("PARTIAL")}
                  className={`flex-1 py-2 rounded-lg text-xs font-semibold border cursor-pointer ${
                    creditType === "PARTIAL"
                      ? "bg-amber-600 border-amber-500 text-white"
                      : "bg-slate-950 border-slate-800 text-slate-400"
                  }`}
                >
                  Bayar Sebagian (PARTIAL / DP)
                </button>
              </div>

              {creditType === "PARTIAL" && (
                <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
                  <div>
                    <label className="block text-xs text-slate-300 mb-1">
                      Metode DP
                    </label>
                    <select
                      value={dpMethod}
                      onChange={(e) =>
                        setDpMethod(e.target.value as PaymentMethod)
                      }
                      className="w-full px-3 py-2 rounded-lg bg-slate-950 border border-slate-700 text-xs text-white"
                    >
                      {PAYMENT_METHODS.map((m) => (
                        <option key={m.value} value={m.value}>
                          {m.label}
                        </option>
                      ))}
                    </select>
                  </div>
                  <div>
                    <label className="block text-xs text-slate-300 mb-1">
                      Nominal DP
                    </label>
                    <input
                      type="number"
                      min="0.01"
                      step="any"
                      value={dpAmount}
                      onChange={(e) => setDpAmount(e.target.value)}
                      className="w-full px-3 py-2 rounded-lg bg-slate-950 border border-slate-700 text-xs font-bold text-white"
                    />
                  </div>
                  <div>
                    <label className="block text-xs text-slate-300 mb-1">
                      Ref (Opsional)
                    </label>
                    <input
                      type="text"
                      value={dpRef}
                      onChange={(e) => setDpRef(e.target.value)}
                      className="w-full px-3 py-2 rounded-lg bg-slate-950 border border-slate-700 text-xs text-white"
                    />
                  </div>
                </div>
              )}

              <div>
                <label className="block text-xs text-amber-200 mb-1">
                  Tanggal Jatuh Tempo Piutang
                </label>
                <input
                  type="date"
                  value={dueDate}
                  onChange={(e) => setDueDate(e.target.value)}
                  className="w-full sm:w-56 px-3 py-2 rounded-lg bg-slate-950 border border-slate-700 text-xs text-white"
                />
              </div>
            </div>
          )}

          {/* Customer Info */}
          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3 pt-2 border-t border-slate-800">
            <div>
              <label className="block text-xs font-medium text-slate-300 mb-1">
                Nama Pelanggan{" "}
                {mode === "CREDIT" ? (
                  <span className="text-rose-400">*Wajib untuk Piutang</span>
                ) : (
                  <span className="text-slate-500">(Opsional)</span>
                )}
              </label>
              <input
                type="text"
                value={customerName}
                onChange={(e) => setCustomerName(e.target.value)}
                placeholder="Write-in nama pelanggan..."
                className={`w-full px-3 py-2 rounded-xl bg-slate-950 border text-xs text-white focus:outline-none ${
                  mode === "CREDIT" && !customerName.trim()
                    ? "border-amber-500/70 focus:border-amber-400"
                    : "border-slate-700 focus:border-indigo-500"
                }`}
              />
            </div>
            <div>
              <label className="block text-xs font-medium text-slate-300 mb-1">
                No. HP / Kontak Pelanggan
              </label>
              <input
                type="text"
                value={customerPhone}
                onChange={(e) => setCustomerPhone(e.target.value)}
                placeholder="08xx..."
                className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-xs text-white focus:outline-none focus:border-indigo-500"
              />
            </div>
          </div>

          <div>
            <label className="block text-xs font-medium text-slate-300 mb-1">
              Catatan Transaksi
            </label>
            <input
              type="text"
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              placeholder="Catatan tambahan (opsional)..."
              className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-xs text-white focus:outline-none focus:border-indigo-500"
            />
          </div>

          {(localError || error) && (
            <div className="p-3 rounded-xl bg-rose-500/15 border border-rose-500/30 text-xs text-rose-300">
              {localError || error}
            </div>
          )}

          <div className="flex items-center justify-end gap-3 pt-2">
            <button
              type="button"
              onClick={onClose}
              className="px-4 py-2.5 rounded-xl bg-slate-800 hover:bg-slate-700 text-xs font-semibold text-slate-300 cursor-pointer"
            >
              Batal
            </button>
            <button
              type="submit"
              disabled={isSubmitting}
              className="px-6 py-2.5 rounded-xl bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-xs font-bold text-white shadow-lg shadow-emerald-600/20 flex items-center gap-2 cursor-pointer"
            >
              <QrCode className="w-4 h-4" />
              {isSubmitting ? "Memproses Checkout..." : "Selesaikan & Cetak Struk"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
};
