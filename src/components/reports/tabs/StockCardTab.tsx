import React from "react";
import { ArrowDownLeft, ArrowUpRight, ClipboardList, Package } from "lucide-react";
import type { StockCardMovementItem, StockCardReportData } from "../../../types/reports";
import { ReportDataTable, type ReportColumn } from "../ReportDataTable";
import { ReportKpiGrid } from "../ReportKpiGrid";
import { formatCurrencyIdr, formatDateTimeId, formatQty, toNum } from "../formatters";

const IN_TYPES = new Set(["RECEIPT", "TRANSFER_IN", "ADJUSTMENT_IN", "SALE_VOID"]);

export const StockCardTab: React.FC<{
  productSelected: boolean;
  data?: StockCardReportData;
  isLoading: boolean;
  currencyCode?: string;
}> = ({ productSelected, data, isLoading, currencyCode = "IDR" }) => {
  if (!productSelected) {
    return (
      <div className="p-12 rounded-2xl bg-slate-900 border border-slate-800 text-center space-y-2">
        <ClipboardList className="w-8 h-8 text-indigo-400 mx-auto" />
        <h3 className="text-sm font-semibold text-white">
          Pilih Produk Terlebih Dahulu
        </h3>
        <p className="text-xs text-slate-400 max-w-md mx-auto">
          Gunakan dropdown Produk pada filter di atas untuk menampilkan kartu stok perpetual beserta saldo awal, mutasi masuk/keluar, dan saldo berjalan.
        </p>
      </div>
    );
  }

  const unit = data?.base_unit_symbol ?? "";
  const kpis = [
    {
      label: "Saldo Awal",
      value: `${formatQty(data?.opening_balance)} ${unit}`,
      sublabel: data ? `${data.sku} — ${data.product_name}` : undefined,
      icon: Package,
      tone: "slate" as const,
    },
    {
      label: "Total Masuk",
      value: `+${formatQty(data?.total_in)} ${unit}`,
      icon: ArrowDownLeft,
      tone: "emerald" as const,
    },
    {
      label: "Total Keluar",
      value: `-${formatQty(data?.total_out)} ${unit}`,
      icon: ArrowUpRight,
      tone: "rose" as const,
    },
    {
      label: "Saldo Akhir",
      value: `${formatQty(data?.closing_balance)} ${unit}`,
      icon: ClipboardList,
      tone: "indigo" as const,
    },
  ];

  const cols: ReportColumn<StockCardMovementItem>[] = [
    {
      key: "date",
      header: "Tanggal",
      sortValue: (r) => r.movement_id,
      render: (r) => formatDateTimeId(r.date),
    },
    {
      key: "movement_type",
      header: "Tipe Mutasi",
      sortValue: (r) => r.movement_type,
      render: (r) => {
        const isIn = IN_TYPES.has(r.movement_type);
        return (
          <span
            className={`px-2 py-0.5 rounded-full border text-[10px] font-bold ${
              isIn
                ? "bg-emerald-500/15 text-emerald-400 border-emerald-500/30"
                : "bg-rose-500/15 text-rose-400 border-rose-500/30"
            }`}
          >
            {r.movement_type}
          </span>
        );
      },
    },
    {
      key: "location_name",
      header: "Lokasi",
      sortValue: (r) => r.location_name,
      render: (r) => r.location_name,
    },
    {
      key: "batch_number",
      header: "Batch",
      sortValue: (r) => r.batch_number,
      render: (r) => <span className="font-mono text-slate-300">{r.batch_number}</span>,
    },
    {
      key: "reference_number",
      header: "No. Referensi",
      sortValue: (r) => r.reference_number,
      render: (r) => (
        <div>
          <div className="font-mono text-indigo-300">{r.reference_number}</div>
          <div className="text-[10px] text-slate-500">{r.reference_type}</div>
        </div>
      ),
    },
    {
      key: "qty_in",
      header: "Masuk",
      align: "right",
      sortValue: (r) => toNum(r.qty_in),
      render: (r) =>
        toNum(r.qty_in) > 0 ? (
          <span className="font-mono text-emerald-400 font-semibold">
            +{formatQty(r.qty_in)}
          </span>
        ) : (
          <span className="text-slate-600">-</span>
        ),
    },
    {
      key: "qty_out",
      header: "Keluar",
      align: "right",
      sortValue: (r) => toNum(r.qty_out),
      render: (r) =>
        toNum(r.qty_out) > 0 ? (
          <span className="font-mono text-rose-400 font-semibold">
            -{formatQty(r.qty_out)}
          </span>
        ) : (
          <span className="text-slate-600">-</span>
        ),
    },
    {
      key: "balance",
      header: "Saldo Berjalan",
      align: "right",
      sortValue: (r) => toNum(r.balance),
      render: (r) => (
        <span className="font-mono font-bold text-white">
          {formatQty(r.balance)} {r.unit_symbol}
        </span>
      ),
    },
    {
      key: "unit_cost_base",
      header: "HPP / Base",
      align: "right",
      sortValue: (r) => toNum(r.unit_cost_base),
      render: (r) => (
        <span className="font-mono">{formatCurrencyIdr(r.unit_cost_base, currencyCode)}</span>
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
      <ReportKpiGrid items={kpis} columns={4} />
      <ReportDataTable
        columns={cols}
        data={data?.movements ?? []}
        rowKey={(r) => r.movement_id}
        isLoading={isLoading}
        emptyMessage="Belum ada pergerakan stok pada periode ini."
      />
    </div>
  );
};
