import React from "react";
import {
  Barcode,
  CheckCircle2,
  Edit2,
  Package,
  Trash2,
  XCircle,
} from "lucide-react";
import type { ProductWithUnits } from "../../../types/master";

interface ProductTableProps {
  products: ProductWithUnits[];
  isLoading: boolean;
  onEdit: (product: ProductWithUnits) => void;
  onDelete: (product: ProductWithUnits) => void;
}

export const ProductTable: React.FC<ProductTableProps> = ({
  products,
  isLoading,
  onEdit,
  onDelete,
}) => {
  const formatRupiah = (num: number) => {
    return new Intl.NumberFormat("id-ID", {
      style: "currency",
      currency: "IDR",
      maximumFractionDigits: 0,
    }).format(num);
  };

  return (
    <div className="rounded-2xl bg-slate-900 border border-slate-800 overflow-hidden shadow-sm">
      <div className="overflow-x-auto">
        <table className="w-full text-left text-xs">
          <thead className="bg-slate-950/60 text-slate-400 font-semibold border-b border-slate-800">
            <tr>
              <th className="px-5 py-3.5">SKU / Kode</th>
              <th className="px-5 py-3.5">Nama & Kategori</th>
              <th className="px-5 py-3.5">Satuan & Harga Jual</th>
              <th className="px-5 py-3.5">Batas Stok</th>
              <th className="px-5 py-3.5">Status</th>
              <th className="px-5 py-3.5 text-right">Aksi</th>
            </tr>
          </thead>
          <tbody className="divide-y divide-slate-800/60 text-slate-300">
            {isLoading ? (
              <tr>
                <td colSpan={6} className="px-5 py-8 text-center text-slate-500">
                  Memuat data produk...
                </td>
              </tr>
            ) : products.length === 0 ? (
              <tr>
                <td colSpan={6} className="px-5 py-12 text-center text-slate-500">
                  <Package className="w-8 h-8 mx-auto mb-2 opacity-40 text-slate-400" />
                  Belum ada produk yang ditemukan.
                </td>
              </tr>
            ) : (
              products.map((item) => {
                const p = item.product;
                return (
                  <tr key={p.id} className="hover:bg-slate-850/50 transition">
                    {/* SKU */}
                    <td className="px-5 py-4 align-top">
                      <span className="px-2.5 py-1 rounded-lg bg-slate-950 font-mono text-indigo-400 font-bold border border-slate-800">
                        {p.sku}
                      </span>
                    </td>

                    {/* Name & Category */}
                    <td className="px-5 py-4 align-top">
                      <div className="font-bold text-white text-sm">
                        {p.name}
                      </div>
                      <div className="inline-flex items-center gap-1.5 mt-1 text-[11px] text-slate-400">
                        <span className="px-2 py-0.5 rounded-md bg-slate-800 text-slate-300 font-medium">
                          {item.category_name}
                        </span>
                      </div>
                    </td>

                    {/* Units & Pricing */}
                    <td className="px-5 py-4 align-top">
                      <div className="flex flex-wrap gap-1.5 max-w-sm">
                        {item.units.map((u) => (
                          <div
                            key={u.id}
                            className={`px-2.5 py-1 rounded-lg border text-[11px] flex items-center gap-1.5 ${
                              u.is_base_unit
                                ? "bg-indigo-950/40 border-indigo-500/30 text-indigo-300"
                                : "bg-slate-950 border-slate-800 text-slate-300"
                            }`}
                          >
                            <span className="font-bold text-white">
                              {u.from_unit_symbol}
                            </span>
                            {!u.is_base_unit && (
                              <span className="text-[10px] text-slate-400 font-mono">
                                ({u.factor_to_base} {item.base_unit_symbol})
                              </span>
                            )}
                            <span className="font-bold text-emerald-400">
                              {formatRupiah(u.selling_price)}
                            </span>
                            {u.barcode && (
                              <span
                                title={`Barcode: ${u.barcode}`}
                                className="inline-flex items-center text-slate-500 hover:text-slate-300 cursor-help"
                              >
                                <Barcode className="w-3.5 h-3.5" />
                              </span>
                            )}
                          </div>
                        ))}
                      </div>
                    </td>

                    {/* Stock Thresholds */}
                    <td className="px-5 py-4 align-top text-[11px]">
                      <div className="space-y-0.5">
                        <div className="text-slate-300">
                          Min: <span className="font-bold text-white">{p.min_stock_qty}</span>
                        </div>
                        <div className="text-slate-400">
                          ROP: <span className="font-semibold text-slate-200">{p.reorder_point_qty}</span>
                        </div>
                      </div>
                    </td>

                    {/* Status */}
                    <td className="px-5 py-4 align-top">
                      {p.is_active ? (
                        <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-[10px] font-semibold bg-emerald-500/10 text-emerald-400 border border-emerald-500/20">
                          <CheckCircle2 className="w-3 h-3" />
                          Aktif
                        </span>
                      ) : (
                        <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-[10px] font-semibold bg-slate-800 text-slate-400 border border-slate-700">
                          <XCircle className="w-3 h-3" />
                          Nonaktif
                        </span>
                      )}
                    </td>

                    {/* Actions */}
                    <td className="px-5 py-4 align-top text-right">
                      <div className="flex items-center justify-end gap-2">
                        <button
                          onClick={() => onEdit(item)}
                          title="Edit Produk"
                          className="p-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-slate-300 hover:text-white transition cursor-pointer"
                        >
                          <Edit2 className="w-3.5 h-3.5" />
                        </button>
                        <button
                          onClick={() => onDelete(item)}
                          title="Hapus Produk"
                          className="p-1.5 rounded-lg bg-slate-800 hover:bg-rose-900/50 text-slate-400 hover:text-rose-400 transition cursor-pointer"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    </td>
                  </tr>
                );
              })
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
};
