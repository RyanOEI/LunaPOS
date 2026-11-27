import React, { useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import {
  AlertTriangle,
  ArrowDownLeft,
  CheckCircle2,
  RefreshCw,
  Search,
  ShieldAlert,
} from "lucide-react";
import { api } from "../../lib/tauri";
import type { LowStockAlertRow } from "../../types/inventory";

interface LowStockAlertsScreenProps {
  onCreateReceiptForProduct: (productId: string) => void;
}

export const LowStockAlertsScreen: React.FC<LowStockAlertsScreenProps> = ({
  onCreateReceiptForProduct,
}) => {
  const [search, setSearch] = useState("");
  const [levelFilter, setLevelFilter] = useState<string>("ALL");

  const {
    data: alerts = [],
    isLoading,
    isFetching,
    refetch,
  } = useQuery<LowStockAlertRow[]>({
    queryKey: ["inventory-alerts"],
    queryFn: () => api.inventoryLowStockAlerts(),
  });

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return alerts.filter((row) => {
      const matchesSearch =
        !q ||
        row.sku.toLowerCase().includes(q) ||
        row.product_name.toLowerCase().includes(q);
      const matchesLevel =
        levelFilter === "ALL" || row.alert_level === levelFilter;
      return matchesSearch && matchesLevel;
    });
  }, [alerts, search, levelFilter]);

  const criticalCount = useMemo(
    () =>
      alerts.filter((a) => a.alert_level === "CRITICAL_MIN_STOCK").length,
    [alerts]
  );

  const reorderCount = useMemo(
    () => alerts.filter((a) => a.alert_level === "REORDER_POINT").length,
    [alerts]
  );

  return (
    <div className="space-y-6">
      {/* KPI Summary */}
      <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
        <div className="p-4 rounded-2xl bg-slate-900 border border-rose-500/30 flex items-center justify-between">
          <div>
            <div className="text-xs text-rose-300 font-medium">
              Stok Kritis (&le; Min Stock)
            </div>
            <div className="text-2xl font-bold text-rose-400 mt-1">
              {criticalCount} Produk
            </div>
            <div className="text-[11px] text-slate-400 mt-0.5">
              Segera lakukan pemesanan ulang (URGENT)
            </div>
          </div>
          <div className="p-3 rounded-xl bg-rose-500/15 text-rose-400 border border-rose-500/20">
            <ShieldAlert className="w-5 h-5" />
          </div>
        </div>

        <div className="p-4 rounded-2xl bg-slate-900 border border-amber-500/30 flex items-center justify-between">
          <div>
            <div className="text-xs text-amber-300 font-medium">
              Titik Reorder (&le; Reorder Point)
            </div>
            <div className="text-2xl font-bold text-amber-400 mt-1">
              {reorderCount} Produk
            </div>
            <div className="text-[11px] text-slate-400 mt-0.5">
              Mendekati batas aman persediaan
            </div>
          </div>
          <div className="p-3 rounded-xl bg-amber-500/15 text-amber-400 border border-amber-500/20">
            <AlertTriangle className="w-5 h-5" />
          </div>
        </div>
      </div>

      {/* Filters */}
      <div className="flex flex-col sm:flex-row items-stretch sm:items-center justify-between gap-3">
        <div className="flex flex-col sm:flex-row items-stretch sm:items-center gap-3 flex-1">
          <div className="relative flex-1 max-w-sm">
            <Search className="w-4 h-4 absolute left-3.5 top-1/2 -translate-y-1/2 text-slate-500" />
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Cari SKU atau nama produk..."
              className="w-full pl-10 pr-4 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white placeholder-slate-500 text-xs focus:outline-none focus:border-indigo-500"
            />
          </div>

          <select
            value={levelFilter}
            onChange={(e) => setLevelFilter(e.target.value)}
            className="px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500 cursor-pointer"
          >
            <option value="ALL">Semua Level Peringatan</option>
            <option value="CRITICAL_MIN_STOCK">Kritis (&le; Min Stock)</option>
            <option value="REORDER_POINT">Reorder Point</option>
          </select>
        </div>

        <button
          onClick={() => refetch()}
          disabled={isFetching}
          className="px-4 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 text-slate-200 text-xs font-semibold flex items-center justify-center gap-2 transition cursor-pointer"
        >
          <RefreshCw
            className={`w-3.5 h-3.5 ${isFetching ? "animate-spin" : ""}`}
          />
          Periksa Ulang
        </button>
      </div>

      {/* Alerts Table */}
      <div className="rounded-2xl bg-slate-900 border border-slate-800 overflow-hidden shadow-sm">
        <div className="overflow-x-auto">
          <table className="w-full text-left text-xs">
            <thead className="bg-slate-950/60 text-slate-400 font-semibold border-b border-slate-800">
              <tr>
                <th className="px-5 py-3.5">SKU</th>
                <th className="px-5 py-3.5">Nama Barang</th>
                <th className="px-5 py-3.5 text-right">Stok Saat Ini</th>
                <th className="px-5 py-3.5 text-right">Batas Min Stock</th>
                <th className="px-5 py-3.5 text-right">Titik Reorder</th>
                <th className="px-5 py-3.5">Status</th>
                <th className="px-5 py-3.5 text-right">Aksi</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-800/60 text-slate-300">
              {isLoading ? (
                <tr>
                  <td
                    colSpan={7}
                    className="px-5 py-8 text-center text-slate-500"
                  >
                    Memeriksa peringatan stok...
                  </td>
                </tr>
              ) : filtered.length === 0 ? (
                <tr>
                  <td
                    colSpan={7}
                    className="px-5 py-12 text-center text-slate-400"
                  >
                    <CheckCircle2 className="w-8 h-8 mx-auto mb-2 text-emerald-400 opacity-80" />
                    <div className="font-semibold text-white">
                      Semua Persediaan Aman!
                    </div>
                    <div className="text-xs text-slate-500 mt-0.5">
                      Tidak ada produk yang berada di bawah batas minimum atau reorder point.
                    </div>
                  </td>
                </tr>
              ) : (
                filtered.map((row) => {
                  const isCritical = row.alert_level === "CRITICAL_MIN_STOCK";
                  return (
                    <tr
                      key={row.product_id}
                      className="hover:bg-slate-800/30 transition"
                    >
                      <td className="px-5 py-3.5">
                        <span className="px-2.5 py-1 rounded-lg bg-slate-950 font-mono text-indigo-400 font-bold border border-slate-800">
                          {row.sku}
                        </span>
                      </td>
                      <td className="px-5 py-3.5 font-semibold text-white">
                        {row.product_name}
                      </td>
                      <td className="px-5 py-3.5 text-right font-mono font-bold">
                        <span
                          className={
                            isCritical ? "text-rose-400" : "text-amber-300"
                          }
                        >
                          {Number(row.current_qty_base).toLocaleString(
                            "id-ID",
                            { maximumFractionDigits: 4 }
                          )}{" "}
                          {row.base_unit_symbol}
                        </span>
                      </td>
                      <td className="px-5 py-3.5 text-right text-slate-300">
                        <div>
                          {Number(row.min_stock_qty).toLocaleString("id-ID")}{" "}
                          {row.min_stock_unit_symbol}
                        </div>
                        <div className="text-[10px] text-slate-500">
                          (
                          {Number(row.min_stock_base_threshold).toLocaleString(
                            "id-ID"
                          )}{" "}
                          {row.base_unit_symbol})
                        </div>
                      </td>
                      <td className="px-5 py-3.5 text-right text-slate-300">
                        <div>
                          {Number(row.reorder_point_qty).toLocaleString(
                            "id-ID"
                          )}{" "}
                          {row.reorder_point_unit_symbol}
                        </div>
                        <div className="text-[10px] text-slate-500">
                          (
                          {Number(
                            row.reorder_point_base_threshold
                          ).toLocaleString("id-ID")}{" "}
                          {row.base_unit_symbol})
                        </div>
                      </td>
                      <td className="px-5 py-3.5">
                        {isCritical ? (
                          <span className="px-2.5 py-1 rounded-lg bg-rose-500/20 border border-rose-500/30 text-rose-300 text-[11px] font-bold inline-flex items-center gap-1">
                            <ShieldAlert className="w-3.5 h-3.5" />
                            Kritis &le; Min Stock
                          </span>
                        ) : (
                          <span className="px-2.5 py-1 rounded-lg bg-amber-500/20 border border-amber-500/30 text-amber-300 text-[11px] font-bold inline-flex items-center gap-1">
                            <AlertTriangle className="w-3.5 h-3.5" />
                            Reorder Point
                          </span>
                        )}
                      </td>
                      <td className="px-5 py-3.5 text-right">
                        <button
                          onClick={() =>
                            onCreateReceiptForProduct(row.product_id)
                          }
                          className="px-3 py-1.5 rounded-lg bg-emerald-600/20 hover:bg-emerald-600/40 text-emerald-300 border border-emerald-500/30 text-[11px] font-semibold inline-flex items-center gap-1.5 transition cursor-pointer"
                        >
                          <ArrowDownLeft className="w-3.5 h-3.5" />
                          Buat Penerimaan
                        </button>
                      </td>
                    </tr>
                  );
                })
              )}
            </tbody>
          </table>
        </div>
      </div>
    </div>
  );
};
