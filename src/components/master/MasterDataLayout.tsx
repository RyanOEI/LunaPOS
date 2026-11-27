import React, { useState } from "react";
import {
  Boxes,
  Lock,
  Package,
  Scale,
  Tag,
  Warehouse,
} from "lucide-react";
import { useAuthStore } from "../../stores/authStore";
import { CategoryScreen } from "./categories/CategoryScreen";
import { LocationScreen } from "./locations/LocationScreen";
import { ProductScreen } from "./products/ProductScreen";
import { UnitScreen } from "./units/UnitScreen";

type MasterSubTab = "products" | "categories" | "units" | "locations";

interface TabItem {
  id: MasterSubTab;
  label: string;
  icon: React.ComponentType<{ className?: string }>;
  description: string;
}

const TABS: TabItem[] = [
  {
    id: "products",
    label: "Produk & Satuan",
    icon: Package,
    description: "Katalog produk dan rantai konversi satuan bertingkat",
  },
  {
    id: "categories",
    label: "Kategori",
    icon: Tag,
    description: "Pengelompokan barang dan klasifikasi produk",
  },
  {
    id: "units",
    label: "Satuan (UoM)",
    icon: Scale,
    description: "Daftar unit pengukuran standar (Pcs, Pack, Dus, Kg)",
  },
  {
    id: "locations",
    label: "Lokasi & POS",
    icon: Warehouse,
    description: "Gudang penyimpanan dan penentuan terminal kasir default",
  },
];

export const MasterDataLayout: React.FC = () => {
  const [activeSubTab, setActiveSubTab] = useState<MasterSubTab>("products");
  const { hasPermission } = useAuthStore();

  const canAccessMaster =
    hasPermission("master.view") || hasPermission("master.manage");

  if (!canAccessMaster) {
    return (
      <div className="max-w-md mx-auto p-12 text-center text-slate-400 space-y-4">
        <div className="inline-flex p-4 rounded-2xl bg-rose-500/10 border border-rose-500/20 text-rose-400">
          <Lock className="w-8 h-8" />
        </div>
        <h2 className="text-lg font-bold text-white">Akses Ditolak</h2>
        <p className="text-xs text-slate-500">
          Akun Anda tidak memiliki izin untuk mengakses modul Master Data (`master.view` atau `master.manage`). Silakan hubungi Super Admin untuk bantuan.
        </p>
      </div>
    );
  }

  const currentTabInfo = TABS.find((t) => t.id === activeSubTab);

  return (
    <div className="max-w-7xl mx-auto space-y-6">
      {/* Module Title Header */}
      <div className="flex flex-col md:flex-row md:items-center justify-between gap-4 pb-2 border-b border-slate-800/80">
        <div className="flex items-center gap-3">
          <div className="p-2.5 rounded-2xl bg-gradient-to-br from-indigo-600/30 to-slate-900 border border-indigo-500/30 text-indigo-400 shadow-md shadow-indigo-600/10">
            <Boxes className="w-6 h-6" />
          </div>
          <div>
            <h1 className="text-xl font-bold text-white tracking-tight">
              Master Data & Konversi Satuan
            </h1>
            <p className="text-xs text-slate-400 mt-0.5">
              {currentTabInfo?.description || "Manajemen data referensi dan katalog LunaPOS"}
            </p>
          </div>
        </div>

        {/* Sub-Navigation Pills */}
        <div className="flex items-center p-1 rounded-2xl bg-slate-900 border border-slate-800 self-start md:self-auto overflow-x-auto max-w-full">
          {TABS.map((tab) => {
            const Icon = tab.icon;
            const isActive = activeSubTab === tab.id;
            return (
              <button
                key={tab.id}
                onClick={() => setActiveSubTab(tab.id)}
                className={`flex items-center gap-2 px-3.5 py-1.5 rounded-xl text-xs font-semibold transition cursor-pointer whitespace-nowrap ${
                  isActive
                    ? "bg-indigo-600 text-white shadow-md shadow-indigo-600/20"
                    : "text-slate-400 hover:text-slate-200 hover:bg-slate-800/50"
                }`}
              >
                <Icon className={`w-3.5 h-3.5 ${isActive ? "text-white" : "text-slate-400"}`} />
                <span>{tab.label}</span>
              </button>
            );
          })}
        </div>
      </div>

      {/* Tab Content */}
      <div className="pt-2">
        {activeSubTab === "products" && <ProductScreen />}
        {activeSubTab === "categories" && <CategoryScreen />}
        {activeSubTab === "units" && <UnitScreen />}
        {activeSubTab === "locations" && <LocationScreen />}
      </div>
    </div>
  );
};
