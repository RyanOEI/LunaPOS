import type { DecimalValue } from "../../types/reports";

export function toNum(val: DecimalValue | null | undefined): number {
  if (val === null || val === undefined || val === "") return 0;
  const n = typeof val === "number" ? val : Number(val);
  return Number.isFinite(n) ? n : 0;
}

const idrTwoDecFormatter = new Intl.NumberFormat("id-ID", {
  minimumFractionDigits: 2,
  maximumFractionDigits: 2,
});

const qtyFormatter = new Intl.NumberFormat("id-ID", {
  minimumFractionDigits: 0,
  maximumFractionDigits: 4,
});

export function formatCurrencyIdr(
  val: DecimalValue | null | undefined,
  currencyCode = "IDR"
): string {
  const num = toNum(val);
  const formatted = idrTwoDecFormatter.format(Math.abs(num));
  const prefix = currencyCode.toUpperCase() === "IDR" ? "Rp " : `${currencyCode.toUpperCase()} `;
  return num < 0 ? `-${prefix}${formatted}` : `${prefix}${formatted}`;
}

export function formatQty(val: DecimalValue | null | undefined): string {
  return qtyFormatter.format(toNum(val));
}

export function formatPercent(val: DecimalValue | null | undefined): string {
  return `${idrTwoDecFormatter.format(toNum(val))}%`;
}

export function formatDateTimeId(iso: string | null | undefined): string {
  if (!iso) return "-";
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  return d.toLocaleString("id-ID", {
    day: "2-digit",
    month: "short",
    year: "numeric",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function formatDateId(dateStr: string | null | undefined): string {
  if (!dateStr) return "-";
  const d = new Date(dateStr.includes("T") ? dateStr : `${dateStr}T00:00:00`);
  if (Number.isNaN(d.getTime())) return dateStr;
  return d.toLocaleDateString("id-ID", {
    day: "2-digit",
    month: "short",
    year: "numeric",
  });
}

export function startOfDayIso(dateStr: string): string | null {
  if (!dateStr) return null;
  const d = new Date(`${dateStr}T00:00:00`);
  return Number.isNaN(d.getTime()) ? null : d.toISOString();
}

export function endOfDayIso(dateStr: string): string | null {
  if (!dateStr) return null;
  const d = new Date(`${dateStr}T23:59:59.999`);
  return Number.isNaN(d.getTime()) ? null : d.toISOString();
}

export function toLocalDateInput(d: Date): string {
  const yyyy = d.getFullYear();
  const mm = String(d.getMonth() + 1).padStart(2, "0");
  const dd = String(d.getDate()).padStart(2, "0");
  return `${yyyy}-${mm}-${dd}`;
}

export function getPresetDates(
  preset: "today" | "7d" | "month" | "last_month" | "all"
): { start: string; end: string } {
  const now = new Date();
  const today = toLocalDateInput(now);
  switch (preset) {
    case "today":
      return { start: today, end: today };
    case "7d": {
      const s = new Date(now);
      s.setDate(s.getDate() - 6);
      return { start: toLocalDateInput(s), end: today };
    }
    case "month": {
      const s = new Date(now.getFullYear(), now.getMonth(), 1);
      return { start: toLocalDateInput(s), end: today };
    }
    case "last_month": {
      const s = new Date(now.getFullYear(), now.getMonth() - 1, 1);
      const e = new Date(now.getFullYear(), now.getMonth(), 0);
      return { start: toLocalDateInput(s), end: toLocalDateInput(e) };
    }
    case "all":
      return { start: "", end: "" };
  }
}
