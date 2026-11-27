-- ============================================================================
-- LunaPOS Milestone 1: Database Views
-- ============================================================================

CREATE OR REPLACE VIEW v_product_stock_summary AS
SELECT
    p.id AS product_id,
    p.sku,
    p.name AS product_name,
    p.category_id,
    c.name AS category_name,
    p.base_unit_id,
    u.symbol AS base_unit_symbol,
    ib.location_id,
    sl.name AS location_name,
    COALESCE(SUM(ib.remaining_qty_base), 0) AS total_qty_base,
    COALESCE(SUM(ib.remaining_qty_base * ib.unit_cost_base), 0) AS total_inventory_value
FROM products p
JOIN categories c ON c.id = p.category_id
JOIN units u ON u.id = p.base_unit_id
LEFT JOIN inventory_batches ib ON ib.product_id = p.id AND ib.remaining_qty_base > 0
LEFT JOIN storage_locations sl ON sl.id = ib.location_id
WHERE p.is_active = TRUE
GROUP BY p.id, p.sku, p.name, p.category_id, c.name, p.base_unit_id, u.symbol, ib.location_id, sl.name;

CREATE OR REPLACE VIEW v_inventory_batch_units AS
SELECT
    ib.id AS batch_id,
    ib.batch_number,
    ib.product_id,
    p.sku,
    p.name AS product_name,
    ib.location_id,
    sl.name AS location_name,
    ib.received_at,
    ib.expiry_date,
    ib.remaining_qty_base,
    bu.symbol AS base_unit_symbol,
    pu.from_unit_id AS unit_id,
    tu.name AS unit_name,
    tu.symbol AS unit_symbol,
    pu.factor_to_base,
    ROUND(ib.remaining_qty_base / pu.factor_to_base, 4) AS remaining_qty_in_unit,
    FLOOR(ib.remaining_qty_base / pu.factor_to_base) AS whole_qty_in_unit,
    MOD(ib.remaining_qty_base, pu.factor_to_base) AS remainder_qty_base,
    ib.unit_cost_base,
    ROUND(ib.unit_cost_base * pu.factor_to_base, 2) AS unit_cost_in_unit
FROM inventory_batches ib
JOIN products p ON p.id = ib.product_id
JOIN storage_locations sl ON sl.id = ib.location_id
JOIN units bu ON bu.id = p.base_unit_id
JOIN product_units pu ON pu.product_id = ib.product_id AND pu.is_active = TRUE
JOIN units tu ON tu.id = pu.from_unit_id
WHERE ib.remaining_qty_base > 0;

CREATE OR REPLACE VIEW v_low_stock_alerts AS
WITH stock_totals AS (
    SELECT product_id, COALESCE(SUM(remaining_qty_base), 0) AS current_qty_base
    FROM inventory_batches
    WHERE remaining_qty_base > 0
    GROUP BY product_id
)
SELECT
    p.id AS product_id,
    p.sku,
    p.name AS product_name,
    COALESCE(st.current_qty_base, 0) AS current_qty_base,
    bu.symbol AS base_unit_symbol,
    p.min_stock_qty,
    mu.symbol AS min_stock_unit_symbol,
    (p.min_stock_qty * pu_min.factor_to_base) AS min_stock_base_threshold,
    p.reorder_point_qty,
    ru.symbol AS reorder_point_unit_symbol,
    (p.reorder_point_qty * pu_rop.factor_to_base) AS reorder_point_base_threshold,
    CASE
        WHEN COALESCE(st.current_qty_base, 0) <= (p.min_stock_qty * pu_min.factor_to_base) THEN 'CRITICAL_MIN_STOCK'
        WHEN COALESCE(st.current_qty_base, 0) <= (p.reorder_point_qty * pu_rop.factor_to_base) THEN 'REORDER_POINT'
        ELSE 'OK'
    END AS alert_level
FROM products p
JOIN units bu ON bu.id = p.base_unit_id
JOIN units mu ON mu.id = p.min_stock_unit_id
JOIN units ru ON ru.id = p.reorder_point_unit_id
JOIN product_units pu_min ON pu_min.product_id = p.id AND pu_min.from_unit_id = p.min_stock_unit_id
JOIN product_units pu_rop ON pu_rop.product_id = p.id AND pu_rop.from_unit_id = p.reorder_point_unit_id
LEFT JOIN stock_totals st ON st.product_id = p.id
WHERE p.is_active = TRUE
  AND (
      COALESCE(st.current_qty_base, 0) <= (p.min_stock_qty * pu_min.factor_to_base)
      OR COALESCE(st.current_qty_base, 0) <= (p.reorder_point_qty * pu_rop.factor_to_base)
  );
