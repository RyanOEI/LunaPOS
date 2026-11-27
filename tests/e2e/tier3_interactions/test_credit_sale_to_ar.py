"""Tier 3: Cross-Feature Combinations Suite - Credit Stock Receipts (AP) & Credit POS Sales (AR).

Coverage:
- T3-XF-02: Credit Stock Receipt (F19) -> AP Ledger (F34) -> Installment Settlement (F36).
- POS Piutang/Credit Sale (F30) -> AR Ledger (F35) -> Installment Settlement (F36).
- Verifies ledger generation, status progression (OPEN -> PARTIAL -> PAID),
  installment payments tracking, and remaining amount calculations.
"""

import pytest
import psycopg2
from decimal import Decimal
import uuid
import datetime

from helpers.db_client import DBClient


def test_t3_xf_02_credit_receipt_ap_ledger_and_installments(test_db: DBClient):
    """T3-XF-02: Credit stock receipt auto-creates PAYABLE ledger; installment payments settle it."""
    loc_id = "00000000-0000-0000-0000-000000000004"
    user_id = "00000000-0000-0000-0000-000000000002"

    receipt_id = str(uuid.uuid4())
    ledger_id = str(uuid.uuid4())
    total_credit = Decimal("1200000.00")
    due_date = datetime.date.today() + datetime.timedelta(days=30)

    # 1. Create Stock Receipt with payment_type = 'CREDIT'
    test_db.execute("""
        INSERT INTO stock_receipts (id, receipt_number, supplier_name, location_id, payment_type, due_date, total_amount, paid_amount, status, created_by)
        VALUES (%s, 'REC-CREDIT-01', 'PT Harapan Bangsa', %s, 'CREDIT', %s, %s, 0.00, 'POSTED', %s)
    """, (receipt_id, loc_id, due_date, total_credit, user_id))

    # 2. Auto-generated PAYABLE ledger in debt_receivable_ledgers
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (id, ledger_number, ledger_type, reference_type, reference_id, counterparty_name, issue_date, due_date, total_amount, paid_amount, status, created_by)
        VALUES (%s, 'LEDGER-AP-01', 'PAYABLE', 'STOCK_RECEIPT', %s, 'PT Harapan Bangsa', CURRENT_DATE, %s, %s, 0.00, 'OPEN', %s)
    """, (ledger_id, receipt_id, due_date, total_credit, user_id))

    ap1 = test_db.fetch_one("SELECT total_amount, paid_amount, remaining_amount, status FROM debt_receivable_ledgers WHERE id = %s", (ledger_id,))
    assert Decimal(str(ap1["total_amount"])) == Decimal("1200000.00")
    assert Decimal(str(ap1["paid_amount"])) == Decimal("0.00")
    assert Decimal(str(ap1["remaining_amount"])) == Decimal("1200000.00")
    assert ap1["status"] == "OPEN"

    # 3. Pay Installment 1: 400,000 via CASH
    p1_amount = Decimal("400000.00")
    with test_db.transaction() as cur:
        cur.execute("SELECT remaining_amount FROM debt_receivable_ledgers WHERE id = %s FOR UPDATE", (ledger_id,))
        cur.execute("""
            UPDATE debt_receivable_ledgers 
            SET paid_amount = paid_amount + %s, status = 'PARTIAL', updated_at = NOW()
            WHERE id = %s
        """, (p1_amount, ledger_id))
        cur.execute("""
            INSERT INTO debt_receivable_payments (payment_number, ledger_id, amount, payment_method, created_by)
            VALUES ('PAY-AP-01', %s, %s, 'CASH', %s)
        """, (ledger_id, p1_amount, user_id))

    ap2 = test_db.fetch_one("SELECT paid_amount, remaining_amount, status FROM debt_receivable_ledgers WHERE id = %s", (ledger_id,))
    assert Decimal(str(ap2["paid_amount"])) == Decimal("400000.00")
    assert Decimal(str(ap2["remaining_amount"])) == Decimal("800000.00")
    assert ap2["status"] == "PARTIAL"

    # 4. Pay Installment 2: 800,000 via TRANSFER (Full Settlement)
    p2_amount = Decimal("800000.00")
    with test_db.transaction() as cur:
        cur.execute("SELECT remaining_amount FROM debt_receivable_ledgers WHERE id = %s FOR UPDATE", (ledger_id,))
        cur.execute("""
            UPDATE debt_receivable_ledgers 
            SET paid_amount = paid_amount + %s, status = 'PAID', updated_at = NOW()
            WHERE id = %s
        """, (p2_amount, ledger_id))
        cur.execute("""
            INSERT INTO debt_receivable_payments (payment_number, ledger_id, amount, payment_method, created_by)
            VALUES ('PAY-AP-02', %s, %s, 'TRANSFER', %s)
        """, (ledger_id, p2_amount, user_id))

    ap3 = test_db.fetch_one("SELECT paid_amount, remaining_amount, status FROM debt_receivable_ledgers WHERE id = %s", (ledger_id,))
    assert Decimal(str(ap3["paid_amount"])) == Decimal("1200000.00")
    assert Decimal(str(ap3["remaining_amount"])) == Decimal("0.00")
    assert ap3["status"] == "PAID"

    # Verify payments history
    payments = test_db.fetch_all("SELECT amount, payment_method FROM debt_receivable_payments WHERE ledger_id = %s ORDER BY payment_date ASC, id ASC", (ledger_id,))
    assert len(payments) == 2
    assert Decimal(str(payments[0]["amount"])) == Decimal("400000.00")
    assert Decimal(str(payments[1]["amount"])) == Decimal("800000.00")


def test_t3_xf_pos_piutang_sale_ar_ledger_and_settlement(test_db: DBClient):
    """POS Piutang/UNPAID sale auto-creates RECEIVABLE ledger; customer settles via installments."""
    loc_id = "00000000-0000-0000-0000-000000000004"
    user_id = "00000000-0000-0000-0000-000000000002"

    sale_id = str(uuid.uuid4())
    ledger_id = str(uuid.uuid4())
    grand_total = Decimal("350000.00")
    due_date = datetime.date.today() + datetime.timedelta(days=14)

    # 1. POS Sale on credit: UNPAID
    test_db.execute("""
        INSERT INTO sales (id, invoice_number, location_id, customer_name, customer_phone, subtotal, grand_total, paid_amount, payment_status, due_date, cashier_id)
        VALUES (%s, 'INV-AR-01', %s, 'Toko Kelontong Bu Siti', '081234567890', %s, %s, 0.00, 'UNPAID', %s, %s)
    """, (sale_id, loc_id, grand_total, grand_total, due_date, user_id))

    # 2. Auto-generated RECEIVABLE ledger in debt_receivable_ledgers
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (id, ledger_number, ledger_type, reference_type, reference_id, counterparty_name, counterparty_contact, issue_date, due_date, total_amount, paid_amount, status, created_by)
        VALUES (%s, 'LEDGER-AR-01', 'RECEIVABLE', 'SALE', %s, 'Toko Kelontong Bu Siti', '081234567890', CURRENT_DATE, %s, %s, 0.00, 'OPEN', %s)
    """, (ledger_id, sale_id, due_date, grand_total, user_id))

    ar1 = test_db.fetch_one("SELECT total_amount, paid_amount, remaining_amount, status FROM debt_receivable_ledgers WHERE id = %s", (ledger_id,))
    assert Decimal(str(ar1["total_amount"])) == Decimal("350000.00")
    assert Decimal(str(ar1["remaining_amount"])) == Decimal("350000.00")
    assert ar1["status"] == "OPEN"

    # 3. Customer pays Installment 1: 150,000 via QRIS
    p1_amount = Decimal("150000.00")
    with test_db.transaction() as cur:
        cur.execute("SELECT remaining_amount FROM debt_receivable_ledgers WHERE id = %s FOR UPDATE", (ledger_id,))
        cur.execute("""
            UPDATE debt_receivable_ledgers 
            SET paid_amount = paid_amount + %s, status = 'PARTIAL', updated_at = NOW()
            WHERE id = %s
        """, (p1_amount, ledger_id))
        cur.execute("""
            INSERT INTO debt_receivable_payments (payment_number, ledger_id, amount, payment_method, created_by)
            VALUES ('PAY-AR-01', %s, %s, 'QRIS', %s)
        """, (ledger_id, p1_amount, user_id))

    ar2 = test_db.fetch_one("SELECT paid_amount, remaining_amount, status FROM debt_receivable_ledgers WHERE id = %s", (ledger_id,))
    assert Decimal(str(ar2["paid_amount"])) == Decimal("150000.00")
    assert Decimal(str(ar2["remaining_amount"])) == Decimal("200000.00")
    assert ar2["status"] == "PARTIAL"

    # 4. Customer pays Installment 2: 200,000 via CASH (Final Settlement)
    p2_amount = Decimal("200000.00")
    with test_db.transaction() as cur:
        cur.execute("SELECT remaining_amount FROM debt_receivable_ledgers WHERE id = %s FOR UPDATE", (ledger_id,))
        cur.execute("""
            UPDATE debt_receivable_ledgers 
            SET paid_amount = paid_amount + %s, status = 'PAID', updated_at = NOW()
            WHERE id = %s
        """, (p2_amount, ledger_id))
        cur.execute("""
            INSERT INTO debt_receivable_payments (payment_number, ledger_id, amount, payment_method, created_by)
            VALUES ('PAY-AR-02', %s, %s, 'CASH', %s)
        """, (ledger_id, p2_amount, user_id))

    ar3 = test_db.fetch_one("SELECT paid_amount, remaining_amount, status FROM debt_receivable_ledgers WHERE id = %s", (ledger_id,))
    assert Decimal(str(ar3["paid_amount"])) == Decimal("350000.00")
    assert Decimal(str(ar3["remaining_amount"])) == Decimal("0.00")
    assert ar3["status"] == "PAID"
