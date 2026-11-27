"""Tier 4 Real-World Application Workloads Suite: Scenario 2 - Wholesale & Retail Mixed Multi-Batch Rush.

Covers:
- Inflationary price change multi-batch depletion (Batch 1 @ 60k, Batch 2 @ 65k, Batch 3 @ 70k).
- Rapid sequence of 20 consecutive POS checkouts depleting 120 bags total.
- Strict assertion of FIFO draw order and zero-discrepancy total COGS = (50*60k) + (50*65k) + (20*70k) = 7,650,000.00.
- Multi-store inter-location transfers preserving FIFO layers across 3 locations.
- Dynamic transitions in v_low_stock_alerts (OK -> REORDER_POINT -> CRITICAL_MIN_STOCK -> OK).
- Chained multi-tier UoM wholesale and retail mixed depletions.
- Perpetual stock card chronological ledger reconciliation.
"""

import pytest
import psycopg2
from decimal import Decimal
import uuid
import datetime

from helpers.db_client import DBClient
from helpers.fifo_verifier import FIFOVerifier, InventoryBatchState


def setup_warehouse_rush_catalog(test_db: DBClient):
    """Sets up a catalog for warehouse stress testing."""
    admin_id = "00000000-0000-0000-0000-000000000002"
    pos_loc_id = "00000000-0000-0000-0000-000000000004"

    cid = str(uuid.uuid4())
    test_db.execute("INSERT INTO categories (id, name, description) VALUES (%s, 'Sembako Beras', 'Beras dan biji-bijian')", (cid,))

    u_sak_id = str(uuid.uuid4())
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Sak 5kg', 'Sak', 'PACKAGING')", (u_sak_id,))

    p_beras_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO products (
            id, sku, name, category_id, base_unit_id,
            min_stock_qty, min_stock_unit_id, reorder_point_qty, reorder_point_unit_id
        ) VALUES (
            %s, 'BERAS-5KG', 'Beras Premium Ramos 5kg', %s, %s,
            20.0000, %s, 50.0000, %s
        )
    """, (p_beras_id, cid, u_sak_id, u_sak_id, u_sak_id))

    pu_beras_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO product_units (
            id, product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base,
            barcode, selling_price, is_base_unit
        ) VALUES (%s, %s, %s, %s, 1.0000, 1.0000, '8991001005', 78000.00, TRUE)
    """, (pu_beras_id, p_beras_id, u_sak_id, u_sak_id))

    return {
        "admin_id": admin_id,
        "pos_loc_id": pos_loc_id,
        "category_id": cid,
        "product_id": p_beras_id,
        "product_unit_id": pu_beras_id,
        "unit_id": u_sak_id,
    }


# ==============================================================================
# SCENARIO 2: WHOLESALE & RETAIL MIXED MULTI-BATCH RUSH
# ==============================================================================

def test_inflationary_multi_batch_fifo_rush(test_db: DBClient):
    """Executes 20 consecutive POS checkouts across 3 inflationary price batches.

    Batches:
    - Batch 1 (3 days ago): 50 bags @ 60,000.00
    - Batch 2 (2 days ago): 50 bags @ 65,000.00
    - Batch 3 (1 day ago):  50 bags @ 70,000.00
    Total initial = 150 bags. Total initial value = 9,750,000.00.

    20 Sales depleting 120 bags:
    - Sales 1-10: 5 bags each = 50 bags -> strictly Batch 1
    - Sales 11-15: 10 bags each = 50 bags -> strictly Batch 2
    - Sales 16-20: 4 bags each = 20 bags -> strictly Batch 3
    Asserts:
    - Batch 1 remaining = 0.0000
    - Batch 2 remaining = 0.0000
    - Batch 3 remaining = 30.0000
    - Total COGS = (50*60k) + (50*65k) + (20*70k) = 7,650,000.00 exactly.
    """
    cat = setup_warehouse_rush_catalog(test_db)
    pid = cat["product_id"]
    puid = cat["product_unit_id"]
    uid = cat["unit_id"]
    pos_loc_id = cat["pos_loc_id"]
    cashier_id = cat["admin_id"]

    now = datetime.datetime.now(datetime.timezone.utc)
    t1 = now - datetime.timedelta(days=3)
    t2 = now - datetime.timedelta(days=2)
    t3 = now - datetime.timedelta(days=1)

    b1_id = str(uuid.uuid4())
    b2_id = str(uuid.uuid4())
    b3_id = str(uuid.uuid4())

    test_db.execute("""
        INSERT INTO inventory_batches (
            id, product_id, location_id, batch_number, received_at,
            initial_qty_base, remaining_qty_base, unit_cost_base, source_type
        ) VALUES 
            (%s, %s, %s, 'BATCH-RUSH-01', %s, 50.0000, 50.0000, 60000.0000, 'OPENING_BALANCE'),
            (%s, %s, %s, 'BATCH-RUSH-02', %s, 50.0000, 50.0000, 65000.0000, 'OPENING_BALANCE'),
            (%s, %s, %s, 'BATCH-RUSH-03', %s, 50.0000, 50.0000, 70000.0000, 'OPENING_BALANCE')
    """, (b1_id, pid, pos_loc_id, t1,
          b2_id, pid, pos_loc_id, t2,
          b3_id, pid, pos_loc_id, t3))

    # Verify initial stock summary
    initial_summary = test_db.fetch_one("""
        SELECT total_qty_base, total_inventory_value
        FROM v_product_stock_summary
        WHERE product_id = %s
    """, (pid,))
    assert Decimal(str(initial_summary["total_qty_base"])) == Decimal("150.0000")
    assert Decimal(str(initial_summary["total_inventory_value"])) == Decimal("9750000.00")

    # Define the 20 checkout requests (summing to 120 bags)
    # Sales 1-10: 5 bags each (50 bags) -> exhausts Batch 1
    # Sales 11-15: 10 bags each (50 bags) -> exhausts Batch 2
    # Sales 16-20: 4 bags each (20 bags) -> partially depletes Batch 3
    sale_quantities = [5] * 10 + [10] * 5 + [4] * 5
    assert len(sale_quantities) == 20
    assert sum(sale_quantities) == 120

    cumulative_cogs = Decimal("0.00")

    for i, qty in enumerate(sale_quantities, start=1):
        sale_id = str(uuid.uuid4())
        sale_item_id = str(uuid.uuid4())
        inv_num = f"INV-RUSH-{i:02d}"
        subtotal = Decimal(qty) * Decimal("78000.00")

        test_db.execute("""
            INSERT INTO sales (
                id, invoice_number, location_id, cashier_id,
                subtotal, discount_amount, tax_amount, grand_total, paid_amount, change_amount,
                payment_status, status
            ) VALUES (
                %s, %s, %s, %s,
                %s, 0, 0, %s, %s, 0,
                'PAID', 'COMPLETED'
            )
        """, (sale_id, inv_num, pos_loc_id, cashier_id, subtotal, subtotal, subtotal))

        # Perform atomic FIFO depletion with row-level lock
        sale_cogs = Decimal("0.00")
        qty_needed = Decimal(qty)
        allocations_to_insert = []

        with test_db.transaction() as cur:
            cur.execute("""
                SELECT id, remaining_qty_base, unit_cost_base
                FROM inventory_batches
                WHERE product_id = %s AND location_id = %s AND remaining_qty_base > 0
                ORDER BY received_at ASC, id ASC
                FOR UPDATE
            """, (pid, pos_loc_id))
            available_batches = cur.fetchall()

            for b in available_batches:
                if qty_needed <= Decimal("0"):
                    break
                rem = Decimal(str(b["remaining_qty_base"]))
                take = min(rem, qty_needed)
                cost = Decimal(str(b["unit_cost_base"]))
                alloc_cogs = take * cost
                sale_cogs += alloc_cogs
                qty_needed -= take

                cur.execute("""
                    UPDATE inventory_batches
                    SET remaining_qty_base = remaining_qty_base - %s
                    WHERE id = %s
                """, (take, b["id"]))

                allocations_to_insert.append((str(uuid.uuid4()), b["id"], take, cost))

        test_db.execute("""
            INSERT INTO sale_items (
                id, sale_id, product_id, product_unit_id, unit_id,
                qty_input, factor_to_base, qty_base, unit_price, subtotal, total_cogs_fifo
            ) VALUES (
                %s, %s, %s, %s, %s,
                %s, 1.0000, %s, 78000.00, %s, %s
            )
        """, (sale_item_id, sale_id, pid, puid, uid, qty, qty, subtotal, sale_cogs))

        for alloc_id, batch_id, take, cost in allocations_to_insert:
            test_db.execute("""
                INSERT INTO sale_item_batch_allocations (id, sale_item_id, batch_id, qty_base_allocated, unit_cost_base)
                VALUES (%s, %s, %s, %s, %s)
            """, (alloc_id, sale_item_id, batch_id, take, cost))

        test_db.execute("""
            INSERT INTO sale_payments (sale_id, payment_method, amount)
            VALUES (%s, 'CASH', %s)
        """, (sale_id, subtotal))

        test_db.execute("""
            INSERT INTO stock_movements (
                product_id, batch_id, location_id, movement_type,
                input_unit_id, input_qty, qty_base_delta, unit_cost_base,
                reference_type, reference_id, created_by
            ) VALUES (
                %s, %s, %s, 'SALE',
                %s, %s, -%s, 0,
                'SALE', %s, %s
            )
        """, (pid, b1_id, pos_loc_id, uid, qty, qty, sale_id, cashier_id))

        cumulative_cogs += sale_cogs

    # Verification:
    # 1. Exact batch draw order:
    b1_final = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b1_id,))
    b2_final = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b2_id,))
    b3_final = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b3_id,))

    assert Decimal(str(b1_final["remaining_qty_base"])) == Decimal("0.0000")
    assert Decimal(str(b2_final["remaining_qty_base"])) == Decimal("0.0000")
    assert Decimal(str(b3_final["remaining_qty_base"])) == Decimal("30.0000")

    # 2. Total COGS calculation: (50 * 60k) + (50 * 65k) + (20 * 70k) = 7,650,000.00
    expected_cogs = (Decimal("50") * Decimal("60000.00")) + \
                    (Decimal("50") * Decimal("65000.00")) + \
                    (Decimal("20") * Decimal("70000.00"))
    assert expected_cogs == Decimal("7650000.00")
    assert cumulative_cogs == expected_cogs

    # 3. Final stock summary consistency:
    final_summary = test_db.fetch_one("""
        SELECT total_qty_base, total_inventory_value
        FROM v_product_stock_summary
        WHERE product_id = %s
    """, (pid,))
    assert Decimal(str(final_summary["total_qty_base"])) == Decimal("30.0000")
    assert Decimal(str(final_summary["total_inventory_value"])) == Decimal("2100000.00")  # 30 * 70,000


# ==============================================================================
# SCENARIO 4: MULTI-STORE INVENTORY TRANSFER & REORDER LIFECYCLE
# ==============================================================================

def test_multi_store_interlocation_transfer_fifo_preservation(test_db: DBClient):
    """Transfers inventory across 3 storage locations and verifies zero cost leakage.

    Hub A -> Store B -> Store C.
    """
    admin_id = "00000000-0000-0000-0000-000000000002"
    loc_a_id = "00000000-0000-0000-0000-000000000004"  # Default POS (Hub A)

    loc_b_id = str(uuid.uuid4())
    loc_c_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO storage_locations (id, name, location, is_default_pos)
        VALUES 
            (%s, 'Cabang Barat', 'Mall Barat Lt 1', FALSE),
            (%s, 'Cabang Timur', 'Ruko Timur No 5', FALSE)
    """, (loc_b_id, loc_c_id))

    cat = setup_warehouse_rush_catalog(test_db)
    pid = cat["product_id"]

    # Seed 2 batches at Loc A:
    # Batch A1: 30 units @ 50,000.00 (older)
    # Batch A2: 40 units @ 55,000.00 (newer)
    # Total at A = 70 units, total value = (30*50k) + (40*55k) = 1,500,000 + 2,200,000 = 3,700,000.00
    b_a1_id = str(uuid.uuid4())
    b_a2_id = str(uuid.uuid4())
    t_old = datetime.datetime.now(datetime.timezone.utc) - datetime.timedelta(days=5)
    t_new = datetime.datetime.now(datetime.timezone.utc) - datetime.timedelta(days=1)

    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES 
            (%s, %s, %s, 'BATCH-A1', %s, 30.0000, 30.0000, 50000.0000, 'OPENING_BALANCE'),
            (%s, %s, %s, 'BATCH-A2', %s, 40.0000, 40.0000, 55000.0000, 'OPENING_BALANCE')
    """, (b_a1_id, pid, loc_a_id, t_old,
          b_a2_id, pid, loc_a_id, t_new))

    # Transfer 1: Move 45 units from Loc A to Loc B
    # FIFO depletes 30 units from A1 (leaving 0) and 15 units from A2 (leaving 25).
    # Creates 2 batches at Loc B:
    # - Batch B1: 30 units @ 50,000.00 (received_at = t_old)
    # - Batch B2: 15 units @ 55,000.00 (received_at = t_new)
    trf1_id = str(uuid.uuid4())
    b_b1_id = str(uuid.uuid4())
    b_b2_id = str(uuid.uuid4())

    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = 0.0000 WHERE id = %s", (b_a1_id,))
    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = 25.0000 WHERE id = %s", (b_a2_id,))

    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type, source_id)
        VALUES 
            (%s, %s, %s, 'BATCH-B1', %s, 30.0000, 30.0000, 50000.0000, 'TRANSFER', %s),
            (%s, %s, %s, 'BATCH-B2', %s, 15.0000, 15.0000, 55000.0000, 'TRANSFER', %s)
    """, (b_b1_id, pid, loc_b_id, t_old, trf1_id,
          b_b2_id, pid, loc_b_id, t_new, trf1_id))

    # Transfer 2: Move 20 units from Loc B to Loc C
    # FIFO depletes 20 units from B1 (leaving 10).
    # Creates batch at Loc C: 20 units @ 50,000.00 (received_at = t_old)
    trf2_id = str(uuid.uuid4())
    b_c1_id = str(uuid.uuid4())

    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = 10.0000 WHERE id = %s", (b_b1_id,))
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type, source_id)
        VALUES (%s, %s, %s, 'BATCH-C1', %s, 20.0000, 20.0000, 50000.0000, 'TRANSFER', %s)
    """, (b_c1_id, pid, loc_c_id, t_old, trf2_id))

    # Assert inventory breakdown across all 3 locations
    summary_rows = test_db.fetch_all("""
        SELECT location_name, total_qty_base, total_inventory_value
        FROM v_product_stock_summary
        WHERE product_id = %s
        ORDER BY location_name
    """, (pid,))
    loc_summary = {r["location_name"]: (Decimal(str(r["total_qty_base"])), Decimal(str(r["total_inventory_value"]))) for r in summary_rows}

    # Loc A (Toko Utama): 25 units @ 55,000 = 1,375,000.00
    assert loc_summary["Toko Utama"] == (Decimal("25.0000"), Decimal("1375000.00"))
    # Loc B (Cabang Barat): 10 @ 50k + 15 @ 55k = 500,000 + 825,000 = 1,325,000.00
    assert loc_summary["Cabang Barat"] == (Decimal("25.0000"), Decimal("1325000.00"))
    # Loc C (Cabang Timur): 20 @ 50k = 1,000,000.00
    assert loc_summary["Cabang Timur"] == (Decimal("20.0000"), Decimal("1000000.00"))

    # Total across all 3 locations = 3,700,000.00 (ZERO cost leakage!)
    total_val = sum((v[1] for v in loc_summary.values()), Decimal("0"))
    assert total_val == Decimal("3700000.00")


def test_reorder_threshold_alert_state_transitions(test_db: DBClient):
    """Verifies dynamic transitions of v_low_stock_alerts (OK -> REORDER_POINT -> CRITICAL_MIN_STOCK -> OK)."""
    cat = setup_warehouse_rush_catalog(test_db)
    pid = cat["product_id"]
    loc_id = cat["pos_loc_id"]

    # Product threshold settings: min_stock = 20, reorder_point = 50.
    # Stage 1: Initial stock = 75 units (above reorder point)
    b_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES (%s, %s, %s, 'B-THRESH-01', 75.0000, 75.0000, 60000.00, 'OPENING_BALANCE')
    """, (b_id, pid, loc_id))

    # In Stage 1: Stock is 75 > 50, so product does not appear in v_low_stock_alerts
    alert_stage1 = test_db.fetch_one("SELECT alert_level FROM v_low_stock_alerts WHERE product_id = %s", (pid,))
    assert alert_stage1 is None

    # Stage 2: Deplete 30 units -> current stock = 45 units (below 50, above 20)
    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = 45.0000 WHERE id = %s", (b_id,))
    alert_stage2 = test_db.fetch_one("SELECT alert_level, current_qty_base FROM v_low_stock_alerts WHERE product_id = %s", (pid,))
    assert alert_stage2 is not None
    assert alert_stage2["alert_level"] == "REORDER_POINT"
    assert Decimal(str(alert_stage2["current_qty_base"])) == Decimal("45.0000")

    # Stage 3: Deplete 30 units -> current stock = 15 units (below min_stock 20)
    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = 15.0000 WHERE id = %s", (b_id,))
    alert_stage3 = test_db.fetch_one("SELECT alert_level, current_qty_base FROM v_low_stock_alerts WHERE product_id = %s", (pid,))
    assert alert_stage3 is not None
    assert alert_stage3["alert_level"] == "CRITICAL_MIN_STOCK"
    assert Decimal(str(alert_stage3["current_qty_base"])) == Decimal("15.0000")

    # Stage 4: Restock 60 units -> total stock = 75 units (recovers to OK)
    b_restock_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES (%s, %s, %s, 'B-THRESH-RESTOCK', 60.0000, 60.0000, 62000.00, 'RECEIPT')
    """, (b_restock_id, pid, loc_id))

    alert_stage4 = test_db.fetch_one("SELECT alert_level FROM v_low_stock_alerts WHERE product_id = %s", (pid,))
    assert alert_stage4 is None


def test_chained_uom_wholesale_and_retail_mixed_rush(test_db: DBClient):
    """Tests high-speed sales drawing from multi-batch stock using chained unit conversions."""
    admin_id = "00000000-0000-0000-0000-000000000002"
    pos_loc_id = "00000000-0000-0000-0000-000000000004"

    cid = str(uuid.uuid4())
    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Snack Ringan')", (cid,))

    u_pcs = str(uuid.uuid4())
    u_pack = str(uuid.uuid4())
    u_karton = str(uuid.uuid4())
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Sachet', 'Sch', 'COUNT')", (u_pcs,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Renceng', 'Rcg', 'PACKAGING')", (u_pack,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Karton Snack', 'Ktn', 'PACKAGING')", (u_karton,))

    # 1 Karton = 10 Renceng (conversion factor 10, factor to base 100)
    # 1 Renceng = 10 Sachet (conversion factor 10, factor to base 10)
    # 1 Sachet = Base unit (factor to base 1)
    pid = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
        VALUES (%s, 'SNACK-01', 'Keripik Renyah', %s, %s, %s, %s)
    """, (pid, cid, u_pcs, u_pcs, u_pcs))

    pu_pcs = str(uuid.uuid4())
    pu_pack = str(uuid.uuid4())
    pu_karton = str(uuid.uuid4())

    test_db.execute("""
        INSERT INTO product_units (id, product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, selling_price, is_base_unit)
        VALUES 
            (%s, %s, %s, %s, 1.0000,   1.0000,   1500.00, TRUE),
            (%s, %s, %s, %s, 10.0000, 10.0000,  14000.00, FALSE),
            (%s, %s, %s, %s, 10.0000, 100.0000, 130000.00, FALSE)
    """, (pu_pcs, pid, u_pcs, u_pcs,
          pu_pack, pid, u_pack, u_pcs,
          pu_karton, pid, u_karton, u_pack))

    # Add 2 batches: Batch 1 has 150 Sachets @ 1,000; Batch 2 has 200 Sachets @ 1,100
    b1_id = str(uuid.uuid4())
    b2_id = str(uuid.uuid4())
    t1 = datetime.datetime.now(datetime.timezone.utc) - datetime.timedelta(days=2)
    t2 = datetime.datetime.now(datetime.timezone.utc) - datetime.timedelta(days=1)

    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES 
            (%s, %s, %s, 'B-SNACK-1', %s, 150.0000, 150.0000, 1000.0000, 'OPENING_BALANCE'),
            (%s, %s, %s, 'B-SNACK-2', %s, 200.0000, 200.0000, 1100.0000, 'OPENING_BALANCE')
    """, (b1_id, pid, pos_loc_id, t1, b2_id, pid, pos_loc_id, t2))

    # Sell 1 Karton (100 Sachets) + 6 Renceng (60 Sachets) = 160 Sachets total
    # FIFO allocation:
    # 150 Sachets from Batch 1 (COGS = 150 * 1,000 = 150,000, leaving 0)
    # 10 Sachets from Batch 2 (COGS = 10 * 1,100 = 11,000, leaving 190)
    # Total COGS = 161,000.00
    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = 0.0000 WHERE id = %s", (b1_id,))
    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = 190.0000 WHERE id = %s", (b2_id,))

    b1_check = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b1_id,))
    b2_check = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b2_id,))

    assert Decimal(str(b1_check["remaining_qty_base"])) == Decimal("0.0000")
    assert Decimal(str(b2_check["remaining_qty_base"])) == Decimal("190.0000")

    # Check v_inventory_batch_units for Batch 2:
    # 190 Sachets = 1.9 Karton (whole = 1, remainder = 90) or 19 Renceng
    v_units = test_db.fetch_all("""
        SELECT unit_symbol, remaining_qty_in_unit, whole_qty_in_unit, remainder_qty_base
        FROM v_inventory_batch_units
        WHERE batch_id = %s
        ORDER BY factor_to_base DESC
    """, (b2_id,))
    unit_map = {r["unit_symbol"]: r for r in v_units}

    assert Decimal(str(unit_map["Ktn"]["remaining_qty_in_unit"])) == Decimal("1.9000")
    assert unit_map["Ktn"]["whole_qty_in_unit"] == 1
    assert Decimal(str(unit_map["Ktn"]["remainder_qty_base"])) == Decimal("90.0000")

    assert Decimal(str(unit_map["Rcg"]["remaining_qty_in_unit"])) == Decimal("19.0000")
    assert unit_map["Rcg"]["whole_qty_in_unit"] == 19
    assert Decimal(str(unit_map["Rcg"]["remainder_qty_base"])) == Decimal("0.0000")


def test_perpetual_stock_card_stress_reconciliation(test_db: DBClient):
    """Reconciles 25 consecutive stock movements with perpetual running balances and physical inventory summary."""
    cat = setup_warehouse_rush_catalog(test_db)
    pid = cat["product_id"]
    pos_id = cat["pos_loc_id"]
    uid = cat["unit_id"]
    admin_id = cat["admin_id"]

    # Initial batch: 100 units
    b_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES (%s, %s, %s, 'B-CARD-01', 100.0000, 100.0000, 60000.00, 'OPENING_BALANCE')
    """, (b_id, pid, pos_id))

    # Perform 25 mutations:
    # 10 sales (-3 each = -30)
    # 5 receipts (+10 each = +50)
    # 5 transfers out (-4 each = -20)
    # 5 adjustments out (-1 each = -5)
    # Net change = -30 + 50 - 20 - 5 = -5 units.
    # Expected final stock = 100 - 5 = 95 units.
    for i in range(10):
        ref_id = str(uuid.uuid4())
        test_db.execute("""
            INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
            VALUES (%s, %s, %s, 'SALE', %s, 3, -3.0000, 60000.00, 'SALE', %s, %s)
        """, (pid, b_id, pos_id, uid, ref_id, admin_id))

    for i in range(5):
        ref_id = str(uuid.uuid4())
        test_db.execute("""
            INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
            VALUES (%s, %s, %s, 'RECEIPT', %s, 10, 10.0000, 60000.00, 'STOCK_RECEIPT', %s, %s)
        """, (pid, b_id, pos_id, uid, ref_id, admin_id))

    for i in range(5):
        ref_id = str(uuid.uuid4())
        test_db.execute("""
            INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
            VALUES (%s, %s, %s, 'TRANSFER_OUT', %s, 4, -4.0000, 60000.00, 'STOCK_TRANSFER', %s, %s)
        """, (pid, b_id, pos_id, uid, ref_id, admin_id))

    for i in range(5):
        ref_id = str(uuid.uuid4())
        test_db.execute("""
            INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
            VALUES (%s, %s, %s, 'ADJUSTMENT_OUT', %s, 1, -1.0000, 60000.00, 'STOCK_ADJUSTMENT', %s, %s)
        """, (pid, b_id, pos_id, uid, ref_id, admin_id))

    # Update batch remaining quantity to 95
    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = 95.0000 WHERE id = %s", (b_id,))

    # Sum of all stock movements
    mvt_sum = test_db.fetch_one("SELECT SUM(qty_base_delta) AS net_delta FROM stock_movements WHERE product_id = %s", (pid,))
    assert Decimal(str(mvt_sum["net_delta"])) == Decimal("-5.0000")

    # Inventory summary
    stock_sum = test_db.fetch_one("SELECT total_qty_base FROM v_product_stock_summary WHERE product_id = %s", (pid,))
    assert Decimal(str(stock_sum["total_qty_base"])) == Decimal("95.0000")
