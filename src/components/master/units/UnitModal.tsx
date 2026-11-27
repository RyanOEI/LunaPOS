import React, { useEffect, useState } from "react";
import { AlertCircle, Loader2, X } from "lucide-react";
import { api } from "../../../lib/tauri";
import type { MeasurementType, Unit, UnitInput } from "../../../types/master";

interface UnitModalProps {
  isOpen: boolean;
  unit: Unit | null;
  onClose: () => void;
  onSuccess: () => void;
}

const MEASUREMENT_TYPES: { value: MeasurementType; label: string }[] = [
  { value: "COUNT", label: "Jumlah / Buah (COUNT)" },
  { value: "WEIGHT", label: "Berat / Massa (WEIGHT)" },
  { value: "VOLUME", label: "Volume / Cairan (VOLUME)" },
  { value: "LENGTH", label: "Panjang / Dimensi (LENGTH)" },
  { value: "AREA", label: "Luas (AREA)" },
  { value: "PACKAGING", label: "Kemasan / Dus / Pack (PACKAGING)" },
  { value: "OTHER", label: "Lainnya (OTHER)" },
];

export const UnitModal: React.FC<UnitModalProps> = ({
  isOpen,
  unit,
  onClose,
  onSuccess,
}) => {
  const [name, setName] = useState("");
  const [symbol, setSymbol] = useState("");
  const [measurementType, setMeasurementType] = useState<MeasurementType>("COUNT");
  const [isActive, setIsActive] = useState(true);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (unit) {
      setName(unit.name);
      setSymbol(unit.symbol);
      setMeasurementType(unit.measurement_type);
      setIsActive(unit.is_active);
    } else {
      setName("");
      setSymbol("");
      setMeasurementType("COUNT");
      setIsActive(true);
    }
    setError(null);
  }, [unit, isOpen]);

  if (!isOpen) return null;

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!name.trim()) {
      setError("Nama satuan wajib diisi");
      return;
    }
    if (!symbol.trim()) {
      setError("Simbol satuan wajib diisi");
      return;
    }

    setLoading(true);
    setError(null);

    const payload: UnitInput = {
      name: name.trim(),
      symbol: symbol.trim(),
      measurement_type: measurementType,
      is_active: isActive,
    };

    try {
      if (unit) {
        await api.unitUpdate(unit.id, payload);
      } else {
        await api.unitCreate(payload);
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
            {unit ? "Edit Satuan Ukuran" : "Tambah Satuan Baru"}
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
              Nama Satuan <span className="text-rose-400">*</span>
            </label>
            <input
              type="text"
              value={name}
              onChange={(e) => setName(e.target.value)}
              placeholder="Contoh: Pieces / Dus / Kilogram"
              maxLength={80}
              className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-white placeholder-slate-500 text-sm focus:outline-none focus:border-indigo-500 transition"
              autoFocus
            />
          </div>

          <div className="space-y-1.5">
            <label className="text-xs font-semibold text-slate-300">
              Simbol Singkat <span className="text-rose-400">*</span>
            </label>
            <input
              type="text"
              value={symbol}
              onChange={(e) => setSymbol(e.target.value)}
              placeholder="Contoh: Pcs, Dus, Kg, Pack"
              maxLength={20}
              className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-white placeholder-slate-500 text-sm focus:outline-none focus:border-indigo-500 transition uppercase"
            />
          </div>

          <div className="space-y-1.5">
            <label className="text-xs font-semibold text-slate-300">
              Tipe Pengukuran <span className="text-rose-400">*</span>
            </label>
            <select
              value={measurementType}
              onChange={(e) => setMeasurementType(e.target.value as MeasurementType)}
              className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-white text-sm focus:outline-none focus:border-indigo-500 transition cursor-pointer"
            >
              {MEASUREMENT_TYPES.map((t) => (
                <option key={t.value} value={t.value} className="bg-slate-900 text-white">
                  {t.label}
                </option>
              ))}
            </select>
          </div>

          <div className="flex items-center gap-2.5 pt-1">
            <input
              type="checkbox"
              id="unit_is_active"
              checked={isActive}
              onChange={(e) => setIsActive(e.target.checked)}
              className="w-4 h-4 rounded bg-slate-950 border-slate-800 text-indigo-600 focus:ring-0 focus:ring-offset-0 cursor-pointer"
            />
            <label
              htmlFor="unit_is_active"
              className="text-xs font-medium text-slate-300 cursor-pointer select-none"
            >
              Status Aktif
            </label>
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
              {unit ? "Simpan Perubahan" : "Simpan Satuan"}
            </button>
          </div>
        </form>
      </div>
    </div>
  );
};
