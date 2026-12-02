import React, { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  AlertTriangle,
  Filter,
  Plus,
  Search,
  XCircle,
} from "lucide-react";
import { invalidateProducts } from "../../../lib/queryInvalidation";
import { api } from "../../../lib/tauri";
import type { Category, ProductWithUnits, Unit } from "../../../types/master";
import { ProductModal } from "./ProductModal";
import { ProductTable } from "./ProductTable";

export const ProductScreen: React.FC = () => {
  const queryClient = useQueryClient();
  const [search, setSearch] = useState("");
  const [selectedCategoryFilter, setSelectedCategoryFilter] = useState<string>("ALL");
  const [activeFilter, setActiveFilter] = useState<string>("ALL");

  const [modalOpen, setModalOpen] = useState(false);
  const [deleteModalOpen, setDeleteModalOpen] = useState(false);
  const [selectedProduct, setSelectedProduct] = useState<ProductWithUnits | null>(null);
  const [deleteError, setDeleteError] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);

  // Queries
  const { data: products = [], isLoading: productsLoading } = useQuery<ProductWithUnits[]>({
    queryKey: ["products"],
    queryFn: () => api.productList(),
  });

  const { data: categories = [] } = useQuery<Category[]>({
    queryKey: ["categories"],
    queryFn: () => api.categoryList(),
  });

  const { data: units = [] } = useQuery<Unit[]>({
    queryKey: ["units"],
    queryFn: () => api.unitList(),
  });

  // Filtering
  const filtered = products.filter((item) => {
    const p = item.product;
    const q = search.toLowerCase();

    const matchesSearch =
      p.name.toLowerCase().includes(q) ||
      p.sku.toLowerCase().includes(q) ||
      item.units.some((u) => u.barcode && u.barcode.toLowerCase().includes(q));

    const matchesCategory =
      selectedCategoryFilter === "ALL" || p.category_id === selectedCategoryFilter;

    const matchesActive =
      activeFilter === "ALL" ||
      (activeFilter === "ACTIVE" && p.is_active) ||
      (activeFilter === "INACTIVE" && !p.is_active);

    return matchesSearch && matchesCategory && matchesActive;
  });

  const handleCreate = () => {
    setSelectedProduct(null);
    setModalOpen(true);
  };

  const handleEdit = (prod: ProductWithUnits) => {
    setSelectedProduct(prod);
    setModalOpen(true);
  };

  const handleDeletePrompt = (prod: ProductWithUnits) => {
    setSelectedProduct(prod);
    setDeleteError(null);
    setDeleteModalOpen(true);
  };

  const handleExecuteDelete = async () => {
    if (!selectedProduct) return;
    setDeleting(true);
    setDeleteError(null);
    try {
      await api.productDelete(selectedProduct.product.id);
      await invalidateProducts(queryClient);
      setDeleteModalOpen(false);
    } catch (err: unknown) {
      setDeleteError(typeof err === "string" ? err : String(err));
    } finally {
      setDeleting(false);
    }
  };

  const handleSuccess = () => {
    void invalidateProducts(queryClient);
  };

  return (
    <div className="space-y-6">
      {/* Search and Filters Bar */}
      <div className="flex flex-col md:flex-row items-stretch md:items-center justify-between gap-4">
        <div className="flex flex-col sm:flex-row items-stretch sm:items-center gap-3 flex-1 max-w-2xl">
          {/* Search Input */}
          <div className="relative flex-1">
            <Search className="w-4 h-4 absolute left-3.5 top-1/2 -translate-y-1/2 text-slate-500" />
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Cari SKU, nama barang, atau scan barcode..."
              className="w-full pl-10 pr-4 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white placeholder-slate-500 text-xs focus:outline-none focus:border-indigo-500 transition"
            />
          </div>

          {/* Category Filter */}
          <div className="flex items-center gap-1.5">
            <Filter className="w-3.5 h-3.5 text-slate-500 shrink-0 hidden sm:block" />
            <select
              value={selectedCategoryFilter}
              onChange={(e) => setSelectedCategoryFilter(e.target.value)}
              className="px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500 cursor-pointer"
            >
              <option value="ALL">Semua Kategori</option>
              {categories.map((c) => (
                <option key={c.id} value={c.id} className="bg-slate-900 text-white">
                  {c.name}
                </option>
              ))}
            </select>
          </div>

          {/* Active Filter */}
          <select
            value={activeFilter}
            onChange={(e) => setActiveFilter(e.target.value)}
            className="px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500 cursor-pointer"
          >
            <option value="ALL">Semua Status</option>
            <option value="ACTIVE">Hanya Aktif</option>
            <option value="INACTIVE">Hanya Nonaktif</option>
          </select>
        </div>

        {/* Create Product Button */}
        <button
          onClick={handleCreate}
          className="px-4 py-2 rounded-xl bg-indigo-600 hover:bg-indigo-500 text-white text-xs font-semibold flex items-center justify-center gap-2 transition shadow-lg shadow-indigo-600/20 cursor-pointer shrink-0"
        >
          <Plus className="w-4 h-4" />
          Tambah Produk
        </button>
      </div>

      {/* Product Table */}
      <ProductTable
        products={filtered}
        isLoading={productsLoading}
        onEdit={handleEdit}
        onDelete={handleDeletePrompt}
      />

      {/* Product Modal */}
      <ProductModal
        isOpen={modalOpen}
        productWithUnits={selectedProduct}
        categories={categories}
        availableUnits={units}
        onClose={() => setModalOpen(false)}
        onSuccess={handleSuccess}
      />

      {/* Delete Confirmation Modal */}
      {deleteModalOpen && selectedProduct && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-sm p-4">
          <div className="bg-slate-900 border border-slate-800 rounded-2xl w-full max-w-md shadow-2xl overflow-hidden animate-in fade-in zoom-in-95 duration-150">
            <div className="flex items-center justify-between px-6 py-4 border-b border-slate-800">
              <div className="flex items-center gap-2 text-rose-400">
                <AlertTriangle className="w-5 h-5" />
                <h3 className="text-base font-bold text-white">Hapus Produk</h3>
              </div>
              <button
                onClick={() => setDeleteModalOpen(false)}
                className="text-slate-400 hover:text-white p-1 rounded-lg hover:bg-slate-800 transition cursor-pointer"
              >
                <XCircle className="w-5 h-5" />
              </button>
            </div>
            <div className="p-6 space-y-4">
              {deleteError && (
                <div className="p-3 rounded-xl bg-rose-500/10 border border-rose-500/20 text-rose-400 text-xs">
                  {deleteError}
                </div>
              )}
              <p className="text-sm text-slate-300 leading-relaxed">
                Apakah Anda yakin ingin menghapus produk{" "}
                <span className="font-bold text-white">
                  "{selectedProduct.product.name}"
                </span>{" "}
                (<span className="font-mono text-indigo-300">{selectedProduct.product.sku}</span>)?
              </p>
              <p className="text-xs text-slate-500">
                Produk yang sudah memiliki riwayat persediaan atau transaksi penjualan tidak dapat dihapus. Anda dapat menonaktifkan produk ini sebagai gantinya.
              </p>
              <div className="flex items-center justify-end gap-3 pt-3 border-t border-slate-800">
                <button
                  type="button"
                  onClick={() => setDeleteModalOpen(false)}
                  disabled={deleting}
                  className="px-4 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 text-slate-300 text-xs font-semibold transition cursor-pointer"
                >
                  Batal
                </button>
                <button
                  type="button"
                  onClick={handleExecuteDelete}
                  disabled={deleting}
                  className="px-4 py-2 rounded-xl bg-rose-600 hover:bg-rose-500 disabled:opacity-50 text-white text-xs font-semibold transition cursor-pointer"
                >
                  {deleting ? "Menghapus..." : "Hapus Produk"}
                </button>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
