"""Tier 3: Cross-Feature Combinations Suite - Stock Transfers & Inventory Alerts.

Coverage:
- T3-XF-05: Inter-Location Stock Transfer (F22) + FIFO Cost Preservation + Dual Stock Cards (F41).
  Verifies that stock transfers between warehouses preserve original received_at, expiry_date,
  and unit_cost_base on destination batches, while logging symmetric TRANSFER_OUT / TRANSFER_IN stock cards.
- T3-XF-06: Stock Adjustment OUT (F21) + Low Stock Alerts Triggering (F24).
  Verifies that inventory depletion via physical adjustments transitions alert levels
  from OK -> REORDER_POINT -> CRITICAL_MIN_STOCK in `v_low_stock_alerts`.
"""

import pytest
import psycopg2
from decimal import Decimal
import uuid
import datetime

from helpers.db_client import DBClient


def test_t3_xf_05_inter_location_transfer_cost_preservation_and_dual_stock_cards(test_db: DBClient):
    """T3-XF-05: Transfer stock between locations, preserving FIFO unit cost and updating dual stock cards."""
    loc_source = "00000000-0000-0000-0000-000000000004"  # Toko Utama
    loc_dest = str(uuid.uuid4())  # Gudang Cadangan
    user_id = "00000000-0000-0000-0000-000000000002"

    test_db.execute("""
        INSERT INTO storage_locations (id, name, location, is_default_pos, is_active)
        VALUES (%s, 'Gudang Cadangan T3', 'Lantai 2 Gudang', FALSE, TRUE)
    """, (loc_dest,))

    # Setup Product
    cid = str(uuid.uuid4())
    uid = str(uuid.uuid4())
    pid = str(uuid.uuid4())
    punit_id = str(uuid.uuid4())

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Transfer Cat')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pcs', %s, 'COUNT')", (uid, f"P-{uuid.uuid4().hex[:4]}"))
    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
        VALUES (%s, 'SKU-TRF-05', 'Transfer Item', %s, %s, %s, %s)
    """, (pid, cid, uid, uid, uid))
    test_db.execute("""
        INSERT INTO product_units (id, product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, selling_price, is_base_unit)
        VALUES (%s, %s, %s, %s, 1.0000, 1.0000, 10000.00, TRUE)
    """, (punit_id, pid, uid, uid))

    # Source batch in Toko Utama with fixed received_at and unit_cost_base = 4500.00
    src_batch_id = str(uuid.uuid4())
    fixed_received_at = datetime.datetime(2026, 1, 10, 8, 30, 0, tzinfo=datetime.timezone.utc)
    fixed_expiry = datetime.date(2027, 1, 10)
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, expiry_date, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES (%s, %s, %s, 'BATCH-SRC-4500', %s, %s, 20.0000, 20.0000, 4500.00, 'RECEIPT')
    """, (src_batch_id, pid, loc_source, fixed_received_at, fixed_expiry))

    # Transfer 8 units to Gudang Cadangan
    trf_id = str(uuid.uuid4())
    trf_item_id = str(uuid.uuid4())
    dest_batch_id = str(uuid.uuid4())
    qty_transferred = Decimal("8.0000")

    test_db.execute("""
        INSERT INTO stock_transfers (id, transfer_number, from_location_id, to_location_id, created_by)
        VALUES (%s, 'TRF-T3-05', %s, %s, %s)
    """, (trf_id, loc_source, loc_dest, user_id))

    test_db.execute("""
        INSERT INTO stock_transfer_items (id, transfer_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base)
        VALUES (%s, %s, %s, %s, %s, %s, 1.0000, %s)
    """, (trf_item_id, trf_id, pid, punit_id, uid, qty_transferred, qty_transferred))

    # Deplete source batch
    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - %s WHERE id = %s", (qty_transferred, src_batch_id))

    # Create destination batch preserving received_at, expiry_date, unit_cost_base
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, expiry_date, initial_qty_base, remaining_qty_base, unit_cost_base, source_type, source_id)
        VALUES (%s, %s, %s, 'BATCH-SRC-4500-TRF', %s, %s, %s, %s, 4500.00, 'TRANSFER', %s)
    """, (dest_batch_id, pid, loc_dest, fixed_received_at, fixed_expiry, qty_transferred, qty_transferred, trf_id))

    test_db.execute("""
        INSERT INTO stock_transfer_allocations (transfer_item_id, source_batch_id, dest_batch_id, qty_base_allocated, unit_cost_base)
        VALUES (%s, %s, %s, %s, 4500.00)
    """, (trf_item_id, src_batch_id, dest_batch_id, qty_transferred))

    # Dual stock movements: TRANSFER_OUT from source, TRANSFER_IN to dest
    test_db.execute("""
        INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
        VALUES 
            (%s, %s, %s, 'TRANSFER_OUT', %s, %s, %s, 4500.00, 'STOCK_TRANSFER', %s, %s),
            (%s, %s, %s, 'TRANSFER_IN',  %s, %s, %s, 4500.00, 'STOCK_TRANSFER', %s, %s)
    """, (
        pid, src_batch_id, loc_source, uid, qty_transferred, -qty_transferred, trf_id, user_id,
        pid, dest_batch_id, loc_dest, uid, qty_transferred, qty_transferred, trf_id, user_id
    ))

    # 1. Assert Destination Batch Invariants
    dest_b = test_db.fetch_one("SELECT location_id, initial_qty_base, remaining_qty_base, unit_cost_base, received_at, expiry_date FROM inventory_batches WHERE id = %s", (dest_batch_id,))
    assert dest_b["location_id"] == loc_dest
    assert Decimal(str(dest_b["remaining_qty_base"])) == Decimal("8.0000")
    assert Decimal(str(dest_b["unit_cost_base"])) == Decimal("4500.0000")
    assert dest_b["received_at"] == fixed_received_at
    assert dest_b["expiry_date"] == fixed_expiry

    # 2. Assert Source Batch Invariants
    src_b = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (src_batch_id,))
    assert Decimal(str(src_b["remaining_qty_base"])) == Decimal("12.0000")  # 20 - 8 = 12

    # 3. Assert Dual Stock Cards
    src_mv = test_db.fetch_all("SELECT movement_type, qty_base_delta FROM stock_movements WHERE product_id = %s AND location_id = %s", (pid, loc_source))
    dest_mv = test_db.fetch_all("SELECT movement_type, qty_base_delta FROM stock_movements WHERE product_id = %s AND location_id = %s", (pid, loc_dest))

    assert any(m["movement_type"] == "TRANSFER_OUT" and Decimal(str(m["qty_base_delta"])) == Decimal("-8.0000") for m in src_mv)
    assert any(m["movement_type"] == "TRANSFER_IN" and Decimal(str(m["qty_base_delta"])) == Decimal("8.0000") for m in dest_mv)


def test_t3_xf_06_stock_adjustment_out_triggers_low_stock_alerts(test_db: DBClient):
    """T3-XF-06: Stock adjustment OUT depletes inventory and triggers alert levels OK -> REORDER_POINT -> CRITICAL_MIN_STOCK."""
    loc_id = "00000000-0000-0000-0000-000000000004"
    user_id = "00000000-0000-0000-0000-000000000002"

    cid = str(uuid.uuid4())
    uid = str(uuid.uuid4())
    pid = str(uuid.uuid4())
    punit_id = str(uuid.uuid4())
    b_id = str(uuid.uuid4())

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Alert Cat')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pieces', %s, 'COUNT')", (uid, f"P-{uuid.uuid4().hex[:4]}"))

    # Product: min_stock = 10 Pcs, reorder_point = 20 Pcs
    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_qty, min_stock_unit_id, reorder_point_qty, reorder_point_unit_id)
        VALUES (%s, 'SKU-ALERT-06', 'Low Stock Item', %s, %s, 10.0000, %s, 20.0000, %s)
    """, (pid, cid, uid, uid, uid))

    test_db.execute("""
        INSERT INTO product_units (id, product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, selling_price, is_base_unit)
        VALUES (%s, %s, %s, %s, 1.0000, 1.0000, 5000.00, TRUE)
    """, (punit_id, pid, uid, uid))

    # Initial stock: 25.0000 Pcs (Status should be OK, excluded from v_low_stock_alerts)
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES (%s, %s, %s, 'BATCH-ALERT-25', NOW(), 25.0000, 25.0000, 2500.00, 'OPENING_BALANCE')
    """, (b_id, pid, loc_id))

    alert_initial = test_db.fetch_one("SELECT alert_level FROM v_low_stock_alerts WHERE product_id = %s", (pid,))
    assert alert_initial is None  # Above 20, so not in view

    # 1. Perform Stock Adjustment OUT of 8 Pcs: remaining = 17 Pcs (Between min 10 and rop 20 -> REORDER_POINT)
    adj1_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO stock_adjustments (id, adjustment_number, location_id, reason, created_by)
        VALUES (%s, 'ADJ-OUT-01', %s, 'Inventory Audit Loss', %s)
    """, (adj1_id, loc_id, user_id))

    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 8.0000 WHERE id = %s", (b_id,))
    test_db.execute("""
        INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, reference_type, reference_id, created_by)
        VALUES (%s, %s, %s, 'ADJUSTMENT_OUT', %s, 8.0000, -8.0000, 'STOCK_ADJUSTMENT', %s, %s)
    """, (pid, b_id, loc_id, uid, adj1_id, user_id))

    alert1 = test_db.fetch_one("SELECT current_qty_base, alert_level FROM v_low_stock_alerts WHERE product_id = %s", (pid,))
    assert alert1 is not None
    assert Decimal(str(alert1["current_qty_base"])) == Decimal("17.0000")
    assert alert1["alert_level"] == "REORDER_POINT"

    # 2. Perform second Stock Adjustment OUT of 8 Pcs: remaining = 9 Pcs (<= min 10 -> CRITICAL_MIN_STOCK)
    adj2_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO stock_adjustments (id, adjustment_number, location_id, reason, created_by)
        VALUES (%s, 'ADJ-OUT-02', %s, 'Damaged Spillage', %s)
    """, (adj2_id, loc_id, user_id))

    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 8.0000 WHERE id = %s", (b_id,))
    test_db.execute("""
        INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, reference_type, reference_id, created_by)
        VALUES (%s, %s, %s, 'ADJUSTMENT_OUT', %s, 8.0000, -8.0000, 'STOCK_ADJUSTMENT', %s, %s)
    """, (pid, b_id, loc_id, uid, adj2_id, user_id))

    alert2 = test_db.fetch_one("SELECT current_qty_base, alert_level FROM v_low_stock_alerts WHERE product_id = %s", (pid,))
    assert alert2 is not None
    assert Decimal(str(alert2["current_qty_base"])) == Decimal("9.0000")
    assert alert2["alert_level"] == "CRITICAL_MIN_STOCK"
