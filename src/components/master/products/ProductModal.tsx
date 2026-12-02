import React, { useEffect, useMemo, useState } from "react";
import { AlertCircle, Boxes, Loader2, Sparkles, X } from "lucide-react";
import { api } from "../../../lib/tauri";
import type {
  Category,
  ProductCreateInput,
  ProductUnitInput,
  ProductUpdateInput,
  ProductWithUnits,
  Unit,
} from "../../../types/master";
import {
  UnitConversionBuilder,
  validateConversionGraph,
} from "./UnitConversionBuilder";
import { reconcileThresholdUnitIds } from "./productThresholdUtils";

interface ProductModalProps {
  isOpen: boolean;
  productWithUnits: ProductWithUnits | null;
  categories: Category[];
  availableUnits: Unit[];
  onClose: () => void;
  onSuccess: () => void;
}

export const ProductModal: React.FC<ProductModalProps> = ({
  isOpen,
  productWithUnits,
  categories,
  availableUnits,
  onClose,
  onSuccess,
}) => {
  const [sku, setSku] = useState("");
  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [categoryId, setCategoryId] = useState("");
  const [baseUnitId, setBaseUnitId] = useState("");
  const [minStockQty, setMinStockQty] = useState(0);
  const [minStockUnitId, setMinStockUnitId] = useState("");
  const [reorderPointQty, setReorderPointQty] = useState(0);
  const [reorderPointUnitId, setReorderPointUnitId] = useState("");
  const [isActive, setIsActive] = useState(true);

  const [units, setUnits] = useState<ProductUnitInput[]>([]);
  const [isConversionValid, setIsConversionValid] = useState(true);
  const [conversionError, setConversionError] = useState<string | null>(null);

  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  // Initialize or reset form state on open
  useEffect(() => {
    let initBaseUnitId = "";
    let initUnits: ProductUnitInput[] = [];

    if (productWithUnits) {
      const p = productWithUnits.product;
      setSku(p.sku);
      setName(p.name);
      setDescription(p.description || "");
      setCategoryId(p.category_id);
      setBaseUnitId(p.base_unit_id);
      setMinStockQty(Number(p.min_stock_qty) || 0);
      setMinStockUnitId(p.min_stock_unit_id);
      setReorderPointQty(Number(p.reorder_point_qty) || 0);
      setReorderPointUnitId(p.reorder_point_unit_id);
      setIsActive(p.is_active);

      initBaseUnitId = p.base_unit_id;
      initUnits = productWithUnits.units.map((u) => ({
        id: u.id,
        from_unit_id: u.from_unit_id,
        to_unit_id: u.to_unit_id,
        conversion_factor: Number(u.conversion_factor) || 0,
        barcode: u.barcode,
        selling_price: Number(u.selling_price) || 0,
        is_base_unit: u.is_base_unit,
      }));
      setUnits(initUnits);
    } else {
      const defaultCat = categories[0]?.id || "";
      const defaultUnit = availableUnits[0]?.id || "";

      setSku("");
      setName("");
      setDescription("");
      setCategoryId(defaultCat);
      setBaseUnitId(defaultUnit);
      setMinStockQty(0);
      setMinStockUnitId(defaultUnit);
      setReorderPointQty(0);
      setReorderPointUnitId(defaultUnit);
      setIsActive(true);

      initBaseUnitId = defaultUnit;
      initUnits = defaultUnit
        ? [
            {
              id: null,
              from_unit_id: defaultUnit,
              to_unit_id: defaultUnit,
              conversion_factor: 1,
              barcode: "",
              selling_price: 0,
              is_base_unit: true,
            },
          ]
        : [];
      setUnits(initUnits);
    }

    const validation = validateConversionGraph(initBaseUnitId, initUnits, availableUnits);
    setError(null);
    setIsConversionValid(validation.isValid);
    setConversionError(validation.error);
  }, [productWithUnits, isOpen, categories, availableUnits]);

  // When baseUnitId changes, keep row 0 locked to the new base unit
  const handleBaseUnitChange = (newBaseId: string) => {
    setBaseUnitId(newBaseId);
    const nextUnits: ProductUnitInput[] =
      units.length === 0
        ? [
            {
              id: null,
              from_unit_id: newBaseId,
              to_unit_id: newBaseId,
              conversion_factor: 1,
              barcode: "",
              selling_price: 0,
              is_base_unit: true,
            },
          ]
        : units.map((u, i) =>
            i === 0
              ? {
                  ...u,
                  from_unit_id: newBaseId,
                  to_unit_id: newBaseId,
                  is_base_unit: true,
                  conversion_factor: 1,
                }
              : u
          );
    setUnits(nextUnits);

    const validation = validateConversionGraph(newBaseId, nextUnits, availableUnits);
    setIsConversionValid(validation.isValid);
    setConversionError(validation.error);

    if (!minStockUnitId || minStockUnitId === baseUnitId) {
      setMinStockUnitId(newBaseId);
    } else if (!nextUnits.some((u) => u.from_unit_id === minStockUnitId)) {
      setMinStockUnitId(newBaseId);
    }
    if (!reorderPointUnitId || reorderPointUnitId === baseUnitId) {
      setReorderPointUnitId(newBaseId);
    } else if (!nextUnits.some((u) => u.from_unit_id === reorderPointUnitId)) {
      setReorderPointUnitId(newBaseId);
    }
  };

  // Reconcile threshold unit IDs whenever units or baseUnitId change
  useEffect(() => {
    if (!isOpen || !baseUnitId || units.length === 0) return;
    if (!units.some((u) => u.is_base_unit && u.from_unit_id === baseUnitId)) {
      return;
    }
    const reconciled = reconcileThresholdUnitIds(
      baseUnitId,
      units,
      minStockUnitId,
      reorderPointUnitId
    );
    if (reconciled.minStockUnitId !== minStockUnitId) {
      setMinStockUnitId(reconciled.minStockUnitId);
    }
    if (reconciled.reorderPointUnitId !== reorderPointUnitId) {
      setReorderPointUnitId(reconciled.reorderPointUnitId);
    }
  }, [isOpen, baseUnitId, units, minStockUnitId, reorderPointUnitId]);

  // Helper to generate SKU
  const handleGenerateSku = () => {
    const prefix = name ? name.replace(/[^A-Za-z0-9]/g, "").slice(0, 4).toUpperCase() : "PROD";
    const rand = Math.floor(1000 + Math.random() * 9000);
    setSku(`${prefix}-${rand}`);
  };

  // Defined units for threshold selectors
  const definedUnits = useMemo(() => {
    const ids = new Set(units.map((u) => u.from_unit_id));
    return availableUnits.filter((u) => ids.has(u.id));
  }, [units, availableUnits]);

  if (!isOpen) return null;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();

    if (!sku.trim()) {
      setError("SKU produk wajib diisi");
      return;
    }
    if (!name.trim()) {
      setError("Nama produk wajib diisi");
      return;
    }
    if (!categoryId) {
      setError("Pilih kategori produk");
      return;
    }
    if (!baseUnitId) {
      setError("Pilih satuan dasar produk");
      return;
    }
    if (!isConversionValid) {
      setError(conversionError || "Rantai konversi satuan belum valid");
      return;
    }

    setLoading(true);
    setError(null);

    try {
      if (productWithUnits) {
        const updatePayload: ProductUpdateInput = {
          sku: sku.trim(),
          name: name.trim(),
          description: description.trim() || null,
          category_id: categoryId,
          base_unit_id: baseUnitId,
          min_stock_qty: minStockQty,
          min_stock_unit_id: minStockUnitId || baseUnitId,
          reorder_point_qty: reorderPointQty,
          reorder_point_unit_id: reorderPointUnitId || baseUnitId,
          is_active: isActive,
          units,
        };
        await api.productUpdate(productWithUnits.product.id, updatePayload);
      } else {
        const createPayload: ProductCreateInput = {
          sku: sku.trim(),
          name: name.trim(),
          description: description.trim() || null,
          category_id: categoryId,
          base_unit_id: baseUnitId,
          min_stock_qty: minStockQty,
          min_stock_unit_id: minStockUnitId || baseUnitId,
          reorder_point_qty: reorderPointQty,
          reorder_point_unit_id: reorderPointUnitId || baseUnitId,
          units,
        };
        await api.productCreate(createPayload);
      }
      onSuccess();
      onClose();
    } catch (err: unknown) {
      setError(typeof err === "string" ? err : String(err));
    } finally {
      setLoading(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-sm p-4 overflow-y-auto">
      <div className="bg-slate-900 border border-slate-800 rounded-2xl w-full max-w-4xl shadow-2xl my-8 overflow-hidden animate-in fade-in zoom-in-95 duration-150">
        {/* Modal Header */}
        <div className="flex items-center justify-between px-6 py-4 border-b border-slate-800 bg-slate-950/40">
          <div className="flex items-center gap-2.5 text-white">
            <div className="p-2 rounded-xl bg-indigo-600/20 text-indigo-400 border border-indigo-500/20">
              <Boxes className="w-5 h-5" />
            </div>
            <div>
              <h3 className="text-base font-bold text-white">
                {productWithUnits ? "Edit Produk & Satuan" : "Tambah Produk Baru"}
              </h3>
              <p className="text-xs text-slate-400">
                Kelola katalog produk, satuan dasar, dan rantai konversi harga.
              </p>
            </div>
          </div>
          <button
            onClick={onClose}
            className="text-slate-400 hover:text-white p-1 rounded-lg hover:bg-slate-800 transition cursor-pointer"
          >
            <X className="w-5 h-5" />
          </button>
        </div>

        {/* Modal Body */}
        <form onSubmit={handleSubmit} className="p-6 space-y-6 max-h-[75vh] overflow-y-auto">
          {error && (
            <div className="p-3.5 rounded-xl bg-rose-500/10 border border-rose-500/20 text-rose-300 text-xs flex items-center gap-2">
              <AlertCircle className="w-4 h-4 shrink-0 text-rose-400" />
              <span>{error}</span>
            </div>
          )}

          {/* Section 1: Basic Info */}
          <div className="space-y-4">
            <h4 className="text-xs font-bold uppercase tracking-wider text-indigo-400">
              1. Data Pokok Produk
            </h4>

            <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
              <div className="space-y-1.5">
                <div className="flex items-center justify-between">
                  <label className="text-xs font-semibold text-slate-300">
                    SKU / Kode Barang <span className="text-rose-400">*</span>
                  </label>
                  <button
                    type="button"
                    onClick={handleGenerateSku}
                    className="text-[11px] text-indigo-400 hover:text-indigo-300 flex items-center gap-1 cursor-pointer"
                  >
                    <Sparkles className="w-3 h-3" />
                    Auto-Generate
                  </button>
                </div>
                <input
                  type="text"
                  value={sku}
                  onChange={(e) => setSku(e.target.value.toUpperCase())}
                  placeholder="Contoh: INDOMIE-001"
                  maxLength={80}
                  className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-white font-mono placeholder-slate-500 text-xs focus:outline-none focus:border-indigo-500"
                  autoFocus
                />
              </div>

              <div className="space-y-1.5">
                <label className="text-xs font-semibold text-slate-300">
                  Nama Produk <span className="text-rose-400">*</span>
                </label>
                <input
                  type="text"
                  value={name}
                  onChange={(e) => setName(e.target.value)}
                  placeholder="Contoh: Indomie Goreng Original 85g"
                  maxLength={200}
                  className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-white placeholder-slate-500 text-xs focus:outline-none focus:border-indigo-500"
                />
              </div>

              <div className="space-y-1.5">
                <label className="text-xs font-semibold text-slate-300">
                  Kategori <span className="text-rose-400">*</span>
                </label>
                <select
                  value={categoryId}
                  onChange={(e) => setCategoryId(e.target.value)}
                  className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500 cursor-pointer"
                >
                  <option value="" disabled className="bg-slate-900 text-slate-500">
                    -- Pilih Kategori --
                  </option>
                  {categories.map((c) => (
                    <option key={c.id} value={c.id} className="bg-slate-900 text-white">
                      {c.name}
                    </option>
                  ))}
                </select>
              </div>

              <div className="space-y-1.5">
                <label className="text-xs font-semibold text-slate-300">
                  Satuan Dasar (Terkecil) <span className="text-rose-400">*</span>
                </label>
                <select
                  value={baseUnitId}
                  onChange={(e) => handleBaseUnitChange(e.target.value)}
                  className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-white text-xs font-bold focus:outline-none focus:border-indigo-500 cursor-pointer"
                >
                  <option value="" disabled className="bg-slate-900 text-slate-500">
                    -- Pilih Satuan Dasar --
                  </option>
                  {availableUnits.map((u) => (
                    <option key={u.id} value={u.id} className="bg-slate-900 text-white">
                      {u.name} ({u.symbol})
                    </option>
                  ))}
                </select>
              </div>
            </div>

            <div className="space-y-1.5">
              <label className="text-xs font-semibold text-slate-300">Deskripsi</label>
              <textarea
                value={description}
                onChange={(e) => setDescription(e.target.value)}
                placeholder="Keterangan tambahan..."
                rows={2}
                className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-white placeholder-slate-500 text-xs focus:outline-none focus:border-indigo-500 resize-none"
              />
            </div>
          </div>

          {/* Section 2: Stock Thresholds */}
          <div className="space-y-4 pt-4 border-t border-slate-800">
            <h4 className="text-xs font-bold uppercase tracking-wider text-indigo-400">
              2. Batas Stok & Titik Pesan Ulang (ROP)
            </h4>

            <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
              <div className="space-y-1.5">
                <label className="text-xs font-semibold text-slate-300">
                  Stok Minimum
                </label>
                <div className="flex items-center gap-2">
                  <input
                    type="number"
                    min="0"
                    step="any"
                    value={minStockQty}
                    onChange={(e) => setMinStockQty(parseFloat(e.target.value) || 0)}
                    className="w-28 px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-white text-xs font-bold text-center focus:outline-none focus:border-indigo-500"
                  />
                  <select
                    value={minStockUnitId}
                    onChange={(e) => setMinStockUnitId(e.target.value)}
                    className="flex-1 px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500 cursor-pointer"
                  >
                    {definedUnits.map((u) => (
                      <option key={u.id} value={u.id} className="bg-slate-900 text-white">
                        {u.name} ({u.symbol})
                      </option>
                    ))}
                  </select>
                </div>
              </div>

              <div className="space-y-1.5">
                <label className="text-xs font-semibold text-slate-300">
                  Reorder Point (Titik Pesan Ulang)
                </label>
                <div className="flex items-center gap-2">
                  <input
                    type="number"
                    min="0"
                    step="any"
                    value={reorderPointQty}
                    onChange={(e) => setReorderPointQty(parseFloat(e.target.value) || 0)}
                    className="w-28 px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-white text-xs font-bold text-center focus:outline-none focus:border-indigo-500"
                  />
                  <select
                    value={reorderPointUnitId}
                    onChange={(e) => setReorderPointUnitId(e.target.value)}
                    className="flex-1 px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500 cursor-pointer"
                  >
                    {definedUnits.map((u) => (
                      <option key={u.id} value={u.id} className="bg-slate-900 text-white">
                        {u.name} ({u.symbol})
                      </option>
                    ))}
                  </select>
                </div>
              </div>
            </div>
          </div>

          {/* Section 3: Chained Unit Conversion Builder */}
          <div className="pt-4 border-t border-slate-800">
            <UnitConversionBuilder
              baseUnitId={baseUnitId}
              availableUnits={availableUnits}
              units={units}
              onChange={(nextUnits, isValid, err) => {
                setUnits(nextUnits);
                setIsConversionValid(isValid);
                setConversionError(err);
                const reconciled = reconcileThresholdUnitIds(
                  baseUnitId,
                  nextUnits,
                  minStockUnitId,
                  reorderPointUnitId
                );
                if (reconciled.minStockUnitId !== minStockUnitId) {
                  setMinStockUnitId(reconciled.minStockUnitId);
                }
                if (reconciled.reorderPointUnitId !== reorderPointUnitId) {
                  setReorderPointUnitId(reconciled.reorderPointUnitId);
                }
              }}
            />
          </div>

          {/* Active status toggle */}
          {productWithUnits && (
            <div className="flex items-center gap-2.5 pt-2 border-t border-slate-800">
              <input
                type="checkbox"
                id="product_is_active"
                checked={isActive}
                onChange={(e) => setIsActive(e.target.checked)}
                className="w-4 h-4 rounded bg-slate-950 border-slate-800 text-indigo-600 focus:ring-0 focus:ring-offset-0 cursor-pointer"
              />
              <label
                htmlFor="product_is_active"
                className="text-xs font-medium text-slate-300 cursor-pointer select-none"
              >
                Status Produk Aktif
              </label>
            </div>
          )}

          {/* Actions */}
          <div className="flex items-center justify-end gap-3 pt-4 border-t border-slate-800 sticky bottom-0 bg-slate-900 py-2">
            <button
              type="button"
              onClick={onClose}
              disabled={loading}
              className="px-5 py-2.5 rounded-xl bg-slate-800 hover:bg-slate-700 text-slate-300 text-xs font-semibold transition cursor-pointer"
            >
              Batal
            </button>
            <button
              type="submit"
              disabled={loading || !isConversionValid}
              className="px-6 py-2.5 rounded-xl bg-indigo-600 hover:bg-indigo-500 disabled:opacity-50 text-white text-xs font-bold flex items-center gap-2 transition shadow-lg shadow-indigo-600/20 cursor-pointer"
            >
              {loading && <Loader2 className="w-4 h-4 animate-spin" />}
              {productWithUnits ? "Simpan Perubahan Produk" : "Simpan Produk"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
};
