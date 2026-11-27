"""Tier 2: Boundary & Corner Cases Suite - Concurrency Race Conditions & Row Locking.

Coverage:
- Parallel cashier checkouts competing for the last items using `FOR UPDATE` row-level locks.
- Zero negative stock guarantee under high concurrent contention.
- Multi-batch FIFO depletion race conditions across oldest batches.
- Concurrent AR/AP debt installment payments preventing overpayment under lock contention.
"""

import pytest
import asyncio
from decimal import Decimal
import uuid
import datetime

from helpers.db_client import DBClient
from helpers.async_db import AsyncDBClient


def setup_race_product(test_db: DBClient, sku="SKU-RACE-T2"):
    cid = str(uuid.uuid4())
    uid = str(uuid.uuid4())
    pid = str(uuid.uuid4())
    loc_id = "00000000-0000-0000-0000-000000000004"
    sym = f"R-{uuid.uuid4().hex[:6]}"

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Race Cat')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pcs', %s, 'COUNT')", (uid, sym))
    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
        VALUES (%s, %s, 'Race Product', %s, %s, %s, %s)
    """, (pid, sku, cid, uid, uid, uid))

    test_db.execute("""
        INSERT INTO product_units (product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, selling_price, is_base_unit)
        VALUES (%s, %s, %s, 1.0000, 1.0000, 25000.00, TRUE)
    """, (pid, uid, uid))

    return {"cat_id": cid, "unit_id": uid, "product_id": pid, "location_id": loc_id}


@pytest.mark.asyncio
async def test_t2_bd_concurrency_race_single_item(async_db_pool: AsyncDBClient, test_db: DBClient):
    """Parallel cashiers compete for the single last remaining unit in stock; exactly 1 wins."""
    setup = setup_race_product(test_db, "SKU-RACE-LAST1")
    pid = setup["product_id"]
    loc_id = setup["location_id"]
    b_id = str(uuid.uuid4())

    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES (%s, %s, %s, 'B-LAST-1', NOW(), 1.0000, 1.0000, 5000.00, 'RECEIPT')
    """, (b_id, pid, loc_id))

    async def cashier_checkout(cashier_num: int):
        async with async_db_pool.pool.acquire() as conn:
            async with conn.transaction():
                row = await conn.fetchrow("""
                    SELECT id, remaining_qty_base 
                    FROM inventory_batches 
                    WHERE id = $1 FOR UPDATE
                """, uuid.UUID(b_id))

                if row["remaining_qty_base"] >= Decimal("1.0000"):
                    await conn.execute("""
                        UPDATE inventory_batches 
                        SET remaining_qty_base = remaining_qty_base - 1.0000
                        WHERE id = $1
                    """, uuid.UUID(b_id))
                    return True
                return False

    # 8 cashiers try to buy the 1 item simultaneously
    tasks = [cashier_checkout(i) for i in range(8)]
    results = await asyncio.gather(*tasks)

    success_count = sum(1 for r in results if r is True)
    fail_count = sum(1 for r in results if r is False)

    assert success_count == 1
    assert fail_count == 7

    final_batch = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b_id,))
    assert Decimal(str(final_batch["remaining_qty_base"])) == Decimal("0.0000")


@pytest.mark.asyncio
async def test_t2_bd_concurrency_multi_batch_fifo_depletion(async_db_pool: AsyncDBClient, test_db: DBClient):
    """Concurrent checkouts depleting across multiple batches in FIFO order."""
    setup = setup_race_product(test_db, "SKU-RACE-MULTIBATCH")
    pid = setup["product_id"]
    loc_id = setup["location_id"]

    b1_id = str(uuid.uuid4())
    b2_id = str(uuid.uuid4())

    # Batch 1: 2 units, older
    # Batch 2: 2 units, newer
    # Total available: 4 units
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES 
            (%s, %s, %s, 'B1-FIFO-RACE', NOW() - INTERVAL '1 hour', 2.0000, 2.0000, 1000.00, 'RECEIPT'),
            (%s, %s, %s, 'B2-FIFO-RACE', NOW(), 2.0000, 2.0000, 1200.00, 'RECEIPT')
    """, (b1_id, pid, loc_id, b2_id, pid, loc_id))

    async def fifo_deplete_one():
        async with async_db_pool.pool.acquire() as conn:
            async with conn.transaction():
                # Lock batches ordered by received_at ASC, id ASC
                rows = await conn.fetch("""
                    SELECT id, remaining_qty_base 
                    FROM inventory_batches 
                    WHERE product_id = $1 AND location_id = $2 AND remaining_qty_base > 0
                    ORDER BY received_at ASC, id ASC
                    FOR UPDATE
                """, uuid.UUID(pid), uuid.UUID(loc_id))

                if not rows:
                    return False

                # Deplete 1 unit from oldest batch with remaining > 0
                target_batch = rows[0]
                await conn.execute("""
                    UPDATE inventory_batches 
                    SET remaining_qty_base = remaining_qty_base - 1.0000
                    WHERE id = $1
                """, target_batch["id"])
                return True

    # 10 concurrent requests for 4 units total
    tasks = [fifo_deplete_one() for _ in range(10)]
    results = await asyncio.gather(*tasks)

    success_count = sum(1 for r in results if r is True)
    fail_count = sum(1 for r in results if r is False)

    assert success_count == 4
    assert fail_count == 6

    # Verify both batches are at exactly 0.0000
    b1 = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b1_id,))
    b2 = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b2_id,))
    assert Decimal(str(b1["remaining_qty_base"])) == Decimal("0.0000")
    assert Decimal(str(b2["remaining_qty_base"])) == Decimal("0.0000")


@pytest.mark.asyncio
async def test_t2_bd_concurrency_debt_installment_lock_overpayment_guard(async_db_pool: AsyncDBClient, test_db: DBClient):
    """Concurrent debt payments on a ledger acquire row lock FOR UPDATE and prevent overpayment."""
    ledger_id = str(uuid.uuid4())
    user_id = "00000000-0000-0000-0000-000000000002"

    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (id, ledger_number, ledger_type, reference_type, counterparty_name, total_amount, paid_amount, status, created_by)
        VALUES (%s, 'LEDGER-RACE-01', 'PAYABLE', 'MANUAL', 'Supplier Race', 100000.00, 0.00, 'OPEN', %s)
    """, (ledger_id, user_id))

    async def attempt_payment(payment_amount: Decimal, p_idx: int):
        async with async_db_pool.pool.acquire() as conn:
            async with conn.transaction():
                row = await conn.fetchrow("""
                    SELECT id, total_amount, paid_amount, remaining_amount, status
                    FROM debt_receivable_ledgers
                    WHERE id = $1 FOR UPDATE
                """, uuid.UUID(ledger_id))

                if row["remaining_amount"] >= payment_amount:
                    new_paid = row["paid_amount"] + payment_amount
                    new_status = "PAID" if new_paid == row["total_amount"] else "PARTIAL"

                    await conn.execute("""
                        UPDATE debt_receivable_ledgers
                        SET paid_amount = $1, status = $2, updated_at = NOW()
                        WHERE id = $3
                    """, new_paid, new_status, uuid.UUID(ledger_id))

                    await conn.execute("""
                        INSERT INTO debt_receivable_payments (payment_number, ledger_id, amount, payment_method, created_by)
                        VALUES ($1, $2, $3, 'CASH', $4)
                    """, f"PAY-RACE-{p_idx}", uuid.UUID(ledger_id), payment_amount, uuid.UUID(user_id))
                    return True
                else:
                    return False

    # Three payments simultaneously: 60k, 60k, 30k. Total attempted = 150k on 100k debt.
    # Exactly one 60k and one 30k can succeed (total 90k), or only one 60k, but NEVER both 60k!
    amounts = [Decimal("60000.00"), Decimal("60000.00"), Decimal("30000.00")]
    tasks = [attempt_payment(amt, idx) for idx, amt in enumerate(amounts)]
    results = await asyncio.gather(*tasks)

    # Both 60k payments cannot succeed simultaneously
    assert not (results[0] is True and results[1] is True)

    ledger = test_db.fetch_one("SELECT total_amount, paid_amount, remaining_amount, status FROM debt_receivable_ledgers WHERE id = %s", (ledger_id,))
    assert Decimal(str(ledger["paid_amount"])) <= Decimal("100000.00")
    assert Decimal(str(ledger["remaining_amount"])) >= Decimal("0.00")
    assert Decimal(str(ledger["paid_amount"])) + Decimal(str(ledger["remaining_amount"])) == Decimal("100000.00")
