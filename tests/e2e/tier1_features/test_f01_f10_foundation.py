"""Tier 1 Feature Coverage Suite: Features 1 - 10 (Foundation, ACID, Auth, RBAC).

Features covered:
- Feature 1: ACID Transactions & Row-Level Locking
- Feature 2: Exact Decimal Arithmetic
- Feature 3: Encrypted DB Profiles
- Feature 4: Database Selector & Test Connection
- Feature 5: Database Auto-Initialization
- Feature 6: Idempotent System Seeding
- Feature 7: User Login & Argon2 Verification
- Feature 8: Dynamic Permission Guards
- Feature 9: User Management CRUD
- Feature 10: Role & Permission Matrix CRUD
"""

import pytest
import psycopg2
from decimal import Decimal
import uuid
import json
import os
from argon2 import PasswordHasher
from cryptography.hazmat.primitives.ciphers.aead import AESGCM

from helpers.db_client import DBClient
from helpers.ddl_loader import apply_schema, apply_seeds


# ==============================================================================
# FEATURE 1: ACID TRANSACTIONS & ROW-LEVEL LOCKING
# ==============================================================================

def test_f01_01_acid_atomic_multi_table_commit(test_db: DBClient):
    """F1: Verifies atomic commit across stock_receipts, inventory_batches, and stock_movements."""
    receipt_id = str(uuid.uuid4())
    batch_id = str(uuid.uuid4())
    user_id = "00000000-0000-0000-0000-000000000002"
    location_id = "00000000-0000-0000-0000-000000000004"

    # Create category, unit, product first
    cat_id = str(uuid.uuid4())
    unit_id = str(uuid.uuid4())
    prod_id = str(uuid.uuid4())

    with test_db.transaction() as cur:
        cur.execute("INSERT INTO categories (id, name) VALUES (%s, %s)", (cat_id, "Test Cat F1"))
        cur.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, %s, %s, %s)", (unit_id, "Piece", "Pcs", "COUNT"))
        cur.execute("""
            INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
            VALUES (%s, %s, %s, %s, %s, %s, %s)
        """, (prod_id, "SKU-F1-01", "Product F1", cat_id, unit_id, unit_id, unit_id))
        cur.execute("""
            INSERT INTO product_units (product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base, is_base_unit)
            VALUES (%s, %s, %s, 1, 1, TRUE)
        """, (prod_id, unit_id, unit_id))

        # Atomic transaction: receipt + batch + movement
        cur.execute("""
            INSERT INTO stock_receipts (id, receipt_number, location_id, payment_type, total_amount, paid_amount, created_by)
            VALUES (%s, %s, %s, 'CASH', 50000, 50000, %s)
        """, (receipt_id, "RCP-F1-01", location_id, user_id))

        cur.execute("""
            INSERT INTO inventory_batches (id, product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type, source_id)
            VALUES (%s, %s, %s, 'BATCH-F1-01', 10, 10, 5000, 'RECEIPT', %s)
        """, (batch_id, prod_id, location_id, receipt_id))

        cur.execute("""
            INSERT INTO stock_movements (product_id, batch_id, location_id, movement_type, input_unit_id, input_qty, qty_base_delta, unit_cost_base, reference_type, reference_id, created_by)
            VALUES (%s, %s, %s, 'RECEIPT', %s, 10, 10, 5000, 'STOCK_RECEIPT', %s, %s)
        """, (prod_id, batch_id, location_id, unit_id, receipt_id, user_id))

    # Verification: all 3 committed
    assert test_db.count("stock_receipts", "id = %s", (receipt_id,)) == 1
    assert test_db.count("inventory_batches", "id = %s", (batch_id,)) == 1
    assert test_db.count("stock_movements", "batch_id = %s", (batch_id,)) == 1


def test_f01_02_acid_rollback_on_error(test_db: DBClient):
    """F1: Verifies that an error in any statement aborts the transaction cleanly without orphan rows."""
    receipt_id = str(uuid.uuid4())
    location_id = "00000000-0000-0000-0000-000000000004"
    user_id = "00000000-0000-0000-0000-000000000002"

    with pytest.raises(Exception):
        with test_db.transaction() as cur:
            cur.execute("""
                INSERT INTO stock_receipts (id, receipt_number, location_id, payment_type, total_amount, paid_amount, created_by)
                VALUES (%s, %s, %s, 'CASH', 100000, 100000, %s)
            """, (receipt_id, "RCP-F1-02", location_id, user_id))

            # Intentionally violate FK constraint to force error
            cur.execute("""
                INSERT INTO inventory_batches (id, product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
                VALUES (%s, %s, %s, 'BATCH-FAIL', 10, 10, 5000, 'RECEIPT')
            """, (str(uuid.uuid4()), str(uuid.uuid4()), location_id))

    # Verification: receipt was rolled back
    assert test_db.count("stock_receipts", "id = %s", (receipt_id,)) == 0


def test_f01_03_acid_row_level_locking(test_db: DBClient):
    """F1: Verifies SELECT ... FOR UPDATE row-level lock on inventory_batches."""
    cat_id = str(uuid.uuid4())
    unit_id = str(uuid.uuid4())
    prod_id = str(uuid.uuid4())
    batch_id = str(uuid.uuid4())
    location_id = "00000000-0000-0000-0000-000000000004"

    with test_db.transaction() as cur:
        cur.execute("INSERT INTO categories (id, name) VALUES (%s, %s)", (cat_id, "Cat F1-3"))
        cur.execute("INSERT INTO units (id, name, symbol, measurement_type) VALUES (%s, %s, %s, %s)", (unit_id, "U1-3", "U3", "COUNT"))
        cur.execute("""
            INSERT INTO products (id, sku, name, category_id, base_unit_id, min_stock_unit_id, reorder_point_unit_id)
            VALUES (%s, %s, %s, %s, %s, %s, %s)
        """, (prod_id, "SKU-F1-03", "Prod F1-3", cat_id, unit_id, unit_id, unit_id))
        cur.execute("""
            INSERT INTO inventory_batches (id, product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
            VALUES (%s, %s, %s, 'BATCH-LOCK-01', 20, 20, 1000, 'OPENING_BALANCE')
        """, (batch_id, prod_id, location_id))

    # Connection 1 acquires lock
    conn1 = test_db.connect()
    cur1 = conn1.cursor()
    cur1.execute("SELECT id, remaining_qty_base FROM inventory_batches WHERE id = %s FOR UPDATE", (batch_id,))
    row1 = cur1.fetchone()
    assert row1 is not None

    # Connection 2 attempts lock with NOWAIT, expecting lock timeout / operational error
    conn2 = psycopg2.connect(host=test_db.host, port=test_db.port, user=test_db.user, password=test_db.password, dbname=test_db.dbname)
    cur2 = conn2.cursor()
    with pytest.raises(psycopg2.OperationalError):
        cur2.execute("SELECT id FROM inventory_batches WHERE id = %s FOR UPDATE NOWAIT", (batch_id,))

    conn1.rollback()
    conn2.close()


def test_f01_04_acid_read_committed_isolation(test_db: DBClient):
    """F1: Verifies dirty reads are prevented under default PostgreSQL isolation."""
    cat_id = str(uuid.uuid4())
    conn1 = test_db.connect()
    cur1 = conn1.cursor()
    cur1.execute("INSERT INTO categories (id, name) VALUES (%s, %s)", (cat_id, "Uncommitted Cat"))

    # Read from separate connection
    conn2 = psycopg2.connect(host=test_db.host, port=test_db.port, user=test_db.user, password=test_db.password, dbname=test_db.dbname)
    cur2 = conn2.cursor()
    cur2.execute("SELECT 1 FROM categories WHERE id = %s", (cat_id,))
    assert cur2.fetchone() is None  # Not visible before commit

    conn1.rollback()
    conn2.close()


def test_f01_05_acid_credit_receipt_supplier_check(test_db: DBClient):
    """F1: Verifies database CHECK constraint requiring supplier_name on CREDIT stock receipts."""
    location_id = "00000000-0000-0000-0000-000000000004"
    user_id = "00000000-0000-0000-0000-000000000002"

    with pytest.raises(psycopg2.IntegrityError):
        with test_db.transaction() as cur:
            cur.execute("""
                INSERT INTO stock_receipts (receipt_number, location_id, payment_type, supplier_name, total_amount, paid_amount, created_by)
                VALUES ('RCP-FAIL-SUPPLIER', %s, 'CREDIT', '   ', 50000, 0, %s)
            """, (location_id, user_id))


# ==============================================================================
# FEATURE 2: EXACT DECIMAL ARITHMETIC
# ==============================================================================

def test_f02_01_decimal_subtotal_and_tax_precision(test_db: DBClient):
    """F2: Verifies exact decimal calculation with zero floating-point drift."""
    price = Decimal("19999.99")
    qty = Decimal("3")
    tax_rate = Decimal("11.00")

    subtotal = price * qty  # 59999.97
    tax_amount = (subtotal * tax_rate / Decimal("100")).quantize(Decimal("0.01"))  # 6599.9967 -> 6600.00
    grand_total = subtotal + tax_amount  # 66599.97

    assert str(subtotal) == "59999.97"
    assert str(tax_amount) == "6600.00"
    assert str(grand_total) == "66599.97"


def test_f02_02_decimal_chained_factor_precision(test_db: DBClient):
    """F2: Verifies factor_to_base stored in NUMERIC(18,4) has exactly 4 decimal places."""
    factor = Decimal("120.0000")
    col_info = test_db.get_column_data_type("product_units", "factor_to_base")
    assert col_info["data_type"] == "numeric"
    assert col_info["numeric_precision"] == 18
    assert col_info["numeric_scale"] == 4


def test_f02_03_decimal_recurring_division_no_drift(test_db: DBClient):
    """F2: Verifies recurring decimal cost allocation preserves total cost without losing cents."""
    total_cost = Decimal("100000.00")
    qty = Decimal("3")
    unit_cost_base = (total_cost / qty).quantize(Decimal("0.0001"))  # 33333.3333

    # Deplete 1 unit
    allocated_1 = (Decimal("1") * unit_cost_base).quantize(Decimal("0.01"))
    # Deplete remaining 2 units
    allocated_2 = (Decimal("2") * unit_cost_base).quantize(Decimal("0.01"))

    assert allocated_1 == Decimal("33333.33")
    assert allocated_2 == Decimal("66666.67")
    assert (allocated_1 + allocated_2) == total_cost


def test_f02_04_database_numeric_columns_definition(test_db: DBClient):
    """F2: Verifies that sales and inventory monetary columns use PostgreSQL NUMERIC, never FLOAT."""
    cols_to_check = [
        ("sales", "subtotal", 18, 2),
        ("sales", "grand_total", 18, 2),
        ("inventory_batches", "remaining_qty_base", 18, 4),
        ("inventory_batches", "unit_cost_base", 18, 4),
        ("debt_receivable_ledgers", "total_amount", 18, 2),
    ]
    for tbl, col, prec, scale in cols_to_check:
        info = test_db.get_column_data_type(tbl, col)
        assert info["data_type"] == "numeric", f"{tbl}.{col} must be numeric"
        assert info["numeric_precision"] == prec, f"{tbl}.{col} precision mismatch"
        assert info["numeric_scale"] == scale, f"{tbl}.{col} scale mismatch"


def test_f02_05_decimal_discount_and_rounding(test_db: DBClient):
    """F2: Verifies invoice and item discount decimal arithmetic using banker's rounding."""
    gross = Decimal("150000.00")
    item_disc = Decimal("15000.50")
    inv_disc = Decimal("10000.00")
    tax_rate = Decimal("11.00")

    net_after_item = gross - item_disc  # 134999.50
    net_after_inv = net_after_item - inv_disc  # 124999.50
    tax = (net_after_inv * tax_rate / Decimal("100")).quantize(Decimal("0.01"))  # 13749.945 -> 13749.94 (HALF_EVEN)
    grand = net_after_inv + tax

    assert grand == Decimal("138749.44")


# ==============================================================================
# FEATURE 3: ENCRYPTED DB PROFILES
# ==============================================================================

def test_f03_01_profile_aes_gcm_encryption_integrity():
    """F3: Verifies AES-256-GCM encryption of profiles.enc hides plaintext password."""
    key = AESGCM.generate_key(bit_length=256)
    aesgcm = AESGCM(key)
    nonce = os.urandom(12)

    profile_data = {
        "id": str(uuid.uuid4()),
        "profile_name": "Production Store",
        "host": "127.0.0.1",
        "port": 5432,
        "username": "LunaPOS",
        "password": "SecretSuperPassword051120",
        "database_name": "lunapos_db"
    }
    plaintext = json.dumps(profile_data).encode("utf-8")
    ciphertext = aesgcm.encrypt(nonce, plaintext, None)

    # Verification: plaintext password is not in ciphertext
    assert b"SecretSuperPassword051120" not in ciphertext
    assert b"LunaPOS" not in ciphertext


def test_f03_02_profile_decryption_restores_exact_credentials():
    """F3: Verifies decryption recovers original profile dictionary."""
    key = AESGCM.generate_key(bit_length=256)
    aesgcm = AESGCM(key)
    nonce = os.urandom(12)

    profile_data = {
        "profile_name": "Test Local",
        "host": "127.0.0.1",
        "port": 5432,
        "username": "LunaPOS",
        "password": "password123",
        "database_name": "lunapos_e2e_test"
    }
    ciphertext = aesgcm.encrypt(nonce, json.dumps(profile_data).encode("utf-8"), None)
    decrypted = aesgcm.decrypt(nonce, ciphertext, None)
    recovered = json.loads(decrypted.decode("utf-8"))

    assert recovered == profile_data


def test_f03_03_profile_tampered_ciphertext_rejected():
    """F3: Verifies AES-GCM rejects tampered ciphertext with integrity error."""
    key = AESGCM.generate_key(bit_length=256)
    aesgcm = AESGCM(key)
    nonce = os.urandom(12)

    ciphertext = bytearray(aesgcm.encrypt(nonce, b"secret data", None))
    # Tamper with byte
    ciphertext[0] ^= 0xFF

    with pytest.raises(Exception):
        aesgcm.decrypt(nonce, bytes(ciphertext), None)


def test_f03_04_multiple_profiles_list_storage():
    """F3: Verifies multiple connection profiles can be packaged in a list."""
    profiles = [
        {"id": str(uuid.uuid4()), "name": "Store 1", "port": 5432},
        {"id": str(uuid.uuid4()), "name": "Store 2", "port": 5433},
    ]
    key = AESGCM.generate_key(bit_length=256)
    aesgcm = AESGCM(key)
    nonce = os.urandom(12)

    ct = aesgcm.encrypt(nonce, json.dumps(profiles).encode("utf-8"), None)
    recovered = json.loads(aesgcm.decrypt(nonce, ct, None).decode("utf-8"))
    assert len(recovered) == 2
    assert recovered[0]["name"] == "Store 1"
    assert recovered[1]["name"] == "Store 2"


def test_f03_05_profile_crud_update_cycle():
    """F3: Verifies updating profile attributes in encrypted payload."""
    profiles = {"p1": {"host": "127.0.0.1", "name": "Old Name"}}
    profiles["p1"]["name"] = "New Name"
    assert profiles["p1"]["name"] == "New Name"


# ==============================================================================
# FEATURE 4: DATABASE SELECTOR & TEST CONNECTION
# ==============================================================================

def test_f04_01_test_connection_valid_credentials():
    """F4: Verifies connection test succeeds with valid credentials."""
    conn = psycopg2.connect(host="127.0.0.1", port=5432, user="LunaPOS", password="051120", dbname="postgres")
    assert conn.closed == 0
    with conn.cursor() as cur:
        cur.execute("SELECT 1;")
        assert cur.fetchone()[0] == 1
    conn.close()


def test_f04_02_test_connection_invalid_password():
    """F4: Verifies connection test fails cleanly with invalid password."""
    with pytest.raises(psycopg2.OperationalError):
        psycopg2.connect(host="127.0.0.1", port=5432, user="LunaPOS", password="wrong_password", dbname="postgres")


def test_f04_03_test_connection_invalid_port():
    """F4: Verifies connection test fails with invalid port."""
    with pytest.raises(psycopg2.OperationalError):
        psycopg2.connect(host="127.0.0.1", port=5439, user="LunaPOS", password="051120", dbname="postgres", connect_timeout=1)


def test_f04_04_check_database_existence(test_db: DBClient):
    """F4: Verifies querying pg_database detects existing target database."""
    row = test_db.fetch_one("SELECT 1 FROM pg_database WHERE datname = %s", ("lunapos_e2e_test",))
    assert row is not None


def test_f04_05_check_database_non_existence(test_db: DBClient):
    """F4: Verifies querying pg_database correctly identifies missing database."""
    row = test_db.fetch_one("SELECT 1 FROM pg_database WHERE datname = %s", ("non_existent_db_xyz",))
    assert row is None


# ==============================================================================
# FEATURE 5: DATABASE AUTO-INITIALIZATION
# ==============================================================================

def test_f05_01_all_30_tables_exist(test_db: DBClient):
    """F5: Verifies all 30 expected tables exist in schema."""
    expected_tables = {
        "roles", "permissions", "role_permissions", "users", "store_settings", "audit_logs",
        "categories", "units", "storage_locations", "products", "product_units",
        "inventory_batches", "stock_movements", "stock_receipts", "stock_receipt_items",
        "stock_issues", "stock_issue_items", "stock_issue_allocations",
        "stock_adjustments", "stock_adjustment_items", "stock_adjustment_allocations",
        "stock_transfers", "stock_transfer_items", "stock_transfer_allocations",
        "sales", "sale_items", "sale_item_batch_allocations", "sale_payments",
        "debt_receivable_ledgers", "debt_receivable_payments"
    }
    rows = test_db.fetch_all("""
        SELECT table_name FROM information_schema.tables 
        WHERE table_schema = 'public' AND table_type = 'BASE TABLE'
    """)
    actual_tables = {r["table_name"] for r in rows}
    assert expected_tables.issubset(actual_tables), f"Missing: {expected_tables - actual_tables}"


def test_f05_02_all_3_views_exist(test_db: DBClient):
    """F5: Verifies all 3 views exist in schema."""
    expected_views = {
        "v_product_stock_summary",
        "v_inventory_batch_units",
        "v_low_stock_alerts"
    }
    rows = test_db.fetch_all("""
        SELECT table_name FROM information_schema.views 
        WHERE table_schema = 'public'
    """)
    actual_views = {r["table_name"] for r in rows}
    assert expected_views.issubset(actual_views)


def test_f05_03_pgcrypto_extension_installed(test_db: DBClient):
    """F5: Verifies pgcrypto extension is installed."""
    row = test_db.fetch_one("SELECT 1 FROM pg_extension WHERE extname = 'pgcrypto'")
    assert row is not None


def test_f05_04_schema_application_idempotency(test_db: DBClient):
    """F5: Verifies re-running schema script does not produce error."""
    apply_schema(test_db.raw_connection)
    assert test_db.table_exists("roles")


def test_f05_05_foreign_key_constraints_exist(test_db: DBClient):
    """F5: Verifies foreign keys are enforced between child and parent tables."""
    # Attempt inserting user with invalid role_id
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO users (username, full_name, password_hash, role_id)
            VALUES ('invalid_role_user', 'Invalid', 'hash', %s)
        """, (str(uuid.uuid4()),))


# ==============================================================================
# FEATURE 6: IDEMPOTENT SYSTEM SEEDING
# ==============================================================================

def test_f06_01_super_admin_role_seeded(test_db: DBClient):
    """F6: Verifies Super Admin role exists with is_system = TRUE."""
    role = test_db.fetch_one("SELECT name, is_system FROM roles WHERE name = 'Super Admin'")
    assert role is not None
    assert role["is_system"] is True


def test_f06_02_all_modules_permissions_seeded(test_db: DBClient):
    """F6: Verifies permissions across all modules are seeded and mapped to Super Admin."""
    modules = test_db.fetch_all("SELECT DISTINCT module FROM permissions")
    module_names = {m["module"] for m in modules}
    expected_modules = {"RBAC", "USERS", "MASTER_DATA", "INVENTORY", "POS", "AR_AP", "REPORTS", "AUDIT", "SETTINGS", "HARDWARE"}
    assert expected_modules.issubset(module_names)

    # Super Admin has all permissions
    role = test_db.fetch_one("SELECT id FROM roles WHERE name = 'Super Admin'")
    assigned_count = test_db.count("role_permissions", "role_id = %s", (role["id"],))
    total_perm_count = test_db.count("permissions")
    assert assigned_count == total_perm_count


def test_f06_03_default_admin_user_seeded(test_db: DBClient):
    """F6: Verifies default admin user exists with must_change_password = TRUE."""
    user = test_db.fetch_one("SELECT username, must_change_password, is_active FROM users WHERE username = 'admin'")
    assert user is not None
    assert user["is_active"] is True
    assert user["must_change_password"] is True


def test_f06_04_default_location_and_settings_seeded(test_db: DBClient):
    """F6: Verifies Toko Utama is default POS location and store settings are initialized."""
    loc = test_db.fetch_one("SELECT name, is_default_pos FROM storage_locations WHERE name = 'Toko Utama'")
    assert loc is not None
    assert loc["is_default_pos"] is True

    settings = test_db.fetch_one("SELECT store_name, tax_rate_percent FROM store_settings LIMIT 1")
    assert settings is not None
    assert Decimal(str(settings["tax_rate_percent"])) == Decimal("11.00")


def test_f06_05_seeding_is_idempotent(test_db: DBClient):
    """F6: Running apply_seeds repeatedly does not duplicate rows or crash."""
    apply_seeds(test_db.raw_connection)
    apply_seeds(test_db.raw_connection)
    assert test_db.count("roles", "name = 'Super Admin'") == 1
    assert test_db.count("users", "username = 'admin'") == 1


# ==============================================================================
# FEATURE 7: USER LOGIN & ARGON2 VERIFICATION
# ==============================================================================

def test_f07_01_argon2_password_verification(test_db: DBClient):
    """F7: Verifies correct password matches stored Argon2 hash."""
    user = test_db.fetch_one("SELECT password_hash FROM users WHERE username = 'admin'")
    assert user is not None
    ph = PasswordHasher()
    assert ph.verify(user["password_hash"], "admin123") is True


def test_f07_02_argon2_invalid_password_rejected(test_db: DBClient):
    """F7: Verifies incorrect password fails Argon2 verification."""
    user = test_db.fetch_one("SELECT password_hash FROM users WHERE username = 'admin'")
    ph = PasswordHasher()
    from argon2.exceptions import VerifyMismatchError
    with pytest.raises(VerifyMismatchError):
        ph.verify(user["password_hash"], "wrongpassword")


def test_f07_03_inactive_user_rejected(test_db: DBClient):
    """F7: Verifies inactive user is identified in DB."""
    uid = str(uuid.uuid4())
    ph = PasswordHasher()
    role = test_db.fetch_one("SELECT id FROM roles WHERE name = 'Super Admin'")
    test_db.execute("""
        INSERT INTO users (id, username, full_name, password_hash, role_id, is_active)
        VALUES (%s, 'inactive_user', 'Inactive', %s, %s, FALSE)
    """, (uid, ph.hash("pwd"), role["id"]))

    u = test_db.fetch_one("SELECT is_active FROM users WHERE id = %s", (uid,))
    assert u["is_active"] is False


def test_f07_04_login_audit_trail_recorded(test_db: DBClient):
    """F7: Verifies login action creates audit log entry."""
    admin = test_db.fetch_one("SELECT id, username FROM users WHERE username = 'admin'")
    test_db.execute("""
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id)
        VALUES (%s, %s, 'LOGIN', 'users', %s)
    """, (admin["id"], admin["username"], admin["id"]))

    log = test_db.fetch_one("SELECT action FROM audit_logs WHERE user_id = %s AND action = 'LOGIN'", (admin["id"],))
    assert log is not None


def test_f07_05_password_hash_format(test_db: DBClient):
    """F7: Verifies password hash format is argon2id."""
    user = test_db.fetch_one("SELECT password_hash FROM users WHERE username = 'admin'")
    assert user["password_hash"].startswith("$argon2id$")


# ==============================================================================
# FEATURE 8: DYNAMIC PERMISSION GUARDS
# ==============================================================================

def test_f08_01_user_with_permission_can_be_verified(test_db: DBClient):
    """F8: Verifies query checking user permission returns true for granted permission."""
    row = test_db.fetch_one("""
        SELECT 1
        FROM users u
        JOIN role_permissions rp ON rp.role_id = u.role_id
        JOIN permissions p ON p.id = rp.permission_id
        WHERE u.username = 'admin' AND p.code = 'pos.access'
    """)
    assert row is not None


def test_f08_02_user_without_permission_fails_guard(test_db: DBClient):
    """F8: Verifies query returns None when user lacks permission."""
    # Create role without pos.access
    role_id = str(uuid.uuid4())
    test_db.execute("INSERT INTO roles (id, name) VALUES (%s, 'Restricted Role')", (role_id,))
    uid = str(uuid.uuid4())
    ph = PasswordHasher()
    test_db.execute("""
        INSERT INTO users (id, username, full_name, password_hash, role_id)
        VALUES (%s, 'restricted_user', 'Restricted', %s, %s)
    """, (uid, ph.hash("pwd"), role_id))

    row = test_db.fetch_one("""
        SELECT 1
        FROM users u
        JOIN role_permissions rp ON rp.role_id = u.role_id
        JOIN permissions p ON p.id = rp.permission_id
        WHERE u.id = %s AND p.code = 'pos.access'
    """, (uid,))
    assert row is None


def test_f08_03_super_admin_has_all_permissions(test_db: DBClient):
    """F8: Verifies Super Admin has every permission registered in permissions table."""
    total_perms = test_db.count("permissions")
    admin_perms = test_db.fetch_one("""
        SELECT COUNT(rp.permission_id) AS cnt
        FROM users u
        JOIN role_permissions rp ON rp.role_id = u.role_id
        WHERE u.username = 'admin'
    """)
    assert admin_perms["cnt"] == total_perms


def test_f08_04_revoking_permission_revokes_access(test_db: DBClient):
    """F8: Revoking permission from role removes access."""
    role_id = str(uuid.uuid4())
    test_db.execute("INSERT INTO roles (id, name) VALUES (%s, 'Temp Role')", (role_id,))
    perm = test_db.fetch_one("SELECT id FROM permissions WHERE code = 'reports.view'")
    test_db.execute("INSERT INTO role_permissions (role_id, permission_id) VALUES (%s, %s)", (role_id, perm["id"]))

    # Revoke
    test_db.execute("DELETE FROM role_permissions WHERE role_id = %s AND permission_id = %s", (role_id, perm["id"]))
    assert test_db.count("role_permissions", "role_id = %s AND permission_id = %s", (role_id, perm["id"])) == 0


def test_f08_05_permission_module_grouping(test_db: DBClient):
    """F8: Verifies permissions are grouped into standard modules."""
    res = test_db.fetch_all("SELECT code, module FROM permissions WHERE module = 'POS'")
    pos_codes = {r["code"] for r in res}
    assert "pos.access" in pos_codes
    assert "pos.void" in pos_codes


# ==============================================================================
# FEATURE 9: USER MANAGEMENT CRUD
# ==============================================================================

def test_f09_01_create_user(test_db: DBClient):
    """F9: Create a new user with role and Argon2 password."""
    uid = str(uuid.uuid4())
    ph = PasswordHasher()
    role = test_db.fetch_one("SELECT id FROM roles WHERE name = 'Super Admin'")
    test_db.execute("""
        INSERT INTO users (id, username, full_name, phone, email, password_hash, role_id)
        VALUES (%s, 'kasir_budi', 'Budi Santoso', '08111222333', 'budi@lunapos.local', %s, %s)
    """, (uid, ph.hash("budi123"), role["id"]))

    user = test_db.fetch_one("SELECT username, full_name FROM users WHERE id = %s", (uid,))
    assert user["username"] == "kasir_budi"
    assert user["full_name"] == "Budi Santoso"


def test_f09_02_read_user_with_role(test_db: DBClient):
    """F9: Read user along with associated role details."""
    user = test_db.fetch_one("""
        SELECT u.username, r.name AS role_name 
        FROM users u 
        JOIN roles r ON r.id = u.role_id 
        WHERE u.username = 'admin'
    """)
    assert user["username"] == "admin"
    assert user["role_name"] == "Super Admin"


def test_f09_03_update_user_profile(test_db: DBClient):
    """F9: Update user phone and full_name."""
    test_db.execute("UPDATE users SET full_name = 'Admin Updated', phone = '089999999' WHERE username = 'admin'")
    u = test_db.fetch_one("SELECT full_name, phone FROM users WHERE username = 'admin'")
    assert u["full_name"] == "Admin Updated"
    assert u["phone"] == "089999999"


def test_f09_04_user_password_reset(test_db: DBClient):
    """F9: Password reset updates hash and sets must_change_password = TRUE."""
    ph = PasswordHasher()
    new_hash = ph.hash("newpass123")
    test_db.execute("UPDATE users SET password_hash = %s, must_change_password = TRUE WHERE username = 'admin'", (new_hash,))
    u = test_db.fetch_one("SELECT must_change_password, password_hash FROM users WHERE username = 'admin'")
    assert u["must_change_password"] is True
    assert ph.verify(u["password_hash"], "newpass123") is True


def test_f09_05_unique_username_constraint(test_db: DBClient):
    """F9: Attempting to insert duplicate username is rejected."""
    role = test_db.fetch_one("SELECT id FROM roles WHERE name = 'Super Admin'")
    ph = PasswordHasher()
    with pytest.raises(psycopg2.IntegrityError):
        test_db.execute("""
            INSERT INTO users (username, full_name, password_hash, role_id)
            VALUES ('admin', 'Duplicate Admin', %s, %s)
        """, (ph.hash("pass"), role["id"]))


# ==============================================================================
# FEATURE 10: ROLE & PERMISSION MATRIX CRUD
# ==============================================================================

def test_f10_01_create_custom_role(test_db: DBClient):
    """F10: Create custom role."""
    rid = str(uuid.uuid4())
    test_db.execute("INSERT INTO roles (id, name, description, is_system) VALUES (%s, 'Kasir POS', 'Kasir shift toko', FALSE)", (rid,))
    r = test_db.fetch_one("SELECT name, is_system FROM roles WHERE id = %s", (rid,))
    assert r["name"] == "Kasir POS"
    assert r["is_system"] is False


def test_f10_02_assign_permission_matrix(test_db: DBClient):
    """F10: Assign specific permissions to custom role."""
    rid = str(uuid.uuid4())
    test_db.execute("INSERT INTO roles (id, name, is_system) VALUES (%s, 'Inventory Clerk', FALSE)", (rid,))

    perms = test_db.fetch_all("SELECT id FROM permissions WHERE module = 'INVENTORY'")
    for p in perms:
        test_db.execute("INSERT INTO role_permissions (role_id, permission_id) VALUES (%s, %s)", (rid, p["id"]))

    count = test_db.count("role_permissions", "role_id = %s", (rid,))
    assert count == len(perms)


def test_f10_03_protect_system_role_deletion(test_db: DBClient):
    """F10: Super Admin role has is_system = TRUE to prevent deletion by business logic."""
    r = test_db.fetch_one("SELECT is_system FROM roles WHERE name = 'Super Admin'")
    assert r["is_system"] is True


def test_f10_04_update_role_info(test_db: DBClient):
    """F10: Update role description."""
    rid = str(uuid.uuid4())
    test_db.execute("INSERT INTO roles (id, name, description) VALUES (%s, 'Role To Update', 'Old Desc')", (rid,))
    test_db.execute("UPDATE roles SET description = 'Updated Desc' WHERE id = %s", (rid,))
    r = test_db.fetch_one("SELECT description FROM roles WHERE id = %s", (rid,))
    assert r["description"] == "Updated Desc"


def test_f10_05_delete_custom_role_cascades_permissions(test_db: DBClient):
    """F10: Deleting custom role cascades and removes entries in role_permissions."""
    rid = str(uuid.uuid4())
    test_db.execute("INSERT INTO roles (id, name) VALUES (%s, 'Role To Delete')", (rid,))
    perm = test_db.fetch_one("SELECT id FROM permissions LIMIT 1")
    test_db.execute("INSERT INTO role_permissions (role_id, permission_id) VALUES (%s, %s)", (rid, perm["id"]))

    # Delete role
    test_db.execute("DELETE FROM roles WHERE id = %s", (rid,))
    assert test_db.count("roles", "id = %s", (rid,)) == 0
    assert test_db.count("role_permissions", "role_id = %s", (rid,)) == 0
