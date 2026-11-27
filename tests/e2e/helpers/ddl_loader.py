"""DDL Loader and Schema Management Helper for LunaPOS E2E Testing."""

import psycopg2
from argon2 import PasswordHasher

DDL_EXTENSIONS = """
CREATE EXTENSION IF NOT EXISTS "pgcrypto";
"""

DDL_TABLES = """
CREATE TABLE IF NOT EXISTS roles (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name        VARCHAR(100) NOT NULL UNIQUE,
    description TEXT,
    is_system   BOOLEAN NOT NULL DEFAULT FALSE,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS permissions (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code        VARCHAR(100) NOT NULL UNIQUE,
    module      VARCHAR(50) NOT NULL,
    description TEXT,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS role_permissions (
    role_id       UUID NOT NULL REFERENCES roles(id) ON DELETE CASCADE,
    permission_id UUID NOT NULL REFERENCES permissions(id) ON DELETE CASCADE,
    PRIMARY KEY (role_id, permission_id)
);

CREATE TABLE IF NOT EXISTS users (
    id                   UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    username             VARCHAR(64) NOT NULL UNIQUE,
    full_name            VARCHAR(150) NOT NULL,
    phone                VARCHAR(50),
    email                VARCHAR(150) UNIQUE,
    password_hash        TEXT NOT NULL,
    role_id              UUID NOT NULL REFERENCES roles(id) ON DELETE RESTRICT,
    is_active            BOOLEAN NOT NULL DEFAULT TRUE,
    must_change_password BOOLEAN NOT NULL DEFAULT FALSE,
    last_login_at        TIMESTAMPTZ,
    created_at           TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at           TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS store_settings (
    id                     UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    store_name             VARCHAR(150) NOT NULL,
    store_address          TEXT,
    store_phone            VARCHAR(50),
    tax_rate_percent       NUMERIC(5, 2) NOT NULL DEFAULT 0 CHECK (tax_rate_percent >= 0 AND tax_rate_percent <= 100),
    currency_code          VARCHAR(10) NOT NULL DEFAULT 'IDR',
    receipt_header         TEXT,
    receipt_footer         TEXT,
    default_printer_config JSONB DEFAULT '{}'::JSONB,
    updated_at             TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS audit_logs (
    id          BIGSERIAL PRIMARY KEY,
    user_id     UUID REFERENCES users(id) ON DELETE SET NULL,
    username    VARCHAR(64) NOT NULL,
    action      VARCHAR(50) NOT NULL,
    entity_name VARCHAR(100) NOT NULL,
    entity_id   TEXT,
    old_values  JSONB,
    new_values  JSONB,
    metadata    JSONB DEFAULT '{}'::JSONB,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS categories (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name        VARCHAR(120) NOT NULL UNIQUE,
    description TEXT,
    is_active   BOOLEAN NOT NULL DEFAULT TRUE,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS units (
    id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name             VARCHAR(80) NOT NULL UNIQUE,
    symbol           VARCHAR(20) NOT NULL UNIQUE,
    measurement_type VARCHAR(30) NOT NULL
                     CHECK (measurement_type IN ('COUNT', 'WEIGHT', 'VOLUME', 'LENGTH', 'AREA', 'PACKAGING', 'OTHER')),
    is_active        BOOLEAN NOT NULL DEFAULT TRUE,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS storage_locations (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name           VARCHAR(120) NOT NULL UNIQUE,
    location       VARCHAR(255) NOT NULL,
    description    TEXT,
    is_default_pos BOOLEAN NOT NULL DEFAULT FALSE,
    is_active      BOOLEAN NOT NULL DEFAULT TRUE,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS products (
    id                    UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    sku                   VARCHAR(80) NOT NULL UNIQUE,
    name                  VARCHAR(200) NOT NULL,
    description           TEXT,
    category_id           UUID NOT NULL REFERENCES categories(id) ON DELETE RESTRICT,
    base_unit_id          UUID NOT NULL REFERENCES units(id) ON DELETE RESTRICT,
    min_stock_qty         NUMERIC(18, 4) NOT NULL DEFAULT 0 CHECK (min_stock_qty >= 0),
    min_stock_unit_id     UUID NOT NULL REFERENCES units(id) ON DELETE RESTRICT,
    reorder_point_qty     NUMERIC(18, 4) NOT NULL DEFAULT 0 CHECK (reorder_point_qty >= 0),
    reorder_point_unit_id UUID NOT NULL REFERENCES units(id) ON DELETE RESTRICT,
    is_active             BOOLEAN NOT NULL DEFAULT TRUE,
    created_at            TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at            TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS product_units (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    product_id        UUID NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    from_unit_id      UUID NOT NULL REFERENCES units(id) ON DELETE RESTRICT,
    to_unit_id        UUID NOT NULL REFERENCES units(id) ON DELETE RESTRICT,
    conversion_factor NUMERIC(18, 4) NOT NULL CHECK (conversion_factor > 0),
    factor_to_base    NUMERIC(18, 4) NOT NULL CHECK (factor_to_base > 0),
    barcode           VARCHAR(100),
    selling_price     NUMERIC(18, 2) NOT NULL DEFAULT 0 CHECK (selling_price >= 0),
    is_base_unit      BOOLEAN NOT NULL DEFAULT FALSE,
    is_active         BOOLEAN NOT NULL DEFAULT TRUE,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at        TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (product_id, from_unit_id),
    CHECK (
        (is_base_unit = TRUE AND from_unit_id = to_unit_id AND conversion_factor = 1 AND factor_to_base = 1)
        OR (is_base_unit = FALSE AND from_unit_id <> to_unit_id)
    )
);

CREATE TABLE IF NOT EXISTS inventory_batches (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    product_id         UUID NOT NULL REFERENCES products(id) ON DELETE RESTRICT,
    location_id        UUID NOT NULL REFERENCES storage_locations(id) ON DELETE RESTRICT,
    batch_number       VARCHAR(100) NOT NULL,
    received_at        TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    expiry_date        DATE,
    initial_qty_base   NUMERIC(18, 4) NOT NULL CHECK (initial_qty_base > 0),
    remaining_qty_base NUMERIC(18, 4) NOT NULL CHECK (remaining_qty_base >= 0 AND remaining_qty_base <= initial_qty_base),
    unit_cost_base     NUMERIC(18, 4) NOT NULL DEFAULT 0 CHECK (unit_cost_base >= 0),
    source_type        VARCHAR(30) NOT NULL CHECK (source_type IN ('RECEIPT', 'ADJUSTMENT', 'TRANSFER', 'OPENING_BALANCE')),
    source_id          UUID,
    notes              TEXT,
    created_at         TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    UNIQUE (product_id, location_id, batch_number)
);

CREATE TABLE IF NOT EXISTS stock_movements (
    id             BIGSERIAL PRIMARY KEY,
    product_id     UUID NOT NULL REFERENCES products(id) ON DELETE RESTRICT,
    batch_id       UUID NOT NULL REFERENCES inventory_batches(id) ON DELETE RESTRICT,
    location_id    UUID NOT NULL REFERENCES storage_locations(id) ON DELETE RESTRICT,
    movement_type  VARCHAR(30) NOT NULL CHECK (movement_type IN (
                       'RECEIPT', 'ISSUE', 'SALE', 'SALE_VOID',
                       'ADJUSTMENT_IN', 'ADJUSTMENT_OUT',
                       'TRANSFER_IN', 'TRANSFER_OUT'
                   )),
    input_unit_id  UUID NOT NULL REFERENCES units(id) ON DELETE RESTRICT,
    input_qty      NUMERIC(18, 4) NOT NULL,
    qty_base_delta NUMERIC(18, 4) NOT NULL,
    unit_cost_base NUMERIC(18, 4) NOT NULL DEFAULT 0,
    reference_type VARCHAR(40) NOT NULL,
    reference_id   UUID NOT NULL,
    notes          TEXT,
    created_by     UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS stock_receipts (
    id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    receipt_number   VARCHAR(60) NOT NULL UNIQUE,
    supplier_name    VARCHAR(150),
    supplier_contact VARCHAR(100),
    location_id      UUID NOT NULL REFERENCES storage_locations(id) ON DELETE RESTRICT,
    receipt_date     TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    payment_type     VARCHAR(20) NOT NULL CHECK (payment_type IN ('CASH', 'CREDIT', 'PARTIAL', 'NON_PURCHASE')),
    due_date         DATE,
    total_amount     NUMERIC(18, 2) NOT NULL DEFAULT 0 CHECK (total_amount >= 0),
    paid_amount      NUMERIC(18, 2) NOT NULL DEFAULT 0 CHECK (paid_amount >= 0 AND paid_amount <= total_amount),
    status           VARCHAR(20) NOT NULL DEFAULT 'POSTED' CHECK (status IN ('DRAFT', 'POSTED', 'CANCELLED')),
    notes            TEXT,
    created_by       UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CHECK (
        (payment_type IN ('CREDIT', 'PARTIAL') AND NULLIF(TRIM(supplier_name), '') IS NOT NULL)
        OR payment_type IN ('CASH', 'NON_PURCHASE')
    )
);

CREATE TABLE IF NOT EXISTS stock_receipt_items (
    id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    receipt_id       UUID NOT NULL REFERENCES stock_receipts(id) ON DELETE CASCADE,
    product_id       UUID NOT NULL REFERENCES products(id) ON DELETE RESTRICT,
    product_unit_id  UUID NOT NULL REFERENCES product_units(id) ON DELETE RESTRICT,
    unit_id          UUID NOT NULL REFERENCES units(id) ON DELETE RESTRICT,
    qty_input        NUMERIC(18, 4) NOT NULL CHECK (qty_input > 0),
    factor_to_base   NUMERIC(18, 4) NOT NULL CHECK (factor_to_base > 0),
    qty_base         NUMERIC(18, 4) NOT NULL CHECK (qty_base > 0),
    unit_cost_input  NUMERIC(18, 2) NOT NULL DEFAULT 0 CHECK (unit_cost_input >= 0),
    subtotal         NUMERIC(18, 2) NOT NULL DEFAULT 0 CHECK (subtotal >= 0),
    batch_number     VARCHAR(100) NOT NULL,
    expiry_date      DATE,
    created_batch_id UUID REFERENCES inventory_batches(id) ON DELETE RESTRICT
);

CREATE TABLE IF NOT EXISTS stock_issues (
    id           UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    issue_number VARCHAR(60) NOT NULL UNIQUE,
    location_id  UUID NOT NULL REFERENCES storage_locations(id) ON DELETE RESTRICT,
    issue_date   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    reason       VARCHAR(150) NOT NULL,
    status       VARCHAR(20) NOT NULL DEFAULT 'POSTED' CHECK (status IN ('DRAFT', 'POSTED', 'CANCELLED')),
    notes        TEXT,
    created_by   UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    created_at   TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS stock_issue_items (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    issue_id        UUID NOT NULL REFERENCES stock_issues(id) ON DELETE CASCADE,
    product_id      UUID NOT NULL REFERENCES products(id) ON DELETE RESTRICT,
    product_unit_id UUID NOT NULL REFERENCES product_units(id) ON DELETE RESTRICT,
    unit_id         UUID NOT NULL REFERENCES units(id) ON DELETE RESTRICT,
    qty_input       NUMERIC(18, 4) NOT NULL CHECK (qty_input > 0),
    factor_to_base  NUMERIC(18, 4) NOT NULL CHECK (factor_to_base > 0),
    qty_base        NUMERIC(18, 4) NOT NULL CHECK (qty_base > 0),
    total_cost_fifo NUMERIC(18, 2) NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS stock_issue_allocations (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    issue_item_id      UUID NOT NULL REFERENCES stock_issue_items(id) ON DELETE CASCADE,
    batch_id           UUID NOT NULL REFERENCES inventory_batches(id) ON DELETE RESTRICT,
    qty_base_allocated NUMERIC(18, 4) NOT NULL CHECK (qty_base_allocated > 0),
    unit_cost_base     NUMERIC(18, 4) NOT NULL
);

CREATE TABLE IF NOT EXISTS stock_adjustments (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    adjustment_number VARCHAR(60) NOT NULL UNIQUE,
    location_id       UUID NOT NULL REFERENCES storage_locations(id) ON DELETE RESTRICT,
    adjustment_date   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    reason            VARCHAR(150) NOT NULL,
    notes             TEXT,
    created_by        UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS stock_adjustment_items (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    adjustment_id   UUID NOT NULL REFERENCES stock_adjustments(id) ON DELETE CASCADE,
    product_id      UUID NOT NULL REFERENCES products(id) ON DELETE RESTRICT,
    product_unit_id UUID NOT NULL REFERENCES product_units(id) ON DELETE RESTRICT,
    unit_id         UUID NOT NULL REFERENCES units(id) ON DELETE RESTRICT,
    direction       VARCHAR(10) NOT NULL CHECK (direction IN ('IN', 'OUT')),
    qty_input       NUMERIC(18, 4) NOT NULL CHECK (qty_input > 0),
    factor_to_base  NUMERIC(18, 4) NOT NULL CHECK (factor_to_base > 0),
    qty_base        NUMERIC(18, 4) NOT NULL CHECK (qty_base > 0),
    unit_cost_base  NUMERIC(18, 4) NOT NULL DEFAULT 0,
    batch_number    VARCHAR(100),
    expiry_date     DATE
);

CREATE TABLE IF NOT EXISTS stock_adjustment_allocations (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    adjustment_item_id UUID NOT NULL REFERENCES stock_adjustment_items(id) ON DELETE CASCADE,
    batch_id           UUID NOT NULL REFERENCES inventory_batches(id) ON DELETE RESTRICT,
    qty_base_allocated NUMERIC(18, 4) NOT NULL CHECK (qty_base_allocated > 0),
    unit_cost_base     NUMERIC(18, 4) NOT NULL
);

CREATE TABLE IF NOT EXISTS stock_transfers (
    id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    transfer_number  VARCHAR(60) NOT NULL UNIQUE,
    from_location_id UUID NOT NULL REFERENCES storage_locations(id) ON DELETE RESTRICT,
    to_location_id   UUID NOT NULL REFERENCES storage_locations(id) ON DELETE RESTRICT,
    transfer_date    TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    notes            TEXT,
    created_by       UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CHECK (from_location_id <> to_location_id)
);

CREATE TABLE IF NOT EXISTS stock_transfer_items (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    transfer_id     UUID NOT NULL REFERENCES stock_transfers(id) ON DELETE CASCADE,
    product_id      UUID NOT NULL REFERENCES products(id) ON DELETE RESTRICT,
    product_unit_id UUID NOT NULL REFERENCES product_units(id) ON DELETE RESTRICT,
    unit_id         UUID NOT NULL REFERENCES units(id) ON DELETE RESTRICT,
    qty_input       NUMERIC(18, 4) NOT NULL CHECK (qty_input > 0),
    factor_to_base  NUMERIC(18, 4) NOT NULL CHECK (factor_to_base > 0),
    qty_base        NUMERIC(18, 4) NOT NULL CHECK (qty_base > 0)
);

CREATE TABLE IF NOT EXISTS stock_transfer_allocations (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    transfer_item_id   UUID NOT NULL REFERENCES stock_transfer_items(id) ON DELETE CASCADE,
    source_batch_id    UUID NOT NULL REFERENCES inventory_batches(id) ON DELETE RESTRICT,
    dest_batch_id      UUID NOT NULL REFERENCES inventory_batches(id) ON DELETE RESTRICT,
    qty_base_allocated NUMERIC(18, 4) NOT NULL CHECK (qty_base_allocated > 0),
    unit_cost_base     NUMERIC(18, 4) NOT NULL
);

CREATE TABLE IF NOT EXISTS sales (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    invoice_number  VARCHAR(60) NOT NULL UNIQUE,
    location_id     UUID NOT NULL REFERENCES storage_locations(id) ON DELETE RESTRICT,
    customer_name   VARCHAR(150),
    customer_phone  VARCHAR(50),
    sale_date       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    subtotal        NUMERIC(18, 2) NOT NULL CHECK (subtotal >= 0),
    discount_amount NUMERIC(18, 2) NOT NULL DEFAULT 0 CHECK (discount_amount >= 0),
    tax_amount      NUMERIC(18, 2) NOT NULL DEFAULT 0 CHECK (tax_amount >= 0),
    grand_total     NUMERIC(18, 2) NOT NULL CHECK (grand_total >= 0),
    paid_amount     NUMERIC(18, 2) NOT NULL DEFAULT 0 CHECK (paid_amount >= 0),
    change_amount   NUMERIC(18, 2) NOT NULL DEFAULT 0 CHECK (change_amount >= 0),
    payment_status  VARCHAR(20) NOT NULL CHECK (payment_status IN ('PAID', 'PARTIAL', 'UNPAID')),
    due_date        DATE,
    status          VARCHAR(20) NOT NULL DEFAULT 'COMPLETED' CHECK (status IN ('COMPLETED', 'VOIDED')),
    voided_by       UUID REFERENCES users(id) ON DELETE RESTRICT,
    voided_at       TIMESTAMPTZ,
    void_reason     TEXT,
    cashier_id      UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    notes           TEXT,
    created_at      TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    CHECK (
        (payment_status IN ('PARTIAL', 'UNPAID') AND NULLIF(TRIM(customer_name), '') IS NOT NULL)
        OR payment_status = 'PAID'
    )
);

CREATE TABLE IF NOT EXISTS sale_items (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    sale_id         UUID NOT NULL REFERENCES sales(id) ON DELETE CASCADE,
    product_id      UUID NOT NULL REFERENCES products(id) ON DELETE RESTRICT,
    product_unit_id UUID NOT NULL REFERENCES product_units(id) ON DELETE RESTRICT,
    unit_id         UUID NOT NULL REFERENCES units(id) ON DELETE RESTRICT,
    qty_input       NUMERIC(18, 4) NOT NULL CHECK (qty_input > 0),
    factor_to_base  NUMERIC(18, 4) NOT NULL CHECK (factor_to_base > 0),
    qty_base        NUMERIC(18, 4) NOT NULL CHECK (qty_base > 0),
    unit_price      NUMERIC(18, 2) NOT NULL CHECK (unit_price >= 0),
    discount_amount NUMERIC(18, 2) NOT NULL DEFAULT 0 CHECK (discount_amount >= 0),
    subtotal        NUMERIC(18, 2) NOT NULL CHECK (subtotal >= 0),
    total_cogs_fifo NUMERIC(18, 2) NOT NULL DEFAULT 0
);

CREATE TABLE IF NOT EXISTS sale_item_batch_allocations (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    sale_item_id       UUID NOT NULL REFERENCES sale_items(id) ON DELETE CASCADE,
    batch_id           UUID NOT NULL REFERENCES inventory_batches(id) ON DELETE RESTRICT,
    qty_base_allocated NUMERIC(18, 4) NOT NULL CHECK (qty_base_allocated > 0),
    unit_cost_base     NUMERIC(18, 4) NOT NULL
);

CREATE TABLE IF NOT EXISTS sale_payments (
    id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    sale_id          UUID NOT NULL REFERENCES sales(id) ON DELETE CASCADE,
    payment_method   VARCHAR(30) NOT NULL CHECK (payment_method IN ('CASH', 'QRIS', 'TRANSFER', 'DEBIT_CARD', 'CREDIT_CARD', 'OTHER')),
    amount           NUMERIC(18, 2) NOT NULL CHECK (amount > 0),
    reference_number VARCHAR(100),
    paid_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS debt_receivable_ledgers (
    id                   UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    ledger_number        VARCHAR(60) NOT NULL UNIQUE,
    ledger_type          VARCHAR(20) NOT NULL CHECK (ledger_type IN ('PAYABLE', 'RECEIVABLE')),
    reference_type       VARCHAR(30) NOT NULL CHECK (reference_type IN ('STOCK_RECEIPT', 'SALE', 'MANUAL')),
    reference_id         UUID,
    counterparty_name    VARCHAR(150) NOT NULL CHECK (NULLIF(TRIM(counterparty_name), '') IS NOT NULL),
    counterparty_contact VARCHAR(100),
    issue_date           DATE NOT NULL DEFAULT CURRENT_DATE,
    due_date             DATE,
    total_amount         NUMERIC(18, 2) NOT NULL CHECK (total_amount > 0),
    paid_amount          NUMERIC(18, 2) NOT NULL DEFAULT 0 CHECK (paid_amount >= 0 AND paid_amount <= total_amount),
    remaining_amount     NUMERIC(18, 2) GENERATED ALWAYS AS (total_amount - paid_amount) STORED,
    status               VARCHAR(20) NOT NULL DEFAULT 'OPEN' CHECK (status IN ('OPEN', 'PARTIAL', 'PAID', 'VOID')),
    notes                TEXT,
    created_by           UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    created_at           TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at           TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE IF NOT EXISTS debt_receivable_payments (
    id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    payment_number   VARCHAR(60) NOT NULL UNIQUE,
    ledger_id        UUID NOT NULL REFERENCES debt_receivable_ledgers(id) ON DELETE RESTRICT,
    payment_date     TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    amount           NUMERIC(18, 2) NOT NULL CHECK (amount > 0),
    payment_method   VARCHAR(30) NOT NULL CHECK (payment_method IN ('CASH', 'QRIS', 'TRANSFER', 'DEBIT_CARD', 'CREDIT_CARD', 'OTHER')),
    reference_number VARCHAR(100),
    notes            TEXT,
    created_by       UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT NOW()
);
"""

DDL_INDEXES = """
CREATE INDEX IF NOT EXISTS idx_audit_logs_entity ON audit_logs (entity_name, entity_id);
CREATE INDEX IF NOT EXISTS idx_audit_logs_created_at ON audit_logs (created_at DESC);
CREATE INDEX IF NOT EXISTS idx_audit_logs_user ON audit_logs (user_id, created_at DESC);

CREATE UNIQUE INDEX IF NOT EXISTS idx_storage_locations_single_default_pos
    ON storage_locations (is_default_pos) WHERE is_default_pos = TRUE;

CREATE INDEX IF NOT EXISTS idx_products_category ON products (category_id);
CREATE INDEX IF NOT EXISTS idx_products_name ON products (name);

CREATE UNIQUE INDEX IF NOT EXISTS idx_product_units_barcode_unique
    ON product_units (barcode) WHERE barcode IS NOT NULL AND barcode <> '';

CREATE UNIQUE INDEX IF NOT EXISTS idx_product_units_single_base
    ON product_units (product_id) WHERE is_base_unit = TRUE;

CREATE INDEX IF NOT EXISTS idx_inventory_batches_fifo
    ON inventory_batches (product_id, location_id, received_at ASC, id ASC)
    WHERE remaining_qty_base > 0;

CREATE INDEX IF NOT EXISTS idx_inventory_batches_expiry
    ON inventory_batches (expiry_date ASC)
    WHERE remaining_qty_base > 0 AND expiry_date IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_stock_movements_card ON stock_movements (product_id, location_id, created_at DESC);
CREATE INDEX IF NOT EXISTS idx_stock_movements_ref ON stock_movements (reference_type, reference_id);

CREATE INDEX IF NOT EXISTS idx_sales_date ON sales (sale_date DESC);
CREATE INDEX IF NOT EXISTS idx_sales_cashier ON sales (cashier_id, sale_date DESC);
CREATE INDEX IF NOT EXISTS idx_sales_customer_name ON sales (customer_name) WHERE customer_name IS NOT NULL;

CREATE INDEX IF NOT EXISTS idx_ar_ap_type_status ON debt_receivable_ledgers (ledger_type, status, due_date ASC);
CREATE INDEX IF NOT EXISTS idx_ar_ap_counterparty ON debt_receivable_ledgers (ledger_type, counterparty_name);

CREATE INDEX IF NOT EXISTS idx_ar_ap_payments_ledger ON debt_receivable_payments (ledger_id, payment_date DESC);
"""

DDL_VIEWS = """
CREATE OR REPLACE VIEW v_product_stock_summary AS
SELECT
    p.id AS product_id,
    p.sku,
    p.name AS product_name,
    p.category_id,
    c.name AS category_name,
    p.base_unit_id,
    u.symbol AS base_unit_symbol,
    ib.location_id,
    sl.name AS location_name,
    COALESCE(SUM(ib.remaining_qty_base), 0) AS total_qty_base,
    COALESCE(SUM(ib.remaining_qty_base * ib.unit_cost_base), 0) AS total_inventory_value
FROM products p
JOIN categories c ON c.id = p.category_id
JOIN units u ON u.id = p.base_unit_id
LEFT JOIN inventory_batches ib ON ib.product_id = p.id AND ib.remaining_qty_base > 0
LEFT JOIN storage_locations sl ON sl.id = ib.location_id
WHERE p.is_active = TRUE
GROUP BY p.id, p.sku, p.name, p.category_id, c.name, p.base_unit_id, u.symbol, ib.location_id, sl.name;

CREATE OR REPLACE VIEW v_inventory_batch_units AS
SELECT
    ib.id AS batch_id,
    ib.batch_number,
    ib.product_id,
    p.sku,
    p.name AS product_name,
    ib.location_id,
    sl.name AS location_name,
    ib.received_at,
    ib.expiry_date,
    ib.remaining_qty_base,
    bu.symbol AS base_unit_symbol,
    pu.from_unit_id AS unit_id,
    tu.name AS unit_name,
    tu.symbol AS unit_symbol,
    pu.factor_to_base,
    ROUND(ib.remaining_qty_base / pu.factor_to_base, 4) AS remaining_qty_in_unit,
    FLOOR(ib.remaining_qty_base / pu.factor_to_base) AS whole_qty_in_unit,
    MOD(ib.remaining_qty_base, pu.factor_to_base) AS remainder_qty_base,
    ib.unit_cost_base,
    ROUND(ib.unit_cost_base * pu.factor_to_base, 2) AS unit_cost_in_unit
FROM inventory_batches ib
JOIN products p ON p.id = ib.product_id
JOIN storage_locations sl ON sl.id = ib.location_id
JOIN units bu ON bu.id = p.base_unit_id
JOIN product_units pu ON pu.product_id = ib.product_id AND pu.is_active = TRUE
JOIN units tu ON tu.id = pu.from_unit_id
WHERE ib.remaining_qty_base > 0;

CREATE OR REPLACE VIEW v_low_stock_alerts AS
WITH stock_totals AS (
    SELECT product_id, COALESCE(SUM(remaining_qty_base), 0) AS current_qty_base
    FROM inventory_batches
    WHERE remaining_qty_base > 0
    GROUP BY product_id
)
SELECT
    p.id AS product_id,
    p.sku,
    p.name AS product_name,
    COALESCE(st.current_qty_base, 0) AS current_qty_base,
    bu.symbol AS base_unit_symbol,
    p.min_stock_qty,
    mu.symbol AS min_stock_unit_symbol,
    (p.min_stock_qty * pu_min.factor_to_base) AS min_stock_base_threshold,
    p.reorder_point_qty,
    ru.symbol AS reorder_point_unit_symbol,
    (p.reorder_point_qty * pu_rop.factor_to_base) AS reorder_point_base_threshold,
    CASE
        WHEN COALESCE(st.current_qty_base, 0) <= (p.min_stock_qty * pu_min.factor_to_base) THEN 'CRITICAL_MIN_STOCK'
        WHEN COALESCE(st.current_qty_base, 0) <= (p.reorder_point_qty * pu_rop.factor_to_base) THEN 'REORDER_POINT'
        ELSE 'OK'
    END AS alert_level
FROM products p
JOIN units bu ON bu.id = p.base_unit_id
JOIN units mu ON mu.id = p.min_stock_unit_id
JOIN units ru ON ru.id = p.reorder_point_unit_id
JOIN product_units pu_min ON pu_min.product_id = p.id AND pu_min.from_unit_id = p.min_stock_unit_id
JOIN product_units pu_rop ON pu_rop.product_id = p.id AND pu_rop.from_unit_id = p.reorder_point_unit_id
LEFT JOIN stock_totals st ON st.product_id = p.id
WHERE p.is_active = TRUE
  AND (
      COALESCE(st.current_qty_base, 0) <= (p.min_stock_qty * pu_min.factor_to_base)
      OR COALESCE(st.current_qty_base, 0) <= (p.reorder_point_qty * pu_rop.factor_to_base)
  );
"""

ALL_PERMISSIONS = [
    ("rbac.view", "RBAC", "View roles and permissions"),
    ("rbac.manage", "RBAC", "Manage roles and permissions"),
    ("users.view", "USERS", "View users"),
    ("users.manage", "USERS", "Manage users and passwords"),
    ("master.view", "MASTER_DATA", "View master data"),
    ("master.manage", "MASTER_DATA", "Manage categories, units, products, locations"),
    ("inventory.view", "INVENTORY", "View stock and batches"),
    ("inventory.receipt", "INVENTORY", "Create stock receipts"),
    ("inventory.issue", "INVENTORY", "Create stock issues"),
    ("inventory.adjust", "INVENTORY", "Create stock adjustments"),
    ("inventory.transfer", "INVENTORY", "Create stock transfers"),
    ("pos.access", "POS", "Access POS screen and checkout"),
    ("pos.discount", "POS", "Apply item or invoice discounts"),
    ("pos.void", "POS", "Void completed sales"),
    ("ar_ap.view", "AR_AP", "View accounts payable and receivable"),
    ("ar_ap.manage", "AR_AP", "Manage manual AR/AP entries"),
    ("ar_ap.pay", "AR_AP", "Record debt settlements and installments"),
    ("reports.view", "REPORTS", "View business reports"),
    ("reports.export", "REPORTS", "Export reports to Excel"),
    ("audit.view", "AUDIT", "View audit trail logs"),
    ("settings.manage", "SETTINGS", "Manage store profile and tax"),
    ("hardware.manage", "HARDWARE", "Configure POS printer and drawer"),
]


def provision_database(host="127.0.0.1", port=5432, user="LunaPOS", password="051120", dbname="lunapos_e2e_test"):
    """Connect to postgres maintenance DB and ensure the isolated test database exists."""
    conn = psycopg2.connect(host=host, port=port, user=user, password=password, dbname="postgres")
    conn.autocommit = True
    with conn.cursor() as cur:
        cur.execute("SELECT 1 FROM pg_database WHERE datname = %s", (dbname,))
        if not cur.fetchone():
            cur.execute(f'CREATE DATABASE "{dbname}"')
    conn.close()


def apply_schema(conn):
    """Executes extensions, 30 tables, all indexes, and 3 views."""
    with conn.cursor() as cur:
        cur.execute(DDL_EXTENSIONS)
        cur.execute(DDL_TABLES)
        cur.execute(DDL_INDEXES)
        cur.execute(DDL_VIEWS)
    conn.commit()


def apply_seeds(conn, default_admin_password="admin123"):
    """Seeds Super Admin role, all permissions, default user, store settings, and default location idempotently."""
    ph = PasswordHasher()
    hashed_pwd = ph.hash(default_admin_password)

    with conn.cursor() as cur:
        # 1. Super Admin Role
        cur.execute("""
            INSERT INTO roles (id, name, description, is_system)
            VALUES ('00000000-0000-0000-0000-000000000001', 'Super Admin', 'System Administrator with full access', TRUE)
            ON CONFLICT (name) DO UPDATE SET is_system = TRUE
            RETURNING id;
        """)
        row = cur.fetchone()
        super_admin_role_id = row["id"] if isinstance(row, dict) else row[0]

        # 2. Permissions & Role Permissions
        for code, module, desc in ALL_PERMISSIONS:
            cur.execute("""
                INSERT INTO permissions (code, module, description)
                VALUES (%s, %s, %s)
                ON CONFLICT (code) DO UPDATE SET module = EXCLUDED.module, description = EXCLUDED.description
                RETURNING id;
            """, (code, module, desc))
            p_row = cur.fetchone()
            perm_id = p_row["id"] if isinstance(p_row, dict) else p_row[0]

            cur.execute("""
                INSERT INTO role_permissions (role_id, permission_id)
                VALUES (%s, %s)
                ON CONFLICT (role_id, permission_id) DO NOTHING;
            """, (super_admin_role_id, perm_id))

        # 3. Default Admin User
        cur.execute("""
            INSERT INTO users (id, username, full_name, phone, email, password_hash, role_id, is_active, must_change_password)
            VALUES ('00000000-0000-0000-0000-000000000002', 'admin', 'Administrator', '08123456789', 'admin@lunapos.local',
                    %s, %s, TRUE, TRUE)
            ON CONFLICT (username) DO NOTHING;
        """, (hashed_pwd, super_admin_role_id))

        # 4. Store Settings
        cur.execute("""
            INSERT INTO store_settings (id, store_name, store_address, store_phone, tax_rate_percent, currency_code, receipt_header, receipt_footer)
            VALUES ('00000000-0000-0000-0000-000000000003', 'Luna Mart', 'Jl. Utama No. 1, Jakarta', '021-5551234', 11.00, 'IDR',
                    '*** LUNA MART ***', 'Terima Kasih atas Kunjungan Anda')
            ON CONFLICT (id) DO NOTHING;
        """)

        # 5. Default Storage Location (Toko Utama)
        cur.execute("""
            INSERT INTO storage_locations (id, name, location, description, is_default_pos, is_active)
            VALUES ('00000000-0000-0000-0000-000000000004', 'Toko Utama', 'Toko Lantai 1', 'Lokasi POS Utama Kasir', TRUE, TRUE)
            ON CONFLICT (id) DO UPDATE SET name = 'Toko Utama', is_default_pos = TRUE;
        """)

    conn.commit()


def truncate_transactional_tables(conn):
    """Cleanly resets DB to pristine seeded state between tests."""
    ph = PasswordHasher()
    admin_pwd_hash = ph.hash("admin123")
    with conn.cursor() as cur:
        cur.execute("""
            TRUNCATE TABLE
                debt_receivable_payments,
                debt_receivable_ledgers,
                sale_payments,
                sale_item_batch_allocations,
                sale_items,
                sales,
                stock_transfer_allocations,
                stock_transfer_items,
                stock_transfers,
                stock_adjustment_allocations,
                stock_adjustment_items,
                stock_adjustments,
                stock_issue_allocations,
                stock_issue_items,
                stock_issues,
                stock_receipt_items,
                stock_receipts,
                stock_movements,
                inventory_batches,
                product_units,
                products,
                audit_logs
            CASCADE;

            DELETE FROM storage_locations WHERE id <> '00000000-0000-0000-0000-000000000004';
            UPDATE storage_locations 
            SET name = 'Toko Utama', location = 'Toko Lantai 1', description = 'Lokasi POS Utama Kasir', is_default_pos = TRUE, is_active = TRUE
            WHERE id = '00000000-0000-0000-0000-000000000004';
            INSERT INTO storage_locations (id, name, location, description, is_default_pos, is_active)
            VALUES ('00000000-0000-0000-0000-000000000004', 'Toko Utama', 'Toko Lantai 1', 'Lokasi POS Utama Kasir', TRUE, TRUE)
            ON CONFLICT (id) DO UPDATE SET is_default_pos = TRUE, name = 'Toko Utama';
            DELETE FROM categories;
            DELETE FROM units;
            DELETE FROM users WHERE username <> 'admin';
            DELETE FROM role_permissions WHERE role_id IN (SELECT id FROM roles WHERE is_system = FALSE);
            DELETE FROM roles WHERE is_system = FALSE;

            UPDATE users 
            SET password_hash = %s, must_change_password = TRUE, is_active = TRUE, full_name = 'Administrator', phone = '08123456789'
            WHERE username = 'admin';

            INSERT INTO store_settings (id, store_name, store_address, store_phone, tax_rate_percent, currency_code, receipt_header, receipt_footer, default_printer_config)
            VALUES ('00000000-0000-0000-0000-000000000003', 'Luna Mart', 'Jl. Utama No. 1, Jakarta', '021-5551234', 11.00, 'IDR', '*** LUNA MART ***', 'Terima Kasih atas Kunjungan Anda', '{}'::jsonb)
            ON CONFLICT (id) DO UPDATE SET
                store_name = 'Luna Mart',
                store_address = 'Jl. Utama No. 1, Jakarta',
                store_phone = '021-5551234',
                tax_rate_percent = 11.00,
                currency_code = 'IDR',
                receipt_header = '*** LUNA MART ***',
                receipt_footer = 'Terima Kasih atas Kunjungan Anda',
                default_printer_config = '{}'::jsonb;
        """, (admin_pwd_hash,))
    conn.commit()


def reset_all_user_data(conn):
    """Truncates all user and master data, then reapplies idempotent seeds."""
    with conn.cursor() as cur:
        cur.execute("""
            TRUNCATE TABLE
                debt_receivable_payments,
                debt_receivable_ledgers,
                sale_payments,
                sale_item_batch_allocations,
                sale_items,
                sales,
                stock_transfer_allocations,
                stock_transfer_items,
                stock_transfers,
                stock_adjustment_allocations,
                stock_adjustment_items,
                stock_adjustments,
                stock_issue_allocations,
                stock_issue_items,
                stock_issues,
                stock_receipt_items,
                stock_receipts,
                stock_movements,
                inventory_batches,
                product_units,
                products,
                storage_locations,
                units,
                categories,
                audit_logs,
                users,
                role_permissions,
                roles,
                store_settings
            CASCADE;
        """)
    conn.commit()
    apply_seeds(conn)
