import React, { useMemo } from "react";
import {
  AlertCircle,
  CheckCircle2,
  Lock,
  Plus,
  Trash2,
} from "lucide-react";
import type { ProductUnitInput, Unit } from "../../../types/master";

interface UnitConversionBuilderProps {
  baseUnitId: string;
  availableUnits: Unit[];
  units: ProductUnitInput[];
  onChange: (units: ProductUnitInput[], isValid: boolean, error: string | null) => void;
}

interface GraphValidationResult {
  isValid: boolean;
  error: string | null;
  factorsToBase: Record<string, number>;
}

export function validateConversionGraph(
  baseUnitId: string,
  units: ProductUnitInput[],
  availableUnits: Unit[]
): GraphValidationResult {
  const unitsById = new Map<string, Unit>();
  for (const u of availableUnits) {
    unitsById.set(u.id, u);
  }
  const baseUnit = unitsById.get(baseUnitId);

  if (!baseUnitId) {
    return { isValid: false, error: "Satuan dasar belum dipilih", factorsToBase: {} };
  }

  if (units.length === 0) {
    return { isValid: false, error: "Minimal harus memiliki satuan dasar", factorsToBase: {} };
  }

  // Must have exactly one base unit row
  const baseRows = units.filter((u) => u.is_base_unit);
  if (baseRows.length !== 1) {
    return { isValid: false, error: "Harus ada tepat satu satuan dasar", factorsToBase: {} };
  }
  const baseRow = baseRows[0];
  if (!baseRow || baseRow.from_unit_id !== baseUnitId || baseRow.to_unit_id !== baseUnitId) {
    return { isValid: false, error: "Baris satuan dasar harus mengarah ke dirinya sendiri", factorsToBase: {} };
  }

  // Check for duplicate from_unit_id
  const seenFrom = new Set<string>();
  for (const u of units) {
    if (!u.from_unit_id) {
      return { isValid: false, error: "Pilih satuan asal pada setiap baris", factorsToBase: {} };
    }
    if (seenFrom.has(u.from_unit_id)) {
      const name = unitsById.get(u.from_unit_id)?.name || u.from_unit_id;
      return { isValid: false, error: `Satuan "${name}" didefinisikan lebih dari satu kali`, factorsToBase: {} };
    }
    seenFrom.add(u.from_unit_id);
  }

  // Build directed graph: from_unit_id -> (to_unit_id, factor)
  const graph = new Map<string, { to: string; factor: number }>();
  for (const u of units) {
    if (!u.is_base_unit) {
      if (!u.to_unit_id) {
        return { isValid: false, error: "Pilih satuan target konversi pada setiap baris", factorsToBase: {} };
      }
      if (u.from_unit_id === u.to_unit_id) {
        return { isValid: false, error: "Satuan non-dasar tidak boleh mengonversi ke dirinya sendiri", factorsToBase: {} };
      }
      const factorNum = Number(u.conversion_factor);
      if (!Number.isFinite(factorNum) || factorNum <= 0) {
        return { isValid: false, error: "Faktor konversi harus berupa angka lebih besar dari 0", factorsToBase: {} };
      }
      const roundedFactor = Math.round(factorNum * 10000) / 10000;
      if (roundedFactor <= 0 || roundedFactor > 99_999_999_999_999.9999) {
        return { isValid: false, error: "Faktor konversi di luar batas presisi (0.0001 - 99.999.999.999.999,9999)", factorsToBase: {} };
      }
      graph.set(u.from_unit_id, { to: u.to_unit_id, factor: roundedFactor });
    }
  }

  // Traverse each unit to baseUnitId
  const factorsToBase: Record<string, number> = {
    [baseUnitId]: 1,
  };

  for (const u of units) {
    if (u.is_base_unit) continue;

    let current = u.from_unit_id;
    let factorAcc = 1;
    const visited = new Set<string>();
    visited.add(current);

    while (current !== baseUnitId) {
      const edge = graph.get(current);
      if (!edge) {
        const fromName = unitsById.get(u.from_unit_id)?.symbol || u.from_unit_id;
        const baseName = baseUnit?.symbol || "Dasar";
        return {
          isValid: false,
          error: `Satuan "${fromName}" belum terhubung ke Satuan Dasar (${baseName})`,
          factorsToBase: {},
        };
      }

      if (visited.has(edge.to)) {
        const nodeName = unitsById.get(edge.to)?.symbol || edge.to;
        return {
          isValid: false,
          error: `Siklus / loop konversi terdeteksi pada satuan "${nodeName}"`,
          factorsToBase: {},
        };
      }

      visited.add(edge.to);
      factorAcc *= edge.factor;
      current = edge.to;
    }

    const roundedTotal = Math.round(factorAcc * 10000) / 10000;
    if (!Number.isFinite(roundedTotal) || roundedTotal <= 0 || roundedTotal > 99_999_999_999_999.9999) {
      return {
        isValid: false,
        error: "Hasil konversi ke satuan dasar di luar batas presisi NUMERIC(18,4)",
        factorsToBase: {},
      };
    }

    factorsToBase[u.from_unit_id] = roundedTotal;
  }

  return { isValid: true, error: null, factorsToBase };
}

export const UnitConversionBuilder: React.FC<UnitConversionBuilderProps> = ({
  baseUnitId,
  availableUnits,
  units,
  onChange,
}) => {
  const unitsById = useMemo(() => {
    const map = new Map<string, Unit>();
    for (const u of availableUnits) {
      map.set(u.id, u);
    }
    return map;
  }, [availableUnits]);

  const baseUnit = unitsById.get(baseUnitId);

  // Pure Client-side DAG traversal engine
  const validation: GraphValidationResult = useMemo(
    () => validateConversionGraph(baseUnitId, units, availableUnits),
    [baseUnitId, units, availableUnits]
  );

  // Handle row changes
  const handleRowChange = (index: number, updated: Partial<ProductUnitInput>) => {
    const next = units.map((u, i) => (i === index ? { ...u, ...updated } : u));
    const nextValidation = validateConversionGraph(baseUnitId, next, availableUnits);
    onChange(next, nextValidation.isValid, nextValidation.error);
  };

  const handleAddRow = () => {
    // Find first unit not yet used in from_unit_id
    const usedFromIds = new Set(units.map((u) => u.from_unit_id));
    const nextUnit = availableUnits.find((u) => !usedFromIds.has(u.id));

    if (!nextUnit) return;

    const newRow: ProductUnitInput = {
      id: null,
      from_unit_id: nextUnit.id,
      to_unit_id: baseUnitId,
      conversion_factor: 10,
      barcode: "",
      selling_price: 0,
      is_base_unit: false,
    };

    const next = [...units, newRow];
    const nextValidation = validateConversionGraph(baseUnitId, next, availableUnits);
    onChange(next, nextValidation.isValid, nextValidation.error);
  };

  const handleRemoveRow = (index: number) => {
    if (units[index]?.is_base_unit) return; // Cannot delete base unit
    const next = units.filter((_, i) => i !== index);
    const nextValidation = validateConversionGraph(baseUnitId, next, availableUnits);
    onChange(next, nextValidation.isValid, nextValidation.error);
  };

  const usedFromUnitIds = useMemo(
    () => new Set(units.map((u) => u.from_unit_id)),
    [units]
  );

  return (
    <div className="space-y-4">
      <div className="flex items-center justify-between">
        <div>
          <h4 className="text-sm font-bold text-white flex items-center gap-2">
            Rantai Konversi Satuan & Harga Jual
          </h4>
          <p className="text-xs text-slate-400 mt-0.5">
            Tentukan harga jual dan barcode untuk masing-masing satuan bertingkat (misal Dus → Pack → Pcs).
          </p>
        </div>

        <button
          type="button"
          onClick={handleAddRow}
          disabled={usedFromUnitIds.size >= availableUnits.length}
          className="px-3 py-1.5 rounded-xl bg-slate-800 hover:bg-slate-700 disabled:opacity-40 text-slate-200 text-xs font-semibold flex items-center gap-1.5 transition cursor-pointer"
        >
          <Plus className="w-3.5 h-3.5" />
          Tambah Satuan
        </button>
      </div>

      {/* Validation Status Banner */}
      {validation.isValid ? (
        <div className="p-3 rounded-xl bg-emerald-500/10 border border-emerald-500/20 text-emerald-300 text-xs flex items-center gap-2">
          <CheckCircle2 className="w-4 h-4 shrink-0 text-emerald-400" />
          <span>
            Rantai konversi valid. Seluruh satuan terhubung ke satuan dasar (
            <span className="font-bold text-white">{baseUnit?.symbol || "Dasar"}</span>).
          </span>
        </div>
      ) : (
        <div className="p-3 rounded-xl bg-rose-500/10 border border-rose-500/20 text-rose-300 text-xs flex items-center gap-2">
          <AlertCircle className="w-4 h-4 shrink-0 text-rose-400" />
          <span>{validation.error || "Rantai konversi belum valid"}</span>
        </div>
      )}

      {/* Conversion Rows */}
      <div className="space-y-3">
        {units.map((row, index) => {
          const fromUnit = unitsById.get(row.from_unit_id);
          const factorToBase = validation.factorsToBase[row.from_unit_id];

          return (
            <div
              key={index}
              className={`p-4 rounded-xl border transition ${
                row.is_base_unit
                  ? "bg-slate-900/90 border-indigo-500/30 shadow-sm shadow-indigo-500/5"
                  : "bg-slate-950/80 border-slate-800 hover:border-slate-750"
              }`}
            >
              <div className="grid grid-cols-1 md:grid-cols-12 gap-3 items-center">
                {/* 1. From Unit */}
                <div className="md:col-span-3 space-y-1">
                  <div className="flex items-center justify-between">
                    <label className="text-[11px] font-semibold text-slate-400">
                      {row.is_base_unit ? "Satuan Dasar (Terkunci)" : "Satuan"}
                    </label>
                    {row.is_base_unit && (
                      <span className="inline-flex items-center gap-1 text-[10px] text-indigo-400 font-bold">
                        <Lock className="w-3 h-3" />
                        Base
                      </span>
                    )}
                  </div>
                  {row.is_base_unit ? (
                    <div className="px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white text-xs font-semibold">
                      {fromUnit ? `${fromUnit.name} (${fromUnit.symbol})` : "Satuan Dasar"}
                    </div>
                  ) : (
                    <select
                      value={row.from_unit_id}
                      onChange={(e) =>
                        handleRowChange(index, { from_unit_id: e.target.value })
                      }
                      className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500 cursor-pointer"
                    >
                      {availableUnits.map((u) => {
                        // Allow current selection or units not already selected elsewhere
                        const disabled =
                          usedFromUnitIds.has(u.id) && u.id !== row.from_unit_id;
                        return (
                          <option
                            key={u.id}
                            value={u.id}
                            disabled={disabled}
                            className="bg-slate-900 text-white"
                          >
                            {u.name} ({u.symbol}) {disabled ? "• Terpilih" : ""}
                          </option>
                        );
                      })}
                    </select>
                  )}
                </div>

                {/* 2. Conversion Formula */}
                <div className="md:col-span-3 space-y-1">
                  <label className="text-[11px] font-semibold text-slate-400">
                    {row.is_base_unit ? "Faktor Pengali" : "Isi Per Satuan"}
                  </label>
                  {row.is_base_unit ? (
                    <div className="px-3 py-2 rounded-xl bg-slate-900/60 border border-slate-800 text-slate-400 text-xs">
                      1 {fromUnit?.symbol || "Pcs"} = 1 Satuan Dasar
                    </div>
                  ) : (
                    <div className="flex items-center gap-2">
                      <span className="text-xs text-slate-400 font-semibold">=</span>
                      <input
                        type="number"
                        min="0.0001"
                        step="any"
                        value={row.conversion_factor}
                        onChange={(e) =>
                          handleRowChange(index, {
                            conversion_factor: parseFloat(e.target.value) || 0,
                          })
                        }
                        className="w-20 px-2.5 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white text-xs font-bold text-center focus:outline-none focus:border-indigo-500"
                      />
                      <select
                        value={row.to_unit_id}
                        onChange={(e) =>
                          handleRowChange(index, { to_unit_id: e.target.value })
                        }
                        className="flex-1 px-2.5 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white text-xs focus:outline-none focus:border-indigo-500 cursor-pointer"
                      >
                        {availableUnits.map((u) => (
                          <option key={u.id} value={u.id} className="bg-slate-900 text-white">
                            {u.symbol}
                          </option>
                        ))}
                      </select>
                    </div>
                  )}
                </div>

                {/* 3. Barcode */}
                <div className="md:col-span-3 space-y-1">
                  <label className="text-[11px] font-semibold text-slate-400">
                    Barcode (Scan / Ketik)
                  </label>
                  <input
                    type="text"
                    value={row.barcode || ""}
                    onChange={(e) =>
                      handleRowChange(index, { barcode: e.target.value })
                    }
                    placeholder="Contoh: 89912345601"
                    className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white placeholder-slate-500 text-xs font-mono focus:outline-none focus:border-indigo-500"
                  />
                </div>

                {/* 4. Selling Price */}
                <div className="md:col-span-2 space-y-1">
                  <label className="text-[11px] font-semibold text-slate-400">
                    Harga Jual (Rp)
                  </label>
                  <input
                    type="number"
                    min="0"
                    step="100"
                    value={row.selling_price}
                    onChange={(e) =>
                      handleRowChange(index, {
                        selling_price: parseFloat(e.target.value) || 0,
                      })
                    }
                    placeholder="0"
                    className="w-full px-3 py-2 rounded-xl bg-slate-900 border border-slate-800 text-white font-bold text-xs focus:outline-none focus:border-indigo-500"
                  />
                </div>

                {/* 5. Delete Action */}
                <div className="md:col-span-1 flex items-end justify-center pt-5">
                  {!row.is_base_unit && (
                    <button
                      type="button"
                      onClick={() => handleRemoveRow(index)}
                      title="Hapus Satuan"
                      className="p-2 rounded-xl bg-slate-900 hover:bg-rose-950/60 border border-slate-800 hover:border-rose-500/30 text-slate-400 hover:text-rose-400 transition cursor-pointer"
                    >
                      <Trash2 className="w-4 h-4" />
                    </button>
                  )}
                </div>
              </div>

              {/* Computed Live Badge */}
              {!row.is_base_unit && factorToBase !== undefined && (
                <div className="mt-2.5 pt-2 border-t border-slate-800/60 flex items-center gap-2">
                  <span className="text-[10px] text-slate-400 font-medium">
                    Hasil kalkulasi otomatis:
                  </span>
                  <span className="px-2 py-0.5 rounded-md bg-indigo-500/10 border border-indigo-500/20 text-indigo-300 text-[10px] font-bold font-mono">
                    1 {fromUnit?.symbol} = {factorToBase} {baseUnit?.symbol}
                  </span>
                </div>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
};
