import { api } from "../../lib/tauri";
import type { ReportExportType } from "../../types/reports";

const REPORT_FILE_PREFIX: Record<ReportExportType, string> = {
  SALES: "SalesReport",
  GROSS_PROFIT: "GrossProfitReport",
  INVENTORY_VALUATION: "InventoryValuationReport",
  STOCK_CARD: "StockCardReport",
  LOW_STOCK_EXPIRY: "LowStockExpiryReport",
  AGING_AR_AP: "AgingArApReport",
  AUDIT_TRAIL: "AuditTrailReport",
};

export async function downloadReportExcel(
  reportType: ReportExportType,
  filter: Record<string, unknown>
): Promise<string> {
  const bytes = await api.reportExportExcel(reportType, filter);
  const uint8 = new Uint8Array(bytes);
  const blob = new Blob([uint8], {
    type: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
  });
  const dateStamp = new Date().toISOString().slice(0, 10);
  const filename = `${REPORT_FILE_PREFIX[reportType]}_${dateStamp}.xlsx`;

  const url = URL.createObjectURL(blob);
  const link = document.createElement("a");
  link.href = url;
  link.download = filename;
  document.body.appendChild(link);
  link.click();
  document.body.removeChild(link);
  window.setTimeout(() => URL.revokeObjectURL(url), 1000);
  return filename;
}
