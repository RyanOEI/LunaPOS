import React, { useEffect, useMemo, useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  AlertCircle,
  ArrowDownLeft,
  Loader2,
  Plus,
  RefreshCw,
  Trash2,
  X,
} from "lucide-react";
import { invalidateStockReceipt } from "../../lib/queryInvalidation";
import { api } from "../../lib/tauri";
import { ProductSearchSelect } from "./ProductSearchSelect";
import {
  addMoney,
  calcLineGross,
  mulQty,
  roundMoney,
  roundQty,
  subMoney,
} from "../pos/money";
import type {
  ReceiptPaymentType,
  StockReceiptInput,
  StockReceiptResult,
} from "../../types/inventory";
import type { ProductWithUnits, StorageLocation } from "../../types/master";

export interface ReceiptHistoryEntry {
  receipt_id: string;
  receipt_number: string;
  location_name: string;
  supplier_name: string | null;
  payment_type: ReceiptPaymentType;
  total_amount: number;
  paid_amount: number;
  ledger_id: string | null;
  item_count: number;
  created_at: string;
}

interface StockReceiptModalProps {
  isOpen: boolean;
  prefillProductId?: string | null;
  onClose: () => void;
  onSuccess: (result: StockReceiptResult, entry: ReceiptHistoryEntry) => void;
}

interface ReceiptItemRow {
  key: string;
  product_id: string;
  product_unit_id: string;
  unit_id: string;
  qty_input: string;
  unit_cost_input: string;
  batch_number: string;
  expiry_date: string;
}

export const StockReceiptModal: React.FC<StockReceiptModalProps> = ({
  isOpen,
  prefillProductId,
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

  const activeProducts = useMemo(
    () => products.filter((p) => p.product.is_active && p.units.length > 0),
    [products]
  );

  const activeLocations = useMemo(
    () => locations.filter((l) => l.is_active),
    [locations]
  );

  const [locationId, setLocationId] = useState("");
  const [paymentType, setPaymentType] = useState<ReceiptPaymentType>("CASH");
  const [supplierName, setSupplierName] = useState("");
  const [supplierContact, setSupplierContact] = useState("");
  const [dueDate, setDueDate] = useState("");
  const [paidAmountInput, setPaidAmountInput] = useState("0");
  const [notes, setNotes] = useState("");
  const [items, setItems] = useState<ReceiptItemRow[]>([]);
  const [submitting, setSubmitting] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const makeBatchSuffix = () =>
    `BATCH-${new Date().toISOString().slice(0, 10).replace(/-/g, "")}-${Math.random()
      .toString(36)
      .substring(2, 6)
      .toUpperCase()}`;

  const createRowForProduct = (prod?: ProductWithUnits): ReceiptItemRow => {
    const baseUnit =
      prod?.units.find((u) => u.is_base_unit) || prod?.units[0];
    return {
      key: `${Date.now()}-${Math.random()}`,
      product_id: prod?.product.id || "",
      product_unit_id: baseUnit?.id || "",
      unit_id: baseUnit?.from_unit_id || "",
      qty_input: "1",
      unit_cost_input: "0",
      batch_number: makeBatchSuffix(),
      expiry_date: "",
    };
  };

  useEffect(() => {
    if (!isOpen) return;
    const defLoc =
      activeLocations.find((l) => l.is_default_pos) || activeLocations[0];
    setLocationId(defLoc?.id || "");
    setPaymentType("CASH");
    setSupplierName("");
    setSupplierContact("");
    setDueDate("");
    setPaidAmountInput("0");
    setNotes("");
    setError(null);

    const prefillProd = prefillProductId
      ? activeProducts.find((p) => p.product.id === prefillProductId)
      : undefined;
    setItems(activeProducts.length > 0 ? [createRowForProduct(prefillProd)] : []);
  }, [isOpen, prefillProductId, activeLocations.length, activeProducts.length]);

  const totalAmount = useMemo(() => {
    return items.reduce((sum, item) => {
      const q = parseFloat(item.qty_input) || 0;
      const c = parseFloat(item.unit_cost_input) || 0;
      if (!Number.isFinite(q) || !Number.isFinite(c) || q <= 0 || c < 0) {
        return sum;
      }
      return addMoney(sum, calcLineGross(q, c));
    }, 0);
  }, [items]);

  const effectivePaidAmount = useMemo(() => {
    if (paymentType === "CASH") return totalAmount;
    if (paymentType === "CREDIT" || paymentType === "NON_PURCHASE") return 0;
    const parsed = parseFloat(paidAmountInput) || 0;
    return Number.isFinite(parsed) ? roundMoney(parsed) : 0;
  }, [paymentType, totalAmount, paidAmountInput]);

  const payableAmount = useMemo(() => {
    if (paymentType === "CREDIT" || paymentType === "PARTIAL") {
      return Math.max(0, subMoney(totalAmount, effectivePaidAmount));
    }
    return 0;
  }, [paymentType, totalAmount, effectivePaidAmount]);

  if (!isOpen) return null;

  const handleProductChange = (
    idx: number,
    productId: string,
    matchedUnitId?: string
  ) => {
    if (!productId) {
      setItems((prev) =>
        prev.map((row, i) =>
          i === idx
            ? { ...row, product_id: "", product_unit_id: "", unit_id: "" }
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
    patch: Partial<Omit<ReceiptItemRow, "key">>
  ) => {
    setItems((prev) =>
      prev.map((row, i) => (i === idx ? { ...row, ...patch } : row))
    );
  };

  const handleAddItem = () => {
    setItems((prev) => [...prev, createRowForProduct()]);
  };

  const handleRemoveItem = (idx: number) => {
    setItems((prev) => prev.filter((_, i) => i !== idx));
  };

  const formatRupiah = (val: number) =>
    new Intl.NumberFormat("id-ID", {
      style: "currency",
      currency: "IDR",
      maximumFractionDigits: 0,
    }).format(val);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setError(null);

    if (!locationId) {
      setError("Lokasi penyimpanan tujuan wajib dipilih.");
      return;
    }
    if (items.length === 0) {
      setError("Minimal harus ada 1 baris barang yang diterima.");
      return;
    }
    if (
      (paymentType === "CREDIT" || paymentType === "PARTIAL") &&
      !supplierName.trim()
    ) {
      setError("Nama supplier wajib diisi untuk pembelian Tempo (CREDIT) atau DP (PARTIAL).");
      return;
    }

    for (let i = 0; i < items.length; i++) {
      const it = items[i];
      const q = parseFloat(it.qty_input);
      const c = parseFloat(it.unit_cost_input);
      if (!it.product_id || !it.product_unit_id) {
        setError(`Baris #${i + 1}: Produk dan satuan harus dipilih.`);
        return;
      }
      if (!Number.isFinite(q) || q <= 0) {
        setError(`Baris #${i + 1}: Kuantitas harus lebih besar dari 0.`);
        return;
      }
      if (!Number.isFinite(c) || c < 0) {
        setError(`Baris #${i + 1}: Harga beli tidak valid.`);
        return;
      }
      if (!it.batch_number.trim()) {
        setError(`Baris #${i + 1}: Nomor batch wajib diisi.`);
        return;
      }
    }

    if (
      (paymentType === "CREDIT" || paymentType === "PARTIAL") &&
      totalAmount <= 0
    ) {
      setError("Total pembelian CREDIT atau PARTIAL harus lebih dari Rp 0.");
      return;
    }

    if (
      paymentType === "PARTIAL" &&
      (effectivePaidAmount < 0 || effectivePaidAmount >= totalAmount)
    ) {
      setError(
        "Nominal DP (PARTIAL) harus >= 0 dan lebih kecil dari Total Pembelian."
      );
      return;
    }

    const payload: StockReceiptInput = {
      supplier_name: supplierName.trim() || null,
      supplier_contact: supplierContact.trim() || null,
      location_id: locationId,
      payment_type: paymentType,
      due_date:
        paymentType === "CREDIT" || paymentType === "PARTIAL"
          ? dueDate || null
          : null,
      paid_amount: effectivePaidAmount,
      notes: notes.trim() || null,
      items: items.map((it) => ({
        product_id: it.product_id,
        product_unit_id: it.product_unit_id,
        unit_id: it.unit_id,
        qty_input: roundQty(it.qty_input),
        unit_cost_input: roundMoney(it.unit_cost_input),
        batch_number: it.batch_number.trim(),
        expiry_date: it.expiry_date || null,
      })),
    };

    setSubmitting(true);
    try {
      const result = await api.stockReceiptCreate(payload);
      await invalidateStockReceipt(queryClient);

      const locName =
        activeLocations.find((l) => l.id === locationId)?.name || "-";
      onSuccess(result, {
        receipt_id: result.receipt_id,
        receipt_number: result.receipt_number,
        location_name: locName,
        supplier_name: payload.supplier_name,
        payment_type: paymentType,
        total_amount: Number(result.total_amount),
        paid_amount: effectivePaidAmount,
        ledger_id: result.ledger_id,
        item_count: payload.items.length,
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
        {/* Header */}
        <div className="flex items-center justify-between px-6 py-4 border-b border-slate-800 shrink-0">
          <div className="flex items-center gap-3">
            <div className="p-2 rounded-xl bg-emerald-600/20 border border-emerald-500/30 text-emerald-400">
              <ArrowDownLeft className="w-5 h-5" />
            </div>
            <div>
              <h3 className="text-base font-bold text-white">
                Penerimaan Barang Baru (Stock Receipt)
              </h3>
              <p className="text-xs text-slate-400">
                Catat stok masuk ke gudang, buat batch FIFO, dan terbitkan hutang supplier otomatis jika Tempo/DP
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

        <form onSubmit={handleSubmit} className="flex-1 overflow-y-auto p-6 space-y-6">
          {error && (
            <div className="p-3.5 rounded-xl bg-rose-500/10 border border-rose-500/20 text-rose-400 text-xs flex items-start gap-2">
              <AlertCircle className="w-4 h-4 shrink-0 mt-0.5" />
              <span>{error}</span>
            </div>
          )}

          {/* Header fields */}
          <div className="grid grid-cols-1 md:grid-cols-3 gap-4 p-4 rounded-2xl bg-slate-950/60 border border-slate-800">
            <div>
              <label className="block text-xs font-medium text-slate-300 mb-1.5">
                Lokasi Gudang Tujuan *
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
                    {l.name} {l.is_default_pos ? "(Default POS)" : ""}
                  </option>
                ))}
              </select>
            </div>

            <div>
              <label className="block text-xs font-medium text-slate-300 mb-1.5">
                Metode Pembayaran *
              </label>
              <select
                value={paymentType}
                onChange={(e) =>
                  setPaymentType(e.target.value as ReceiptPaymentType)
                }
                className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500"
              >
                <option value="CASH">CASH (Tunai Lunas)</option>
                <option value="CREDIT">CREDIT (Tempo / Hutang Penuh)</option>
                <option value="PARTIAL">PARTIAL (Bayar Sebagian / DP)</option>
                <option value="NON_PURCHASE">NON_PURCHASE (Hibah / Saldo Awal)</option>
              </select>
            </div>

            {(paymentType === "CREDIT" || paymentType === "PARTIAL") && (
              <div>
                <label className="block text-xs font-medium text-slate-300 mb-1.5">
                  Jatuh Tempo Hutang
                </label>
                <input
                  type="date"
                  value={dueDate}
                  onChange={(e) => setDueDate(e.target.value)}
                  className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500"
                />
              </div>
            )}

            <div>
              <label className="block text-xs font-medium text-slate-300 mb-1.5">
                Nama Supplier{" "}
                {(paymentType === "CREDIT" || paymentType === "PARTIAL") && (
                  <span className="text-rose-400">* (Wajib)</span>
                )}
              </label>
              <input
                type="text"
                value={supplierName}
                onChange={(e) => setSupplierName(e.target.value)}
                placeholder="Contoh: PT Sumber Makmur"
                className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white placeholder-slate-500 text-xs focus:outline-none focus:border-indigo-500"
              />
            </div>

            <div>
              <label className="block text-xs font-medium text-slate-300 mb-1.5">
                Kontak Supplier
              </label>
              <input
                type="text"
                value={supplierContact}
                onChange={(e) => setSupplierContact(e.target.value)}
                placeholder="No. Telp / HP"
                className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white placeholder-slate-500 text-xs focus:outline-none focus:border-indigo-500"
              />
            </div>

            {paymentType === "PARTIAL" && (
              <div>
                <label className="block text-xs font-medium text-slate-300 mb-1.5">
                  Nominal DP Dibayar (Rp) *
                </label>
                <input
                  type="number"
                  min="0"
                  step="any"
                  value={paidAmountInput}
                  onChange={(e) => setPaidAmountInput(e.target.value)}
                  className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500"
                />
              </div>
            )}

            <div className="md:col-span-3">
              <label className="block text-xs font-medium text-slate-300 mb-1.5">
                Catatan Penerimaan
              </label>
              <input
                type="text"
                value={notes}
                onChange={(e) => setNotes(e.target.value)}
                placeholder="No. Surat Jalan / Keterangan tambahan..."
                className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white placeholder-slate-500 text-xs focus:outline-none focus:border-indigo-500"
              />
            </div>
          </div>

          {/* Items */}
          <div className="space-y-3">
            <div className="flex items-center justify-between">
              <h4 className="text-xs font-bold text-slate-200 uppercase tracking-wider">
                Daftar Barang Diterima ({items.length})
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
              const qtyNum = parseFloat(row.qty_input) || 0;
              const costNum = parseFloat(row.unit_cost_input) || 0;
              const qtyBase = mulQty(qtyNum, factor);
              const subtotal = calcLineGross(qtyNum, costNum);

              return (
                <div
                  key={row.key}
                  className="p-4 rounded-2xl bg-slate-950/60 border border-slate-800 space-y-3"
                >
                  <div className="flex items-center justify-between">
                    <span className="text-[11px] font-bold text-indigo-400">
                      Item #{idx + 1}
                    </span>
                    {items.length > 1 && (
                      <button
                        type="button"
                        onClick={() => handleRemoveItem(idx)}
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
                        Satuan Terima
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
                                {u.from_unit_symbol} (×{Number(u.factor_to_base)}{" "}
                                {prod.base_unit_symbol})
                              </option>
                            ))
                        )}
                      </select>
                    </div>

                    <div>
                      <label className="block text-[11px] text-slate-400 mb-1">
                        Qty Terima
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

                    <div>
                      <label className="block text-[11px] text-slate-400 mb-1">
                        Harga Beli / Satuan (Rp)
                      </label>
                      <input
                        type="number"
                        min="0"
                        step="any"
                        value={row.unit_cost_input}
                        onChange={(e) =>
                          updateItem(idx, { unit_cost_input: e.target.value })
                        }
                        className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500"
                      />
                    </div>

                    <div>
                      <label className="block text-[11px] text-slate-400 mb-1">
                        Subtotal
                      </label>
                      <div className="px-3 py-2 rounded-xl bg-slate-900/60 border border-slate-800 text-emerald-400 font-bold text-xs">
                        {formatRupiah(subtotal)}
                      </div>
                    </div>

                    <div className="md:col-span-3">
                      <label className="block text-[11px] text-slate-400 mb-1">
                        Nomor Batch / Lot *
                      </label>
                      <div className="flex gap-2">
                        <input
                          type="text"
                          value={row.batch_number}
                          onChange={(e) =>
                            updateItem(idx, { batch_number: e.target.value })
                          }
                          placeholder="BATCH-..."
                          className="flex-1 px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white font-mono text-xs focus:outline-none focus:border-indigo-500"
                        />
                        <button
                          type="button"
                          onClick={() =>
                            updateItem(idx, { batch_number: makeBatchSuffix() })
                          }
                          title="Buat nomor batch baru"
                          className="px-2.5 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 text-slate-300 text-xs flex items-center gap-1 cursor-pointer"
                        >
                          <RefreshCw className="w-3.5 h-3.5 text-slate-300" />
                          Batch
                        </button>
                      </div>
                    </div>

                    <div className="md:col-span-2">
                      <label className="block text-[11px] text-slate-400 mb-1">
                        Tanggal Kadaluwarsa (Opsional)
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

                    <div className="flex items-end">
                      <div className="text-[11px] text-slate-400 pb-2">
                        Masuk:{" "}
                        <strong className="text-indigo-300">
                          {qtyBase.toLocaleString("id-ID", {
                            maximumFractionDigits: 4,
                          })}{" "}
                          {prod?.base_unit_symbol || ""}
                        </strong>
                      </div>
                    </div>
                  </div>
                </div>
              );
            })}

            <button
              type="button"
              onClick={handleAddItem}
              disabled={activeProducts.length === 0}
              className="w-full py-2.5 rounded-xl border border-dashed border-slate-700 hover:border-indigo-500/60 bg-slate-950/60 hover:bg-slate-800/60 disabled:opacity-40 text-indigo-300 text-xs font-semibold flex items-center justify-center gap-1.5 transition cursor-pointer"
            >
              <Plus className="w-3.5 h-3.5" />
              Tambah Baris
            </button>
          </div>

          {/* Footer Summary */}
          <div className="p-4 rounded-2xl bg-slate-950/80 border border-slate-800 flex flex-col sm:flex-row sm:items-center justify-between gap-4">
            <div className="flex flex-wrap gap-6 text-xs">
              <div>
                <div className="text-slate-400">Total Pembelian</div>
                <div className="text-lg font-bold text-white">
                  {formatRupiah(totalAmount)}
                </div>
              </div>
              <div>
                <div className="text-slate-400">Dibayar Sekarang</div>
                <div className="text-lg font-bold text-emerald-400">
                  {formatRupiah(effectivePaidAmount)}
                </div>
              </div>
              {(paymentType === "CREDIT" || paymentType === "PARTIAL") && (
                <div>
                  <div className="text-amber-400 font-medium">
                    Hutang Baru Terbit (PAYABLE)
                  </div>
                  <div className="text-lg font-bold text-amber-300">
                    {formatRupiah(payableAmount)}
                  </div>
                </div>
              )}
            </div>

            <div className="flex items-center gap-3">
              <button
                type="button"
                onClick={onClose}
                disabled={submitting}
                className="px-4 py-2.5 rounded-xl bg-slate-800 hover:bg-slate-700 text-slate-300 text-xs font-semibold transition cursor-pointer"
              >
                Batal
              </button>
              <button
                type="submit"
                disabled={submitting || activeProducts.length === 0}
                className="px-5 py-2.5 rounded-xl bg-emerald-600 hover:bg-emerald-500 disabled:opacity-50 text-white text-xs font-semibold flex items-center gap-2 transition cursor-pointer"
              >
                {submitting && <Loader2 className="w-4 h-4 animate-spin" />}
                {submitting ? "Menyimpan..." : "Simpan Penerimaan"}
              </button>
            </div>
          </div>
        </form>
      </div>
    </div>
  );
};
