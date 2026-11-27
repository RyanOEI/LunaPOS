"""Tier 2: Boundary & Corner Cases Suite - Database Constraints & Integrity Validation.

Coverage:
- T2-BD-01: Zero quantity in stock receipts rejected by CHECK (qty_input > 0).
- T2-BD-02: Zero quantity in stock issues rejected by CHECK (qty_input > 0).
- T2-BD-03: Zero quantity in stock adjustments rejected by CHECK (qty_input > 0).
- T2-BD-04: Zero quantity in POS sale items rejected by CHECK (qty_input > 0).
- T2-BD-05: Zero amount in AR/AP payments rejected by CHECK (amount > 0).
- T2-BD-20: Unique barcode collision across products rejected by idx_product_units_barcode_unique.
- T2-BD-21: Unique SKU collision rejected by products_sku_key.
- T2-BD-22: Single default POS location violation rejected by idx_storage_locations_single_default_pos.
- T2-BD-23: Whitespace-only supplier on CREDIT stock receipt rejected by CHECK constraint.
- T2-BD-24: Whitespace-only customer on UNPAID/PARTIAL sale rejected by CHECK constraint.
- T2-BD-25: Self-transfer rejection (from_location_id == to_location_id) by CHECK constraint.
"""

import pytest
import psycopg2
from decimal import Decimal
import uuid

from helpers.db_client import DBClient


def setup_base_master_data(test_db: DBClient, tag="CONST"):
    cid = str(uuid.uuid4())
    uid = str(uuid.uuid4())
    pid = str(uuid.uuid4())
    punit_id = str(uuid.uuid4())
    loc_id = "00000000-0000-0000-0000-000000000004"
    user_id = "00000000-0000-0000-0000-000000000002"

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, %s)", (cid, f"Cat-{tag}-{uuid.uuid4().hex[:4]}"))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, %s, %s, 'COUNT')", (uid, f"Unit-{tag}", f"U-{uuid.uuid4().hex[:4]}"))
    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
        VALUES (%s, %s, %s, %s, %s, %s, %s)
    """, (pid, f"SKU-{tag}-{uuid.uuid4().hex[:6]}", f"Product-{tag}", cid, uid, uid, uid))

    test_db.execute("""
        INSERT INTO product_units (id, product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, selling_price, is_base_unit)
        VALUES (%s, %s, %s, %s, 1.0000, 1.0000, 10000.00, TRUE)
    """, (punit_id, pid, uid, uid))

    return {
        "cat_id": cid,
        "unit_id": uid,
        "product_id": pid,
        "product_unit_id": punit_id,
        "location_id": loc_id,
        "user_id": user_id,
    }


def test_t2_bd_01_stock_receipt_zero_qty_rejected(test_db: DBClient):
    """T2-BD-01: Receipt item with qty_input = 0 rejected by CHECK (qty_input > 0)."""
    m = setup_base_master_data(test_db, "RC-01")
    rc_id = str(uuid.uuid4())

    test_db.execute("""
        INSERT INTO stock_receipts (id, receipt_number, supplier_name, location_id, payment_type, created_by)
        VALUES (%s, 'REC-T2-ZERO', 'Supplier A', %s, 'CASH', %s)
    """, (rc_id, m["location_id"], m["user_id"]))

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO stock_receipt_items (receipt_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base, batch_number)
            VALUES (%s, %s, %s, %s, 0.0000, 1.0000, 0.0000, 'B-ZERO')
        """, (rc_id, m["product_id"], m["product_unit_id"], m["unit_id"]))


def test_t2_bd_02_stock_issue_zero_qty_rejected(test_db: DBClient):
    """T2-BD-02: Issue item with qty_input = 0 rejected by CHECK (qty_input > 0)."""
    m = setup_base_master_data(test_db, "ISS-02")
    iss_id = str(uuid.uuid4())

    test_db.execute("""
        INSERT INTO stock_issues (id, issue_number, location_id, reason, created_by)
        VALUES (%s, 'ISS-T2-ZERO', %s, 'Internal Use', %s)
    """, (iss_id, m["location_id"], m["user_id"]))

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO stock_issue_items (issue_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base)
            VALUES (%s, %s, %s, %s, 0.0000, 1.0000, 0.0000)
        """, (iss_id, m["product_id"], m["product_unit_id"], m["unit_id"]))


def test_t2_bd_03_stock_adjustment_zero_qty_rejected(test_db: DBClient):
    """T2-BD-03: Adjustment item with qty_input = 0 rejected by CHECK (qty_input > 0)."""
    m = setup_base_master_data(test_db, "ADJ-03")
    adj_id = str(uuid.uuid4())

    test_db.execute("""
        INSERT INTO stock_adjustments (id, adjustment_number, location_id, reason, created_by)
        VALUES (%s, 'ADJ-T2-ZERO', %s, 'Audit stock opname', %s)
    """, (adj_id, m["location_id"], m["user_id"]))

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO stock_adjustment_items (adjustment_id, product_id, product_unit_id, unit_id, direction, qty_input, factor_to_base, qty_base)
            VALUES (%s, %s, %s, %s, 'IN', 0.0000, 1.0000, 0.0000)
        """, (adj_id, m["product_id"], m["product_unit_id"], m["unit_id"]))


def test_t2_bd_04_pos_sale_zero_qty_rejected(test_db: DBClient):
    """T2-BD-04: Sale item with qty_input = 0 rejected by CHECK (qty_input > 0)."""
    m = setup_base_master_data(test_db, "SALE-04")
    sale_id = str(uuid.uuid4())

    test_db.execute("""
        INSERT INTO sales (id, invoice_number, location_id, customer_name, subtotal, grand_total, paid_amount, payment_status, cashier_id)
        VALUES (%s, 'INV-T2-ZERO-SALE', %s, 'Cust Cash', 0, 0, 0, 'PAID', %s)
    """, (sale_id, m["location_id"], m["user_id"]))

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO sale_items (sale_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base, unit_price, subtotal)
            VALUES (%s, %s, %s, %s, 0.0000, 1.0000, 0.0000, 10000.00, 0)
        """, (sale_id, m["product_id"], m["product_unit_id"], m["unit_id"]))


def test_t2_bd_05_ar_ap_payment_zero_amount_rejected(test_db: DBClient):
    """T2-BD-05: AR/AP payment with amount = 0 rejected by CHECK (amount > 0)."""
    m = setup_base_master_data(test_db, "PAY-05")
    ledger_id = str(uuid.uuid4())

    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (id, ledger_number, ledger_type, reference_type, counterparty_name, total_amount, paid_amount, status, created_by)
        VALUES (%s, 'LEDGER-T2-PAYZERO', 'PAYABLE', 'MANUAL', 'Supplier XYZ', 50000.00, 0.00, 'OPEN', %s)
    """, (ledger_id, m["user_id"]))

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO debt_receivable_payments (payment_number, ledger_id, amount, payment_method, created_by)
            VALUES ('PAY-ZERO-01', %s, 0.00, 'CASH', %s)
        """, (ledger_id, m["user_id"]))


def test_t2_bd_20_unique_barcode_collision_rejected(test_db: DBClient):
    """T2-BD-20: Assigning identical barcode to two distinct product units rejected by unique index."""
    m1 = setup_base_master_data(test_db, "BC-A")
    m2 = setup_base_master_data(test_db, "BC-B")

    barcode = "899000111222"

    # Set barcode on product 1
    test_db.execute("UPDATE product_units SET barcode = %s WHERE id = %s", (barcode, m1["product_unit_id"]))

    # Attempt to set same barcode on product 2
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("UPDATE product_units SET barcode = %s WHERE id = %s", (barcode, m2["product_unit_id"]))


def test_t2_bd_21_unique_sku_collision_rejected(test_db: DBClient):
    """T2-BD-21: Creating two products with identical SKU rejected by UNIQUE constraint products_sku_key."""
    m = setup_base_master_data(test_db, "SKU-DUP")
    pid_dup = str(uuid.uuid4())

    # Get SKU of first product
    prod = test_db.fetch_one("SELECT sku FROM products WHERE id = %s", (m["product_id"],))
    existing_sku = prod["sku"]

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
            VALUES (%s, %s, 'Duplicate SKU Product', %s, %s, %s, %s)
        """, (pid_dup, existing_sku, m["cat_id"], m["unit_id"], m["unit_id"], m["unit_id"]))


def test_t2_bd_22_single_default_pos_location_violation(test_db: DBClient):
    """T2-BD-22: Exactly one location can have is_default_pos = TRUE; second default rejected."""
    # Toko Utama is already default_pos = TRUE
    default_loc = test_db.fetch_one("SELECT id FROM storage_locations WHERE is_default_pos = TRUE")
    assert default_loc is not None

    # Inserting second location with is_default_pos = TRUE must fail
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO storage_locations (name, location, is_default_pos)
            VALUES ('Gudang Kedua Default', 'Cabang Barat', TRUE)
        """)


def test_t2_bd_23_credit_receipt_whitespace_supplier_rejected(test_db: DBClient):
    """T2-BD-23: CREDIT receipt with whitespace-only supplier rejected by CHECK constraint."""
    m = setup_base_master_data(test_db, "SUP-WS")

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO stock_receipts (receipt_number, supplier_name, location_id, payment_type, total_amount, created_by)
            VALUES ('REC-WS-SUP', '    ', %s, 'CREDIT', 100000.00, %s)
        """, (m["location_id"], m["user_id"]))


def test_t2_bd_24_unpaid_sale_whitespace_customer_rejected(test_db: DBClient):
    """T2-BD-24: UNPAID/PARTIAL sale with whitespace-only customer rejected by CHECK constraint."""
    m = setup_base_master_data(test_db, "CUST-WS")

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO sales (invoice_number, location_id, customer_name, subtotal, grand_total, payment_status, cashier_id)
            VALUES ('INV-WS-CUST', %s, '     ', 50000.00, 50000.00, 'UNPAID', %s)
        """, (m["location_id"], m["user_id"]))


def test_t2_bd_25_self_transfer_rejected(test_db: DBClient):
    """T2-BD-25: Stock transfer with from_location_id == to_location_id rejected by CHECK constraint."""
    m = setup_base_master_data(test_db, "TRF-SELF")
    loc_id = m["location_id"]

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO stock_transfers (transfer_number, from_location_id, to_location_id, created_by)
            VALUES ('TRF-SELF-01', %s, %s, %s)
        """, (loc_id, loc_id, m["user_id"]))
