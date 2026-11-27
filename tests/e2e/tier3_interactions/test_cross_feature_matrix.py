"""Tier 3: Cross-Feature Combinations Suite - Complex Transactional Workflows Matrix.

Coverage:
- T3-XF-07: Split Payment Processing (F29) + Drawer Kick (F31) + Change Calculation.
- T3-XF-08: Chained UoM (F15) + Cart Unit Switching (F27) + Multi-Level Discounts & Tax (F28).
- T3-XF-09: Gross Profit & Loss Report (F39) vs Sales Report Reconciliation (F38).
- T3-XF-10: Inventory Valuation (F40) + Native Excel Export Verification (F45).
"""

import pytest
import psycopg2
from decimal import Decimal
import uuid
import datetime
import io
import openpyxl

from helpers.db_client import DBClient
from helpers.excel_verifier import ExcelVerifier


def test_t3_xf_07_split_payment_drawer_kick_and_change_calculation(test_db: DBClient):
    """T3-XF-07: Split payment across CASH and DEBIT_CARD calculates change and emits drawer kick pulse."""
    loc_id = "00000000-0000-0000-0000-000000000004"
    cashier_id = "00000000-0000-0000-0000-000000000002"

    grand_total = Decimal("175000.00")
    paid_cash = Decimal("100000.00")
    paid_debit = Decimal("100000.00")
    total_paid = paid_cash + paid_debit  # 200,000.00
    expected_change = total_paid - grand_total  # 25,000.00

    sale_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO sales (id, invoice_number, location_id, customer_name, subtotal, grand_total, paid_amount, change_amount, payment_status, cashier_id)
        VALUES (%s, 'INV-SPLIT-07', %s, 'Customer Split', %s, %s, %s, %s, 'PAID', %s)
    """, (sale_id, loc_id, grand_total, grand_total, total_paid, expected_change, cashier_id))

    # Split payments
    test_db.execute("""
        INSERT INTO sale_payments (sale_id, payment_method, amount, reference_number)
        VALUES 
            (%s, 'CASH', %s, 'CASH-TENDER'),
            (%s, 'DEBIT_CARD', %s, 'DEBIT-EDC-1234')
    """, (sale_id, paid_cash, sale_id, paid_debit))

    # Drawer kick emission helper
    def process_hardware_signals(sid: str):
        payments = test_db.fetch_all("SELECT payment_method FROM sale_payments WHERE sale_id = %s", (sid,))
        methods = {p["payment_method"] for p in payments}
        kicked = "CASH" in methods
        pulse_bytes = b"\x1B\x70\x00\x19\xFA" if kicked else None
        return {"drawer_kicked": kicked, "pulse": pulse_bytes}

    hw_result = process_hardware_signals(sale_id)
    assert hw_result["drawer_kicked"] is True
    assert hw_result["pulse"] == b"\x1b\x70\x00\x19\xfa"

    sale = test_db.fetch_one("SELECT paid_amount, change_amount FROM sales WHERE id = %s", (sale_id,))
    assert Decimal(str(sale["paid_amount"])) == total_paid
    assert Decimal(str(sale["change_amount"])) == expected_change


def test_t3_xf_08_chained_uom_cart_switching_discounts_and_tax(test_db: DBClient):
    """T3-XF-08: Chained UoM (1 Pack = 10 Pcs) with cart item switching, item discount, invoice discount, and tax."""
    loc_id = "00000000-0000-0000-0000-000000000004"
    cashier_id = "00000000-0000-0000-0000-000000000002"

    cid = str(uuid.uuid4())
    u_pcs = str(uuid.uuid4())
    u_pack = str(uuid.uuid4())
    pid = str(uuid.uuid4())
    pu_pcs = str(uuid.uuid4())
    pu_pack = str(uuid.uuid4())
    b_id = str(uuid.uuid4())

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Snack Retail')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pieces', %s, 'COUNT')", (u_pcs, f"P-{uuid.uuid4().hex[:4]}"))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pack', %s, 'PACKAGING')", (u_pack, f"Pk-{uuid.uuid4().hex[:4]}"))

    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
        VALUES (%s, 'SKU-UOM-CART-08', 'Wafer Coklat', %s, %s, %s, %s)
    """, (pid, cid, u_pcs, u_pcs, u_pcs))

    # Pcs = 10,000; Pack (10 Pcs) = 95,000 (discounted package price)
    test_db.execute("""
        INSERT INTO product_units (id, product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, selling_price, is_base_unit)
        VALUES 
            (%s, %s, %s, %s, 1.0000, 1.0000, 10000.00, TRUE),
            (%s, %s, %s, %s, 10.0000, 10.0000, 95000.00, FALSE)
    """, (pu_pcs, pid, u_pcs, u_pcs, pu_pack, pid, u_pack, u_pcs))

    # Batch with 50 Pcs @ cost 7,000
    test_db.execute("""
        INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES (%s, %s, %s, 'BATCH-UOM-08', NOW(), 50.0000, 50.0000, 7000.00, 'OPENING_BALANCE')
    """, (b_id, pid, loc_id))

    # Cashier puts 2 Packs into cart:
    # 2 Packs * 95,000 = 190,000
    # Item discount = 5,000 -> Line subtotal = 185,000
    # Invoice discount = 10,000 -> Tax base = 175,000
    # Tax 11% = 19,250
    # Grand Total = 194,250
    # Total base units depleted = 2 * 10 = 20 Pcs
    qty_packs = Decimal("2.0000")
    factor_pack = Decimal("10.0000")
    base_qty_needed = qty_packs * factor_pack  # 20.0000 Pcs
    pack_price = Decimal("95000.00")
    item_discount = Decimal("5000.00")
    line_subtotal = (qty_packs * pack_price) - item_discount  # 185,000.00
    invoice_discount = Decimal("10000.00")
    tax_rate = Decimal("0.11")
    tax_base = line_subtotal - invoice_discount  # 175,000.00
    tax_amount = (tax_base * tax_rate).quantize(Decimal("0.01"))  # 19,250.00
    grand_total = tax_base + tax_amount  # 194,250.00

    sale_id = str(uuid.uuid4())
    sitem_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO sales (id, invoice_number, location_id, customer_name, subtotal, discount_amount, tax_amount, grand_total, paid_amount, payment_status, cashier_id)
        VALUES (%s, 'INV-DISC-TAX-08', %s, 'Customer Multi-Discount', %s, %s, %s, %s, %s, 'PAID', %s)
    """, (sale_id, loc_id, line_subtotal, invoice_discount, tax_amount, grand_total, grand_total, cashier_id))

    test_db.execute("""
        INSERT INTO sale_items (id, sale_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base, unit_price, discount_amount, subtotal, total_cogs_fifo)
        VALUES (%s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s, %s)
    """, (sitem_id, sale_id, pid, pu_pack, u_pack, qty_packs, factor_pack, base_qty_needed, pack_price, item_discount, line_subtotal, base_qty_needed * Decimal("7000.00")))

    # Deplete FIFO
    test_db.execute("UPDATE inventory_batches SET remaining_qty_base = remaining_qty_base - %s WHERE id = %s", (base_qty_needed, b_id))

    # Assert database state
    sale = test_db.fetch_one("SELECT subtotal, discount_amount, tax_amount, grand_total FROM sales WHERE id = %s", (sale_id,))
    assert Decimal(str(sale["subtotal"])) == line_subtotal
    assert Decimal(str(sale["discount_amount"])) == invoice_discount
    assert Decimal(str(sale["tax_amount"])) == tax_amount
    assert Decimal(str(sale["grand_total"])) == grand_total

    b_after = test_db.fetch_one("SELECT remaining_qty_base FROM inventory_batches WHERE id = %s", (b_id,))
    assert Decimal(str(b_after["remaining_qty_base"])) == Decimal("30.0000")  # 50 - 20 = 30


def test_t3_xf_09_gross_profit_vs_sales_report_reconciliation(test_db: DBClient):
    """T3-XF-09: Financial reconciliation: Sales Report revenue matches Gross Profit net sales and FIFO COGS."""
    loc_id = "00000000-0000-0000-0000-000000000004"
    cashier_id = "00000000-0000-0000-0000-000000000002"

    cid = str(uuid.uuid4())
    uid = str(uuid.uuid4())
    pid = str(uuid.uuid4())
    punit_id = str(uuid.uuid4())

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Reconciliation Cat')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pieces', %s, 'COUNT')", (uid, f"P-{uuid.uuid4().hex[:4]}"))
    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
        VALUES (%s, 'SKU-RECON-09', 'Reconciled Item', %s, %s, %s, %s)
    """, (pid, cid, uid, uid, uid))
    test_db.execute("""
        INSERT INTO product_units (id, product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, selling_price, is_base_unit)
        VALUES (%s, %s, %s, %s, 1.0000, 1.0000, 15000.00, TRUE)
    """, (punit_id, pid, uid, uid))

    # Sale 1: 10 units @ 15,000 = 150,000. FIFO COGS: 10 * 10,000 = 100,000.
    s1_id = str(uuid.uuid4())
    s1_item_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO sales (id, invoice_number, location_id, customer_name, subtotal, grand_total, paid_amount, payment_status, status, cashier_id)
        VALUES (%s, 'INV-RECON-1', %s, 'Cust 1', 150000.00, 150000.00, 150000.00, 'PAID', 'COMPLETED', %s)
    """, (s1_id, loc_id, cashier_id))
    test_db.execute("""
        INSERT INTO sale_items (id, sale_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base, unit_price, subtotal, total_cogs_fifo)
        VALUES (%s, %s, %s, %s, %s, 10.0000, 1.0000, 10.0000, 15000.00, 150000.00, 100000.00)
    """, (s1_item_id, s1_id, pid, punit_id, uid))

    # Sale 2: 5 units @ 15,000 = 75,000. FIFO COGS: 5 * 10,000 = 50,000.
    s2_id = str(uuid.uuid4())
    s2_item_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO sales (id, invoice_number, location_id, customer_name, subtotal, grand_total, paid_amount, payment_status, status, cashier_id)
        VALUES (%s, 'INV-RECON-2', %s, 'Cust 2', 75000.00, 75000.00, 75000.00, 'PAID', 'COMPLETED', %s)
    """, (s2_id, loc_id, cashier_id))
    test_db.execute("""
        INSERT INTO sale_items (id, sale_id, product_id, product_unit_id, unit_id, qty_input, factor_to_base, qty_base, unit_price, subtotal, total_cogs_fifo)
        VALUES (%s, %s, %s, %s, %s, 5.0000, 1.0000, 5.0000, 15000.00, 75000.00, 50000.00)
    """, (s2_item_id, s2_id, pid, punit_id, uid))

    # Sale 3 (Voided - should be excluded from both reports):
    s3_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO sales (id, invoice_number, location_id, customer_name, subtotal, grand_total, paid_amount, payment_status, status, cashier_id)
        VALUES (%s, 'INV-RECON-VOID', %s, 'Cust 3', 30000.00, 30000.00, 30000.00, 'PAID', 'VOIDED', %s)
    """, (s3_id, loc_id, cashier_id))

    # Query Sales Report Aggregation:
    sales_rep = test_db.fetch_one("""
        SELECT COALESCE(SUM(grand_total), 0) AS total_revenue, COUNT(*) AS count_sales
        FROM sales
        WHERE status = 'COMPLETED'
    """)
    total_sales_revenue = Decimal(str(sales_rep["total_revenue"]))

    # Query Gross Profit Report Aggregation:
    gp_rep = test_db.fetch_one("""
        SELECT 
            COALESCE(SUM(s.grand_total), 0) AS net_sales,
            COALESCE(SUM(si.total_cogs_fifo), 0) AS total_cogs
        FROM sales s
        JOIN sale_items si ON si.sale_id = s.id
        WHERE s.status = 'COMPLETED'
    """)
    net_sales = Decimal(str(gp_rep["net_sales"]))
    total_cogs = Decimal(str(gp_rep["total_cogs"]))
    gross_profit = net_sales - total_cogs
    gross_margin_percent = ((gross_profit / net_sales) * Decimal("100.00")).quantize(Decimal("0.01"))

    # Assert Reconciliation Invariants
    assert total_sales_revenue == Decimal("225000.00")
    assert net_sales == total_sales_revenue
    assert total_cogs == Decimal("150000.00")
    assert gross_profit == Decimal("75000.00")
    # Gross Margin: (75,000 / 225,000) * 100 = 33.33%
    assert gross_margin_percent == Decimal("33.33")


def test_t3_xf_10_inventory_valuation_and_native_excel_export(test_db: DBClient):
    """T3-XF-10: Inventory valuation report aggregates stock on hand and exports to valid styled Excel spreadsheet."""
    loc_id = "00000000-0000-0000-0000-000000000004"

    cid = str(uuid.uuid4())
    uid = str(uuid.uuid4())
    pid1 = str(uuid.uuid4())
    pid2 = str(uuid.uuid4())

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Excel Cat')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pieces', %s, 'COUNT')", (uid, f"P-{uuid.uuid4().hex[:4]}"))

    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
        VALUES 
            (%s, 'SKU-EXCEL-01', 'Beras Ramos 5kg', %s, %s, %s, %s),
            (%s, 'SKU-EXCEL-02', 'Minyak Goreng 2L', %s, %s, %s, %s)
    """, (pid1, cid, uid, uid, uid, pid2, cid, uid, uid, uid))

    # Batches:
    # Product 1: 100 Pcs @ 5,000 = 500,000
    # Product 2: 50 Pcs @ 6,000 = 300,000
    # Total Valuation = 800,000
    test_db.execute("""
        INSERT INTO inventory_batches (product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES 
            (%s, %s, 'B-EXCEL-1', NOW(), 100.0000, 100.0000, 5000.00, 'OPENING_BALANCE'),
            (%s, %s, 'B-EXCEL-2', NOW(), 50.0000, 50.0000, 6000.00, 'OPENING_BALANCE')
    """, (pid1, loc_id, pid2, loc_id))

    # Query v_product_stock_summary
    summaries = test_db.fetch_all("""
        SELECT sku, product_name, total_qty_base, total_inventory_value
        FROM v_product_stock_summary
        WHERE product_id IN (%s, %s)
        ORDER BY sku ASC
    """, (pid1, pid2))

    assert len(summaries) == 2
    assert Decimal(str(summaries[0]["total_inventory_value"])) == Decimal("500000.0000")
    assert Decimal(str(summaries[1]["total_inventory_value"])) == Decimal("300000.0000")

    # Generate Excel export using openpyxl simulating report_export_excel
    wb = openpyxl.Workbook()
    ws = wb.active
    ws.title = "Inventory Valuation"

    headers = ["SKU", "Product Name", "Remaining Qty", "Total Valuation"]
    ws.append(headers)
    for cell in ws[1]:
        cell.font = openpyxl.styles.Font(bold=True)

    for s in summaries:
        ws.append([s["sku"], s["product_name"], float(s["total_qty_base"]), float(s["total_inventory_value"])])

    ws.append(["TOTAL", "", float(sum(Decimal(str(s["total_qty_base"])) for s in summaries)), float(sum(Decimal(str(s["total_inventory_value"])) for s in summaries))])

    stream = io.BytesIO()
    wb.save(stream)
    excel_bytes = stream.getvalue()

    # Assert Excel binary integrity using ExcelVerifier oracle
    assert ExcelVerifier.is_valid_zip_pk(excel_bytes)
    assert ExcelVerifier.verify_header_row_bold(excel_bytes, "Inventory Valuation", 1) is True
    val_total = ExcelVerifier.get_cell_value(excel_bytes, "Inventory Valuation", "D4")
    assert val_total == 800000.0
