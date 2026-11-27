import React, { useState } from "react";
import { AlertCircle, CheckCircle2, Clock, DollarSign } from "lucide-react";
import type {
  AgingArApData,
  AgingLedgerRow,
  AgingPaymentHistoryRow,
} from "../../../types/reports";
import { ReportDataTable, type ReportColumn } from "../ReportDataTable";
import { ReportKpiGrid } from "../ReportKpiGrid";
import {
  formatCurrencyIdr,
  formatDateId,
  formatDateTimeId,
  toNum,
} from "../formatters";

const BUCKET_LABELS: Record<string, string> = {
  CURRENT: "Belum Jatuh Tempo",
  "1_30": "1-30 Hari",
  "31_60": "31-60 Hari",
  "61_90": "61-90 Hari",
  OVER_90: "> 90 Hari",
};

export const AgingArApTab: React.FC<{
  data?: AgingArApData;
  isLoading: boolean;
  currencyCode?: string;
}> = ({ data, isLoading, currencyCode = "IDR" }) => {
  const [subTab, setSubTab] = useState<"ledgers" | "payments">("ledgers");

  const s = data?.summary;
  const kpis = [
    {
      label: "Total Outstanding",
      value: formatCurrencyIdr(s?.total_outstanding, currencyCode),
      sublabel: `AR: ${formatCurrencyIdr(s?.receivable_outstanding, currencyCode)}`,
      icon: DollarSign,
      tone: "indigo" as const,
    },
    {
      label: "Belum Jatuh Tempo",
      value: formatCurrencyIdr(s?.current_amount, currencyCode),
      icon: CheckCircle2,
      tone: "emerald" as const,
    },
    {
      label: "1 - 30 Hari",
      value: formatCurrencyIdr(s?.days_1_30, currencyCode),
      icon: Clock,
      tone: "slate" as const,
    },
    {
      label: "31 - 60 Hari",
      value: formatCurrencyIdr(s?.days_31_60, currencyCode),
      icon: Clock,
      tone: "amber" as const,
    },
    {
      label: "61 - 90 Hari",
      value: formatCurrencyIdr(s?.days_61_90, currencyCode),
      icon: AlertCircle,
      tone: "amber" as const,
    },
    {
      label: "> 90 Hari",
      value: formatCurrencyIdr(s?.days_over_90, currencyCode),
      icon: AlertCircle,
      tone: "rose" as const,
    },
  ];

  const ledgerCols: ReportColumn<AgingLedgerRow>[] = [
    {
      key: "ledger_number",
      header: "No. Ledger",
      sortValue: (r) => r.ledger_number,
      render: (r) => (
        <div>
          <div className="font-mono font-semibold text-indigo-300">
            {r.ledger_number}
          </div>
          <div className="text-[10px] text-slate-500">{r.reference_type}</div>
        </div>
      ),
    },
    {
      key: "ledger_type",
      header: "Jenis",
      sortValue: (r) => r.ledger_type,
      render: (r) => (
        <span
          className={`px-2 py-0.5 rounded-full border text-[10px] font-bold ${
            r.ledger_type === "RECEIVABLE"
              ? "bg-emerald-500/15 text-emerald-400 border-emerald-500/30"
              : "bg-purple-500/15 text-purple-300 border-purple-500/30"
          }`}
        >
          {r.ledger_type === "RECEIVABLE" ? "PIUTANG (AR)" : "HUTANG (AP)"}
        </span>
      ),
    },
    {
      key: "counterparty_name",
      header: "Pihak",
      sortValue: (r) => r.counterparty_name,
      render: (r) => (
        <div>
          <div className="font-medium text-white">{r.counterparty_name}</div>
          {r.counterparty_contact && (
            <div className="text-[11px] text-slate-400">{r.counterparty_contact}</div>
          )}
        </div>
      ),
    },
    {
      key: "due_date",
      header: "Jatuh Tempo",
      sortValue: (r) => r.due_date ?? "",
      render: (r) => formatDateId(r.due_date),
    },
    {
      key: "days_overdue",
      header: "Umur Lewat",
      align: "center",
      sortValue: (r) => r.days_overdue,
      render: (r) => (
        <span
          className={`px-2 py-0.5 rounded-full border text-[10px] font-bold font-mono ${
            r.aging_bucket === "OVER_90"
              ? "bg-rose-500/15 text-rose-400 border-rose-500/30"
              : r.aging_bucket === "CURRENT"
              ? "bg-emerald-500/15 text-emerald-400 border-emerald-500/30"
              : "bg-amber-500/15 text-amber-300 border-amber-500/30"
          }`}
        >
          {BUCKET_LABELS[r.aging_bucket] ?? r.aging_bucket} ({r.days_overdue}h)
        </span>
      ),
    },
    {
      key: "total_amount",
      header: "Total",
      align: "right",
      sortValue: (r) => toNum(r.total_amount),
      render: (r) => (
        <span className="font-mono">{formatCurrencyIdr(r.total_amount, currencyCode)}</span>
      ),
    },
    {
      key: "remaining_amount",
      header: "Sisa Tagihan",
      align: "right",
      sortValue: (r) => toNum(r.remaining_amount),
      render: (r) => (
        <span className="font-mono font-bold text-white">
          {formatCurrencyIdr(r.remaining_amount, currencyCode)}
        </span>
      ),
    },
  ];

  const paymentCols: ReportColumn<AgingPaymentHistoryRow>[] = [
    {
      key: "payment_number",
      header: "No. Bayar",
      sortValue: (r) => r.payment_number,
      render: (r) => (
        <span className="font-mono font-semibold text-indigo-300">
          {r.payment_number}
        </span>
      ),
    },
    {
      key: "payment_date",
      header: "Tanggal",
      sortValue: (r) => r.payment_date,
      render: (r) => formatDateTimeId(r.payment_date),
    },
    {
      key: "ledger_number",
      header: "No. Ledger",
      sortValue: (r) => r.ledger_number,
      render: (r) => (
        <div>
          <div className="font-mono text-slate-200">{r.ledger_number}</div>
          <div className="text-[10px] text-slate-500">{r.ledger_type}</div>
        </div>
      ),
    },
    {
      key: "counterparty_name",
      header: "Pihak",
      sortValue: (r) => r.counterparty_name,
      render: (r) => r.counterparty_name,
    },
    {
      key: "payment_method",
      header: "Metode",
      sortValue: (r) => r.payment_method,
      render: (r) => (
        <span className="px-2 py-0.5 rounded-full bg-slate-800 border border-slate-700 text-[10px] font-bold">
          {r.payment_method}
        </span>
      ),
    },
    {
      key: "amount",
      header: "Nominal",
      align: "right",
      sortValue: (r) => toNum(r.amount),
      render: (r) => (
        <span className="font-mono font-semibold text-emerald-300">
          {formatCurrencyIdr(r.amount, currencyCode)}
        </span>
      ),
    },
    {
      key: "created_by_username",
      header: "User",
      render: (r) => <span className="text-slate-400">{r.created_by_username}</span>,
    },
  ];

  return (
    <div className="space-y-4">
      <ReportKpiGrid items={kpis} columns={6} />

      <div className="flex items-center gap-2">
        <button
          type="button"
          onClick={() => setSubTab("ledgers")}
          className={`px-3 py-1.5 rounded-xl text-xs font-semibold border transition cursor-pointer ${
            subTab === "ledgers"
              ? "bg-indigo-600 text-white border-indigo-500"
              : "bg-slate-900 text-slate-400 border-slate-800 hover:text-white"
          }`}
        >
          Daftar Umur Piutang/Hutang ({data?.ledgers.length ?? 0})
        </button>
        <button
          type="button"
          onClick={() => setSubTab("payments")}
          className={`px-3 py-1.5 rounded-xl text-xs font-semibold border transition cursor-pointer ${
            subTab === "payments"
              ? "bg-indigo-600 text-white border-indigo-500"
              : "bg-slate-900 text-slate-400 border-slate-800 hover:text-white"
          }`}
        >
          Riwayat Pembayaran ({data?.payment_history.length ?? 0})
        </button>
      </div>

      {subTab === "ledgers" ? (
        <ReportDataTable
          columns={ledgerCols}
          data={data?.ledgers ?? []}
          rowKey={(r) => r.id}
          isLoading={isLoading}
        />
      ) : (
        <ReportDataTable
          columns={paymentCols}
          data={data?.payment_history ?? []}
          rowKey={(r) => r.payment_id}
          isLoading={isLoading}
        />
      )}
    </div>
  );
};
