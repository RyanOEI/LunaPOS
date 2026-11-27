import React, { useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import {
  Boxes,
  DollarSign,
  Filter,
  Layers,
  MapPin,
  Package,
  RefreshCw,
  Search,
} from "lucide-react";
import { api } from "../../lib/tauri";
import type { ProductStockSummary } from "../../types/inventory";
import type { Category, StorageLocation } from "../../types/master";
import { BatchBrowserModal } from "./BatchBrowserModal";

export const StockMonitoringScreen: React.FC = () => {
  const [search, setSearch] = useState("");
  const [locationFilter, setLocationFilter] = useState<string>("ALL");
  const [categoryFilter, setCategoryFilter] = useState<string>("ALL");
  const [onlyPositiveStock, setOnlyPositiveStock] = useState(false);

  const [selectedBatchTarget, setSelectedBatchTarget] = useState<{
    productId: string;
    productName: string;
    productSku: string;
    locationId: string | null;
  } | null>(null);

  const {
    data: summaries = [],
    isLoading,
    refetch,
    isFetching,
  } = useQuery<ProductStockSummary[]>({
    queryKey: ["inventory-summary"],
    queryFn: () => api.inventoryStockSummary(),
  });

  const { data: locations = [] } = useQuery<StorageLocation[]>({
    queryKey: ["locations"],
    queryFn: () => api.locationList(),
  });

  const { data: categories = [] } = useQuery<Category[]>({
    queryKey: ["categories"],
    queryFn: () => api.categoryList(),
  });

  const filtered = useMemo(() => {
    const q = search.trim().toLowerCase();
    return summaries.filter((row) => {
      const matchesSearch =
        !q ||
        row.sku.toLowerCase().includes(q) ||
        row.product_name.toLowerCase().includes(q) ||
        row.category_name.toLowerCase().includes(q);
      const matchesLoc =
        locationFilter === "ALL" || row.location_id === locationFilter;
      const matchesCat =
        categoryFilter === "ALL" || row.category_id === categoryFilter;
      const matchesStock =
        !onlyPositiveStock || Number(row.total_qty_base) > 0;
      return matchesSearch && matchesLoc && matchesCat && matchesStock;
    });
  }, [summaries, search, locationFilter, categoryFilter, onlyPositiveStock]);

  const totals = useMemo(() => {
    const uniqueProducts = new Set<string>();
    let totalQty = 0;
    let totalValue = 0;
    for (const r of filtered) {
      uniqueProducts.add(r.product_id);
      totalQty += Number(r.total_qty_base) || 0;
      totalValue += Number(r.total_inventory_value) || 0;
    }
    return {
      productCount: uniqueProducts.size,
      totalQty,
      totalValue,
      rowCount: filtered.length,
    };
  }, [filtered]);

  const formatRupiah = (val: number) =>
    new Intl.NumberFormat("id-ID", {
      style: "currency",
      currency: "IDR",
      maximumFractionDigits: 0,
    }).format(val);

  return (
    <div className="space-y-6">
      {/* KPI Cards */}
      <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
        <div className="p-4 rounded-2xl bg-slate-900 border border-slate-800 flex items-center justify-between">
          <div>
            <div className="text-xs text-slate-400">SKU Aktif Ditampilkan</div>
            <div className="text-2xl font-bold text-white mt-1">
              {totals.productCount}
            </div>
            <div className="text-[11px] text-slate-500 mt-0.5">
              {totals.rowCount} baris ringkasan produk-lokasi
            </div>
          </div>
          <div className="p-3 rounded-xl bg-indigo-500/15 text-indigo-400 border border-indigo-500/20">
            <Boxes className="w-5 h-5" />
          </div>
        </div>

        <div className="p-4 rounded-2xl bg-slate-900 border border-slate-800 flex items-center justify-between">
          <div>
            <div className="text-xs text-slate-400">
              Total Kuantitas (Satuan Dasar)
            </div>
            <div className="text-2xl font-bold text-emerald-400 mt-1">
              {totals.totalQty.toLocaleString("id-ID", {
                maximumFractionDigits: 4,
              })}
            </div>
            <div className="text-[11px] text-slate-500 mt-0.5">
              Agregasi real-time dari batch FIFO aktif
            </div>
          </div>
          <div className="p-3 rounded-xl bg-emerald-500/15 text-emerald-400 border border-emerald-500/20">
            <Package className="w-5 h-5" />
          </div>
        </div>

        <div className="p-4 rounded-2xl bg-slate-900 border border-slate-800 flex items-center justify-between">
          <div>
            <div className="text-xs text-slate-400">
              Nilai Persediaan (HPP FIFO)
            </div>
            <div className="text-2xl font-bold text-amber-400 mt-1">
              {formatRupiah(totals.totalValue)}
            </div>
            <div className="text-[11px] text-slate-500 mt-0.5">
              Akumulasi sisa qty × harga pokok batch
            </div>
          </div>
          <div className="p-3 rounded-xl bg-amber-500/15 text-amber-400 border border-amber-500/20">
            <DollarSign className="w-5 h-5" />
          </div>
        </div>
      </div>

      {/* Filters Bar */}
      <div className="flex flex-col lg:flex-row items-stretch lg:items-center justify-between gap-3">
        <div className="flex flex-col sm:flex-row items-stretch sm:items-center gap-3 flex-1">
          <div className="relative flex-1 max-w-sm">
            <Search className="w-4 h-4 absolute left-3.5 top-1/2 -translate-y-1/2 text-slate-500" />
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Cari SKU atau nama barang..."
              className="w-full pl-10 pr-4 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white placeholder-slate-500 text-xs focus:outline-none focus:border-indigo-500 transition"
            />
          </div>

          <div className="flex items-center gap-1.5">
            <MapPin className="w-3.5 h-3.5 text-slate-500 hidden sm:block" />
            <select
              value={locationFilter}
              onChange={(e) => setLocationFilter(e.target.value)}
              className="px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500 cursor-pointer"
            >
              <option value="ALL">Semua Lokasi</option>
              {locations.map((loc) => (
                <option key={loc.id} value={loc.id}>
                  {loc.name}
                </option>
              ))}
            </select>
          </div>

          <div className="flex items-center gap-1.5">
            <Filter className="w-3.5 h-3.5 text-slate-500 hidden sm:block" />
            <select
              value={categoryFilter}
              onChange={(e) => setCategoryFilter(e.target.value)}
              className="px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500 cursor-pointer"
            >
              <option value="ALL">Semua Kategori</option>
              {categories.map((c) => (
                <option key={c.id} value={c.id}>
                  {c.name}
                </option>
              ))}
            </select>
          </div>

          <label className="flex items-center gap-2 text-xs text-slate-300 px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 cursor-pointer select-none">
            <input
              type="checkbox"
              checked={onlyPositiveStock}
              onChange={(e) => setOnlyPositiveStock(e.target.checked)}
              className="rounded border-slate-700 bg-slate-950 text-indigo-600 focus:ring-indigo-500"
            />
            <span>Hanya Stok &gt; 0</span>
          </label>
        </div>

        <button
          onClick={() => refetch()}
          disabled={isFetching}
          className="px-4 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 text-slate-200 text-xs font-semibold flex items-center justify-center gap-2 transition cursor-pointer shrink-0"
        >
          <RefreshCw
            className={`w-3.5 h-3.5 ${isFetching ? "animate-spin" : ""}`}
          />
          Muat Ulang
        </button>
      </div>

      {/* Table */}
      <div className="rounded-2xl bg-slate-900 border border-slate-800 overflow-hidden shadow-sm">
        <div className="overflow-x-auto">
          <table className="w-full text-left text-xs">
            <thead className="bg-slate-950/60 text-slate-400 font-semibold border-b border-slate-800">
              <tr>
                <th className="px-5 py-3.5">SKU</th>
                <th className="px-5 py-3.5">Nama Barang</th>
                <th className="px-5 py-3.5">Kategori</th>
                <th className="px-5 py-3.5">Lokasi</th>
                <th className="px-5 py-3.5 text-right">Total Qty (Dasar)</th>
                <th className="px-5 py-3.5 text-right">Nilai Persediaan</th>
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
                    Memuat ringkasan stok...
                  </td>
                </tr>
              ) : filtered.length === 0 ? (
                <tr>
                  <td
                    colSpan={7}
                    className="px-5 py-12 text-center text-slate-500"
                  >
                    <Package className="w-8 h-8 mx-auto mb-2 opacity-40 text-slate-400" />
                    Tidak ada data stok yang sesuai filter.
                  </td>
                </tr>
              ) : (
                filtered.map((row, idx) => {
                  const qty = Number(row.total_qty_base) || 0;
                  const val = Number(row.total_inventory_value) || 0;
                  return (
                    <tr
                      key={`${row.product_id}-${row.location_id || "none"}-${idx}`}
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
                      <td className="px-5 py-3.5">
                        <span className="px-2 py-0.5 rounded-md bg-slate-800 text-slate-300 text-[11px]">
                          {row.category_name}
                        </span>
                      </td>
                      <td className="px-5 py-3.5">
                        {row.location_name ? (
                          <span className="px-2.5 py-1 rounded-md bg-emerald-500/10 border border-emerald-500/20 text-emerald-300 text-[11px]">
                            {row.location_name}
                          </span>
                        ) : (
                          <span className="text-slate-500 italic">
                            Belum ada stok
                          </span>
                        )}
                      </td>
                      <td className="px-5 py-3.5 text-right font-mono font-bold">
                        <span
                          className={
                            qty > 0 ? "text-emerald-400" : "text-slate-500"
                          }
                        >
                          {qty.toLocaleString("id-ID", {
                            maximumFractionDigits: 4,
                          })}{" "}
                          {row.base_unit_symbol}
                        </span>
                      </td>
                      <td className="px-5 py-3.5 text-right font-semibold text-amber-300">
                        {formatRupiah(val)}
                      </td>
                      <td className="px-5 py-3.5 text-right">
                        <button
                          onClick={() =>
                            setSelectedBatchTarget({
                              productId: row.product_id,
                              productName: row.product_name,
                              productSku: row.sku,
                              locationId: row.location_id,
                            })
                          }
                          disabled={qty <= 0}
                          className="px-3 py-1.5 rounded-lg bg-indigo-600/20 hover:bg-indigo-600/40 disabled:opacity-40 disabled:cursor-not-allowed text-indigo-300 border border-indigo-500/30 text-[11px] font-semibold inline-flex items-center gap-1.5 transition cursor-pointer"
                        >
                          <Layers className="w-3.5 h-3.5" />
                          Lihat Batch / Lot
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

      {/* Batch Browser Modal */}
      <BatchBrowserModal
        key={selectedBatchTarget?.productId || "closed"}
        isOpen={!!selectedBatchTarget}
        productId={selectedBatchTarget?.productId || null}
        productName={selectedBatchTarget?.productName || ""}
        productSku={selectedBatchTarget?.productSku || ""}
        initialLocationId={selectedBatchTarget?.locationId}
        onClose={() => setSelectedBatchTarget(null)}
      />
    </div>
  );
};
