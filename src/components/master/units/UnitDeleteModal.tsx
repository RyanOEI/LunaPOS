import React, { useState } from "react";
import { AlertTriangle, Loader2, X } from "lucide-react";
import { api } from "../../../lib/tauri";
import type { Unit } from "../../../types/master";

interface UnitDeleteModalProps {
  isOpen: boolean;
  unit: Unit | null;
  onClose: () => void;
  onSuccess: () => void;
}

export const UnitDeleteModal: React.FC<UnitDeleteModalProps> = ({
  isOpen,
  unit,
  onClose,
  onSuccess,
}) => {
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  if (!isOpen || !unit) return null;

  const handleDelete = async () => {
    setLoading(true);
    setError(null);
    try {
      await api.unitDelete(unit.id);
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
          <div className="flex items-center gap-2 text-rose-400">
            <AlertTriangle className="w-5 h-5" />
            <h3 className="text-base font-bold text-white">Hapus Satuan Ukuran</h3>
          </div>
          <button
            onClick={onClose}
            className="text-slate-400 hover:text-white p-1 rounded-lg hover:bg-slate-800 transition cursor-pointer"
          >
            <X className="w-5 h-5" />
          </button>
        </div>

        <div className="p-6 space-y-4">
          {error && (
            <div className="p-3 rounded-xl bg-rose-500/10 border border-rose-500/20 text-rose-400 text-xs">
              {error}
            </div>
          )}

          <p className="text-sm text-slate-300 leading-relaxed">
            Apakah Anda yakin ingin menghapus satuan{" "}
            <span className="font-bold text-white">
              "{unit.name}" ({unit.symbol})
            </span>
            ?
          </p>
          <p className="text-xs text-slate-500">
            Satuan yang sedang digunakan sebagai satuan dasar, batas stok, atau konversi produk tidak dapat dihapus.
          </p>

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
              type="button"
              onClick={handleDelete}
              disabled={loading}
              className="px-4 py-2 rounded-xl bg-rose-600 hover:bg-rose-500 disabled:opacity-50 text-white text-xs font-semibold flex items-center gap-2 transition cursor-pointer"
            >
              {loading && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
              Hapus Satuan
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};
