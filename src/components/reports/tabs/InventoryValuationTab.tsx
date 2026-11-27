import React, { useState } from "react";
import { Boxes, DollarSign, PackageCheck } from "lucide-react";
import type {
  InventoryValuationData,
  InventoryValuationItem,
  ValuationCategorySummary,
  ValuationLocationSummary,
} from "../../../types/reports";
import { ReportDataTable, type ReportColumn } from "../ReportDataTable";
import { ReportKpiGrid } from "../ReportKpiGrid";
import { formatCurrencyIdr, formatDateId, formatQty, toNum } from "../formatters";

type ValuationView = "batches" | "location" | "category";

export const InventoryValuationTab: React.FC<{
  data?: InventoryValuationData;
  isLoading: boolean;
  currencyCode?: string;
}> = ({ data, isLoading, currencyCode = "IDR" }) => {
  const [view, setView] = useState<ValuationView>("batches");

  const kpis = [
    {
      label: "Total SKU Aktif",
      value: String(data?.total_items ?? 0),
      sublabel: `${data?.total_batches ?? 0} Batch Aktif`,
      icon: PackageCheck,
      tone: "indigo" as const,
    },
    {
      label: "Total Qty (Base Unit)",
      value: formatQty(data?.total_qty_base),
      icon: Boxes,
      tone: "slate" as const,
    },
    {
      label: "Total Nilai Persediaan",
      value: formatCurrencyIdr(data?.total_valuation, currencyCode),
      icon: DollarSign,
      tone: "emerald" as const,
    },
  ];

  const batchCols: ReportColumn<InventoryValuationItem>[] = [
    {
      key: "location_name",
      header: "Lokasi",
      sortValue: (r) => r.location_name,
      render: (r) => r.location_name,
    },
    {
      key: "sku",
      header: "SKU / Produk",
      sortValue: (r) => r.product_name,
      render: (r) => (
        <div>
          <div className="font-medium text-white">{r.product_name}</div>
          <div className="text-[11px] font-mono text-indigo-300">
            {r.sku} • {r.category_name}
          </div>
        </div>
      ),
    },
    {
      key: "batch_number",
      header: "No. Batch",
      sortValue: (r) => r.batch_number,
      render: (r) => (
        <div>
          <div className="font-mono text-slate-200">{r.batch_number}</div>
          {r.expiry_date && (
            <div className="text-[10px] text-amber-300">
              Exp: {formatDateId(r.expiry_date)}
            </div>
          )}
        </div>
      ),
    },
    {
      key: "remaining_qty_base",
      header: "Sisa Qty (Base)",
      align: "right",
      sortValue: (r) => toNum(r.remaining_qty_base),
      render: (r) => (
        <span className="font-mono">
          {formatQty(r.remaining_qty_base)} {r.base_unit_symbol}
        </span>
      ),
    },
    {
      key: "unit_conversions",
      header: "Konversi Satuan",
      render: (r) => (
        <div className="flex flex-wrap gap-1">
          {r.unit_conversions
            .filter((u) => toNum(u.factor_to_base) > 1)
            .map((u) => (
              <span
                key={u.unit_id}
                className="px-2 py-0.5 rounded bg-slate-800 border border-slate-700 text-[10px] font-mono text-slate-300"
              >
                {formatQty(u.whole_qty_in_unit)} {u.unit_symbol}
                {toNum(u.remainder_qty_base) > 0
                  ? ` + ${formatQty(u.remainder_qty_base)} ${r.base_unit_symbol}`
                  : ""}
              </span>
            ))}
          {r.unit_conversions.filter((u) => toNum(u.factor_to_base) > 1).length ===
            0 && <span className="text-slate-500">-</span>}
        </div>
      ),
    },
    {
      key: "unit_cost_base",
      header: "HPP / Base",
      align: "right",
      sortValue: (r) => toNum(r.unit_cost_base),
      render: (r) => (
        <span className="font-mono">
          {formatCurrencyIdr(r.unit_cost_base, currencyCode)}
        </span>
      ),
    },
    {
      key: "total_value",
      header: "Total Nilai",
      align: "right",
      sortValue: (r) => toNum(r.total_value),
      render: (r) => (
        <span className="font-mono font-semibold text-emerald-300">
          {formatCurrencyIdr(r.total_value, currencyCode)}
        </span>
      ),
    },
  ];

  const locCols: ReportColumn<ValuationLocationSummary>[] = [
    {
      key: "location_name",
      header: "Lokasi / Gudang",
      sortValue: (r) => r.location_name,
      render: (r) => <span className="font-medium text-white">{r.location_name}</span>,
    },
    {
      key: "product_count",
      header: "Jumlah SKU",
      align: "right",
      sortValue: (r) => r.product_count,
      render: (r) => <span className="font-mono">{r.product_count}</span>,
    },
    {
      key: "total_qty_base",
      header: "Total Qty (Base)",
      align: "right",
      sortValue: (r) => toNum(r.total_qty_base),
      render: (r) => <span className="font-mono">{formatQty(r.total_qty_base)}</span>,
    },
    {
      key: "total_valuation",
      header: "Total Nilai",
      align: "right",
      sortValue: (r) => toNum(r.total_valuation),
      render: (r) => (
        <span className="font-mono font-semibold text-emerald-300">
          {formatCurrencyIdr(r.total_valuation, currencyCode)}
        </span>
      ),
    },
  ];

  const catCols: ReportColumn<ValuationCategorySummary>[] = [
    {
      key: "category_name",
      header: "Kategori",
      sortValue: (r) => r.category_name,
      render: (r) => <span className="font-medium text-white">{r.category_name}</span>,
    },
    {
      key: "product_count",
      header: "Jumlah SKU",
      align: "right",
      sortValue: (r) => r.product_count,
      render: (r) => <span className="font-mono">{r.product_count}</span>,
    },
    {
      key: "total_qty_base",
      header: "Total Qty (Base)",
      align: "right",
      sortValue: (r) => toNum(r.total_qty_base),
      render: (r) => <span className="font-mono">{formatQty(r.total_qty_base)}</span>,
    },
    {
      key: "total_valuation",
      header: "Total Nilai",
      align: "right",
      sortValue: (r) => toNum(r.total_valuation),
      render: (r) => (
        <span className="font-mono font-semibold text-emerald-300">
          {formatCurrencyIdr(r.total_valuation, currencyCode)}
        </span>
      ),
    },
  ];

  return (
    <div className="space-y-4">
      <ReportKpiGrid items={kpis} columns={3} />

      <div className="flex flex-wrap items-center gap-2">
        {(
          [
            { id: "batches", label: "Per Batch & Produk" },
            { id: "location", label: "Ringkasan Per Lokasi" },
            { id: "category", label: "Ringkasan Per Kategori" },
          ] as const
        ).map((tab) => (
          <button
            key={tab.id}
            type="button"
            onClick={() => setView(tab.id)}
            className={`px-3 py-1.5 rounded-xl text-xs font-semibold border transition cursor-pointer ${
              view === tab.id
                ? "bg-indigo-600 text-white border-indigo-500"
                : "bg-slate-900 text-slate-400 border-slate-800 hover:text-white"
            }`}
          >
            {tab.label}
          </button>
        ))}
      </div>

      {view === "batches" && (
        <ReportDataTable
          columns={batchCols}
          data={data?.items ?? []}
          rowKey={(r) => r.batch_id}
          isLoading={isLoading}
        />
      )}
      {view === "location" && (
        <ReportDataTable
          columns={locCols}
          data={data?.by_location ?? []}
          rowKey={(r) => r.location_id}
          isLoading={isLoading}
        />
      )}
      {view === "category" && (
        <ReportDataTable
          columns={catCols}
          data={data?.by_category ?? []}
          rowKey={(r) => r.category_id}
          isLoading={isLoading}
        />
      )}
    </div>
  );
};
