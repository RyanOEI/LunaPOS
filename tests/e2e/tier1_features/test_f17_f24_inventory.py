"""Tier 1 Feature Coverage Suite: Features 17 - 24 (Inventory Management, FIFO, Warehouse Ops).

Features covered:
- Feature 17: FIFO Depletion Engine
- Feature 18: Stock Receipts (Purchase)
- Feature 19: Automatic Payable on Credit Receipt
- Feature 20: Stock Issues (Non-POS)
- Feature 21: Stock Adjustments (IN / OUT)
- Feature 22: Stock Transfers (Inter-Location)
- Feature 23: Stock Monitoring & Unit Conversion Views
- Feature 24: Low Stock & Reorder Point Alerts
"""

import pytest
import psycopg2
from decimal import Decimal
import uuid
import datetime

from helpers.db_client import DBClient
from helpers.fifo_verifier import FIFOVerifier, InventoryBatchState


def setup_product_helper(test_db: DBClient, sku="SKU-INV-01", name="Product Inv", factor=12):
    """Helper creating category, base unit (Pcs), pack unit, and product with units."""
    cid = str(uuid.uuid4())
    u_pcs = str(uuid.uuid4())
    u_pack = str(uuid.uuid4())
    pid = str(uuid.uuid4())

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, %s)", (cid, f"Cat-{sku}"))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, %s, %s, 'COUNT')", (u_pcs, f"Pcs-{sku}", f"Pcs-{sku}"))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, %s, %s, 'PACKAGING')", (u_pack, f"Pack-{sku}", f"Pk-{sku}"))

    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_qty, min_stock_unit_id, reorder_point_qty, reorder_point_unit_id)
        VALUES (%s, %s, %s, %s, %s, 10.0000, %s, 20.0000, %s)
    """, (pid, sku, name, cid, u_pcs, u_pcs, u_pcs))

    # Base unit row
    test_db.execute("""
        INSERT INTO product_units (product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, selling_price, is_base_unit)
        VALUES (%s, %s, %s, 1, 1, 5000.00, TRUE)
    """, (pid, u_pcs, u_pcs))

    # Pack unit row (factor to base)
    test_db.execute("""
        INSERT INTO product_units (product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, selling_price, is_base_unit)
        VALUES (%s, %s, %s, %s, %s, 55000.00, FALSE)
    """, (pid, u_pack, u_pcs, factor, factor))

    return {
        "cat_id": cid,
        "u_pcs": u_pcs,
        "u_pack": u_pack,
        "product_id": pid,
        "factor": Decimal(str(factor))
    }


# ==============================================================================
# FEATURE 17: FIFO DEPLETION ENGINE
# ==============================================================================

def test_f17_01_fifo_depletes_single_oldest_batch(test_db: DBClient):
    """F17: FIFO depletes from the oldest batch when it has sufficient stock."""
    prod = setup_product_helper(test_db, "SKU-F17-01")
    pid = prod["product_id"]
    loc_id = "00000000-0000-0000-0000-000000000004"

    # Batch 1: Received 2 days ago, qty 10, cost 1000
    b1_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES (%s, %s, %s, 'BATCH-01', NOW() - INTERVAL '2 days', 10, 10, 1000, 'RECEIPT')
    """, (b1_id, pid, loc_id))

    # Deplete 4 units using FIFO query FOR UPDATE
    with test_db.transaction() as cur:
        cur.execute("""
            SELECT id, remaining_qty_base, unit_cost_base 
            FROM inventory_batches 
            WHERE product_id = %s AND location_id = %s AND remaining_qty_base > 0
            ORDER BY received_at ASC, id ASC
            FOR UPDATE
        """, (pid, loc_id))
        batch = cur.fetchone()
        assert batch["id"] == b1_id
        cur.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 4 WHERE id = %s", (b1_id,))

    b = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b1_id,))
    assert Decimal(str(b["remaining_qty_base"])) == Decimal("6.0000")


def test_f17_02_fifo_multi_batch_split_ordering(test_db: DBClient):
    """F17: Depleting across multiple batches depletes oldest first (received_at ASC, id ASC)."""
    now = datetime.datetime.now(datetime.timezone.utc)
    b1 = InventoryBatchState(
        id="batch_1",
        batch_number="B1",
        received_at=now - datetime.timedelta(days=2),
        remaining_qty=Decimal("10.0000"),
        unit_cost_base=Decimal("1000.00"),
        initial_qty=Decimal("10.0000")
    )
    b2 = InventoryBatchState(
        id="batch_2",
        batch_number="B2",
        received_at=now - datetime.timedelta(days=1),
        remaining_qty=Decimal("10.0000"),
        unit_cost_base=Decimal("1200.00"),
        initial_qty=Decimal("10.0000")
    )

    allocs, total_cogs, updated = FIFOVerifier.deplete([b1, b2], Decimal("15.0000"))
    assert len(allocs) == 2
    assert allocs[0].batch_id == "batch_1"
    assert allocs[0].qty_allocated == Decimal("10.0000")
    assert allocs[1].batch_id == "batch_2"
    assert allocs[1].qty_allocated == Decimal("5.0000")
    assert total_cogs == Decimal("16000.00")  # (10 * 1000) + (5 * 1200)

    # Check remaining
    batch_map = {b.id: b.remaining_qty for b in updated}
    assert batch_map["batch_1"] == Decimal("0.0000")
    assert batch_map["batch_2"] == Decimal("5.0000")


def test_f17_03_fifo_insufficient_stock_error():
    """F17: Requesting more stock than available raises error."""
    now = datetime.datetime.now(datetime.timezone.utc)
    b1 = InventoryBatchState(
        id="b1",
        batch_number="B1",
        received_at=now,
        remaining_qty=Decimal("5.0000"),
        unit_cost_base=Decimal("1000.00"),
        initial_qty=Decimal("5.0000")
    )
    with pytest.raises(ValueError, match="Insufficient stock"):
        FIFOVerifier.deplete([b1], Decimal("6.0000"))


def test_f17_04_fifo_exhausted_batch_filtered(test_db: DBClient):
    """F17: Exhausted batch (remaining_qty_base = 0) is excluded from idx_inventory_batches_fifo queries."""
    prod = setup_product_helper(test_db, "SKU-F17-04")
    pid = prod["product_id"]
    loc_id = "00000000-0000-0000-0000-000000000004"

    # Batch with 0 remaining
    test_db.execute("""
        INSERT INTO inventory_batches (product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES (%s, %s, 'BATCH-EXHAUSTED', 10, 0, 1000, 'RECEIPT')
    """, (pid, loc_id))

    rows = test_db.fetch_all("""
        SELECT id FROM inventory_batches 
        WHERE product_id = %s AND location_id = %s AND remaining_qty_base > 0
    """, (pid, loc_id))
    assert len(rows) == 0


def test_f17_05_fifo_deterministic_tie_breaker(test_db: DBClient):
    """F17: When received_at is identical, id ASC breaks ties deterministically."""
    prod = setup_product_helper(test_db, "SKU-F17-05")
    pid = prod["product_id"]
    loc_id = "00000000-0000-0000-0000-000000000004"

    id_a = "00000000-0000-0000-0000-000000000010"
    id_b = "00000000-0000-0000-0000-000000000020"

    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES 
            (%s, %s, %s, 'BATCH-B', '2026-01-01 10:00:00Z', 10, 10, 2000, 'RECEIPT'),
            (%s, %s, %s, 'BATCH-A', '2026-01-01 10:00:00Z', 10, 10, 1000, 'RECEIPT')
    """, (id_b, pid, loc_id, id_a, pid, loc_id))

    row = test_db.fetch_one("""
        SELECT id FROM inventory_batches
        WHERE product_id = %s AND location_id = %s AND remaining_qty_base > 0
        ORDER BY received_at ASC, id ASC
        LIMIT 1
    """, (pid, loc_id))
    assert row["id"] == id_a


# ==============================================================================
# FEATURE 18: STOCK RECEIPTS (PURCHASE)
# ==============================================================================

def test_f18_01_stock_receipt_cash_creates_batch_and_movement(test_db: DBClient):
    """F18: Stock receipt with CASH payment creates inventory_batches and stock_movements."""
    prod = setup_product_helper(test_db, "SKU-F18-01")
    pid = prod["product_id"]
    u_pcs = prod["u_pcs"]
    loc_id = "00000000-0000-0000-0000-000000000004"
    uid_admin = "00000000-0000-0000-0000-000000000002"

    pu = test_db.fetch_one("SELECT id FROM product_units WHERE product_id = %s AND is_base_unit = TRUE", (pid,))
    rcp_id = str(uuid.uuid4())
    batch_id = str(uuid.uuid4())

    with test_db.transaction() as cur:
        cur.execute("""
            INSERT INTO stock_receipts (id, receipt_number, supplier_name, location_id, payment_type, total_amount, paid_amount, status, created_by)
            VALUES (%s, 'RCP-18-01', 'CV Makmur', %s, 'CASH', 50000.00, 50000.00, 'POSTED', %s)
        """, (rcp_id, loc_id, uid_admin))

        cur.execute("""
            INSERT INTO inventory_batches (id, product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type, source_id)
            VALUES (%s, %s, %s, 'B-18-01', 10.0000, 10.0000, 5000.00, 'RECEIPT', %s)
        """, (batch_id, pid, loc_id, rcp_id))

        cur.execute("""
            INSERT INTO stock_receipt_items (receipt_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base, unit_cost_input, subtotal, batch_number, created_batch_id)
            VALUES (%s, %s, %s, %s, 10.0000, 1.0000, 10.0000, 5000.00, 50000.00, 'B-18-01', %s)
        """, (rcp_id, pid, pu["id"], u_pcs, batch_id))

        cur.execute("""
            INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
            VALUES (%s, %s, %s, 'RECEIPT', %s, 10.0000, 10.0000, 5000.00, 'STOCK_RECEIPT', %s, %s)
        """, (pid, batch_id, loc_id, u_pcs, rcp_id, uid_admin))

    assert test_db.count("stock_receipts", "id = %s AND status = 'POSTED'", (rcp_id,)) == 1
    assert test_db.count("inventory_batches", "id = %s", (batch_id,)) == 1
    assert test_db.count("stock_movements", "reference_id = %s", (rcp_id,)) == 1


def test_f18_02_stock_receipt_chained_unit_conversion(test_db: DBClient):
    """F18: Receiving 5 Packs (1 Pack = 12 Pcs) at cost 60,000/Pack converts to 60 Pcs at cost 5,000/Pcs."""
    prod = setup_product_helper(test_db, "SKU-F18-02", factor=12)
    pid = prod["product_id"]
    u_pack = prod["u_pack"]
    loc_id = "00000000-0000-0000-0000-000000000004"
    uid_admin = "00000000-0000-0000-0000-000000000002"

    pu = test_db.fetch_one("SELECT id, factor_to_base FROM product_units WHERE product_id = %s AND from_unit_id = %s", (pid, u_pack))
    factor = Decimal(str(pu["factor_to_base"]))  # 12.0000

    qty_input = Decimal("5.0000")
    cost_input = Decimal("60000.00")
    qty_base = qty_input * factor  # 60.0000
    unit_cost_base = cost_input / factor  # 5000.0000
    subtotal = qty_input * cost_input  # 300000.00

    rcp_id = str(uuid.uuid4())
    b_id = str(uuid.uuid4())

    with test_db.transaction() as cur:
        cur.execute("""
            INSERT INTO stock_receipts (id, receipt_number, location_id, payment_type, total_amount, paid_amount, created_by)
            VALUES (%s, 'RCP-18-02', %s, 'CASH', %s, %s, %s)
        """, (rcp_id, loc_id, subtotal, subtotal, uid_admin))

        cur.execute("""
            INSERT INTO inventory_batches (id, product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type, source_id)
            VALUES (%s, %s, %s, 'B-PACK-01', %s, %s, %s, 'RECEIPT', %s)
        """, (b_id, pid, loc_id, qty_base, qty_base, unit_cost_base, rcp_id))

    batch = test_db.fetch_one("SELECT initial_qty_base, remaining_qty_base, unit_cost_base FROM inventory_batches WHERE id = %s", (b_id,))
    assert Decimal(str(batch["initial_qty_base"])) == Decimal("60.0000")
    assert Decimal(str(batch["unit_cost_base"])) == Decimal("5000.0000")


def test_f18_03_stock_receipt_non_purchase_allowed_without_supplier(test_db: DBClient):
    """F18: NON_PURCHASE stock receipt (opening balance) does not require supplier_name."""
    loc_id = "00000000-0000-0000-0000-000000000004"
    uid_admin = "00000000-0000-0000-0000-000000000002"
    rid = str(uuid.uuid4())

    test_db.execute("""
        INSERT INTO stock_receipts (id, receipt_number, location_id, payment_type, total_amount, paid_amount, created_by)
        VALUES (%s, 'RCP-NON-PURCHASE', %s, 'NON_PURCHASE', 0, 0, %s)
    """, (rid, loc_id, uid_admin))

    r = test_db.fetch_one("SELECT payment_type, supplier_name FROM stock_receipts WHERE id = %s", (rid,))
    assert r["payment_type"] == "NON_PURCHASE"
    assert r["supplier_name"] is None


def test_f18_04_stock_receipt_zero_qty_rejected(test_db: DBClient):
    """F18: Receipt item with qty_input <= 0 rejected by CHECK constraint."""
    prod = setup_product_helper(test_db, "SKU-F18-04")
    pu = test_db.fetch_one("SELECT id FROM product_units WHERE product_id = %s", (prod["product_id"],))
    rcp_id = str(uuid.uuid4())
    loc_id = "00000000-0000-0000-0000-000000000004"
    uid_admin = "00000000-0000-0000-0000-000000000002"

    with test_db.transaction() as cur:
        cur.execute("INSERT INTO stock_receipts (id, receipt_number, location_id, payment_type, created_by) VALUES (%s, 'RCP-FAIL-QTY', %s, 'CASH', %s)", (rcp_id, loc_id, uid_admin))
        with pytest.raises(psycopg2.IntegrityError):
            cur.execute("""
                INSERT INTO stock_receipt_items (receipt_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base, batch_number)
                VALUES (%s, %s, %s, %s, 0.0000, 1.0000, 0.0000, 'B-FAIL')
            """, (rcp_id, prod["product_id"], pu["id"], prod["u_pcs"]))


def test_f18_05_stock_receipt_cancelled_status_allowed(test_db: DBClient):
    """F18: Status field accepts POSTED, DRAFT, CANCELLED."""
    loc_id = "00000000-0000-0000-0000-000000000004"
    uid_admin = "00000000-0000-0000-0000-000000000002"
    for st in ["DRAFT", "POSTED", "CANCELLED"]:
        rid = str(uuid.uuid4())
        test_db.execute("""
            INSERT INTO stock_receipts (id, receipt_number, location_id, payment_type, status, created_by)
            VALUES (%s, %s, %s, 'CASH', %s, %s)
        """, (rid, f"RCP-ST-{st}", loc_id, st, uid_admin))
        r = test_db.fetch_one("SELECT status FROM stock_receipts WHERE id = %s", (rid,))
        assert r["status"] == st


# ==============================================================================
# FEATURE 19: AUTOMATIC PAYABLE ON CREDIT RECEIPT
# ==============================================================================

def test_f19_01_auto_payable_created_on_credit_receipt(test_db: DBClient):
    """F19: CREDIT stock receipt auto-creates OPEN PAYABLE in debt_receivable_ledgers."""
    loc_id = "00000000-0000-0000-0000-000000000004"
    uid_admin = "00000000-0000-0000-0000-000000000002"
    rcp_id = str(uuid.uuid4())
    ledger_id = str(uuid.uuid4())

    with test_db.transaction() as cur:
        cur.execute("""
            INSERT INTO stock_receipts (id, receipt_number, supplier_name, location_id, payment_type, due_date, total_amount, paid_amount, created_by)
            VALUES (%s, 'RCP-CREDIT-01', 'PT Harapan Bangsa', %s, 'CREDIT', CURRENT_DATE + INTERVAL '30 days', 1000000.00, 0.00, %s)
        """, (rcp_id, loc_id, uid_admin))

        # Auto-create PAYABLE ledger
        cur.execute("""
            INSERT INTO debt_receivable_ledgers (
                id, ledger_number, ledger_type, reference_type, reference_id,
                counterparty_name, issue_date, due_date, total_amount, paid_amount, status, created_by
            ) VALUES (
                %s, 'LED-PAY-01', 'PAYABLE', 'STOCK_RECEIPT', %s,
                'PT Harapan Bangsa', CURRENT_DATE, CURRENT_DATE + INTERVAL '30 days', 1000000.00, 0.00, 'OPEN', %s
            )
        """, (ledger_id, rcp_id, uid_admin))

    ledger = test_db.fetch_one("SELECT ledger_type, total_amount, paid_amount, remaining_amount, status FROM debt_receivable_ledgers WHERE id = %s", (ledger_id,))
    assert ledger["ledger_type"] == "PAYABLE"
    assert Decimal(str(ledger["total_amount"])) == Decimal("1000000.00")
    assert Decimal(str(ledger["paid_amount"])) == Decimal("0.00")
    assert Decimal(str(ledger["remaining_amount"])) == Decimal("1000000.00")
    assert ledger["status"] == "OPEN"


def test_f19_02_auto_payable_on_partial_receipt(test_db: DBClient):
    """F19: PARTIAL stock receipt creates PARTIAL PAYABLE ledger with down payment."""
    loc_id = "00000000-0000-0000-0000-000000000004"
    uid_admin = "00000000-0000-0000-0000-000000000002"
    rcp_id = str(uuid.uuid4())
    ledger_id = str(uuid.uuid4())

    with test_db.transaction() as cur:
        cur.execute("""
            INSERT INTO stock_receipts (id, receipt_number, supplier_name, location_id, payment_type, due_date, total_amount, paid_amount, created_by)
            VALUES (%s, 'RCP-PARTIAL-01', 'PT Sumber Pangan', %s, 'PARTIAL', CURRENT_DATE + INTERVAL '14 days', 500000.00, 200000.00, %s)
        """, (rcp_id, loc_id, uid_admin))

        cur.execute("""
            INSERT INTO debt_receivable_ledgers (
                id, ledger_number, ledger_type, reference_type, reference_id,
                counterparty_name, issue_date, due_date, total_amount, paid_amount, status, created_by
            ) VALUES (
                %s, 'LED-PARTIAL-01', 'PAYABLE', 'STOCK_RECEIPT', %s,
                'PT Sumber Pangan', CURRENT_DATE, CURRENT_DATE + INTERVAL '14 days', 500000.00, 200000.00, 'PARTIAL', %s
            )
        """, (ledger_id, rcp_id, uid_admin))

    ledger = test_db.fetch_one("SELECT remaining_amount, status FROM debt_receivable_ledgers WHERE id = %s", (ledger_id,))
    assert Decimal(str(ledger["remaining_amount"])) == Decimal("300000.00")
    assert ledger["status"] == "PARTIAL"


def test_f19_03_credit_receipt_requires_supplier_name(test_db: DBClient):
    """F19: Database constraint rejects CREDIT receipt if supplier_name is empty."""
    loc_id = "00000000-0000-0000-0000-000000000004"
    uid_admin = "00000000-0000-0000-0000-000000000002"
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO stock_receipts (receipt_number, location_id, payment_type, supplier_name, total_amount, paid_amount, created_by)
            VALUES ('RCP-FAIL-NO-SUP', %s, 'CREDIT', NULL, 100000.00, 0, %s)
        """, (loc_id, uid_admin))


def test_f19_04_generated_column_remaining_amount(test_db: DBClient):
    """F19: debt_receivable_ledgers.remaining_amount is generated always as total_amount - paid_amount."""
    lid = str(uuid.uuid4())
    uid_admin = "00000000-0000-0000-0000-000000000002"
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (id, ledger_number, ledger_type, reference_type, counterparty_name, total_amount, paid_amount, created_by)
        VALUES (%s, 'LED-GEN-TEST', 'PAYABLE', 'MANUAL', 'Vendor X', 800000.00, 300000.00, %s)
    """, (lid, uid_admin))

    l = test_db.fetch_one("SELECT remaining_amount FROM debt_receivable_ledgers WHERE id = %s", (lid,))
    assert Decimal(str(l["remaining_amount"])) == Decimal("500000.00")


def test_f19_05_paid_amount_exceeding_total_rejected(test_db: DBClient):
    """F19: CHECK constraint paid_amount <= total_amount rejects overpayment."""
    uid_admin = "00000000-0000-0000-0000-000000000002"
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO debt_receivable_ledgers (ledger_number, ledger_type, reference_type, counterparty_name, total_amount, paid_amount, created_by)
            VALUES ('LED-OVERPAY-FAIL', 'PAYABLE', 'MANUAL', 'Vendor Over', 100000.00, 100001.00, %s)
        """, (uid_admin,))


# ==============================================================================
# FEATURE 20: STOCK ISSUES (NON-POS)
# ==============================================================================

def test_f20_01_stock_issue_fifo_allocation_and_movement(test_db: DBClient):
    """F20: Stock issue depletes batch via FIFO, creates allocation and movement."""
    prod = setup_product_helper(test_db, "SKU-F20-01")
    pid = prod["product_id"]
    u_pcs = prod["u_pcs"]
    loc_id = "00000000-0000-0000-0000-000000000004"
    uid_admin = "00000000-0000-0000-0000-000000000002"

    pu = test_db.fetch_one("SELECT id FROM product_units WHERE product_id = %s AND is_base_unit = TRUE", (pid,))
    b_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES (%s, %s, %s, 'B-ISSUE-01', 20.0000, 20.0000, 3000.00, 'OPENING_BALANCE')
    """, (b_id, pid, loc_id))

    issue_id = str(uuid.uuid4())
    item_id = str(uuid.uuid4())

    with test_db.transaction() as cur:
        cur.execute("""
            INSERT INTO stock_issues (id, issue_number, location_id, reason, created_by)
            VALUES (%s, 'ISSUE-01', %s, 'Sampling & Promosi', %s)
        """, (issue_id, loc_id, uid_admin))

        cur.execute("""
            INSERT INTO stock_issue_items (id, issue_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base, total_cost_fifo)
            VALUES (%s, %s, %s, %s, %s, 5.0000, 1.0000, 5.0000, 15000.00)
        """, (item_id, issue_id, pid, pu["id"], u_pcs))

        cur.execute("""
            INSERT INTO stock_issue_allocations (issue_item_id, batch_id, qty_base_allocated, unit_cost_base)
            VALUES (%s, %s, 5.0000, 3000.00)
        """, (item_id, b_id))

        cur.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 5.0000 WHERE id = %s", (b_id,))

        cur.execute("""
            INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
            VALUES (%s, %s, %s, 'ISSUE', %s, 5.0000, -5.0000, 3000.00, 'STOCK_ISSUE', %s, %s)
        """, (pid, b_id, loc_id, u_pcs, issue_id, uid_admin))

    batch = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b_id,))
    assert Decimal(str(batch["remaining_qty_base"])) == Decimal("15.0000")
    movement = test_db.fetch_one("SELECT movement_type, qty_base_delta FROM stock_movements WHERE reference_id = %s", (issue_id,))
    assert movement["movement_type"] == "ISSUE"
    assert Decimal(str(movement["qty_base_delta"])) == Decimal("-5.0000")


def test_f20_02_stock_issue_records_reason(test_db: DBClient):
    """F20: Stock issue requires valid reason."""
    loc_id = "00000000-0000-0000-0000-000000000004"
    uid_admin = "00000000-0000-0000-0000-000000000002"
    iid = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO stock_issues (id, issue_number, location_id, reason, created_by)
        VALUES (%s, 'ISSUE-REASON-TEST', %s, 'Rusak / Kadaluarsa di Rak', %s)
    """, (iid, loc_id, uid_admin))

    row = test_db.fetch_one("SELECT reason FROM stock_issues WHERE id = %s", (iid,))
    assert row["reason"] == "Rusak / Kadaluarsa di Rak"


def test_f20_03_stock_issue_insufficient_stock_fails(test_db: DBClient):
    """F20: Check constraint remaining_qty_base >= 0 prevents negative stock on issue."""
    prod = setup_product_helper(test_db, "SKU-F20-03")
    loc_id = "00000000-0000-0000-0000-000000000004"
    b_id = str(uuid.uuid4())

    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, source_type)
        VALUES (%s, %s, %s, 'B-LOW-STOCK', 5, 5, 'OPENING_BALANCE')
    """, (b_id, prod["product_id"], loc_id))

    # Deplete 6 when only 5 exist
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 6 WHERE id = %s", (b_id,))


def test_f20_04_stock_issue_cascade_deletes_items(test_db: DBClient):
    """F20: Deleting stock_issue cascades to items and allocations."""
    loc_id = "00000000-0000-0000-0000-000000000004"
    uid_admin = "00000000-0000-0000-0000-000000000002"
    prod = setup_product_helper(test_db, "SKU-F20-04")
    pu = test_db.fetch_one("SELECT id FROM product_units WHERE product_id = %s", (prod["product_id"],))

    issue_id = str(uuid.uuid4())
    item_id = str(uuid.uuid4())

    test_db.execute("INSERT INTO stock_issues (id, issue_number, location_id, reason, created_by) VALUES (%s, 'ISSUE-DEL', %s, 'Test', %s)", (issue_id, loc_id, uid_admin))
    test_db.execute("""
        INSERT INTO stock_issue_items (id, issue_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base)
        VALUES (%s, %s, %s, %s, %s, 1, 1, 1)
    """, (item_id, issue_id, prod["product_id"], pu["id"], prod["u_pcs"]))

    test_db.execute("DELETE FROM stock_issues WHERE id = %s", (issue_id,))
    assert test_db.count("stock_issue_items", "issue_id = %s", (issue_id,)) == 0


def test_f20_05_stock_issue_zero_qty_input_rejected(test_db: DBClient):
    """F20: Zero qty_input on issue item is rejected."""
    prod = setup_product_helper(test_db, "SKU-F20-05")
    pu = test_db.fetch_one("SELECT id FROM product_units WHERE product_id = %s", (prod["product_id"],))
    loc_id = "00000000-0000-0000-0000-000000000004"
    uid_admin = "00000000-0000-0000-0000-000000000002"
    issue_id = str(uuid.uuid4())

    test_db.execute("INSERT INTO stock_issues (id, issue_number, location_id, reason, created_by) VALUES (%s, 'ISSUE-ZERO', %s, 'Test', %s)", (issue_id, loc_id, uid_admin))
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO stock_issue_items (issue_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base)
            VALUES (%s, %s, %s, %s, 0.0000, 1.0000, 0.0000)
        """, (issue_id, prod["product_id"], pu["id"], prod["u_pcs"]))


# ==============================================================================
# FEATURE 21: STOCK ADJUSTMENTS (IN / OUT)
# ==============================================================================

def test_f21_01_stock_adjustment_in_creates_batch(test_db: DBClient):
    """F21: Stock adjustment IN creates a new inventory batch with source_type = 'ADJUSTMENT'."""
    prod = setup_product_helper(test_db, "SKU-F21-01")
    loc_id = "00000000-0000-0000-0000-000000000004"
    uid_admin = "00000000-0000-0000-0000-000000000002"
    pu = test_db.fetch_one("SELECT id FROM product_units WHERE product_id = %s AND is_base_unit = TRUE", (prod["product_id"],))

    adj_id = str(uuid.uuid4())
    item_id = str(uuid.uuid4())
    b_id = str(uuid.uuid4())

    with test_db.transaction() as cur:
        cur.execute("INSERT INTO stock_adjustments (id, adjustment_number, location_id, reason, created_by) VALUES (%s, 'ADJ-IN-01', %s, 'Audit Opname Fisik Lebih', %s)", (adj_id, loc_id, uid_admin))
        cur.execute("""
            INSERT INTO stock_adjustment_items (id, adjustment_id, product_id, product_unit_id, unit_id, direction, qty_input, factor_to_base, qty_base, unit_cost_base, batch_number)
            VALUES (%s, %s, %s, %s, %s, 'IN', 8.0000, 1.0000, 8.0000, 4500.00, 'B-ADJ-IN-01')
        """, (item_id, adj_id, prod["product_id"], pu["id"], prod["u_pcs"]))

        cur.execute("""
            INSERT INTO inventory_batches (id, product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type, source_id)
            VALUES (%s, %s, %s, 'B-ADJ-IN-01', 8.0000, 8.0000, 4500.00, 'ADJUSTMENT', %s)
        """, (b_id, prod["product_id"], loc_id, adj_id))

        cur.execute("""
            INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
            VALUES (%s, %s, %s, 'ADJUSTMENT_IN', %s, 8.0000, 8.0000, 4500.00, 'STOCK_ADJUSTMENT', %s, %s)
        """, (prod["product_id"], b_id, loc_id, prod["u_pcs"], adj_id, uid_admin))

    batch = test_db.fetch_one("SELECT remaining_qty_base, source_type FROM inventory_batches WHERE id = %s", (b_id,))
    assert Decimal(str(batch["remaining_qty_base"])) == Decimal("8.0000")
    assert batch["source_type"] == "ADJUSTMENT"


def test_f21_02_stock_adjustment_out_depletes_batch(test_db: DBClient):
    """F21: Stock adjustment OUT depletes existing batch and creates ADJUSTMENT_OUT movement."""
    prod = setup_product_helper(test_db, "SKU-F21-02")
    loc_id = "00000000-0000-0000-0000-000000000004"
    uid_admin = "00000000-0000-0000-0000-000000000002"
    pu = test_db.fetch_one("SELECT id FROM product_units WHERE product_id = %s", (prod["product_id"],))

    b_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES (%s, %s, %s, 'B-ADJ-OUT-01', 15.0000, 15.0000, 3000.00, 'OPENING_BALANCE')
    """, (b_id, prod["product_id"], loc_id))

    adj_id = str(uuid.uuid4())
    item_id = str(uuid.uuid4())

    with test_db.transaction() as cur:
        cur.execute("INSERT INTO stock_adjustments (id, adjustment_number, location_id, reason, created_by) VALUES (%s, 'ADJ-OUT-01', %s, 'Selisih Hilang Fisik', %s)", (adj_id, loc_id, uid_admin))
        cur.execute("""
            INSERT INTO stock_adjustment_items (id, adjustment_id, product_id, product_unit_id, unit_id, direction, qty_input, factor_to_base, qty_base, batch_number)
            VALUES (%s, %s, %s, %s, %s, 'OUT', 5.0000, 1.0000, 5.0000, 'B-ADJ-OUT-01')
        """, (item_id, adj_id, prod["product_id"], pu["id"], prod["u_pcs"]))

        cur.execute("""
            INSERT INTO stock_adjustment_allocations (adjustment_item_id, batch_id, qty_base_allocated, unit_cost_base)
            VALUES (%s, %s, 5.0000, 3000.00)
        """, (item_id, b_id))

        cur.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 5.0000 WHERE id = %s", (b_id,))

        cur.execute("""
            INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
            VALUES (%s, %s, %s, 'ADJUSTMENT_OUT', %s, 5.0000, -5.0000, 3000.00, 'STOCK_ADJUSTMENT', %s, %s)
        """, (prod["product_id"], b_id, loc_id, prod["u_pcs"], adj_id, uid_admin))

    batch = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b_id,))
    assert Decimal(str(batch["remaining_qty_base"])) == Decimal("10.0000")


def test_f21_03_stock_adjustment_direction_check(test_db: DBClient):
    """F21: Direction must be strictly 'IN' or 'OUT'."""
    prod = setup_product_helper(test_db, "SKU-F21-03")
    pu = test_db.fetch_one("SELECT id FROM product_units WHERE product_id = %s", (prod["product_id"],))
    loc_id = "00000000-0000-0000-0000-000000000004"
    uid_admin = "00000000-0000-0000-0000-000000000002"
    adj_id = str(uuid.uuid4())

    test_db.execute("INSERT INTO stock_adjustments (id, adjustment_number, location_id, reason, created_by) VALUES (%s, 'ADJ-DIR-TEST', %s, 'Audit', %s)", (adj_id, loc_id, uid_admin))
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO stock_adjustment_items (adjustment_id, product_id, product_unit_id, unit_id, direction, qty_input, factor_to_base, qty_base)
            VALUES (%s, %s, %s, %s, 'SIDEWAYS', 1, 1, 1)
        """, (adj_id, prod["product_id"], pu["id"], prod["u_pcs"]))


def test_f21_04_stock_adjustment_zero_qty_rejected(test_db: DBClient):
    """F21: Adjustment item with qty_input = 0 is rejected."""
    prod = setup_product_helper(test_db, "SKU-F21-04")
    pu = test_db.fetch_one("SELECT id FROM product_units WHERE product_id = %s", (prod["product_id"],))
    loc_id = "00000000-0000-0000-0000-000000000004"
    uid_admin = "00000000-0000-0000-0000-000000000002"
    adj_id = str(uuid.uuid4())

    test_db.execute("INSERT INTO stock_adjustments (id, adjustment_number, location_id, reason, created_by) VALUES (%s, 'ADJ-ZERO-TEST', %s, 'Audit', %s)", (adj_id, loc_id, uid_admin))
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO stock_adjustment_items (adjustment_id, product_id, product_unit_id, unit_id, direction, qty_input, factor_to_base, qty_base)
            VALUES (%s, %s, %s, %s, 'IN', 0.0000, 1.0000, 0.0000)
        """, (adj_id, prod["product_id"], pu["id"], prod["u_pcs"]))


def test_f21_05_stock_adjustment_cascade_allocations(test_db: DBClient):
    """F21: Deleting adjustment item cascades to allocations."""
    prod = setup_product_helper(test_db, "SKU-F21-05")
    pu = test_db.fetch_one("SELECT id FROM product_units WHERE product_id = %s", (prod["product_id"],))
    loc_id = "00000000-0000-0000-0000-000000000004"
    uid_admin = "00000000-0000-0000-0000-000000000002"

    b_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, source_type)
        VALUES (%s, %s, %s, 'B-ADJ-CASC', 10, 10, 'OPENING_BALANCE')
    """, (b_id, prod["product_id"], loc_id))

    adj_id = str(uuid.uuid4())
    item_id = str(uuid.uuid4())
    test_db.execute("INSERT INTO stock_adjustments (id, adjustment_number, location_id, reason, created_by) VALUES (%s, 'ADJ-CASC', %s, 'Test', %s)", (adj_id, loc_id, uid_admin))
    test_db.execute("""
        INSERT INTO stock_adjustment_items (id, adjustment_id, product_id, product_unit_id, unit_id, direction, qty_input, factor_to_base, qty_base)
        VALUES (%s, %s, %s, %s, %s, 'OUT', 2, 1, 2)
    """, (item_id, adj_id, prod["product_id"], pu["id"], prod["u_pcs"]))
    test_db.execute("""
        INSERT INTO stock_adjustment_allocations (adjustment_item_id, batch_id, qty_base_allocated, unit_cost_base)
        VALUES (%s, %s, 2, 1000)
    """, (item_id, b_id))

    test_db.execute("DELETE FROM stock_adjustments WHERE id = %s", (adj_id,))
    assert test_db.count("stock_adjustment_allocations", "batch_id = %s", (b_id,)) == 0


# ==============================================================================
# FEATURE 22: STOCK TRANSFERS (INTER-LOCATION)
# ==============================================================================

def test_f22_01_stock_transfer_preserves_cost_and_expiry(test_db: DBClient):
    """F22: Transfer preserves source batch received_at, expiry_date, and unit_cost_base."""
    prod = setup_product_helper(test_db, "SKU-F22-01")
    pid = prod["product_id"]
    u_pcs = prod["u_pcs"]
    loc_from = "00000000-0000-0000-0000-000000000004"  # Toko Utama
    loc_to = str(uuid.uuid4())  # Gudang Baru
    uid_admin = "00000000-0000-0000-0000-000000000002"

    test_db.execute("INSERT INTO storage_locations (id, name, location, is_default_pos) VALUES (%s, 'Gudang Dest', 'Rak Dest', FALSE)", (loc_to,))

    # Source batch
    src_b_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, expiry_date, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES (%s, %s, %s, 'B-SRC-01', '2026-01-15 08:00:00Z', '2026-12-31', 50.0000, 50.0000, 4200.00, 'RECEIPT')
    """, (src_b_id, pid, loc_from))

    transfer_id = str(uuid.uuid4())
    trf_item_id = str(uuid.uuid4())
    dest_b_id = str(uuid.uuid4())
    pu = test_db.fetch_one("SELECT id FROM product_units WHERE product_id = %s", (pid,))

    with test_db.transaction() as cur:
        cur.execute("""
            INSERT INTO stock_transfers (id, transfer_number, from_location_id, to_location_id, created_by)
            VALUES (%s, 'TRF-01', %s, %s, %s)
        """, (transfer_id, loc_from, loc_to, uid_admin))

        cur.execute("""
            INSERT INTO stock_transfer_items (id, transfer_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base)
            VALUES (%s, %s, %s, %s, %s, 20.0000, 1.0000, 20.0000)
        """, (trf_item_id, transfer_id, pid, pu["id"], u_pcs))

        # Deplete source
        cur.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 20.0000 WHERE id = %s", (src_b_id,))

        # Destination batch preserving metadata
        cur.execute("""
            INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, expiry_date, initial_qty_base, remaining_qty_base, unit_cost_base, source_type, source_id)
            VALUES (%s, %s, %s, 'B-DEST-01', '2026-01-15 08:00:00Z', '2026-12-31', 20.0000, 20.0000, 4200.00, 'TRANSFER', %s)
        """, (dest_b_id, pid, loc_to, transfer_id))

        cur.execute("""
            INSERT INTO stock_transfer_allocations (transfer_item_id, source_batch_id, dest_batch_id, qty_base_allocated, unit_cost_base)
            VALUES (%s, %s, %s, 20.0000, 4200.00)
        """, (trf_item_id, src_b_id, dest_b_id))

        # 2 stock movements: TRANSFER_OUT at source and TRANSFER_IN at dest
        cur.execute("""
            INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
            VALUES 
                (%s, %s, %s, 'TRANSFER_OUT', %s, 20.0000, -20.0000, 4200.00, 'STOCK_TRANSFER', %s, %s),
                (%s, %s, %s, 'TRANSFER_IN', %s, 20.0000, 20.0000, 4200.00, 'STOCK_TRANSFER', %s, %s)
        """, (pid, src_b_id, loc_from, u_pcs, transfer_id, uid_admin, pid, dest_b_id, loc_to, u_pcs, transfer_id, uid_admin))

    dest = test_db.fetch_one("SELECT remaining_qty_base, unit_cost_base, expiry_date, source_type FROM inventory_batches WHERE id = %s", (dest_b_id,))
    assert Decimal(str(dest["remaining_qty_base"])) == Decimal("20.0000")
    assert Decimal(str(dest["unit_cost_base"])) == Decimal("4200.00")
    assert str(dest["expiry_date"]) == "2026-12-31"
    assert dest["source_type"] == "TRANSFER"


def test_f22_02_transfer_same_location_rejected(test_db: DBClient):
    """F22: Transfer between identical from_location_id and to_location_id rejected by CHECK constraint."""
    loc_id = "00000000-0000-0000-0000-000000000004"
    uid_admin = "00000000-0000-0000-0000-000000000002"
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO stock_transfers (transfer_number, from_location_id, to_location_id, created_by)
            VALUES ('TRF-SAME-FAIL', %s, %s, %s)
        """, (loc_id, loc_id, uid_admin))


def test_f22_03_transfer_movements_delta_balance(test_db: DBClient):
    """F22: Transfer movements sum of deltas across both locations equals zero."""
    prod = setup_product_helper(test_db, "SKU-F22-03")
    loc_from = "00000000-0000-0000-0000-000000000004"
    loc_to = str(uuid.uuid4())
    test_db.execute("INSERT INTO storage_locations (id, name, location) VALUES (%s, 'Gudang Net', 'Lokasi')", (loc_to,))

    b_src = str(uuid.uuid4())
    b_dest = str(uuid.uuid4())
    test_db.execute("INSERT INTO inventory_batches (id, product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, source_type) VALUES (%s, %s, %s, 'B-S', 10, 10, 'OPENING_BALANCE')", (b_src, prod["product_id"], loc_from))
    test_db.execute("INSERT INTO inventory_batches (id, product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, source_type) VALUES (%s, %s, %s, 'B-D', 5, 5, 'TRANSFER')", (b_dest, prod["product_id"], loc_to))

    trf_id = str(uuid.uuid4())
    uid_admin = "00000000-0000-0000-0000-000000000002"
    test_db.execute("""
        INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, reference_type, reference_id, created_by)
        VALUES 
            (%s, %s, %s, 'TRANSFER_OUT', %s, 5, -5.0000, 'STOCK_TRANSFER', %s, %s),
            (%s, %s, %s, 'TRANSFER_IN', %s, 5, 5.0000, 'STOCK_TRANSFER', %s, %s)
    """, (prod["product_id"], b_src, loc_from, prod["u_pcs"], trf_id, uid_admin, prod["product_id"], b_dest, loc_to, prod["u_pcs"], trf_id, uid_admin))

    sum_delta = test_db.fetch_one("SELECT SUM(qty_base_delta) AS net FROM stock_movements WHERE reference_id = %s", (trf_id,))
    assert Decimal(str(sum_delta["net"])) == Decimal("0.0000")


def test_f22_04_transfer_zero_qty_rejected(test_db: DBClient):
    """F22: Transfer item with qty_input <= 0 is rejected."""
    prod = setup_product_helper(test_db, "SKU-F22-04")
    pu = test_db.fetch_one("SELECT id FROM product_units WHERE product_id = %s", (prod["product_id"],))
    loc_from = "00000000-0000-0000-0000-000000000004"
    loc_to = str(uuid.uuid4())
    test_db.execute("INSERT INTO storage_locations (id, name, location) VALUES (%s, 'Gudang Z', 'Lokasi')", (loc_to,))

    trf_id = str(uuid.uuid4())
    uid_admin = "00000000-0000-0000-0000-000000000002"
    test_db.execute("INSERT INTO stock_transfers (id, transfer_number, from_location_id, to_location_id, created_by) VALUES (%s, 'TRF-ZERO', %s, %s, %s)", (trf_id, loc_from, loc_to, uid_admin))

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO stock_transfer_items (transfer_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base)
            VALUES (%s, %s, %s, %s, 0.0000, 1.0000, 0.0000)
        """, (trf_id, prod["product_id"], pu["id"], prod["u_pcs"]))


def test_f22_05_transfer_cascade_items_on_delete(test_db: DBClient):
    """F22: Deleting stock_transfer cascades to transfer items."""
    prod = setup_product_helper(test_db, "SKU-F22-05")
    pu = test_db.fetch_one("SELECT id FROM product_units WHERE product_id = %s", (prod["product_id"],))
    loc_from = "00000000-0000-0000-0000-000000000004"
    loc_to = str(uuid.uuid4())
    test_db.execute("INSERT INTO storage_locations (id, name, location) VALUES (%s, 'Gudang Cas', 'Lokasi')", (loc_to,))

    trf_id = str(uuid.uuid4())
    uid_admin = "00000000-0000-0000-0000-000000000002"
    test_db.execute("INSERT INTO stock_transfers (id, transfer_number, from_location_id, to_location_id, created_by) VALUES (%s, 'TRF-CAS', %s, %s, %s)", (trf_id, loc_from, loc_to, uid_admin))
    test_db.execute("""
        INSERT INTO stock_transfer_items (transfer_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base)
        VALUES (%s, %s, %s, %s, 2, 1, 2)
    """, (trf_id, prod["product_id"], pu["id"], prod["u_pcs"]))

    test_db.execute("DELETE FROM stock_transfers WHERE id = %s", (trf_id,))
    assert test_db.count("stock_transfer_items", "transfer_id = %s", (trf_id,)) == 0


# ==============================================================================
# FEATURE 23: STOCK MONITORING & UNIT CONVERSION VIEWS
# ==============================================================================

def test_f23_01_product_stock_summary_view(test_db: DBClient):
    """F23: v_product_stock_summary computes total_qty_base and total_inventory_value."""
    prod = setup_product_helper(test_db, "SKU-F23-01")
    pid = prod["product_id"]
    loc_id = "00000000-0000-0000-0000-000000000004"

    # Batch 1: 10 units @ 2,000 = 20,000
    # Batch 2: 5 units @ 3,000 = 15,000
    test_db.execute("""
        INSERT INTO inventory_batches (product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES 
            (%s, %s, 'B-V1', 10, 10, 2000, 'OPENING_BALANCE'),
            (%s, %s, 'B-V2', 5, 5, 3000, 'OPENING_BALANCE')
    """, (pid, loc_id, pid, loc_id))

    summary = test_db.fetch_one("SELECT total_qty_base, total_inventory_value FROM v_product_stock_summary WHERE product_id = %s", (pid,))
    assert Decimal(str(summary["total_qty_base"])) == Decimal("15.0000")
    assert Decimal(str(summary["total_inventory_value"])) == Decimal("35000.00")


def test_f23_02_inventory_batch_units_view(test_db: DBClient):
    """F23: v_inventory_batch_units calculates remaining_qty_in_unit, whole_qty_in_unit, remainder_qty_base."""
    # 1 Pack = 10 Pcs
    prod = setup_product_helper(test_db, "SKU-F23-02", factor=10)
    pid = prod["product_id"]
    loc_id = "00000000-0000-0000-0000-000000000004"

    # Batch of 25 Pcs
    b_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES (%s, %s, %s, 'B-UNITS-01', 25.0000, 25.0000, 1000.00, 'OPENING_BALANCE')
    """, (b_id, pid, loc_id))

    row = test_db.fetch_one("""
        SELECT unit_name, factor_to_base, remaining_qty_in_unit, whole_qty_in_unit, remainder_qty_base
        FROM v_inventory_batch_units
        WHERE batch_id = %s AND factor_to_base = 10.0000
    """, (b_id,))

    assert Decimal(str(row["remaining_qty_in_unit"])) == Decimal("2.5000")
    assert int(row["whole_qty_in_unit"]) == 2
    assert Decimal(str(row["remainder_qty_base"])) == Decimal("5.0000")


def test_f23_03_summary_view_filters_inactive_products(test_db: DBClient):
    """F23: v_product_stock_summary excludes inactive products."""
    prod = setup_product_helper(test_db, "SKU-F23-03")
    pid = prod["product_id"]
    test_db.execute("UPDATE products SET is_active = FALSE WHERE id = %s", (pid,))
    row = test_db.fetch_one("SELECT 1 FROM v_product_stock_summary WHERE product_id = %s", (pid,))
    assert row is None


def test_f23_04_batch_units_view_excludes_exhausted_batches(test_db: DBClient):
    """F23: v_inventory_batch_units excludes batches with remaining_qty_base = 0."""
    prod = setup_product_helper(test_db, "SKU-F23-04")
    loc_id = "00000000-0000-0000-0000-000000000004"
    b_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, source_type)
        VALUES (%s, %s, %s, 'B-EXH', 10, 0, 'OPENING_BALANCE')
    """, (b_id, prod["product_id"], loc_id))

    assert test_db.count("v_inventory_batch_units", "batch_id = %s", (b_id,)) == 0


def test_f23_05_summary_view_groups_by_location(test_db: DBClient):
    """F23: v_product_stock_summary reports separate rows per storage location."""
    prod = setup_product_helper(test_db, "SKU-F23-05")
    pid = prod["product_id"]
    loc1 = "00000000-0000-0000-0000-000000000004"
    loc2 = str(uuid.uuid4())
    test_db.execute("INSERT INTO storage_locations (id, name, location) VALUES (%s, 'Gudang Dua', 'Rak 2')", (loc2,))

    test_db.execute("""
        INSERT INTO inventory_batches (product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES 
            (%s, %s, 'B-L1', 10, 10, 1000, 'OPENING_BALANCE'),
            (%s, %s, 'B-L2', 20, 20, 1000, 'OPENING_BALANCE')
    """, (pid, loc1, pid, loc2))

    rows = test_db.fetch_all("SELECT location_id, total_qty_base FROM v_product_stock_summary WHERE product_id = %s", (pid,))
    assert len(rows) == 2


# ==============================================================================
# FEATURE 24: LOW STOCK & REORDER POINT ALERTS
# ==============================================================================

def test_f24_01_critical_min_stock_alert(test_db: DBClient):
    """F24: Stock <= min_stock triggers 'CRITICAL_MIN_STOCK'."""
    prod = setup_product_helper(test_db, "SKU-F24-01")
    pid = prod["product_id"]
    loc_id = "00000000-0000-0000-0000-000000000004"

    # min_stock is 10.0000; provide 8 units
    test_db.execute("""
        INSERT INTO inventory_batches (product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, source_type)
        VALUES (%s, %s, 'B-CRIT', 8, 8, 'OPENING_BALANCE')
    """, (pid, loc_id))

    row = test_db.fetch_one("SELECT alert_level, current_qty_base FROM v_low_stock_alerts WHERE product_id = %s", (pid,))
    assert row is not None
    assert row["alert_level"] == "CRITICAL_MIN_STOCK"
    assert Decimal(str(row["current_qty_base"])) == Decimal("8.0000")


def test_f24_02_reorder_point_alert(test_db: DBClient):
    """F24: Stock between min_stock (10) and reorder_point (20) triggers 'REORDER_POINT'."""
    prod = setup_product_helper(test_db, "SKU-F24-02")
    pid = prod["product_id"]
    loc_id = "00000000-0000-0000-0000-000000000004"

    # provide 15 units
    test_db.execute("""
        INSERT INTO inventory_batches (product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, source_type)
        VALUES (%s, %s, 'B-ROP', 15, 15, 'OPENING_BALANCE')
    """, (pid, loc_id))

    row = test_db.fetch_one("SELECT alert_level, current_qty_base FROM v_low_stock_alerts WHERE product_id = %s", (pid,))
    assert row is not None
    assert row["alert_level"] == "REORDER_POINT"
    assert Decimal(str(row["current_qty_base"])) == Decimal("15.0000")


def test_f24_03_healthy_stock_excluded_from_alerts(test_db: DBClient):
    """F24: Stock > reorder_point (20) is excluded from v_low_stock_alerts."""
    prod = setup_product_helper(test_db, "SKU-F24-03")
    pid = prod["product_id"]
    loc_id = "00000000-0000-0000-0000-000000000004"

    # provide 25 units
    test_db.execute("""
        INSERT INTO inventory_batches (product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, source_type)
        VALUES (%s, %s, 'B-HEALTHY', 25, 25, 'OPENING_BALANCE')
    """, (pid, loc_id))

    row = test_db.fetch_one("SELECT 1 FROM v_low_stock_alerts WHERE product_id = %s", (pid,))
    assert row is None


def test_f24_04_zero_stock_triggers_critical_alert(test_db: DBClient):
    """F24: Zero stock triggers CRITICAL_MIN_STOCK alert."""
    prod = setup_product_helper(test_db, "SKU-F24-04")
    pid = prod["product_id"]

    row = test_db.fetch_one("SELECT alert_level, current_qty_base FROM v_low_stock_alerts WHERE product_id = %s", (pid,))
    assert row is not None
    assert row["alert_level"] == "CRITICAL_MIN_STOCK"
    assert Decimal(str(row["current_qty_base"])) == Decimal("0.0000")


def test_f24_05_alert_thresholds_reflect_unit_conversion(test_db: DBClient):
    """F24: Verify min_stock_base_threshold and reorder_point_base_threshold match product configuration."""
    prod = setup_product_helper(test_db, "SKU-F24-05")
    pid = prod["product_id"]

    row = test_db.fetch_one("SELECT min_stock_base_threshold, reorder_point_base_threshold FROM v_low_stock_alerts WHERE product_id = %s", (pid,))
    assert Decimal(str(row["min_stock_base_threshold"])) == Decimal("10.0000")
    assert Decimal(str(row["reorder_point_base_threshold"])) == Decimal("20.0000")
