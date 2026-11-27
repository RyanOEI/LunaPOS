import React, { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import {
  AlertTriangle,
  ArrowDownLeft,
  ArrowUpRight,
  CalendarClock,
  CreditCard,
  Lock,
  Plus,
  Search,
} from "lucide-react";
import { api } from "../../lib/tauri";
import { useAuthStore } from "../../stores/authStore";
import type {
  ArApKpiSummary,
  DebtReceivableLedger,
  LedgerType,
} from "../../types/ar_ap";
import { LedgerDetailModal } from "./LedgerDetailModal";
import { LedgerTable } from "./LedgerTable";
import { ManualEntryModal } from "./ManualEntryModal";
import { SettlementModal } from "./SettlementModal";
import { formatCurrency } from "../pos/money";

export const ArApScreen: React.FC<{ currencyCode?: string }> = ({
  currencyCode = "IDR",
}) => {
  const { hasPermission } = useAuthStore();
  const canAccessArAp =
    hasPermission("ar_ap.view") ||
    hasPermission("ar_ap.manage") ||
    hasPermission("ar_ap.pay");
  const canCreateManual = hasPermission("ar_ap.manage");
  const canPay = hasPermission("ar_ap.pay");
  const fmtMoney = (val: number) => formatCurrency(val, currencyCode);

  const [ledgerType, setLedgerType] = useState<LedgerType>("RECEIVABLE");
  const [statusFilter, setStatusFilter] = useState<string>("ALL");
  const [search, setSearch] = useState<string>("");
  const [startDate, setStartDate] = useState<string>("");
  const [endDate, setEndDate] = useState<string>("");

  const [payLedger, setPayLedger] = useState<DebtReceivableLedger | null>(null);
  const [detailLedgerId, setDetailLedgerId] = useState<string | null>(null);
  const [manualModalOpen, setManualModalOpen] = useState(false);
  const [receiptPopup, setReceiptPopup] = useState<{
    title: string;
    text: string;
  } | null>(null);

  const { data: kpis } = useQuery<ArApKpiSummary>({
    queryKey: ["ar-ap-kpis"],
    queryFn: () => api.arApSummaryKpis(),
    enabled: canAccessArAp,
  });

  const { data: ledgers = [], isLoading } = useQuery<DebtReceivableLedger[]>({
    queryKey: [
      "ar-ap-list",
      ledgerType,
      statusFilter,
      search,
      startDate,
      endDate,
    ],
    queryFn: () =>
      api.arApList({
        ledgerType,
        status: statusFilter,
        search: search.trim() || null,
        startDate: startDate || null,
        endDate: endDate || null,
      }),
    enabled: canAccessArAp,
  });

  if (!canAccessArAp) {
    return (
      <div className="max-w-md mx-auto p-12 text-center text-slate-400 space-y-4">
        <div className="inline-flex p-4 rounded-2xl bg-rose-500/10 border border-rose-500/20 text-rose-400">
          <Lock className="w-8 h-8" />
        </div>
        <h2 className="text-lg font-bold text-white">Akses Ditolak</h2>
        <p className="text-xs text-slate-500">
          Akun Anda tidak memiliki izin AR/AP (`ar_ap.view`) untuk mengakses modul Hutang &amp; Piutang.
        </p>
      </div>
    );
  }

  return (
    <div className="max-w-7xl mx-auto space-y-6">
      {/* Header */}
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-4 pb-3 border-b border-slate-800/80">
        <div className="flex items-center gap-3">
          <div className="p-2.5 rounded-2xl bg-gradient-to-br from-purple-600/30 to-slate-900 border border-purple-500/30 text-purple-400">
            <CreditCard className="w-6 h-6" />
          </div>
          <div>
            <h1 className="text-xl font-bold text-white tracking-tight">
              Buku Besar Hutang &amp; Piutang (AR/AP)
            </h1>
            <p className="text-xs text-slate-400 mt-0.5">
              Pantau jatuh tempo, cicilan pelunasan, dan pencatatan hutang supplier / piutang pelanggan
            </p>
          </div>
        </div>

        {canCreateManual && (
          <button
            type="button"
            onClick={() => setManualModalOpen(true)}
            className="flex items-center gap-2 px-4 py-2.5 rounded-xl bg-indigo-600 hover:bg-indigo-500 text-xs font-bold text-white shadow-lg shadow-indigo-600/20 cursor-pointer self-start sm:self-auto"
          >
            <Plus className="w-4 h-4" />
            Catat Hutang / Piutang Manual
          </button>
        )}
      </div>

      {/* 4 KPI Summary Cards */}
      <div className="grid grid-cols-1 sm:grid-cols-2 xl:grid-cols-4 gap-4">
        <div className="p-5 rounded-2xl bg-slate-900 border border-slate-800 space-y-2">
          <div className="flex items-center justify-between text-xs text-slate-400">
            <span>Total Hutang Belum Lunas</span>
            <ArrowUpRight className="w-4 h-4 text-rose-400" />
          </div>
          <div className="text-2xl font-extrabold text-white font-mono">
            {fmtMoney(Number(kpis?.total_payable_open ?? 0))}
          </div>
          <div className="text-[11px] text-slate-500">
            Kewajiban ke supplier (PAYABLE)
          </div>
        </div>

        <div className="p-5 rounded-2xl bg-slate-900 border border-slate-800 space-y-2">
          <div className="flex items-center justify-between text-xs text-slate-400">
            <span>Total Piutang Belum Lunas</span>
            <ArrowDownLeft className="w-4 h-4 text-emerald-400" />
          </div>
          <div className="text-2xl font-extrabold text-white font-mono">
            {fmtMoney(Number(kpis?.total_receivable_open ?? 0))}
          </div>
          <div className="text-[11px] text-slate-500">
            Tagihan pelanggan (RECEIVABLE)
          </div>
        </div>

        <div className="p-5 rounded-2xl bg-slate-900 border border-slate-800 space-y-2">
          <div className="flex items-center justify-between text-xs text-slate-400">
            <span>Jatuh Tempo Hari Ini</span>
            <CalendarClock className="w-4 h-4 text-amber-400" />
          </div>
          <div className="text-2xl font-extrabold text-amber-400 font-mono">
            {fmtMoney(Number(kpis?.due_today_amount ?? 0))}
          </div>
          <div className="text-[11px] text-slate-400">
            {kpis?.due_today_count ?? 0} catatan jatuh tempo hari ini
          </div>
        </div>

        <div className="p-5 rounded-2xl bg-rose-950/20 border border-rose-500/30 space-y-2">
          <div className="flex items-center justify-between text-xs text-rose-300">
            <span>Lewat Jatuh Tempo (Overdue)</span>
            <AlertTriangle className="w-4 h-4 text-rose-400" />
          </div>
          <div className="text-2xl font-extrabold text-rose-400 font-mono">
            {fmtMoney(Number(kpis?.overdue_amount ?? 0))}
          </div>
          <div className="text-[11px] text-rose-300/80">
            {kpis?.overdue_count ?? 0} catatan melewati jatuh tempo
          </div>
        </div>
      </div>

      {/* Tabs + Filters */}
      <div className="p-4 rounded-2xl bg-slate-900 border border-slate-800 space-y-4">
        <div className="flex flex-col lg:flex-row lg:items-center justify-between gap-3">
          {/* Type Tabs */}
          <div className="flex items-center p-1 rounded-xl bg-slate-950 border border-slate-800 self-start">
            <button
              type="button"
              onClick={() => setLedgerType("RECEIVABLE")}
              className={`px-4 py-2 rounded-lg text-xs font-bold transition cursor-pointer ${
                ledgerType === "RECEIVABLE"
                  ? "bg-indigo-600 text-white"
                  : "text-slate-400 hover:text-white"
              }`}
            >
              Piutang (Receivable - Pelanggan)
            </button>
            <button
              type="button"
              onClick={() => setLedgerType("PAYABLE")}
              className={`px-4 py-2 rounded-lg text-xs font-bold transition cursor-pointer ${
                ledgerType === "PAYABLE"
                  ? "bg-rose-600 text-white"
                  : "text-slate-400 hover:text-white"
              }`}
            >
              Hutang (Payable - Supplier)
            </button>
          </div>

          {/* Status Pills */}
          <div className="flex flex-wrap items-center gap-1 p-1 rounded-xl bg-slate-950 border border-slate-800">
            {[
              { id: "ALL", label: "Semua" },
              { id: "OPEN", label: "OPEN" },
              { id: "PARTIAL", label: "PARTIAL" },
              { id: "OVERDUE", label: "OVERDUE" },
              { id: "PAID", label: "PAID" },
              { id: "VOID", label: "VOID" },
            ].map((st) => (
              <button
                key={st.id}
                type="button"
                onClick={() => setStatusFilter(st.id)}
                className={`px-3 py-1.5 rounded-lg text-xs font-semibold cursor-pointer ${
                  statusFilter === st.id
                    ? st.id === "OVERDUE"
                      ? "bg-rose-600 text-white"
                      : "bg-indigo-600 text-white"
                    : "text-slate-400 hover:text-white"
                }`}
              >
                {st.label}
              </button>
            ))}
          </div>
        </div>

        {/* Search & Date Filters */}
        <div className="grid grid-cols-1 sm:grid-cols-12 gap-3">
          <div className="sm:col-span-6 relative">
            <Search className="w-4 h-4 text-slate-400 absolute left-3.5 top-1/2 -translate-y-1/2" />
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Cari nama pihak terkait, kontak, atau nomor ledger..."
              className="w-full pl-10 pr-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-xs text-white focus:outline-none focus:border-indigo-500"
            />
          </div>
          <div className="sm:col-span-3">
            <input
              type="date"
              value={startDate}
              onChange={(e) => setStartDate(e.target.value)}
              title="Dari tanggal terbit"
              className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-xs text-white"
            />
          </div>
          <div className="sm:col-span-3">
            <input
              type="date"
              value={endDate}
              onChange={(e) => setEndDate(e.target.value)}
              title="Sampai tanggal terbit"
              className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-xs text-white"
            />
          </div>
        </div>
      </div>

      {/* Table */}
      <LedgerTable
        ledgers={ledgers}
        isLoading={isLoading}
        currencyCode={currencyCode}
        canPay={canPay}
        onPay={(l) => setPayLedger(l)}
        onViewDetail={(l) => setDetailLedgerId(l.id)}
      />

      {/* Modals */}
      <SettlementModal
        ledger={payLedger}
        currencyCode={currencyCode}
        onClose={() => setPayLedger(null)}
        onSuccessReceipt={(text, paymentNumber) =>
          setReceiptPopup({ title: `Kwitansi ${paymentNumber}`, text })
        }
      />

      <ManualEntryModal
        isOpen={manualModalOpen}
        defaultLedgerType={ledgerType}
        onClose={() => setManualModalOpen(false)}
      />

      <LedgerDetailModal
        ledgerId={detailLedgerId}
        currencyCode={currencyCode}
        onClose={() => setDetailLedgerId(null)}
      />

      {receiptPopup && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-sm p-4">
          <div className="w-full max-w-md rounded-2xl bg-slate-900 border border-slate-800 p-5 space-y-4">
            <div className="flex items-center justify-between">
              <h3 className="text-sm font-bold text-white">
                {receiptPopup.title}
              </h3>
              <button
                type="button"
                onClick={() => setReceiptPopup(null)}
                className="text-xs text-slate-400 hover:text-white cursor-pointer"
              >
                Tutup
              </button>
            </div>
            <pre className="p-4 rounded-xl bg-white text-slate-900 font-mono text-[11px] whitespace-pre overflow-x-auto">
              {receiptPopup.text}
            </pre>
            <button
              type="button"
              onClick={() => setReceiptPopup(null)}
              className="w-full py-2 rounded-xl bg-indigo-600 hover:bg-indigo-500 text-xs font-bold text-white cursor-pointer"
            >
              Selesai
            </button>
          </div>
        </div>
      )}
    </div>
  );
};
