"""Tier 1 Feature Coverage Suite: Features 11 - 16 (Master Data & Chained DAG Unit Resolver).

Features covered:
- Feature 11: Category CRUD
- Feature 12: Unit of Measure (UoM) CRUD
- Feature 13: Storage Locations & Single Default POS
- Feature 14: Product CRUD with Min/Reorder Points
- Feature 15: Chained Unit Conversion DAG Resolver
- Feature 16: Product Units & Unique Barcodes
"""

import pytest
import psycopg2
from decimal import Decimal
import uuid

from helpers.db_client import DBClient
from helpers.unit_resolver_helper import UnitResolverHelper


# ==============================================================================
# FEATURE 11: CATEGORY CRUD
# ==============================================================================

def test_f11_01_category_create_success(test_db: DBClient):
    """F11: Create product category with name and description."""
    cat_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO categories (id, name, description, is_active)
        VALUES (%s, 'Makanan Ringan', 'Aneka snack dan biskuit', TRUE)
    """, (cat_id,))

    cat = test_db.fetch_one("SELECT name, description, is_active FROM categories WHERE id = %s", (cat_id,))
    assert cat["name"] == "Makanan Ringan"
    assert cat["description"] == "Aneka snack dan biskuit"
    assert cat["is_active"] is True


def test_f11_02_category_duplicate_name_rejected(test_db: DBClient):
    """F11: Duplicate category name is rejected by UNIQUE constraint."""
    test_db.execute("INSERT INTO categories (name) VALUES ('Minuman')")
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("INSERT INTO categories (name) VALUES ('Minuman')")


def test_f11_03_category_list_active_filter(test_db: DBClient):
    """F11: Filter categories by active status."""
    test_db.execute("INSERT INTO categories (name, is_active) VALUES ('Cat Active', TRUE), ('Cat Inactive', FALSE)")
    active = test_db.fetch_all("SELECT name FROM categories WHERE is_active = TRUE")
    names = {r["name"] for r in active}
    assert "Cat Active" in names
    assert "Cat Inactive" not in names


def test_f11_04_category_update_details(test_db: DBClient):
    """F11: Update category name and description."""
    cid = str(uuid.uuid4())
    test_db.execute("INSERT INTO categories (id, name, description) VALUES (%s, 'Sembako Old', 'Desc Old')", (cid,))
    test_db.execute("UPDATE categories SET name = 'Sembako New', description = 'Desc New' WHERE id = %s", (cid,))

    cat = test_db.fetch_one("SELECT name, description FROM categories WHERE id = %s", (cid,))
    assert cat["name"] == "Sembako New"
    assert cat["description"] == "Desc New"


def test_f11_05_category_soft_delete(test_db: DBClient):
    """F11: Soft delete by setting is_active = FALSE."""
    cid = str(uuid.uuid4())
    test_db.execute("INSERT INTO categories (id, name, is_active) VALUES (%s, 'To Deactivate', TRUE)", (cid,))
    test_db.execute("UPDATE categories SET is_active = FALSE WHERE id = %s", (cid,))

    cat = test_db.fetch_one("SELECT is_active FROM categories WHERE id = %s", (cid,))
    assert cat["is_active"] is False


# ==============================================================================
# FEATURE 12: UNIT OF MEASURE (UoM) CRUD
# ==============================================================================

def test_f12_01_unit_create_valid_types(test_db: DBClient):
    """F12: Create units with allowed measurement_type values."""
    valid_types = [
        ("Kilogram", "Kg", "WEIGHT"),
        ("Liter", "L", "VOLUME"),
        ("Pieces", "Pcs", "COUNT"),
        ("Meter", "m", "LENGTH"),
        ("Karton", "Ktn", "PACKAGING"),
    ]
    for name, sym, m_type in valid_types:
        test_db.execute("""
            INSERT INTO units (name, symbol, measurement_type)
            VALUES (%s, %s, %s)
        """, (name, sym, m_type))
        u = test_db.fetch_one("SELECT measurement_type FROM units WHERE symbol = %s", (sym,))
        assert u["measurement_type"] == m_type


def test_f12_02_unit_invalid_type_rejected(test_db: DBClient):
    """F12: Reject measurement_type outside the defined check constraint."""
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO units (name, symbol, measurement_type)
            VALUES ('Invalid Unit', 'Inv', 'INVALID_TYPE')
        """)


def test_f12_03_unit_duplicate_symbol_rejected(test_db: DBClient):
    """F12: Duplicate unit symbol rejected by UNIQUE constraint."""
    test_db.execute("INSERT INTO units (name, symbol, measurement_type) VALUES ('Unit One', 'U1', 'COUNT')")
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("INSERT INTO units (name, symbol, measurement_type) VALUES ('Unit Another', 'U1', 'COUNT')")


def test_f12_04_unit_update_symbol(test_db: DBClient):
    """F12: Update unit name and symbol."""
    uid = str(uuid.uuid4())
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Gram Old', 'gr', 'WEIGHT')", (uid,))
    test_db.execute("UPDATE units SET symbol = 'g' WHERE id = %s", (uid,))
    u = test_db.fetch_one("SELECT symbol FROM units WHERE id = %s", (uid,))
    assert u["symbol"] == "g"


def test_f12_05_unit_deactivate(test_db: DBClient):
    """F12: Toggle unit active status."""
    uid = str(uuid.uuid4())
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type, is_active) VALUES (%s, 'Bungkus', 'Bks', 'PACKAGING', TRUE)", (uid,))
    test_db.execute("UPDATE units SET is_active = FALSE WHERE id = %s", (uid,))
    u = test_db.fetch_one("SELECT is_active FROM units WHERE id = %s", (uid,))
    assert u["is_active"] is False


# ==============================================================================
# FEATURE 13: STORAGE LOCATIONS & SINGLE DEFAULT POS
# ==============================================================================

def test_f13_01_create_secondary_location(test_db: DBClient):
    """F13: Create secondary warehouse location with is_default_pos = FALSE."""
    lid = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO storage_locations (id, name, location, description, is_default_pos)
        VALUES (%s, 'Gudang Cadangan', 'Gudang Belakang', 'Penyimpanan stok cadangan', FALSE)
    """, (lid,))
    loc = test_db.fetch_one("SELECT name, is_default_pos FROM storage_locations WHERE id = %s", (lid,))
    assert loc["name"] == "Gudang Cadangan"
    assert loc["is_default_pos"] is False


def test_f13_02_enforce_single_default_pos_location(test_db: DBClient):
    """F13: Attempting to insert a 2nd default POS location fails unique partial index."""
    # Toko Utama already has is_default_pos = TRUE from seeds
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO storage_locations (name, location, is_default_pos)
            VALUES ('Toko Kedua Default', 'Lantai 2', TRUE)
        """)


def test_f13_03_switch_default_pos_location(test_db: DBClient):
    """F13: Cleanly transfer default POS flag from one location to another."""
    new_loc_id = str(uuid.uuid4())
    test_db.execute("""
        INSERT INTO storage_locations (id, name, location, is_default_pos)
        VALUES (%s, 'Toko Baru', 'Mall Cabang', FALSE)
    """, (new_loc_id,))

    # Atomic transaction: demote existing default POS, promote new
    with test_db.transaction() as cur:
        cur.execute("UPDATE storage_locations SET is_default_pos = FALSE WHERE is_default_pos = TRUE")
        cur.execute("UPDATE storage_locations SET is_default_pos = TRUE WHERE id = %s", (new_loc_id,))

    assert test_db.count("storage_locations", "is_default_pos = TRUE") == 1
    new_def = test_db.fetch_one("SELECT name FROM storage_locations WHERE is_default_pos = TRUE")
    assert new_def["name"] == "Toko Baru"


def test_f13_04_update_location_metadata(test_db: DBClient):
    """F13: Update location description and address."""
    lid = str(uuid.uuid4())
    test_db.execute("INSERT INTO storage_locations (id, name, location, description) VALUES (%s, 'Gudang Timur', 'Blok A', 'Old')", (lid,))
    test_db.execute("UPDATE storage_locations SET description = 'Renovated Blok A' WHERE id = %s", (lid,))
    loc = test_db.fetch_one("SELECT description FROM storage_locations WHERE id = %s", (lid,))
    assert loc["description"] == "Renovated Blok A"


def test_f13_05_prevent_deleting_location_with_batches(test_db: DBClient):
    """F13: Storage location deletion restricted when referenced by inventory_batches."""
    lid = str(uuid.uuid4())
    test_db.execute("INSERT INTO storage_locations (id, name, location) VALUES (%s, 'Gudang Locked', 'Rak 1')", (lid,))

    cid = str(uuid.uuid4())
    uid = str(uuid.uuid4())
    pid = str(uuid.uuid4())
    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Cat F13')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'U13', 'U13', 'COUNT')", (uid,))
    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
        VALUES (%s, 'SKU-F13', 'Prod F13', %s, %s, %s, %s)
    """, (pid, cid, uid, uid, uid))

    test_db.execute("""
        INSERT INTO inventory_batches (product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, source_type)
        VALUES (%s, %s, 'BATCH-LOC-DEL', 10, 10, 'OPENING_BALANCE')
    """, (pid, lid))

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("DELETE FROM storage_locations WHERE id = %s", (lid,))


# ==============================================================================
# FEATURE 14: PRODUCT CRUD WITH MIN/REORDER POINTS
# ==============================================================================

def test_f14_01_product_create_with_thresholds(test_db: DBClient):
    """F14: Create master product with min_stock and reorder_point."""
    cid = str(uuid.uuid4())
    uid = str(uuid.uuid4())
    pid = str(uuid.uuid4())

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Minuman')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Botol', 'Btl', 'COUNT')", (uid,))

    test_db.execute("""
        INSERT INTO products (
            id, sku, name, description, category_id, base_unit_id,
            min_stock_qty, min_stock_unit_id, reorder_point_qty, reorder_point_unit_id
        ) VALUES (
            %s, 'BEV-KOP-001', 'Kopi Susu Gula Aren', 'Kopi botol 250ml',
            %s, %s, 15.0000, %s, 30.0000, %s
        )
    """, (pid, cid, uid, uid, uid))

    p = test_db.fetch_one("SELECT sku, name, min_stock_qty, reorder_point_qty FROM products WHERE id = %s", (pid,))
    assert p["sku"] == "BEV-KOP-001"
    assert Decimal(str(p["min_stock_qty"])) == Decimal("15.0000")
    assert Decimal(str(p["reorder_point_qty"])) == Decimal("30.0000")


def test_f14_02_product_duplicate_sku_rejected(test_db: DBClient):
    """F14: Duplicate SKU is rejected by products_sku_key UNIQUE constraint."""
    cid = str(uuid.uuid4())
    uid = str(uuid.uuid4())
    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Cat F14-2')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Unit F14-2', 'U142', 'COUNT')", (uid,))

    test_db.execute("""
        INSERT INTO products (sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
        VALUES ('SKU-UNIQUE-TEST', 'Product 1', %s, %s, %s, %s)
    """, (cid, uid, uid, uid))

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO products (sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
            VALUES ('SKU-UNIQUE-TEST', 'Product 2', %s, %s, %s, %s)
        """, (cid, uid, uid, uid))


def test_f14_03_product_negative_stock_threshold_rejected(test_db: DBClient):
    """F14: Negative min_stock_qty or reorder_point_qty rejected by CHECK constraint."""
    cid = str(uuid.uuid4())
    uid = str(uuid.uuid4())
    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Cat F14-3')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Unit F14-3', 'U143', 'COUNT')", (uid,))

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO products (sku, name, category_id, base_unit_id, min_stock_qty, min_stock_unit_id, reorder_point_unit_id)
            VALUES ('SKU-NEG', 'Negative Prod', %s, %s, -5.0000, %s, %s)
        """, (cid, uid, uid, uid))


def test_f14_04_product_update_details(test_db: DBClient):
    """F14: Update product name and description."""
    cid = str(uuid.uuid4())
    uid = str(uuid.uuid4())
    pid = str(uuid.uuid4())
    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Cat F14-4')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Unit F14-4', 'U144', 'COUNT')", (uid,))

    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
        VALUES (%s, 'SKU-UPDATE', 'Original Name', %s, %s, %s, %s)
    """, (pid, cid, uid, uid, uid))

    test_db.execute("UPDATE products SET name = 'Updated Name' WHERE id = %s", (pid,))
    p = test_db.fetch_one("SELECT name FROM products WHERE id = %s", (pid,))
    assert p["name"] == "Updated Name"


def test_f14_05_product_deactivate(test_db: DBClient):
    """F14: Toggle product active status."""
    cid = str(uuid.uuid4())
    uid = str(uuid.uuid4())
    pid = str(uuid.uuid4())
    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Cat F14-5')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Unit F14-5', 'U145', 'COUNT')", (uid,))

    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
        VALUES (%s, 'SKU-DEACT', 'Product Active', %s, %s, %s, %s)
    """, (pid, cid, uid, uid, uid))

    test_db.execute("UPDATE products SET is_active = FALSE WHERE id = %s", (pid,))
    p = test_db.fetch_one("SELECT is_active FROM products WHERE id = %s", (pid,))
    assert p["is_active"] is False


# ==============================================================================
# FEATURE 15: CHAINED UNIT CONVERSION DAG RESOLVER
# ==============================================================================

def test_f15_01_chained_dag_traversal_multi_tier():
    """F15: 3-tier chain: Pcs (base) <- Pack (10 Pcs) <- Dus (12 Pack = 120 Pcs)."""
    pcs = "pcs_id"
    pack = "pack_id"
    dus = "dus_id"

    resolver = UnitResolverHelper(base_unit_id=pcs)
    # Base unit: 1 Pcs = 1 Pcs
    resolver.add_conversion(from_unit_id=pcs, to_unit_id=pcs, conversion_factor=Decimal("1"), is_base_unit=True)
    # Pack: 1 Pack = 10 Pcs
    resolver.add_conversion(from_unit_id=pack, to_unit_id=pcs, conversion_factor=Decimal("10"))
    # Dus: 1 Dus = 12 Pack
    resolver.add_conversion(from_unit_id=dus, to_unit_id=pack, conversion_factor=Decimal("12"))

    factors = resolver.resolve_all()
    assert factors[pcs] == Decimal("1.0000")
    assert factors[pack] == Decimal("10.0000")
    assert factors[dus] == Decimal("120.0000")


def test_f15_02_chained_dag_cycle_2_node_detected():
    """F15: Detects 2-node circular loop: A -> B -> A."""
    base = "base_id"
    u_a = "unit_a"
    u_b = "unit_b"

    resolver = UnitResolverHelper(base_unit_id=base)
    resolver.add_conversion(base, base, Decimal("1"), is_base_unit=True)
    resolver.add_conversion(u_a, u_b, Decimal("2"))
    resolver.add_conversion(u_b, u_a, Decimal("2"))

    with pytest.raises(ValueError, match="Circular unit conversion loop"):
        resolver.resolve_all()


def test_f15_03_chained_dag_cycle_3_node_detected():
    """F15: Detects 3-node loop: Box -> Pack -> Carton -> Box."""
    base = "pcs"
    box = "box"
    pack = "pack"
    carton = "carton"

    resolver = UnitResolverHelper(base_unit_id=base)
    resolver.add_conversion(base, base, Decimal("1"), is_base_unit=True)
    resolver.add_conversion(box, pack, Decimal("5"))
    resolver.add_conversion(pack, carton, Decimal("2"))
    resolver.add_conversion(carton, box, Decimal("4"))

    with pytest.raises(ValueError, match="Circular unit conversion loop"):
        resolver.resolve_all()


def test_f15_04_chained_dag_disconnected_rejected():
    """F15: Detects disconnected unit not leading to base unit."""
    base = "pcs"
    meter = "meter"
    roll = "roll"

    resolver = UnitResolverHelper(base_unit_id=base)
    resolver.add_conversion(base, base, Decimal("1"), is_base_unit=True)
    # roll -> meter, but meter is not connected to pcs!
    resolver.add_conversion(roll, meter, Decimal("50"))

    with pytest.raises(ValueError, match="disconnected"):
        resolver.resolve_all()


def test_f15_05_negative_or_zero_conversion_factor_rejected():
    """F15: Rejects zero or negative conversion factors."""
    resolver = UnitResolverHelper(base_unit_id="base")
    with pytest.raises(ValueError, match="Conversion factor must be positive"):
        resolver.add_conversion("u1", "base", Decimal("0"))

    with pytest.raises(ValueError, match="Conversion factor must be positive"):
        resolver.add_conversion("u2", "base", Decimal("-1.5"))


# ==============================================================================
# FEATURE 16: PRODUCT UNITS & UNIQUE BARCODES
# ==============================================================================

def test_f16_01_base_unit_row_structure(test_db: DBClient):
    """F16: Base unit row requires factor_to_base = 1, conversion_factor = 1, is_base_unit = TRUE."""
    cid = str(uuid.uuid4())
    uid = str(uuid.uuid4())
    pid = str(uuid.uuid4())
    puid = str(uuid.uuid4())

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Cat F16-1')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pcs', 'Pcs', 'COUNT')", (uid,))
    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
        VALUES (%s, 'SKU-F16-1', 'Product Base Unit', %s, %s, %s, %s)
    """, (pid, cid, uid, uid, uid))

    test_db.execute("""
        INSERT INTO product_units (
            id, product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base,
            barcode, selling_price, is_base_unit
        ) VALUES (
            %s, %s, %s, %s, 1.0000, 1.0000,
            '89900001', 5000.00, TRUE
        )
    """, (puid, pid, uid, uid))

    pu = test_db.fetch_one("SELECT is_base_unit, factor_to_base, barcode, selling_price FROM product_units WHERE id = %s", (puid,))
    assert pu["is_base_unit"] is True
    assert Decimal(str(pu["factor_to_base"])) == Decimal("1.0000")
    assert pu["barcode"] == "89900001"
    assert Decimal(str(pu["selling_price"])) == Decimal("5000.00")


def test_f16_02_unique_barcode_constraint(test_db: DBClient):
    """F16: Duplicate barcode across different products is rejected by unique index."""
    cid = str(uuid.uuid4())
    uid = str(uuid.uuid4())
    pid1 = str(uuid.uuid4())
    pid2 = str(uuid.uuid4())

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Cat F16-2')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Unit F16-2', 'U162', 'COUNT')", (uid,))

    for pid, sku in [(pid1, "SKU-BAR-1"), (pid2, "SKU-BAR-2")]:
        test_db.execute("""
            INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
            VALUES (%s, %s, 'Prod', %s, %s, %s, %s)
        """, (pid, sku, cid, uid, uid, uid))

    test_db.execute("""
        INSERT INTO product_units (product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, barcode, is_base_unit)
        VALUES (%s, %s, %s, 1, 1, '8999999999', TRUE)
    """, (pid1, uid, uid))

    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO product_units (product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, barcode, is_base_unit)
            VALUES (%s, %s, %s, 1, 1, '8999999999', TRUE)
        """, (pid2, uid, uid))


def test_f16_03_enforce_single_base_unit_per_product(test_db: DBClient):
    """F16: Enforce only one row with is_base_unit = TRUE per product."""
    cid = str(uuid.uuid4())
    uid1 = str(uuid.uuid4())
    uid2 = str(uuid.uuid4())
    pid = str(uuid.uuid4())

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Cat F16-3')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'U1', 'U1', 'COUNT')", (uid1,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'U2', 'U2', 'COUNT')", (uid2,))

    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
        VALUES (%s, 'SKU-F16-3', 'Single Base Unit Test', %s, %s, %s, %s)
    """, (pid, cid, uid1, uid1, uid1))

    # Base unit 1
    test_db.execute("""
        INSERT INTO product_units (product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, is_base_unit)
        VALUES (%s, %s, %s, 1, 1, TRUE)
    """, (pid, uid1, uid1))

    # Attempt second base unit for same product
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO product_units (product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, is_base_unit)
            VALUES (%s, %s, %s, 1, 1, TRUE)
        """, (pid, uid2, uid2))


def test_f16_04_multi_unit_barcodes_and_selling_prices(test_db: DBClient):
    """F16: Product with Pcs, Pack (10 Pcs), Dus (12 Pack = 120 Pcs) each has unique barcode and price."""
    cid = str(uuid.uuid4())
    u_pcs = str(uuid.uuid4())
    u_pack = str(uuid.uuid4())
    u_dus = str(uuid.uuid4())
    pid = str(uuid.uuid4())

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Cat F16-4')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pieces', 'Pcs', 'COUNT')", (u_pcs,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pack', 'Pack', 'PACKAGING')", (u_pack,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Dus', 'Dus', 'PACKAGING')", (u_dus,))

    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
        VALUES (%s, 'SKU-INDOMIE', 'Indomie Goreng', %s, %s, %s, %s)
    """, (pid, cid, u_pcs, u_pcs, u_pcs))

    # Unit 1: Pcs (Base)
    test_db.execute("""
        INSERT INTO product_units (product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, barcode, selling_price, is_base_unit)
        VALUES (%s, %s, %s, 1, 1, '8991001', 3500.00, TRUE)
    """, (pid, u_pcs, u_pcs))

    # Unit 2: Pack (10 Pcs)
    test_db.execute("""
        INSERT INTO product_units (product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, barcode, selling_price, is_base_unit)
        VALUES (%s, %s, %s, 10, 10, '8991010', 33000.00, FALSE)
    """, (pid, u_pack, u_pcs))

    # Unit 3: Dus (12 Pack = 120 Pcs)
    test_db.execute("""
        INSERT INTO product_units (product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, barcode, selling_price, is_base_unit)
        VALUES (%s, %s, %s, 12, 120, '8991120', 380000.00, FALSE)
    """, (pid, u_dus, u_pack))

    rows = test_db.fetch_all("SELECT barcode, factor_to_base, selling_price FROM product_units WHERE product_id = %s ORDER BY factor_to_base ASC", (pid,))
    assert len(rows) == 3
    assert rows[0]["barcode"] == "8991001" and Decimal(str(rows[0]["selling_price"])) == Decimal("3500.00")
    assert rows[1]["barcode"] == "8991010" and Decimal(str(rows[1]["selling_price"])) == Decimal("33000.00")
    assert rows[2]["barcode"] == "8991120" and Decimal(str(rows[2]["selling_price"])) == Decimal("380000.00")


def test_f16_05_barcode_lookup_returns_specific_unit(test_db: DBClient):
    """F16: Barcode scan query retrieves exact unit row and conversion factor."""
    cid = str(uuid.uuid4())
    u_pcs = str(uuid.uuid4())
    u_pack = str(uuid.uuid4())
    pid = str(uuid.uuid4())

    test_db.execute("INSERT INTO categories (id, name) VALUES (%s, 'Cat F16-5')", (cid,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pcs', 'Pcs', 'COUNT')", (u_pcs,))
    test_db.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, 'Pack', 'Pack', 'PACKAGING')", (u_pack,))

    test_db.execute("""
        INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
        VALUES (%s, 'SKU-SCAN-TEST', 'Scan Product', %s, %s, %s, %s)
    """, (pid, cid, u_pcs, u_pcs, u_pcs))

    test_db.execute("""
        INSERT INTO product_units (product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, barcode, selling_price, is_base_unit)
        VALUES (%s, %s, %s, 1, 1, '11111111', 1000.00, TRUE)
    """, (pid, u_pcs, u_pcs))

    test_db.execute("""
        INSERT INTO product_units (product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, barcode, selling_price, is_base_unit)
        VALUES (%s, %s, %s, 10, 10, '22222222', 9500.00, FALSE)
    """, (pid, u_pack, u_pcs))

    # Scan pack barcode
    res = test_db.fetch_one("""
        SELECT p.name AS product_name, pu.factor_to_base, pu.selling_price, u.symbol AS unit_symbol
        FROM product_units pu
        JOIN products p ON p.id = pu.product_id
        JOIN units u ON u.id = pu.from_unit_id
        WHERE pu.barcode = '22222222'
    """)
    assert res["product_name"] == "Scan Product"
    assert Decimal(str(res["factor_to_base"])) == Decimal("10.0000")
    assert Decimal(str(res["selling_price"])) == Decimal("9500.00")
    assert res["unit_symbol"] == "Pack"
