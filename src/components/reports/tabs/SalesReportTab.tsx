import React, { useState } from "react";
import { DollarSign, Info, Percent, Receipt, ShoppingBag } from "lucide-react";
import type {
  SalesByCashierRow,
  SalesByCategoryRow,
  SalesByPaymentMethodRow,
  SalesByProductRow,
  SalesReportData,
  SalesReportItem,
} from "../../../types/reports";
import { ReportDataTable, type ReportColumn } from "../ReportDataTable";
import { ReportKpiGrid } from "../ReportKpiGrid";
import { formatCurrencyIdr, formatDateTimeId, formatQty, toNum } from "../formatters";

type SalesDimension = "invoice" | "product" | "category" | "cashier" | "payment";

interface SalesReportTabProps {
  data?: SalesReportData;
  isLoading: boolean;
  currencyCode?: string;
  activePaymentMethod?: string;
}

export const SalesReportTab: React.FC<SalesReportTabProps> = ({
  data,
  isLoading,
  currencyCode = "IDR",
  activePaymentMethod,
}) => {
  const [dimension, setDimension] = useState<SalesDimension>("invoice");
  const normalizedPmFilter =
    activePaymentMethod &&
    activePaymentMethod.trim() !== "" &&
    activePaymentMethod.trim().toUpperCase() !== "ALL"
      ? activePaymentMethod.trim().toUpperCase()
      : null;

  const kpis = [
    {
      label: "Total Transaksi",
      value: String(data?.total_sales_count ?? 0),
      icon: Receipt,
      tone: "indigo" as const,
    },
    {
      label: "Omzet Kotor (Subtotal)",
      value: formatCurrencyIdr(data?.total_gross_sales, currencyCode),
      icon: ShoppingBag,
      tone: "slate" as const,
    },
    {
      label: "Diskon & Pajak",
      value: formatCurrencyIdr(data?.total_discount, currencyCode),
      sublabel: `Pajak: ${formatCurrencyIdr(data?.total_tax, currencyCode)}`,
      icon: Percent,
      tone: "amber" as const,
    },
    {
      label: "Penjualan Bersih",
      value: formatCurrencyIdr(data?.total_net_sales, currencyCode),
      sublabel: `Grand Total: ${formatCurrencyIdr(data?.total_grand_sales, currencyCode)}`,
      icon: DollarSign,
      tone: "emerald" as const,
    },
  ];

  const invoiceCols: ReportColumn<SalesReportItem>[] = [
    {
      key: "invoice_number",
      header: "No. Faktur",
      sortValue: (r) => r.invoice_number,
      render: (r) => (
        <span className="font-mono font-semibold text-indigo-300">
          {r.invoice_number}
        </span>
      ),
    },
    {
      key: "sale_date",
      header: "Tanggal",
      sortValue: (r) => r.sale_date,
      render: (r) => formatDateTimeId(r.sale_date),
    },
    {
      key: "location_name",
      header: "Lokasi",
      sortValue: (r) => r.location_name,
      render: (r) => r.location_name,
    },
    {
      key: "cashier_name",
      header: "Kasir",
      sortValue: (r) => r.cashier_name,
      render: (r) => r.cashier_name,
    },
    {
      key: "customer_name",
      header: "Pelanggan",
      sortValue: (r) => r.customer_name ?? "",
      render: (r) => r.customer_name || <span className="text-slate-500">Umum</span>,
    },
    {
      key: "net_sales",
      header: "Penjualan Bersih",
      align: "right",
      sortValue: (r) => toNum(r.net_sales),
      render: (r) => (
        <span className="font-mono">
          {formatCurrencyIdr(r.net_sales, currencyCode)}
        </span>
      ),
    },
    {
      key: "grand_total",
      header: "Grand Total",
      align: "right",
      sortValue: (r) => toNum(r.grand_total),
      render: (r) => (
        <span className="font-mono font-semibold text-white">
          {formatCurrencyIdr(r.grand_total, currencyCode)}
        </span>
      ),
    },
    {
      key: "status",
      header: "Status",
      align: "center",
      sortValue: (r) => `${r.status}-${r.payment_status}`,
      render: (r) => (
        <div className="flex items-center justify-center gap-1">
          <span
            className={`px-2 py-0.5 rounded-full border text-[10px] font-bold ${
              r.status === "VOIDED"
                ? "bg-rose-500/15 text-rose-400 border-rose-500/30"
                : "bg-emerald-500/15 text-emerald-400 border-emerald-500/30"
            }`}
          >
            {r.status}
          </span>
          <span
            className={`px-2 py-0.5 rounded-full border text-[10px] font-bold ${
              r.payment_status === "PAID"
                ? "bg-indigo-500/15 text-indigo-300 border-indigo-500/30"
                : "bg-amber-500/15 text-amber-300 border-amber-500/30"
            }`}
          >
            {r.payment_status}
          </span>
        </div>
      ),
    },
    {
      key: "payment_methods",
      header: "Metode",
      render: (r) =>
        r.payment_methods.length > 0 ? r.payment_methods.join(", ") : "-",
    },
  ];

  const productCols: ReportColumn<SalesByProductRow>[] = [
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
      header: "Qty (Base)",
      align: "right",
      sortValue: (r) => toNum(r.qty_base_sold),
      render: (r) => (
        <span className="font-mono">
          {formatQty(r.qty_base_sold)} {r.base_unit_symbol}
        </span>
      ),
    },
    {
      key: "gross_sales",
      header: "Omzet Kotor",
      align: "right",
      sortValue: (r) => toNum(r.gross_sales),
      render: (r) => (
        <span className="font-mono">{formatCurrencyIdr(r.gross_sales, currencyCode)}</span>
      ),
    },
    {
      key: "net_sales",
      header: "Penjualan Bersih",
      align: "right",
      sortValue: (r) => toNum(r.net_sales),
      render: (r) => (
        <span className="font-mono font-semibold text-emerald-300">
          {formatCurrencyIdr(r.net_sales, currencyCode)}
        </span>
      ),
    },
    {
      key: "transaction_count",
      header: "Transaksi",
      align: "right",
      sortValue: (r) => r.transaction_count,
      render: (r) => <span className="font-mono">{r.transaction_count}</span>,
    },
  ];

  const categoryCols: ReportColumn<SalesByCategoryRow>[] = [
    {
      key: "category_name",
      header: "Kategori",
      sortValue: (r) => r.category_name,
      render: (r) => <span className="font-medium text-white">{r.category_name}</span>,
    },
    {
      key: "qty_base_sold",
      header: "Total Qty (Base)",
      align: "right",
      sortValue: (r) => toNum(r.qty_base_sold),
      render: (r) => <span className="font-mono">{formatQty(r.qty_base_sold)}</span>,
    },
    {
      key: "net_sales",
      header: "Penjualan Bersih",
      align: "right",
      sortValue: (r) => toNum(r.net_sales),
      render: (r) => (
        <span className="font-mono font-semibold text-emerald-300">
          {formatCurrencyIdr(r.net_sales, currencyCode)}
        </span>
      ),
    },
    {
      key: "transaction_count",
      header: "Transaksi",
      align: "right",
      sortValue: (r) => r.transaction_count,
      render: (r) => <span className="font-mono">{r.transaction_count}</span>,
    },
  ];

  const cashierCols: ReportColumn<SalesByCashierRow>[] = [
    {
      key: "cashier_name",
      header: "Nama Kasir",
      sortValue: (r) => r.cashier_name,
      render: (r) => (
        <div>
          <div className="font-medium text-white">{r.cashier_name}</div>
          <div className="text-[11px] text-slate-500">@{r.cashier_username}</div>
        </div>
      ),
    },
    {
      key: "transaction_count",
      header: "Jml Transaksi",
      align: "right",
      sortValue: (r) => r.transaction_count,
      render: (r) => <span className="font-mono">{r.transaction_count}</span>,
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
      key: "grand_total",
      header: "Grand Total",
      align: "right",
      sortValue: (r) => toNum(r.grand_total),
      render: (r) => (
        <span className="font-mono font-semibold text-emerald-300">
          {formatCurrencyIdr(r.grand_total, currencyCode)}
        </span>
      ),
    },
  ];

  const paymentCols: ReportColumn<SalesByPaymentMethodRow>[] = [
    {
      key: "payment_method",
      header: "Metode Pembayaran",
      sortValue: (r) => r.payment_method,
      render: (r) => (
        <span className="px-2.5 py-0.5 rounded-full bg-indigo-500/15 text-indigo-300 border border-indigo-500/30 text-[11px] font-bold">
          {r.payment_method}
        </span>
      ),
    },
    {
      key: "payment_count",
      header: "Jumlah Pembayaran",
      align: "right",
      sortValue: (r) => r.payment_count,
      render: (r) => <span className="font-mono">{r.payment_count}</span>,
    },
    {
      key: "total_amount",
      header: "Total Nominal",
      align: "right",
      sortValue: (r) => toNum(r.total_amount),
      render: (r) => (
        <span className="font-mono font-semibold text-emerald-300">
          {formatCurrencyIdr(r.total_amount, currencyCode)}
        </span>
      ),
    },
  ];

  return (
    <div className="space-y-4">
      {normalizedPmFilter && (
        <div
          data-testid="sales-payment-filter-note"
          className="px-4 py-3 rounded-xl bg-indigo-950/50 border border-indigo-500/30 text-xs text-indigo-200 flex items-start gap-2.5"
        >
          <Info className="w-4 h-4 text-indigo-400 shrink-0 mt-0.5" />
          <div className="space-y-0.5">
            <div className="flex flex-wrap items-center gap-2">
              <span className="px-2 py-0.5 rounded-full bg-indigo-500/20 border border-indigo-400/30 text-[10px] font-bold text-indigo-200">
                Filter Metode Bayar: {normalizedPmFilter}
              </span>
              <span className="font-semibold text-white">
                Rekonsiliasi Total Faktur vs Leg Pembayaran
              </span>
            </div>
            <p className="text-slate-300 leading-relaxed">
              KPI di atas serta tabel Per Transaksi / Produk / Kategori / Kasir
              menampilkan nilai penuh faktur yang memuat pembayaran{" "}
              <strong className="text-white">{normalizedPmFilter}</strong>{" "}
              (termasuk transaksi split payment), sedangkan tab{" "}
              <strong className="text-white">Per Metode Bayar</strong>{" "}
              menampilkan total nominal bersih khusus leg{" "}
              <strong className="text-white">{normalizedPmFilter}</strong>.
            </p>
          </div>
        </div>
      )}

      <ReportKpiGrid items={kpis} columns={4} />

      <div className="flex flex-wrap items-center gap-2">
        {(
          [
            { id: "invoice", label: "Per Transaksi" },
            { id: "product", label: "Per Produk" },
            { id: "category", label: "Per Kategori" },
            { id: "cashier", label: "Per Kasir" },
            { id: "payment", label: "Per Metode Bayar" },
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

      {dimension === "invoice" && (
        <ReportDataTable
          columns={invoiceCols}
          data={data?.items ?? []}
          rowKey={(r) => r.sale_id}
          isLoading={isLoading}
        />
      )}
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
      {dimension === "cashier" && (
        <ReportDataTable
          columns={cashierCols}
          data={data?.by_cashier ?? []}
          rowKey={(r) => r.cashier_id}
          isLoading={isLoading}
        />
      )}
      {dimension === "payment" && (
        <ReportDataTable
          columns={paymentCols}
          data={data?.by_payment_method ?? []}
          rowKey={(r) => r.payment_method}
          isLoading={isLoading}
        />
      )}
    </div>
  );
};
