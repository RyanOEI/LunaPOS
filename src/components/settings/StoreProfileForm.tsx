import React, { useEffect, useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import { CheckCircle2, Receipt, Save, Store } from "lucide-react";
import { api } from "../../lib/tauri";
import type { StoreSettings } from "../../types/auth";

export const StoreProfileForm: React.FC<{
  settings: StoreSettings;
}> = ({ settings }) => {
  const queryClient = useQueryClient();

  const [storeName, setStoreName] = useState(settings.store_name);
  const [storeAddress, setStoreAddress] = useState(settings.store_address ?? "");
  const [storePhone, setStorePhone] = useState(settings.store_phone ?? "");
  const [taxRate, setTaxRate] = useState(String(settings.tax_rate_percent ?? "11"));
  const [currencyCode, setCurrencyCode] = useState(settings.currency_code || "IDR");
  const [receiptHeader, setReceiptHeader] = useState(settings.receipt_header ?? "");
  const [receiptFooter, setReceiptFooter] = useState(settings.receipt_footer ?? "");
  const [feedback, setFeedback] = useState<{
    type: "ok" | "err";
    text: string;
  } | null>(null);

  useEffect(() => {
    setStoreName(settings.store_name);
    setStoreAddress(settings.store_address ?? "");
    setStorePhone(settings.store_phone ?? "");
    setTaxRate(String(settings.tax_rate_percent ?? "11"));
    setCurrencyCode(settings.currency_code || "IDR");
    setReceiptHeader(settings.receipt_header ?? "");
    setReceiptFooter(settings.receipt_footer ?? "");
  }, [settings]);

  const saveMutation = useMutation({
    mutationFn: async () => {
      const trimmedName = storeName.trim();
      if (!trimmedName) {
        throw new Error("Nama toko wajib diisi.");
      }
      if (trimmedName.length > 150) {
        throw new Error("Nama toko maksimal 150 karakter.");
      }
      const parsedTax = Number(taxRate);
      if (!Number.isFinite(parsedTax) || parsedTax < 0 || parsedTax > 100) {
        throw new Error("Tarif pajak (PPN) harus di antara 0% dan 100%.");
      }
      const trimmedCur = currencyCode.trim().toUpperCase();
      if (!trimmedCur || trimmedCur.length > 10) {
        throw new Error("Kode mata uang harus 1 hingga 10 karakter.");
      }

      return api.settingsUpdate({
        store_name: trimmedName,
        store_address: storeAddress.trim() || null,
        store_phone: storePhone.trim() || null,
        tax_rate_percent: parsedTax.toFixed(2),
        currency_code: trimmedCur,
        receipt_header: receiptHeader.trim() || null,
        receipt_footer: receiptFooter.trim() || null,
        default_printer_config: settings.default_printer_config ?? null,
      });
    },
    onSuccess: () => {
      setFeedback({
        type: "ok",
        text: "Pengaturan profil toko & tarif pajak berhasil disimpan.",
      });
      void queryClient.invalidateQueries({ queryKey: ["store-settings"] });
      void queryClient.invalidateQueries({ queryKey: ["pos-store-config"] });
    },
    onError: (err) => {
      setFeedback({
        type: "err",
        text: err instanceof Error ? err.message : String(err),
      });
    },
  });

  const taxNum = Number.isFinite(Number(taxRate)) ? Number(taxRate) : 0;
  const sampleSub = 100000;
  const sampleTax = Math.round((sampleSub * taxNum) / 100);
  const sampleTotal = sampleSub + sampleTax;

  return (
    <div className="grid grid-cols-1 lg:grid-cols-3 gap-6">
      {/* Left: Form */}
      <form
        onSubmit={(e) => {
          e.preventDefault();
          setFeedback(null);
          saveMutation.mutate();
        }}
        className="lg:col-span-2 p-6 rounded-2xl bg-slate-900 border border-slate-800 space-y-5"
      >
        <div className="flex items-center gap-2.5 pb-3 border-b border-slate-800">
          <Store className="w-5 h-5 text-indigo-400" />
          <h2 className="text-base font-bold text-white">
            Profil Toko, Pajak & Template Struk
          </h2>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          <div className="md:col-span-2">
            <label className="block text-xs font-semibold text-slate-300 mb-1.5">
              Nama Toko *
            </label>
            <input
              type="text"
              maxLength={150}
              required
              value={storeName}
              onChange={(e) => setStoreName(e.target.value)}
              className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-sm text-white focus:outline-none focus:border-indigo-500"
            />
          </div>

          <div>
            <label className="block text-xs font-semibold text-slate-300 mb-1.5">
              Telepon Toko
            </label>
            <input
              type="text"
              maxLength={50}
              value={storePhone}
              onChange={(e) => setStorePhone(e.target.value)}
              placeholder="021-5551234"
              className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-sm text-white focus:outline-none focus:border-indigo-500"
            />
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="block text-xs font-semibold text-slate-300 mb-1.5">
                Tarif PPN (%) *
              </label>
              <input
                type="number"
                min={0}
                max={100}
                step="0.01"
                required
                value={taxRate}
                onChange={(e) => setTaxRate(e.target.value)}
                className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-sm font-mono text-white focus:outline-none focus:border-indigo-500"
              />
            </div>
            <div>
              <label className="block text-xs font-semibold text-slate-300 mb-1.5">
                Mata Uang *
              </label>
              <select
                value={currencyCode}
                onChange={(e) => setCurrencyCode(e.target.value)}
                className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-sm font-mono text-white focus:outline-none focus:border-indigo-500"
              >
                <option value="IDR">IDR (Rp)</option>
                <option value="USD">USD ($)</option>
                <option value="SGD">SGD (S$)</option>
                <option value="MYR">MYR (RM)</option>
              </select>
            </div>
          </div>

          <div className="md:col-span-2">
            <label className="block text-xs font-semibold text-slate-300 mb-1.5">
              Alamat Toko
            </label>
            <textarea
              rows={2}
              value={storeAddress}
              onChange={(e) => setStoreAddress(e.target.value)}
              placeholder="Jl. Jenderal Sudirman No. 123, Jakarta"
              className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-sm text-white focus:outline-none focus:border-indigo-500"
            />
          </div>

          <div>
            <label className="block text-xs font-semibold text-slate-300 mb-1.5">
              Header Struk (Tambahan)
            </label>
            <textarea
              rows={3}
              value={receiptHeader}
              onChange={(e) => setReceiptHeader(e.target.value)}
              placeholder="Selamat Datang di Toko Kami"
              className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-xs text-white focus:outline-none focus:border-indigo-500"
            />
          </div>

          <div>
            <label className="block text-xs font-semibold text-slate-300 mb-1.5">
              Footer Struk
            </label>
            <textarea
              rows={3}
              value={receiptFooter}
              onChange={(e) => setReceiptFooter(e.target.value)}
              placeholder="Terima kasih atas kunjungan Anda!"
              className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-xs text-white focus:outline-none focus:border-indigo-500"
            />
          </div>
        </div>

        {feedback && (
          <div
            className={`px-4 py-2.5 rounded-xl border text-xs font-medium flex items-center gap-2 ${
              feedback.type === "ok"
                ? "bg-emerald-950/50 border-emerald-700/60 text-emerald-300"
                : "bg-rose-950/50 border-rose-700/60 text-rose-300"
            }`}
          >
            {feedback.type === "ok" && <CheckCircle2 className="w-4 h-4" />}
            {feedback.text}
          </div>
        )}

        <div className="flex justify-end pt-2">
          <button
            type="submit"
            disabled={saveMutation.isPending}
            className="px-5 py-2.5 rounded-xl bg-indigo-600 hover:bg-indigo-500 disabled:opacity-50 text-white text-xs font-semibold flex items-center gap-2 transition cursor-pointer shadow-lg shadow-indigo-950/60"
          >
            <Save className="w-4 h-4" />
            {saveMutation.isPending ? "Menyimpan..." : "Simpan Pengaturan Toko"}
          </button>
        </div>
      </form>

      {/* Right: Live Thermal Receipt Preview */}
      <div className="p-5 rounded-2xl bg-slate-900 border border-slate-800 space-y-4 h-fit">
        <div className="flex items-center gap-2 text-xs font-bold uppercase tracking-wider text-slate-400">
          <Receipt className="w-4 h-4 text-indigo-400" />
          Pratinjau Struk Thermal
        </div>

        <div className="p-4 rounded-xl bg-slate-100 text-slate-900 font-mono text-[11px] leading-relaxed shadow-inner">
          <div className="text-center font-bold uppercase">
            {storeName.trim() || "LUNAPOS STORE"}
          </div>
          {storeAddress.trim() && (
            <div className="text-center text-[10px] text-slate-700 whitespace-pre-line">
              {storeAddress.trim()}
            </div>
          )}
          {storePhone.trim() && (
            <div className="text-center text-[10px] text-slate-700">
              Telp: {storePhone.trim()}
            </div>
          )}
          {receiptHeader.trim() && (
            <div className="text-center text-[10px] text-slate-700 mt-1 whitespace-pre-line">
              {receiptHeader.trim()}
            </div>
          )}
          <div className="my-2 border-t border-dashed border-slate-400" />
          <div className="flex justify-between">
            <span>No:</span>
            <span>INV-20261125-001</span>
          </div>
          <div className="flex justify-between">
            <span>Kasir:</span>
            <span>Administrator</span>
          </div>
          <div className="my-2 border-t border-dashed border-slate-400" />
          <div>Kopi Susu 500ml</div>
          <div className="flex justify-between pl-2">
            <span>2 Pcs x 50.000</span>
            <span>100.000</span>
          </div>
          <div className="my-2 border-t border-dashed border-slate-400" />
          <div className="flex justify-between">
            <span>Subtotal</span>
            <span>100.000</span>
          </div>
          <div className="flex justify-between">
            <span>PPN ({taxNum}%)</span>
            <span>{sampleTax.toLocaleString("id-ID")}</span>
          </div>
          <div className="flex justify-between font-bold text-xs mt-1 pt-1 border-t border-slate-400">
            <span>TOTAL</span>
            <span>
              {currencyCode.toUpperCase() === "IDR" ? "Rp " : `${currencyCode} `}
              {sampleTotal.toLocaleString("id-ID")}
            </span>
          </div>
          <div className="my-2 border-t border-dashed border-slate-400" />
          <div className="text-center text-[10px] text-slate-700 whitespace-pre-line">
            {receiptFooter.trim() || "Terima Kasih Atas Kunjungan Anda"}
          </div>
        </div>
      </div>
    </div>
  );
};
