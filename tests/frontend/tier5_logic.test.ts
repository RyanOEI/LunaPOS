import assert from "node:assert/strict";
import test from "node:test";
import {
  addQty,
  calcLineGross,
  compareQty,
  divMoney,
  mulQty,
} from "../../src/components/pos/money.ts";
import {
  computeNeededBaseByProduct,
  isOverStock,
  normalizeLineDiscount,
  recomputeLineDiscount,
} from "../../src/components/pos/cartLogic.ts";
import { resolvePosShortcut } from "../../src/components/pos/posShortcuts.ts";
import { reconcileThresholdUnitIds } from "../../src/components/master/products/productThresholdUtils.ts";
import {
  filterProductsByQuery,
  resolveExactBarcodeOrSingleMatch,
} from "../../src/components/inventory/productSearchUtils.ts";
import type { ProductWithUnits } from "../../src/types/master.ts";

test("T5-03: cart_float_precision_0_1_plus_0_2 avoids IEEE-754 false overStock", () => {
  assert.equal(addQty(0.1, 0.2), 0.3);
  assert.equal(mulQty(0.1, 3), 0.3);
  assert.equal(compareQty(0.3, 0.3), 0);

  const neededSplitLines = computeNeededBaseByProduct([
    { product_id: "prod-a", qty_input: 0.1, factor_to_base: 1 },
    { product_id: "prod-a", qty_input: 0.2, factor_to_base: 1 },
  ]);
  const prodANeeded = neededSplitLines.get("prod-a") ?? 0;
  assert.equal(prodANeeded, 0.3);
  assert.equal(isOverStock(prodANeeded, 0.3), false);

  const neededScaled = computeNeededBaseByProduct([
    { product_id: "prod-b", qty_input: 0.1, factor_to_base: 3 },
  ]);
  const prodBNeeded = neededScaled.get("prod-b") ?? 0;
  assert.equal(prodBNeeded, 0.3);
  assert.equal(isOverStock(prodBNeeded, 0.3), false);

  // Genuine over-stock must still be flagged
  assert.equal(isOverStock(0.3001, 0.3), true);
});

test("T5-04: pos_keyboard_shortcut_modal_guards block F1/F2/F4/F8/F9/F10 when any modal is open", () => {
  const keys = ["F1", "F2", "F4", "F8", "F9", "F10"] as const;

  // 1. receiptState.open === true
  for (const key of keys) {
    assert.deepEqual(
      resolvePosShortcut(key, {
        canAccessPos: true,
        cartLength: 2,
        paymentModalOpen: false,
        historyOpen: false,
        receiptOpen: true,
      }),
      { action: "BLOCKED_BY_MODAL" },
      `${key} must be blocked when receipt modal is open`
    );
  }

  // 2. paymentModalOpen === true
  for (const key of keys) {
    assert.deepEqual(
      resolvePosShortcut(key, {
        canAccessPos: true,
        cartLength: 2,
        paymentModalOpen: true,
        historyOpen: false,
        receiptOpen: false,
      }),
      { action: "BLOCKED_BY_MODAL" },
      `${key} must be blocked when payment modal is open`
    );
  }

  // 3. historyOpen === true
  for (const key of keys) {
    assert.deepEqual(
      resolvePosShortcut(key, {
        canAccessPos: true,
        cartLength: 2,
        paymentModalOpen: false,
        historyOpen: true,
        receiptOpen: false,
      }),
      { action: "BLOCKED_BY_MODAL" },
      `${key} must be blocked when history modal is open`
    );
  }

  // 4. All modals closed -> normal shortcut dispatch
  const cleanCtx = {
    canAccessPos: true,
    cartLength: 1,
    paymentModalOpen: false,
    historyOpen: false,
    receiptOpen: false,
  };
  assert.deepEqual(resolvePosShortcut("F1", cleanCtx), {
    action: "FOCUS_SEARCH",
  });
  assert.deepEqual(resolvePosShortcut("F2", cleanCtx), {
    action: "FOCUS_QTY",
  });
  assert.deepEqual(resolvePosShortcut("F4", cleanCtx), {
    action: "CYCLE_UNIT",
  });
  assert.deepEqual(resolvePosShortcut("F8", cleanCtx), {
    action: "OPEN_PAYMENT",
  });
  assert.deepEqual(
    resolvePosShortcut("F8", { ...cleanCtx, cartLength: 0 }),
    { action: "EMPTY_CART_ERROR" }
  );
  assert.deepEqual(resolvePosShortcut("F9", cleanCtx), {
    action: "OPEN_DRAWER",
  });
  assert.deepEqual(resolvePosShortcut("F10", cleanCtx), {
    action: "REPRINT_LAST",
  });

  // 5. Without pos.access -> NONE
  assert.deepEqual(
    resolvePosShortcut("F8", { ...cleanCtx, canAccessPos: false }),
    { action: "NONE" }
  );
});

test("T5-02: product_modal_threshold_unit_reset_on_unit_deletion resets removed threshold units to baseUnitId", () => {
  const baseUnitId = "u-pcs";
  const packUnitId = "u-pack";
  const dusUnitId = "u-dus";

  // Before deletion: both threshold units exist in units
  const before = reconcileThresholdUnitIds(
    baseUnitId,
    [
      { from_unit_id: baseUnitId },
      { from_unit_id: packUnitId },
      { from_unit_id: dusUnitId },
    ],
    packUnitId,
    dusUnitId
  );
  assert.deepEqual(before, {
    minStockUnitId: packUnitId,
    reorderPointUnitId: dusUnitId,
  });

  // Delete u-dus while u-pack stays -> only reorderPointUnitId resets to baseUnitId
  const afterPartialDelete = reconcileThresholdUnitIds(
    baseUnitId,
    [{ from_unit_id: baseUnitId }, { from_unit_id: packUnitId }],
    packUnitId,
    dusUnitId
  );
  assert.deepEqual(afterPartialDelete, {
    minStockUnitId: packUnitId,
    reorderPointUnitId: baseUnitId,
  });

  // Delete u-pack as well -> minStockUnitId also resets to baseUnitId
  const afterFullDelete = reconcileThresholdUnitIds(
    baseUnitId,
    [{ from_unit_id: baseUnitId }],
    packUnitId,
    dusUnitId
  );
  assert.deepEqual(afterFullDelete, {
    minStockUnitId: baseUnitId,
    reorderPointUnitId: baseUnitId,
  });
});

test("T5-13: line discount PCT > 100 clamps discount_raw and preserves discount_amount <= lineGross across qty/unit/rescan updates", () => {
  // 1. Entering 150% in PCT mode clamps discount_raw to 100 and discount_amount to gross
  const gross1 = calcLineGross(1, 10000);
  const initial = recomputeLineDiscount(gross1, "PCT", 150);
  assert.deepEqual(initial, {
    discount_mode: "PCT",
    discount_raw: 100,
    discount_amount: 10000,
  });
  assert.ok(initial.discount_amount <= gross1);

  // 2. Subsequent qty update (qty=2) and rescan (qty=3) never exceed lineGross
  const gross2 = calcLineGross(2, 10000);
  const afterQty = recomputeLineDiscount(
    gross2,
    initial.discount_mode,
    initial.discount_raw
  );
  assert.equal(afterQty.discount_raw, 100);
  assert.equal(afterQty.discount_amount, 20000);
  assert.ok(afterQty.discount_amount <= gross2);

  // 3. Subsequent unit switch (Pack @ 95,000, qty=2)
  const grossUnitSwitch = calcLineGross(2, 95000);
  const afterUnitSwitch = recomputeLineDiscount(
    grossUnitSwitch,
    afterQty.discount_mode,
    afterQty.discount_raw
  );
  assert.equal(afterUnitSwitch.discount_raw, 100);
  assert.equal(afterUnitSwitch.discount_amount, 190000);
  assert.ok(afterUnitSwitch.discount_amount <= grossUnitSwitch);

  // 4. Defensive: even if unclamped raw > 100 or negative/NaN reaches recomputeLineDiscount directly
  const defensiveOver = normalizeLineDiscount(gross2, "PCT", 150);
  assert.equal(defensiveOver.discount_raw, 100);
  assert.equal(defensiveOver.discount_amount, gross2);

  const defensiveNeg = recomputeLineDiscount(gross2, "PCT", -15);
  assert.deepEqual(defensiveNeg, {
    discount_mode: "PCT",
    discount_raw: 0,
    discount_amount: 0,
  });

  const defensiveNaN = recomputeLineDiscount(gross2, "PCT", Number.NaN);
  assert.deepEqual(defensiveNaN, {
    discount_mode: "PCT",
    discount_raw: 0,
    discount_amount: 0,
  });

  // 5. Normal PCT (0..100) accuracy
  const normalPct = recomputeLineDiscount(calcLineGross(2, 10000), "PCT", 12.5);
  assert.deepEqual(normalPct, {
    discount_mode: "PCT",
    discount_raw: 12.5,
    discount_amount: 2500,
  });

  // 6. RP (fixed amount) mode normal + clamping > gross + subsequent qty reduction
  const normalRp = recomputeLineDiscount(calcLineGross(1, 20000), "RP", 5000);
  assert.deepEqual(normalRp, {
    discount_mode: "RP",
    discount_raw: 5000,
    discount_amount: 5000,
  });

  const overRp = recomputeLineDiscount(calcLineGross(1, 20000), "RP", 50000);
  assert.deepEqual(overRp, {
    discount_mode: "RP",
    discount_raw: 20000,
    discount_amount: 20000,
  });

  const reducedQtyGross = calcLineGross(0.1, 20000); // 2000
  const afterQtyDrop = recomputeLineDiscount(
    reducedQtyGross,
    normalRp.discount_mode,
    normalRp.discount_raw
  );
  assert.deepEqual(afterQtyDrop, {
    discount_mode: "RP",
    discount_raw: 2000,
    discount_amount: 2000,
  });
  assert.ok(afterQtyDrop.discount_amount <= reducedQtyGross);
});

test("ProductSearchSelect utils match by name, SKU, and barcode (with unit resolution)", () => {
  const sampleProducts: ProductWithUnits[] = [
    {
      product: {
        id: "p1",
        sku: "IND-001",
        name: "Indomie Goreng Original",
        description: null,
        category_id: "c1",
        base_unit_id: "u-pcs",
        min_stock_qty: 5,
        min_stock_unit_id: "u-pcs",
        reorder_point_qty: 10,
        reorder_point_unit_id: "u-pcs",
        is_active: true,
        created_at: "",
        updated_at: "",
      },
      category_name: "Makanan",
      base_unit_symbol: "Pcs",
      units: [
        {
          id: "pu1-pcs",
          product_id: "p1",
          from_unit_id: "u-pcs",
          from_unit_name: "Pieces",
          from_unit_symbol: "Pcs",
          to_unit_id: "u-pcs",
          to_unit_symbol: "Pcs",
          conversion_factor: 1,
          factor_to_base: 1,
          barcode: "8991001",
          selling_price: 3500,
          is_base_unit: true,
          is_active: true,
        },
        {
          id: "pu1-dus",
          product_id: "p1",
          from_unit_id: "u-dus",
          from_unit_name: "Dus",
          from_unit_symbol: "Dus",
          to_unit_id: "u-pcs",
          to_unit_symbol: "Pcs",
          conversion_factor: 40,
          factor_to_base: 40,
          barcode: "8991040",
          selling_price: 130000,
          is_base_unit: false,
          is_active: true,
        },
      ],
    },
    {
      product: {
        id: "p2",
        sku: "KOPI-02",
        name: "Kopi Hitam Sachet",
        description: null,
        category_id: "c1",
        base_unit_id: "u-pcs",
        min_stock_qty: 10,
        min_stock_unit_id: "u-pcs",
        reorder_point_qty: 20,
        reorder_point_unit_id: "u-pcs",
        is_active: true,
        created_at: "",
        updated_at: "",
      },
      category_name: "Minuman",
      base_unit_symbol: "Pcs",
      units: [
        {
          id: "pu2-pcs",
          product_id: "p2",
          from_unit_id: "u-pcs",
          from_unit_name: "Pieces",
          from_unit_symbol: "Pcs",
          to_unit_id: "u-pcs",
          to_unit_symbol: "Pcs",
          conversion_factor: 1,
          factor_to_base: 1,
          barcode: "8882001",
          selling_price: 2000,
          is_base_unit: true,
          is_active: true,
        },
      ],
    },
  ];

  // Empty query returns all
  assert.equal(filterProductsByQuery(sampleProducts, "   ").length, 2);

  // Filter by unit barcode
  const byDusBarcode = filterProductsByQuery(sampleProducts, "8991040");
  assert.equal(byDusBarcode.length, 1);
  assert.equal(byDusBarcode[0].product.id, "p1");

  // Exact barcode scan resolves both product and specific scanned product_unit_id
  const exactBarcode = resolveExactBarcodeOrSingleMatch(sampleProducts, "8991040");
  assert.deepEqual(exactBarcode?.product.product.id, "p1");
  assert.deepEqual(exactBarcode?.matchedUnitId, "pu1-dus");

  // Exact SKU scan resolves product without overriding base unit
  const exactSku = resolveExactBarcodeOrSingleMatch(sampleProducts, "kopi-02");
  assert.equal(exactSku?.product.product.id, "p2");
  assert.equal(exactSku?.matchedUnitId, undefined);

  // Single substring match resolves product
  const singleSub = resolveExactBarcodeOrSingleMatch(sampleProducts, "Goreng");
  assert.equal(singleSub?.product.product.id, "p1");

  // Ambiguous empty/no match returns null
  assert.equal(resolveExactBarcodeOrSingleMatch(sampleProducts, ""), null);
  assert.equal(resolveExactBarcodeOrSingleMatch(sampleProducts, "TIDAK-ADA"), null);
});

test("divMoney computes exact half-up unit cost from total cost and quantity", () => {
  assert.equal(divMoney(100000, 3), 33333.33);
  assert.equal(divMoney(200000, 3), 66666.67);
  assert.equal(divMoney(100000, 4), 25000);
  assert.equal(divMoney(1, 2), 0.5);
  assert.equal(divMoney(1000, 0), 0);
});
