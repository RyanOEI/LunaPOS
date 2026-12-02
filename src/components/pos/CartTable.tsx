import React from "react";
import { Minus, Plus, Trash2 } from "lucide-react";
import type { ProductUnitDetail } from "../../types/master";
import { computeNeededBaseByProduct, isOverStock } from "./cartLogic";
import { calcLineGross, formatCurrency, roundQty, subMoney } from "./money";

export interface CartItem {
  lineId: string;
  product_id: string;
  sku: string;
  product_name: string;
  base_unit_symbol: string;
  available_qty_base: number;
  units: ProductUnitDetail[];
  product_unit_id: string;
  unit_id: string;
  unit_symbol: string;
  factor_to_base: number;
  qty_input: number;
  unit_price: number;
  discount_mode: "RP" | "PCT";
  discount_raw: number;
  discount_amount: number;
}

interface CartTableProps {
  items: CartItem[];
  selectedLineId: string | null;
  onSelectLine: (lineId: string) => void;
  onChangeQty: (lineId: string, newQty: number) => void;
  onChangeUnit: (lineId: string, newProductUnitId: string) => void;
  onChangeDiscount: (
    lineId: string,
    mode: "RP" | "PCT",
    rawValue: number
  ) => void;
  onRemoveLine: (lineId: string) => void;
  qtyInputRefs: React.MutableRefObject<Record<string, HTMLInputElement | null>>;
  unitSelectRefs: React.MutableRefObject<
    Record<string, HTMLSelectElement | null>
  >;
  currencyCode?: string;
  canDiscount?: boolean;
}

export const CartTable: React.FC<CartTableProps> = ({
  items,
  selectedLineId,
  onSelectLine,
  onChangeQty,
  onChangeUnit,
  onChangeDiscount,
  onRemoveLine,
  qtyInputRefs,
  unitSelectRefs,
  currencyCode = "IDR",
  canDiscount = true,
}) => {
  const fmtMoney = (val: number) => formatCurrency(val, currencyCode);
  if (items.length === 0) {
    return (
      <div className="flex flex-col items-center justify-center py-16 text-center text-slate-500 border border-dashed border-slate-800 rounded-2xl bg-slate-900/40">
        <p className="text-sm font-semibold text-slate-400">
          Keranjang Belanja Kosong
        </p>
        <p className="text-xs text-slate-500 mt-1">
          Scan barcode produk atau ketik nama / SKU di kolom pencarian (F1)
        </p>
      </div>
    );
  }

  const neededBaseByProduct = computeNeededBaseByProduct(items);

  return (
    <div className="overflow-x-auto rounded-2xl border border-slate-800 bg-slate-900">
      <table className="w-full text-left border-collapse">
        <thead>
          <tr className="border-b border-slate-800 text-[11px] uppercase tracking-wider text-slate-400 bg-slate-950/60">
            <th className="py-3 px-3 w-10 text-center">#</th>
            <th className="py-3 px-3">Produk / SKU</th>
            <th className="py-3 px-3 w-36">Satuan (F4)</th>
            <th className="py-3 px-3 w-36 text-center">Qty (F2)</th>
            <th className="py-3 px-3 text-right">Harga</th>
            <th className="py-3 px-3 w-40">Diskon Item</th>
            <th className="py-3 px-3 text-right">Subtotal</th>
            <th className="py-3 px-3 w-12 text-center">Hapus</th>
          </tr>
        </thead>
        <tbody className="divide-y divide-slate-800/80 text-xs">
          {items.map((item, idx) => {
            const isSelected = item.lineId === selectedLineId;
            const lineGross = calcLineGross(item.qty_input, item.unit_price);
            const lineSubtotal = Math.max(
              0,
              subMoney(lineGross, item.discount_amount)
            );
            const neededBase = neededBaseByProduct.get(item.product_id) ?? 0;
            const overStock = isOverStock(neededBase, item.available_qty_base);

            return (
              <tr
                key={item.lineId}
                onClick={() => onSelectLine(item.lineId)}
                className={`transition cursor-pointer ${
                  isSelected
                    ? "bg-indigo-950/40 ring-1 ring-inset ring-indigo-500/40"
                    : "hover:bg-slate-800/40"
                }`}
              >
                <td className="py-3 px-3 text-center font-mono text-slate-400">
                  {idx + 1}
                </td>
                <td className="py-3 px-3">
                  <div className="font-semibold text-white leading-tight">
                    {item.product_name}
                  </div>
                  <div className="flex items-center gap-2 mt-1">
                    <span className="text-[11px] font-mono text-slate-400">
                      {item.sku}
                    </span>
                    <span
                      className={`text-[10px] px-1.5 py-0.5 rounded font-medium ${
                        overStock
                          ? "bg-rose-500/20 text-rose-300 border border-rose-500/30"
                          : "bg-slate-800 text-slate-400"
                      }`}
                    >
                      Stok: {item.available_qty_base} {item.base_unit_symbol}
                    </span>
                  </div>
                </td>
                <td
                  className="py-3 px-3"
                  onClick={(e) => e.stopPropagation()}
                >
                  <select
                    ref={(el) => {
                      unitSelectRefs.current[item.lineId] = el;
                    }}
                    value={item.product_unit_id}
                    onFocus={() => onSelectLine(item.lineId)}
                    onChange={(e) => onChangeUnit(item.lineId, e.target.value)}
                    className="w-full px-2 py-1.5 rounded-lg bg-slate-950 border border-slate-700 text-slate-200 text-xs focus:outline-none focus:border-indigo-500"
                  >
                    {item.units
                      .filter((u) => u.is_active)
                      .map((u) => (
                        <option key={u.id} value={u.id}>
                          {u.from_unit_symbol} (×{Number(u.factor_to_base)})
                        </option>
                      ))}
                  </select>
                </td>
                <td
                  className="py-3 px-3"
                  onClick={(e) => e.stopPropagation()}
                >
                  <div className="flex items-center justify-center gap-1">
                    <button
                      type="button"
                      onClick={() =>
                        onChangeQty(
                          item.lineId,
                          Math.max(0.0001, roundQty(item.qty_input - 1))
                        )
                      }
                      className="p-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-slate-300 transition cursor-pointer"
                    >
                      <Minus className="w-3 h-3" />
                    </button>
                    <input
                      ref={(el) => {
                        qtyInputRefs.current[item.lineId] = el;
                      }}
                      type="number"
                      min="0.0001"
                      step="0.0001"
                      value={item.qty_input}
                      onFocus={(e) => {
                        onSelectLine(item.lineId);
                        e.target.select();
                      }}
                      onChange={(e) => {
                        const val = parseFloat(e.target.value);
                        if (!Number.isNaN(val) && val > 0) {
                          onChangeQty(item.lineId, val);
                        }
                      }}
                      className="w-16 text-center px-1.5 py-1 rounded-lg bg-slate-950 border border-slate-700 text-white font-semibold focus:outline-none focus:border-indigo-500"
                    />
                    <button
                      type="button"
                      onClick={() =>
                        onChangeQty(
                          item.lineId,
                          roundQty(item.qty_input + 1)
                        )
                      }
                      className="p-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-slate-300 transition cursor-pointer"
                    >
                      <Plus className="w-3 h-3" />
                    </button>
                  </div>
                </td>
                <td className="py-3 px-3 text-right font-mono text-slate-300">
                  {fmtMoney(item.unit_price)}
                </td>
                <td
                  className="py-3 px-3"
                  onClick={(e) => e.stopPropagation()}
                >
                  <div className="flex items-center gap-1">
                    <button
                      type="button"
                      disabled={!canDiscount}
                      onClick={() =>
                        onChangeDiscount(
                          item.lineId,
                          item.discount_mode === "RP" ? "PCT" : "RP",
                          0
                        )
                      }
                      className="px-2 py-1 rounded-md bg-slate-800 hover:bg-slate-700 disabled:opacity-40 text-[10px] font-bold text-indigo-300 border border-slate-700 cursor-pointer shrink-0"
                      title={
                        canDiscount
                          ? "Ganti mode Rp / %"
                          : "Butuh izin pos.discount"
                      }
                    >
                      {item.discount_mode === "RP" ? currencyCode : "%"}
                    </button>
                    <input
                      type="number"
                      min="0"
                      max={item.discount_mode === "PCT" ? 100 : undefined}
                      step="any"
                      disabled={!canDiscount}
                      value={item.discount_raw}
                      onFocus={() => onSelectLine(item.lineId)}
                      onChange={(e) => {
                        const val = parseFloat(e.target.value);
                        onChangeDiscount(
                          item.lineId,
                          item.discount_mode,
                          Number.isNaN(val) || val < 0 ? 0 : val
                        );
                      }}
                      className="w-full px-2 py-1 rounded-lg bg-slate-950 border border-slate-700 disabled:opacity-40 text-right text-slate-200 focus:outline-none focus:border-indigo-500"
                    />
                  </div>
                </td>
                <td className="py-3 px-3 text-right font-semibold font-mono text-emerald-400">
                  {fmtMoney(lineSubtotal)}
                </td>
                <td
                  className="py-3 px-3 text-center"
                  onClick={(e) => e.stopPropagation()}
                >
                  <button
                    type="button"
                    onClick={() => onRemoveLine(item.lineId)}
                    className="p-1.5 rounded-lg text-rose-400 hover:bg-rose-500/20 transition cursor-pointer"
                    title="Hapus baris"
                  >
                    <Trash2 className="w-3.5 h-3.5" />
                  </button>
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
};
