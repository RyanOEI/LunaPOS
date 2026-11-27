import React, { useState } from "react";
import { AlertCircle, CheckCircle2, Loader2, Store, X } from "lucide-react";
import { api } from "../../../lib/tauri";
import type { StorageLocation } from "../../../types/master";

interface SetDefaultPosModalProps {
  isOpen: boolean;
  location: StorageLocation | null;
  onClose: () => void;
  onSuccess: () => void;
}

export const SetDefaultPosModal: React.FC<SetDefaultPosModalProps> = ({
  isOpen,
  location,
  onClose,
  onSuccess,
}) => {
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  if (!isOpen || !location) return null;

  const handleConfirm = async () => {
    setLoading(true);
    setError(null);
    try {
      await api.locationSetDefaultPos(location.id);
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
          <div className="flex items-center gap-2 text-indigo-400">
            <Store className="w-5 h-5" />
            <h3 className="text-base font-bold text-white">Tetapkan Lokasi Kasir (Default POS)</h3>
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
            <div className="p-3 rounded-xl bg-rose-500/10 border border-rose-500/20 text-rose-400 text-xs flex items-center gap-2">
              <AlertCircle className="w-4 h-4 shrink-0" />
              <span>{error}</span>
            </div>
          )}

          <p className="text-sm text-slate-300 leading-relaxed">
            Apakah Anda yakin ingin menetapkan lokasi{" "}
            <span className="font-bold text-white">"{location.name}"</span> sebagai lokasi kasir default?
          </p>

          <div className="p-3.5 rounded-xl bg-indigo-500/10 border border-indigo-500/20 text-indigo-300 text-xs space-y-1.5">
            <div className="font-semibold flex items-center gap-1.5 text-indigo-200">
              <CheckCircle2 className="w-4 h-4 text-indigo-400" />
              Dampak Perubahan Lokasi POS:
            </div>
            <p className="text-[11px] text-slate-400 leading-normal">
              Seluruh transaksi kasir POS shift-free dan pengurangan stok FIFO penjualan selanjutnya akan diarahkan ke lokasi ini.
            </p>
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
              type="button"
              onClick={handleConfirm}
              disabled={loading}
              className="px-4 py-2 rounded-xl bg-indigo-600 hover:bg-indigo-500 disabled:opacity-50 text-white text-xs font-semibold flex items-center gap-2 transition cursor-pointer"
            >
              {loading && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
              Tetapkan Default POS
            </button>
          </div>
        </div>
      </div>
    </div>
  );
};
