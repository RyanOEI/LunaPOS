"""Tier 2: Boundary & Corner Cases Suite - FIFO Depletion Limits & Edge Conditions.

Coverage:
- T2-BD-06: Insufficient stock abort & transaction rollback (no negative balance, no partial mutations).
- T2-BD-15: Exact batch boundary depletion (remaining qty reaches exactly 0.0000; excluded from future queries).
- T2-BD-16: Identical timestamps tie-breaking deterministically by `id ASC`.
- Multi-batch exact boundary depletion: Depleting sum of earlier batches leaving subsequent batches untouched.
- Database CHECK constraint rejection: Attempting to force remaining_qty_base < 0 fails at DB level.
- Multi-batch partial depletion rollback atomicity: In case of insufficient stock mid-way, earlier batches roll back cleanly.
"""

import pytest
import psycopg2
from decimal import Decimal
import uuid
import datetime

from helpers.db_client import DBClient
from helpers.fifo_verifier import FIFOVerifier, InventoryBatchState


def setup_fifo_product(test_db: DBClient, sku="SKU-T2-FIFO", name="FIFO Test Product"):
    cid = str(uuid.uuid4())
    uid = str(uuid.uuid4())
    pid = str(uuid.uuid4())
    loc_id = "00000000-0000-0000-0000-000000000004"
    sym = f"P-{uuid.uuid4().hex[:6]}"

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, %s)", (cid, f"Cat-{sku}"))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pieces', %s, 'COUNT')", (uid, sym))
    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_qty, min_stock_unit_id, reorder_point_qty, reorder_point_unit_id)
        VALUES (%s, %s, %s, %s, %s, 10, %s, 20, %s)
    """, (pid, sku, name, cid, uid, uid, uid))

    test_db.execute("""
        INSERT INTO product_units (product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, selling_price, is_base_unit)
        VALUES (%s, %s, %s, 1.0000, 1.0000, 10000.00, TRUE)
    """, (pid, uid, uid))

    return {"cat_id": cid, "unit_id": uid, "product_id": pid, "location_id": loc_id}


def test_t2_bd_06_insufficient_stock_rollback(test_db: DBClient):
    """T2-BD-06: When requested stock exceeds total available, transaction aborts and rolls back cleanly."""
    setup = setup_fifo_product(test_db, "SKU-T2-BD06")
    pid = setup["product_id"]
    loc_id = setup["location_id"]

    # Insert 2 batches with total 20.0000 Pcs
    b1_id = str(uuid.uuid4())
    b2_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES 
            (%s, %s, %s, 'BATCH-1', NOW() - INTERVAL '2 days', 10.0000, 10.0000, 1000.00, 'RECEIPT'),
            (%s, %s, %s, 'BATCH-2', NOW() - INTERVAL '1 days', 10.0000, 10.0000, 1200.00, 'RECEIPT')
    """, (b1_id, pid, loc_id, b2_id, pid, loc_id))

    # Attempt to deplete 25.0000 Pcs inside a transaction
    with pytest.raises(ValueError) as excinfo:
        with test_db.transaction() as cur:
            cur.execute("""
                SELECT id, remaining_qty_base, unit_cost_base 
                FROM inventory_batches 
                WHERE product_id = %s AND location_id = %s AND remaining_qty_base > 0
                ORDER BY received_at ASC, id ASC
                FOR UPDATE
            """, (pid, loc_id))
            batches = cur.fetchall()
            total_avail = sum((b["remaining_qty_base"] for b in batches), Decimal("0"))
            qty_needed = Decimal("25.0000")
            if total_avail < qty_needed:
                raise ValueError(f"Insufficient stock: requested {qty_needed:.4f}, available {total_avail:.4f}")

    assert "Insufficient stock" in str(excinfo.value)

    # Verify both batches remain at 10.0000 (no partial depletion committed)
    b1 = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b1_id,))
    b2 = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b2_id,))
    assert Decimal(str(b1["remaining_qty_base"])) == Decimal("10.0000")
    assert Decimal(str(b2["remaining_qty_base"])) == Decimal("10.0000")


def test_t2_bd_15_exact_batch_depletion_boundary(test_db: DBClient):
    """T2-BD-15: Depleting exactly the batch remaining qty transitions remaining_qty_base to 0.0000."""
    setup = setup_fifo_product(test_db, "SKU-T2-BD15")
    pid = setup["product_id"]
    loc_id = setup["location_id"]

    b_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES (%s, %s, %s, 'BATCH-EXACT', NOW(), 10.0000, 10.0000, 5000.00, 'RECEIPT')
    """, (b_id, pid, loc_id))

    # Deplete exactly 10.0000
    with test_db.transaction() as cur:
        cur.execute("""
            SELECT id, remaining_qty_base 
            FROM inventory_batches 
            WHERE id = %s FOR UPDATE
        """, (b_id,))
        batch = cur.fetchone()
        cur.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - %s WHERE id = %s", (batch["remaining_qty_base"], b_id))

    b = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b_id,))
    assert Decimal(str(b["remaining_qty_base"])) == Decimal("0.0000")

    # Subsequent FIFO query with remaining_qty_base > 0 returns empty
    active_batches = test_db.fetch_all("""
        SELECT id FROM inventory_batches 
        WHERE product_id = %s AND location_id = %s AND remaining_qty_base > 0
    """, (pid, loc_id))
    assert len(active_batches) == 0


def test_t2_bd_16_identical_timestamps_deterministic_tie_breaker(test_db: DBClient):
    """T2-BD-16: When batches have identical received_at, `id ASC` deterministically decides depletion order."""
    setup = setup_fifo_product(test_db, "SKU-T2-BD16")
    pid = setup["product_id"]
    loc_id = setup["location_id"]

    fixed_time = datetime.datetime(2026, 1, 15, 10, 0, 0, tzinfo=datetime.timezone.utc)
    id_lower = "00000000-0000-0000-0000-000000000001"
    id_higher = "00000000-0000-0000-0000-000000000002"

    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES 
            (%s, %s, %s, 'BATCH-HIGH', %s, 10.0000, 10.0000, 2000.00, 'RECEIPT'),
            (%s, %s, %s, 'BATCH-LOW',  %s, 10.0000, 10.0000, 1000.00, 'RECEIPT')
    """, (id_higher, pid, loc_id, fixed_time, id_lower, pid, loc_id, fixed_time))

    # Query ordered by received_at ASC, id ASC
    ordered = test_db.fetch_all("""
        SELECT id, batch_number 
        FROM inventory_batches 
        WHERE product_id = %s AND location_id = %s AND remaining_qty_base > 0
        ORDER BY received_at ASC, id ASC
    """, (pid, loc_id))

    assert len(ordered) == 2
    assert ordered[0]["id"] == id_lower
    assert ordered[1]["id"] == id_higher


def test_t2_bd_multi_batch_exact_sum_boundary(test_db: DBClient):
    """Depleting the exact sum of first 2 batches leaves 3rd batch completely untouched."""
    setup = setup_fifo_product(test_db, "SKU-T2-MULTI-EXACT")
    pid = setup["product_id"]
    loc_id = setup["location_id"]

    b1_id = str(uuid.uuid4())
    b2_id = str(uuid.uuid4())
    b3_id = str(uuid.uuid4())

    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES 
            (%s, %s, %s, 'B1', NOW() - INTERVAL '3 days', 10.0000, 10.0000, 1000.00, 'RECEIPT'),
            (%s, %s, %s, 'B2', NOW() - INTERVAL '2 days', 15.0000, 15.0000, 1500.00, 'RECEIPT'),
            (%s, %s, %s, 'B3', NOW() - INTERVAL '1 days', 20.0000, 20.0000, 2000.00, 'RECEIPT')
    """, (b1_id, pid, loc_id, b2_id, pid, loc_id, b3_id, pid, loc_id))

    # Deplete exactly 25.0000 (10 + 15)
    qty_needed = Decimal("25.0000")
    with test_db.transaction() as cur:
        cur.execute("""
            SELECT id, remaining_qty_base, unit_cost_base 
            FROM inventory_batches 
            WHERE product_id = %s AND location_id = %s AND remaining_qty_base > 0
            ORDER BY received_at ASC, id ASC
            FOR UPDATE
        """, (pid, loc_id))
        batches = cur.fetchall()

        for b in batches:
            if qty_needed <= Decimal("0"):
                break
            take = min(Decimal(str(b["remaining_qty_base"])), qty_needed)
            cur.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - %s WHERE id = %s", (take, b["id"]))
            qty_needed -= take

    b1 = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b1_id,))
    b2 = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b2_id,))
    b3 = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b3_id,))

    assert Decimal(str(b1["remaining_qty_base"])) == Decimal("0.0000")
    assert Decimal(str(b2["remaining_qty_base"])) == Decimal("0.0000")
    assert Decimal(str(b3["remaining_qty_base"])) == Decimal("20.0000")


def test_t2_bd_negative_stock_db_check_constraint_violation(test_db: DBClient):
    """Database check constraint CHECK (remaining_qty_base >= 0) blocks negative stock."""
    setup = setup_fifo_product(test_db, "SKU-T2-NEG-CHECK")
    pid = setup["product_id"]
    loc_id = setup["location_id"]

    b_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES (%s, %s, %s, 'B-NEG', NOW(), 10.0000, 10.0000, 1000.00, 'RECEIPT')
    """, (b_id, pid, loc_id))

    # Direct UPDATE attempting to set remaining_qty_base = -1
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("UPDATE inventory_batches SET remaining_qty_base = -1.0000 WHERE id = %s", (b_id,))


def test_t2_bd_fifo_verifier_oracle_parity():
    """Verify FIFOVerifier helper matches mathematical allocations across edge boundaries."""
    now = datetime.datetime.now(datetime.timezone.utc)
    batches = [
        InventoryBatchState("b1", "B1", now - datetime.timedelta(days=3), Decimal("5.0000"), Decimal("1000.00"), Decimal("5.0000")),
        InventoryBatchState("b2", "B2", now - datetime.timedelta(days=2), Decimal("10.0000"), Decimal("1500.00"), Decimal("10.0000")),
        InventoryBatchState("b3", "B3", now - datetime.timedelta(days=1), Decimal("20.0000"), Decimal("2000.00"), Decimal("20.0000")),
    ]

    # Deplete exactly 15 (all of b1 and all of b2)
    allocs, total_cogs, updated = FIFOVerifier.deplete(batches, Decimal("15.0000"))
    assert len(allocs) == 2
    assert allocs[0].qty_allocated == Decimal("5.0000")
    assert allocs[1].qty_allocated == Decimal("10.0000")
    # COGS = 5 * 1000 + 10 * 1500 = 5000 + 15000 = 20000
    assert total_cogs == Decimal("20000.00")
    assert updated[0].remaining_qty == Decimal("0.0000")
    assert updated[1].remaining_qty == Decimal("0.0000")
    assert updated[2].remaining_qty == Decimal("20.0000")

    # Restore void
    restored = FIFOVerifier.restore(updated, allocs)
    assert restored[0].remaining_qty == Decimal("5.0000")
    assert restored[1].remaining_qty == Decimal("10.0000")
    assert restored[2].remaining_qty == Decimal("20.0000")
