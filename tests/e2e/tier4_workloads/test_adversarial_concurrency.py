"""Tier 4 Real-World Application Workloads Suite: Scenario 3 - Adversarial Concurrency Stress & Race Condition Hardening.

Covers:
- 10 concurrent cashier tasks competing for the last 5 units of stock using asyncpg.
- Assert exactly 5 transactions commit and 5 transactions fail with insufficient stock error.
- Assert database remaining stock after all concurrent transactions complete is EXACTLY 0.0000 (never negative).
- Race condition hardening against overpayment during concurrent debt settlements.
- Credit settlement & aging waterfall liquidation across multiple overdue aging buckets.
- High contention concurrent inter-location transfer vs retail sale serialization.
"""

import pytest
import psycopg2
import asyncio
from decimal import Decimal
import uuid
import datetime

from helpers.db_client import DBClient
from helpers.async_db import AsyncDBClient


def setup_concurrency_catalog(test_db: DBClient, name_suffix="01"):
    """Creates an isolated product and category for concurrency tests."""
    admin_id = "00000000-0000-0000-0000-000000000002"
    pos_loc_id = "00000000-0000-0000-0000-000000000004"

    cid = str(uuid.uuid4())
    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, %s)", (cid, f"Cat Concurrency {name_suffix}"))

    uid = str(uuid.uuid4())
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, %s, %s, 'COUNT')", (uid, f"Unit-{name_suffix}", f"U-{name_suffix}"))

    pid = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
        VALUES (%s, %s, %s, %s, %s, %s, %s)
    """, (pid, f"SKU-CONC-{name_suffix}", f"Product Concurrency {name_suffix}", cid, uid, uid, uid))

    puid = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO product_units (id, product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, barcode, selling_price, is_base_unit)
        VALUES (%s, %s, %s, %s, 1.0000, 1.0000, %s, 25000.00, TRUE)
    """, (puid, pid, uid, uid, f"BAR-CONC-{name_suffix}"))

    return {
        "admin_id": admin_id,
        "pos_loc_id": pos_loc_id,
        "category_id": cid,
        "unit_id": uid,
        "product_id": pid,
        "product_unit_id": puid,
    }


# ==============================================================================
# SCENARIO 3: ADVERSARIAL CONCURRENCY STRESS & RACE CONDITION HARDENING
# ==============================================================================

@pytest.mark.asyncio
async def test_adversarial_cashier_concurrency_race_condition(async_db_pool: AsyncDBClient, test_db: DBClient):
    """10 concurrent cashier tasks competing for the last 5 units of stock using asyncpg.

    Assertions:
    - Exactly 5 transactions succeed and commit.
    - Exactly 5 transactions fail with insufficient stock error.
    - Database remaining stock after all concurrent transactions complete is EXACTLY 0.0000 (never negative).
    - Row-level lock (SELECT ... FOR UPDATE) guarantees serializability without deadlocks.
    """
    cat = setup_concurrency_catalog(test_db, "RACE-5QTY")
    pid = cat["product_id"]
    pos_loc_id = cat["pos_loc_id"]
    cashier_id = cat["admin_id"]

    # Initial batch with EXACTLY 5 units of stock
    b_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (
            id, product_id, location_id, batch_number,
            initial_qty_base, remaining_qty_base, unit_cost_base, source_type
        ) VALUES (%s, %s, %s, 'B-RACE-LAST5', 5.0000, 5.0000, 15000.00, 'OPENING_BALANCE')
    """, (b_id, pid, pos_loc_id))

    async def cashier_checkout_attempt(worker_idx: int):
        """Simulates cashier checkout transaction acquiring row-level lock."""
        async with async_db_pool.pool.acquire() as conn:
            async with conn.transaction():
                # Acquire row-level lock on the batch
                row = await conn.fetchrow("""
                    SELECT id, remaining_qty_base 
                    FROM inventory_batches 
                    WHERE id = $1 FOR UPDATE
                """, uuid.UUID(b_id))

                if row is not None and row["remaining_qty_base"] >= Decimal("1.0000"):
                    # Deplete 1 unit
                    await conn.execute("""
                        UPDATE inventory_batches 
                        SET remaining_qty_base = remaining_qty_base - 1.0000
                        WHERE id = $1
                    """, uuid.UUID(b_id))

                    # Insert sale record
                    sale_id = uuid.uuid4()
                    inv_num = f"INV-RACE-W{worker_idx:02d}"
                    await conn.execute("""
                        INSERT INTO sales (
                            id, invoice_number, location_id, cashier_id,
                            subtotal, grand_total, paid_amount, payment_status, status
                        ) VALUES (
                            $1, $2, $3, $4,
                            25000.00, 25000.00, 25000.00, 'PAID', 'COMPLETED'
                        )
                    """, sale_id, inv_num, uuid.UUID(pos_loc_id), uuid.UUID(cashier_id))

                    return {"success": True, "worker_idx": worker_idx, "error": None}
                else:
                    avail = row["remaining_qty_base"] if row else Decimal("0.0000")
                    return {
                        "success": False,
                        "worker_idx": worker_idx,
                        "error": f"Insufficient stock: requested 1.0000, available {avail:.4f}"
                    }

    # Dispatch 10 cashier checkout tasks concurrently
    tasks = [cashier_checkout_attempt(i) for i in range(10)]
    results = await asyncio.gather(*tasks)

    successes = [r for r in results if r["success"]]
    failures = [r for r in results if not r["success"]]

    # Assertions:
    # 1. Exactly 5 succeed, exactly 5 fail
    assert len(successes) == 5, f"Expected 5 successes, got {len(successes)}"
    assert len(failures) == 5, f"Expected 5 failures, got {len(failures)}"

    # 2. Check failure error messages
    for f in failures:
        assert "Insufficient stock" in f["error"]

    # 3. Database remaining stock after all concurrent transactions complete is EXACTLY 0.0000 (NEVER negative)
    final_batch = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b_id,))
    assert Decimal(str(final_batch["remaining_qty_base"])) == Decimal("0.0000")

    # 4. Sales table committed count matches exactly 5
    res = test_db.fetch_one("SELECT COUNT(*) AS cnt FROM sales WHERE invoice_number LIKE %s", ('INV-RACE-W%',))
    assert res["cnt"] == 5


@pytest.mark.asyncio
async def test_adversarial_concurrency_high_load_exact_exhaustion(async_db_pool: AsyncDBClient, test_db: DBClient):
    """15 concurrent cashier tasks competing for 30 units of stock (each requesting 2 units).

    Verifies that all 15 concurrent transactions succeed without deadlocks and exhaust stock to exactly 0.0000.
    """
    cat = setup_concurrency_catalog(test_db, "HIGH-30QTY")
    pid = cat["product_id"]
    pos_loc_id = cat["pos_loc_id"]
    cashier_id = cat["admin_id"]

    b_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES (%s, %s, %s, 'B-EXHAUST-30', 30.0000, 30.0000, 10000.00, 'OPENING_BALANCE')
    """, (b_id, pid, pos_loc_id))

    async def deplete_two_units(idx: int):
        async with async_db_pool.pool.acquire() as conn:
            async with conn.transaction():
                row = await conn.fetchrow("""
                    SELECT remaining_qty_base FROM inventory_batches WHERE id = $1 FOR UPDATE
                """, uuid.UUID(b_id))
                if row["remaining_qty_base"] >= Decimal("2.0000"):
                    await conn.execute("""
                        UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 2.0000 WHERE id = $1
                    """, uuid.UUID(b_id))
                    sale_id = uuid.uuid4()
                    await conn.execute("""
                        INSERT INTO sales (id, invoice_number, location_id, cashier_id, subtotal, grand_total, paid_amount, payment_status)
                        VALUES ($1, $2, $3, $4, 50000.00, 50000.00, 50000.00, 'PAID')
                    """, sale_id, f"INV-EXH-{idx:02d}", uuid.UUID(pos_loc_id), uuid.UUID(cashier_id))
                    return True
                return False

    tasks = [deplete_two_units(i) for i in range(15)]
    results = await asyncio.gather(*tasks)

    # All 15 transactions succeed
    assert all(results) is True
    assert len(results) == 15

    # Final stock is exactly 0.0000
    final_row = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b_id,))
    assert Decimal(str(final_row["remaining_qty_base"])) == Decimal("0.0000")


@pytest.mark.asyncio
async def test_adversarial_concurrent_debt_payments_prevent_overpayment(async_db_pool: AsyncDBClient, test_db: DBClient):
    """5 concurrent payment tasks attempt to pay 20,000 each on a debt ledger with only 50,000 remaining.

    Row-level locking (SELECT ... FOR UPDATE) must serialize the payments, preventing overpayment.
    Only 2 full payments (40,000) succeed; subsequent payment of 20,000 exceeds 10,000 remaining and is rejected.
    """
    admin_id = "00000000-0000-0000-0000-000000000002"
    led_id = str(uuid.uuid4())

    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (
            id, ledger_number, ledger_type, reference_type, counterparty_name,
            total_amount, paid_amount, status, created_by
        ) VALUES (
            %s, 'AR-RACE-PREVENT', 'RECEIVABLE', 'MANUAL', 'Toko Berkah Concurrency',
            50000.00, 0.00, 'OPEN', %s
        )
    """, (led_id, admin_id))

    async def payment_attempt(idx: int):
        pay_amount = Decimal("20000.00")
        async with async_db_pool.pool.acquire() as conn:
            async with conn.transaction():
                row = await conn.fetchrow("""
                    SELECT id, total_amount, paid_amount, remaining_amount, status
                    FROM debt_receivable_ledgers
                    WHERE id = $1 FOR UPDATE
                """, uuid.UUID(led_id))

                rem = row["remaining_amount"]
                if rem >= pay_amount:
                    new_paid = row["paid_amount"] + pay_amount
                    new_status = 'PAID' if new_paid == row["total_amount"] else 'PARTIAL'
                    await conn.execute("""
                        UPDATE debt_receivable_ledgers
                        SET paid_amount = $1, status = $2, updated_at = NOW()
                        WHERE id = $3
                    """, new_paid, new_status, uuid.UUID(led_id))

                    p_id = uuid.uuid4()
                    await conn.execute("""
                        INSERT INTO debt_receivable_payments (id, payment_number, ledger_id, amount, payment_method, created_by)
                        VALUES ($1, $2, $3, $4, 'CASH', $5)
                    """, p_id, f"PAY-CONC-{idx}", uuid.UUID(led_id), pay_amount, uuid.UUID(admin_id))
                    return {"success": True, "paid": pay_amount}
                else:
                    return {"success": False, "error": f"Payment amount {pay_amount} exceeds remaining balance {rem}"}

    tasks = [payment_attempt(i) for i in range(5)]
    results = await asyncio.gather(*tasks)

    successes = [r for r in results if r["success"]]
    failures = [r for r in results if not r["success"]]

    # Exactly 2 succeeded (2 * 20k = 40k), 3 rejected because 20k > 10k remaining
    assert len(successes) == 2
    assert len(failures) == 3

    # Check database state
    final_led = test_db.fetch_one("SELECT paid_amount, remaining_amount, status FROM debt_receivable_ledgers WHERE id = %s", (led_id,))
    assert Decimal(str(final_led["paid_amount"])) == Decimal("40000.00")
    assert Decimal(str(final_led["remaining_amount"])) == Decimal("10000.00")
    assert final_led["status"] == "PARTIAL"


# ==============================================================================
# SCENARIO 5: CREDIT SETTLEMENT & AGING WATERFALL LIQUIDATION
# ==============================================================================

def test_credit_settlement_aging_waterfall_liquidation(test_db: DBClient):
    """Liquidates customer debt across 5 aging buckets using the waterfall settlement algorithm.

    Aging buckets:
    - Debt 1: Due 105 days ago (>90 bucket), amount 100,000.00
    - Debt 2: Due 75 days ago (61-90 bucket), amount 80,000.00
    - Debt 3: Due 45 days ago (31-60 bucket), amount 60,000.00
    - Debt 4: Due 15 days ago (1-30 bucket), amount 40,000.00
    - Debt 5: Due in 10 days (Current bucket), amount 20,000.00
    Total debt = 300,000.00.

    Lump-sum payment = 210,000.00.
    Waterfall distribution:
    - Debt 1 (>90d): 100,000 paid -> remaining 0 (PAID)
    - Debt 2 (61-90d): 80,000 paid -> remaining 0 (PAID)
    - Debt 3 (31-60d): 30,000 paid -> remaining 30,000 (PARTIAL)
    - Debt 4 (1-30d): 0 paid -> remaining 40,000 (OPEN)
    - Debt 5 (Current): 0 paid -> remaining 20,000 (OPEN)
    Total remaining = 90,000.00.
    """
    admin_id = "00000000-0000-0000-0000-000000000002"
    today = datetime.date.today()

    debts = [
        {"num": "LED-WF-01", "days_offset": -105, "amount": Decimal("100000.00")},
        {"num": "LED-WF-02", "days_offset": -75,  "amount": Decimal("80000.00")},
        {"num": "LED-WF-03", "days_offset": -45,  "amount": Decimal("60000.00")},
        {"num": "LED-WF-04", "days_offset": -15,  "amount": Decimal("40000.00")},
        {"num": "LED-WF-05", "days_offset": 10,   "amount": Decimal("20000.00")},
    ]

    for d in debts:
        d["id"] = str(uuid.uuid4())
        due_date = today + datetime.timedelta(days=d["days_offset"])
        test_db.execute("""
            INSERT INTO debt_receivable_ledgers (
                id, ledger_number, ledger_type, reference_type, counterparty_name,
                issue_date, due_date, total_amount, paid_amount, status, created_by
            ) VALUES (
                %s, %s, 'RECEIVABLE', 'MANUAL', 'CV Maju Bersama',
                %s, %s, %s, 0.00, 'OPEN', %s
            )
        """, (d["id"], d["num"], due_date - datetime.timedelta(days=30), due_date, d["amount"], admin_id))

    # Total initial debt
    init_sum = test_db.fetch_one("SELECT SUM(remaining_amount) AS total FROM debt_receivable_ledgers WHERE counterparty_name = 'CV Maju Bersama'")
    assert Decimal(str(init_sum["total"])) == Decimal("300000.00")

    # Apply lump-sum payment of 210,000.00 using waterfall order (due_date ASC, id ASC)
    lump_sum_fund = Decimal("210000.00")

    with test_db.transaction() as cur:
        # Fetch open/partial ledgers ordered by due_date ASC with row-level locks
        cur.execute("""
            SELECT id, ledger_number, total_amount, paid_amount, remaining_amount, due_date
            FROM debt_receivable_ledgers
            WHERE counterparty_name = 'CV Maju Bersama' AND status IN ('OPEN', 'PARTIAL')
            ORDER BY due_date ASC, id ASC
            FOR UPDATE
        """)
        open_ledgers = cur.fetchall()

        for led in open_ledgers:
            if lump_sum_fund <= Decimal("0.00"):
                break

            rem = Decimal(str(led["remaining_amount"]))
            pay = min(rem, lump_sum_fund)
            new_paid = Decimal(str(led["paid_amount"])) + pay
            new_status = 'PAID' if new_paid == Decimal(str(led["total_amount"])) else 'PARTIAL'

            cur.execute("""
                UPDATE debt_receivable_ledgers
                SET paid_amount = %s, status = %s, updated_at = NOW()
                WHERE id = %s
            """, (new_paid, new_status, led["id"]))

            pay_id = str(uuid.uuid4())
            cur.execute("""
                INSERT INTO debt_receivable_payments (id, payment_number, ledger_id, amount, payment_method, reference_number, created_by)
                VALUES (%s, %s, %s, %s, 'TRANSFER', 'WATERFALL-01', %s)
            """, (pay_id, f"PAY-{led['ledger_number']}", led["id"], pay, admin_id))

            lump_sum_fund -= pay

    assert lump_sum_fund == Decimal("0.00")

    # Verification of each ledger's final status and remaining balance
    final_ledgers = test_db.fetch_all("""
        SELECT ledger_number, paid_amount, remaining_amount, status
        FROM debt_receivable_ledgers
        WHERE counterparty_name = 'CV Maju Bersama'
        ORDER BY due_date ASC
    """)
    res_map = {r["ledger_number"]: r for r in final_ledgers}

    # Ledger 1 (>90d): Fully Paid
    assert Decimal(str(res_map["LED-WF-01"]["paid_amount"])) == Decimal("100000.00")
    assert Decimal(str(res_map["LED-WF-01"]["remaining_amount"])) == Decimal("0.00")
    assert res_map["LED-WF-01"]["status"] == "PAID"

    # Ledger 2 (61-90d): Fully Paid
    assert Decimal(str(res_map["LED-WF-02"]["paid_amount"])) == Decimal("80000.00")
    assert Decimal(str(res_map["LED-WF-02"]["remaining_amount"])) == Decimal("0.00")
    assert res_map["LED-WF-02"]["status"] == "PAID"

    # Ledger 3 (31-60d): Partially Paid (30k paid, 30k remaining)
    assert Decimal(str(res_map["LED-WF-03"]["paid_amount"])) == Decimal("30000.00")
    assert Decimal(str(res_map["LED-WF-03"]["remaining_amount"])) == Decimal("30000.00")
    assert res_map["LED-WF-03"]["status"] == "PARTIAL"

    # Ledger 4 (1-30d): Untouched (OPEN)
    assert Decimal(str(res_map["LED-WF-04"]["paid_amount"])) == Decimal("0.00")
    assert Decimal(str(res_map["LED-WF-04"]["remaining_amount"])) == Decimal("40000.00")
    assert res_map["LED-WF-04"]["status"] == "OPEN"

    # Ledger 5 (Current): Untouched (OPEN)
    assert Decimal(str(res_map["LED-WF-05"]["paid_amount"])) == Decimal("0.00")
    assert Decimal(str(res_map["LED-WF-05"]["remaining_amount"])) == Decimal("20000.00")
    assert res_map["LED-WF-05"]["status"] == "OPEN"

    # Verify Aging Report classification of remaining debts
    aging_report_rows = test_db.fetch_all("""
        SELECT 
            CASE 
                WHEN due_date >= CURRENT_DATE THEN 'CURRENT'
                WHEN CURRENT_DATE - due_date BETWEEN 1 AND 30 THEN '1-30'
                WHEN CURRENT_DATE - due_date BETWEEN 31 AND 60 THEN '31-60'
                WHEN CURRENT_DATE - due_date BETWEEN 61 AND 90 THEN '61-90'
                ELSE '>90'
            END AS aging_bucket,
            SUM(remaining_amount) AS bucket_remaining
        FROM debt_receivable_ledgers
        WHERE counterparty_name = 'CV Maju Bersama' AND status IN ('OPEN', 'PARTIAL')
        GROUP BY aging_bucket
    """)
    aging_map = {r["aging_bucket"]: Decimal(str(r["bucket_remaining"])) for r in aging_report_rows}

    # >90 and 61-90 are completely wiped out
    assert ">90" not in aging_map
    assert "61-90" not in aging_map

    # Active overdue buckets:
    assert aging_map["31-60"] == Decimal("30000.00")
    assert aging_map["1-30"] == Decimal("40000.00")
    assert aging_map["CURRENT"] == Decimal("20000.00")

    # Total remaining debt across all buckets = 90,000.00
    assert sum(aging_map.values()) == Decimal("90000.00")


@pytest.mark.asyncio
async def test_adversarial_concurrent_interlocation_transfer_and_sale(async_db_pool: AsyncDBClient, test_db: DBClient):
    """High contention race between warehouse transfer-out (7 units) and POS sale (6 units) on a batch of 10 units.

    Because 7 + 6 = 13 > 10, exactly one transaction must commit and the other must reject.
    The database remaining quantity is serialized and never drops below zero.
    """
    cat = setup_concurrency_catalog(test_db, "XFER-SALE-RACE")
    pid = cat["product_id"]
    pos_loc_id = cat["pos_loc_id"]
    admin_id = cat["admin_id"]

    # Target transfer destination location
    dest_loc_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO storage_locations (id, name, location, is_default_pos)
        VALUES (%s, 'Gudang Satelit', 'Area Timur', FALSE)
    """, (dest_loc_id,))

    b_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES (%s, %s, %s, 'B-RACE-TRF-SALE', 10.0000, 10.0000, 20000.00, 'OPENING_BALANCE')
    """, (b_id, pid, pos_loc_id))

    async def transfer_worker():
        """Attempts to transfer 7 units."""
        async with async_db_pool.pool.acquire() as conn:
            async with conn.transaction():
                row = await conn.fetchrow("""
                    SELECT remaining_qty_base FROM inventory_batches WHERE id = $1 FOR UPDATE
                """, uuid.UUID(b_id))
                if row["remaining_qty_base"] >= Decimal("7.0000"):
                    await conn.execute("""
                        UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 7.0000 WHERE id = $1
                    """, uuid.UUID(b_id))
                    return {"task": "transfer", "success": True}
                return {"task": "transfer", "success": False, "remaining": row["remaining_qty_base"]}

    async def pos_sale_worker():
        """Attempts to sell 6 units."""
        async with async_db_pool.pool.acquire() as conn:
            async with conn.transaction():
                row = await conn.fetchrow("""
                    SELECT remaining_qty_base FROM inventory_batches WHERE id = $1 FOR UPDATE
                """, uuid.UUID(b_id))
                if row["remaining_qty_base"] >= Decimal("6.0000"):
                    await conn.execute("""
                        UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 6.0000 WHERE id = $1
                    """, uuid.UUID(b_id))
                    return {"task": "sale", "success": True}
                return {"task": "sale", "success": False, "remaining": row["remaining_qty_base"]}

    # Launch both workers simultaneously
    results = await asyncio.gather(transfer_worker(), pos_sale_worker())

    succ_count = sum(1 for r in results if r["success"])
    fail_count = sum(1 for r in results if not r["success"])

    # Invariant: Exactly one succeeded, one failed
    assert succ_count == 1
    assert fail_count == 1

    # Remaining stock must be strictly either 3.0000 (if transfer won) or 4.0000 (if sale won)
    final_batch = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b_id,))
    final_rem = Decimal(str(final_batch["remaining_qty_base"]))
    assert final_rem in (Decimal("3.0000"), Decimal("4.0000"))
    assert final_rem >= Decimal("0.0000")
