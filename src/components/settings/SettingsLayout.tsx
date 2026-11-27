import React, { useMemo, useState } from "react";
import { Loader2, Printer, Settings, Store } from "lucide-react";
import { useQuery } from "@tanstack/react-query";
import { api } from "../../lib/tauri";
import { useAuthStore } from "../../stores/authStore";
import { HardwareConfigForm } from "./HardwareConfigForm";
import { StoreProfileForm } from "./StoreProfileForm";

type SettingsTabId = "store" | "hardware";

export const SettingsLayout: React.FC<{
  initialTab?: SettingsTabId;
}> = ({ initialTab = "store" }) => {
  const { hasPermission } = useAuthStore();
  const canStore = hasPermission("settings.manage");
  const canHardware = hasPermission("hardware.manage");

  const defaultTab = useMemo<SettingsTabId>(() => {
    if (initialTab === "hardware" && canHardware) return "hardware";
    if (initialTab === "store" && canStore) return "store";
    return canHardware ? "hardware" : "store";
  }, [canHardware, canStore, initialTab]);

  const [activeTab, setActiveTab] = useState<SettingsTabId>(defaultTab);

  const settingsQuery = useQuery({
    queryKey: ["store-settings"],
    queryFn: () => api.settingsGet(),
    enabled: canStore || canHardware,
  });

  if (!canStore && !canHardware) {
    return (
      <div className="max-w-xl mx-auto p-10 rounded-2xl bg-slate-900 border border-slate-800 text-center text-slate-400">
        Anda tidak memiliki izin (`settings.manage` atau `hardware.manage`) untuk mengakses pengaturan.
      </div>
    );
  }

  return (
    <div className="max-w-6xl mx-auto space-y-6">
      <div className="flex flex-col md:flex-row md:items-center justify-between gap-4">
        <div className="flex items-center gap-3">
          <div className="p-3 rounded-2xl bg-gradient-to-br from-slate-700 to-indigo-700 text-white shadow-lg">
            <Settings className="w-6 h-6" />
          </div>
          <div>
            <h1 className="text-xl font-bold text-white tracking-tight">
              Pengaturan Toko & Perangkat POS
            </h1>
            <p className="text-xs text-slate-400 mt-0.5">
              Konfigurasi identitas toko, PPN, template struk, thermal printer, cash drawer, dan scanner.
            </p>
          </div>
        </div>
      </div>

      {/* Tabs */}
      <div className="flex items-center gap-2">
        {canStore && (
          <button
            type="button"
            onClick={() => setActiveTab("store")}
            className={`px-4 py-2 rounded-xl text-xs font-semibold border flex items-center gap-2 transition cursor-pointer ${
              activeTab === "store"
                ? "bg-indigo-600 text-white border-indigo-500"
                : "bg-slate-900 text-slate-400 border-slate-800 hover:text-white"
            }`}
          >
            <Store className="w-4 h-4" />
            Profil Toko & Pajak
          </button>
        )}
        {canHardware && (
          <button
            type="button"
            onClick={() => setActiveTab("hardware")}
            className={`px-4 py-2 rounded-xl text-xs font-semibold border flex items-center gap-2 transition cursor-pointer ${
              activeTab === "hardware"
                ? "bg-indigo-600 text-white border-indigo-500"
                : "bg-slate-900 text-slate-400 border-slate-800 hover:text-white"
            }`}
          >
            <Printer className="w-4 h-4" />
            Hardware & Perangkat POS
          </button>
        )}
      </div>

      {settingsQuery.isLoading ? (
        <div className="p-12 rounded-2xl bg-slate-900 border border-slate-800 flex items-center justify-center gap-3 text-slate-400 text-sm">
          <Loader2 className="w-5 h-5 animate-spin text-indigo-400" />
          Memuat pengaturan toko...
        </div>
      ) : settingsQuery.error || !settingsQuery.data ? (
        <div className="p-6 rounded-2xl bg-rose-950/40 border border-rose-800/60 text-xs text-rose-300">
          Gagal memuat pengaturan: {String(settingsQuery.error ?? "Data kosong")}
        </div>
      ) : activeTab === "store" && canStore ? (
        <StoreProfileForm settings={settingsQuery.data} />
      ) : (
        <HardwareConfigForm settings={settingsQuery.data} />
      )}
    </div>
  );
};
