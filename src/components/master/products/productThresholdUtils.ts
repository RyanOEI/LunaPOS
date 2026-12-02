import type { ProductUnitInput } from "../../../types/master.ts";

export function reconcileThresholdUnitIds(
  baseUnitId: string,
  units: readonly Pick<ProductUnitInput, "from_unit_id">[],
  minStockUnitId: string,
  reorderPointUnitId: string
): { minStockUnitId: string; reorderPointUnitId: string } {
  const validIds = new Set(
    units.map((u) => u.from_unit_id).filter((id) => Boolean(id))
  );
  return {
    minStockUnitId:
      minStockUnitId && validIds.has(minStockUnitId)
        ? minStockUnitId
        : baseUnitId,
    reorderPointUnitId:
      reorderPointUnitId && validIds.has(reorderPointUnitId)
        ? reorderPointUnitId
        : baseUnitId,
  };
}
