import React, { useMemo, useState } from "react";
import { useQuery } from "@tanstack/react-query";
import {
  AlertTriangle,
  Calendar,
  Layers,
  Loader2,
  MapPin,
  Package,
  X,
} from "lucide-react";
import { api } from "../../lib/tauri";
import type { BatchUnitRow } from "../../types/inventory";

interface BatchBrowserModalProps {
  isOpen: boolean;
  productId: string | null;
  productName: string;
  productSku: string;
  initialLocationId?: string | null;
  onClose: () => void;
}

interface GroupedBatch {
  batch_id: string;
  batch_number: string;
  location_id: string;
  location_name: string;
  received_at: string;
  expiry_date: string | null;
  remaining_qty_base: number;
  base_unit_symbol: string;
  unit_cost_base: number;
  unitConversions: BatchUnitRow[];
}

export const BatchBrowserModal: React.FC<BatchBrowserModalProps> = ({
  isOpen,
  productId,
  productName,
  productSku,
  initialLocationId,
  onClose,
}) => {
  const [locationFilter, setLocationFilter] = useState<string>(
    initialLocationId || "ALL"
  );

  const {
    data: batchRows = [],
    isLoading,
    error,
  } = useQuery<BatchUnitRow[]>({
    queryKey: ["inventory-batches", productId],
    queryFn: () => api.inventoryBatchUnits(productId || undefined),
    enabled: isOpen && !!productId,
  });

  const locations = useMemo(() => {
    const map = new Map<string, string>();
    batchRows.forEach((r) => map.set(r.location_id, r.location_name));
    return Array.from(map.entries()).map(([id, name]) => ({ id, name }));
  }, [batchRows]);

  const groupedBatches = useMemo(() => {
    const map = new Map<string, GroupedBatch>();
    for (const row of batchRows) {
      if (locationFilter !== "ALL" && row.location_id !== locationFilter) {
        continue;
      }
      const existing = map.get(row.batch_id);
      if (existing) {
        existing.unitConversions.push(row);
      } else {
        map.set(row.batch_id, {
          batch_id: row.batch_id,
          batch_number: row.batch_number,
          location_id: row.location_id,
          location_name: row.location_name,
          received_at: row.received_at,
          expiry_date: row.expiry_date,
          remaining_qty_base: Number(row.remaining_qty_base),
          base_unit_symbol: row.base_unit_symbol,
          unit_cost_base: Number(row.unit_cost_base),
          unitConversions: [row],
        });
      }
    }
    return Array.from(map.values());
  }, [batchRows, locationFilter]);

  if (!isOpen || !productId) return null;

  const formatRupiah = (val: number) =>
    new Intl.NumberFormat("id-ID", {
      style: "currency",
      currency: "IDR",
      maximumFractionDigits: 0,
    }).format(val);

  const formatDate = (iso: string) =>
    new Date(iso).toLocaleString("id-ID", {
      day: "2-digit",
      month: "short",
      year: "numeric",
      hour: "2-digit",
      minute: "2-digit",
    });

  const getExpiryBadge = (expiryDate: string | null) => {
    if (!expiryDate) {
      return (
        <span className="px-2 py-0.5 rounded-md bg-slate-800 text-slate-400 text-[11px]">
          Tanpa Exp
        </span>
      );
    }
    const now = new Date();
    const exp = new Date(expiryDate + "T23:59:59");
    const diffDays = Math.ceil(
      (exp.getTime() - now.getTime()) / (1000 * 60 * 60 * 24)
    );

    if (diffDays < 0) {
      return (
        <span className="px-2 py-0.5 rounded-md bg-rose-500/20 border border-rose-500/30 text-rose-300 text-[11px] font-semibold flex items-center gap-1">
          <AlertTriangle className="w-3 h-3" />
          Kadaluwarsa ({expiryDate})
        </span>
      );
    }
    if (diffDays <= 30) {
      return (
        <span className="px-2 py-0.5 rounded-md bg-rose-500/15 border border-rose-500/30 text-rose-400 text-[11px] font-semibold">
          Exp {diffDays}h lagi ({expiryDate})
        </span>
      );
    }
    if (diffDays <= 90) {
      return (
        <span className="px-2 py-0.5 rounded-md bg-amber-500/15 border border-amber-500/30 text-amber-300 text-[11px] font-semibold">
          Exp {diffDays}h ({expiryDate})
        </span>
      );
    }
    return (
      <span className="px-2 py-0.5 rounded-md bg-emerald-500/10 border border-emerald-500/20 text-emerald-300 text-[11px]">
        Exp: {expiryDate}
      </span>
    );
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-sm p-4">
      <div className="bg-slate-900 border border-slate-800 rounded-2xl w-full max-w-4xl max-h-[90vh] flex flex-col shadow-2xl overflow-hidden">
        {/* Header */}
        <div className="flex items-center justify-between px-6 py-4 border-b border-slate-800 shrink-0">
          <div className="flex items-center gap-3">
            <div className="p-2 rounded-xl bg-indigo-600/20 border border-indigo-500/30 text-indigo-400">
              <Layers className="w-5 h-5" />
            </div>
            <div>
              <h3 className="text-base font-bold text-white flex items-center gap-2">
                Browser Lot / Batch FIFO
                <span className="px-2 py-0.5 rounded-md bg-slate-950 border border-slate-800 font-mono text-xs text-indigo-400">
                  {productSku}
                </span>
              </h3>
              <p className="text-xs text-slate-400 mt-0.5">
                {productName} — Diurutkan dari batch paling lama (FIFO)
              </p>
            </div>
          </div>
          <button
            onClick={onClose}
            className="text-slate-400 hover:text-white p-1.5 rounded-lg hover:bg-slate-800 transition cursor-pointer"
          >
            <X className="w-5 h-5" />
          </button>
        </div>

        {/* Location Filter */}
        <div className="px-6 py-3 border-b border-slate-800/80 bg-slate-950/40 flex flex-wrap items-center justify-between gap-3 shrink-0">
          <div className="flex items-center gap-2 text-xs text-slate-400">
            <MapPin className="w-4 h-4 text-indigo-400" />
            <span>Filter Lokasi:</span>
            <select
              value={locationFilter}
              onChange={(e) => setLocationFilter(e.target.value)}
              className="px-3 py-1.5 rounded-lg bg-slate-900 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500 cursor-pointer"
            >
              <option value="ALL">Semua Lokasi</option>
              {locations.map((loc) => (
                <option key={loc.id} value={loc.id}>
                  {loc.name}
                </option>
              ))}
            </select>
          </div>
          <div className="text-xs text-slate-400">
            Menampilkan{" "}
            <span className="font-bold text-white">{groupedBatches.length}</span>{" "}
            batch aktif
          </div>
        </div>

        {/* Body */}
        <div className="flex-1 overflow-y-auto p-6 space-y-4">
          {isLoading ? (
            <div className="py-12 flex flex-col items-center justify-center text-slate-400 gap-2">
              <Loader2 className="w-6 h-6 animate-spin text-indigo-400" />
              <span className="text-xs">Memuat data batch FIFO...</span>
            </div>
          ) : error ? (
            <div className="p-4 rounded-xl bg-rose-500/10 border border-rose-500/20 text-rose-400 text-xs">
              Gagal memuat batch: {String(error)}
            </div>
          ) : groupedBatches.length === 0 ? (
            <div className="py-12 text-center text-slate-500 space-y-2">
              <Package className="w-8 h-8 mx-auto opacity-40" />
              <p className="text-xs">
                Tidak ada batch aktif dengan sisa stok &gt; 0 pada filter ini.
              </p>
            </div>
          ) : (
            groupedBatches.map((batch, index) => (
              <div
                key={batch.batch_id}
                className="p-4 rounded-2xl bg-slate-950/60 border border-slate-800 space-y-3"
              >
                <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-2">
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="px-2 py-0.5 rounded-md bg-indigo-500/20 border border-indigo-500/30 text-indigo-300 text-[11px] font-bold">
                      FIFO #{index + 1}
                    </span>
                    <span className="font-mono text-sm font-bold text-white">
                      {batch.batch_number}
                    </span>
                    <span className="px-2 py-0.5 rounded-md bg-slate-800 text-slate-300 text-[11px] flex items-center gap-1">
                      <MapPin className="w-3 h-3 text-emerald-400" />
                      {batch.location_name}
                    </span>
                    {getExpiryBadge(batch.expiry_date)}
                  </div>

                  <div className="text-right">
                    <div className="text-sm font-bold text-emerald-400">
                      {batch.remaining_qty_base.toLocaleString("id-ID", {
                        maximumFractionDigits: 4,
                      })}{" "}
                      {batch.base_unit_symbol}
                    </div>
                    <div className="text-[11px] text-slate-400">
                      HPP Dasar: {formatRupiah(batch.unit_cost_base)} /{" "}
                      {batch.base_unit_symbol}
                    </div>
                  </div>
                </div>

                <div className="flex items-center gap-4 text-[11px] text-slate-400">
                  <span className="flex items-center gap-1">
                    <Calendar className="w-3.5 h-3.5 text-slate-500" />
                    Diterima: {formatDate(batch.received_at)}
                  </span>
                  <span>
                    Nilai Batch:{" "}
                    <strong className="text-slate-200">
                      {formatRupiah(
                        batch.remaining_qty_base * batch.unit_cost_base
                      )}
                    </strong>
                  </span>
                </div>

                {/* Multi-unit conversions */}
                <div className="pt-2 border-t border-slate-800/80">
                  <div className="text-[11px] font-medium text-slate-400 mb-2">
                    Konversi Multi-Satuan (v_inventory_batch_units):
                  </div>
                  <div className="grid grid-cols-1 sm:grid-cols-2 md:grid-cols-3 gap-2">
                    {batch.unitConversions.map((u) => {
                      const whole = Number(u.whole_qty_in_unit);
                      const rem = Number(u.remainder_qty_base);
                      const exact = Number(u.remaining_qty_in_unit);
                      return (
                        <div
                          key={`${u.batch_id}-${u.unit_id}`}
                          className="p-2.5 rounded-xl bg-slate-900 border border-slate-800 text-xs space-y-1"
                        >
                          <div className="flex items-center justify-between">
                            <span className="font-bold text-white">
                              {u.unit_name} ({u.unit_symbol})
                            </span>
                            <span className="text-[10px] text-slate-500 font-mono">
                              1 = {Number(u.factor_to_base)} {u.base_unit_symbol}
                            </span>
                          </div>
                          <div className="text-indigo-300 font-semibold">
                            {whole.toLocaleString("id-ID")} {u.unit_symbol}
                            {rem > 0 && (
                              <span className="text-slate-400 font-normal">
                                {" "}
                                + {rem.toLocaleString("id-ID", { maximumFractionDigits: 4 })}{" "}
                                {u.base_unit_symbol}
                              </span>
                            )}
                          </div>
                          <div className="flex items-center justify-between text-[11px] text-slate-400">
                            <span>
                              ({exact.toLocaleString("id-ID", { maximumFractionDigits: 4 })}{" "}
                              {u.unit_symbol})
                            </span>
                            <span className="text-emerald-400 font-medium">
                              {formatRupiah(Number(u.unit_cost_in_unit))}/
                              {u.unit_symbol}
                            </span>
                          </div>
                        </div>
                      );
                    })}
                  </div>
                </div>
              </div>
            ))
          )}
        </div>

        {/* Footer */}
        <div className="px-6 py-3.5 border-t border-slate-800 bg-slate-950/40 flex justify-end shrink-0">
          <button
            onClick={onClose}
            className="px-4 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 text-slate-200 text-xs font-semibold transition cursor-pointer"
          >
            Tutup
          </button>
        </div>
      </div>
    </div>
  );
};
