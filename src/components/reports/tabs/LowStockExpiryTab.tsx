import React, { useState } from "react";
import { AlertOctagon, AlertTriangle, CalendarClock } from "lucide-react";
import type {
  ExpiryBatchRow,
  LowStockAlertDetailRow,
  LowStockExpiryData,
} from "../../../types/reports";
import { ReportDataTable, type ReportColumn } from "../ReportDataTable";
import { ReportKpiGrid } from "../ReportKpiGrid";
import { formatCurrencyIdr, formatDateId, formatQty, toNum } from "../formatters";

export const LowStockExpiryTab: React.FC<{
  data?: LowStockExpiryData;
  isLoading: boolean;
  currencyCode?: string;
}> = ({ data, isLoading, currencyCode = "IDR" }) => {
  const [subTab, setSubTab] = useState<"low_stock" | "expiry">("low_stock");

  const kpis = [
    {
      label: "Stok Kritis (Min Stock)",
      value: String(data?.critical_count ?? 0),
      icon: AlertOctagon,
      tone: "rose" as const,
      onClick: () => setSubTab("low_stock"),
    },
    {
      label: "Perlu Reorder",
      value: String(data?.reorder_count ?? 0),
      icon: AlertTriangle,
      tone: "amber" as const,
      onClick: () => setSubTab("low_stock"),
    },
    {
      label: "Batch Kadaluarsa / Mendekati",
      value: String((data?.expired_batch_count ?? 0) + (data?.expiring_soon_count ?? 0)),
      sublabel: `${data?.expired_batch_count ?? 0} Expired • ${
        data?.expiring_soon_count ?? 0
      } Segera Exp`,
      icon: CalendarClock,
      tone: "indigo" as const,
      onClick: () => setSubTab("expiry"),
    },
  ];

  const lowCols: ReportColumn<LowStockAlertDetailRow>[] = [
    {
      key: "sku",
      header: "SKU",
      sortValue: (r) => r.sku,
      render: (r) => <span className="font-mono text-indigo-300">{r.sku}</span>,
    },
    {
      key: "product_name",
      header: "Produk",
      sortValue: (r) => r.product_name,
      render: (r) => <span className="font-medium text-white">{r.product_name}</span>,
    },
    {
      key: "category_name",
      header: "Kategori",
      sortValue: (r) => r.category_name,
      render: (r) => r.category_name,
    },
    {
      key: "current_qty_base",
      header: "Stok Saat Ini",
      align: "right",
      sortValue: (r) => toNum(r.current_qty_base),
      render: (r) => (
        <span className="font-mono font-bold text-white">
          {formatQty(r.current_qty_base)} {r.base_unit_symbol}
        </span>
      ),
    },
    {
      key: "min_stock_base_threshold",
      header: "Batas Min (Base)",
      align: "right",
      sortValue: (r) => toNum(r.min_stock_base_threshold),
      render: (r) => (
        <span className="font-mono text-slate-300">
          {formatQty(r.min_stock_base_threshold)} {r.base_unit_symbol}
        </span>
      ),
    },
    {
      key: "reorder_point_base_threshold",
      header: "Reorder Point (Base)",
      align: "right",
      sortValue: (r) => toNum(r.reorder_point_base_threshold),
      render: (r) => (
        <span className="font-mono text-slate-300">
          {formatQty(r.reorder_point_base_threshold)} {r.base_unit_symbol}
        </span>
      ),
    },
    {
      key: "alert_level",
      header: "Level Alert",
      align: "center",
      sortValue: (r) => r.alert_level,
      render: (r) => (
        <span
          className={`px-2 py-0.5 rounded-full border text-[10px] font-bold ${
            r.alert_level === "CRITICAL_MIN_STOCK"
              ? "bg-rose-500/15 text-rose-400 border-rose-500/30"
              : "bg-amber-500/15 text-amber-300 border-amber-500/30"
          }`}
        >
          {r.alert_level}
        </span>
      ),
    },
  ];

  const expiryCols: ReportColumn<ExpiryBatchRow>[] = [
    {
      key: "batch_number",
      header: "No. Batch",
      sortValue: (r) => r.batch_number,
      render: (r) => <span className="font-mono text-indigo-300">{r.batch_number}</span>,
    },
    {
      key: "product_name",
      header: "Produk",
      sortValue: (r) => r.product_name,
      render: (r) => (
        <div>
          <div className="font-medium text-white">{r.product_name}</div>
          <div className="text-[11px] font-mono text-slate-400">
            {r.sku} • {r.category_name}
          </div>
        </div>
      ),
    },
    {
      key: "location_name",
      header: "Lokasi",
      sortValue: (r) => r.location_name,
      render: (r) => r.location_name,
    },
    {
      key: "expiry_date",
      header: "Tgl Kadaluarsa",
      sortValue: (r) => r.expiry_date,
      render: (r) => formatDateId(r.expiry_date),
    },
    {
      key: "days_until_expiry",
      header: "Sisa Hari",
      align: "center",
      sortValue: (r) => r.days_until_expiry,
      render: (r) => {
        const cls =
          r.days_until_expiry < 0
            ? "bg-rose-500/15 text-rose-400 border-rose-500/30"
            : r.days_until_expiry <= 7
            ? "bg-amber-500/15 text-amber-300 border-amber-500/30"
            : "bg-indigo-500/15 text-indigo-300 border-indigo-500/30";
        return (
          <span className={`px-2 py-0.5 rounded-full border text-[10px] font-bold font-mono ${cls}`}>
            {r.days_until_expiry < 0
              ? `LEWAT ${Math.abs(r.days_until_expiry)} HARI`
              : `${r.days_until_expiry} HARI`}
          </span>
        );
      },
    },
    {
      key: "remaining_qty_base",
      header: "Sisa Qty",
      align: "right",
      sortValue: (r) => toNum(r.remaining_qty_base),
      render: (r) => (
        <span className="font-mono">
          {formatQty(r.remaining_qty_base)} {r.base_unit_symbol}
        </span>
      ),
    },
    {
      key: "valuation_at_risk",
      header: "Nilai Berisiko",
      align: "right",
      sortValue: (r) => toNum(r.valuation_at_risk),
      render: (r) => (
        <span className="font-mono font-semibold text-rose-300">
          {formatCurrencyIdr(r.valuation_at_risk, currencyCode)}
        </span>
      ),
    },
  ];

  return (
    <div className="space-y-4">
      <ReportKpiGrid items={kpis} columns={3} />

      <div className="flex items-center gap-2">
        <button
          type="button"
          onClick={() => setSubTab("low_stock")}
          className={`px-3 py-1.5 rounded-xl text-xs font-semibold border transition cursor-pointer ${
            subTab === "low_stock"
              ? "bg-indigo-600 text-white border-indigo-500"
              : "bg-slate-900 text-slate-400 border-slate-800 hover:text-white"
          }`}
        >
          Peringatan Stok Minimum ({data?.low_stock_items.length ?? 0})
        </button>
        <button
          type="button"
          onClick={() => setSubTab("expiry")}
          className={`px-3 py-1.5 rounded-xl text-xs font-semibold border transition cursor-pointer ${
            subTab === "expiry"
              ? "bg-indigo-600 text-white border-indigo-500"
              : "bg-slate-900 text-slate-400 border-slate-800 hover:text-white"
          }`}
        >
          Batch Kadaluarsa ({data?.expiring_batches.length ?? 0})
        </button>
      </div>

      {subTab === "low_stock" ? (
        <ReportDataTable
          columns={lowCols}
          data={data?.low_stock_items ?? []}
          rowKey={(r) => r.product_id}
          isLoading={isLoading}
          emptyMessage="Semua produk memiliki stok aman di atas reorder point."
        />
      ) : (
        <ReportDataTable
          columns={expiryCols}
          data={data?.expiring_batches ?? []}
          rowKey={(r) => r.batch_id}
          isLoading={isLoading}
          emptyMessage="Tidak ada batch kadaluarsa dalam horizon hari yang dipilih."
        />
      )}
    </div>
  );
};
