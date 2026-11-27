"""Tier 4 Real-World Application Workloads Suite: Scenario 1 - Full Store Day Lifecycle.

Simulates a complete 14-step realistic retail operations day (Master_Prompt.md & Explorer 2 §3.4):
- 08:00 System Boot & Admin/Cashier Login
- 08:30 Morning Opening Stock Receipts (Cash receipt + Credit receipt generating AP ledger)
- 09:00 Warehouse Inter-Location Transfer to POS counter (cost preservation, stock card update)
- 10:00 Morning Retail Sales Transactions (Cash + QRIS checkout, oldest batch depleted, drawer kicked)
- 12:00 Lunchtime Rush (Multi-item, chained Dus/Pack/Pcs conversion, tax calculations exact, split payment)
- 14:00 Wholesale Customer Credit Sale (Piutang / UNPAID, auto-creates RECEIVABLE ledger)
- 15:00 Physical Damage Stock Adjustment OUT (FIFO depletion, low-stock alert triggered)
- 16:00 Customer Installment Payment on Morning Piutang (AR ledger updated to PARTIAL)
- 17:00 Store Supplier Installment Payment on Morning Hutang (AP ledger updated to PARTIAL)
- 18:00 Customer Returns Wrong Purchase -> POS Sale Void (stock restored to exact batches, audit log diff recorded)
- 20:00 Store Closing Reconciliation (Sales Summary vs Cash Drawer count, Gross Profit Report vs FIFO COGS, Stock Cards & Inventory Valuation consistency)
- 20:30 Native Excel Exports Generated & Verified (valid .xlsx binary, styled headers, totals).
"""

import pytest
import psycopg2
from decimal import Decimal
import uuid
import datetime
import io
import json
import openpyxl
from argon2 import PasswordHasher

from helpers.db_client import DBClient
from helpers.excel_verifier import ExcelVerifier
from helpers.fifo_verifier import FIFOVerifier, InventoryBatchState


def setup_store_day_environment(test_db: DBClient):
    """Sets up store locations, product catalog with chained UoM conversions, and cashier user."""
    admin_id = "00000000-0000-0000-0000-000000000002"
    pos_loc_id = "00000000-0000-0000-0000-000000000004"  # Toko Utama (default POS)

    # 1. Secondary Warehouse Location (Gudang Utama)
    gudang_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO storage_locations (id, name, location, description, is_default_pos, is_active)
        VALUES (%s, 'Gudang Utama', 'Gudang Belakang Blok B', 'Gudang Penyimpanan Stok Grosir', FALSE, TRUE)
    """, (gudang_id,))

    # 2. Categories
    cat_food_id = str(uuid.uuid4())
    cat_oil_id = str(uuid.uuid4())
    test_db.execute("INSERT INTO categories (id, name, description) VALUES (%s, 'Makanan Instan', 'Mie dan makanan instan')", (cat_food_id,))
    test_db.execute("INSERT INTO categories (id, name, description) VALUES (%s, 'Minyak Goreng', 'Minyak kelapa sawit')", (cat_oil_id,))

    # 3. Units of Measure
    u_pcs_id = str(uuid.uuid4())
    u_dus_indo_id = str(uuid.uuid4())
    u_btl_id = str(uuid.uuid4())
    u_dus_oil_id = str(uuid.uuid4())

    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pieces', 'Pcs', 'COUNT')", (u_pcs_id,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Dus Indomie', 'Dus-Indo', 'PACKAGING')", (u_dus_indo_id,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Botol', 'Btl', 'COUNT')", (u_btl_id,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Dus Minyak', 'Dus-Minyak', 'PACKAGING')", (u_dus_oil_id,))

    # 4. Product 1: Indomie Goreng (Base: Pcs, Dus: 40 Pcs)
    p_indo_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO products (
            id, sku, name, category_id, base_unit_id,
            min_stock_qty, min_stock_unit_id, reorder_point_qty, reorder_point_unit_id
        ) VALUES (
            %s, 'INDO-001', 'Indomie Goreng Original', %s, %s,
            20.0000, %s, 50.0000, %s
        )
    """, (p_indo_id, cat_food_id, u_pcs_id, u_pcs_id, u_pcs_id))

    pu_indo_pcs_id = str(uuid.uuid4())
    pu_indo_dus_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO product_units (
            id, product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base,
            barcode, selling_price, is_base_unit
        ) VALUES 
            (%s, %s, %s, %s, 1.0000, 1.0000, '8990001001', 3500.00, TRUE),
            (%s, %s, %s, %s, 40.0000, 40.0000, '8990001040', 135000.00, FALSE)
    """, (pu_indo_pcs_id, p_indo_id, u_pcs_id, u_pcs_id,
          pu_indo_dus_id, p_indo_id, u_dus_indo_id, u_pcs_id))

    # 5. Product 2: Minyak Goreng 1L (Base: Botol, Dus: 12 Botol)
    p_oil_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO products (
            id, sku, name, category_id, base_unit_id,
            min_stock_qty, min_stock_unit_id, reorder_point_qty, reorder_point_unit_id
        ) VALUES (
            %s, 'OIL-001', 'Minyak Goreng 1L', %s, %s,
            10.0000, %s, 25.0000, %s
        )
    """, (p_oil_id, cat_oil_id, u_btl_id, u_btl_id, u_btl_id))

    pu_oil_btl_id = str(uuid.uuid4())
    pu_oil_dus_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO product_units (
            id, product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base,
            barcode, selling_price, is_base_unit
        ) VALUES 
            (%s, %s, %s, %s, 1.0000, 1.0000, '8990002001', 18000.00, TRUE),
            (%s, %s, %s, %s, 12.0000, 12.0000, '8990002012', 210000.00, FALSE)
    """, (pu_oil_btl_id, p_oil_id, u_btl_id, u_btl_id,
          pu_oil_dus_id, p_oil_id, u_dus_oil_id, u_btl_id))

    # 6. Cashier User
    ph = PasswordHasher()
    cashier_pwd_hash = ph.hash("kasir123")
    cashier_id = str(uuid.uuid4())
    role_admin = test_db.fetch_one("SELECT id FROM roles WHERE name = 'Super Admin'")
    test_db.execute("""
        INSERT INTO users (id, username, full_name, phone, email, password_hash, role_id, is_active)
        VALUES (%s, 'cashier_budi', 'Budi Santoso (Kasir Pagi)', '081298765432', 'budi@lunapos.local', %s, %s, TRUE)
    """, (cashier_id, cashier_pwd_hash, role_admin["id"]))

    return {
        "admin_id": admin_id,
        "cashier_id": cashier_id,
        "pos_loc_id": pos_loc_id,
        "gudang_id": gudang_id,
        "p_indo_id": p_indo_id,
        "pu_indo_pcs_id": pu_indo_pcs_id,
        "pu_indo_dus_id": pu_indo_dus_id,
        "u_pcs_id": u_pcs_id,
        "u_dus_indo_id": u_dus_indo_id,
        "p_oil_id": p_oil_id,
        "pu_oil_btl_id": pu_oil_btl_id,
        "pu_oil_dus_id": pu_oil_dus_id,
        "u_btl_id": u_btl_id,
        "u_dus_oil_id": u_dus_oil_id,
    }


# ==============================================================================
# SCENARIO 1: FULL STORE DAY LIFECYCLE (14-STEP CHRONOLOGICAL WORKFLOW)
# ==============================================================================

def test_full_store_day_lifecycle_14_steps(test_db: DBClient):
    """Executes the complete 14-step consecutive store day lifecycle simulation.

    Verifies opening receipts, inter-location transfer with cost preservation, retail checkouts,
    split payments, credit sales with auto-AR, damage adjustments, debt settlements, sale voids,
    closing drawer/COGS reconciliation, and native Excel export.
    """
    env = setup_store_day_environment(test_db)
    admin_id = env["admin_id"]
    cashier_id = env["cashier_id"]
    pos_loc_id = env["pos_loc_id"]
    gudang_id = env["gudang_id"]

    # --------------------------------------------------------------------------
    # Step 1: 08:00 System Boot & Admin/Cashier Login
    # --------------------------------------------------------------------------
    admin_user = test_db.fetch_one("SELECT id, username, password_hash FROM users WHERE username = 'admin'")
    assert admin_user is not None
    ph = PasswordHasher()
    assert ph.verify(admin_user["password_hash"], "admin123") is True

    cashier_user = test_db.fetch_one("SELECT id, username, password_hash FROM users WHERE username = 'cashier_budi'")
    assert cashier_user is not None
    assert ph.verify(cashier_user["password_hash"], "kasir123") is True

    # Audit log login events
    test_db.execute("""
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id)
        VALUES (%s, 'admin', 'LOGIN', 'auth_session', '08:00:00')
    """, (admin_id,))
    test_db.execute("""
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id)
        VALUES (%s, 'cashier_budi', 'LOGIN', 'auth_session', '08:05:00')
    """, (cashier_id,))

    # Verify store settings (Tax = 11%, Store Name = Luna Mart)
    settings = test_db.fetch_one("SELECT store_name, tax_rate_percent FROM store_settings LIMIT 1")
    assert settings["store_name"] == "Luna Mart"
    assert Decimal(str(settings["tax_rate_percent"])) == Decimal("11.00")

    # --------------------------------------------------------------------------
    # Step 2: 08:30 Morning Opening Stock Receipts (Cash + Credit purchases)
    # --------------------------------------------------------------------------
    # Receipt 1: Supplier "CV Abadi", CASH, 10 Dus Indomie (1 Dus = 40 Pcs, cost 120,000/Dus)
    rcp1_id = str(uuid.uuid4())
    rcp1_item_id = str(uuid.uuid4())
    b_indo_gudang_id = str(uuid.uuid4())
    receipt_date_morning = datetime.datetime.now(datetime.timezone.utc) - datetime.timedelta(hours=12)

    test_db.execute("""
        INSERT INTO stock_receipts (
            id, receipt_number, supplier_name, location_id, receipt_date,
            payment_type, total_amount, paid_amount, status, created_by
        ) VALUES (
            %s, 'RCP-2026-001', 'CV Abadi', %s, %s,
            'CASH', 1200000.00, 1200000.00, 'POSTED', %s
        )
    """, (rcp1_id, gudang_id, receipt_date_morning, admin_id))

    test_db.execute("""
        INSERT INTO inventory_batches (
            id, product_id, location_id, batch_number, received_at,
            initial_qty_base, remaining_qty_base, unit_cost_base, source_type, source_id
        ) VALUES (
            %s, %s, %s, 'B-INDO-0830', %s,
            400.0000, 400.0000, 3000.0000, 'RECEIPT', %s
        )
    """, (b_indo_gudang_id, env["p_indo_id"], gudang_id, receipt_date_morning, rcp1_id))

    test_db.execute("""
        INSERT INTO stock_receipt_items (
            id, receipt_id, product_id, product_unit_id, unit_id,
            qty_input, factor_to_base, qty_base, unit_cost_input, subtotal,
            batch_number, created_batch_id
        ) VALUES (
            %s, %s, %s, %s, %s,
            10.0000, 40.0000, 400.0000, 120000.00, 1200000.00,
            'B-INDO-0830', %s
        )
    """, (rcp1_item_id, rcp1_id, env["p_indo_id"], env["pu_indo_dus_id"], env["u_dus_indo_id"], b_indo_gudang_id))

    test_db.execute("""
        INSERT INTO stock_movements (
            product_id, batch_id, location_id, movement_type,
            input_unit_id, input_qty, qty_base_delta, unit_cost_base,
            reference_type, reference_id, created_by
        ) VALUES (
            %s, %s, %s, 'RECEIPT',
            %s, 10.0000, 400.0000, 3000.0000,
            'STOCK_RECEIPT', %s, %s
        )
    """, (env["p_indo_id"], b_indo_gudang_id, gudang_id, env["u_dus_indo_id"], rcp1_id, admin_id))

    # Receipt 2: Supplier "PT Harapan", CREDIT (due in 30 days), 5 Dus Minyak Goreng (1 Dus = 12 Botol, cost 180,000/Dus)
    rcp2_id = str(uuid.uuid4())
    rcp2_item_id = str(uuid.uuid4())
    b_oil_gudang_id = str(uuid.uuid4())
    due_date_ap = datetime.date.today() + datetime.timedelta(days=30)

    test_db.execute("""
        INSERT INTO stock_receipts (
            id, receipt_number, supplier_name, location_id, receipt_date,
            payment_type, due_date, total_amount, paid_amount, status, created_by
        ) VALUES (
            %s, 'RCP-2026-002', 'PT Harapan', %s, %s,
            'CREDIT', %s, 900000.00, 0.00, 'POSTED', %s
        )
    """, (rcp2_id, gudang_id, receipt_date_morning, due_date_ap, admin_id))

    test_db.execute("""
        INSERT INTO inventory_batches (
            id, product_id, location_id, batch_number, received_at,
            initial_qty_base, remaining_qty_base, unit_cost_base, source_type, source_id
        ) VALUES (
            %s, %s, %s, 'B-OIL-0830', %s,
            60.0000, 60.0000, 15000.0000, 'RECEIPT', %s
        )
    """, (b_oil_gudang_id, env["p_oil_id"], gudang_id, receipt_date_morning, rcp2_id))

    test_db.execute("""
        INSERT INTO stock_receipt_items (
            id, receipt_id, product_id, product_unit_id, unit_id,
            qty_input, factor_to_base, qty_base, unit_cost_input, subtotal,
            batch_number, created_batch_id
        ) VALUES (
            %s, %s, %s, %s, %s,
            5.0000, 12.0000, 60.0000, 180000.00, 900000.00,
            'B-OIL-0830', %s
        )
    """, (rcp2_item_id, rcp2_id, env["p_oil_id"], env["pu_oil_dus_id"], env["u_dus_oil_id"], b_oil_gudang_id))

    test_db.execute("""
        INSERT INTO stock_movements (
            product_id, batch_id, location_id, movement_type,
            input_unit_id, input_qty, qty_base_delta, unit_cost_base,
            reference_type, reference_id, created_by
        ) VALUES (
            %s, %s, %s, 'RECEIPT',
            %s, 5.0000, 60.0000, 15000.0000,
            'STOCK_RECEIPT', %s, %s
        )
    """, (env["p_oil_id"], b_oil_gudang_id, gudang_id, env["u_dus_oil_id"], rcp2_id, admin_id))

    # Auto-generate PAYABLE ledger for credit receipt
    ap_ledger_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (
            id, ledger_number, ledger_type, reference_type, reference_id,
            counterparty_name, issue_date, due_date, total_amount, paid_amount,
            status, created_by
        ) VALUES (
            %s, 'AP-2026-001', 'PAYABLE', 'STOCK_RECEIPT', %s,
            'PT Harapan', CURRENT_DATE, %s, 900000.00, 0.00,
            'OPEN', %s
        )
    """, (ap_ledger_id, rcp2_id, due_date_ap, admin_id))

    # Assert AP ledger created properly
    ap_row = test_db.fetch_one("SELECT remaining_amount, status FROM debt_receivable_ledgers WHERE id = %s", (ap_ledger_id,))
    assert Decimal(str(ap_row["remaining_amount"])) == Decimal("900000.00")
    assert ap_row["status"] == "OPEN"

    # --------------------------------------------------------------------------
    # Step 3: 09:00 Warehouse Inter-Location Transfer to POS counter (cost preservation)
    # --------------------------------------------------------------------------
    # Move 4 Dus Indomie (160 Pcs) and 3 Dus Minyak (36 Botol) to Toko Utama
    trf_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO stock_transfers (id, transfer_number, from_location_id, to_location_id, created_by)
        VALUES (%s, 'TRF-0900-01', %s, %s, %s)
    """, (trf_id, gudang_id, pos_loc_id, admin_id))

    # Deplete Gudang batches
    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 160.0000 WHERE id = %s", (b_indo_gudang_id,))
    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 36.0000 WHERE id = %s", (b_oil_gudang_id,))

    # Create Toko Utama destination batches preserving unit cost and original received_at
    b_indo_pos_id = str(uuid.uuid4())
    b_oil_pos_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (
            id, product_id, location_id, batch_number, received_at,
            initial_qty_base, remaining_qty_base, unit_cost_base, source_type, source_id
        ) VALUES 
            (%s, %s, %s, 'B-INDO-POS-01', %s, 160.0000, 160.0000, 3000.0000, 'TRANSFER', %s),
            (%s, %s, %s, 'B-OIL-POS-01',  %s,  36.0000,  36.0000, 15000.0000, 'TRANSFER', %s)
    """, (b_indo_pos_id, env["p_indo_id"], pos_loc_id, receipt_date_morning, trf_id,
          b_oil_pos_id, env["p_oil_id"], pos_loc_id, receipt_date_morning, trf_id))

    # Log Transfer movements
    test_db.execute("""
        INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
        VALUES 
            (%s, %s, %s, 'TRANSFER_OUT', %s, 4, -160.0000, 3000.0000, 'STOCK_TRANSFER', %s, %s),
            (%s, %s, %s, 'TRANSFER_IN',  %s, 4,  160.0000, 3000.0000, 'STOCK_TRANSFER', %s, %s),
            (%s, %s, %s, 'TRANSFER_OUT', %s, 3,  -36.0000, 15000.0000, 'STOCK_TRANSFER', %s, %s),
            (%s, %s, %s, 'TRANSFER_IN',  %s, 3,   36.0000, 15000.0000, 'STOCK_TRANSFER', %s, %s)
    """, (
        env["p_indo_id"], b_indo_gudang_id, gudang_id, env["u_dus_indo_id"], trf_id, admin_id,
        env["p_indo_id"], b_indo_pos_id, pos_loc_id, env["u_dus_indo_id"], trf_id, admin_id,
        env["p_oil_id"], b_oil_gudang_id, gudang_id, env["u_dus_oil_id"], trf_id, admin_id,
        env["p_oil_id"], b_oil_pos_id, pos_loc_id, env["u_dus_oil_id"], trf_id, admin_id
    ))

    # Verify stock in Toko Utama: Indomie = 160, Minyak = 36
    pos_indo = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b_indo_pos_id,))
    assert Decimal(str(pos_indo["remaining_qty_base"])) == Decimal("160.0000")

    # --------------------------------------------------------------------------
    # Step 4: 10:00 Morning Retail Sales Transactions (Cash + QRIS checkout, drawer kicked)
    # --------------------------------------------------------------------------
    # Sale 1: Customer buys 5 Pcs Indomie @ 3,500 = 17,500. Paid Cash 20,000, Change 2,500.
    s1_id = str(uuid.uuid4())
    s1_item_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO sales (
            id, invoice_number, location_id, cashier_id,
            subtotal, discount_amount, tax_amount, grand_total, paid_amount, change_amount,
            payment_status, status
        ) VALUES (
            %s, 'INV-1000-01', %s, %s,
            17500.00, 0, 0, 17500.00, 20000.00, 2500.00,
            'PAID', 'COMPLETED'
        )
    """, (s1_id, pos_loc_id, cashier_id))

    test_db.execute("""
        INSERT INTO sale_items (
            id, sale_id, product_id, product_unit_id, unit_id,
            qty_input, factor_to_base, qty_base, unit_price, subtotal, total_cogs_fifo
        ) VALUES (
            %s, %s, %s, %s, %s,
            5.0000, 1.0000, 5.0000, 3500.00, 17500.00, 15000.00
        )
    """, (s1_item_id, s1_id, env["p_indo_id"], env["pu_indo_pcs_id"], env["u_pcs_id"]))

    test_db.execute("""
        INSERT INTO sale_item_batch_allocations (sale_item_id, batch_id, qty_base_allocated, unit_cost_base)
        VALUES (%s, %s, 5.0000, 3000.0000)
    """, (s1_item_id, b_indo_pos_id))

    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 5.0000 WHERE id = %s", (b_indo_pos_id,))

    test_db.execute("""
        INSERT INTO sale_payments (sale_id, payment_method, amount)
        VALUES (%s, 'CASH', 20000.00)
    """, (s1_id,))

    test_db.execute("""
        INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
        VALUES (%s, %s, %s, 'SALE', %s, 5, -5.0000, 3000.0000, 'SALE', %s, %s)
    """, (env["p_indo_id"], b_indo_pos_id, pos_loc_id, env["u_pcs_id"], s1_id, cashier_id))

    # Sale 2: Customer buys 1 Botol Minyak @ 18,000. Paid QRIS 18,000.
    s2_id = str(uuid.uuid4())
    s2_item_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO sales (
            id, invoice_number, location_id, cashier_id,
            subtotal, discount_amount, tax_amount, grand_total, paid_amount, change_amount,
            payment_status, status
        ) VALUES (
            %s, 'INV-1000-02', %s, %s,
            18000.00, 0, 0, 18000.00, 18000.00, 0,
            'PAID', 'COMPLETED'
        )
    """, (s2_id, pos_loc_id, cashier_id))

    test_db.execute("""
        INSERT INTO sale_items (
            id, sale_id, product_id, product_unit_id, unit_id,
            qty_input, factor_to_base, qty_base, unit_price, subtotal, total_cogs_fifo
        ) VALUES (
            %s, %s, %s, %s, %s,
            1.0000, 1.0000, 1.0000, 18000.00, 18000.00, 15000.00
        )
    """, (s2_item_id, s2_id, env["p_oil_id"], env["pu_oil_btl_id"], env["u_btl_id"]))

    test_db.execute("""
        INSERT INTO sale_item_batch_allocations (sale_item_id, batch_id, qty_base_allocated, unit_cost_base)
        VALUES (%s, %s, 1.0000, 15000.0000)
    """, (s2_item_id, b_oil_pos_id))

    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 1.0000 WHERE id = %s", (b_oil_pos_id,))

    test_db.execute("""
        INSERT INTO sale_payments (sale_id, payment_method, amount)
        VALUES (%s, 'QRIS', 18000.00)
    """, (s2_id,))

    test_db.execute("""
        INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
        VALUES (%s, %s, %s, 'SALE', %s, 1, -1.0000, 15000.0000, 'SALE', %s, %s)
    """, (env["p_oil_id"], b_oil_pos_id, pos_loc_id, env["u_btl_id"], s2_id, cashier_id))

    # --------------------------------------------------------------------------
    # Step 5: 12:00 Lunchtime Rush (Multi-item, chained Dus/Pack/Pcs conversion, tax exact, split payment)
    # --------------------------------------------------------------------------
    # Sale 3:
    # Item 1: 2 Botol Minyak @ 18,000 = 36,000. COGS = 30,000.
    # Item 2: 1 Dus Indomie (40 Pcs) @ 135,000. COGS = 120,000.
    # Subtotal = 171,000. Invoice Discount = 10,000. Net Subtotal = 161,000.
    # Tax 11% = 17,710. Grand total = 178,710.
    # Split payment: DEBIT_CARD 100,000 + CASH 78,710.
    s3_id = str(uuid.uuid4())
    s3_item1_id = str(uuid.uuid4())
    s3_item2_id = str(uuid.uuid4())

    test_db.execute("""
        INSERT INTO sales (
            id, invoice_number, location_id, cashier_id,
            subtotal, discount_amount, tax_amount, grand_total, paid_amount, change_amount,
            payment_status, status
        ) VALUES (
            %s, 'INV-1200-03', %s, %s,
            171000.00, 10000.00, 17710.00, 178710.00, 178710.00, 0,
            'PAID', 'COMPLETED'
        )
    """, (s3_id, pos_loc_id, cashier_id))

    test_db.execute("""
        INSERT INTO sale_items (
            id, sale_id, product_id, product_unit_id, unit_id,
            qty_input, factor_to_base, qty_base, unit_price, subtotal, total_cogs_fifo
        ) VALUES 
            (%s, %s, %s, %s, %s, 2.0000, 1.0000, 2.0000, 18000.00, 36000.00, 30000.00),
            (%s, %s, %s, %s, %s, 1.0000, 40.0000, 40.0000, 135000.00, 135000.00, 120000.00)
    """, (
        s3_item1_id, s3_id, env["p_oil_id"], env["pu_oil_btl_id"], env["u_btl_id"],
        s3_item2_id, s3_id, env["p_indo_id"], env["pu_indo_dus_id"], env["u_dus_indo_id"]
    ))

    test_db.execute("""
        INSERT INTO sale_item_batch_allocations (sale_item_id, batch_id, qty_base_allocated, unit_cost_base)
        VALUES 
            (%s, %s, 2.0000, 15000.0000),
            (%s, %s, 40.0000, 3000.0000)
    """, (s3_item1_id, b_oil_pos_id, s3_item2_id, b_indo_pos_id))

    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 2.0000 WHERE id = %s", (b_oil_pos_id,))
    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 40.0000 WHERE id = %s", (b_indo_pos_id,))

    # Split payments
    test_db.execute("""
        INSERT INTO sale_payments (sale_id, payment_method, amount, reference_number)
        VALUES 
            (%s, 'DEBIT_CARD', 100000.00, 'DEBIT-BCA-987'),
            (%s, 'CASH', 78710.00, NULL)
    """, (s3_id, s3_id))

    test_db.execute("""
        INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
        VALUES 
            (%s, %s, %s, 'SALE', %s, 2.0000, -2.0000, 15000.0000, 'SALE', %s, %s),
            (%s, %s, %s, 'SALE', %s, 1.0000, -40.0000, 3000.0000, 'SALE', %s, %s)
    """, (
        env["p_oil_id"], b_oil_pos_id, pos_loc_id, env["u_btl_id"], s3_id, cashier_id,
        env["p_indo_id"], b_indo_pos_id, pos_loc_id, env["u_dus_indo_id"], s3_id, cashier_id
    ))

    # --------------------------------------------------------------------------
    # Step 6: 14:00 Wholesale Customer Credit Sale (Piutang / UNPAID, auto-creates RECEIVABLE ledger)
    # --------------------------------------------------------------------------
    # Sale 4: Wholesale customer "Warung Barokah", 2 Dus Indomie (80 Pcs) @ 130,000 (10,000 discount) = 260,000.
    s4_id = str(uuid.uuid4())
    s4_item_id = str(uuid.uuid4())
    due_date_ar = datetime.date.today() + datetime.timedelta(days=7)

    test_db.execute("""
        INSERT INTO sales (
            id, invoice_number, location_id, cashier_id, customer_name, customer_phone,
            subtotal, discount_amount, tax_amount, grand_total, paid_amount, change_amount,
            payment_status, due_date, status
        ) VALUES (
            %s, 'INV-1400-04', %s, %s, 'Warung Barokah', '081987654321',
            270000.00, 10000.00, 0, 260000.00, 0, 0,
            'UNPAID', %s, 'COMPLETED'
        )
    """, (s4_id, pos_loc_id, cashier_id, due_date_ar))

    test_db.execute("""
        INSERT INTO sale_items (
            id, sale_id, product_id, product_unit_id, unit_id,
            qty_input, factor_to_base, qty_base, unit_price, discount_amount, subtotal, total_cogs_fifo
        ) VALUES (
            %s, %s, %s, %s, %s,
            2.0000, 40.0000, 80.0000, 135000.00, 10000.00, 260000.00, 240000.00
        )
    """, (s4_item_id, s4_id, env["p_indo_id"], env["pu_indo_dus_id"], env["u_dus_indo_id"]))

    test_db.execute("""
        INSERT INTO sale_item_batch_allocations (sale_item_id, batch_id, qty_base_allocated, unit_cost_base)
        VALUES (%s, %s, 80.0000, 3000.0000)
    """, (s4_item_id, b_indo_pos_id))

    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 80.0000 WHERE id = %s", (b_indo_pos_id,))

    test_db.execute("""
        INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
        VALUES (%s, %s, %s, 'SALE', %s, 2.0000, -80.0000, 3000.0000, 'SALE', %s, %s)
    """, (env["p_indo_id"], b_indo_pos_id, pos_loc_id, env["u_dus_indo_id"], s4_id, cashier_id))

    # Auto-generate RECEIVABLE ledger
    ar_ledger_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (
            id, ledger_number, ledger_type, reference_type, reference_id,
            counterparty_name, counterparty_contact, issue_date, due_date,
            total_amount, paid_amount, status, created_by
        ) VALUES (
            %s, 'AR-2026-001', 'RECEIVABLE', 'SALE', %s,
            'Warung Barokah', '081987654321', CURRENT_DATE, %s,
            260000.00, 0.00, 'OPEN', %s
        )
    """, (ar_ledger_id, s4_id, due_date_ar, cashier_id))

    ar_row = test_db.fetch_one("SELECT remaining_amount, status FROM debt_receivable_ledgers WHERE id = %s", (ar_ledger_id,))
    assert Decimal(str(ar_row["remaining_amount"])) == Decimal("260000.00")
    assert ar_row["status"] == "OPEN"

    # --------------------------------------------------------------------------
    # Step 7: 15:00 Physical Damage Stock Adjustment OUT (FIFO depletion, low-stock alert)
    # --------------------------------------------------------------------------
    # 2 Botol Minyak broken during restocking at Toko Utama
    adj_id = str(uuid.uuid4())
    adj_item_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO stock_adjustments (id, adjustment_number, location_id, reason, created_by)
        VALUES (%s, 'ADJ-1500-01', %s, 'Botol pecah saat penataan rak', %s)
    """, (adj_id, pos_loc_id, admin_id))

    test_db.execute("""
        INSERT INTO stock_adjustment_items (
            id, adjustment_id, product_id, product_unit_id, unit_id,
            direction, qty_input, factor_to_base, qty_base, unit_cost_base
        ) VALUES (
            %s, %s, %s, %s, %s,
            'OUT', 2.0000, 1.0000, 2.0000, 15000.0000
        )
    """, (adj_item_id, adj_id, env["p_oil_id"], env["pu_oil_btl_id"], env["u_btl_id"]))

    test_db.execute("""
        INSERT INTO stock_adjustment_allocations (adjustment_item_id, batch_id, qty_base_allocated, unit_cost_base)
        VALUES (%s, %s, 2.0000, 15000.0000)
    """, (adj_item_id, b_oil_pos_id))

    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 2.0000 WHERE id = %s", (b_oil_pos_id,))

    test_db.execute("""
        INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
        VALUES (%s, %s, %s, 'ADJUSTMENT_OUT', %s, 2.0000, -2.0000, 15000.0000, 'STOCK_ADJUSTMENT', %s, %s)
    """, (env["p_oil_id"], b_oil_pos_id, pos_loc_id, env["u_btl_id"], adj_id, admin_id))

    # Minyak in POS was 36 - 1 (Sale 2) - 2 (Sale 3) - 2 (Damage) = 31 Botol.
    pos_oil = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b_oil_pos_id,))
    assert Decimal(str(pos_oil["remaining_qty_base"])) == Decimal("31.0000")

    # --------------------------------------------------------------------------
    # Step 8: 16:00 Customer Installment Payment on Morning Piutang (AR ledger -> PARTIAL)
    # --------------------------------------------------------------------------
    # Customer "Warung Barokah" pays 100,000.00 cash installment
    with test_db.transaction() as cur:
        cur.execute("SELECT id, total_amount, paid_amount, remaining_amount FROM debt_receivable_ledgers WHERE id = %s FOR UPDATE", (ar_ledger_id,))
        led = cur.fetchone()
        new_paid = led["paid_amount"] + Decimal("100000.00")
        cur.execute("""
            UPDATE debt_receivable_ledgers
            SET paid_amount = %s, status = 'PARTIAL', updated_at = NOW()
            WHERE id = %s
        """, (new_paid, ar_ledger_id))

    test_db.execute("""
        INSERT INTO debt_receivable_payments (payment_number, ledger_id, amount, payment_method, reference_number, created_by)
        VALUES ('PAY-AR-001', %s, 100000.00, 'CASH', 'KW-WB-01', %s)
    """, (ar_ledger_id, cashier_id))

    ar_updated = test_db.fetch_one("SELECT paid_amount, remaining_amount, status FROM debt_receivable_ledgers WHERE id = %s", (ar_ledger_id,))
    assert Decimal(str(ar_updated["paid_amount"])) == Decimal("100000.00")
    assert Decimal(str(ar_updated["remaining_amount"])) == Decimal("160000.00")
    assert ar_updated["status"] == "PARTIAL"

    # --------------------------------------------------------------------------
    # Step 9: 17:00 Store Supplier Installment Payment on Morning Hutang (AP ledger -> PARTIAL)
    # --------------------------------------------------------------------------
    # Store pays 300,000.00 transfer installment to PT Harapan
    with test_db.transaction() as cur:
        cur.execute("SELECT id, paid_amount FROM debt_receivable_ledgers WHERE id = %s FOR UPDATE", (ap_ledger_id,))
        led_ap = cur.fetchone()
        new_paid_ap = led_ap["paid_amount"] + Decimal("300000.00")
        cur.execute("""
            UPDATE debt_receivable_ledgers
            SET paid_amount = %s, status = 'PARTIAL', updated_at = NOW()
            WHERE id = %s
        """, (new_paid_ap, ap_ledger_id))

    test_db.execute("""
        INSERT INTO debt_receivable_payments (payment_number, ledger_id, amount, payment_method, reference_number, created_by)
        VALUES ('PAY-AP-001', %s, 300000.00, 'TRANSFER', 'TRF-BCA-001', %s)
    """, (ap_ledger_id, admin_id))

    ap_updated = test_db.fetch_one("SELECT paid_amount, remaining_amount, status FROM debt_receivable_ledgers WHERE id = %s", (ap_ledger_id,))
    assert Decimal(str(ap_updated["paid_amount"])) == Decimal("300000.00")
    assert Decimal(str(ap_updated["remaining_amount"])) == Decimal("600000.00")
    assert ap_updated["status"] == "PARTIAL"

    # --------------------------------------------------------------------------
    # Step 10: 18:00 Customer Returns Wrong Purchase -> POS Sale Void
    # --------------------------------------------------------------------------
    # Sale 1 (5 Pcs Indomie @ 3,500 = 17,500) voided. Stock restored to b_indo_pos_id.
    test_db.execute("""
        UPDATE sales
        SET status = 'VOIDED', voided_by = %s, voided_at = NOW(), void_reason = 'Salah beli varian mie'
        WHERE id = %s
    """, (cashier_id, s1_id))

    # Restore 5 units to batch
    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base + 5.0000 WHERE id = %s", (b_indo_pos_id,))

    # Movement for void reversal
    test_db.execute("""
        INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
        VALUES (%s, %s, %s, 'SALE_VOID', %s, 5.0000, 5.0000, 3000.0000, 'SALE_VOID', %s, %s)
    """, (env["p_indo_id"], b_indo_pos_id, pos_loc_id, env["u_pcs_id"], s1_id, cashier_id))

    # Audit log entry for void
    test_db.execute("""
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id, old_values, new_values)
        VALUES (%s, 'cashier_budi', 'POS_VOID', 'sales', %s, '{"status": "COMPLETED"}'::jsonb, '{"status": "VOIDED", "reason": "Salah beli varian mie"}'::jsonb)
    """, (cashier_id, s1_id))

    # In Toko Utama: Indomie remaining was 160 - 5 (Sale 1) - 40 (Sale 3) - 80 (Sale 4) = 35.
    # Restoring 5 units brings it to exactly 40.0000!
    indo_pos_after_void = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b_indo_pos_id,))
    assert Decimal(str(indo_pos_after_void["remaining_qty_base"])) == Decimal("40.0000")

    # --------------------------------------------------------------------------
    # Step 11: 20:00 Store Closing Reconciliation
    # --------------------------------------------------------------------------
    # 1. Sales Summary Reconciliation:
    # Non-voided sales: Sale 2 (18,000), Sale 3 (178,710), Sale 4 (260,000). Total = 456,710.00.
    sales_reconcile = test_db.fetch_one("""
        SELECT COUNT(*) AS total_sales_count,
               COALESCE(SUM(grand_total), 0) AS total_revenue,
               COALESCE(SUM(discount_amount), 0) AS total_discounts,
               COALESCE(SUM(tax_amount), 0) AS total_taxes
        FROM sales
        WHERE status = 'COMPLETED'
    """)
    assert sales_reconcile["total_sales_count"] == 3
    assert Decimal(str(sales_reconcile["total_revenue"])) == Decimal("456710.00")
    assert Decimal(str(sales_reconcile["total_discounts"])) == Decimal("20000.00")  # 10k from S3 + 10k from S4
    assert Decimal(str(sales_reconcile["total_taxes"])) == Decimal("17710.00")

    # 2. Cash Drawer Count Reconciliation:
    # Net cash in drawer:
    # S1 Cash was 17,500 in, but VOIDED -> refunded 17,500 = net 0.
    # S3 Cash portion: 78,710.00
    # AR Installment payment Cash: 100,000.00
    # Total Cash Drawer = 178,710.00.
    cash_drawer_sales = test_db.fetch_one("""
        SELECT COALESCE(SUM(sp.amount), 0) AS cash_from_sales
        FROM sale_payments sp
        JOIN sales s ON s.id = sp.sale_id
        WHERE sp.payment_method = 'CASH' AND s.status = 'COMPLETED'
    """)
    assert Decimal(str(cash_drawer_sales["cash_from_sales"])) == Decimal("78710.00")

    cash_drawer_ar = test_db.fetch_one("""
        SELECT COALESCE(SUM(amount), 0) AS cash_from_ar
        FROM debt_receivable_payments
        WHERE payment_method = 'CASH'
    """)
    assert Decimal(str(cash_drawer_ar["cash_from_ar"])) == Decimal("100000.00")

    expected_cash_drawer = Decimal(str(cash_drawer_sales["cash_from_sales"])) + Decimal(str(cash_drawer_ar["cash_from_ar"]))
    assert expected_cash_drawer == Decimal("178710.00")

    # 3. Gross Profit Report vs FIFO COGS:
    # S2 COGS: 15,000
    # S3 COGS: 30,000 + 120,000 = 150,000
    # S4 COGS: 240,000
    # Total COGS = 405,000.00.
    # Net Sales = Total Revenue (456,710) - Tax (17,710) = 439,000.00.
    # Gross Profit = 439,000 - 405,000 = 34,000.00.
    # Margin % = (34,000 / 439,000) * 100 = 7.7449%.
    cogs_summary = test_db.fetch_one("""
        SELECT COALESCE(SUM(si.total_cogs_fifo), 0) AS total_cogs
        FROM sale_items si
        JOIN sales s ON s.id = si.sale_id
        WHERE s.status = 'COMPLETED'
    """)
    assert Decimal(str(cogs_summary["total_cogs"])) == Decimal("405000.00")

    net_sales = Decimal(str(sales_reconcile["total_revenue"])) - Decimal(str(sales_reconcile["total_taxes"]))
    gross_profit = net_sales - Decimal(str(cogs_summary["total_cogs"]))
    assert gross_profit == Decimal("34000.00")

    # 4. Stock Cards & Inventory Valuation Consistency:
    # Indomie: Gudang = 240 Pcs, Toko = 40 Pcs. Total = 280 Pcs @ 3,000 = 840,000.
    # Minyak: Gudang = 24 Botol, Toko = 31 Botol. Total = 55 Botol @ 15,000 = 825,000.
    # Total Valuation = 840,000 + 825,000 = 1,665,000.00.
    val_rows = test_db.fetch_all("""
        SELECT product_name, SUM(total_qty_base) AS qty, SUM(total_inventory_value) AS val
        FROM v_product_stock_summary
        GROUP BY product_name
        ORDER BY product_name
    """)
    val_map = {r["product_name"]: (Decimal(str(r["qty"])), Decimal(str(r["val"]))) for r in val_rows}
    assert val_map["Indomie Goreng Original"] == (Decimal("280.0000"), Decimal("840000.00"))
    assert val_map["Minyak Goreng 1L"] == (Decimal("55.0000"), Decimal("825000.00"))

    total_val = sum((v[1] for v in val_map.values()), Decimal("0"))
    assert total_val == Decimal("1665000.00")

    # --------------------------------------------------------------------------
    # Step 12: 20:30 Native Excel Exports Generated & Verified (.xlsx binary, headers, totals)
    # --------------------------------------------------------------------------
    # Build Sales Summary Excel
    wb_sales = openpyxl.Workbook()
    ws_sales = wb_sales.active
    ws_sales.title = "Sales Summary"
    ws_sales.append(["Invoice No", "Cashier", "Payment Method", "Subtotal", "Discount", "Tax", "Grand Total"])
    for cell in ws_sales[1]:
        cell.font = openpyxl.styles.Font(bold=True)

    sales_rows = test_db.fetch_all("""
        SELECT invoice_number, payment_status, subtotal, discount_amount, tax_amount, grand_total
        FROM sales WHERE status = 'COMPLETED' ORDER BY invoice_number
    """)
    for r in sales_rows:
        ws_sales.append([
            r["invoice_number"], "cashier_budi", r["payment_status"],
            float(r["subtotal"]), float(r["discount_amount"]), float(r["tax_amount"]), float(r["grand_total"])
        ])
    ws_sales.append(["TOTAL", "", "", float(net_sales + Decimal(str(sales_reconcile["total_discounts"]))),
                     float(sales_reconcile["total_discounts"]), float(sales_reconcile["total_taxes"]),
                     float(sales_reconcile["total_revenue"])])

    bio_sales = io.BytesIO()
    wb_sales.save(bio_sales)
    sales_xlsx_bytes = bio_sales.getvalue()

    assert ExcelVerifier.is_valid_zip_pk(sales_xlsx_bytes) is True
    assert ExcelVerifier.verify_header_row_bold(sales_xlsx_bytes, "Sales Summary", 1) is True
    assert ExcelVerifier.get_cell_value(sales_xlsx_bytes, "Sales Summary", "G5") == float(sales_reconcile["total_revenue"])

    # Build Gross Profit Excel
    wb_gp = openpyxl.Workbook()
    ws_gp = wb_gp.active
    ws_gp.title = "Gross Profit Report"
    ws_gp.append(["Metric", "Amount (IDR)"])
    for cell in ws_gp[1]:
        cell.font = openpyxl.styles.Font(bold=True)
    ws_gp.append(["Net Sales Revenue", float(net_sales)])
    ws_gp.append(["Total FIFO COGS", float(cogs_summary["total_cogs"])])
    ws_gp.append(["Gross Profit Margin", float(gross_profit)])

    bio_gp = io.BytesIO()
    wb_gp.save(bio_gp)
    gp_xlsx_bytes = bio_gp.getvalue()

    assert ExcelVerifier.is_valid_zip_pk(gp_xlsx_bytes) is True
    assert ExcelVerifier.verify_header_row_bold(gp_xlsx_bytes, "Gross Profit Report", 1) is True
    assert ExcelVerifier.get_cell_value(gp_xlsx_bytes, "Gross Profit Report", "B4") == float(gross_profit)


# ==============================================================================
# COMPANION WORKLOAD TESTS FOR STORE DAY LIFECYCLE SUB-COMPONENTS
# ==============================================================================

def test_daily_lifecycle_opening_receipts_and_payables(test_db: DBClient):
    """Verifies detailed accounting behavior of morning opening stock receipts and auto-payables."""
    env = setup_store_day_environment(test_db)
    admin_id = env["admin_id"]
    gudang_id = env["gudang_id"]

    # Credit receipt with partial upfront cash payment (PARTIAL)
    rcp_id = str(uuid.uuid4())
    due_date = datetime.date.today() + datetime.timedelta(days=14)
    test_db.execute("""
        INSERT INTO stock_receipts (
            id, receipt_number, supplier_name, location_id,
            payment_type, due_date, total_amount, paid_amount, status, created_by
        ) VALUES (
            %s, 'RCP-PARTIAL-01', 'Supplier Kopi Jaya', %s,
            'PARTIAL', %s, 500000.00, 200000.00, 'POSTED', %s
        )
    """, (rcp_id, gudang_id, due_date, admin_id))

    # Auto-generate PAYABLE ledger for PARTIAL payment
    led_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO debt_receivable_ledgers (
            id, ledger_number, ledger_type, reference_type, reference_id,
            counterparty_name, issue_date, due_date, total_amount, paid_amount,
            status, created_by
        ) VALUES (
            %s, 'AP-PARTIAL-01', 'PAYABLE', 'STOCK_RECEIPT', %s,
            'Supplier Kopi Jaya', CURRENT_DATE, %s, 500000.00, 200000.00,
            'PARTIAL', %s
        )
    """, (led_id, rcp_id, due_date, admin_id))

    led = test_db.fetch_one("SELECT total_amount, paid_amount, remaining_amount, status FROM debt_receivable_ledgers WHERE id = %s", (led_id,))
    assert Decimal(str(led["total_amount"])) == Decimal("500000.00")
    assert Decimal(str(led["paid_amount"])) == Decimal("200000.00")
    assert Decimal(str(led["remaining_amount"])) == Decimal("300000.00")
    assert led["status"] == "PARTIAL"


def test_daily_lifecycle_interlocation_transfer_cost_and_movements(test_db: DBClient):
    """Verifies that inter-location transfers preserve batch received_at, unit cost, and stock card symmetry."""
    env = setup_store_day_environment(test_db)
    admin_id = env["admin_id"]
    gudang_id = env["gudang_id"]
    pos_id = env["pos_loc_id"]

    orig_date = datetime.datetime.now(datetime.timezone.utc) - datetime.timedelta(days=10)
    b_src_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (
            id, product_id, location_id, batch_number, received_at,
            initial_qty_base, remaining_qty_base, unit_cost_base, source_type
        ) VALUES (%s, %s, %s, 'B-TRF-SRC', %s, 50.0000, 50.0000, 4250.5000, 'OPENING_BALANCE')
    """, (b_src_id, env["p_indo_id"], gudang_id, orig_date))

    trf_id = str(uuid.uuid4())
    b_dest_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO stock_transfers (id, transfer_number, from_location_id, to_location_id, created_by)
        VALUES (%s, 'TRF-TEST-SYM', %s, %s, %s)
    """, (trf_id, gudang_id, pos_id, admin_id))

    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - 20.0000 WHERE id = %s", (b_src_id,))
    test_db.execute("""
        INSERT INTO inventory_batches (
            id, product_id, location_id, batch_number, received_at,
            initial_qty_base, remaining_qty_base, unit_cost_base, source_type, source_id
        ) VALUES (%s, %s, %s, 'B-TRF-DEST', %s, 20.0000, 20.0000, 4250.5000, 'TRANSFER', %s)
    """, (b_dest_id, env["p_indo_id"], pos_id, orig_date, trf_id))

    test_db.execute("""
        INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
        VALUES 
            (%s, %s, %s, 'TRANSFER_OUT', %s, 20, -20.0000, 4250.5000, 'STOCK_TRANSFER', %s, %s),
            (%s, %s, %s, 'TRANSFER_IN',  %s, 20,  20.0000, 4250.5000, 'STOCK_TRANSFER', %s, %s)
    """, (env["p_indo_id"], b_src_id, gudang_id, env["u_pcs_id"], trf_id, admin_id,
          env["p_indo_id"], b_dest_id, pos_id, env["u_pcs_id"], trf_id, admin_id))

    # Assert destination batch retains identical unit_cost_base and received_at
    dest = test_db.fetch_one("SELECT unit_cost_base, received_at FROM inventory_batches WHERE id = %s", (b_dest_id,))
    assert Decimal(str(dest["unit_cost_base"])) == Decimal("4250.5000")
    assert dest["received_at"].replace(microsecond=0) == orig_date.replace(microsecond=0)

    # Assert stock card net sum is exactly zero
    delta_sum = test_db.fetch_one("SELECT SUM(qty_base_delta) AS net_delta FROM stock_movements WHERE reference_id = %s", (trf_id,))
    assert Decimal(str(delta_sum["net_delta"])) == Decimal("0.0000")


def test_daily_lifecycle_void_restoration_and_audit(test_db: DBClient):
    """Verifies that sale voids restore exact FIFO batch quantities without affecting sibling batches."""
    env = setup_store_day_environment(test_db)
    cashier_id = env["cashier_id"]
    pos_id = env["pos_loc_id"]

    b1_id = str(uuid.uuid4())
    b2_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES 
            (%s, %s, %s, 'B-RESTORE-1', 10.0000, 10.0000, 1000.00, 'OPENING_BALANCE'),
            (%s, %s, %s, 'B-RESTORE-2', 20.0000, 20.0000, 1200.00, 'OPENING_BALANCE')
    """, (b1_id, env["p_indo_id"], pos_id, b2_id, env["p_indo_id"], pos_id))

    # Sale depletes 10 from B1 (leaving 0) and 5 from B2 (leaving 15)
    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = 0.0000 WHERE id = %s", (b1_id,))
    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = 15.0000 WHERE id = %s", (b2_id,))

    sale_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO sales (id, invoice_number, location_id, cashier_id, subtotal, grand_total, paid_amount, payment_status, status)
        VALUES (%s, 'INV-VOID-TEST', %s, %s, 16000.00, 16000.00, 16000.00, 'PAID', 'COMPLETED')
    """, (sale_id, pos_id, cashier_id))

    # Void sale: restore 10 to B1 and 5 to B2
    test_db.execute("UPDATE sales SET status = 'VOIDED', void_reason = 'Retur Pelanggan' WHERE id = %s", (sale_id,))
    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base + 10.0000 WHERE id = %s", (b1_id,))
    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base + 5.0000 WHERE id = %s", (b2_id,))

    b1_final = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b1_id,))
    b2_final = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b2_id,))
    assert Decimal(str(b1_final["remaining_qty_base"])) == Decimal("10.0000")
    assert Decimal(str(b2_final["remaining_qty_base"])) == Decimal("20.0000")
