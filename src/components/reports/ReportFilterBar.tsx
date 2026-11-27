import React from "react";
import { FileSpreadsheet, Loader2, RefreshCw, Search } from "lucide-react";
import type { ReportFilterOptions } from "../../types/reports";
import { getPresetDates } from "./formatters";

export type ReportTabId =
  | "sales"
  | "gross_profit"
  | "inventory_valuation"
  | "stock_card"
  | "low_stock_expiry"
  | "aging_ar_ap"
  | "audit_trail";

export interface ReportFilterState {
  startDate: string;
  endDate: string;
  locationId: string;
  categoryId: string;
  cashierId: string;
  userId: string;
  paymentMethod: string;
  status: string;
  productId: string;
  expiryDays: number;
  alertLevel: string;
  ledgerType: string;
  agingBucket: string;
  includePaid: boolean;
  auditAction: string;
  auditEntity: string;
  search: string;
}

interface ReportFilterBarProps {
  activeTab: ReportTabId;
  state: ReportFilterState;
  onChange: (patch: Partial<ReportFilterState>) => void;
  options?: ReportFilterOptions;
  onRefresh: () => void;
  onExportExcel: () => void;
  isExporting?: boolean;
  exportDisabled?: boolean;
}

export const ReportFilterBar: React.FC<ReportFilterBarProps> = ({
  activeTab,
  state,
  onChange,
  options,
  onRefresh,
  onExportExcel,
  isExporting = false,
  exportDisabled = false,
}) => {
  const showDateRange =
    activeTab === "sales" ||
    activeTab === "gross_profit" ||
    activeTab === "stock_card" ||
    activeTab === "audit_trail";

  const showLocation =
    activeTab === "sales" ||
    activeTab === "gross_profit" ||
    activeTab === "inventory_valuation" ||
    activeTab === "stock_card" ||
    activeTab === "low_stock_expiry";

  const showCategory =
    activeTab === "sales" ||
    activeTab === "gross_profit" ||
    activeTab === "inventory_valuation" ||
    activeTab === "low_stock_expiry";

  const applyPreset = (preset: "today" | "7d" | "month" | "last_month" | "all") => {
    const { start, end } = getPresetDates(preset);
    onChange({ startDate: start, endDate: end });
  };

  return (
    <div className="p-4 rounded-2xl bg-slate-900 border border-slate-800 space-y-3">
      <div className="flex flex-wrap items-center justify-between gap-3">
        {showDateRange ? (
          <div className="flex flex-wrap items-center gap-1.5">
            <span className="text-[11px] font-semibold text-slate-400 mr-1">
              Periode:
            </span>
            {(
              [
                { id: "today", label: "Hari Ini" },
                { id: "7d", label: "7 Hari" },
                { id: "month", label: "Bulan Ini" },
                { id: "last_month", label: "Bulan Lalu" },
                { id: "all", label: "Semua" },
              ] as const
            ).map((p) => (
              <button
                key={p.id}
                type="button"
                onClick={() => applyPreset(p.id)}
                className="px-2.5 py-1 rounded-lg bg-slate-800 hover:bg-slate-700 text-slate-300 text-xs font-medium transition cursor-pointer"
              >
                {p.label}
              </button>
            ))}
          </div>
        ) : (
          <div className="text-xs font-medium text-slate-400">
            Filter Parameter Laporan
          </div>
        )}

        <div className="flex items-center gap-2">
          <button
            type="button"
            onClick={onRefresh}
            className="px-3 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 border border-slate-700 text-slate-200 text-xs font-semibold flex items-center gap-1.5 transition cursor-pointer"
          >
            <RefreshCw className="w-3.5 h-3.5" />
            Refresh
          </button>
          <button
            type="button"
            onClick={onExportExcel}
            disabled={isExporting || exportDisabled}
            className="px-3.5 py-2 rounded-xl bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 disabled:cursor-not-allowed text-white text-xs font-semibold flex items-center gap-1.5 transition cursor-pointer shadow-lg shadow-emerald-950/40"
          >
            {isExporting ? (
              <Loader2 className="w-4 h-4 animate-spin" />
            ) : (
              <FileSpreadsheet className="w-4 h-4" />
            )}
            Export Excel (.xlsx)
          </button>
        </div>
      </div>

      <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 xl:grid-cols-6 gap-3">
        {showDateRange && (
          <>
            <div>
              <label className="block text-[11px] text-slate-400 mb-1">
                Dari Tanggal
              </label>
              <input
                type="date"
                value={state.startDate}
                onChange={(e) => onChange({ startDate: e.target.value })}
                className="w-full px-3 py-1.5 rounded-lg bg-slate-950 border border-slate-800 text-xs text-slate-200 focus:outline-none focus:border-indigo-500"
              />
            </div>
            <div>
              <label className="block text-[11px] text-slate-400 mb-1">
                Sampai Tanggal
              </label>
              <input
                type="date"
                value={state.endDate}
                onChange={(e) => onChange({ endDate: e.target.value })}
                className="w-full px-3 py-1.5 rounded-lg bg-slate-950 border border-slate-800 text-xs text-slate-200 focus:outline-none focus:border-indigo-500"
              />
            </div>
          </>
        )}

        {activeTab === "stock_card" && (
          <div className="sm:col-span-2">
            <label className="block text-[11px] text-slate-400 mb-1">
              Produk (Wajib)
            </label>
            <select
              value={state.productId}
              onChange={(e) => onChange({ productId: e.target.value })}
              className="w-full px-3 py-1.5 rounded-lg bg-slate-950 border border-slate-800 text-xs text-slate-200 focus:outline-none focus:border-indigo-500"
            >
              <option value="">-- Pilih Produk --</option>
              {options?.products.map((p) => (
                <option key={p.id} value={p.id}>
                  [{p.sku}] {p.name} ({p.base_unit_symbol})
                </option>
              ))}
            </select>
          </div>
        )}

        {showLocation && (
          <div>
            <label className="block text-[11px] text-slate-400 mb-1">
              Lokasi / Gudang
            </label>
            <select
              value={state.locationId}
              onChange={(e) => onChange({ locationId: e.target.value })}
              className="w-full px-3 py-1.5 rounded-lg bg-slate-950 border border-slate-800 text-xs text-slate-200 focus:outline-none focus:border-indigo-500"
            >
              <option value="">Semua Lokasi</option>
              {options?.locations.map((l) => (
                <option key={l.id} value={l.id}>
                  {l.label}
                </option>
              ))}
            </select>
          </div>
        )}

        {showCategory && (
          <div>
            <label className="block text-[11px] text-slate-400 mb-1">
              Kategori
            </label>
            <select
              value={state.categoryId}
              onChange={(e) => onChange({ categoryId: e.target.value })}
              className="w-full px-3 py-1.5 rounded-lg bg-slate-950 border border-slate-800 text-xs text-slate-200 focus:outline-none focus:border-indigo-500"
            >
              <option value="">Semua Kategori</option>
              {options?.categories.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.label}
                </option>
              ))}
            </select>
          </div>
        )}

        {(activeTab === "sales" || activeTab === "gross_profit") && (
          <div>
            <label className="block text-[11px] text-slate-400 mb-1">
              Kasir
            </label>
            <select
              value={state.cashierId}
              onChange={(e) => onChange({ cashierId: e.target.value })}
              className="w-full px-3 py-1.5 rounded-lg bg-slate-950 border border-slate-800 text-xs text-slate-200 focus:outline-none focus:border-indigo-500"
            >
              <option value="">Semua Kasir</option>
              {options?.users.map((u) => (
                <option key={u.id} value={u.id}>
                  {u.full_name} ({u.username})
                </option>
              ))}
            </select>
          </div>
        )}

        {activeTab === "sales" && (
          <>
            <div>
              <label className="block text-[11px] text-slate-400 mb-1">
                Metode Bayar
              </label>
              <select
                value={state.paymentMethod}
                onChange={(e) => onChange({ paymentMethod: e.target.value })}
                className="w-full px-3 py-1.5 rounded-lg bg-slate-950 border border-slate-800 text-xs text-slate-200 focus:outline-none focus:border-indigo-500"
              >
                <option value="ALL">Semua Metode</option>
                <option value="CASH">CASH</option>
                <option value="QRIS">QRIS</option>
                <option value="TRANSFER">TRANSFER</option>
                <option value="DEBIT_CARD">DEBIT_CARD</option>
                <option value="CREDIT_CARD">CREDIT_CARD</option>
                <option value="OTHER">OTHER</option>
              </select>
            </div>
            <div>
              <label className="block text-[11px] text-slate-400 mb-1">
                Status Transaksi
              </label>
              <select
                value={state.status}
                onChange={(e) => onChange({ status: e.target.value })}
                className="w-full px-3 py-1.5 rounded-lg bg-slate-950 border border-slate-800 text-xs text-slate-200 focus:outline-none focus:border-indigo-500"
              >
                <option value="COMPLETED">COMPLETED (Default)</option>
                <option value="VOIDED">VOIDED</option>
                <option value="PAID">PAID</option>
                <option value="PARTIAL">PARTIAL</option>
                <option value="UNPAID">UNPAID</option>
                <option value="ALL">SEMUA STATUS</option>
              </select>
            </div>
          </>
        )}

        {activeTab === "low_stock_expiry" && (
          <>
            <div>
              <label className="block text-[11px] text-slate-400 mb-1">
                Horizon Kadaluarsa (Hari)
              </label>
              <input
                type="number"
                min={0}
                max={730}
                value={state.expiryDays}
                onChange={(e) =>
                  onChange({
                    expiryDays: Math.max(0, Number(e.target.value) || 0),
                  })
                }
                className="w-full px-3 py-1.5 rounded-lg bg-slate-950 border border-slate-800 text-xs text-slate-200 focus:outline-none focus:border-indigo-500"
              />
            </div>
            <div>
              <label className="block text-[11px] text-slate-400 mb-1">
                Level Alert Stok
              </label>
              <select
                value={state.alertLevel}
                onChange={(e) => onChange({ alertLevel: e.target.value })}
                className="w-full px-3 py-1.5 rounded-lg bg-slate-950 border border-slate-800 text-xs text-slate-200 focus:outline-none focus:border-indigo-500"
              >
                <option value="ALL">Semua Level</option>
                <option value="CRITICAL_MIN_STOCK">CRITICAL_MIN_STOCK</option>
                <option value="REORDER_POINT">REORDER_POINT</option>
              </select>
            </div>
          </>
        )}

        {activeTab === "aging_ar_ap" && (
          <>
            <div>
              <label className="block text-[11px] text-slate-400 mb-1">
                Jenis Ledger
              </label>
              <select
                value={state.ledgerType}
                onChange={(e) => onChange({ ledgerType: e.target.value })}
                className="w-full px-3 py-1.5 rounded-lg bg-slate-950 border border-slate-800 text-xs text-slate-200 focus:outline-none focus:border-indigo-500"
              >
                <option value="ALL">Semua (AR & AP)</option>
                <option value="RECEIVABLE">PIUTANG (RECEIVABLE)</option>
                <option value="PAYABLE">HUTANG (PAYABLE)</option>
              </select>
            </div>
            <div>
              <label className="block text-[11px] text-slate-400 mb-1">
                Bucket Umur
              </label>
              <select
                value={state.agingBucket}
                onChange={(e) => onChange({ agingBucket: e.target.value })}
                className="w-full px-3 py-1.5 rounded-lg bg-slate-950 border border-slate-800 text-xs text-slate-200 focus:outline-none focus:border-indigo-500"
              >
                <option value="ALL">Semua Bucket</option>
                <option value="CURRENT">Belum Jatuh Tempo</option>
                <option value="1_30">1 - 30 Hari</option>
                <option value="31_60">31 - 60 Hari</option>
                <option value="61_90">61 - 90 Hari</option>
                <option value="OVER_90">&gt; 90 Hari</option>
              </select>
            </div>
          </>
        )}

        {activeTab === "audit_trail" && (
          <>
            <div>
              <label className="block text-[11px] text-slate-400 mb-1">
                Pengguna
              </label>
              <select
                value={state.userId}
                onChange={(e) => onChange({ userId: e.target.value })}
                className="w-full px-3 py-1.5 rounded-lg bg-slate-950 border border-slate-800 text-xs text-slate-200 focus:outline-none focus:border-indigo-500"
              >
                <option value="">Semua User</option>
                {options?.users.map((u) => (
                  <option key={u.id} value={u.id}>
                    {u.full_name} ({u.username})
                  </option>
                ))}
              </select>
            </div>
            <div>
              <label className="block text-[11px] text-slate-400 mb-1">
                Aksi
              </label>
              <select
                value={state.auditAction}
                onChange={(e) => onChange({ auditAction: e.target.value })}
                className="w-full px-3 py-1.5 rounded-lg bg-slate-950 border border-slate-800 text-xs text-slate-200 focus:outline-none focus:border-indigo-500"
              >
                <option value="ALL">Semua Aksi</option>
                <option value="LOGIN">LOGIN</option>
                <option value="CHANGE_PASSWORD">CHANGE_PASSWORD</option>
                <option value="CREATE">CREATE</option>
                <option value="UPDATE">UPDATE</option>
                <option value="UPDATE_HARDWARE">UPDATE_HARDWARE</option>
                <option value="VOID_SALE">VOID_SALE</option>
                <option value="AR_AP_PAY">AR_AP_PAY</option>
                <option value="DRAWER_KICK_MANUAL">DRAWER_KICK_MANUAL</option>
              </select>
            </div>
            <div>
              <label className="block text-[11px] text-slate-400 mb-1">
                Entitas / Modul
              </label>
              <select
                value={state.auditEntity}
                onChange={(e) => onChange({ auditEntity: e.target.value })}
                className="w-full px-3 py-1.5 rounded-lg bg-slate-950 border border-slate-800 text-xs text-slate-200 focus:outline-none focus:border-indigo-500"
              >
                <option value="ALL">Semua Entitas</option>
                <option value="sales">sales</option>
                <option value="store_settings">store_settings</option>
                <option value="debt_receivable_ledgers">debt_receivable_ledgers</option>
                <option value="stock_receipts">stock_receipts</option>
                <option value="stock_issues">stock_issues</option>
                <option value="stock_adjustments">stock_adjustments</option>
                <option value="stock_transfers">stock_transfers</option>
                <option value="users">users</option>
                <option value="hardware">hardware</option>
              </select>
            </div>
          </>
        )}

        {activeTab !== "stock_card" && activeTab !== "low_stock_expiry" && (
          <div>
            <label className="block text-[11px] text-slate-400 mb-1">
              Cari
            </label>
            <div className="relative">
              <Search className="w-3.5 h-3.5 text-slate-500 absolute left-2.5 top-2" />
              <input
                type="text"
                placeholder="No. dok / nama / SKU..."
                value={state.search}
                onChange={(e) => onChange({ search: e.target.value })}
                className="w-full pl-8 pr-3 py-1.5 rounded-lg bg-slate-950 border border-slate-800 text-xs text-slate-200 focus:outline-none focus:border-indigo-500"
              />
            </div>
          </div>
        )}
      </div>
    </div>
  );
};
