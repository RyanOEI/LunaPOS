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

interface BrowserFileSystemWritable {
  write: (data: Blob) => Promise<void>;
  close: () => Promise<void>;
}

interface BrowserSaveFileHandle {
  name?: string;
  createWritable: () => Promise<BrowserFileSystemWritable>;
}

type BrowserWithSavePicker = Window & {
  __TAURI_INTERNALS__?: unknown;
  showSaveFilePicker?: (options?: {
    suggestedName?: string;
    types?: Array<{
      description?: string;
      accept: Record<string, string[]>;
    }>;
  }) => Promise<BrowserSaveFileHandle>;
};

export async function downloadReportExcel(
  reportType: ReportExportType,
  filter: Record<string, unknown>
): Promise<string | null> {
  const dateStamp = new Date().toISOString().slice(0, 10);
  const filename = `${REPORT_FILE_PREFIX[reportType]}_${dateStamp}.xlsx`;
  const win = typeof window !== "undefined" ? (window as BrowserWithSavePicker) : undefined;

  if (win?.__TAURI_INTERNALS__) {
    return api.reportExportExcelSaveAs(reportType, filter, filename);
  }

  const bytes = await api.reportExportExcel(reportType, filter);
  const uint8 = new Uint8Array(bytes);
  const blob = new Blob([uint8], {
    type: "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
  });

  if (win?.showSaveFilePicker) {
    try {
      const handle = await win.showSaveFilePicker({
        suggestedName: filename,
        types: [
          {
            description: "Excel Workbook",
            accept: {
              "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet": [
                ".xlsx",
              ],
            },
          },
        ],
      });
      const writable = await handle.createWritable();
      await writable.write(blob);
      await writable.close();
      return handle.name || filename;
    } catch (err: unknown) {
      if (err instanceof DOMException && err.name === "AbortError") {
        return null;
      }
      throw err;
    }
  }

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
