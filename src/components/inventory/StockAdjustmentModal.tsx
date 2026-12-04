import React, { useEffect, useMemo, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  AlertCircle,
  Loader2,
  Plus,
  Sliders,
  Trash2,
  X,
} from "lucide-react";
import { invalidateStockMovement } from "../../lib/queryInvalidation";
import { api } from "../../lib/tauri";
import { mulQty } from "../pos/money";
import { ProductSearchSelect } from "./ProductSearchSelect";
import type {
  AdjustmentDirection,
  BatchUnitRow,
  StockAdjustmentInput,
  StockAdjustmentResult,
} from "../../types/inventory";
import type { ProductWithUnits, StorageLocation } from "../../types/master";

export interface AdjustmentHistoryEntry {
  adjustment_id: string;
  adjustment_number: string;
  location_name: string;
  reason: string;
  in_count: number;
  out_count: number;
  created_at: string;
}

interface StockAdjustmentModalProps {
  isOpen: boolean;
  onClose: () => void;
  onSuccess: (
    result: StockAdjustmentResult,
    entry: AdjustmentHistoryEntry
  ) => void;
}

interface AdjustmentItemRow {
  key: string;
  product_id: string;
  product_unit_id: string;
  unit_id: string;
  direction: AdjustmentDirection;
  qty_input: string;
  unit_cost_base: string;
  batch_number: string;
  expiry_date: string;
}

export const StockAdjustmentModal: React.FC<StockAdjustmentModalProps> = ({
  isOpen,
  onClose,
  onSuccess,
}) => {
  const queryClient = useQueryClient();

  const { data: products = [] } = useQuery<ProductWithUnits[]>({
    queryKey: ["products"],
    queryFn: () => api.productList(),
  });

  const { data: locations = [] } = useQuery<StorageLocation[]>({
    queryKey: ["locations"],
    queryFn: () => api.locationList(),
  });

  const { data: allBatches = [] } = useQuery<BatchUnitRow[]>({
    queryKey: ["inventory-batches", "all"],
    queryFn: () => api.inventoryBatchUnits(),
    enabled: isOpen,
  });

  const activeProducts = useMemo(
    () => products.filter((p) => p.product.is_active && p.units.length > 0),
    [products]
  );

  const activeLocations = useMemo(
    () => locations.filter((l) => l.is_active),
    [locations]
  );

  const [locationId, setLocationId] = useState("");
  const [reason, setReason] = useState("Hasil Stock Opname");
  const [notes, setNotes] = useState("");
  const [items, setItems] = useState<AdjustmentItemRow[]>([]);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const createRow = (): AdjustmentItemRow => ({
    key: `${Date.now()}-${Math.random()}`,
    product_id: "",
    product_unit_id: "",
    unit_id: "",
    direction: "IN",
    qty_input: "1",
    unit_cost_base: "0",
    batch_number: "",
    expiry_date: "",
  });

  useEffect(() => {
    if (!isOpen) return;
    const defLoc =
      activeLocations.find((l) => l.is_default_pos) || activeLocations[0];
    setLocationId(defLoc?.id || "");
    setReason("Hasil Stock Opname");
    setNotes("");
    setError(null);
    setItems(activeProducts.length > 0 ? [createRow()] : []);
  }, [isOpen, activeLocations.length, activeProducts.length]);

  if (!isOpen) return null;

  const getProductBatchesAtLocation = (productId: string) => {
    const seen = new Set<string>();
    const list: { batch_number: string; remaining: number; symbol: string }[] =
      [];
    for (const b of allBatches) {
      if (b.product_id === productId && b.location_id === locationId) {
        if (!seen.has(b.batch_number)) {
          seen.add(b.batch_number);
          list.push({
            batch_number: b.batch_number,
            remaining: Number(b.remaining_qty_base),
            symbol: b.base_unit_symbol,
          });
        }
      }
    }
    return list;
  };

  const handleProductChange = (
    idx: number,
    productId: string,
    matchedUnitId?: string
  ) => {
    if (!productId) {
      setItems((prev) =>
        prev.map((row, i) =>
          i === idx
            ? {
                ...row,
                product_id: "",
                product_unit_id: "",
                unit_id: "",
                batch_number: "",
              }
            : row
        )
      );
      return;
    }
    const prod = activeProducts.find((p) => p.product.id === productId);
    const matchedUnit = matchedUnitId
      ? prod?.units.find((u) => u.id === matchedUnitId && u.is_active)
      : undefined;
    const chosenUnit =
      matchedUnit ||
      prod?.units.find((u) => u.is_base_unit) ||
      prod?.units[0];
    setItems((prev) =>
      prev.map((row, i) =>
        i === idx
          ? {
              ...row,
              product_id: productId,
              product_unit_id: chosenUnit?.id || "",
              unit_id: chosenUnit?.from_unit_id || "",
              batch_number: "",
            }
          : row
      )
    );
  };

  const handleUnitChange = (idx: number, productUnitId: string) => {
    const row = items[idx];
    const prod = activeProducts.find((p) => p.product.id === row.product_id);
    const unitDetail = prod?.units.find((u) => u.id === productUnitId);
    setItems((prev) =>
      prev.map((r, i) =>
        i === idx
          ? {
              ...r,
              product_unit_id: productUnitId,
              unit_id: unitDetail?.from_unit_id || "",
            }
          : r
      )
    );
  };

  const updateItem = (
    idx: number,
    patch: Partial<Omit<AdjustmentItemRow, "key">>
  ) => {
    setItems((prev) =>
      prev.map((row, i) => (i === idx ? { ...row, ...patch } : row))
    );
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);

    if (!locationId) {
      setError("Lokasi gudang wajib dipilih.");
      return;
    }
    if (!reason.trim()) {
      setError("Alasan penyesuaian wajib diisi.");
      return;
    }
    if (items.length === 0) {
      setError("Minimal harus ada 1 baris item penyesuaian.");
      return;
    }

    for (let i = 0; i < items.length; i++) {
      const it = items[i];
      const q = parseFloat(it.qty_input);
      if (!it.product_id || !it.product_unit_id) {
        setError(`Baris #${i + 1}: Produk dan satuan wajib dipilih.`);
        return;
      }
      if (!Number.isFinite(q) || q <= 0) {
        setError(`Baris #${i + 1}: Kuantitas harus lebih besar dari 0.`);
        return;
      }
      if (it.direction === "IN") {
        const cost = parseFloat(it.unit_cost_base);
        if (!Number.isFinite(cost) || cost < 0) {
          setError(`Baris #${i + 1}: Harga pokok dasar tidak valid.`);
          return;
        }
      }
    }

    const payload: StockAdjustmentInput = {
      location_id: locationId,
      reason: reason.trim(),
      notes: notes.trim() || null,
      items: items.map((it) => ({
        product_id: it.product_id,
        product_unit_id: it.product_unit_id,
        unit_id: it.unit_id,
        direction: it.direction,
        qty_input: parseFloat(it.qty_input),
        unit_cost_base:
          it.direction === "IN" ? parseFloat(it.unit_cost_base) || 0 : null,
        batch_number: it.batch_number.trim() || null,
        expiry_date:
          it.direction === "IN" && it.expiry_date ? it.expiry_date : null,
      })),
    };

    setSubmitting(true);
    try {
      const result = await api.stockAdjustmentCreate(payload);
      await invalidateStockMovement(queryClient);

      const locName =
        activeLocations.find((l) => l.id === locationId)?.name || "-";
      onSuccess(result, {
        adjustment_id: result.adjustment_id,
        adjustment_number: result.adjustment_number,
        location_name: locName,
        reason: payload.reason,
        in_count: payload.items.filter((x) => x.direction === "IN").length,
        out_count: payload.items.filter((x) => x.direction === "OUT").length,
        created_at: new Date().toISOString(),
      });
      onClose();
    } catch (err: unknown) {
      setError(typeof err === "string" ? err : String(err));
    } finally {
      setSubmitting(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-sm p-4">
      <div className="bg-slate-900 border border-slate-800 rounded-2xl w-full max-w-5xl max-h-[92vh] flex flex-col shadow-2xl overflow-hidden">
        <div className="flex items-center justify-between px-6 py-4 border-b border-slate-800 shrink-0">
          <div className="flex items-center gap-3">
            <div className="p-2 rounded-xl bg-amber-600/20 border border-amber-500/30 text-amber-400">
              <Sliders className="w-5 h-5" />
            </div>
            <div>
              <h3 className="text-base font-bold text-white">
                Penyesuaian Stok / Stock Opname
              </h3>
              <p className="text-xs text-slate-400">
                Tambah batch baru (IN) atau kurangi stok via FIFO / batch spesifik (OUT)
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

        <form onSubmit={handleSubmit} className="flex-1 overflow-y-auto p-6 space-y-5">
          {error && (
            <div className="p-3.5 rounded-xl bg-rose-500/10 border border-rose-500/20 text-rose-400 text-xs flex items-start gap-2">
              <AlertCircle className="w-4 h-4 shrink-0 mt-0.5" />
              <span>{error}</span>
            </div>
          )}

          <div className="grid grid-cols-1 md:grid-cols-2 gap-4 p-4 rounded-2xl bg-slate-950/60 border border-slate-800">
            <div>
              <label className="block text-xs font-medium text-slate-300 mb-1.5">
                Lokasi Gudang *
              </label>
              <select
                value={locationId}
                onChange={(e) => setLocationId(e.target.value)}
                className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500"
                required
              >
                <option value="">-- Pilih Lokasi --</option>
                {activeLocations.map((l) => (
                  <option key={l.id} value={l.id}>
                    {l.name}
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label className="block text-xs font-medium text-slate-300 mb-1.5">
                Alasan Penyesuaian *
              </label>
              <input
                type="text"
                value={reason}
                onChange={(e) => setReason(e.target.value)}
                placeholder="Contoh: Hasil Stock Opname Bulanan"
                className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500"
                required
              />
            </div>

            <div className="md:col-span-2">
              <label className="block text-xs font-medium text-slate-300 mb-1.5">
                Catatan
              </label>
              <input
                type="text"
                value={notes}
                onChange={(e) => setNotes(e.target.value)}
                placeholder="Catatan petugas opname..."
                className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white placeholder-slate-500 text-xs focus:outline-none focus:border-indigo-500"
              />
            </div>
          </div>

          {/* Items */}
          <div className="space-y-3">
            <div className="flex items-center justify-between">
              <h4 className="text-xs font-bold text-slate-200 uppercase tracking-wider">
                Item Penyesuaian ({items.length})
              </h4>
            </div>

            {items.map((row, idx) => {
              const prod = activeProducts.find(
                (p) => p.product.id === row.product_id
              );
              const unitDetail = prod?.units.find(
                (u) => u.id === row.product_unit_id
              );
              const factor = Number(unitDetail?.factor_to_base || 1);
              const qtyBase = mulQty(parseFloat(row.qty_input) || 0, factor);
              const batchesAtLoc = getProductBatchesAtLocation(row.product_id);

              return (
                <div
                  key={row.key}
                  className="p-4 rounded-2xl bg-slate-950/60 border border-slate-800 space-y-3"
                >
                  <div className="flex items-center justify-between">
                    <div className="flex items-center gap-2">
                      <span className="text-[11px] font-bold text-amber-400">
                        Item #{idx + 1}
                      </span>
                      <div className="inline-flex rounded-lg bg-slate-900 border border-slate-800 p-0.5">
                        <button
                          type="button"
                          onClick={() =>
                            updateItem(idx, {
                              direction: "IN",
                              batch_number: "",
                            })
                          }
                          className={`px-2.5 py-1 rounded-md text-[11px] font-bold transition cursor-pointer ${
                            row.direction === "IN"
                              ? "bg-emerald-600 text-white"
                              : "text-slate-400 hover:text-white"
                          }`}
                        >
                          IN (Tambah)
                        </button>
                        <button
                          type="button"
                          onClick={() =>
                            updateItem(idx, {
                              direction: "OUT",
                              batch_number: "",
                            })
                          }
                          className={`px-2.5 py-1 rounded-md text-[11px] font-bold transition cursor-pointer ${
                            row.direction === "OUT"
                              ? "bg-rose-600 text-white"
                              : "text-slate-400 hover:text-white"
                          }`}
                        >
                          OUT (Kurangi)
                        </button>
                      </div>
                    </div>
                    {items.length > 1 && (
                      <button
                        type="button"
                        onClick={() =>
                          setItems((prev) => prev.filter((_, i) => i !== idx))
                        }
                        className="text-rose-400 hover:text-rose-300 p-1 rounded-lg hover:bg-rose-500/10 transition cursor-pointer"
                      >
                        <Trash2 className="w-4 h-4" />
                      </button>
                    )}
                  </div>

                  <div className="grid grid-cols-1 md:grid-cols-6 gap-3">
                    <div className="md:col-span-2">
                      <label className="block text-[11px] text-slate-400 mb-1">
                        Produk
                      </label>
                      <ProductSearchSelect
                        products={activeProducts}
                        value={row.product_id}
                        onSelect={(pid, matchedUnitId) =>
                          handleProductChange(idx, pid, matchedUnitId)
                        }
                      />
                    </div>

                    <div>
                      <label className="block text-[11px] text-slate-400 mb-1">
                        Satuan
                      </label>
                      <select
                        value={row.product_unit_id}
                        disabled={!prod}
                        onChange={(e) => handleUnitChange(idx, e.target.value)}
                        className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500 disabled:opacity-50"
                      >
                        {!prod ? (
                          <option value="">-- Pilih Produk --</option>
                        ) : (
                          prod.units
                            .filter((u) => u.is_active)
                            .map((u) => (
                              <option key={u.id} value={u.id}>
                                {u.from_unit_symbol} (×{Number(u.factor_to_base)})
                              </option>
                            ))
                        )}
                      </select>
                    </div>

                    <div>
                      <label className="block text-[11px] text-slate-400 mb-1">
                        Qty ({qtyBase.toLocaleString("id-ID")}{" "}
                        {prod?.base_unit_symbol})
                      </label>
                      <input
                        type="number"
                        min="0.0001"
                        step="any"
                        value={row.qty_input}
                        onChange={(e) =>
                          updateItem(idx, { qty_input: e.target.value })
                        }
                        className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500"
                      />
                    </div>

                    {row.direction === "IN" ? (
                      <>
                        <div>
                          <label className="block text-[11px] text-slate-400 mb-1">
                            HPP / {prod?.base_unit_symbol} (Rp)
                          </label>
                          <input
                            type="number"
                            min="0"
                            step="any"
                            value={row.unit_cost_base}
                            onChange={(e) =>
                              updateItem(idx, {
                                unit_cost_base: e.target.value,
                              })
                            }
                            className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500"
                          />
                        </div>

                        <div>
                          <label className="block text-[11px] text-slate-400 mb-1">
                            No. Batch (Opsional)
                          </label>
                          <input
                            type="text"
                            value={row.batch_number}
                            onChange={(e) =>
                              updateItem(idx, { batch_number: e.target.value })
                            }
                            placeholder="Otomatis jika kosong"
                            className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white font-mono text-xs focus:outline-none focus:border-indigo-500"
                          />
                        </div>

                        <div className="md:col-span-2">
                          <label className="block text-[11px] text-slate-400 mb-1">
                            Kadaluwarsa (Opsional)
                          </label>
                          <input
                            type="date"
                            value={row.expiry_date}
                            onChange={(e) =>
                              updateItem(idx, { expiry_date: e.target.value })
                            }
                            className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500"
                          />
                        </div>
                      </>
                    ) : (
                      <div className="md:col-span-2">
                        <label className="block text-[11px] text-slate-400 mb-1">
                          Target Batch (Opsional)
                        </label>
                        <select
                          value={row.batch_number}
                          onChange={(e) =>
                            updateItem(idx, { batch_number: e.target.value })
                          }
                          className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500"
                        >
                          <option value="">
                            Otomatis (FIFO Batch Terlama)
                          </option>
                          {batchesAtLoc.map((b) => (
                            <option key={b.batch_number} value={b.batch_number}>
                              {b.batch_number} (Sisa:{" "}
                              {b.remaining.toLocaleString("id-ID")} {b.symbol})
                            </option>
                          ))}
                        </select>
                      </div>
                    )}
                  </div>
                </div>
              );
            })}

            <button
              type="button"
              onClick={() => setItems((prev) => [...prev, createRow()])}
              disabled={activeProducts.length === 0}
              className="w-full py-2.5 rounded-xl border border-dashed border-slate-700 hover:border-indigo-500/60 bg-slate-950/60 hover:bg-slate-800/60 disabled:opacity-40 text-indigo-300 text-xs font-semibold flex items-center justify-center gap-1.5 transition cursor-pointer"
            >
              <Plus className="w-3.5 h-3.5" />
              Tambah Baris
            </button>
          </div>

          <div className="flex justify-end gap-3 pt-4 border-t border-slate-800">
            <button
              type="button"
              onClick={onClose}
              disabled={submitting}
              className="px-4 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 text-slate-300 text-xs font-semibold transition cursor-pointer"
            >
              Batal
            </button>
            <button
              type="submit"
              disabled={submitting || activeProducts.length === 0}
              className="px-5 py-2 rounded-xl bg-amber-600 hover:bg-amber-500 disabled:opacity-50 text-white text-xs font-semibold flex items-center gap-2 transition cursor-pointer"
            >
              {submitting && <Loader2 className="w-4 h-4 animate-spin" />}
              {submitting ? "Menyimpan..." : "Simpan Penyesuaian"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
};
