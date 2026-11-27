import React, { useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { FilePlus2, X } from "lucide-react";
import { api } from "../../lib/tauri";
import type { LedgerType } from "../../types/ar_ap";

interface ManualEntryModalProps {
  isOpen: boolean;
  defaultLedgerType: LedgerType;
  onClose: () => void;
}

export const ManualEntryModal: React.FC<ManualEntryModalProps> = ({
  isOpen,
  defaultLedgerType,
  onClose,
}) => {
  const queryClient = useQueryClient();
  const todayStr = new Date().toISOString().slice(0, 10);

  const [ledgerType, setLedgerType] = useState<LedgerType>(defaultLedgerType);
  const [counterpartyName, setCounterpartyName] = useState("");
  const [counterpartyContact, setCounterpartyContact] = useState("");
  const [issueDate, setIssueDate] = useState(todayStr);
  const [dueDate, setDueDate] = useState("");
  const [totalAmount, setTotalAmount] = useState("");
  const [notes, setNotes] = useState("");
  const [error, setError] = useState<string | null>(null);

  React.useEffect(() => {
    if (isOpen) {
      setLedgerType(defaultLedgerType);
      setCounterpartyName("");
      setCounterpartyContact("");
      setIssueDate(new Date().toISOString().slice(0, 10));
      setDueDate("");
      setTotalAmount("");
      setNotes("");
      setError(null);
    }
  }, [isOpen, defaultLedgerType]);

  const createMutation = useMutation({
    mutationFn: () => {
      const amt = Number(totalAmount);
      if (!counterpartyName.trim()) {
        throw new Error("Nama pihak terkait wajib diisi");
      }
      if (Number.isNaN(amt) || amt <= 0) {
        throw new Error("Nominal tagihan harus lebih dari 0");
      }
      return api.arApCreateManual({
        ledger_type: ledgerType,
        counterparty_name: counterpartyName.trim(),
        counterparty_contact: counterpartyContact.trim() || null,
        issue_date: issueDate || null,
        due_date: dueDate || null,
        total_amount: amt,
        notes: notes.trim() || null,
      });
    },
    onSuccess: () => {
      queryClient.invalidateQueries({ queryKey: ["ar-ap-list"] });
      queryClient.invalidateQueries({ queryKey: ["ar-ap-kpis"] });
      onClose();
    },
    onError: (err) => {
      setError(String(err));
    },
  });

  if (!isOpen) return null;

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-sm p-4">
      <div className="w-full max-w-lg rounded-2xl bg-slate-900 border border-slate-800 shadow-2xl overflow-hidden">
        <div className="flex items-center justify-between px-6 py-4 border-b border-slate-800 bg-slate-950/60">
          <div className="flex items-center gap-2.5">
            <div className="p-2 rounded-xl bg-indigo-600/20 text-indigo-400">
              <FilePlus2 className="w-5 h-5" />
            </div>
            <div>
              <h3 className="text-sm font-bold text-white">
                Catat Hutang / Piutang Manual
              </h3>
              <p className="text-xs text-slate-400">
                Tambahkan catatan hutang supplier atau piutang pelanggan tanpa faktur POS/pembelian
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
            createMutation.mutate();
          }}
          className="p-6 space-y-4 text-xs"
        >
          <div className="grid grid-cols-2 gap-2 p-1 rounded-xl bg-slate-950 border border-slate-800">
            <button
              type="button"
              onClick={() => setLedgerType("PAYABLE")}
              className={`py-2 rounded-lg font-semibold cursor-pointer ${
                ledgerType === "PAYABLE"
                  ? "bg-rose-600 text-white"
                  : "text-slate-400 hover:text-white"
              }`}
            >
              Hutang (PAYABLE)
            </button>
            <button
              type="button"
              onClick={() => setLedgerType("RECEIVABLE")}
              className={`py-2 rounded-lg font-semibold cursor-pointer ${
                ledgerType === "RECEIVABLE"
                  ? "bg-indigo-600 text-white"
                  : "text-slate-400 hover:text-white"
              }`}
            >
              Piutang (RECEIVABLE)
            </button>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
            <div>
              <label className="block font-medium text-slate-300 mb-1">
                Nama Pihak Terkait *
              </label>
              <input
                type="text"
                value={counterpartyName}
                onChange={(e) => setCounterpartyName(e.target.value)}
                required
                placeholder={
                  ledgerType === "PAYABLE"
                    ? "Nama supplier / vendor..."
                    : "Nama pelanggan / debitur..."
                }
                className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-white focus:outline-none focus:border-indigo-500"
              />
            </div>
            <div>
              <label className="block font-medium text-slate-300 mb-1">
                Kontak / No. HP
              </label>
              <input
                type="text"
                value={counterpartyContact}
                onChange={(e) => setCounterpartyContact(e.target.value)}
                placeholder="Opsional..."
                className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-white focus:outline-none focus:border-indigo-500"
              />
            </div>
          </div>

          <div className="grid grid-cols-1 sm:grid-cols-3 gap-3">
            <div>
              <label className="block font-medium text-slate-300 mb-1">
                Tanggal Terbit
              </label>
              <input
                type="date"
                value={issueDate}
                onChange={(e) => setIssueDate(e.target.value)}
                className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-white"
              />
            </div>
            <div>
              <label className="block font-medium text-slate-300 mb-1">
                Jatuh Tempo
              </label>
              <input
                type="date"
                value={dueDate}
                onChange={(e) => setDueDate(e.target.value)}
                className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-white"
              />
            </div>
            <div>
              <label className="block font-medium text-slate-300 mb-1">
                Nominal Total *
              </label>
              <input
                type="number"
                min="1"
                step="any"
                value={totalAmount}
                onChange={(e) => setTotalAmount(e.target.value)}
                required
                placeholder="0"
                className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-white font-bold"
              />
            </div>
          </div>

          <div>
            <label className="block font-medium text-slate-300 mb-1">
              Keterangan / Catatan
            </label>
            <input
              type="text"
              value={notes}
              onChange={(e) => setNotes(e.target.value)}
              placeholder="Catatan tambahan..."
              className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-white"
            />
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
              disabled={createMutation.isPending}
              className="px-5 py-2 rounded-xl bg-indigo-600 hover:bg-indigo-500 text-white font-bold cursor-pointer"
            >
              {createMutation.isPending ? "Menyimpan..." : "Simpan Catatan"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
};
