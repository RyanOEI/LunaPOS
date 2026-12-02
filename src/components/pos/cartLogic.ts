import {
  addQty,
  calcPercentAmount,
  compareQty,
  mulQty,
  roundMoney,
} from "./money.ts";

export interface CartStockLine {
  product_id: string;
  qty_input: number;
  factor_to_base: number;
}

export type LineDiscountMode = "RP" | "PCT";

export interface NormalizedLineDiscount {
  discount_mode: LineDiscountMode;
  discount_raw: number;
  discount_amount: number;
}

export function normalizeLineDiscount(
  gross: number,
  mode: LineDiscountMode,
  rawValue: number
): NormalizedLineDiscount {
  const safeGross = Math.max(
    0,
    roundMoney(Number.isFinite(gross) ? gross : 0)
  );
  const finiteRaw = Number.isFinite(rawValue) ? rawValue : 0;

  if (mode === "PCT") {
    const clampedPct = Math.min(100, Math.max(0, finiteRaw));
    const computed = calcPercentAmount(safeGross, clampedPct);
    const discountAmount = Math.min(safeGross, Math.max(0, computed));
    return {
      discount_mode: "PCT",
      discount_raw: clampedPct,
      discount_amount: discountAmount,
    };
  }

  const clampedAmt = Math.min(safeGross, Math.max(0, roundMoney(finiteRaw)));
  return {
    discount_mode: "RP",
    discount_raw: clampedAmt,
    discount_amount: clampedAmt,
  };
}

export function recomputeLineDiscount(
  gross: number,
  mode: LineDiscountMode,
  rawValue: number
): NormalizedLineDiscount {
  return normalizeLineDiscount(gross, mode, rawValue);
}

export function computeNeededBaseByProduct(
  items: readonly CartStockLine[]
): Map<string, number> {
  const neededBaseByProduct = new Map<string, number>();
  for (const line of items) {
    const prev = neededBaseByProduct.get(line.product_id) ?? 0;
    const lineBase = mulQty(line.qty_input, line.factor_to_base);
    neededBaseByProduct.set(line.product_id, addQty(prev, lineBase));
  }
  return neededBaseByProduct;
}

export function isOverStock(
  neededBase: number,
  availableQtyBase: number
): boolean {
  return compareQty(neededBase, availableQtyBase) > 0;
}
