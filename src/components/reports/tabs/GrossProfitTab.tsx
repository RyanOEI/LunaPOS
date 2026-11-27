import React, { useState } from "react";
import { Layers, Percent, ShoppingBag, TrendingUp } from "lucide-react";
import type {
  GrossProfitCategoryRow,
  GrossProfitInvoiceRow,
  GrossProfitProductRow,
  GrossProfitReportData,
} from "../../../types/reports";
import { ReportDataTable, type ReportColumn } from "../ReportDataTable";
import { ReportKpiGrid } from "../ReportKpiGrid";
import {
  formatCurrencyIdr,
  formatDateTimeId,
  formatPercent,
  formatQty,
  toNum,
} from "../formatters";

type GpDimension = "product" | "category" | "invoice";

function MarginBadge({ val }: { val: string | number }) {
  const n = toNum(val);
  const cls =
    n >= 20
      ? "bg-emerald-500/15 text-emerald-400 border-emerald-500/30"
      : n >= 5
      ? "bg-amber-500/15 text-amber-300 border-amber-500/30"
      : "bg-rose-500/15 text-rose-400 border-rose-500/30";
  return (
    <span className={`px-2 py-0.5 rounded-full border text-[10px] font-bold font-mono ${cls}`}>
      {formatPercent(n)}
    </span>
  );
}

export const GrossProfitTab: React.FC<{
  data?: GrossProfitReportData;
  isLoading: boolean;
  currencyCode?: string;
}> = ({ data, isLoading, currencyCode = "IDR" }) => {
  const [dimension, setDimension] = useState<GpDimension>("product");

  const kpis = [
    {
      label: "Penjualan Bersih (Net)",
      value: formatCurrencyIdr(data?.total_net_sales, currencyCode),
      sublabel: `${data?.total_sales_count ?? 0} Faktur Completed`,
      icon: ShoppingBag,
      tone: "indigo" as const,
    },
    {
      label: "Total HPP (FIFO COGS)",
      value: formatCurrencyIdr(data?.total_cogs, currencyCode),
      icon: Layers,
      tone: "amber" as const,
    },
    {
      label: "Laba Kotor (Gross Profit)",
      value: formatCurrencyIdr(data?.gross_profit, currencyCode),
      icon: TrendingUp,
      tone: toNum(data?.gross_profit) >= 0 ? ("emerald" as const) : ("rose" as const),
    },
    {
      label: "Margin Kotor (%)",
      value: formatPercent(data?.gross_margin_percent),
      icon: Percent,
      tone: "emerald" as const,
    },
  ];

  const productCols: ReportColumn<GrossProfitProductRow>[] = [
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
      key: "qty_base_sold",
      header: "Qty Terjual",
      align: "right",
      sortValue: (r) => toNum(r.qty_base_sold),
      render: (r) => (
        <span className="font-mono">
          {formatQty(r.qty_base_sold)} {r.base_unit_symbol}
        </span>
      ),
    },
    {
      key: "net_sales",
      header: "Penjualan Bersih",
      align: "right",
      sortValue: (r) => toNum(r.net_sales),
      render: (r) => (
        <span className="font-mono">{formatCurrencyIdr(r.net_sales, currencyCode)}</span>
      ),
    },
    {
      key: "cogs_fifo",
      header: "HPP FIFO",
      align: "right",
      sortValue: (r) => toNum(r.cogs_fifo),
      render: (r) => (
        <span className="font-mono text-amber-300">
          {formatCurrencyIdr(r.cogs_fifo, currencyCode)}
        </span>
      ),
    },
    {
      key: "gross_profit",
      header: "Laba Kotor",
      align: "right",
      sortValue: (r) => toNum(r.gross_profit),
      render: (r) => (
        <span
          className={`font-mono font-semibold ${
            toNum(r.gross_profit) >= 0 ? "text-emerald-300" : "text-rose-400"
          }`}
        >
          {formatCurrencyIdr(r.gross_profit, currencyCode)}
        </span>
      ),
    },
    {
      key: "gross_margin_percent",
      header: "Margin %",
      align: "center",
      sortValue: (r) => toNum(r.gross_margin_percent),
      render: (r) => <MarginBadge val={r.gross_margin_percent} />,
    },
  ];

  const categoryCols: ReportColumn<GrossProfitCategoryRow>[] = [
    {
      key: "category_name",
      header: "Kategori",
      sortValue: (r) => r.category_name,
      render: (r) => <span className="font-medium text-white">{r.category_name}</span>,
    },
    {
      key: "net_sales",
      header: "Penjualan Bersih",
      align: "right",
      sortValue: (r) => toNum(r.net_sales),
      render: (r) => (
        <span className="font-mono">{formatCurrencyIdr(r.net_sales, currencyCode)}</span>
      ),
    },
    {
      key: "cogs_fifo",
      header: "HPP FIFO",
      align: "right",
      sortValue: (r) => toNum(r.cogs_fifo),
      render: (r) => (
        <span className="font-mono text-amber-300">
          {formatCurrencyIdr(r.cogs_fifo, currencyCode)}
        </span>
      ),
    },
    {
      key: "gross_profit",
      header: "Laba Kotor",
      align: "right",
      sortValue: (r) => toNum(r.gross_profit),
      render: (r) => (
        <span className="font-mono font-semibold text-emerald-300">
          {formatCurrencyIdr(r.gross_profit, currencyCode)}
        </span>
      ),
    },
    {
      key: "gross_margin_percent",
      header: "Margin %",
      align: "center",
      sortValue: (r) => toNum(r.gross_margin_percent),
      render: (r) => <MarginBadge val={r.gross_margin_percent} />,
    },
  ];

  const invoiceCols: ReportColumn<GrossProfitInvoiceRow>[] = [
    {
      key: "invoice_number",
      header: "No. Faktur",
      sortValue: (r) => r.invoice_number,
      render: (r) => <span className="font-mono text-indigo-300">{r.invoice_number}</span>,
    },
    {
      key: "sale_date",
      header: "Tanggal",
      sortValue: (r) => r.sale_date,
      render: (r) => formatDateTimeId(r.sale_date),
    },
    {
      key: "cashier_name",
      header: "Kasir",
      sortValue: (r) => r.cashier_name,
      render: (r) => r.cashier_name,
    },
    {
      key: "net_sales",
      header: "Penjualan Bersih",
      align: "right",
      sortValue: (r) => toNum(r.net_sales),
      render: (r) => (
        <span className="font-mono">{formatCurrencyIdr(r.net_sales, currencyCode)}</span>
      ),
    },
    {
      key: "cogs_fifo",
      header: "HPP FIFO",
      align: "right",
      sortValue: (r) => toNum(r.cogs_fifo),
      render: (r) => (
        <span className="font-mono text-amber-300">
          {formatCurrencyIdr(r.cogs_fifo, currencyCode)}
        </span>
      ),
    },
    {
      key: "gross_profit",
      header: "Laba Kotor",
      align: "right",
      sortValue: (r) => toNum(r.gross_profit),
      render: (r) => (
        <span className="font-mono font-semibold text-emerald-300">
          {formatCurrencyIdr(r.gross_profit, currencyCode)}
        </span>
      ),
    },
    {
      key: "gross_margin_percent",
      header: "Margin %",
      align: "center",
      sortValue: (r) => toNum(r.gross_margin_percent),
      render: (r) => <MarginBadge val={r.gross_margin_percent} />,
    },
  ];

  return (
    <div className="space-y-4">
      <ReportKpiGrid items={kpis} columns={4} />

      <div className="flex flex-wrap items-center gap-2">
        {(
          [
            { id: "product", label: "Per Produk" },
            { id: "category", label: "Per Kategori" },
            { id: "invoice", label: "Per Faktur" },
          ] as const
        ).map((tab) => (
          <button
            key={tab.id}
            type="button"
            onClick={() => setDimension(tab.id)}
            className={`px-3 py-1.5 rounded-xl text-xs font-semibold border transition cursor-pointer ${
              dimension === tab.id
                ? "bg-indigo-600 text-white border-indigo-500"
                : "bg-slate-900 text-slate-400 border-slate-800 hover:text-white"
            }`}
          >
            {tab.label}
          </button>
        ))}
      </div>

      {dimension === "product" && (
        <ReportDataTable
          columns={productCols}
          data={data?.by_product ?? []}
          rowKey={(r) => r.product_id}
          isLoading={isLoading}
        />
      )}
      {dimension === "category" && (
        <ReportDataTable
          columns={categoryCols}
          data={data?.by_category ?? []}
          rowKey={(r) => r.category_id}
          isLoading={isLoading}
        />
      )}
      {dimension === "invoice" && (
        <ReportDataTable
          columns={invoiceCols}
          data={data?.by_invoice ?? []}
          rowKey={(r) => r.sale_id}
          isLoading={isLoading}
        />
      )}
    </div>
  );
};
