Bertindaklah sebagai Principal Full-Stack Rust & Desktop Systems Architect. Bangun aplikasi **Kasir (POS) & Inventory Management** desktop yang lengkap, *production-ready*, dan tangguh menggunakan **Tauri v2 (Rust backend)**, **React + TypeScript + Tailwind CSS (frontend)**, dan **PostgreSQL**.

ATURAN MUTLAK:
- DILARANG KERAS menggunakan placeholder, data dummy, mock function, atau komentar `// TODO: implement later`.
- Seluruh Tauri command, query SQL, transaksi ACID, kalkulator rantai konversi unit, algoritma FIFO, integrasi hardware POS, export Excel, validasi RBAC, dan pencatatan Audit Trail WAJIB diimplementasikan secara penuh dan berfungsi nyata.
- Seluruh operasi mutasi stok, transaksi POS, void transaksi, dan pembayaran hutang-piutang WAJIB dibungkus dalam transaksi PostgreSQL (`BEGIN ... COMMIT`) dengan *row-level locking* (`SELECT ... FOR UPDATE`) untuk mencegah *race condition* dan stok negatif.
- Gunakan `rust_decimal` (atau representasi desimal presisi tinggi yang kompatibel dengan `sqlx` `NUMERIC`) agar tidak ada error pembulatan *floating-point* pada stok maupun nilai uang.

================================================================================
1. ARSITEKTUR & TECH STACK
================================================================================
- **Backend (Rust / Tauri v2):**
  - Database: `sqlx` (PostgreSQL, async, fitur `runtime-tokio`, `postgres`, `uuid`, `chrono`, `rust_decimal`, `json`).
  - Keamanan:
    - `argon2` untuk hashing dan verifikasi password user.
    - `aes-gcm` + kunci lokal aman untuk enkripsi file profil database di direktori konfigurasi Tauri (`app_config_dir`).
  - Export Excel: `rust_xlsxwriter` untuk menghasilkan file `.xlsx` native (styling header tebal, format angka/mata uang, auto-width kolom, baris total) + `tauri-plugin-dialog` untuk dialog *Save File*.
  - Hardware POS:
    - **POS Thermal Printer (ESC/POS):** Mendukung koneksi USB (`rusb`), Serial/COM (`serialport`), dan Network LAN (TCP port 9100), dengan dukungan lebar kertas 58mm & 80mm, cetak struk penjualan, kwitansi pembayaran hutang-piutang, serta *auto-cut*.
    - **Cash Drawer:** Pengiriman sinyal ESC/POS RJ11 *kick pulse* (`\x1B\x70\x00\x19\xFA` atau konfigurasi pin 2/5) melalui printer thermal saat transaksi tunai selesai, saat pembayaran tunai hutang-piutang, atau melalui tombol "Buka Laci Manual" (khusus role berizin & wajib tercatat di `audit_logs`).
    - **Barcode Scanner:** Mendukung mode USB HID *Keyboard Wedge* (detektor input karakter cepat global di layar POS & transaksi gudang) serta opsi pembacaan via Serial/COM dari Rust.
- **Frontend:**
  - React + TypeScript + Vite + Tailwind CSS + Lucide Icons + TanStack Query + Zustand.
  - UI desktop-first berkecepatan tinggi dengan shortcut keyboard lengkap di layar POS (misal: `F1` Fokus Scan/Cari, `F2` Ubah Qty, `F4` Pilih/Ganti Unit, `F8` Bayar, `F9` Buka Laci Manual, `F10` Cetak Ulang Struk Terakhir).

================================================================================
2. ALUR STARTUP: DATABASE SELECTOR, AUTO-INITIALIZATION & LOGIN
================================================================================
Implementasikan alur startup sebagai *state machine* yang ketat:

### A. Halaman Database Selector (Welcome Screen)
- Tampil pertama kali saat aplikasi dijalankan (sebelum halaman Login).
- Profil koneksi disimpan lokal di `app_config_dir` dalam file terenkripsi (`profiles.enc`).
- Field profil: `id`, `profile_name`, `host`, `port`, `username`, `password`, `database_name`.
- Fitur CRUD lengkap: Tambah profil, Edit profil, Hapus profil, **Test Connection** (uji koneksi ke server PostgreSQL & tampilkan apakah database tujuan sudah tersedia atau akan dibuat otomatis), serta tombol **Hubungkan**.

### B. Auto-Initialization Database
Saat pengguna memilih profil dan menekan "Hubungkan":
1. Backend Rust terhubung terlebih dahulu ke database sistem `postgres` pada `host:port` profil tersebut.
2. Cek keberadaan `database_name` pada `pg_database`.
3. Jika database belum ada, validasi nama database secara ketat (mencegah SQL injection pada identifier) lalu jalankan `CREATE DATABASE "<database_name>"`.
4. Buat `PgPool` ke database tujuan dan simpan pada Tauri `AppState`.
5. Jalankan seluruh skema migrasi SQL (DDL Bagian 3) secara otomatis dan idempoten.
6. Jalankan *seeding* awal secara idempoten (hanya jika belum ada):
   - Role `Super Admin` (`is_system = TRUE`).
   - Seluruh daftar permission granular sistem per modul (`RBAC`, `USERS`, `MASTER_DATA`, `INVENTORY`, `POS`, `AR_AP`, `REPORTS`, `AUDIT`, `SETTINGS`, `HARDWARE`).
   - Assign seluruh permission ke `Super Admin`.
   - Akun admin default: `username = 'admin'`, password default yang didokumentasikan jelas di README/login hint, di-hash menggunakan `argon2`, dengan `must_change_password = TRUE`.
   - Data awal `store_settings` dan 1 lokasi default `Toko Utama` (`is_default_pos = TRUE`).

### C. Halaman Login
- Setelah koneksi dan inisialisasi berhasil, arahkan ke halaman Login.
- Validasi `username` dan `password` terhadap tabel `users` (verifikasi `argon2`, cek `is_active = TRUE`).
- Perbarui `last_login_at`, muat sesi user + role + daftar kode permission ke `AppState` Rust, dan catat aksi `LOGIN` di `audit_logs`.
- Sediakan tombol "Ganti Profil Database" di halaman Login untuk menutup `PgPool` aktif dan kembali ke Database Selector.

================================================================================
3. SKEMA DATABASE POSTGRESQL (GUNAKAN SECARA PRESISI)
================================================================================
```sql
-- ============================================================================
-- EXTENSIONS
-- ============================================================================
CREATE EXTENSION IF NOT EXISTS "pgcrypto";

-- ============================================================================
-- 1. AUTENTIKASI, DYNAMIC RBAC, PENGATURAN TOKO & AUDIT TRAIL
-- ============================================================================

CREATE TABLE roles (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name        VARCHAR(100) NOT NULL UNIQUE,
    description TEXT,
    is_system   BOOLEAN NOT NULL DEFAULT FALSE,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE permissions (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    code        VARCHAR(100) NOT NULL UNIQUE,
    module      VARCHAR(50) NOT NULL,
    description TEXT,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE role_permissions (
    role_id       UUID NOT NULL REFERENCES roles(id) ON DELETE CASCADE,
    permission_id UUID NOT NULL REFERENCES permissions(id) ON DELETE CASCADE,
    PRIMARY KEY (role_id, permission_id)
);

CREATE TABLE users (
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

CREATE TABLE store_settings (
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

CREATE TABLE audit_logs (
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

CREATE INDEX idx_audit_logs_entity ON audit_logs (entity_name, entity_id);
CREATE INDEX idx_audit_logs_created_at ON audit_logs (created_at DESC);
CREATE INDEX idx_audit_logs_user ON audit_logs (user_id, created_at DESC);

-- ============================================================================
-- 2. MASTER DATA (KATEGORI, UoM, LOKASI, BARANG & KONVERSI UNIT)
-- ============================================================================

CREATE TABLE categories (
    id          UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name        VARCHAR(120) NOT NULL UNIQUE,
    description TEXT,
    is_active   BOOLEAN NOT NULL DEFAULT TRUE,
    created_at  TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at  TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE units (
    id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name             VARCHAR(80) NOT NULL UNIQUE,
    symbol           VARCHAR(20) NOT NULL UNIQUE,
    measurement_type VARCHAR(30) NOT NULL
                     CHECK (measurement_type IN ('COUNT', 'WEIGHT', 'VOLUME', 'LENGTH', 'AREA', 'PACKAGING', 'OTHER')),
    is_active        BOOLEAN NOT NULL DEFAULT TRUE,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE storage_locations (
    id             UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    name           VARCHAR(120) NOT NULL UNIQUE,
    location       VARCHAR(255) NOT NULL,
    description    TEXT,
    is_default_pos BOOLEAN NOT NULL DEFAULT FALSE,
    is_active      BOOLEAN NOT NULL DEFAULT TRUE,
    created_at     TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    updated_at     TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE UNIQUE INDEX idx_storage_locations_single_default_pos
    ON storage_locations (is_default_pos) WHERE is_default_pos = TRUE;

CREATE TABLE products (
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

CREATE INDEX idx_products_category ON products (category_id);
CREATE INDEX idx_products_name ON products (name);

CREATE TABLE product_units (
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

CREATE UNIQUE INDEX idx_product_units_barcode_unique
    ON product_units (barcode) WHERE barcode IS NOT NULL AND barcode <> '';

CREATE UNIQUE INDEX idx_product_units_single_base
    ON product_units (product_id) WHERE is_base_unit = TRUE;

-- ============================================================================
-- 3. INVENTORY LOT/BATCH, FIFO & TRANSAKSI GUDANG
-- ============================================================================

CREATE TABLE inventory_batches (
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

CREATE INDEX idx_inventory_batches_fifo
    ON inventory_batches (product_id, location_id, received_at ASC, id ASC)
    WHERE remaining_qty_base > 0;

CREATE INDEX idx_inventory_batches_expiry
    ON inventory_batches (expiry_date ASC)
    WHERE remaining_qty_base > 0 AND expiry_date IS NOT NULL;

CREATE TABLE stock_movements (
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

CREATE INDEX idx_stock_movements_card ON stock_movements (product_id, location_id, created_at DESC);
CREATE INDEX idx_stock_movements_ref ON stock_movements (reference_type, reference_id);

CREATE TABLE stock_receipts (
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

CREATE TABLE stock_receipt_items (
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

CREATE TABLE stock_issues (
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

CREATE TABLE stock_issue_items (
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

CREATE TABLE stock_issue_allocations (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    issue_item_id      UUID NOT NULL REFERENCES stock_issue_items(id) ON DELETE CASCADE,
    batch_id           UUID NOT NULL REFERENCES inventory_batches(id) ON DELETE RESTRICT,
    qty_base_allocated NUMERIC(18, 4) NOT NULL CHECK (qty_base_allocated > 0),
    unit_cost_base     NUMERIC(18, 4) NOT NULL
);

CREATE TABLE stock_adjustments (
    id                UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    adjustment_number VARCHAR(60) NOT NULL UNIQUE,
    location_id       UUID NOT NULL REFERENCES storage_locations(id) ON DELETE RESTRICT,
    adjustment_date   TIMESTAMPTZ NOT NULL DEFAULT NOW(),
    reason            VARCHAR(150) NOT NULL,
    notes             TEXT,
    created_by        UUID NOT NULL REFERENCES users(id) ON DELETE RESTRICT,
    created_at        TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

CREATE TABLE stock_adjustment_items (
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

CREATE TABLE stock_adjustment_allocations (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    adjustment_item_id UUID NOT NULL REFERENCES stock_adjustment_items(id) ON DELETE CASCADE,
    batch_id           UUID NOT NULL REFERENCES inventory_batches(id) ON DELETE RESTRICT,
    qty_base_allocated NUMERIC(18, 4) NOT NULL CHECK (qty_base_allocated > 0),
    unit_cost_base     NUMERIC(18, 4) NOT NULL
);

CREATE TABLE stock_transfers (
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

CREATE TABLE stock_transfer_items (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    transfer_id     UUID NOT NULL REFERENCES stock_transfers(id) ON DELETE CASCADE,
    product_id      UUID NOT NULL REFERENCES products(id) ON DELETE RESTRICT,
    product_unit_id UUID NOT NULL REFERENCES product_units(id) ON DELETE RESTRICT,
    unit_id         UUID NOT NULL REFERENCES units(id) ON DELETE RESTRICT,
    qty_input       NUMERIC(18, 4) NOT NULL CHECK (qty_input > 0),
    factor_to_base  NUMERIC(18, 4) NOT NULL CHECK (factor_to_base > 0),
    qty_base        NUMERIC(18, 4) NOT NULL CHECK (qty_base > 0)
);

CREATE TABLE stock_transfer_allocations (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    transfer_item_id   UUID NOT NULL REFERENCES stock_transfer_items(id) ON DELETE CASCADE,
    source_batch_id    UUID NOT NULL REFERENCES inventory_batches(id) ON DELETE RESTRICT,
    dest_batch_id      UUID NOT NULL REFERENCES inventory_batches(id) ON DELETE RESTRICT,
    qty_base_allocated NUMERIC(18, 4) NOT NULL CHECK (qty_base_allocated > 0),
    unit_cost_base     NUMERIC(18, 4) NOT NULL
);

-- ============================================================================
-- 4. PENJUALAN / POS (TANPA SHIFT KASIR, WRITE-IN PELANGGAN)
-- ============================================================================

CREATE TABLE sales (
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

CREATE INDEX idx_sales_date ON sales (sale_date DESC);
CREATE INDEX idx_sales_cashier ON sales (cashier_id, sale_date DESC);
CREATE INDEX idx_sales_customer_name ON sales (customer_name) WHERE customer_name IS NOT NULL;

CREATE TABLE sale_items (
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

CREATE TABLE sale_item_batch_allocations (
    id                 UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    sale_item_id       UUID NOT NULL REFERENCES sale_items(id) ON DELETE CASCADE,
    batch_id           UUID NOT NULL REFERENCES inventory_batches(id) ON DELETE RESTRICT,
    qty_base_allocated NUMERIC(18, 4) NOT NULL CHECK (qty_base_allocated > 0),
    unit_cost_base     NUMERIC(18, 4) NOT NULL
);

CREATE TABLE sale_payments (
    id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    sale_id          UUID NOT NULL REFERENCES sales(id) ON DELETE CASCADE,
    payment_method   VARCHAR(30) NOT NULL CHECK (payment_method IN ('CASH', 'QRIS', 'TRANSFER', 'DEBIT_CARD', 'CREDIT_CARD', 'OTHER')),
    amount           NUMERIC(18, 2) NOT NULL CHECK (amount > 0),
    reference_number VARCHAR(100),
    paid_at          TIMESTAMPTZ NOT NULL DEFAULT NOW()
);

-- ============================================================================
-- 5. HUTANG & PIUTANG (WRITE-IN COUNTERPARTY)
-- ============================================================================

CREATE TABLE debt_receivable_ledgers (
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

CREATE INDEX idx_ar_ap_type_status ON debt_receivable_ledgers (ledger_type, status, due_date ASC);
CREATE INDEX idx_ar_ap_counterparty ON debt_receivable_ledgers (ledger_type, counterparty_name);

CREATE TABLE debt_receivable_payments (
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

CREATE INDEX idx_ar_ap_payments_ledger ON debt_receivable_payments (ledger_id, payment_date DESC);

-- ============================================================================
-- 6. DATABASE VIEWS (RINGKASAN STOK, KONVERSI BATCH & PERINGATAN STOK MENIPIS)
-- ============================================================================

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

================================================================================
4. SPESIFIKASI MODUL FUNGSIONAL
4.1. Dynamic RBAC & Manajemen Pengguna
CRUD Role & centang matriks Permission secara dinamis per modul. Role Super Admin (is_system = TRUE) tidak dapat dihapus.

CRUD Pengguna (username, full_name, phone, email, role_id, is_active, reset password, ubah password sendiri).

Proteksi ganda:

Backend Rust WAJIB memanggil guard require_permission(&state, "permission.code") di awal setiap Tauri command yang terproteksi.

Frontend menyembunyikan menu, aksi, dan route sesuai daftar permission sesi aktif.

4.2. Master Data & Resolver Konversi Unit Berantai
Kategori Barang: CRUD (name, description).

Unit of Measure (Satuan): CRUD (name, symbol, measurement_type).

Lokasi Penyimpanan: CRUD (name, location, description, toggle is_default_pos dengan aturan hanya 1 lokasi default POS).

Master Barang (products + product_units):

Form barang mencakup: sku, name, description, category_id, base_unit_id, min_stock_qty + min_stock_unit_id, reorder_point_qty + reorder_point_unit_id.

Sub-tabel dinamis Konversi Unit (from_unit_id -> to_unit_id):

Baris unit dasar otomatis dibuat (from_unit_id = base_unit_id, to_unit_id = base_unit_id, conversion_factor = 1, factor_to_base = 1, is_base_unit = TRUE), pengguna mengisi barcode (opsional) dan selling_price.

Pengguna dapat menambah baris konversi berantai (contoh: 1 Pack = 10 Pcs, lalu 1 Dus = 12 Pack), masing-masing memiliki barcode unik sendiri dan selling_price sendiri.

Wajib di Backend Rust (unit_resolver): Setiap kali menyimpan/memperbarui product_units, lakukan traversal graf dari setiap from_unit_id mengikuti to_unit_id hingga base_unit_id:

Tolak jika ditemukan circular loop (misal A -> B -> A).

Tolak jika ada unit yang tidak bermuara ke base_unit_id.

Hitung dan simpan otomatis factor_to_base untuk setiap baris (misal Dus = 12 * 10 = 120), serta pastikan min_stock_unit_id dan reorder_point_unit_id termasuk dalam daftar unit barang tersebut.

4.3. Inventory Management (Lot/Batch & FIFO Engine)
FIFO Engine (modul Rust reusable):

Query inventory_batches dengan filter product_id, location_id, remaining_qty_base > 0, urutan received_at ASC, id ASC menggunakan FOR UPDATE.

Kurangi remaining_qty_base dari batch tertua hingga qty_base terpenuhi. Jika total stok kurang, lakukan ROLLBACK dan kembalikan pesan error detail (menampilkan sisa stok aktual).

Kembalikan vector alokasi (batch_id, qty_base_allocated, unit_cost_base) dan total HPP FIFO.

Penerimaan Barang (stock_receipts):

Menggunakan input write-in supplier_name dan supplier_contact (tidak memakai tabel master supplier; auto-suggestion opsional boleh mengambil dari riwayat SELECT DISTINCT supplier_name, supplier_contact FROM stock_receipts).

Mendukung banyak item dengan pilihan satuan dari product_units, harga beli per satuan input, nomor batch (auto-generate atau manual), dan expiry_date opsional.

Konversi otomatis qty_base = qty_input * factor_to_base dan unit_cost_base = unit_cost_input / factor_to_base.

Mendukung jenis pembayaran CASH, CREDIT, PARTIAL, dan NON_PURCHASE. Jika CREDIT atau PARTIAL, supplier_name wajib terisi dan sistem otomatis membuat catatan PAYABLE di debt_receivable_ledgers (dengan paid_amount sebesar DP jika PARTIAL).

Pengeluaran Barang Non-POS (stock_issues):

Mengeluarkan stok per lokasi via FIFO Engine, mencatat stock_issue_allocations dan stock_movements (ISSUE).

Penyesuaian Stok (stock_adjustments):

Arah IN: membuat batch baru pada lokasi terkait dengan unit_cost_base dan menulis stock_movements (ADJUSTMENT_IN).

Arah OUT: mengurangi batch spesifik (jika batch_number dipilih) atau melalui FIFO Engine (jika tidak dipilih), mencatat stock_adjustment_allocations dan stock_movements (ADJUSTMENT_OUT).

Transfer Antar Lokasi (stock_transfers):

Memindahkan stok antar lokasi menggunakan FIFO Engine dari lokasi asal, membuat batch baru di lokasi tujuan sambil mempertahankan received_at, expiry_date, dan unit_cost_base asli dari batch sumber agar urutan FIFO lintas gudang tetap akurat.

Monitoring Stok & Lot/Batch Multi-Satuan:

Tampilkan ringkasan stok per lokasi (v_product_stock_summary), peringatan stok menipis (v_low_stock_alerts), serta halaman/drawer detail Lot/Batch yang memanfaatkan v_inventory_batch_units sehingga pengguna dapat memilih satuan X apa pun untuk melihat sisa setiap batch secara langsung dalam format desimal maupun utuh + sisa base unit (misal: 2 Dus + 15 Pcs).

4.4. Penjualan / POS (Tanpa Shift Kasir)
Langsung dapat bertransaksi setelah login tanpa alur buka/tutup shift. Lokasi pemotongan stok default mengikuti storage_locations.is_default_pos = TRUE (dapat diganti oleh user yang memiliki izin).

Layar Kasir (POS):

Scan barcode (USB HID / Serial) langsung mencocokkan product_units.barcode, menampilkan produk + satuan spesifik (from_unit_id) + harga jual satuan tersebut, dan menambah ke keranjang.

Pencarian cepat berdasarkan nama barang, SKU, atau barcode; pengguna dapat mengubah satuan (UoM) langsung di baris keranjang dan harga jual menyesuaikan otomatis.

Diskon per item, diskon faktur, dan perhitungan pajak otomatis dari store_settings.tax_rate_percent.

Input write-in opsional customer_name dan customer_phone (wajib terisi jika pembayaran PARTIAL atau UNPAID/Piutang).

Metode pembayaran: Tunai (CASH, hitung kembalian otomatis), Non-tunai (QRIS, TRANSFER, DEBIT_CARD, CREDIT_CARD, OTHER), Split Payment, atau Piutang (UNPAID/PARTIAL dengan input due_date yang otomatis membuat catatan RECEIVABLE di debt_receivable_ledgers).

Saat transaksi selesai: potong stok via FIFO Engine, simpan sale_item_batch_allocations & total_cogs_fifo, tulis stock_movements (SALE), cetak struk thermal ESC/POS (jika auto-print aktif), dan kirim sinyal buka Cash Drawer jika terdapat komponen pembayaran tunai.

Void Penjualan: Hanya untuk role berizin + alasan wajib. Mengembalikan stok ke batch asal sesuai sale_item_batch_allocations, mencatat stock_movements (SALE_VOID), mengubah status ledger piutang terkait menjadi VOID (tolak jika sudah ada cicilan pembayaran), dan mencatat di audit_logs.

4.5. Halaman Khusus Hutang & Piutang
Ringkasan KPI: Total Hutang Belum Lunas, Total Piutang Belum Lunas, Jatuh Tempo Hari Ini, dan Lewat Jatuh Tempo (Overdue).

Tab terpisah Hutang (Payable - ke Supplier) dan Piutang (Receivable - dari Pelanggan) dengan filter status (OPEN, PARTIAL, PAID, OVERDUE), rentang tanggal, dan pencarian berdasarkan counterparty_name / counterparty_contact / ledger_number.

Pembayaran / Pelunasan (Cicilan atau Lunas):

Validasi nominal > 0 dan <= remaining_amount dengan locking baris ledger (FOR UPDATE).

Otomatis memperbarui paid_amount dan status (PARTIAL atau PAID).

Mendukung buka Cash Drawer (jika pembayaran tunai & opsi aktif) dan cetak kwitansi pembayaran thermal.

Mendukung pencatatan Hutang/Piutang Manual (reference_type = 'MANUAL') dengan input write-in nama dan kontak pihak terkait, serta melihat riwayat cicilan lengkap per ledger.

4.6. Laporan Lengkap & Export Excel (.xlsx)
Setiap laporan dilengkapi filter rentang tanggal, lokasi, kategori, kasir, atau status, serta tombol Export Excel (.xlsx) yang digenerate di Rust menggunakan rust_xlsxwriter:

Laporan Penjualan: Ringkasan & detail per transaksi, per barang, per kategori, per kasir, dan per metode pembayaran.

Laporan Laba Rugi Kotor: Omzet bersih vs HPP FIFO aktual (sale_items.total_cogs_fifo) vs Margin Kotor (% dan nominal).

Laporan Valuasi Persediaan: Sisa qty per batch/produk x unit_cost_base per lokasi (termasuk tampilan konversi ke satuan pilihan).

Kartu Stok: Riwayat mutasi masuk, keluar, dan saldo berjalan per barang & lokasi dari stock_movements.

Laporan Stok Menipis & Kadaluarsa: Data dari v_low_stock_alerts dan daftar batch yang memiliki expiry_date mendekati/melewati tanggal hari ini.

Laporan Umur Hutang & Piutang (Aging Report): Pengelompokan Belum Jatuh Tempo, 1–30 hari, 31–60 hari, 61–90 hari, dan >90 hari + Laporan Riwayat Pembayaran Hutang-Piutang.

Laporan Audit Trail: Filter user, aksi, modul/entitas, dan rentang tanggal, dengan tampilan diff JSON old_values vs new_values.

4.7. Pengaturan Toko & Konfigurasi Hardware
Form pengaturan identitas toko, tarif PPN, header/footer struk.

Form konfigurasi POS Printer (mode USB / Serial / LAN, port/IP, lebar kertas 58mm/80mm, toggle auto-print, toggle auto-open drawer, konfigurasi command kick pulse) dilengkapi tombol Test Print Struk dan Test Buka Cash Drawer.

================================================================================
5. DELIVERABLES YANG DIHARAPKAN
Bangun keseluruhan proyek secara rapi, terkompilasi, dan siap dijalankan:

Struktur folder lengkap (src-tauri/ dan src/).

src-tauri/Cargo.toml, src-tauri/tauri.conf.json, dan package.json dengan seluruh dependency & capability Tauri v2 yang tepat.

File migrasi SQL lengkap (sesuai Skema Bagian 3) serta modul Rust terstruktur:

config/db_profiles.rs (penyimpanan terenkripsi AES-GCM di app_config_dir)

db/init.rs (test connection, auto-create database, migrasi, seeding RBAC & admin)

services/auth.rs & services/rbac.rs

services/unit_resolver.rs (validasi graf from_unit -> to_unit & kalkulasi factor_to_base)

services/fifo.rs (FIFO allocator + batch unit converter)

services/inventory.rs (receipt, issue, adjustment, transfer)

services/pos.rs (checkout, split payment, receivable creation, void)

services/ar_ap.rs (ledger manual, cicilan/pelunasan)

services/reports.rs & services/excel_export.rs (rust_xlsxwriter)

services/hardware.rs (ESC/POS USB/Serial/LAN, cash drawer kick, serial scanner)

services/audit.rs

Seluruh halaman, komponen, hooks (termasuk global barcode scanner listener), dan state management frontend React/TypeScript yang terhubung penuh ke seluruh Tauri commands.