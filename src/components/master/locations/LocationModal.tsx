import React, { useEffect, useState } from "react";
import { AlertCircle, Info, Loader2, X } from "lucide-react";
import { api } from "../../../lib/tauri";
import type { StorageLocation, StorageLocationInput } from "../../../types/master";

interface LocationModalProps {
  isOpen: boolean;
  location: StorageLocation | null;
  onClose: () => void;
  onSuccess: () => void;
}

export const LocationModal: React.FC<LocationModalProps> = ({
  isOpen,
  location,
  onClose,
  onSuccess,
}) => {
  const [name, setName] = useState("");
  const [locString, setLocString] = useState("");
  const [description, setDescription] = useState("");
  const [isDefaultPos, setIsDefaultPos] = useState(false);
  const [isActive, setIsActive] = useState(true);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (location) {
      setName(location.name);
      setLocString(location.location);
      setDescription(location.description || "");
      setIsDefaultPos(location.is_default_pos);
      setIsActive(location.is_active);
    } else {
      setName("");
      setLocString("");
      setDescription("");
      setIsDefaultPos(false);
      setIsActive(true);
    }
    setError(null);
  }, [location, isOpen]);

  if (!isOpen) return null;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) {
      setError("Nama lokasi wajib diisi");
      return;
    }
    if (!locString.trim()) {
      setError("Alamat fisik / penomoran rak wajib diisi");
      return;
    }

    setLoading(true);
    setError(null);

    const payload: StorageLocationInput = {
      name: name.trim(),
      location: locString.trim(),
      description: description.trim() || null,
      is_default_pos: isDefaultPos,
      is_active: isActive,
    };

    try {
      if (location) {
        await api.locationUpdate(location.id, payload);
      } else {
        await api.locationCreate(payload);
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
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/70 backdrop-blur-sm p-4">
      <div className="bg-slate-900 border border-slate-800 rounded-2xl w-full max-w-md shadow-2xl overflow-hidden animate-in fade-in zoom-in-95 duration-150">
        <div className="flex items-center justify-between px-6 py-4 border-b border-slate-800">
          <h3 className="text-base font-bold text-white">
            {location ? "Edit Lokasi Penyimpanan" : "Tambah Lokasi Baru"}
          </h3>
          <button
            onClick={onClose}
            className="text-slate-400 hover:text-white p-1 rounded-lg hover:bg-slate-800 transition cursor-pointer"
          >
            <X className="w-5 h-5" />
          </button>
        </div>

        <form onSubmit={handleSubmit} className="p-6 space-y-4">
          {error && (
            <div className="p-3 rounded-xl bg-rose-500/10 border border-rose-500/20 text-rose-400 text-xs flex items-center gap-2">
              <AlertCircle className="w-4 h-4 shrink-0" />
              <span>{error}</span>
            </div>
          )}

          <div className="space-y-1.5">
            <label className="text-xs font-semibold text-slate-300">
              Nama Lokasi <span className="text-rose-400">*</span>
            </label>
            <input
              type="text"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="Contoh: Toko Utama / Gudang Belakang"
              maxLength={120}
              className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-white placeholder-slate-500 text-sm focus:outline-none focus:border-indigo-500 transition"
              autoFocus
            />
          </div>

          <div className="space-y-1.5">
            <label className="text-xs font-semibold text-slate-300">
              Lokasi Fisik / Rak <span className="text-rose-400">*</span>
            </label>
            <input
              type="text"
              value={locString}
              onChange={(e) => setLocString(e.target.value)}
              placeholder="Contoh: Lantai 1, Rak Display A-1"
              maxLength={255}
              className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-white placeholder-slate-500 text-sm focus:outline-none focus:border-indigo-500 transition"
            />
          </div>

          <div className="space-y-1.5">
            <label className="text-xs font-semibold text-slate-300">
              Deskripsi
            </label>
            <textarea
              value={description}
              onChange={(e) => setDescription(e.target.value)}
              placeholder="Keterangan tambahan lokasi..."
              rows={2}
              className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-white placeholder-slate-500 text-sm focus:outline-none focus:border-indigo-500 transition resize-none"
            />
          </div>

          <div className="space-y-3 pt-1 border-t border-slate-800">
            <div className="flex items-center gap-2.5">
              <input
                type="checkbox"
                id="location_is_default_pos"
                checked={isDefaultPos}
                disabled={!isActive}
                onChange={(e) => {
                  const checked = e.target.checked;
                  setIsDefaultPos(checked);
                  if (checked) {
                    setIsActive(true);
                  }
                }}
                className="w-4 h-4 rounded bg-slate-950 border-slate-800 text-indigo-600 focus:ring-0 focus:ring-offset-0 cursor-pointer disabled:opacity-50"
              />
              <label
                htmlFor="location_is_default_pos"
                className="text-xs font-semibold text-white cursor-pointer select-none"
              >
                Jadikan Lokasi Kasir (Default POS)
              </label>
            </div>

            {isDefaultPos && (
              <div className="p-3 rounded-xl bg-indigo-500/10 border border-indigo-500/20 text-indigo-300 text-[11px] flex items-start gap-2">
                <Info className="w-4 h-4 shrink-0 text-indigo-400 mt-0.5" />
                <span>
                  Sistem hanya mengizinkan satu Lokasi Default POS. Menyimpan ini akan otomatis mencabut status default POS dari lokasi sebelumnya. Lokasi Default POS harus selalu berstatus Aktif.
                </span>
              </div>
            )}

            <div className="flex items-center gap-2.5">
              <input
                type="checkbox"
                id="location_is_active"
                checked={isActive}
                disabled={isDefaultPos}
                onChange={(e) => {
                  if (!isDefaultPos) {
                    setIsActive(e.target.checked);
                  }
                }}
                className="w-4 h-4 rounded bg-slate-950 border-slate-800 text-indigo-600 focus:ring-0 focus:ring-offset-0 cursor-pointer disabled:opacity-50"
              />
              <label
                htmlFor="location_is_active"
                className="text-xs font-medium text-slate-300 cursor-pointer select-none"
              >
                Status Aktif {isDefaultPos ? "(Terkunci untuk Default POS)" : ""}
              </label>
            </div>
          </div>

          <div className="flex items-center justify-end gap-3 pt-3 border-t border-slate-800">
            <button
              type="button"
              onClick={onClose}
              disabled={loading}
              className="px-4 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 text-slate-300 text-xs font-semibold transition cursor-pointer"
            >
              Batal
            </button>
            <button
              type="submit"
              disabled={loading}
              className="px-4 py-2 rounded-xl bg-indigo-600 hover:bg-indigo-500 disabled:opacity-50 text-white text-xs font-semibold flex items-center gap-2 transition cursor-pointer"
            >
              {loading && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
              {location ? "Simpan Perubahan" : "Simpan Lokasi"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
};
