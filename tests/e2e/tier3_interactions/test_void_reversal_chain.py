"""Tier 3: Cross-Feature Combinations Suite - POS Sale Void & Full Reversal Chain.

Coverage:
- T3-XF-03 + T3-XF-04: POS Sale -> Void (F33) -> Multi-Batch FIFO Restoration (F17) -> AR Ledger Void (F35) -> Stock Movement SALE_VOID -> Audit Trail JSON Diff (F44).
  Verifies that voiding a sale atomically reverses inventory allocations back to original batches,
  cancels associated credit ledgers, records positive delta stock movements, and generates audit trails.
"""

import pytest
import psycopg2
from decimal import Decimal
import uuid
import datetime
import json

from helpers.db_client import DBClient


def test_t3_xf_04_pos_sale_void_full_reversal_chain(test_db: DBClient):
    """T3-XF-04: Multi-batch sale voiding restores exact batch quantities, voids AR ledger, and logs audit diff."""
    loc_id = "00000000-0000-0000-0000-000000000004"
    user_id = "00000000-0000-0000-0000-000000000002"

    # 1. Setup Product
    cid = str(uuid.uuid4())
    uid = str(uuid.uuid4())
    pid = str(uuid.uuid4())
    punit_id = str(uuid.uuid4())

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Void Cat')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pieces', %s, 'COUNT')", (uid, f"P-{uuid.uuid4().hex[:4]}"))
    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
        VALUES (%s, 'SKU-VOID-04', 'Void Item', %s, %s, %s, %s)
    """, (pid, cid, uid, uid, uid))
    test_db.execute("""
        INSERT INTO product_units (id, product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, selling_price, is_base_unit)
        VALUES (%s, %s, %s, %s, 1.0000, 1.0000, 8000.00, TRUE)
    """, (punit_id, pid, uid, uid))

    # 2. Setup 2 Batches:
    # Batch 1: Received 2 days ago, qty 10 @ cost 4000
    # Batch 2: Received 1 day ago, qty 20 @ cost 5000
    b1_id = str(uuid.uuid4())
    b2_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES 
            (%s, %s, %s, 'B1-OLD', NOW() - INTERVAL '2 days', 10.0000, 10.0000, 4000.00, 'RECEIPT'),
            (%s, %s, %s, 'B2-NEW', NOW() - INTERVAL '1 days', 20.0000, 20.0000, 5000.00, 'RECEIPT')
    """, (b1_id, pid, loc_id, b2_id, pid, loc_id))

    # 3. Cashier sells 15 units @ 8,000 = 120,000 on credit (payment_status: UNPAID, customer: 'UD Subur')
    # FIFO depletion: 10 units from Batch 1, 5 units from Batch 2
    # COGS = (10 * 4,000) + (5 * 5,000) = 40,000 + 25,000 = 65,000.00
    sale_id = str(uuid.uuid4())
    sitem_id = str(uuid.uuid4())
    ledger_id = str(uuid.uuid4())
    grand_total = Decimal("120000.00")
    total_cogs = Decimal("65000.00")

    test_db.execute("""
        INSERT INTO sales (id, invoice_number, location_id, customer_name, subtotal, grand_total, paid_amount, payment_status, status, cashier_id)
        VALUES (%s, 'INV-VOID-01', %s, 'UD Subur', %s, %s, 0.00, 'UNPAID', 'COMPLETED', %s)
    """, (sale_id, loc_id, grand_total, grand_total, user_id))

    test_db.execute("""
        INSERT INTO sale_items (id, sale_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base, unit_price, subtotal, total_cogs_fifo)
        VALUES (%s, %s, %s, %s, %s, 15.0000, 1.0000, 15.0000, 8000.00, %s, %s)
    """, (sitem_id, sale_id, pid, punit_id, uid, grand_total, total_cogs))

    # Record batch allocations
    test_db.execute("""
        INSERT INTO sale_item_batch_allocations (sale_item_id, batch_id, qty_base_allocated, unit_cost_base)
        VALUES 
            (%s, %s, 10.0000, 4000.00),
            (%s, %s, 5.0000, 5000.00)
    """, (sitem_id, b1_id, sitem_id, b2_id))

    # Deplete batches
    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = 0.0000 WHERE id = %s", (b1_id,))
    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = 15.0000 WHERE id = %s", (b2_id,))

    # Create SALE stock movement (-15 units)
    test_db.execute("""
        INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
        VALUES (%s, %s, %s, 'SALE', %s, 15.0000, -15.0000, 4333.3333, 'SALE', %s, %s)
    """, (pid, b1_id, loc_id, uid, sale_id, user_id))

    # Auto-create RECEIVABLE ledger
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (id, ledger_number, ledger_type, reference_type, reference_id, counterparty_name, issue_date, total_amount, paid_amount, status, created_by)
        VALUES (%s, 'LEDGER-VOID-01', 'RECEIVABLE', 'SALE', %s, 'UD Subur', CURRENT_DATE, %s, 0.00, 'OPEN', %s)
    """, (ledger_id, sale_id, grand_total, user_id))

    # Verify pre-void state
    b1_pre = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b1_id,))
    b2_pre = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b2_id,))
    assert Decimal(str(b1_pre["remaining_qty_base"])) == Decimal("0.0000")
    assert Decimal(str(b2_pre["remaining_qty_base"])) == Decimal("15.0000")

    # 4. EXECUTE SALE VOID (F33)
    # Action steps inside ACID transaction:
    # a. Update sale status -> VOIDED
    # b. Fetch allocations and restore batches
    # c. Insert SALE_VOID stock movement (+15 units)
    # d. Update receivable ledger status -> VOID
    # e. Insert audit log record with old vs new diff
    void_reason = "Customer canceled transaction / Input error"
    with test_db.transaction() as cur:
        # a. Update sale
        cur.execute("""
            UPDATE sales 
            SET status = 'VOIDED', voided_by = %s, voided_at = NOW(), void_reason = %s
            WHERE id = %s
        """, (user_id, void_reason, sale_id))

        # b. Restore batches using allocations
        cur.execute("""
            SELECT batch_id, qty_base_allocated 
            FROM sale_item_batch_allocations
            WHERE sale_item_id = %s
        """, (sitem_id,))
        allocs = cur.fetchall()
        for a in allocs:
            cur.execute("""
                UPDATE inventory_batches 
                SET remaining_qty_base = remaining_qty_base + %s 
                WHERE id = %s
            """, (a["qty_base_allocated"], a["batch_id"]))

        # c. Record SALE_VOID movement (+15.0000)
        cur.execute("""
            INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, reference_type, reference_id, created_by)
            VALUES (%s, %s, %s, 'SALE_VOID', %s, 15.0000, 15.0000, 'SALE', %s, %s)
        """, (pid, b1_id, loc_id, uid, sale_id, user_id))

        # d. Void receivable ledger
        cur.execute("""
            UPDATE debt_receivable_ledgers 
            SET status = 'VOID', updated_at = NOW()
            WHERE reference_type = 'SALE' AND reference_id = %s
        """, (sale_id,))

        # e. Audit log entry
        old_val = json.dumps({"status": "COMPLETED"})
        new_val = json.dumps({"status": "VOIDED", "reason": void_reason})
        cur.execute("""
            INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id, old_values, new_values)
            VALUES (%s, 'admin', 'VOID_SALE', 'sales', %s, %s::jsonb, %s::jsonb)
        """, (user_id, sale_id, old_val, new_val))

    # 5. VERIFY POST-VOID INTEGRITY ASSERTIONS
    # a. Sale status is VOIDED
    sale_post = test_db.fetch_one("SELECT status, void_reason, voided_by FROM sales WHERE id = %s", (sale_id,))
    assert sale_post["status"] == "VOIDED"
    assert sale_post["void_reason"] == void_reason
    assert sale_post["voided_by"] == user_id

    # b. Batch 1 restored from 0 to 10.0000, Batch 2 restored from 15 to 20.0000
    b1_post = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b1_id,))
    b2_post = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b2_id,))
    assert Decimal(str(b1_post["remaining_qty_base"])) == Decimal("10.0000")
    assert Decimal(str(b2_post["remaining_qty_base"])) == Decimal("20.0000")

    # c. Stock Card reflects SALE_VOID movement with +15.0000
    void_mov = test_db.fetch_one("""
        SELECT movement_type, qty_base_delta, reference_id 
        FROM stock_movements 
        WHERE reference_id = %s AND movement_type = 'SALE_VOID'
    """, (sale_id,))
    assert void_mov is not None
    assert Decimal(str(void_mov["qty_base_delta"])) == Decimal("15.0000")

    # Net stock movement for this sale: -15 + 15 = 0
    sale_movs = test_db.fetch_all("SELECT qty_base_delta FROM stock_movements WHERE reference_id = %s", (sale_id,))
    net_delta = sum((Decimal(str(m["qty_base_delta"])) for m in sale_movs), Decimal("0"))
    assert net_delta == Decimal("0.0000")

    # d. Receivable ledger status is VOID
    ledger_post = test_db.fetch_one("SELECT status FROM debt_receivable_ledgers WHERE id = %s", (ledger_id,))
    assert ledger_post["status"] == "VOID"

    # e. Audit log captures the void action and JSON diff
    audit = test_db.fetch_one("SELECT action, old_values, new_values FROM audit_logs WHERE entity_id = %s", (sale_id,))
    assert audit is not None
    assert audit["action"] == "VOID_SALE"
    assert audit["new_values"]["status"] == "VOIDED"
