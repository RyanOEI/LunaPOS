import React from "react";
import { AlertCircle, Banknote, History } from "lucide-react";
import type { DebtReceivableLedger } from "../../types/ar_ap";
import { formatCurrency } from "../pos/money";

interface LedgerTableProps {
  ledgers: DebtReceivableLedger[];
  isLoading: boolean;
  currencyCode?: string;
  canPay?: boolean;
  onPay: (ledger: DebtReceivableLedger) => void;
  onViewDetail: (ledger: DebtReceivableLedger) => void;
}

export const LedgerTable: React.FC<LedgerTableProps> = ({
  ledgers,
  isLoading,
  currencyCode = "IDR",
  canPay = true,
  onPay,
  onViewDetail,
}) => {
  const fmtMoney = (val: number) => formatCurrency(val, currencyCode);
  const todayStr = new Date().toISOString().slice(0, 10);

  if (isLoading) {
    return (
      <div className="p-12 text-center text-xs text-slate-400 rounded-2xl border border-slate-800 bg-slate-900">
        Memuat data buku besar hutang / piutang...
      </div>
    );
  }

  if (ledgers.length === 0) {
    return (
      <div className="p-12 text-center text-xs text-slate-500 rounded-2xl border border-dashed border-slate-800 bg-slate-900/50">
        Tidak ada catatan hutang / piutang yang sesuai filter.
      </div>
    );
  }

  return (
    <div className="overflow-x-auto rounded-2xl border border-slate-800 bg-slate-900">
      <table className="w-full text-left border-collapse">
        <thead>
          <tr className="border-b border-slate-800 text-[11px] uppercase tracking-wider text-slate-400 bg-slate-950/60">
            <th className="py-3 px-4">No. Ledger &amp; Ref</th>
            <th className="py-3 px-4">Pihak Terkait</th>
            <th className="py-3 px-4">Tgl Terbit</th>
            <th className="py-3 px-4">Jatuh Tempo</th>
            <th className="py-3 px-4 text-right">Total</th>
            <th className="py-3 px-4 text-right">Terbayar</th>
            <th className="py-3 px-4 text-right">Sisa Saldo</th>
            <th className="py-3 px-4 text-center">Status</th>
            <th className="py-3 px-4 text-right">Aksi</th>
          </tr>
        </thead>
        <tbody className="divide-y divide-slate-800/80 text-xs">
          {ledgers.map((l) => {
            const isOpenOrPartial =
              l.status === "OPEN" || l.status === "PARTIAL";
            const isOverdue =
              isOpenOrPartial && !!l.due_date && l.due_date < todayStr;
            const isDueToday =
              isOpenOrPartial && !!l.due_date && l.due_date === todayStr;

            return (
              <tr
                key={l.id}
                className="hover:bg-slate-800/40 transition"
              >
                <td className="py-3.5 px-4">
                  <div className="font-mono font-bold text-white">
                    {l.ledger_number}
                  </div>
                  <div className="text-[10px] text-slate-400 mt-0.5">
                    Ref: {l.reference_type}
                  </div>
                </td>
                <td className="py-3.5 px-4">
                  <div className="font-semibold text-white">
                    {l.counterparty_name}
                  </div>
                  {l.counterparty_contact && (
                    <div className="text-[11px] text-slate-400">
                      {l.counterparty_contact}
                    </div>
                  )}
                </td>
                <td className="py-3.5 px-4 text-slate-300 font-mono">
                  {l.issue_date}
                </td>
                <td className="py-3.5 px-4">
                  {l.due_date ? (
                    <div className="flex items-center gap-1.5">
                      <span
                        className={`font-mono ${
                          isOverdue
                            ? "text-rose-400 font-bold"
                            : isDueToday
                            ? "text-amber-400 font-bold"
                            : "text-slate-300"
                        }`}
                      >
                        {l.due_date}
                      </span>
                      {isOverdue && (
                        <span className="inline-flex items-center gap-0.5 px-1.5 py-0.5 rounded bg-rose-500/20 border border-rose-500/30 text-[10px] font-bold text-rose-300">
                          <AlertCircle className="w-3 h-3" />
                          OVERDUE
                        </span>
                      )}
                      {isDueToday && (
                        <span className="px-1.5 py-0.5 rounded bg-amber-500/20 border border-amber-500/30 text-[10px] font-bold text-amber-300">
                          HARI INI
                        </span>
                      )}
                    </div>
                  ) : (
                    <span className="text-slate-500">-</span>
                  )}
                </td>
                <td className="py-3.5 px-4 text-right font-mono text-slate-300">
                  {fmtMoney(Number(l.total_amount))}
                </td>
                <td className="py-3.5 px-4 text-right font-mono text-emerald-400">
                  {fmtMoney(Number(l.paid_amount))}
                </td>
                <td className="py-3.5 px-4 text-right font-mono font-bold text-white">
                  {fmtMoney(Number(l.remaining_amount))}
                </td>
                <td className="py-3.5 px-4 text-center">
                  <span
                    className={`px-2.5 py-1 rounded-full text-[10px] font-bold border ${
                      l.status === "PAID"
                        ? "bg-emerald-500/15 border-emerald-500/30 text-emerald-300"
                        : l.status === "PARTIAL"
                        ? "bg-amber-500/15 border-amber-500/30 text-amber-300"
                        : l.status === "VOID"
                        ? "bg-slate-800 border-slate-700 text-slate-400"
                        : "bg-indigo-500/15 border-indigo-500/30 text-indigo-300"
                    }`}
                  >
                    {l.status}
                  </span>
                </td>
                <td className="py-3.5 px-4 text-right">
                  <div className="flex items-center justify-end gap-1.5">
                    {isOpenOrPartial && canPay && (
                      <button
                        type="button"
                        onClick={() => onPay(l)}
                        className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white text-[11px] font-semibold cursor-pointer"
                      >
                        <Banknote className="w-3.5 h-3.5" />
                        Bayar / Cicil
                      </button>
                    )}
                    <button
                      type="button"
                      onClick={() => onViewDetail(l)}
                      className="flex items-center gap-1 px-2.5 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-slate-200 text-[11px] font-semibold cursor-pointer"
                    >
                      <History className="w-3.5 h-3.5 text-indigo-400" />
                      Riwayat
                    </button>
                  </div>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
};
