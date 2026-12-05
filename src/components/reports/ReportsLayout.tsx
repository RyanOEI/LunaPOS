import React, { useMemo, useState } from "react";
import {
  AlertTriangle,
  BarChart3,
  ClipboardList,
  Clock,
  FileClock,
  PackageCheck,
  ShoppingBag,
  TrendingUp,
} from "lucide-react";
import { useMutation, useQuery } from "@tanstack/react-query";
import { api } from "../../lib/tauri";
import { useAuthStore } from "../../stores/authStore";
import type { ReportExportType } from "../../types/reports";
import { downloadReportExcel } from "./excelDownload";
import { endOfDayIso, getPresetDates, startOfDayIso } from "./formatters";
import {
  ReportFilterBar,
  type ReportFilterState,
  type ReportTabId,
} from "./ReportFilterBar";
import { AgingArApTab } from "./tabs/AgingArApTab";
import { AuditTrailTab } from "./tabs/AuditTrailTab";
import { GrossProfitTab } from "./tabs/GrossProfitTab";
import { InventoryValuationTab } from "./tabs/InventoryValuationTab";
import { LowStockExpiryTab } from "./tabs/LowStockExpiryTab";
import { SalesReportTab } from "./tabs/SalesReportTab";
import { StockCardTab } from "./tabs/StockCardTab";

const REPORT_TABS: {
  id: ReportTabId;
  label: string;
  desc: string;
  icon: React.ComponentType<{ className?: string }>;
  permission: "reports.view" | "audit.view";
}[] = [
  {
    id: "sales",
    label: "Penjualan",
    desc: "Agregasi omzet, faktur, produk, kategori, kasir & metode pembayaran.",
    icon: ShoppingBag,
    permission: "reports.view",
  },
  {
    id: "gross_profit",
    label: "Laba Rugi Kotor",
    desc: "Perbandingan penjualan bersih vs HPP FIFO aktual dan margin kotor.",
    icon: TrendingUp,
    permission: "reports.view",
  },
  {
    id: "inventory_valuation",
    label: "Valuasi Stok",
    desc: "Nilai persediaan aktif (qty sisa × harga pokok) per batch, lokasi & kategori.",
    icon: PackageCheck,
    permission: "reports.view",
  },
  {
    id: "stock_card",
    label: "Kartu Stok",
    desc: "Mutasi perpetual (masuk, keluar & saldo berjalan) per produk.",
    icon: ClipboardList,
    permission: "reports.view",
  },
  {
    id: "low_stock_expiry",
    label: "Stok Menipis & Exp",
    desc: "Peringatan batas stok minimum / reorder point dan batch mendekati kadaluarsa.",
    icon: AlertTriangle,
    permission: "reports.view",
  },
  {
    id: "aging_ar_ap",
    label: "Umur AR/AP",
    desc: "Analisis umur piutang/hutang (Current, 1-30, 31-60, 61-90, >90) & riwayat bayar.",
    icon: Clock,
    permission: "reports.view",
  },
  {
    id: "audit_trail",
    label: "Audit Trail",
    desc: "Log aktivitas & perubahan data sistem lengkap dengan JSON Diff.",
    icon: FileClock,
    permission: "audit.view",
  },
];

export const ReportsLayout: React.FC<{
  initialTab?: ReportTabId;
  currencyCode?: string;
}> = ({ initialTab = "sales", currencyCode = "IDR" }) => {
  const { hasPermission } = useAuthStore();

  const visibleTabs = useMemo(
    () => REPORT_TABS.filter((t) => hasPermission(t.permission)),
    [hasPermission]
  );

  const defaultTab = useMemo<ReportTabId>(() => {
    if (visibleTabs.some((t) => t.id === initialTab)) return initialTab;
    return visibleTabs[0]?.id ?? "sales";
  }, [initialTab, visibleTabs]);

  const [activeTab, setActiveTab] = useState<ReportTabId>(defaultTab);
  const [exportMsg, setExportMsg] = useState<{
    type: "ok" | "err";
    text: string;
  } | null>(null);

  const initialDates = useMemo(() => getPresetDates("month"), []);
  const [filterState, setFilterState] = useState<ReportFilterState>({
    startDate: initialDates.start,
    endDate: initialDates.end,
    locationId: "",
    categoryId: "",
    cashierId: "",
    userId: "",
    paymentMethod: "ALL",
    status: "COMPLETED",
    productId: "",
    expiryDays: 30,
    alertLevel: "ALL",
    ledgerType: "ALL",
    agingBucket: "ALL",
    includePaid: false,
    auditAction: "ALL",
    auditEntity: "ALL",
    search: "",
  });

  const patchFilter = (patch: Partial<ReportFilterState>) => {
    setFilterState((prev) => ({ ...prev, ...patch }));
  };

  const optionsQuery = useQuery({
    queryKey: ["report-filter-options"],
    queryFn: () => api.reportFilterOptions(),
    staleTime: 5 * 60_000,
    enabled: visibleTabs.length > 0,
  });

  const commonReportFilter = useMemo(
    () => ({
      start_date: startOfDayIso(filterState.startDate),
      end_date: endOfDayIso(filterState.endDate),
      location_id: filterState.locationId || null,
      category_id: filterState.categoryId || null,
      cashier_id: filterState.cashierId || null,
      payment_method:
        filterState.paymentMethod !== "ALL" ? filterState.paymentMethod : null,
      status: filterState.status || null,
      search: filterState.search.trim() || null,
    }),
    [filterState]
  );

  const grossProfitFilter = useMemo(
    () => ({
      start_date: startOfDayIso(filterState.startDate),
      end_date: endOfDayIso(filterState.endDate),
      location_id: filterState.locationId || null,
      category_id: filterState.categoryId || null,
      cashier_id: filterState.cashierId || null,
      search: filterState.search.trim() || null,
    }),
    [
      filterState.cashierId,
      filterState.categoryId,
      filterState.endDate,
      filterState.locationId,
      filterState.search,
      filterState.startDate,
    ]
  );

  const salesQuery = useQuery({
    queryKey: ["report", "sales", commonReportFilter],
    queryFn: () => api.reportSales(commonReportFilter),
    enabled: activeTab === "sales" && hasPermission("reports.view"),
  });

  const gpQuery = useQuery({
    queryKey: ["report", "gross-profit", grossProfitFilter],
    queryFn: () => api.reportGrossProfit(grossProfitFilter),
    enabled: activeTab === "gross_profit" && hasPermission("reports.view"),
  });

  const valuationFilter = useMemo(
    () => ({
      location_id: filterState.locationId || null,
      category_id: filterState.categoryId || null,
      search: filterState.search.trim() || null,
    }),
    [filterState.categoryId, filterState.locationId, filterState.search]
  );

  const valuationQuery = useQuery({
    queryKey: ["report", "inventory-valuation", valuationFilter],
    queryFn: () => api.reportInventoryValuation(valuationFilter),
    enabled: activeTab === "inventory_valuation" && hasPermission("reports.view"),
  });

  const stockCardFilter = useMemo(
    () => ({
      product_id: filterState.productId,
      location_id: filterState.locationId || null,
      start_date: startOfDayIso(filterState.startDate),
      end_date: endOfDayIso(filterState.endDate),
    }),
    [
      filterState.endDate,
      filterState.locationId,
      filterState.productId,
      filterState.startDate,
    ]
  );

  const stockCardQuery = useQuery({
    queryKey: ["report", "stock-card", stockCardFilter],
    queryFn: () => api.reportStockCard(stockCardFilter),
    enabled:
      activeTab === "stock_card" &&
      Boolean(filterState.productId) &&
      hasPermission("reports.view"),
  });

  const lowStockFilter = useMemo(
    () => ({
      location_id: filterState.locationId || null,
      category_id: filterState.categoryId || null,
      expiry_days: filterState.expiryDays,
      include_expired: true,
      alert_level:
        filterState.alertLevel !== "ALL" ? filterState.alertLevel : null,
    }),
    [
      filterState.alertLevel,
      filterState.categoryId,
      filterState.expiryDays,
      filterState.locationId,
    ]
  );

  const lowStockQuery = useQuery({
    queryKey: ["report", "low-stock-expiry", lowStockFilter],
    queryFn: () => api.reportLowStockExpiry(lowStockFilter),
    enabled: activeTab === "low_stock_expiry" && hasPermission("reports.view"),
  });

  const agingFilter = useMemo(
    () => ({
      ledger_type:
        filterState.ledgerType !== "ALL" ? filterState.ledgerType : null,
      aging_bucket:
        filterState.agingBucket !== "ALL" ? filterState.agingBucket : null,
      include_paid: filterState.includePaid,
      search: filterState.search.trim() || null,
    }),
    [
      filterState.agingBucket,
      filterState.includePaid,
      filterState.ledgerType,
      filterState.search,
    ]
  );

  const agingQuery = useQuery({
    queryKey: ["report", "aging-ar-ap", agingFilter],
    queryFn: () => api.reportAgingArAp(agingFilter),
    enabled: activeTab === "aging_ar_ap" && hasPermission("reports.view"),
  });

  const auditFilter = useMemo(
    () => ({
      start_date: startOfDayIso(filterState.startDate),
      end_date: endOfDayIso(filterState.endDate),
      user_id: filterState.userId || null,
      action:
        filterState.auditAction !== "ALL" ? filterState.auditAction : null,
      entity_name:
        filterState.auditEntity !== "ALL" ? filterState.auditEntity : null,
      search: filterState.search.trim() || null,
      limit: 200,
      offset: 0,
    }),
    [
      filterState.auditAction,
      filterState.auditEntity,
      filterState.endDate,
      filterState.search,
      filterState.startDate,
      filterState.userId,
    ]
  );

  const auditQuery = useQuery({
    queryKey: ["report", "audit-trail", auditFilter],
    queryFn: () => api.reportAuditTrail(auditFilter),
    enabled: activeTab === "audit_trail" && hasPermission("audit.view"),
  });

  const exportMutation = useMutation({
    mutationFn: async () => {
      const map: Record<
        ReportTabId,
        { type: ReportExportType; filter: Record<string, unknown> }
      > = {
        sales: { type: "SALES", filter: commonReportFilter },
        gross_profit: { type: "GROSS_PROFIT", filter: grossProfitFilter },
        inventory_valuation: {
          type: "INVENTORY_VALUATION",
          filter: valuationFilter,
        },
        stock_card: { type: "STOCK_CARD", filter: stockCardFilter },
        low_stock_expiry: {
          type: "LOW_STOCK_EXPIRY",
          filter: lowStockFilter,
        },
        aging_ar_ap: { type: "AGING_AR_AP", filter: agingFilter },
        audit_trail: { type: "AUDIT_TRAIL", filter: auditFilter },
      };
      const target = map[activeTab];
      return downloadReportExcel(target.type, target.filter);
    },
    onSuccess: (savedPath) => {
      if (!savedPath) {
        setExportMsg(null);
        return;
      }
      setExportMsg({
        type: "ok",
        text: `File Excel berhasil disimpan ke: ${savedPath}`,
      });
    },
    onError: (err) => {
      setExportMsg({
        type: "err",
        text: `Gagal export Excel: ${String(err)}`,
      });
    },
  });

  const handleRefresh = () => {
    setExportMsg(null);
    switch (activeTab) {
      case "sales":
        void salesQuery.refetch();
        break;
      case "gross_profit":
        void gpQuery.refetch();
        break;
      case "inventory_valuation":
        void valuationQuery.refetch();
        break;
      case "stock_card":
        void stockCardQuery.refetch();
        break;
      case "low_stock_expiry":
        void lowStockQuery.refetch();
        break;
      case "aging_ar_ap":
        void agingQuery.refetch();
        break;
      case "audit_trail":
        void auditQuery.refetch();
        break;
    }
  };

  if (visibleTabs.length === 0) {
    return (
      <div className="max-w-xl mx-auto p-10 rounded-2xl bg-slate-900 border border-slate-800 text-center text-slate-400">
        Anda tidak memiliki izin (REPORTS atau AUDIT) untuk mengakses modul laporan.
      </div>
    );
  }

  const activeMeta =
    REPORT_TABS.find((t) => t.id === activeTab) ?? visibleTabs[0];

  const activeError =
    activeTab === "sales"
      ? salesQuery.error
      : activeTab === "gross_profit"
      ? gpQuery.error
      : activeTab === "inventory_valuation"
      ? valuationQuery.error
      : activeTab === "stock_card"
      ? stockCardQuery.error
      : activeTab === "low_stock_expiry"
      ? lowStockQuery.error
      : activeTab === "aging_ar_ap"
      ? agingQuery.error
      : auditQuery.error;

  return (
    <div className="max-w-7xl mx-auto space-y-6">
      {/* Header */}
      <div className="flex flex-col md:flex-row md:items-center justify-between gap-4">
        <div className="flex items-center gap-3">
          <div className="p-2.5 rounded-xl bg-slate-800 border border-slate-700 text-indigo-400">
            <BarChart3 className="w-6 h-6" />
          </div>
          <div>
            <h1 className="text-xl font-bold text-white tracking-tight">
              Laporan Bisnis & Analitik
            </h1>
            <p className="text-xs text-slate-400 mt-0.5">{activeMeta.desc}</p>
          </div>
        </div>
      </div>

      {/* 7-Tab Switcher */}
      <div className="flex items-center gap-2 overflow-x-auto pb-1">
        {visibleTabs.map((tab) => {
          const Icon = tab.icon;
          const active = tab.id === activeTab;
          return (
            <button
              key={tab.id}
              type="button"
              onClick={() => {
                setExportMsg(null);
                setActiveTab(tab.id);
              }}
              className={`px-3.5 py-2 rounded-xl text-xs font-semibold border whitespace-nowrap flex items-center gap-2 transition cursor-pointer ${
                active
                  ? "bg-indigo-600 text-white border-indigo-500"
                  : "bg-slate-900 text-slate-400 border-slate-800 hover:text-white hover:bg-slate-800/70"
              }`}
            >
              <Icon className="w-4 h-4" />
              {tab.label}
            </button>
          );
        })}
      </div>

      {/* Filter Bar */}
      <ReportFilterBar
        activeTab={activeTab}
        state={filterState}
        onChange={patchFilter}
        options={optionsQuery.data}
        onRefresh={handleRefresh}
        onExportExcel={() => exportMutation.mutate()}
        isExporting={exportMutation.isPending}
        exportDisabled={
          (activeTab === "stock_card" && !filterState.productId) ||
          (activeTab === "audit_trail"
            ? !hasPermission("audit.view")
            : !hasPermission("reports.export"))
        }
      />

      {exportMsg && (
        <div
          className={`px-4 py-2.5 rounded-xl border text-xs font-medium ${
            exportMsg.type === "ok"
              ? "bg-emerald-950/50 border-emerald-700/60 text-emerald-300"
              : "bg-rose-950/50 border-rose-700/60 text-rose-300"
          }`}
        >
          {exportMsg.text}
        </div>
      )}

      {activeError && (
        <div className="px-4 py-3 rounded-xl bg-rose-950/40 border border-rose-800/60 text-xs text-rose-300">
          Gagal memuat laporan: {String(activeError)}
        </div>
      )}

      {/* Tab Content */}
      {activeTab === "sales" && (
        <SalesReportTab
          data={salesQuery.data}
          isLoading={salesQuery.isLoading}
          currencyCode={currencyCode}
          activePaymentMethod={filterState.paymentMethod}
        />
      )}
      {activeTab === "gross_profit" && (
        <GrossProfitTab
          data={gpQuery.data}
          isLoading={gpQuery.isLoading}
          currencyCode={currencyCode}
        />
      )}
      {activeTab === "inventory_valuation" && (
        <InventoryValuationTab
          data={valuationQuery.data}
          isLoading={valuationQuery.isLoading}
          currencyCode={currencyCode}
        />
      )}
      {activeTab === "stock_card" && (
        <StockCardTab
          productSelected={Boolean(filterState.productId)}
          data={stockCardQuery.data}
          isLoading={stockCardQuery.isLoading}
          currencyCode={currencyCode}
        />
      )}
      {activeTab === "low_stock_expiry" && (
        <LowStockExpiryTab
          data={lowStockQuery.data}
          isLoading={lowStockQuery.isLoading}
          currencyCode={currencyCode}
        />
      )}
      {activeTab === "aging_ar_ap" && (
        <AgingArApTab
          data={agingQuery.data}
          isLoading={agingQuery.isLoading}
          currencyCode={currencyCode}
        />
      )}
      {activeTab === "audit_trail" && (
        <AuditTrailTab
          data={auditQuery.data}
          isLoading={auditQuery.isLoading}
        />
      )}
    </div>
  );
};
