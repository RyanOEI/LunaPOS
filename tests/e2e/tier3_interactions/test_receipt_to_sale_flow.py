"""Tier 3: Cross-Feature Combinations Suite - Chained UoM, FIFO Receipt, POS Sale, & Stock Card.

Coverage:
- T3-XF-01: Chained UoM (F15) + FIFO Stock Receipt (F18) + POS Checkout (F29) + Perpetual Stock Card (F41).
  Verifies the end-to-end flow from receiving goods in packaging units (Dus/Pack),
  converting to base quantities with accurate unit costs, depleting via POS sales,
  and reconciling running inventory balances in stock movements.
"""

import pytest
import psycopg2
from decimal import Decimal
import uuid
import datetime

from helpers.db_client import DBClient
from helpers.unit_resolver_helper import UnitResolverHelper


def test_t3_xf_01_chained_uom_receipt_to_pos_sale_and_stock_card(test_db: DBClient):
    """T3-XF-01: Chained UoM (F15) -> FIFO Receipt (F18) -> POS Checkout (F29) -> Stock Card (F41)."""
    loc_id = "00000000-0000-0000-0000-000000000004"  # Toko Utama
    user_id = "00000000-0000-0000-0000-000000000002"  # admin

    # 1. Setup Category and Units: Base Pcs, Pack (10 Pcs), Dus (12 Pack = 120 Pcs)
    cid = str(uuid.uuid4())
    u_pcs = str(uuid.uuid4())
    u_pack = str(uuid.uuid4())
    u_dus = str(uuid.uuid4())
    pid = str(uuid.uuid4())
    pu_pcs_id = str(uuid.uuid4())
    pu_pack_id = str(uuid.uuid4())
    pu_dus_id = str(uuid.uuid4())

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Sembako Wholesale')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pieces', %s, 'COUNT')", (u_pcs, f"Pcs-{uuid.uuid4().hex[:4]}"))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pack', %s, 'PACKAGING')", (u_pack, f"Pk-{uuid.uuid4().hex[:4]}"))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Dus', %s, 'PACKAGING')", (u_dus, f"Dus-{uuid.uuid4().hex[:4]}"))

    # DAG resolver verification
    resolver = UnitResolverHelper(base_unit_id=u_pcs)
    resolver.add_conversion(u_pcs, u_pcs, Decimal("1.0000"), is_base_unit=True)
    resolver.add_conversion(u_pack, u_pcs, Decimal("10.0000"))
    resolver.add_conversion(u_dus, u_pack, Decimal("12.0000"))
    resolved_factors = resolver.resolve_all()
    assert resolved_factors[u_pcs] == Decimal("1.0000")
    assert resolved_factors[u_pack] == Decimal("10.0000")
    assert resolved_factors[u_dus] == Decimal("120.0000")

    # 2. Master Product and Product Units
    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
        VALUES (%s, 'SKU-T3-01', 'Kopi Sachet Mantap', %s, %s, %s, %s)
    """, (pid, cid, u_pcs, u_pcs, u_pcs))

    test_db.execute("""
        INSERT INTO product_units (id, product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, selling_price, is_base_unit)
        VALUES 
            (%s, %s, %s, %s, 1.0000, 1.0000, 2000.00, TRUE),
            (%s, %s, %s, %s, 10.0000, 10.0000, 19000.00, FALSE),
            (%s, %s, %s, %s, 12.0000, 120.0000, 220000.00, FALSE)
    """, (
        pu_pcs_id, pid, u_pcs, u_pcs,
        pu_pack_id, pid, u_pack, u_pcs,
        pu_dus_id, pid, u_dus, u_pack
    ))

    # 3. Stock Receipt: Receive 5 Dus @ 600,000 per Dus (Total 3,000,000)
    receipt_id = str(uuid.uuid4())
    rc_item_id = str(uuid.uuid4())
    batch_id = str(uuid.uuid4())
    qty_dus = Decimal("5.0000")
    cost_per_dus = Decimal("600000.00")
    total_receipt = qty_dus * cost_per_dus
    factor_dus = Decimal("120.0000")
    qty_base_received = qty_dus * factor_dus  # 600.0000 Pcs
    unit_cost_base = (total_receipt / qty_base_received).quantize(Decimal("0.0001"))  # 5,000.0000

    test_db.execute("""
        INSERT INTO stock_receipts (id, receipt_number, supplier_name, location_id, payment_type, total_amount, paid_amount, status, created_by)
        VALUES (%s, 'REC-T3-01', 'PT Kopi Jaya', %s, 'CASH', %s, %s, 'POSTED', %s)
    """, (receipt_id, loc_id, total_receipt, total_receipt, user_id))

    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type, source_id)
        VALUES (%s, %s, %s, 'BATCH-T3-01', NOW(), %s, %s, %s, 'RECEIPT', %s)
    """, (batch_id, pid, loc_id, qty_base_received, qty_base_received, unit_cost_base, receipt_id))

    test_db.execute("""
        INSERT INTO stock_receipt_items (id, receipt_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base, unit_cost_input, subtotal, batch_number, created_batch_id)
        VALUES (%s, %s, %s, %s, %s, %s, %s, %s, %s, %s, 'BATCH-T3-01', %s)
    """, (rc_item_id, receipt_id, pid, pu_dus_id, u_dus, qty_dus, factor_dus, qty_base_received, cost_per_dus, total_receipt, batch_id))

    test_db.execute("""
        INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
        VALUES (%s, %s, %s, 'RECEIPT', %s, %s, %s, %s, 'STOCK_RECEIPT', %s, %s)
    """, (pid, batch_id, loc_id, u_dus, qty_dus, qty_base_received, unit_cost_base, receipt_id, user_id))

    # Assert Receipt Invariants
    b_row = test_db.fetch_one("SELECT remaining_qty_base, unit_cost_base FROM inventory_batches WHERE id = %s", (batch_id,))
    assert Decimal(str(b_row["remaining_qty_base"])) == Decimal("600.0000")
    assert Decimal(str(b_row["unit_cost_base"])) == Decimal("5000.0000")

    # 4. Cashier POS Checkout:
    # Customer buys:
    # - 2 Dus (2 * 120 = 240 Pcs) @ 220,000 = 440,000
    # - 3 Pack (3 * 10 = 30 Pcs) @ 19,000 = 57,000
    # Total base qty = 270 Pcs. Subtotal = 497,000.
    sale_id = str(uuid.uuid4())
    sitem1_id = str(uuid.uuid4())
    sitem2_id = str(uuid.uuid4())
    sale_total = Decimal("497000.00")
    qty_base_sold = Decimal("270.0000")
    cogs_fifo = qty_base_sold * unit_cost_base  # 270 * 5,000 = 1,350,000.00

    test_db.execute("""
        INSERT INTO sales (id, invoice_number, location_id, customer_name, subtotal, grand_total, paid_amount, change_amount, payment_status, cashier_id)
        VALUES (%s, 'INV-T3-01', %s, 'Customer POS Retail', %s, %s, 500000.00, 3000.00, 'PAID', %s)
    """, (sale_id, loc_id, sale_total, sale_total, user_id))

    # Line item 1: 2 Dus
    test_db.execute("""
        INSERT INTO sale_items (id, sale_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base, unit_price, subtotal, total_cogs_fifo)
        VALUES (%s, %s, %s, %s, %s, 2.0000, 120.0000, 240.0000, 220000.00, 440000.00, %s)
    """, (sitem1_id, sale_id, pid, pu_dus_id, u_dus, Decimal("240.0000") * unit_cost_base))

    # Line item 2: 3 Pack
    test_db.execute("""
        INSERT INTO sale_items (id, sale_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base, unit_price, subtotal, total_cogs_fifo)
        VALUES (%s, %s, %s, %s, %s, 3.0000, 10.0000, 30.0000, 19000.00, 57000.00, %s)
    """, (sitem2_id, sale_id, pid, pu_pack_id, u_pack, Decimal("30.0000") * unit_cost_base))

    # Batch allocation & FIFO depletion
    test_db.execute("""
        INSERT INTO sale_item_batch_allocations (sale_item_id, batch_id, qty_base_allocated, unit_cost_base)
        VALUES 
            (%s, %s, 240.0000, %s),
            (%s, %s, 30.0000, %s)
    """, (sitem1_id, batch_id, unit_cost_base, sitem2_id, batch_id, unit_cost_base))

    test_db.execute("""
        UPDATE inventory_batches
        SET remaining_qty_base = remaining_qty_base - %s
        WHERE id = %s
    """, (qty_base_sold, batch_id))

    test_db.execute("""
        INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
        VALUES (%s, %s, %s, 'SALE', %s, %s, %s, %s, 'SALE', %s, %s)
    """, (pid, batch_id, loc_id, u_pcs, qty_base_sold, -qty_base_sold, unit_cost_base, sale_id, user_id))

    # 5. Assert Inventory State & Stock Card Reconciliation
    b_after = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (batch_id,))
    assert Decimal(str(b_after["remaining_qty_base"])) == Decimal("330.0000")  # 600 - 270 = 330

    # Stock Card chronologically:
    # 1. RECEIPT: delta = +600.0000
    # 2. SALE: delta = -270.0000
    # Running balance = 330.0000
    movements = test_db.fetch_all("""
        SELECT movement_type, qty_base_delta, unit_cost_base, reference_type
        FROM stock_movements
        WHERE product_id = %s AND location_id = %s
        ORDER BY created_at ASC, id ASC
    """, (pid, loc_id))

    assert len(movements) == 2
    assert movements[0]["movement_type"] == "RECEIPT"
    assert Decimal(str(movements[0]["qty_base_delta"])) == Decimal("600.0000")
    assert movements[1]["movement_type"] == "SALE"
    assert Decimal(str(movements[1]["qty_base_delta"])) == Decimal("-270.0000")

    running_balance = sum((Decimal(str(m["qty_base_delta"])) for m in movements), Decimal("0"))
    assert running_balance == Decimal("330.0000")
