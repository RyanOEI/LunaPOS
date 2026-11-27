import React, { useState } from "react";
import { useQuery } from "@tanstack/react-query";
import {
  AlertTriangle,
  ArrowDownLeft,
  ArrowLeftRight,
  ArrowUpRight,
  Lock,
  Sliders,
  Warehouse,
} from "lucide-react";
import { api } from "../../lib/tauri";
import { useAuthStore } from "../../stores/authStore";
import type { LowStockAlertRow } from "../../types/inventory";
import { LowStockAlertsScreen } from "./LowStockAlertsScreen";
import type { AdjustmentHistoryEntry } from "./StockAdjustmentModal";
import { StockAdjustmentScreen } from "./StockAdjustmentScreen";
import type { IssueHistoryEntry } from "./StockIssueModal";
import { StockIssueScreen } from "./StockIssueScreen";
import { StockMonitoringScreen } from "./StockMonitoringScreen";
import type { ReceiptHistoryEntry } from "./StockReceiptModal";
import { StockReceiptScreen } from "./StockReceiptScreen";
import type { TransferHistoryEntry } from "./StockTransferModal";
import { StockTransferScreen } from "./StockTransferScreen";

type InventorySubTab =
  | "monitoring"
  | "receipts"
  | "issues"
  | "adjustments"
  | "transfers"
  | "alerts";

interface TabItem {
  id: InventorySubTab;
  label: string;
  icon: React.ComponentType<{ className?: string }>;
  description: string;
}

const TABS: TabItem[] = [
  {
    id: "monitoring",
    label: "Monitoring & Batch",
    icon: Warehouse,
    description:
      "Ringkasan stok per gudang & konversi multi-satuan per lot/batch FIFO",
  },
  {
    id: "receipts",
    label: "Penerimaan",
    icon: ArrowDownLeft,
    description:
      "Penerimaan barang dari supplier (Tunai / Tempo / DP / Non-Pembelian)",
  },
  {
    id: "issues",
    label: "Pengeluaran",
    icon: ArrowUpRight,
    description:
      "Pengeluaran stok non-POS untuk pemakaian internal, rusak, atau sampel via FIFO",
  },
  {
    id: "adjustments",
    label: "Penyesuaian",
    icon: Sliders,
    description:
      "Koreksi selisih fisik opname stok barang masuk (IN) atau keluar (OUT)",
  },
  {
    id: "transfers",
    label: "Transfer Lokasi",
    icon: ArrowLeftRight,
    description:
      "Mutasi persediaan antar gudang dengan preservasi tanggal terima & HPP FIFO",
  },
  {
    id: "alerts",
    label: "Peringatan Stok",
    icon: AlertTriangle,
    description:
      "Monitoring produk menipis di bawah stok minimum atau titik reorder",
  },
];

export const InventoryLayout: React.FC = () => {
  const [activeSubTab, setActiveSubTab] =
    useState<InventorySubTab>("monitoring");
  const { hasPermission } = useAuthStore();

  const [prefillReceiptProductId, setPrefillReceiptProductId] = useState<
    string | null
  >(null);
  const [receiptHistory, setReceiptHistory] = useState<ReceiptHistoryEntry[]>(
    []
  );
  const [issueHistory, setIssueHistory] = useState<IssueHistoryEntry[]>([]);
  const [adjustmentHistory, setAdjustmentHistory] = useState<
    AdjustmentHistoryEntry[]
  >([]);
  const [transferHistory, setTransferHistory] = useState<
    TransferHistoryEntry[]
  >([]);

  const canAccessInventory = [
    "inventory.view",
    "inventory.receipt",
    "inventory.issue",
    "inventory.adjust",
    "inventory.transfer",
  ].some(hasPermission);

  const { data: alerts = [] } = useQuery<LowStockAlertRow[]>({
    queryKey: ["inventory-alerts"],
    queryFn: () => api.inventoryLowStockAlerts(),
    enabled: canAccessInventory,
  });

  if (!canAccessInventory) {
    return (
      <div className="max-w-md mx-auto p-12 text-center text-slate-400 space-y-4">
        <div className="inline-flex p-4 rounded-2xl bg-rose-500/10 border border-rose-500/20 text-rose-400">
          <Lock className="w-8 h-8" />
        </div>
        <h2 className="text-lg font-bold text-white">Akses Ditolak</h2>
        <p className="text-xs text-slate-500">
          Akun Anda tidak memiliki izin untuk mengakses modul Inventory &amp; Gudang (`inventory.view`). Silakan hubungi Super Admin untuk bantuan.
        </p>
      </div>
    );
  }

  const currentTabInfo = TABS.find((t) => t.id === activeSubTab);

  const handleJumpToReceipt = (productId: string) => {
    setPrefillReceiptProductId(productId);
    setActiveSubTab("receipts");
  };

  return (
    <div className="max-w-7xl mx-auto space-y-6">
      {/* Module Header */}
      <div className="flex flex-col xl:flex-row xl:items-center justify-between gap-4 pb-3 border-b border-slate-800/80">
        <div className="flex items-center gap-3">
          <div className="p-2.5 rounded-2xl bg-gradient-to-br from-emerald-600/30 to-slate-900 border border-emerald-500/30 text-emerald-400 shadow-md shadow-emerald-600/10">
            <Warehouse className="w-6 h-6" />
          </div>
          <div>
            <h1 className="text-xl font-bold text-white tracking-tight">
              Gudang &amp; Persediaan FIFO
            </h1>
            <p className="text-xs text-slate-400 mt-0.5">
              {currentTabInfo?.description ||
                "Manajemen stok lot/batch FIFO dan transaksi gudang LunaPOS"}
            </p>
          </div>
        </div>

        {/* Sub-Navigation Pills */}
        <div className="flex items-center p-1 rounded-2xl bg-slate-900 border border-slate-800 self-start xl:self-auto overflow-x-auto max-w-full">
          {TABS.map((tab) => {
            const Icon = tab.icon;
            const isActive = activeSubTab === tab.id;
            const showAlertBadge = tab.id === "alerts" && alerts.length > 0;
            return (
              <button
                key={tab.id}
                onClick={() => setActiveSubTab(tab.id)}
                className={`flex items-center gap-1.5 px-3 py-1.5 rounded-xl text-xs font-semibold transition cursor-pointer whitespace-nowrap ${
                  isActive
                    ? "bg-indigo-600 text-white shadow-md shadow-indigo-600/20"
                    : "text-slate-400 hover:text-slate-200 hover:bg-slate-800/50"
                }`}
              >
                <Icon
                  className={`w-3.5 h-3.5 ${
                    isActive
                      ? "text-white"
                      : tab.id === "alerts" && alerts.length > 0
                      ? "text-amber-400"
                      : "text-slate-400"
                  }`}
                />
                <span>{tab.label}</span>
                {showAlertBadge && (
                  <span
                    className={`px-1.5 py-0.2 rounded-full text-[10px] font-bold ${
                      isActive
                        ? "bg-white/20 text-white"
                        : "bg-rose-500/20 text-rose-300 border border-rose-500/30"
                    }`}
                  >
                    {alerts.length}
                  </span>
                )}
              </button>
            );
          })}
        </div>
      </div>

      {/* Tab Content */}
      <div className="pt-1">
        {activeSubTab === "monitoring" && <StockMonitoringScreen />}
        {activeSubTab === "receipts" && (
          <StockReceiptScreen
            history={receiptHistory}
            onRecordReceipt={(entry) =>
              setReceiptHistory((prev) => [entry, ...prev])
            }
            prefillProductId={prefillReceiptProductId}
            onClearPrefill={() => setPrefillReceiptProductId(null)}
          />
        )}
        {activeSubTab === "issues" && (
          <StockIssueScreen
            history={issueHistory}
            onRecordIssue={(entry) =>
              setIssueHistory((prev) => [entry, ...prev])
            }
          />
        )}
        {activeSubTab === "adjustments" && (
          <StockAdjustmentScreen
            history={adjustmentHistory}
            onRecordAdjustment={(entry) =>
              setAdjustmentHistory((prev) => [entry, ...prev])
            }
          />
        )}
        {activeSubTab === "transfers" && (
          <StockTransferScreen
            history={transferHistory}
            onRecordTransfer={(entry) =>
              setTransferHistory((prev) => [entry, ...prev])
            }
          />
        )}
        {activeSubTab === "alerts" && (
          <LowStockAlertsScreen
            onCreateReceiptForProduct={handleJumpToReceipt}
          />
        )}
      </div>
    </div>
  );
};
