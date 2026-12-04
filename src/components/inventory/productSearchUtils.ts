import type { ProductWithUnits } from "../../types/master";

export interface ProductMatchCandidate {
  product: ProductWithUnits;
  matchedUnitId?: string;
}

/**
 * Filter active products by matching query substring against product name, SKU, or active unit barcodes.
 */
export function filterProductsByQuery(
  products: ProductWithUnits[],
  rawQuery: string
): ProductWithUnits[] {
  const q = rawQuery.trim().toLowerCase();
  if (!q) return products;

  return products.filter((p) => {
    if (p.product.name.toLowerCase().includes(q)) return true;
    if (p.product.sku.toLowerCase().includes(q)) return true;
    return p.units.some(
      (u) => u.is_active && u.barcode && u.barcode.toLowerCase().includes(q)
    );
  });
}

/**
 * Resolve an instant match on Enter / barcode scan: exact unit barcode > exact SKU > exact name > single filtered result.
 */
export function resolveExactBarcodeOrSingleMatch(
  products: ProductWithUnits[],
  rawQuery: string
): ProductMatchCandidate | null {
  const q = rawQuery.trim().toLowerCase();
  if (!q) return null;

  for (const p of products) {
    const barcodeUnit = p.units.find(
      (u) => u.is_active && u.barcode && u.barcode.trim().toLowerCase() === q
    );
    if (barcodeUnit) {
      return { product: p, matchedUnitId: barcodeUnit.id };
    }
  }

  const bySku = products.find((p) => p.product.sku.trim().toLowerCase() === q);
  if (bySku) {
    return { product: bySku };
  }

  const byName = products.find((p) => p.product.name.trim().toLowerCase() === q);
  if (byName) {
    return { product: byName };
  }

  const filtered = filterProductsByQuery(products, q);
  if (filtered.length === 1) {
    return { product: filtered[0] };
  }

  return null;
}

export function formatProductOptionLabel(p: ProductWithUnits): string {
  return `[${p.product.sku}] ${p.product.name}`;
}
