import React from "react";
import {
  BarChart3,
  Boxes,
  CreditCard,
  FileText,
  LayoutDashboard,
  Printer,
  Settings,
  ShoppingCart,
  Users,
  Warehouse,
} from "lucide-react";
import { useAuthStore } from "../../stores/authStore";

interface NavItem {
  id: string;
  label: string;
  icon: React.ComponentType<{ className?: string }>;
  permission: string | string[] | null;
}

const navItems: NavItem[] = [
  {
    id: "dashboard",
    label: "Dashboard",
    icon: LayoutDashboard,
    permission: null,
  },
  {
    id: "pos",
    label: "Kasir POS",
    icon: ShoppingCart,
    permission: "pos.access",
  },
  {
    id: "master",
    label: "Master Data",
    icon: Boxes,
    permission: ["master.view", "master.manage"],
  },
  {
    id: "inventory",
    label: "Inventory & Stok",
    icon: Warehouse,
    permission: [
      "inventory.view",
      "inventory.receipt",
      "inventory.issue",
      "inventory.adjust",
      "inventory.transfer",
    ],
  },
  {
    id: "ar_ap",
    label: "Hutang & Piutang",
    icon: CreditCard,
    permission: ["ar_ap.view", "ar_ap.manage", "ar_ap.pay"],
  },
  {
    id: "reports",
    label: "Laporan Bisnis",
    icon: BarChart3,
    permission: "reports.view",
  },
  {
    id: "settings",
    label: "Pengaturan Toko",
    icon: Settings,
    permission: "settings.manage",
  },
  {
    id: "hardware",
    label: "Hardware & Printer",
    icon: Printer,
    permission: "hardware.manage",
  },
  {
    id: "users",
    label: "Pengguna & RBAC",
    icon: Users,
    permission: ["users.view", "users.manage", "rbac.view", "rbac.manage"],
  },
  {
    id: "audit",
    label: "Audit Trail",
    icon: FileText,
    permission: "audit.view",
  },
];

export const Sidebar: React.FC = () => {
  const { activeTab, setActiveTab, hasPermission } = useAuthStore();

  const visibleNav = navItems.filter((item) => {
    if (item.permission === null) return true;
    if (Array.isArray(item.permission)) {
      return item.permission.some((code) => hasPermission(code));
    }
    return hasPermission(item.permission);
  });

  return (
    <aside className="w-64 bg-slate-900 border-r border-slate-800 flex flex-col shrink-0">
      <div className="p-4 border-b border-slate-800/80">
        <span className="text-[11px] font-semibold text-slate-400 uppercase tracking-wider">
          Menu Navigasi
        </span>
      </div>

      <nav className="flex-1 p-3 space-y-1 overflow-y-auto">
        {visibleNav.map((item) => {
          const Icon = item.icon;
          const isActive = activeTab === item.id;

          return (
            <button
              key={item.id}
              onClick={() => setActiveTab(item.id)}
              className={`w-full flex items-center gap-3 px-3.5 py-2.5 rounded-xl text-xs font-medium transition cursor-pointer ${
                isActive
                  ? "bg-indigo-600 text-white shadow-md shadow-indigo-950/40"
                  : "text-slate-400 hover:text-slate-100 hover:bg-slate-800/60"
              }`}
            >
              <Icon className="w-4 h-4 shrink-0" />
              <span className="truncate">{item.label}</span>
            </button>
          );
        })}
      </nav>

      <div className="p-3 border-t border-slate-800/80 text-center">
        <span className="text-[10px] text-slate-500">LunaPOS v0.1.0 • Tauri v2</span>
      </div>
    </aside>
  );
};
