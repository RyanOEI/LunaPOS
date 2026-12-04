import React from "react";
import { useQuery } from "@tanstack/react-query";
import {
  BarChart3,
  Boxes,
  CheckCircle2,
  CreditCard,
  Database,
  LayoutDashboard,
  Settings,
  ShieldCheck,
  ShoppingCart,
  Store,
  Users,
  Warehouse,
} from "lucide-react";
import { api } from "../../lib/tauri";
import { useAuthStore } from "../../stores/authStore";
import type { StoreSettings } from "../../types/auth";
import { Header } from "./Header";
import { Sidebar } from "./Sidebar";
import { UsersAndRbacScreen } from "../auth/UsersAndRbacScreen";
import { InventoryLayout } from "../inventory/InventoryLayout";
import { MasterDataLayout } from "../master/MasterDataLayout";
import { PosTerminal } from "../pos/PosTerminal";
import { ArApScreen } from "../ar_ap/ArApScreen";
import { ReportsLayout } from "../reports/ReportsLayout";
import { SettingsLayout } from "../settings/SettingsLayout";

export const MainLayout: React.FC = () => {
  const { session, currentProfile, activeTab, setActiveTab, hasPermission } =
    useAuthStore();

  const canReadSettings =
    hasPermission("settings.manage") || hasPermission("hardware.manage");
  const canReadPosConfig = hasPermission("pos.access");
  const canAccessInventory = [
    "inventory.view",
    "inventory.receipt",
    "inventory.issue",
    "inventory.adjust",
    "inventory.transfer",
  ].some(hasPermission);
  const canAccessMaster =
    hasPermission("master.view") || hasPermission("master.manage");
  const canAccessArAp =
    hasPermission("ar_ap.view") ||
    hasPermission("ar_ap.manage") ||
    hasPermission("ar_ap.pay");
  const canAccessUsersOrRbac =
    hasPermission("users.view") ||
    hasPermission("users.manage") ||
    hasPermission("rbac.view") ||
    hasPermission("rbac.manage");

  const { data: storeSettings } = useQuery<StoreSettings | null>({
    queryKey: ["store-settings"],
    queryFn: async () => {
      if (canReadSettings) return api.settingsGet();
      if (canReadPosConfig) return api.posGetStoreConfig();
      return null;
    },
    enabled: canReadSettings || canReadPosConfig,
    staleTime: 5 * 60_000,
  });

  return (
    <div className="min-h-screen bg-slate-950 text-slate-100 flex flex-col h-screen overflow-hidden">
      <Header />
      <div className="flex flex-1 overflow-hidden">
        <Sidebar />

        <main className="flex-1 overflow-y-auto p-8 bg-slate-950">
          {activeTab === "dashboard" && (
            <div className="max-w-6xl mx-auto space-y-8">
              {/* Welcome Header */}
              <div className="p-6 rounded-xl bg-slate-900 border border-slate-800 flex flex-col md:flex-row md:items-center justify-between gap-4">
                <div>
                  <h1 className="text-xl font-bold text-white tracking-tight">
                    Selamat Datang, {session?.full_name}
                  </h1>
                  <p className="text-xs text-slate-400 mt-1">
                    Pilih menu di bawah atau di panel kiri untuk memulai pekerjaan.
                  </p>
                </div>
                <div className="flex items-center gap-2">
                  <span className="px-3 py-1.5 rounded-lg bg-slate-800 text-slate-200 border border-slate-700 text-xs font-medium flex items-center gap-1.5">
                    <ShieldCheck className="w-4 h-4 text-indigo-400" />
                    Peran: {session?.role_name}
                  </span>
                </div>
              </div>

              {/* Status Grid */}
              <div className="grid grid-cols-1 md:grid-cols-3 gap-6">
                {/* Store Profile Card */}
                <div className="p-5 rounded-xl bg-slate-900 border border-slate-800 space-y-3">
                  <div className="flex items-center justify-between">
                    <span className="text-xs font-medium text-slate-400">
                      Identitas Toko
                    </span>
                    <div className="p-2 rounded-lg bg-slate-800 text-slate-400">
                      <Store className="w-4 h-4" />
                    </div>
                  </div>
                  <div>
                    <div className="text-base font-bold text-white">
                      {storeSettings?.store_name || "LunaPOS Store"}
                    </div>
                    <div className="text-xs text-slate-400 mt-1 truncate">
                      {storeSettings?.store_address || "Jl. Jenderal Sudirman No. 123, Jakarta"}
                    </div>
                    <div className="text-xs text-slate-500 mt-0.5">
                      Mata Uang: {storeSettings?.currency_code || "IDR"} • Harga sudah termasuk pajak
                    </div>
                  </div>
                </div>

                {/* Database Profile Card */}
                <div className="p-5 rounded-xl bg-slate-900 border border-slate-800 space-y-3">
                  <div className="flex items-center justify-between">
                    <span className="text-xs font-medium text-slate-400">
                      Koneksi Database
                    </span>
                    <div className="p-2 rounded-lg bg-slate-800 text-emerald-400">
                      <Database className="w-4 h-4" />
                    </div>
                  </div>
                  <div>
                    <div className="text-base font-bold text-white truncate">
                      {currentProfile?.profile_name || "PostgreSQL"}
                    </div>
                    <div className="text-xs text-slate-400 mt-1">
                      {currentProfile?.host}:{currentProfile?.port}
                    </div>
                    <div className="text-xs text-emerald-400 font-medium mt-0.5 flex items-center gap-1">
                      <CheckCircle2 className="w-3.5 h-3.5" />
                      Terhubung: {currentProfile?.database_name}
                    </div>
                  </div>
                </div>

                {/* Permissions Card */}
                <div className="p-5 rounded-xl bg-slate-900 border border-slate-800 space-y-3">
                  <div className="flex items-center justify-between">
                    <span className="text-xs font-medium text-slate-400">
                      Hak Akses Akun
                    </span>
                    <div className="p-2 rounded-lg bg-slate-800 text-indigo-400">
                      <ShieldCheck className="w-4 h-4" />
                    </div>
                  </div>
                  <div>
                    <div className="text-base font-bold text-white">
                      {session?.role_name || "-"}
                    </div>
                    <div className="text-xs text-slate-400 mt-1">
                      Login sebagai @{session?.username}
                    </div>
                    <div className="text-xs text-indigo-400 font-medium mt-0.5">
                      {session?.permissions.length || 0} Hak Akses Aktif
                    </div>
                  </div>
                </div>
              </div>

              {/* Quick Actions */}
              <div className="space-y-4">
                <h2 className="text-base font-semibold text-white">
                  Aksi Cepat
                </h2>
                <div className="grid grid-cols-2 md:grid-cols-4 gap-4">
                  {hasPermission("pos.access") && (
                    <button
                      onClick={() => setActiveTab("pos")}
                      className="p-4 rounded-xl bg-slate-900 hover:bg-slate-800/80 border border-slate-800 text-left transition space-y-2 group cursor-pointer"
                    >
                      <div className="p-2.5 rounded-lg bg-indigo-600/20 text-indigo-400 border border-indigo-500/20 w-fit group-hover:bg-indigo-600 group-hover:text-white transition">
                        <ShoppingCart className="w-5 h-5" />
                      </div>
                      <div className="font-semibold text-white text-sm">
                        Buka Kasir POS
                      </div>
                      <div className="text-xs text-slate-400">
                        Transaksi penjualan dan pembayaran kasir
                      </div>
                    </button>
                  )}

                  {canAccessInventory && (
                    <button
                      onClick={() => setActiveTab("inventory")}
                      className="p-4 rounded-xl bg-slate-900 hover:bg-slate-800/80 border border-slate-800 text-left transition space-y-2 group cursor-pointer"
                    >
                      <div className="p-2.5 rounded-lg bg-emerald-600/20 text-emerald-400 border border-emerald-500/20 w-fit group-hover:bg-emerald-600 group-hover:text-white transition">
                        <Warehouse className="w-5 h-5" />
                      </div>
                      <div className="font-semibold text-white text-sm">
                        Stok & Gudang
                      </div>
                      <div className="text-xs text-slate-400">
                        Monitoring stok dan pergerakan FIFO
                      </div>
                    </button>
                  )}

                  {canAccessMaster && (
                    <button
                      onClick={() => setActiveTab("master")}
                      className="p-4 rounded-xl bg-slate-900 hover:bg-slate-800/80 border border-slate-800 text-left transition space-y-2 group cursor-pointer"
                    >
                      <div className="p-2.5 rounded-lg bg-amber-600/20 text-amber-400 border border-amber-500/20 w-fit group-hover:bg-amber-600 group-hover:text-white transition">
                        <Boxes className="w-5 h-5" />
                      </div>
                      <div className="font-semibold text-white text-sm">
                        Master Data
                      </div>
                      <div className="text-xs text-slate-400">
                        Produk, satuan, kategori & lokasi
                      </div>
                    </button>
                  )}

                  {canAccessArAp && (
                    <button
                      onClick={() => setActiveTab("ar_ap")}
                      className="p-4 rounded-xl bg-slate-900 hover:bg-slate-800/80 border border-slate-800 text-left transition space-y-2 group cursor-pointer"
                    >
                      <div className="p-2.5 rounded-lg bg-purple-600/20 text-purple-400 border border-purple-500/20 w-fit group-hover:bg-purple-600 group-hover:text-white transition">
                        <CreditCard className="w-5 h-5" />
                      </div>
                      <div className="font-semibold text-white text-sm">
                        Hutang Piutang
                      </div>
                      <div className="text-xs text-slate-400">
                        Buku besar AR/AP & cicilan pelunasan
                      </div>
                    </button>
                  )}

                  {hasPermission("reports.view") && (
                    <button
                      onClick={() => setActiveTab("reports")}
                      className="p-4 rounded-xl bg-slate-900 hover:bg-slate-800/80 border border-slate-800 text-left transition space-y-2 group cursor-pointer"
                    >
                      <div className="p-2.5 rounded-lg bg-cyan-600/20 text-cyan-400 border border-cyan-500/20 w-fit group-hover:bg-cyan-600 group-hover:text-white transition">
                        <BarChart3 className="w-5 h-5" />
                      </div>
                      <div className="font-semibold text-white text-sm">
                        Laporan Bisnis
                      </div>
                      <div className="text-xs text-slate-400">
                        Penjualan, laba kotor, stok &amp; export Excel
                      </div>
                    </button>
                  )}

                  {canAccessUsersOrRbac && (
                    <button
                      onClick={() => setActiveTab("users")}
                      className="p-4 rounded-xl bg-slate-900 hover:bg-slate-800/80 border border-slate-800 text-left transition space-y-2 group cursor-pointer"
                    >
                      <div className="p-2.5 rounded-lg bg-rose-600/20 text-rose-400 border border-rose-500/20 w-fit group-hover:bg-rose-600 group-hover:text-white transition">
                        <Users className="w-5 h-5" />
                      </div>
                      <div className="font-semibold text-white text-sm">
                        Pengguna & RBAC
                      </div>
                      <div className="text-xs text-slate-400">
                        Atur pengguna, peran dan hak akses
                      </div>
                    </button>
                  )}

                  {hasPermission("settings.manage") && (
                    <button
                      onClick={() => setActiveTab("settings")}
                      className="p-4 rounded-xl bg-slate-900 hover:bg-slate-800/80 border border-slate-800 text-left transition space-y-2 group cursor-pointer"
                    >
                      <div className="p-2.5 rounded-lg bg-slate-700/40 text-slate-300 border border-slate-600/40 w-fit group-hover:bg-indigo-600 group-hover:text-white transition">
                        <Settings className="w-5 h-5" />
                      </div>
                      <div className="font-semibold text-white text-sm">
                        Pengaturan Toko
                      </div>
                      <div className="text-xs text-slate-400">
                        Profil toko &amp; konfigurasi hardware
                      </div>
                    </button>
                  )}
                </div>
              </div>

              {/* Active Permissions Matrix */}
              <div className="p-5 rounded-xl bg-slate-900 border border-slate-800 space-y-3">
                <div className="flex items-center justify-between">
                  <h3 className="text-sm font-semibold text-white">
                    Daftar Izin Sesi Anda
                  </h3>
                  <span className="text-xs text-slate-500">
                    Hak Akses Aktif
                  </span>
                </div>
                <div className="flex flex-wrap gap-2">
                  {session?.permissions.map((perm) => (
                    <span
                      key={perm}
                      className="px-2.5 py-1 rounded-md bg-slate-800 border border-slate-700 text-xs font-medium text-slate-300"
                    >
                      {perm}
                    </span>
                  ))}
                </div>
              </div>
            </div>
          )}

          {activeTab === "master" && <MasterDataLayout />}

          {activeTab === "inventory" && <InventoryLayout />}

          {activeTab === "pos" && <PosTerminal />}

          {activeTab === "ar_ap" && (
            <ArApScreen currencyCode={storeSettings?.currency_code || "IDR"} />
          )}

          {activeTab === "reports" && (
            <ReportsLayout
              key="reports"
              initialTab="sales"
              currencyCode={storeSettings?.currency_code || "IDR"}
            />
          )}

          {activeTab === "audit" && (
            <ReportsLayout
              key="audit"
              initialTab="audit_trail"
              currencyCode={storeSettings?.currency_code || "IDR"}
            />
          )}

          {activeTab === "settings" && (
            <SettingsLayout key="settings" initialTab="store" />
          )}

          {activeTab === "hardware" && (
            <SettingsLayout key="hardware" initialTab="hardware" />
          )}

          {activeTab === "users" && <UsersAndRbacScreen />}

          {![
            "dashboard",
            "master",
            "inventory",
            "pos",
            "ar_ap",
            "reports",
            "audit",
            "settings",
            "hardware",
            "users",
          ].includes(activeTab) && (
            <div className="max-w-4xl mx-auto p-12 text-center text-slate-400 space-y-4">
              <div className="inline-flex p-4 rounded-2xl bg-slate-900 border border-slate-800 text-indigo-400">
                <LayoutDashboard className="w-8 h-8" />
              </div>
              <h2 className="text-xl font-bold text-white">
                Halaman Tidak Ditemukan
              </h2>
              <p className="text-sm text-slate-500 max-w-md mx-auto">
                Tab navigasi &quot;{activeTab}&quot; tidak tersedia. Silakan kembali ke Dashboard utama.
              </p>
              <button
                onClick={() => setActiveTab("dashboard")}
                className="px-4 py-2 rounded-lg bg-indigo-600 hover:bg-indigo-500 text-white text-xs font-semibold transition cursor-pointer"
              >
                Kembali ke Dashboard
              </button>
            </div>
          )}
        </main>
      </div>
    </div>
  );
};
