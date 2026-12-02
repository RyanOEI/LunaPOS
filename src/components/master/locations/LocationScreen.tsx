import React, { useState } from "react";
import { useQuery, useQueryClient } from "@tanstack/react-query";
import {
  AlertTriangle,
  CheckCircle2,
  Edit2,
  MapPin,
  Plus,
  Search,
  Store,
  Trash2,
  Warehouse,
  XCircle,
} from "lucide-react";
import { invalidateLocations } from "../../../lib/queryInvalidation";
import { api } from "../../../lib/tauri";
import type { StorageLocation } from "../../../types/master";
import { LocationModal } from "./LocationModal";
import { SetDefaultPosModal } from "./SetDefaultPosModal";

export const LocationScreen: React.FC = () => {
  const queryClient = useQueryClient();
  const [search, setSearch] = useState("");
  const [modalOpen, setModalOpen] = useState(false);
  const [defaultPosModalOpen, setDefaultPosModalOpen] = useState(false);
  const [deleteModalOpen, setDeleteModalOpen] = useState(false);
  const [selectedLocation, setSelectedLocation] = useState<StorageLocation | null>(null);
  const [deleteError, setDeleteError] = useState<string | null>(null);
  const [deleting, setDeleting] = useState(false);

  const { data: locations = [], isLoading } = useQuery<StorageLocation[]>({
    queryKey: ["locations"],
    queryFn: () => api.locationList(),
  });

  const filtered = locations.filter((l) => {
    const q = search.toLowerCase();
    return (
      l.name.toLowerCase().includes(q) ||
      l.location.toLowerCase().includes(q) ||
      (l.description && l.description.toLowerCase().includes(q))
    );
  });

  const handleEdit = (loc: StorageLocation) => {
    setSelectedLocation(loc);
    setModalOpen(true);
  };

  const handleSetDefaultPos = (loc: StorageLocation) => {
    setSelectedLocation(loc);
    setDefaultPosModalOpen(true);
  };

  const handleDeletePrompt = (loc: StorageLocation) => {
    setSelectedLocation(loc);
    setDeleteError(null);
    setDeleteModalOpen(true);
  };

  const handleExecuteDelete = async () => {
    if (!selectedLocation) return;
    setDeleting(true);
    setDeleteError(null);
    try {
      await api.locationDelete(selectedLocation.id);
      await invalidateLocations(queryClient);
      setDeleteModalOpen(false);
    } catch (err: unknown) {
      setDeleteError(typeof err === "string" ? err : String(err));
    } finally {
      setDeleting(false);
    }
  };

  const handleCreate = () => {
    setSelectedLocation(null);
    setModalOpen(true);
  };

  const handleSuccess = () => {
    void invalidateLocations(queryClient);
  };

  return (
    <div className="space-y-6">
      {/* Action Bar */}
      <div className="flex flex-col sm:flex-row items-stretch sm:items-center justify-between gap-4">
        <div className="relative flex-1 max-w-md">
          <Search className="w-4 h-4 absolute left-3.5 top-1/2 -translate-y-1/2 text-slate-500" />
          <input
            type="text"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
            placeholder="Cari lokasi penyimpanan atau rak..."
            className="w-full pl-10 pr-4 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white placeholder-slate-500 text-xs focus:outline-none focus:border-indigo-500 transition"
          />
        </div>
        <button
          onClick={handleCreate}
          className="px-4 py-2 rounded-xl bg-indigo-600 hover:bg-indigo-500 text-white text-xs font-semibold flex items-center justify-center gap-2 transition shadow-lg shadow-indigo-600/20 cursor-pointer"
        >
          <Plus className="w-4 h-4" />
          Tambah Lokasi
        </button>
      </div>

      {/* Table */}
      <div className="rounded-2xl bg-slate-900 border border-slate-800 overflow-hidden">
        <div className="overflow-x-auto">
          <table className="w-full text-left text-xs">
            <thead className="bg-slate-950/60 text-slate-400 font-semibold border-b border-slate-800">
              <tr>
                <th className="px-6 py-3.5">Nama Lokasi</th>
                <th className="px-6 py-3.5">Area / Rak Fisik</th>
                <th className="px-6 py-3.5">Peran Kasir / POS</th>
                <th className="px-6 py-3.5">Status</th>
                <th className="px-6 py-3.5 text-right">Aksi</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-800/60 text-slate-300">
              {isLoading ? (
                <tr>
                  <td colSpan={5} className="px-6 py-8 text-center text-slate-500">
                    Memuat data lokasi...
                  </td>
                </tr>
              ) : filtered.length === 0 ? (
                <tr>
                  <td colSpan={5} className="px-6 py-12 text-center text-slate-500">
                    <Warehouse className="w-8 h-8 mx-auto mb-2 opacity-40 text-slate-400" />
                    Belum ada lokasi penyimpanan yang cocok.
                  </td>
                </tr>
              ) : (
                filtered.map((loc) => (
                  <tr key={loc.id} className="hover:bg-slate-850/50 transition">
                    <td className="px-6 py-4">
                      <div className="font-semibold text-white">{loc.name}</div>
                      {loc.description && (
                        <div className="text-[11px] text-slate-400 mt-0.5 truncate max-w-xs">
                          {loc.description}
                        </div>
                      )}
                    </td>
                    <td className="px-6 py-4">
                      <div className="inline-flex items-center gap-1.5 text-slate-300">
                        <MapPin className="w-3.5 h-3.5 text-slate-500" />
                        <span>{loc.location}</span>
                      </div>
                    </td>
                    <td className="px-6 py-4">
                      {loc.is_default_pos ? (
                        <span className="inline-flex items-center gap-1.5 px-3 py-1 rounded-full text-[10px] font-bold bg-emerald-500/15 text-emerald-300 border border-emerald-500/30 shadow-sm shadow-emerald-500/10">
                          <Store className="w-3.5 h-3.5 text-emerald-400" />
                          Default Kasir POS
                        </span>
                      ) : (
                        <span className="inline-flex items-center gap-1.5 px-2.5 py-1 rounded-full text-[10px] font-medium bg-slate-800 text-slate-400 border border-slate-700">
                          <Warehouse className="w-3 h-3 text-slate-500" />
                          Gudang Penyimpanan
                        </span>
                      )}
                    </td>
                    <td className="px-6 py-4">
                      {loc.is_active ? (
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
                    <td className="px-6 py-4 text-right">
                      <div className="flex items-center justify-end gap-2">
                        {!loc.is_default_pos && loc.is_active && (
                          <button
                            onClick={() => handleSetDefaultPos(loc)}
                            title="Tetapkan sebagai Lokasi Default Kasir POS"
                            className="px-2.5 py-1 rounded-lg bg-indigo-600/20 hover:bg-indigo-600 border border-indigo-500/30 text-indigo-300 hover:text-white text-[11px] font-semibold transition cursor-pointer flex items-center gap-1"
                          >
                            <Store className="w-3 h-3" />
                            Set Kasir POS
                          </button>
                        )}
                        <button
                          onClick={() => handleEdit(loc)}
                          title="Edit Lokasi"
                          className="p-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-slate-300 hover:text-white transition cursor-pointer"
                        >
                          <Edit2 className="w-3.5 h-3.5" />
                        </button>
                        <button
                          onClick={() => handleDeletePrompt(loc)}
                          disabled={loc.is_default_pos}
                          title={
                            loc.is_default_pos
                              ? "Lokasi Default POS tidak dapat dihapus"
                              : "Hapus Lokasi"
                          }
                          className="p-1.5 rounded-lg bg-slate-800 hover:bg-rose-900/50 text-slate-400 hover:text-rose-400 disabled:opacity-30 disabled:pointer-events-none transition cursor-pointer"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                        </button>
                      </div>
                    </td>
                  </tr>
                ))
              )}
            </tbody>
          </table>
        </div>
      </div>

      <LocationModal
        isOpen={modalOpen}
        location={selectedLocation}
        onClose={() => setModalOpen(false)}
        onSuccess={handleSuccess}
      />

      <SetDefaultPosModal
        isOpen={defaultPosModalOpen}
        location={selectedLocation}
        onClose={() => setDefaultPosModalOpen(false)}
        onSuccess={handleSuccess}
      />

      {/* Delete Confirmation Modal */}
      {deleteModalOpen && selectedLocation && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 backdrop-blur-sm p-4">
          <div className="bg-slate-900 border border-slate-800 rounded-2xl w-full max-w-md shadow-2xl overflow-hidden animate-in fade-in zoom-in-95 duration-150">
            <div className="flex items-center justify-between px-6 py-4 border-b border-slate-800">
              <div className="flex items-center gap-2 text-rose-400">
                <AlertTriangle className="w-5 h-5" />
                <h3 className="text-base font-bold text-white">Hapus Lokasi</h3>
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
                Apakah Anda yakin ingin menghapus lokasi penyimpanan{" "}
                <span className="font-bold text-white">"{selectedLocation.name}"</span>?
              </p>
              <p className="text-xs text-slate-500">
                Lokasi yang sudah memiliki riwayat persediaan atau penjualan tidak dapat dihapus.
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
                  {deleting ? "Menghapus..." : "Hapus Lokasi"}
                </button>
              </div>
            </div>
          </div>
        </div>
      )}
    </div>
  );
};
