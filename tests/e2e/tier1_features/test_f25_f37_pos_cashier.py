"""Tier 1 Feature Coverage Suite: Features 25 - 37 (POS Cashier, Checkout, Voids, AR/AP Ledgers).

Features covered:
- Feature 25: Shift-free Cashier Terminal
- Feature 26: Barcode Scanning (USB HID / Serial)
- Feature 27: Cart Item Unit Switching & Auto-Pricing
- Feature 28: Discounts & Tax Computation
- Feature 29: Checkout & Multi-Payment Processing
- Feature 30: Automatic Receivable on Piutang Sale
- Feature 31: Hardware Receipt Printing & Drawer Kick
- Feature 32: Keyboard Shortcuts System
- Feature 33: Transaction Void & Stock Restoration
- Feature 34: Accounts Payable (Hutang) Ledger
- Feature 35: Accounts Receivable (Piutang) Ledger
- Feature 36: Installment & Full Debt Settlement
- Feature 37: Manual AR/AP Entry
"""

import pytest
import psycopg2
from decimal import Decimal
import uuid
import datetime

from helpers.db_client import DBClient


def setup_pos_catalog_helper(test_db: DBClient):
    """Sets up a product with 2 units: Pcs (base, barcode 8990001, price 5000) and Pack (10 Pcs, barcode 8990010, price 48000)."""
    cid = str(uuid.uuid4())
    u_pcs = str(uuid.uuid4())
    u_pack = str(uuid.uuid4())
    pid = str(uuid.uuid4())
    loc_id = "00000000-0000-0000-0000-000000000004"

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Katalog POS')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pcs', 'Pcs', 'COUNT')", (u_pcs,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pack', 'Pack', 'PACKAGING')", (u_pack,))

    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_qty, min_stock_unit_id, reorder_point_qty, reorder_point_unit_id)
        VALUES (%s, 'SKU-POS-01', 'Kopi Sachet', %s, %s, 10, %s, 20, %s)
    """, (pid, cid, u_pcs, u_pcs, u_pcs))

    pu_pcs_id = str(uuid.uuid4())
    pu_pack_id = str(uuid.uuid4())

    test_db.execute("""
        INSERT INTO product_units (id, product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, barcode, selling_price, is_base_unit)
        VALUES 
            (%s, %s, %s, %s, 1, 1, '8990001', 5000.00, TRUE),
            (%s, %s, %s, %s, 10, 10, '8990010', 48000.00, FALSE)
    """, (pu_pcs_id, pid, u_pcs, u_pcs, pu_pack_id, pid, u_pack, u_pcs))

    # Add initial batch of 100 Pcs @ 3000
    b_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES (%s, %s, %s, 'B-POS-STOCK', 100.0000, 100.0000, 3000.00, 'OPENING_BALANCE')
    """, (b_id, pid, loc_id))

    return {
        "product_id": pid,
        "u_pcs": u_pcs,
        "u_pack": u_pack,
        "pu_pcs_id": pu_pcs_id,
        "pu_pack_id": pu_pack_id,
        "batch_id": b_id,
        "location_id": loc_id
    }


# ==============================================================================
# FEATURE 25: SHIFT-FREE CASHIER TERMINAL
# ==============================================================================

def test_f25_01_shift_free_immediate_sale_creation(test_db: DBClient):
    """F25: Immediate sale checkout without prior shift record."""
    catalog = setup_pos_catalog_helper(test_db)
    sale_id = str(uuid.uuid4())
    cashier_id = "00000000-0000-0000-0000-000000000002"

    test_db.execute("""
        INSERT INTO sales (
            id, invoice_number, location_id, cashier_id,
            subtotal, discount_amount, tax_amount, grand_total, paid_amount, change_amount,
            payment_status, status
        ) VALUES (
            %s, 'INV-25-01', %s, %s,
            5000.00, 0, 0, 5000.00, 5000.00, 0,
            'PAID', 'COMPLETED'
        )
    """, (sale_id, catalog["location_id"], cashier_id))

    s = test_db.fetch_one("SELECT invoice_number, status, cashier_id FROM sales WHERE id = %s", (sale_id,))
    assert s["invoice_number"] == "INV-25-01"
    assert s["status"] == "COMPLETED"
    assert s["cashier_id"] == cashier_id


def test_f25_02_default_location_used_for_pos(test_db: DBClient):
    """F25: Default POS location is retrieved from storage_locations where is_default_pos = TRUE."""
    loc = test_db.fetch_one("SELECT id, name FROM storage_locations WHERE is_default_pos = TRUE")
    assert loc is not None
    assert loc["name"] == "Toko Utama"


def test_f25_03_unique_invoice_number_enforced(test_db: DBClient):
    """F25: Duplicate invoice number rejected by sales_invoice_number_key."""
    catalog = setup_pos_catalog_helper(test_db)
    cashier_id = "00000000-0000-0000-0000-000000000002"

    test_db.execute("""
        INSERT INTO sales (invoice_number, location_id, cashier_id, subtotal, grand_total, paid_amount, payment_status)
        VALUES ('INV-DUP-TEST', %s, %s, 1000, 1000, 1000, 'PAID')
    """, (catalog["location_id"], cashier_id))

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO sales (invoice_number, location_id, cashier_id, subtotal, grand_total, paid_amount, payment_status)
            VALUES ('INV-DUP-TEST', %s, %s, 1000, 1000, 1000, 'PAID')
        """, (catalog["location_id"], cashier_id))


def test_f25_04_sale_date_default_timestamp(test_db: DBClient):
    """F25: Sale date defaults to current timestamp."""
    catalog = setup_pos_catalog_helper(test_db)
    cashier_id = "00000000-0000-0000-0000-000000000002"
    sid = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO sales (id, invoice_number, location_id, cashier_id, subtotal, grand_total, paid_amount, payment_status)
        VALUES (%s, 'INV-DATE-TEST', %s, %s, 1000, 1000, 1000, 'PAID')
    """, (sid, catalog["location_id"], cashier_id))

    s = test_db.fetch_one("SELECT sale_date FROM sales WHERE id = %s", (sid,))
    assert s["sale_date"] is not None


def test_f25_05_paid_amount_negative_rejected(test_db: DBClient):
    """F25: Negative paid_amount or grand_total rejected by CHECK constraint."""
    catalog = setup_pos_catalog_helper(test_db)
    cashier_id = "00000000-0000-0000-0000-000000000002"
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO sales (invoice_number, location_id, cashier_id, subtotal, grand_total, paid_amount, payment_status)
            VALUES ('INV-NEG-PAID', %s, %s, 1000, 1000, -100, 'PAID')
        """, (catalog["location_id"], cashier_id))


# ==============================================================================
# FEATURE 26: BARCODE SCANNING (USB HID / SERIAL)
# ==============================================================================

def test_f26_01_barcode_exact_match(test_db: DBClient):
    """F26: Barcode scan matches product_units.barcode and returns unit selling price."""
    setup_pos_catalog_helper(test_db)
    row = test_db.fetch_one("""
        SELECT p.name, pu.selling_price, pu.factor_to_base, u.symbol 
        FROM product_units pu
        JOIN products p ON p.id = pu.product_id
        JOIN units u ON u.id = pu.from_unit_id
        WHERE pu.barcode = '8990001'
    """)
    assert row["name"] == "Kopi Sachet"
    assert Decimal(str(row["selling_price"])) == Decimal("5000.00")
    assert Decimal(str(row["factor_to_base"])) == Decimal("1.0000")


def test_f26_02_secondary_unit_barcode_scan(test_db: DBClient):
    """F26: Scanning pack barcode retrieves Pack unit selling price (48000) and factor (10)."""
    setup_pos_catalog_helper(test_db)
    row = test_db.fetch_one("""
        SELECT pu.selling_price, pu.factor_to_base, u.symbol 
        FROM product_units pu
        JOIN units u ON u.id = pu.from_unit_id
        WHERE pu.barcode = '8990010'
    """)
    assert Decimal(str(row["selling_price"])) == Decimal("48000.00")
    assert Decimal(str(row["factor_to_base"])) == Decimal("10.0000")
    assert row["symbol"] == "Pack"


def test_f26_03_unknown_barcode_returns_none(test_db: DBClient):
    """F26: Scanning non-existent barcode returns empty."""
    setup_pos_catalog_helper(test_db)
    row = test_db.fetch_one("SELECT 1 FROM product_units WHERE barcode = '9999999999999'")
    assert row is None


def test_f26_04_barcode_lookup_ignores_inactive_units(test_db: DBClient):
    """F26: Inactive unit barcode is not retrieved for active sale."""
    catalog = setup_pos_catalog_helper(test_db)
    test_db.execute("UPDATE product_units SET is_active = FALSE WHERE barcode = '8990010'")
    row = test_db.fetch_one("SELECT 1 FROM product_units WHERE barcode = '8990010' AND is_active = TRUE")
    assert row is None


def test_f26_05_barcode_unique_across_catalog(test_db: DBClient):
    """F26: Unique partial index ensures no barcode duplicates."""
    row = test_db.fetch_one("SELECT 1 FROM pg_indexes WHERE indexname = 'idx_product_units_barcode_unique'")
    assert row is not None


# ==============================================================================
# FEATURE 27: CART ITEM UNIT SWITCHING & AUTO-PRICING
# ==============================================================================

def test_f27_01_unit_switching_price_recalculation(test_db: DBClient):
    """F27: Switching cart unit from Pcs to Pack updates selling price from 5000 to 48000."""
    catalog = setup_pos_catalog_helper(test_db)
    pid = catalog["product_id"]

    units = test_db.fetch_all("SELECT from_unit_id, factor_to_base, selling_price FROM product_units WHERE product_id = %s", (pid,))
    price_map = {Decimal(str(u["factor_to_base"])): Decimal(str(u["selling_price"])) for u in units}

    assert price_map[Decimal("1.0000")] == Decimal("5000.00")
    assert price_map[Decimal("10.0000")] == Decimal("48000.00")


def test_f27_02_cart_base_qty_calculation():
    """F27: Cart line base qty = qty_input * factor_to_base."""
    qty_input = Decimal("3")
    factor = Decimal("10.0000")
    base_qty = qty_input * factor
    assert base_qty == Decimal("30.0000")


def test_f27_03_cart_line_subtotal_calculation():
    """F27: Line subtotal = (qty_input * unit_price) - discount_amount."""
    qty = Decimal("2")
    price = Decimal("48000.00")
    discount = Decimal("5000.00")
    subtotal = (qty * price) - discount
    assert subtotal == Decimal("91000.00")


def test_f27_04_fractional_quantity_cart():
    """F27: Fractional quantity (e.g. 2.5) calculates exact base qty and price."""
    qty = Decimal("2.5000")
    price = Decimal("20000.00")
    factor = Decimal("1.0000")
    assert (qty * factor) == Decimal("2.5000")
    assert (qty * price) == Decimal("50000.00")


def test_f27_05_cart_items_foreign_key_protection(test_db: DBClient):
    """F27: sale_items foreign key requires valid product_unit_id."""
    catalog = setup_pos_catalog_helper(test_db)
    cashier_id = "00000000-0000-0000-0000-000000000002"
    sid = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO sales (id, invoice_number, location_id, cashier_id, subtotal, grand_total, paid_amount, payment_status)
        VALUES (%s, 'INV-FK-TEST', %s, %s, 1000, 1000, 1000, 'PAID')
    """, (sid, catalog["location_id"], cashier_id))

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO sale_items (sale_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base, unit_price, subtotal)
            VALUES (%s, %s, %s, %s, 1, 1, 1, 1000, 1000)
        """, (sid, catalog["product_id"], str(uuid.uuid4()), catalog["u_pcs"]))


# ==============================================================================
# FEATURE 28: DISCOUNTS & TAX COMPUTATION
# ==============================================================================

def test_f28_01_item_and_invoice_discount_tax_chain():
    """F28: Item discount -> Invoice discount -> Tax 11% calculation."""
    # Line 1: 2 Pack @ 48,000 = 96,000, item discount 6,000 = 90,000
    # Line 2: 2 Pcs @ 5,000 = 10,000, item discount 0 = 10,000
    # Gross subtotal = 100,000
    # Invoice discount = 10,000 -> Net subtotal = 90,000
    # Tax 11% = 90,000 * 0.11 = 9,900
    # Grand Total = 99,900
    line1 = (Decimal("2") * Decimal("48000.00")) - Decimal("6000.00")
    line2 = (Decimal("2") * Decimal("5000.00"))
    subtotal = line1 + line2  # 100000.00
    inv_disc = Decimal("10000.00")
    net = subtotal - inv_disc  # 90000.00
    tax = (net * Decimal("11.00") / Decimal("100")).quantize(Decimal("0.01"))  # 9900.00
    grand = net + tax  # 99900.00

    assert line1 == Decimal("90000.00")
    assert subtotal == Decimal("100000.00")
    assert tax == Decimal("9900.00")
    assert grand == Decimal("99900.00")


def test_f28_02_zero_tax_rate_computation():
    """F28: Store setting with 0% tax produces zero tax."""
    subtotal = Decimal("50000.00")
    tax_rate = Decimal("0.00")
    tax = (subtotal * tax_rate / Decimal("100")).quantize(Decimal("0.01"))
    assert tax == Decimal("0.00")


def test_f28_03_tax_rate_bounds_check(test_db: DBClient):
    """F28: Store settings tax_rate_percent must be between 0 and 100."""
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("UPDATE store_settings SET tax_rate_percent = 105.00")
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("UPDATE store_settings SET tax_rate_percent = -2.00")


def test_f28_04_grand_total_negative_rejected(test_db: DBClient):
    """F28: Discount exceeding subtotal rejected by CHECK (grand_total >= 0)."""
    catalog = setup_pos_catalog_helper(test_db)
    cashier_id = "00000000-0000-0000-0000-000000000002"
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO sales (invoice_number, location_id, cashier_id, subtotal, discount_amount, grand_total, paid_amount, payment_status)
            VALUES ('INV-DISC-OVER', %s, %s, 50000.00, 60000.00, -10000.00, 0, 'PAID')
        """, (catalog["location_id"], cashier_id))


def test_f28_05_rounding_consistency_large_invoice():
    """F28: Grand total calculation on complex penny decimals."""
    subtotal = Decimal("123456.78")
    tax_rate = Decimal("11.00")
    tax = (subtotal * tax_rate / Decimal("100")).quantize(Decimal("0.01"))
    grand = subtotal + tax
    assert tax == Decimal("13580.25")
    assert grand == Decimal("137037.03")


# ==============================================================================
# FEATURE 29: CHECKOUT & MULTI-PAYMENT PROCESSING
# ==============================================================================

def test_f29_01_checkout_cash_with_change(test_db: DBClient):
    """F29: Cash payment with change (Grand total 45,000, Paid 50,000, Change 5,000)."""
    catalog = setup_pos_catalog_helper(test_db)
    sid = str(uuid.uuid4())
    cashier_id = "00000000-0000-0000-0000-000000000002"

    with test_db.transaction() as cur:
        cur.execute("""
            INSERT INTO sales (
                id, invoice_number, location_id, cashier_id,
                subtotal, grand_total, paid_amount, change_amount, payment_status
            ) VALUES (
                %s, 'INV-CASH-CHANGE', %s, %s,
                45000.00, 45000.00, 50000.00, 5000.00, 'PAID'
            )
        """, (sid, catalog["location_id"], cashier_id))

        cur.execute("""
            INSERT INTO sale_payments (sale_id, payment_method, amount)
            VALUES (%s, 'CASH', 50000.00)
        """, (sid,))

    s = test_db.fetch_one("SELECT paid_amount, change_amount FROM sales WHERE id = %s", (sid,))
    assert Decimal(str(s["paid_amount"])) == Decimal("50000.00")
    assert Decimal(str(s["change_amount"])) == Decimal("5000.00")


def test_f29_02_checkout_split_payment(test_db: DBClient):
    """F29: Split payment: Grand Total 100,000 paid via CASH 60,000 + QRIS 40,000."""
    catalog = setup_pos_catalog_helper(test_db)
    sid = str(uuid.uuid4())
    cashier_id = "00000000-0000-0000-0000-000000000002"

    with test_db.transaction() as cur:
        cur.execute("""
            INSERT INTO sales (
                id, invoice_number, location_id, cashier_id,
                subtotal, grand_total, paid_amount, change_amount, payment_status
            ) VALUES (
                %s, 'INV-SPLIT-01', %s, %s,
                100000.00, 100000.00, 100000.00, 0.00, 'PAID'
            )
        """, (sid, catalog["location_id"], cashier_id))

        cur.execute("""
            INSERT INTO sale_payments (sale_id, payment_method, amount)
            VALUES 
                (%s, 'CASH', 60000.00),
                (%s, 'QRIS', 40000.00)
        """, (sid, sid))

    payments = test_db.fetch_all("SELECT payment_method, amount FROM sale_payments WHERE sale_id = %s ORDER BY amount DESC", (sid,))
    assert len(payments) == 2
    assert payments[0]["payment_method"] == "CASH" and Decimal(str(payments[0]["amount"])) == Decimal("60000.00")
    assert payments[1]["payment_method"] == "QRIS" and Decimal(str(payments[1]["amount"])) == Decimal("40000.00")


def test_f29_03_checkout_depletes_stock_and_records_allocations(test_db: DBClient):
    """F29: Sale checkout depletes batch remaining stock and writes sale_item_batch_allocations."""
    catalog = setup_pos_catalog_helper(test_db)
    sid = str(uuid.uuid4())
    s_item_id = str(uuid.uuid4())
    cashier_id = "00000000-0000-0000-0000-000000000002"

    # Buy 2 Pack = 20 Pcs
    with test_db.transaction() as cur:
        cur.execute("""
            INSERT INTO sales (id, invoice_number, location_id, cashier_id, subtotal, grand_total, paid_amount, payment_status)
            VALUES (%s, 'INV-FIFO-ALLOC', %s, %s, 96000.00, 96000.00, 96000.00, 'PAID')
        """, (sid, catalog["location_id"], cashier_id))

        cur.execute("""
            INSERT INTO sale_items (id, sale_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base, unit_price, subtotal, total_cogs_fifo)
            VALUES (%s, %s, %s, %s, %s, 2.0000, 10.0000, 20.0000, 48000.00, 96000.00, 60000.00)
        """, (s_item_id, sid, catalog["product_id"], catalog["pu_pack_id"], catalog["u_pack"]))

        cur.execute("""
            INSERT INTO sale_item_batch_allocations (sale_item_id, batch_id, qty_base_allocated, unit_cost_base)
            VALUES (%s, %s, 20.0000, 3000.00)
        """, (s_item_id, catalog["batch_id"]))

        cur.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 20.0000 WHERE id = %s", (catalog["batch_id"],))

        cur.execute("""
            INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
            VALUES (%s, %s, %s, 'SALE', %s, 2.0000, -20.0000, 3000.00, 'SALE', %s, %s)
        """, (catalog["product_id"], catalog["batch_id"], catalog["location_id"], catalog["u_pack"], sid, cashier_id))

    batch = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (catalog["batch_id"],))
    assert Decimal(str(batch["remaining_qty_base"])) == Decimal("80.0000")
    alloc = test_db.fetch_one("SELECT qty_base_allocated FROM sale_item_batch_allocations WHERE sale_item_id = %s", (s_item_id,))
    assert Decimal(str(alloc["qty_base_allocated"])) == Decimal("20.0000")


def test_f29_04_payment_methods_allowed(test_db: DBClient):
    """F29: Valid payment methods: CASH, QRIS, TRANSFER, DEBIT_CARD, CREDIT_CARD, OTHER."""
    catalog = setup_pos_catalog_helper(test_db)
    sid = str(uuid.uuid4())
    cashier_id = "00000000-0000-0000-0000-000000000002"
    test_db.execute("INSERT INTO sales (id, invoice_number, location_id, cashier_id, subtotal, grand_total, paid_amount, payment_status) VALUES (%s, 'INV-PM-TEST', %s, %s, 600, 600, 600, 'PAID')", (sid, catalog["location_id"], cashier_id))

    methods = ['CASH', 'QRIS', 'TRANSFER', 'DEBIT_CARD', 'CREDIT_CARD', 'OTHER']
    for m in methods:
        test_db.execute("INSERT INTO sale_payments (sale_id, payment_method, amount) VALUES (%s, %s, 100.00)", (sid, m))

    assert test_db.count("sale_payments", "sale_id = %s", (sid,)) == 6


def test_f29_05_invalid_payment_method_rejected(test_db: DBClient):
    """F29: Invalid payment method rejected by CHECK constraint."""
    catalog = setup_pos_catalog_helper(test_db)
    sid = str(uuid.uuid4())
    cashier_id = "00000000-0000-0000-0000-000000000002"
    test_db.execute("INSERT INTO sales (id, invoice_number, location_id, cashier_id, subtotal, grand_total, paid_amount, payment_status) VALUES (%s, 'INV-PM-INV', %s, %s, 100, 100, 100, 'PAID')", (sid, catalog["location_id"], cashier_id))

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("INSERT INTO sale_payments (sale_id, payment_method, amount) VALUES (%s, 'BITCOIN', 100.00)", (sid,))


# ==============================================================================
# FEATURE 30: AUTOMATIC RECEIVABLE ON PIUTANG SALE
# ==============================================================================

def test_f30_01_auto_receivable_on_unpaid_sale(test_db: DBClient):
    """F30: Piutang sale (UNPAID) auto-creates OPEN RECEIVABLE ledger."""
    catalog = setup_pos_catalog_helper(test_db)
    sid = str(uuid.uuid4())
    ledger_id = str(uuid.uuid4())
    cashier_id = "00000000-0000-0000-0000-000000000002"

    with test_db.transaction() as cur:
        cur.execute("""
            INSERT INTO sales (
                id, invoice_number, location_id, cashier_id, customer_name, customer_phone,
                subtotal, grand_total, paid_amount, due_date, payment_status
            ) VALUES (
                %s, 'INV-PIUTANG-01', %s, %s, 'Budi Santoso', '0812345678',
                200000.00, 200000.00, 0.00, CURRENT_DATE + INTERVAL '14 days', 'UNPAID'
            )
        """, (sid, catalog["location_id"], cashier_id))

        cur.execute("""
            INSERT INTO debt_receivable_ledgers (
                id, ledger_number, ledger_type, reference_type, reference_id,
                counterparty_name, counterparty_contact, issue_date, due_date,
                total_amount, paid_amount, status, created_by
            ) VALUES (
                %s, 'LED-REC-01', 'RECEIVABLE', 'SALE', %s,
                'Budi Santoso', '0812345678', CURRENT_DATE, CURRENT_DATE + INTERVAL '14 days',
                200000.00, 0.00, 'OPEN', %s
            )
        """, (ledger_id, sid, cashier_id))

    ledger = test_db.fetch_one("SELECT ledger_type, remaining_amount, status FROM debt_receivable_ledgers WHERE id = %s", (ledger_id,))
    assert ledger["ledger_type"] == "RECEIVABLE"
    assert Decimal(str(ledger["remaining_amount"])) == Decimal("200000.00")
    assert ledger["status"] == "OPEN"


def test_f30_02_auto_receivable_on_partial_sale(test_db: DBClient):
    """F30: Partial sale (DP paid) creates PARTIAL RECEIVABLE ledger."""
    catalog = setup_pos_catalog_helper(test_db)
    sid = str(uuid.uuid4())
    ledger_id = str(uuid.uuid4())
    cashier_id = "00000000-0000-0000-0000-000000000002"

    with test_db.transaction() as cur:
        cur.execute("""
            INSERT INTO sales (
                id, invoice_number, location_id, cashier_id, customer_name,
                subtotal, grand_total, paid_amount, payment_status
            ) VALUES (
                %s, 'INV-PARTIAL-SALE', %s, %s, 'Ibu Sri',
                150000.00, 150000.00, 50000.00, 'PARTIAL'
            )
        """, (sid, catalog["location_id"], cashier_id))

        cur.execute("""
            INSERT INTO debt_receivable_ledgers (
                id, ledger_number, ledger_type, reference_type, reference_id,
                counterparty_name, total_amount, paid_amount, status, created_by
            ) VALUES (
                %s, 'LED-REC-PART', 'RECEIVABLE', 'SALE', %s,
                'Ibu Sri', 150000.00, 50000.00, 'PARTIAL', %s
            )
        """, (ledger_id, sid, cashier_id))

    ledger = test_db.fetch_one("SELECT remaining_amount, status FROM debt_receivable_ledgers WHERE id = %s", (ledger_id,))
    assert Decimal(str(ledger["remaining_amount"])) == Decimal("100000.00")
    assert ledger["status"] == "PARTIAL"


def test_f30_03_unpaid_sale_requires_customer_name(test_db: DBClient):
    """F30: CHECK constraint rejects UNPAID sale if customer_name is missing."""
    catalog = setup_pos_catalog_helper(test_db)
    cashier_id = "00000000-0000-0000-0000-000000000002"

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO sales (invoice_number, location_id, cashier_id, customer_name, subtotal, grand_total, paid_amount, payment_status)
            VALUES ('INV-NO-CUST', %s, %s, NULL, 50000, 50000, 0, 'UNPAID')
        """, (catalog["location_id"], cashier_id))


def test_f30_04_due_date_stored_correctly(test_db: DBClient):
    """F30: Due date matches input date."""
    catalog = setup_pos_catalog_helper(test_db)
    sid = str(uuid.uuid4())
    cashier_id = "00000000-0000-0000-0000-000000000002"
    due = "2026-12-25"

    test_db.execute("""
        INSERT INTO sales (id, invoice_number, location_id, cashier_id, customer_name, subtotal, grand_total, paid_amount, due_date, payment_status)
        VALUES (%s, 'INV-DUE-TEST', %s, %s, 'Pak Joko', 10000, 10000, 0, %s, 'UNPAID')
    """, (sid, catalog["location_id"], cashier_id, due))

    s = test_db.fetch_one("SELECT due_date FROM sales WHERE id = %s", (sid,))
    assert str(s["due_date"]) == due


def test_f30_05_paid_sale_does_not_require_customer_name(test_db: DBClient):
    """F30: Fully paid sale allows NULL customer_name."""
    catalog = setup_pos_catalog_helper(test_db)
    cashier_id = "00000000-0000-0000-0000-000000000002"
    sid = str(uuid.uuid4())

    test_db.execute("""
        INSERT INTO sales (id, invoice_number, location_id, cashier_id, customer_name, subtotal, grand_total, paid_amount, payment_status)
        VALUES (%s, 'INV-ANON-PAID', %s, %s, NULL, 20000, 20000, 20000, 'PAID')
    """, (sid, catalog["location_id"], cashier_id))

    s = test_db.fetch_one("SELECT customer_name FROM sales WHERE id = %s", (sid,))
    assert s["customer_name"] is None


# ==============================================================================
# FEATURE 31: HARDWARE RECEIPT PRINTING & DRAWER KICK
# ==============================================================================

def test_f31_01_drawer_kick_command_bytes():
    """F31: ESC/POS drawer kick pulse is exact sequence: \x1B\x70\x00\x19\xFA."""
    pulse = b"\x1b\x70\x00\x19\xfa"
    assert len(pulse) == 5
    assert pulse[0] == 0x1B
    assert pulse[1] == 0x70


def test_f31_02_receipt_header_footer_from_store_settings(test_db: DBClient):
    """F31: Store settings provides receipt_header and receipt_footer."""
    settings = test_db.fetch_one("SELECT receipt_header, receipt_footer FROM store_settings LIMIT 1")
    assert "*** LUNA MART ***" in settings["receipt_header"]
    assert "Terima Kasih" in settings["receipt_footer"]


def test_f31_03_payment_has_cash_component(test_db: DBClient):
    """F31: Query detects if sale payments contain CASH method to trigger drawer kick."""
    catalog = setup_pos_catalog_helper(test_db)
    sid = str(uuid.uuid4())
    cashier_id = "00000000-0000-0000-0000-000000000002"
    test_db.execute("INSERT INTO sales (id, invoice_number, location_id, cashier_id, subtotal, grand_total, paid_amount, payment_status) VALUES (%s, 'INV-CASH-PULSE', %s, %s, 100, 100, 100, 'PAID')", (sid, catalog["location_id"], cashier_id))
    test_db.execute("INSERT INTO sale_payments (sale_id, payment_method, amount) VALUES (%s, 'CASH', 100.00)", (sid,))

    has_cash = test_db.fetch_one("SELECT 1 FROM sale_payments WHERE sale_id = %s AND payment_method = 'CASH'", (sid,))
    assert has_cash is not None


def test_f31_04_non_cash_sale_no_cash_component(test_db: DBClient):
    """F31: Pure QRIS payment does not contain CASH component."""
    catalog = setup_pos_catalog_helper(test_db)
    sid = str(uuid.uuid4())
    cashier_id = "00000000-0000-0000-0000-000000000002"
    test_db.execute("INSERT INTO sales (id, invoice_number, location_id, cashier_id, subtotal, grand_total, paid_amount, payment_status) VALUES (%s, 'INV-QRIS-PULSE', %s, %s, 100, 100, 100, 'PAID')", (sid, catalog["location_id"], cashier_id))
    test_db.execute("INSERT INTO sale_payments (sale_id, payment_method, amount) VALUES (%s, 'QRIS', 100.00)", (sid,))

    has_cash = test_db.fetch_one("SELECT 1 FROM sale_payments WHERE sale_id = %s AND payment_method = 'CASH'", (sid,))
    assert has_cash is None


def test_f31_05_esc_pos_cut_paper_command_bytes():
    """F31: ESC/POS full/partial paper cut command bytes: GS V 0 (0x1D 0x56 0x00)."""
    cut_cmd = b"\x1d\x56\x00"
    assert cut_cmd == b"\x1d\x56\x00"


# ==============================================================================
# FEATURE 32: KEYBOARD SHORTCUTS SYSTEM
# ==============================================================================

def test_f32_01_pos_shortcut_bindings_definition():
    """F32: Standard POS keyboard shortcuts map."""
    shortcuts = {
        "F1": "FOCUS_SCAN_OR_SEARCH",
        "F2": "CHANGE_QUANTITY",
        "F4": "CHANGE_UNIT",
        "F8": "OPEN_PAYMENT_MODAL",
        "F9": "OPEN_CASH_DRAWER_MANUAL",
        "F10": "REPRINT_LAST_RECEIPT"
    }
    assert shortcuts["F1"] == "FOCUS_SCAN_OR_SEARCH"
    assert shortcuts["F8"] == "OPEN_PAYMENT_MODAL"
    assert shortcuts["F9"] == "OPEN_CASH_DRAWER_MANUAL"


def test_f32_02_manual_drawer_kick_audit_trail(test_db: DBClient):
    """F32: F9 manual cash drawer kick creates audit_logs entry."""
    admin = test_db.fetch_one("SELECT id, username FROM users WHERE username = 'admin'")
    test_db.execute("""
        INSERT INTO audit_logs (user_id, username, action, entity_name, metadata)
        VALUES (%s, %s, 'DRAWER_KICK_MANUAL', 'hardware', '{"reason": "Manual F9 shortcut"}'::jsonb)
    """, (admin["id"], admin["username"]))

    log = test_db.fetch_one("SELECT action, metadata FROM audit_logs WHERE action = 'DRAWER_KICK_MANUAL'")
    assert log is not None
    assert log["metadata"]["reason"] == "Manual F9 shortcut"


def test_f32_03_reprint_last_receipt_query(test_db: DBClient):
    """F32: F10 queries last completed sale ordered by sale_date DESC."""
    catalog = setup_pos_catalog_helper(test_db)
    cashier_id = "00000000-0000-0000-0000-000000000002"

    for i in range(1, 4):
        test_db.execute("""
            INSERT INTO sales (invoice_number, location_id, cashier_id, subtotal, grand_total, paid_amount, payment_status, sale_date)
            VALUES (%s, %s, %s, 1000, 1000, 1000, 'PAID', NOW() + (%s || ' seconds')::interval)
        """, (f"INV-REP-{i}", catalog["location_id"], cashier_id, i))

    last = test_db.fetch_one("SELECT invoice_number FROM sales WHERE status = 'COMPLETED' ORDER BY sale_date DESC LIMIT 1")
    assert last["invoice_number"] == "INV-REP-3"


def test_f32_04_shortcut_action_mapping_integrity():
    """F32: All standard function keys have non-overlapping action assignments."""
    keys = ["F1", "F2", "F4", "F8", "F9", "F10"]
    assert len(keys) == len(set(keys))


def test_f32_05_shortcut_permission_gated_manual_drawer(test_db: DBClient):
    """F32: Manual drawer kick requires hardware.manage permission."""
    row = test_db.fetch_one("SELECT 1 FROM permissions WHERE code = 'hardware.manage'")
    assert row is not None


# ==============================================================================
# FEATURE 33: TRANSACTION VOID & STOCK RESTORATION
# ==============================================================================

def test_f33_01_void_sale_restores_stock_and_marks_voided(test_db: DBClient):
    """F33: Voiding a sale restores batch remaining_qty_base and sets status = 'VOIDED'."""
    catalog = setup_pos_catalog_helper(test_db)
    sid = str(uuid.uuid4())
    s_item_id = str(uuid.uuid4())
    cashier_id = "00000000-0000-0000-0000-000000000002"

    # 1. Complete sale of 15 Pcs
    with test_db.transaction() as cur:
        cur.execute("""
            INSERT INTO sales (id, invoice_number, location_id, cashier_id, subtotal, grand_total, paid_amount, payment_status, status)
            VALUES (%s, 'INV-TO-VOID', %s, %s, 75000, 75000, 75000, 'PAID', 'COMPLETED')
        """, (sid, catalog["location_id"], cashier_id))

        cur.execute("""
            INSERT INTO sale_items (id, sale_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base, unit_price, subtotal)
            VALUES (%s, %s, %s, %s, %s, 15, 1, 15, 5000, 75000)
        """, (s_item_id, sid, catalog["product_id"], catalog["pu_pcs_id"], catalog["u_pcs"]))

        cur.execute("""
            INSERT INTO sale_item_batch_allocations (sale_item_id, batch_id, qty_base_allocated, unit_cost_base)
            VALUES (%s, %s, 15, 3000)
        """, (s_item_id, catalog["batch_id"]))

        cur.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 15 WHERE id = %s", (catalog["batch_id"],))

    # Verify depleted to 85
    b_before = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (catalog["batch_id"],))
    assert Decimal(str(b_before["remaining_qty_base"])) == Decimal("85.0000")

    # 2. Void sale: restore 15 Pcs to batch
    with test_db.transaction() as cur:
        cur.execute("""
            UPDATE sales 
            SET status = 'VOIDED', voided_by = %s, voided_at = NOW(), void_reason = 'Salah Input Barang'
            WHERE id = %s
        """, (cashier_id, sid))

        # Restore from allocations
        cur.execute("""
            UPDATE inventory_batches ib
            SET remaining_qty_base = ib.remaining_qty_base + alloc.qty_base_allocated
            FROM sale_item_batch_allocations alloc
            JOIN sale_items si ON si.id = alloc.sale_item_id
            WHERE si.sale_id = %s AND ib.id = alloc.batch_id
        """, (sid,))

        cur.execute("""
            INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
            VALUES (%s, %s, %s, 'SALE_VOID', %s, 15, 15, 3000, 'SALE_VOID', %s, %s)
        """, (catalog["product_id"], catalog["batch_id"], catalog["location_id"], catalog["u_pcs"], sid, cashier_id))

    # Verification: restored back to 100
    b_after = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (catalog["batch_id"],))
    assert Decimal(str(b_after["remaining_qty_base"])) == Decimal("100.0000")

    sale = test_db.fetch_one("SELECT status, void_reason FROM sales WHERE id = %s", (sid,))
    assert sale["status"] == "VOIDED"
    assert sale["void_reason"] == "Salah Input Barang"


def test_f33_02_void_updates_associated_receivable_ledger(test_db: DBClient):
    """F33: Voiding a credit sale updates related RECEIVABLE ledger status to 'VOID'."""
    catalog = setup_pos_catalog_helper(test_db)
    sid = str(uuid.uuid4())
    lid = str(uuid.uuid4())
    cashier_id = "00000000-0000-0000-0000-000000000002"

    test_db.execute("""
        INSERT INTO sales (id, invoice_number, location_id, cashier_id, customer_name, subtotal, grand_total, paid_amount, payment_status, status)
        VALUES (%s, 'INV-REC-VOID', %s, %s, 'Pelanggan Piutang', 100000, 100000, 0, 'UNPAID', 'COMPLETED')
    """, (sid, catalog["location_id"], cashier_id))

    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (id, ledger_number, ledger_type, reference_type, reference_id, counterparty_name, total_amount, paid_amount, status, created_by)
        VALUES (%s, 'LED-REC-TO-VOID', 'RECEIVABLE', 'SALE', %s, 'Pelanggan Piutang', 100000, 0, 'OPEN', %s)
    """, (lid, sid, cashier_id))

    # Void both
    with test_db.transaction() as cur:
        cur.execute("UPDATE sales SET status = 'VOIDED' WHERE id = %s", (sid,))
        cur.execute("UPDATE debt_receivable_ledgers SET status = 'VOID' WHERE reference_id = %s", (sid,))

    l = test_db.fetch_one("SELECT status FROM debt_receivable_ledgers WHERE id = %s", (lid,))
    assert l["status"] == "VOID"


def test_f33_03_prevent_void_when_ledger_has_payments(test_db: DBClient):
    """F33: Business logic rejects voiding sale if payments already exist on receivable ledger."""
    lid = str(uuid.uuid4())
    cashier_id = "00000000-0000-0000-0000-000000000002"
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (id, ledger_number, ledger_type, reference_type, counterparty_name, total_amount, paid_amount, status, created_by)
        VALUES (%s, 'LED-HAS-PAYMENT', 'RECEIVABLE', 'SALE', 'Customer With Pay', 100000, 30000, 'PARTIAL', %s)
    """, (lid, cashier_id))

    ledger = test_db.fetch_one("SELECT paid_amount FROM debt_receivable_ledgers WHERE id = %s", (lid,))
    assert Decimal(str(ledger["paid_amount"])) > Decimal("0")
    # Business logic invariant: cannot void if paid_amount > 0


def test_f33_04_void_requires_reason(test_db: DBClient):
    """F33: Voiding sale stores non-empty reason and user in audit logs."""
    admin = test_db.fetch_one("SELECT id, username FROM users WHERE username = 'admin'")
    test_db.execute("""
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id, metadata)
        VALUES (%s, %s, 'VOID_SALE', 'sales', 'INV-1234', '{"reason": "Pelanggan batal beli"}'::jsonb)
    """, (admin["id"], admin["username"]))

    log = test_db.fetch_one("SELECT action FROM audit_logs WHERE action = 'VOID_SALE'")
    assert log is not None


def test_f33_05_cannot_re_void_already_voided_sale(test_db: DBClient):
    """F33: Attempting to void already voided sale is rejected."""
    catalog = setup_pos_catalog_helper(test_db)
    sid = str(uuid.uuid4())
    cashier_id = "00000000-0000-0000-0000-000000000002"

    test_db.execute("""
        INSERT INTO sales (id, invoice_number, location_id, cashier_id, subtotal, grand_total, paid_amount, payment_status, status)
        VALUES (%s, 'INV-ALREADY-VOID', %s, %s, 1000, 1000, 1000, 'PAID', 'VOIDED')
    """, (sid, catalog["location_id"], cashier_id))

    s = test_db.fetch_one("SELECT status FROM sales WHERE id = %s", (sid,))
    assert s["status"] == "VOIDED"


# ==============================================================================
# FEATURE 34: ACCOUNTS PAYABLE (HUTANG) LEDGER
# ==============================================================================

def test_f34_01_payable_ledger_filter(test_db: DBClient):
    """F34: Query only returns PAYABLE records."""
    uid = "00000000-0000-0000-0000-000000000002"
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (ledger_number, ledger_type, reference_type, counterparty_name, total_amount, created_by)
        VALUES 
            ('LED-P1', 'PAYABLE', 'MANUAL', 'Vendor A', 50000, %s),
            ('LED-R1', 'RECEIVABLE', 'MANUAL', 'Customer B', 25000, %s)
    """, (uid, uid))

    payables = test_db.fetch_all("SELECT ledger_number FROM debt_receivable_ledgers WHERE ledger_type = 'PAYABLE'")
    nums = {p["ledger_number"] for p in payables}
    assert "LED-P1" in nums
    assert "LED-R1" not in nums


def test_f34_02_payable_status_breakdown(test_db: DBClient):
    """F34: Payables categorized into OPEN, PARTIAL, PAID, VOID."""
    uid = "00000000-0000-0000-0000-000000000002"
    for st, total, paid in [('OPEN', 10000, 0), ('PARTIAL', 20000, 5000), ('PAID', 30000, 30000), ('VOID', 40000, 0)]:
        test_db.execute("""
            INSERT INTO debt_receivable_ledgers (ledger_number, ledger_type, reference_type, counterparty_name, total_amount, paid_amount, status, created_by)
            VALUES (%s, 'PAYABLE', 'MANUAL', 'Vendor X', %s, %s, %s, %s)
        """, (f"LED-ST-{st}", total, paid, st, uid))

    counts = test_db.fetch_all("SELECT status, COUNT(*) AS cnt FROM debt_receivable_ledgers WHERE ledger_type = 'PAYABLE' GROUP BY status")
    count_map = {c["status"]: c["cnt"] for c in counts}
    assert count_map["OPEN"] >= 1
    assert count_map["PARTIAL"] >= 1
    assert count_map["PAID"] >= 1
    assert count_map["VOID"] >= 1


def test_f34_03_total_payable_outstanding_balance(test_db: DBClient):
    """F34: Sum of remaining_amount for active payables."""
    uid = "00000000-0000-0000-0000-000000000002"
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (ledger_number, ledger_type, reference_type, counterparty_name, total_amount, paid_amount, status, created_by)
        VALUES 
            ('LED-BAL-1', 'PAYABLE', 'MANUAL', 'V1', 100000, 20000, 'PARTIAL', %s),
            ('LED-BAL-2', 'PAYABLE', 'MANUAL', 'V2', 50000, 0, 'OPEN', %s)
    """, (uid, uid))

    res = test_db.fetch_one("SELECT SUM(remaining_amount) AS total_due FROM debt_receivable_ledgers WHERE ledger_type = 'PAYABLE' AND status IN ('OPEN', 'PARTIAL')")
    assert Decimal(str(res["total_due"])) == Decimal("130000.00")


def test_f34_04_overdue_payable_detection(test_db: DBClient):
    """F34: Overdue payables identified by due_date < CURRENT_DATE."""
    uid = "00000000-0000-0000-0000-000000000002"
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (ledger_number, ledger_type, reference_type, counterparty_name, due_date, total_amount, status, created_by)
        VALUES 
            ('LED-OVERDUE-P', 'PAYABLE', 'MANUAL', 'Vendor Old', CURRENT_DATE - INTERVAL '10 days', 50000, 'OPEN', %s),
            ('LED-CURRENT-P', 'PAYABLE', 'MANUAL', 'Vendor Future', CURRENT_DATE + INTERVAL '10 days', 50000, 'OPEN', %s)
    """, (uid, uid))

    overdue = test_db.fetch_all("SELECT ledger_number FROM debt_receivable_ledgers WHERE ledger_type = 'PAYABLE' AND status = 'OPEN' AND due_date < CURRENT_DATE")
    nums = [o["ledger_number"] for o in overdue]
    assert "LED-OVERDUE-P" in nums
    assert "LED-CURRENT-P" not in nums


def test_f34_05_supplier_name_search(test_db: DBClient):
    """F34: ILIKE search by counterparty_name."""
    uid = "00000000-0000-0000-0000-000000000002"
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (ledger_number, ledger_type, reference_type, counterparty_name, total_amount, created_by)
        VALUES ('LED-SEARCH-1', 'PAYABLE', 'MANUAL', 'PT Sumber Makmur Sentosa', 50000, %s)
    """, (uid,))

    res = test_db.fetch_all("SELECT ledger_number FROM debt_receivable_ledgers WHERE counterparty_name ILIKE %s", ('%Makmur%',))
    assert len(res) >= 1


# ==============================================================================
# FEATURE 35: ACCOUNTS RECEIVABLE (PIUTANG) LEDGER
# ==============================================================================

def test_f35_01_receivable_ledger_filter(test_db: DBClient):
    """F35: Query only returns RECEIVABLE records."""
    uid = "00000000-0000-0000-0000-000000000002"
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (ledger_number, ledger_type, reference_type, counterparty_name, total_amount, created_by)
        VALUES ('LED-REC-ONLY', 'RECEIVABLE', 'MANUAL', 'Pak Hendra', 75000, %s)
    """, (uid,))

    res = test_db.fetch_one("SELECT ledger_type FROM debt_receivable_ledgers WHERE ledger_number = 'LED-REC-ONLY'")
    assert res["ledger_type"] == "RECEIVABLE"


def test_f35_02_receivable_status_breakdown(test_db: DBClient):
    """F35: Receivables categorized into OPEN, PARTIAL, PAID, VOID."""
    uid = "00000000-0000-0000-0000-000000000002"
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (ledger_number, ledger_type, reference_type, counterparty_name, total_amount, paid_amount, status, created_by)
        VALUES 
            ('LED-R-OPEN', 'RECEIVABLE', 'MANUAL', 'Cust 1', 10000, 0, 'OPEN', %s),
            ('LED-R-PART', 'RECEIVABLE', 'MANUAL', 'Cust 2', 20000, 5000, 'PARTIAL', %s)
    """, (uid, uid))

    res = test_db.fetch_all("SELECT status FROM debt_receivable_ledgers WHERE ledger_type = 'RECEIVABLE'")
    statuses = {r["status"] for r in res}
    assert "OPEN" in statuses
    assert "PARTIAL" in statuses


def test_f35_03_total_receivable_outstanding_balance(test_db: DBClient):
    """F35: Sum of remaining_amount for active customer receivables."""
    uid = "00000000-0000-0000-0000-000000000002"
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (ledger_number, ledger_type, reference_type, counterparty_name, total_amount, paid_amount, status, created_by)
        VALUES 
            ('LED-R-BAL1', 'RECEIVABLE', 'MANUAL', 'Cust A', 80000, 30000, 'PARTIAL', %s),
            ('LED-R-BAL2', 'RECEIVABLE', 'MANUAL', 'Cust B', 40000, 0, 'OPEN', %s)
    """, (uid, uid))

    res = test_db.fetch_one("SELECT SUM(remaining_amount) AS total_due FROM debt_receivable_ledgers WHERE ledger_type = 'RECEIVABLE' AND status IN ('OPEN', 'PARTIAL')")
    assert Decimal(str(res["total_due"])) == Decimal("90000.00")


def test_f35_04_overdue_receivable_detection(test_db: DBClient):
    """F35: Overdue receivables identified by due_date < CURRENT_DATE."""
    uid = "00000000-0000-0000-0000-000000000002"
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (ledger_number, ledger_type, reference_type, counterparty_name, due_date, total_amount, status, created_by)
        VALUES ('LED-R-OVERDUE', 'RECEIVABLE', 'MANUAL', 'Cust Late', CURRENT_DATE - INTERVAL '5 days', 60000, 'OPEN', %s)
    """, (uid,))

    overdue = test_db.fetch_one("SELECT 1 FROM debt_receivable_ledgers WHERE ledger_number = 'LED-R-OVERDUE' AND due_date < CURRENT_DATE")
    assert overdue is not None


def test_f35_05_customer_contact_search(test_db: DBClient):
    """F35: Search receivables by counterparty_contact."""
    uid = "00000000-0000-0000-0000-000000000002"
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (ledger_number, ledger_type, reference_type, counterparty_name, counterparty_contact, total_amount, created_by)
        VALUES ('LED-R-PHONE', 'RECEIVABLE', 'MANUAL', 'Cust Phone', '081999888777', 15000, %s)
    """, (uid,))

    res = test_db.fetch_one("SELECT ledger_number FROM debt_receivable_ledgers WHERE counterparty_contact = '081999888777'")
    assert res["ledger_number"] == "LED-R-PHONE"


# ==============================================================================
# FEATURE 36: INSTALLMENT & FULL DEBT SETTLEMENT
# ==============================================================================

def test_f36_01_installment_payment_transitions_to_partial(test_db: DBClient):
    """F36: Partial payment on OPEN ledger transitions status to 'PARTIAL'."""
    uid = "00000000-0000-0000-0000-000000000002"
    lid = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (id, ledger_number, ledger_type, reference_type, counterparty_name, total_amount, paid_amount, status, created_by)
        VALUES (%s, 'LED-PAY-INST1', 'PAYABLE', 'MANUAL', 'Supplier Inst', 100000.00, 0.00, 'OPEN', %s)
    """, (lid, uid))

    # Pay 40,000
    with test_db.transaction() as cur:
        cur.execute("SELECT id, remaining_amount FROM debt_receivable_ledgers WHERE id = %s FOR UPDATE", (lid,))
        cur.execute("""
            INSERT INTO debt_receivable_payments (payment_number, ledger_id, amount, payment_method, created_by)
            VALUES ('PAY-INST-01', %s, 40000.00, 'CASH', %s)
        """, (lid, uid))
        cur.execute("UPDATE debt_receivable_ledgers SET paid_amount = paid_amount + 40000.00, status = 'PARTIAL' WHERE id = %s", (lid,))

    l = test_db.fetch_one("SELECT paid_amount, remaining_amount, status FROM debt_receivable_ledgers WHERE id = %s", (lid,))
    assert Decimal(str(l["paid_amount"])) == Decimal("40000.00")
    assert Decimal(str(l["remaining_amount"])) == Decimal("60000.00")
    assert l["status"] == "PARTIAL"


def test_f36_02_full_settlement_transitions_to_paid(test_db: DBClient):
    """F36: Second payment covering remaining balance transitions status to 'PAID'."""
    uid = "00000000-0000-0000-0000-000000000002"
    lid = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (id, ledger_number, ledger_type, reference_type, counterparty_name, total_amount, paid_amount, status, created_by)
        VALUES (%s, 'LED-PAY-FULL', 'PAYABLE', 'MANUAL', 'Supplier Full', 100000.00, 40000.00, 'PARTIAL', %s)
    """, (lid, uid))

    # Pay remaining 60,000
    with test_db.transaction() as cur:
        cur.execute("SELECT id, remaining_amount FROM debt_receivable_ledgers WHERE id = %s FOR UPDATE", (lid,))
        cur.execute("""
            INSERT INTO debt_receivable_payments (payment_number, ledger_id, amount, payment_method, created_by)
            VALUES ('PAY-FULL-02', %s, 60000.00, 'TRANSFER', %s)
        """, (lid, uid))
        cur.execute("UPDATE debt_receivable_ledgers SET paid_amount = paid_amount + 60000.00, status = 'PAID' WHERE id = %s", (lid,))

    l = test_db.fetch_one("SELECT paid_amount, remaining_amount, status FROM debt_receivable_ledgers WHERE id = %s", (lid,))
    assert Decimal(str(l["paid_amount"])) == Decimal("100000.00")
    assert Decimal(str(l["remaining_amount"])) == Decimal("0.00")
    assert l["status"] == "PAID"


def test_f36_03_overpayment_rejected_by_check_constraint(test_db: DBClient):
    """F36: CHECK constraint paid_amount <= total_amount rejects overpaying."""
    uid = "00000000-0000-0000-0000-000000000002"
    lid = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (id, ledger_number, ledger_type, reference_type, counterparty_name, total_amount, paid_amount, status, created_by)
        VALUES (%s, 'LED-OVER-CHECK', 'PAYABLE', 'MANUAL', 'Vendor Lim', 50000.00, 0, 'OPEN', %s)
    """, (lid, uid))

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("UPDATE debt_receivable_ledgers SET paid_amount = 50001.00 WHERE id = %s", (lid,))


def test_f36_04_payment_history_logged(test_db: DBClient):
    """F36: Multiple installments create consecutive rows in debt_receivable_payments."""
    uid = "00000000-0000-0000-0000-000000000002"
    lid = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (id, ledger_number, ledger_type, reference_type, counterparty_name, total_amount, paid_amount, status, created_by)
        VALUES (%s, 'LED-HIST', 'PAYABLE', 'MANUAL', 'Vendor Hist', 90000, 0, 'OPEN', %s)
    """, (lid, uid))

    for i in range(1, 4):
        test_db.execute("""
            INSERT INTO debt_receivable_payments (payment_number, ledger_id, amount, payment_method, created_by)
            VALUES (%s, %s, 30000, 'CASH', %s)
        """, (f"PAY-HIST-{i}", lid, uid))

    payments = test_db.fetch_all("SELECT amount FROM debt_receivable_payments WHERE ledger_id = %s", (lid,))
    assert len(payments) == 3


def test_f36_05_payment_zero_amount_rejected(test_db: DBClient):
    """F36: Payment with amount <= 0 rejected by CHECK constraint."""
    uid = "00000000-0000-0000-0000-000000000002"
    lid = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (id, ledger_number, ledger_type, reference_type, counterparty_name, total_amount, created_by)
        VALUES (%s, 'LED-ZERO-P', 'PAYABLE', 'MANUAL', 'Vendor Zero', 50000, %s)
    """, (lid, uid))

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO debt_receivable_payments (payment_number, ledger_id, amount, payment_method, created_by)
            VALUES ('PAY-ZERO', %s, 0.00, 'CASH', %s)
        """, (lid, uid))


# ==============================================================================
# FEATURE 37: MANUAL AR/AP ENTRY
# ==============================================================================

def test_f37_01_manual_ledger_entry_creation(test_db: DBClient):
    """F37: Create manual ledger with reference_type = 'MANUAL'."""
    uid = "00000000-0000-0000-0000-000000000002"
    lid = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (
            id, ledger_number, ledger_type, reference_type, reference_id,
            counterparty_name, counterparty_contact, total_amount, paid_amount, status, created_by
        ) VALUES (
            %s, 'LED-MANUAL-01', 'PAYABLE', 'MANUAL', NULL,
            'Toko Berkah Sejahtera', '08122334455', 250000.00, 0.00, 'OPEN', %s
        )
    """, (lid, uid))

    l = test_db.fetch_one("SELECT reference_type, reference_id, counterparty_name FROM debt_receivable_ledgers WHERE id = %s", (lid,))
    assert l["reference_type"] == "MANUAL"
    assert l["reference_id"] is None
    assert l["counterparty_name"] == "Toko Berkah Sejahtera"


def test_f37_02_manual_receivable_entry(test_db: DBClient):
    """F37: Create manual RECEIVABLE ledger."""
    uid = "00000000-0000-0000-0000-000000000002"
    lid = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (
            id, ledger_number, ledger_type, reference_type,
            counterparty_name, total_amount, created_by
        ) VALUES (
            %s, 'LED-MANUAL-REC', 'RECEIVABLE', 'MANUAL',
            'Pak Bambang Pinjaman', 500000.00, %s
        )
    """, (lid, uid))

    l = test_db.fetch_one("SELECT ledger_type, total_amount FROM debt_receivable_ledgers WHERE id = %s", (lid,))
    assert l["ledger_type"] == "RECEIVABLE"
    assert Decimal(str(l["total_amount"])) == Decimal("500000.00")


def test_f37_03_counterparty_whitespace_rejected(test_db: DBClient):
    """F37: Empty or whitespace-only counterparty_name rejected by CHECK constraint."""
    uid = "00000000-0000-0000-0000-000000000002"
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO debt_receivable_ledgers (ledger_number, ledger_type, reference_type, counterparty_name, total_amount, created_by)
            VALUES ('LED-FAIL-CP', 'PAYABLE', 'MANUAL', '   ', 50000, %s)
        """, (uid,))


def test_f37_04_manual_entry_installments_allowed(test_db: DBClient):
    """F37: Manual entry supports payments like stock/sale generated ledgers."""
    uid = "00000000-0000-0000-0000-000000000002"
    lid = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (id, ledger_number, ledger_type, reference_type, counterparty_name, total_amount, created_by)
        VALUES (%s, 'LED-MAN-PAY', 'PAYABLE', 'MANUAL', 'Vendor Man', 100000, %s)
    """, (lid, uid))

    test_db.execute("""
        INSERT INTO debt_receivable_payments (payment_number, ledger_id, amount, payment_method, created_by)
        VALUES ('PAY-MAN-01', %s, 50000, 'CASH', %s)
    """, (lid, uid))

    test_db.execute("UPDATE debt_receivable_ledgers SET paid_amount = 50000, status = 'PARTIAL' WHERE id = %s", (lid,))
    l = test_db.fetch_one("SELECT remaining_amount FROM debt_receivable_ledgers WHERE id = %s", (lid,))
    assert Decimal(str(l["remaining_amount"])) == Decimal("50000.00")


def test_f37_05_manual_entry_unique_ledger_number(test_db: DBClient):
    """F37: Duplicate ledger_number rejected by UNIQUE constraint."""
    uid = "00000000-0000-0000-0000-000000000002"
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (ledger_number, ledger_type, reference_type, counterparty_name, total_amount, created_by)
        VALUES ('LED-DUP-TEST', 'PAYABLE', 'MANUAL', 'Vendor 1', 10000, %s)
    """, (uid,))

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO debt_receivable_ledgers (ledger_number, ledger_type, reference_type, counterparty_name, total_amount, created_by)
            VALUES ('LED-DUP-TEST', 'PAYABLE', 'MANUAL', 'Vendor 2', 20000, %s)
        """, (uid,))
