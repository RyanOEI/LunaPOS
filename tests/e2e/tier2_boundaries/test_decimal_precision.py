"""Tier 2: Boundary & Corner Cases Suite - Decimal Precision, Limits & Mathematical Boundaries.

Coverage:
- T2-BD-09: Recurring decimal division (e.g. 100,000 / 3 = 33333.3333), unit conversion allocation with zero cent drift.
- T2-BD-10: Max NUMERIC(18,4) capacity limits (99,999,999,999,999.9999) stored and retrieved without overflow.
- T2-BD-07: Discount boundary validation: discount > subtotal rejected, negative discount rejected by CHECK constraint.
- T2-BD-08: Tax rate percentage boundaries: exactly 0.00% and 100.00% allowed; < 0% and > 100% rejected by CHECK constraint.
- 4-decimal precision invariance: 0.0001 step increments preserved across stock and cost tables.
- Decimal floating point immunity: Verification that IEEE 754 drift (e.g., 0.1 + 0.2) does not pollute financial subtotals.
"""

import pytest
import psycopg2
from decimal import Decimal
import uuid

from helpers.db_client import DBClient


def test_t2_bd_09_recurring_decimal_division_and_cogs(test_db: DBClient):
    """T2-BD-09: Recurring decimal division (100k / 3 = 33333.3333) with zero cent drift."""
    cid = str(uuid.uuid4())
    uid_pcs = str(uuid.uuid4())
    uid_third = str(uuid.uuid4())
    pid = str(uuid.uuid4())
    loc_id = "00000000-0000-0000-0000-000000000004"

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Dec Cat')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pcs', %s, 'COUNT')", (uid_pcs, f"Pcs-{uuid.uuid4().hex[:4]}"))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Third', %s, 'PACKAGING')", (uid_third, f"Thd-{uuid.uuid4().hex[:4]}"))

    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_qty, min_stock_unit_id, reorder_point_qty, reorder_point_unit_id)
        VALUES (%s, 'SKU-DEC-09', 'Recurring Division Product', %s, %s, 1, %s, 2, %s)
    """, (pid, cid, uid_pcs, uid_pcs, uid_pcs))

    # 1 Third = 3 Pcs
    test_db.execute("""
        INSERT INTO product_units (product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, selling_price, is_base_unit)
        VALUES 
            (%s, %s, %s, 1.0000, 1.0000, 35000.00, TRUE),
            (%s, %s, %s, 3.0000, 3.0000, 105000.00, FALSE)
    """, (pid, uid_pcs, uid_pcs, pid, uid_third, uid_pcs))

    # Total cost of 1 Third = 100,000. Base unit cost = 100,000 / 3 = 33333.3333
    total_cost = Decimal("100000.00")
    factor = Decimal("3.0000")
    unit_cost_base = (total_cost / factor).quantize(Decimal("0.0001"))
    assert unit_cost_base == Decimal("33333.3333")

    # Insert batch: 1 Third = 3 Pcs
    b_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES (%s, %s, %s, 'BATCH-REC', NOW(), 3.0000, 3.0000, %s, 'RECEIPT')
    """, (b_id, pid, loc_id, unit_cost_base))

    # Deplete 1 Pcs: cost allocated = 1 * 33333.3333 = 33333.3333. Remaining 2 Pcs cost = 66666.6666 (or 66666.6667)
    with test_db.transaction() as cur:
        cur.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 1.0000 WHERE id = %s", (b_id,))

    b = test_db.fetch_one("SELECT remaining_qty_base, unit_cost_base FROM inventory_batches WHERE id = %s", (b_id,))
    assert Decimal(str(b["remaining_qty_base"])) == Decimal("2.0000")
    remaining_value = (Decimal(str(b["remaining_qty_base"])) * Decimal(str(b["unit_cost_base"]))).quantize(Decimal("0.0001"))
    assert remaining_value == Decimal("66666.6666")


def test_t2_bd_10_max_numeric_limits_boundary(test_db: DBClient):
    """T2-BD-10: Maximum NUMERIC(18,4) value (99999999999999.9999) stored and retrieved accurately."""
    cid = str(uuid.uuid4())
    uid = str(uuid.uuid4())
    pid = str(uuid.uuid4())
    loc_id = "00000000-0000-0000-0000-000000000004"

    max_num = Decimal("99999999999999.9999")  # 14 integer digits + 4 fraction digits = 18 digits total

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Max Cat')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Unit', %s, 'COUNT')", (uid, f"U-{uuid.uuid4().hex[:4]}"))

    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_qty, min_stock_unit_id, reorder_point_qty, reorder_point_unit_id)
        VALUES (%s, 'SKU-MAX-NUM', 'Max Value Product', %s, %s, %s, %s, %s, %s)
    """, (pid, cid, uid, max_num, uid, max_num, uid))

    b_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES (%s, %s, %s, 'BATCH-MAX', NOW(), %s, %s, %s, 'RECEIPT')
    """, (b_id, pid, loc_id, max_num, max_num, max_num))

    row = test_db.fetch_one("SELECT remaining_qty_base, unit_cost_base FROM inventory_batches WHERE id = %s", (b_id,))
    assert Decimal(str(row["remaining_qty_base"])) == max_num
    assert Decimal(str(row["unit_cost_base"])) == max_num


def test_t2_bd_07_discount_greater_than_subtotal_rejected(test_db: DBClient):
    """T2-BD-07: Discount exceeding subtotal causing negative grand total is rejected by CHECK (grand_total >= 0)."""
    loc_id = "00000000-0000-0000-0000-000000000004"
    cashier_id = "00000000-0000-0000-0000-000000000002"

    # Negative grand total: subtotal = 50,000, discount = 60,000 -> grand_total = -10,000
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO sales (invoice_number, location_id, customer_name, subtotal, discount_amount, tax_amount, grand_total, paid_amount, change_amount, payment_status, cashier_id)
            VALUES ('INV-T2-NEG-DISC', %s, 'Customer Test', 50000.00, 60000.00, 0, -10000.00, 0, 0, 'PAID', %s)
        """, (loc_id, cashier_id))


def test_t2_bd_07_negative_discount_amount_rejected(test_db: DBClient):
    """T2-BD-07: Negative discount amount is rejected by CHECK (discount_amount >= 0)."""
    loc_id = "00000000-0000-0000-0000-000000000004"
    cashier_id = "00000000-0000-0000-0000-000000000002"

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO sales (invoice_number, location_id, customer_name, subtotal, discount_amount, tax_amount, grand_total, paid_amount, change_amount, payment_status, cashier_id)
            VALUES ('INV-T2-NEG-DISC2', %s, 'Customer Test', 50000.00, -500.00, 0, 50500.00, 50500.00, 0, 'PAID', %s)
        """, (loc_id, cashier_id))


def test_t2_bd_08_tax_rate_percent_boundary_check(test_db: DBClient):
    """T2-BD-08: Tax rate bounds (0.00% and 100.00% allowed; -5% and 105% rejected)."""
    # Valid lower boundary: 0.00%
    test_db.execute("UPDATE store_settings SET tax_rate_percent = 0.00 WHERE id = '00000000-0000-0000-0000-000000000003'")
    s0 = test_db.fetch_one("SELECT tax_rate_percent FROM store_settings WHERE id = '00000000-0000-0000-0000-000000000003'")
    assert Decimal(str(s0["tax_rate_percent"])) == Decimal("0.00")

    # Valid upper boundary: 100.00%
    test_db.execute("UPDATE store_settings SET tax_rate_percent = 100.00 WHERE id = '00000000-0000-0000-0000-000000000003'")
    s100 = test_db.fetch_one("SELECT tax_rate_percent FROM store_settings WHERE id = '00000000-0000-0000-0000-000000000003'")
    assert Decimal(str(s100["tax_rate_percent"])) == Decimal("100.00")

    # Invalid negative: -5.00% rejected
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("UPDATE store_settings SET tax_rate_percent = -5.00 WHERE id = '00000000-0000-0000-0000-000000000003'")

    # Invalid above 100: 105.00% rejected
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("UPDATE store_settings SET tax_rate_percent = 105.00 WHERE id = '00000000-0000-0000-0000-000000000003'")


def test_t2_bd_four_decimal_precision_invariance(test_db: DBClient):
    """Verification of 4-decimal precision across quantities: 0.0001 step increments preserved."""
    cid = str(uuid.uuid4())
    uid = str(uuid.uuid4())
    pid = str(uuid.uuid4())
    loc_id = "00000000-0000-0000-0000-000000000004"

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Prec Cat')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Gram', %s, 'WEIGHT')", (uid, f"G-{uuid.uuid4().hex[:4]}"))

    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_qty, min_stock_unit_id, reorder_point_qty, reorder_point_unit_id)
        VALUES (%s, 'SKU-PREC-01', 'Precision Product', %s, %s, 0.0001, %s, 0.0005, %s)
    """, (pid, cid, uid, uid, uid))

    b_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES (%s, %s, %s, 'BATCH-PREC', NOW(), 0.0005, 0.0005, 12345.6789, 'RECEIPT')
    """, (b_id, pid, loc_id))

    row = test_db.fetch_one("SELECT remaining_qty_base, unit_cost_base FROM inventory_batches WHERE id = %s", (b_id,))
    assert Decimal(str(row["remaining_qty_base"])) == Decimal("0.0005")
    assert Decimal(str(row["unit_cost_base"])) == Decimal("12345.6789")


def test_t2_bd_decimal_immunity_to_ieee754_float_drift():
    """Verify Decimal arithmetic has zero binary float drift across repeated fractional operations."""
    # Classic IEEE 754 float failure: sum of ten 0.1s != 1.0 (it is 0.9999999999999999)
    # or 0.1 + 0.2 != 0.3
    d1 = Decimal("0.1000")
    d2 = Decimal("0.2000")
    assert d1 + d2 == Decimal("0.3000")

    ten_times = sum([Decimal("0.1000") for _ in range(10)])
    assert ten_times == Decimal("1.0000")

    # Multiplication and division reciprocity
    price = Decimal("19999.99")
    qty = Decimal("3.0000")
    subtotal = price * qty
    assert subtotal == Decimal("59999.970000")
    assert subtotal.quantize(Decimal("0.01")) == Decimal("59999.97")
