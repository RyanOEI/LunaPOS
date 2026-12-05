use lunapos_lib::app_state::AppState;
use lunapos_lib::commands::auth_cmd::change_password_with_state;
use lunapos_lib::commands::settings_cmd::update_store_settings_service;
use lunapos_lib::db::init::initialize_database;
use lunapos_lib::error::AppError;
use lunapos_lib::models::ar_ap::ArApManualInput;
use lunapos_lib::models::auth::{
    ChangePasswordRequest, DatabaseProfile, LoginRequest, RoleCreateInput, RoleUpdateInput,
    StoreSettingsInput, UserCreateInput, UserUpdateInput,
};
use lunapos_lib::models::inventory::{
    StockAdjustmentInput, StockAdjustmentItemInput, StockIssueInput, StockIssueItemInput,
    StockReceiptInput, StockReceiptItemInput,
};
use lunapos_lib::models::master::{
    CategoryInput, ProductCreateInput, ProductUnitInput, ProductUpdateInput, StorageLocationInput,
    UnitInput,
};
use lunapos_lib::models::pos::{
    PosCheckoutInput, PosCheckoutItemInput, PosPaymentInput, PosSaleFilter,
};
use lunapos_lib::models::reports::{AuditTrailFilter, ReportFilter};
use lunapos_lib::services::excel_exporter::export_report_excel;
use lunapos_lib::services::master_service::{
    category_create, category_update, location_create, product_create, product_update, unit_create,
    unit_update,
};
use lunapos_lib::services::pos_service::{
    checkout, get_products_by_ids, list_sales, search_products,
};
use lunapos_lib::services::rbac_service::{
    permission_list, role_create, role_update, user_create, user_update,
};
use lunapos_lib::services::report_service::{audit_trail_report, sales_report};
use lunapos_lib::services::warehouse_service::{create_adjustment, create_issue, create_receipt};
use lunapos_lib::services::{ar_ap_service, auth_service};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use sqlx::postgres::PgConnectOptions;
use sqlx::{ConnectOptions, Connection, PgPool};
use uuid::Uuid;

async fn setup_test_db() -> (PgPool, DatabaseProfile, String) {
    let test_db_name = format!("lunapos_test_t5_{}", Uuid::new_v4().simple());
    let profile = DatabaseProfile {
        id: Uuid::new_v4(),
        profile_name: "Test Tier 5 Profile".to_string(),
        host: "127.0.0.1".to_string(),
        port: 5432,
        username: "LunaPOS".to_string(),
        password: "051120".to_string(),
        database_name: test_db_name.clone(),
    };

    let (pool, status) = initialize_database(&profile)
        .await
        .expect("Database initialization failed");
    assert!(status.database_created);
    assert!(status.seeded);

    (pool, profile, test_db_name)
}

async fn teardown_test_db(pool: PgPool, profile: DatabaseProfile, test_db_name: String) {
    pool.close().await;

    let system_opts = PgConnectOptions::new()
        .host(&profile.host)
        .port(profile.port)
        .username(&profile.username)
        .password(&profile.password)
        .database("postgres");

    if let Ok(mut sys_conn) = system_opts.connect().await {
        let drop_sql = format!("DROP DATABASE IF EXISTS \"{}\" WITH (FORCE)", test_db_name);
        let _ = sqlx::query(&drop_sql).execute(&mut sys_conn).await;
        let _ = sys_conn.close().await;
    }
}

async fn get_default_location_id(pool: &PgPool) -> Uuid {
    sqlx::query_scalar("SELECT id FROM storage_locations WHERE is_default_pos = TRUE LIMIT 1")
        .fetch_one(pool)
        .await
        .expect("Default POS location must exist")
}

async fn admin_id(pool: &PgPool) -> Uuid {
    auth_service::login(
        pool,
        LoginRequest {
            username: "admin".to_string(),
            password: "admin".to_string(),
        },
    )
    .await
    .expect("Admin login must succeed")
    .user_id
}

// ============================================================================
// T5-01: Exact POS product stock lookup beyond LIMIT 50 search window
// ============================================================================
#[tokio::test]
async fn test_tier5_pos_stock_sync_exact_lookup_beyond_50_matching_skus() {
    let (pool, profile, db_name) = setup_test_db().await;
    let uid = admin_id(&pool).await;

    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Dairy".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Pieces T5".to_string(),
            symbol: "PcsT5".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let loc_b = location_create(
        &pool,
        StorageLocationInput {
            name: "Gudang Cabang B".to_string(),
            location: "Lantai 2".to_string(),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    // Seed 55 products matching "MILK-X" alphabetically ahead of "Zeta Milk Target"
    for i in 1..=55 {
        product_create(
            &pool,
            ProductCreateInput {
                sku: format!("MILK-X-{:02}", i),
                name: format!("Alpha Milk {:02}", i),
                description: None,
                category_id: cat.id,
                base_unit_id: u_pcs.id,
                min_stock_qty: dec!(0),
                min_stock_unit_id: u_pcs.id,
                reorder_point_qty: dec!(0),
                reorder_point_unit_id: u_pcs.id,
                units: vec![ProductUnitInput {
                    id: None,
                    from_unit_id: u_pcs.id,
                    to_unit_id: u_pcs.id,
                    conversion_factor: dec!(1),
                    barcode: None,
                    selling_price: dec!(10000),
                    is_base_unit: true,
                }],
            },
        )
        .await
        .unwrap();
    }

    let target = product_create(
        &pool,
        ProductCreateInput {
            sku: "MILK-X".to_string(),
            name: "Zeta Milk Target".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_pcs.id,
            min_stock_qty: dec!(0),
            min_stock_unit_id: u_pcs.id,
            reorder_point_qty: dec!(0),
            reorder_point_unit_id: u_pcs.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: u_pcs.id,
                to_unit_id: u_pcs.id,
                conversion_factor: dec!(1),
                barcode: Some("899000555111".to_string()),
                selling_price: dec!(12500),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();

    // Receive 42 units at loc_b (while default POS loc has 0)
    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("Supplier Dairy".to_string()),
            supplier_contact: None,
            location_id: loc_b.id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(420000),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: target.product.id,
                product_unit_id: target.units[0].id,
                unit_id: u_pcs.id,
                qty_input: dec!(42),
                unit_cost_input: dec!(10000),
                line_total_input: None,
                batch_number: "B-MILK-LOCB".to_string(),
                expiry_date: None,
            }],
        },
        uid,
    )
    .await
    .unwrap();

    // Substring search truncates at 50 and omits "Zeta Milk Target"
    let search_res = search_products(&pool, Some("MILK-X".to_string()), Some(loc_b.id))
        .await
        .unwrap();
    assert_eq!(search_res.len(), 50);
    assert!(
        !search_res.iter().any(|p| p.product_id == target.product.id),
        "pos_search_products LIMIT 50 should omit target behind 55 Alpha products"
    );

    // Exact ID lookup returns exact available_qty_base at Location B (and 0 at default loc)
    let default_loc = get_default_location_id(&pool).await;
    let exact_loc_b = get_products_by_ids(&pool, vec![target.product.id], Some(loc_b.id))
        .await
        .unwrap();
    assert_eq!(exact_loc_b.len(), 1);
    assert_eq!(exact_loc_b[0].product_id, target.product.id);
    assert_eq!(exact_loc_b[0].available_qty_base, dec!(42));

    let exact_default = get_products_by_ids(&pool, vec![target.product.id], Some(default_loc))
        .await
        .unwrap();
    assert_eq!(exact_default.len(), 1);
    assert_eq!(exact_default[0].available_qty_base, dec!(0));

    // Empty ID list is a clean no-op
    assert!(get_products_by_ids(&pool, vec![], Some(loc_b.id))
        .await
        .unwrap()
        .is_empty());

    teardown_test_db(pool, profile, db_name).await;
}

// ============================================================================
// T5-06: Stale session rejected after user deactivation & role permission revoke
// ============================================================================
#[tokio::test]
async fn test_tier5_stale_session_rejected_after_user_deactivation_and_role_revoke() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin = auth_service::login(
        &pool,
        LoginRequest {
            username: "admin".to_string(),
            password: "admin".to_string(),
        },
    )
    .await
    .unwrap();

    let perms = permission_list(&pool).await.unwrap();
    let pos_access_id = perms.iter().find(|p| p.code == "pos.access").unwrap().id;
    let master_view_id = perms.iter().find(|p| p.code == "master.view").unwrap().id;

    let role = role_create(
        &pool,
        admin.user_id,
        &admin.username,
        RoleCreateInput {
            name: "Mutable Cashier".to_string(),
            description: None,
            permission_ids: vec![pos_access_id, master_view_id],
        },
    )
    .await
    .unwrap();

    let user = user_create(
        &pool,
        admin.user_id,
        &admin.username,
        UserCreateInput {
            username: "cashier_t5".to_string(),
            full_name: "Cashier T5".to_string(),
            phone: None,
            email: None,
            password: "password123".to_string(),
            role_id: role.id,
            is_active: Some(true),
            must_change_password: Some(false),
        },
    )
    .await
    .unwrap();

    let session = auth_service::login(
        &pool,
        LoginRequest {
            username: "cashier_t5".to_string(),
            password: "password123".to_string(),
        },
    )
    .await
    .unwrap();

    let state = AppState::new(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    state.set_pool(Some(pool.clone())).await;
    state.set_session(Some(session)).await;

    // Initially allowed
    assert!(state.require_permission("pos.access").await.is_ok());

    // (a) Revoke pos.access from role while leaving master.view
    role_update(
        &pool,
        admin.user_id,
        &admin.username,
        role.id,
        RoleUpdateInput {
            name: "Mutable Cashier".to_string(),
            description: None,
            permission_ids: vec![master_view_id],
        },
    )
    .await
    .unwrap();

    let err_revoked = state.require_permission("pos.access").await.unwrap_err();
    assert!(
        matches!(err_revoked, AppError::PermissionDenied(_)),
        "Expected PermissionDenied after role revoke, got {:?}",
        err_revoked
    );
    assert!(state.require_any_permission(&["pos.access", "master.view"]).await.is_ok());
    assert!(matches!(
        state.require_any_permission(&["pos.access", "pos.void"]).await,
        Err(AppError::PermissionDenied(_))
    ));

    // (b) Restore role permission, then deactivate the user
    role_update(
        &pool,
        admin.user_id,
        &admin.username,
        role.id,
        RoleUpdateInput {
            name: "Mutable Cashier".to_string(),
            description: None,
            permission_ids: vec![pos_access_id, master_view_id],
        },
    )
    .await
    .unwrap();
    assert!(state.require_permission("pos.access").await.is_ok());

    user_update(
        &pool,
        admin.user_id,
        &admin.username,
        user.id,
        UserUpdateInput {
            full_name: "Cashier T5".to_string(),
            phone: None,
            email: None,
            role_id: role.id,
            is_active: false,
        },
    )
    .await
    .unwrap();

    let err_deactivated = state.require_permission("pos.access").await.unwrap_err();
    assert!(
        matches!(err_deactivated, AppError::Auth(_)),
        "Expected Auth error after user deactivation, got {:?}",
        err_deactivated
    );
    assert!(
        state.get_session().await.is_none(),
        "Deactivated session must be cleared from AppState"
    );

    teardown_test_db(pool, profile, db_name).await;
}

// ============================================================================
// T5-07: ILIKE wildcard characters (%, _, \) treated literally across search APIs
// ============================================================================
#[tokio::test]
async fn test_tier5_ilike_wildcard_characters_treated_literally() {
    let (pool, profile, db_name) = setup_test_db().await;
    let uid = admin_id(&pool).await;
    let default_loc = get_default_location_id(&pool).await;

    update_store_settings_service(
        &pool,
        uid,
        "admin",
        StoreSettingsInput {
            store_name: "LunaPOS T5".to_string(),
            store_address: None,
            store_phone: None,
            currency_code: "IDR".to_string(),
            receipt_header: None,
            receipt_footer: None,
            default_printer_config: None,
        },
    )
    .await
    .unwrap();

    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Groceries T5".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Unit T5".to_string(),
            symbol: "UT5".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let p_pct = product_create(
        &pool,
        ProductCreateInput {
            sku: "PCT_1".to_string(),
            name: "Promo 50% Sugar".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_pcs.id,
            min_stock_qty: dec!(0),
            min_stock_unit_id: u_pcs.id,
            reorder_point_qty: dec!(0),
            reorder_point_unit_id: u_pcs.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: u_pcs.id,
                to_unit_id: u_pcs.id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(10000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();

    let p_plain = product_create(
        &pool,
        ProductCreateInput {
            sku: "PLN-2".to_string(),
            name: "Plain 5000 Sugar".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_pcs.id,
            min_stock_qty: dec!(0),
            min_stock_unit_id: u_pcs.id,
            reorder_point_qty: dec!(0),
            reorder_point_unit_id: u_pcs.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: u_pcs.id,
                to_unit_id: u_pcs.id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(10000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();

    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("Supplier A".to_string()),
            supplier_contact: None,
            location_id: default_loc,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(100000),
            notes: None,
            items: vec![
                StockReceiptItemInput {
                    product_id: p_pct.product.id,
                    product_unit_id: p_pct.units[0].id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(10),
                    unit_cost_input: dec!(5000),
                    line_total_input: None,
                    batch_number: "B-PCT".to_string(),
                    expiry_date: None,
                },
                StockReceiptItemInput {
                    product_id: p_plain.product.id,
                    product_unit_id: p_plain.units[0].id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(10),
                    unit_cost_input: dec!(5000),
                    line_total_input: None,
                    batch_number: "B-PLN".to_string(),
                    expiry_date: None,
                },
            ],
        },
        uid,
    )
    .await
    .unwrap();

    // Checkout one sale for Promo 50% Sugar (customer "Buyer 50%") and one for Plain 5000 Sugar ("Buyer 5000")
    let sale_pct = checkout(
        &pool,
        PosCheckoutInput {
            location_id: default_loc,
            customer_name: Some("Buyer 50%".to_string()),
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: p_pct.product.id,
                product_unit_id: p_pct.units[0].id,
                unit_id: u_pcs.id,
                qty_input: dec!(1),
                unit_price: dec!(10000),
                discount_amount: dec!(0),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "CASH".to_string(),
                amount: dec!(10000),
                reference_number: None,
            }],
        },
        uid,
    )
    .await
    .unwrap();

    let _sale_plain = checkout(
        &pool,
        PosCheckoutInput {
            location_id: default_loc,
            customer_name: Some("Buyer 5000".to_string()),
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: p_plain.product.id,
                product_unit_id: p_plain.units[0].id,
                unit_id: u_pcs.id,
                qty_input: dec!(1),
                unit_price: dec!(10000),
                discount_amount: dec!(0),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "CASH".to_string(),
                amount: dec!(10000),
                reference_number: None,
            }],
        },
        uid,
    )
    .await
    .unwrap();

    // Manual AR/AP ledgers: one with "50%", one with "5000"
    let ledger_pct = ar_ap_service::create_manual_ledger(
        &pool,
        ArApManualInput {
            ledger_type: "RECEIVABLE".to_string(),
            counterparty_name: "Toko Diskon 50%".to_string(),
            counterparty_contact: None,
            issue_date: None,
            due_date: None,
            total_amount: dec!(50000),
            notes: None,
        },
        uid,
    )
    .await
    .unwrap();

    let _ledger_plain = ar_ap_service::create_manual_ledger(
        &pool,
        ArApManualInput {
            ledger_type: "RECEIVABLE".to_string(),
            counterparty_name: "Toko Diskon 5000".to_string(),
            counterparty_contact: None,
            issue_date: None,
            due_date: None,
            total_amount: dec!(50000),
            notes: None,
        },
        uid,
    )
    .await
    .unwrap();

    // 1. pos_service::search_products("50%") returns ONLY "Promo 50% Sugar", and "_____" returns 0
    let prod_50pct = search_products(&pool, Some("50%".to_string()), Some(default_loc))
        .await
        .unwrap();
    assert_eq!(prod_50pct.len(), 1);
    assert_eq!(prod_50pct[0].product_id, p_pct.product.id);

    let prod_underscores = search_products(&pool, Some("_____".to_string()), Some(default_loc))
        .await
        .unwrap();
    assert!(prod_underscores.is_empty());

    let prod_pct_underscore = search_products(&pool, Some("PCT_1".to_string()), Some(default_loc))
        .await
        .unwrap();
    assert_eq!(prod_pct_underscore.len(), 1);
    assert_eq!(prod_pct_underscore[0].product_id, p_pct.product.id);

    // 2. pos_service::list_sales("50%") returns ONLY sale_pct
    let sales_50pct = list_sales(
        &pool,
        PosSaleFilter {
            search: Some("50%".to_string()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(sales_50pct.len(), 1);
    assert_eq!(sales_50pct[0].id, sale_pct.sale_id);

    // 3. report_service::sales_report("50%") returns ONLY sale_pct
    let rep_50pct = sales_report(
        &pool,
        ReportFilter {
            search: Some("50%".to_string()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(rep_50pct.total_sales_count, 1);
    assert_eq!(rep_50pct.items[0].sale_id, sale_pct.sale_id);

    // 4. ar_ap_service::list_ledgers_filtered("50%") returns ONLY ledger_pct
    let ar_50pct = ar_ap_service::list_ledgers_filtered(
        &pool,
        None,
        None,
        Some("50%".to_string()),
        None,
        None,
    )
    .await
    .unwrap();
    assert_eq!(ar_50pct.len(), 1);
    assert_eq!(ar_50pct[0].id, ledger_pct.id);

    // 5. report_service::audit_trail_report("%") does NOT dump all audit logs
    let audit_pct = audit_trail_report(
        &pool,
        AuditTrailFilter {
            search: Some("%".to_string()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(audit_pct.total_count, 0);

    let audit_underscores = audit_trail_report(
        &pool,
        AuditTrailFilter {
            search: Some("________".to_string()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(audit_underscores.total_count, 0);

    teardown_test_db(pool, profile, db_name).await;
}

// ============================================================================
// T5-08: VARCHAR(n) max-length checks return AppError::Validation (not Database)
// ============================================================================
#[tokio::test]
async fn test_tier5_varchar_max_length_returns_validation_not_database_error() {
    let (pool, profile, db_name) = setup_test_db().await;
    let uid = admin_id(&pool).await;

    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Varchar Cat".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    // Unit name (80) & symbol (20): exact boundary n succeeds, n+1 returns Validation
    let exact_unit = unit_create(
        &pool,
        UnitInput {
            name: "N".repeat(80),
            symbol: "S".repeat(20),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .expect("Exact 80-char name and 20-char symbol must succeed");

    let err_unit_name = unit_create(
        &pool,
        UnitInput {
            name: "N".repeat(81),
            symbol: "SYM1".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err_unit_name, AppError::Validation(_)));

    let err_unit_sym = unit_create(
        &pool,
        UnitInput {
            name: "Valid Unit Name".to_string(),
            symbol: "S".repeat(21),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err_unit_sym, AppError::Validation(_)));

    let err_unit_upd_sym = unit_update(
        &pool,
        exact_unit.id,
        UnitInput {
            name: "Valid Unit Name".to_string(),
            symbol: "S".repeat(21),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err_unit_upd_sym, AppError::Validation(_)));

    // Category name (120) with multi-byte UTF-8 chars (e.g. 'é' is 2 bytes, 1 char)
    let ok_utf8_cat = category_create(
        &pool,
        CategoryInput {
            name: "é".repeat(120),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .expect("120 UTF-8 chars must fit in VARCHAR(120)");

    let err_cat_121 = category_update(
        &pool,
        ok_utf8_cat.id,
        CategoryInput {
            name: "C".repeat(121),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err_cat_121, AppError::Validation(_)));

    // StorageLocation name (120) & location (255)
    let _ok_loc = location_create(
        &pool,
        StorageLocationInput {
            name: "L".repeat(120),
            location: "A".repeat(255),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .expect("Exact 120-char name and 255-char location must succeed");

    let err_loc_name = location_create(
        &pool,
        StorageLocationInput {
            name: "L".repeat(121),
            location: "Valid".to_string(),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err_loc_name, AppError::Validation(_)));

    let err_loc_addr = location_create(
        &pool,
        StorageLocationInput {
            name: "Valid Loc Name".to_string(),
            location: "A".repeat(256),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err_loc_addr, AppError::Validation(_)));

    // Product sku (80), name (200), barcode (100)
    let ok_prod = product_create(
        &pool,
        ProductCreateInput {
            sku: "K".repeat(80),
            name: "P".repeat(200),
            description: None,
            category_id: cat.id,
            base_unit_id: exact_unit.id,
            min_stock_qty: dec!(0),
            min_stock_unit_id: exact_unit.id,
            reorder_point_qty: dec!(0),
            reorder_point_unit_id: exact_unit.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: exact_unit.id,
                to_unit_id: exact_unit.id,
                conversion_factor: dec!(1),
                barcode: Some("B".repeat(100)),
                selling_price: dec!(1000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .expect("Exact 80-char SKU, 200-char name, 100-char barcode must succeed");

    let err_sku = product_create(
        &pool,
        ProductCreateInput {
            sku: "K".repeat(81),
            name: "Valid".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: exact_unit.id,
            min_stock_qty: dec!(0),
            min_stock_unit_id: exact_unit.id,
            reorder_point_qty: dec!(0),
            reorder_point_unit_id: exact_unit.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: exact_unit.id,
                to_unit_id: exact_unit.id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(1000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err_sku, AppError::Validation(_)));

    let err_pname = product_create(
        &pool,
        ProductCreateInput {
            sku: "VALID-SKU".to_string(),
            name: "P".repeat(201),
            description: None,
            category_id: cat.id,
            base_unit_id: exact_unit.id,
            min_stock_qty: dec!(0),
            min_stock_unit_id: exact_unit.id,
            reorder_point_qty: dec!(0),
            reorder_point_unit_id: exact_unit.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: exact_unit.id,
                to_unit_id: exact_unit.id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(1000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err_pname, AppError::Validation(_)));

    let err_barcode = product_update(
        &pool,
        ok_prod.product.id,
        ProductUpdateInput {
            sku: "K".repeat(80),
            name: "P".repeat(200),
            description: None,
            category_id: cat.id,
            base_unit_id: exact_unit.id,
            min_stock_qty: dec!(0),
            min_stock_unit_id: exact_unit.id,
            reorder_point_qty: dec!(0),
            reorder_point_unit_id: exact_unit.id,
            is_active: true,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: exact_unit.id,
                to_unit_id: exact_unit.id,
                conversion_factor: dec!(1),
                barcode: Some("B".repeat(101)),
                selling_price: dec!(1000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err_barcode, AppError::Validation(_)));

    // Manual AR/AP counterparty_name (150)
    let _ok_ar = ar_ap_service::create_manual_ledger(
        &pool,
        ArApManualInput {
            ledger_type: "RECEIVABLE".to_string(),
            counterparty_name: "C".repeat(150),
            counterparty_contact: Some("X".repeat(100)),
            issue_date: None,
            due_date: None,
            total_amount: dec!(10000),
            notes: None,
        },
        uid,
    )
    .await
    .expect("Exact 150-char counterparty_name and 100-char contact must succeed");

    let err_ar = ar_ap_service::create_manual_ledger(
        &pool,
        ArApManualInput {
            ledger_type: "RECEIVABLE".to_string(),
            counterparty_name: "C".repeat(151),
            counterparty_contact: None,
            issue_date: None,
            due_date: None,
            total_amount: dec!(10000),
            notes: None,
        },
        uid,
    )
    .await
    .unwrap_err();
    assert!(matches!(err_ar, AppError::Validation(_)));

    teardown_test_db(pool, profile, db_name).await;
}

// ============================================================================
// T5-09: product_create & product_update reject inactive category & inactive units
// ============================================================================
#[tokio::test]
async fn test_tier5_product_rejects_inactive_category_and_inactive_units() {
    let (pool, profile, db_name) = setup_test_db().await;

    let active_cat = category_create(
        &pool,
        CategoryInput {
            name: "Active Cat T5".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let inactive_cat = category_create(
        &pool,
        CategoryInput {
            name: "Inactive Cat T5".to_string(),
            description: None,
            is_active: Some(false),
        },
    )
    .await
    .unwrap();

    let active_unit = unit_create(
        &pool,
        UnitInput {
            name: "Active Pcs".to_string(),
            symbol: "APCS".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let inactive_unit = unit_create(
        &pool,
        UnitInput {
            name: "Inactive Box".to_string(),
            symbol: "IBOX".to_string(),
            measurement_type: "PACKAGING".to_string(),
            is_active: Some(false),
        },
    )
    .await
    .unwrap();

    // 1. product_create with inactive category -> Validation
    let err_inact_cat = product_create(
        &pool,
        ProductCreateInput {
            sku: "INACT-CAT-1".to_string(),
            name: "Test Inactive Cat".to_string(),
            description: None,
            category_id: inactive_cat.id,
            base_unit_id: active_unit.id,
            min_stock_qty: dec!(0),
            min_stock_unit_id: active_unit.id,
            reorder_point_qty: dec!(0),
            reorder_point_unit_id: active_unit.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: active_unit.id,
                to_unit_id: active_unit.id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(1000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err_inact_cat, AppError::Validation(_)));

    // 2. product_create with inactive base unit -> Validation
    let err_inact_base = product_create(
        &pool,
        ProductCreateInput {
            sku: "INACT-BASE-1".to_string(),
            name: "Test Inactive Base Unit".to_string(),
            description: None,
            category_id: active_cat.id,
            base_unit_id: inactive_unit.id,
            min_stock_qty: dec!(0),
            min_stock_unit_id: inactive_unit.id,
            reorder_point_qty: dec!(0),
            reorder_point_unit_id: inactive_unit.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: inactive_unit.id,
                to_unit_id: inactive_unit.id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(1000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err_inact_base, AppError::Validation(_)));

    // 3. product_create with inactive secondary unit -> Validation
    let err_inact_sec = product_create(
        &pool,
        ProductCreateInput {
            sku: "INACT-SEC-1".to_string(),
            name: "Test Inactive Secondary Unit".to_string(),
            description: None,
            category_id: active_cat.id,
            base_unit_id: active_unit.id,
            min_stock_qty: dec!(0),
            min_stock_unit_id: active_unit.id,
            reorder_point_qty: dec!(0),
            reorder_point_unit_id: active_unit.id,
            units: vec![
                ProductUnitInput {
                    id: None,
                    from_unit_id: active_unit.id,
                    to_unit_id: active_unit.id,
                    conversion_factor: dec!(1),
                    barcode: None,
                    selling_price: dec!(1000),
                    is_base_unit: true,
                },
                ProductUnitInput {
                    id: None,
                    from_unit_id: inactive_unit.id,
                    to_unit_id: active_unit.id,
                    conversion_factor: dec!(10),
                    barcode: None,
                    selling_price: dec!(9500),
                    is_base_unit: false,
                },
            ],
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err_inact_sec, AppError::Validation(_)));

    // 4. Create valid product, then product_update switching to inactive category or adding inactive unit -> Validation
    let valid_prod = product_create(
        &pool,
        ProductCreateInput {
            sku: "VALID-REF-1".to_string(),
            name: "Valid Ref Product".to_string(),
            description: None,
            category_id: active_cat.id,
            base_unit_id: active_unit.id,
            min_stock_qty: dec!(0),
            min_stock_unit_id: active_unit.id,
            reorder_point_qty: dec!(0),
            reorder_point_unit_id: active_unit.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: active_unit.id,
                to_unit_id: active_unit.id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(1000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();

    let err_upd_cat = product_update(
        &pool,
        valid_prod.product.id,
        ProductUpdateInput {
            sku: "VALID-REF-1".to_string(),
            name: "Valid Ref Product".to_string(),
            description: None,
            category_id: inactive_cat.id,
            base_unit_id: active_unit.id,
            min_stock_qty: dec!(0),
            min_stock_unit_id: active_unit.id,
            reorder_point_qty: dec!(0),
            reorder_point_unit_id: active_unit.id,
            is_active: true,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: active_unit.id,
                to_unit_id: active_unit.id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(1000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err_upd_cat, AppError::Validation(_)));

    let err_upd_unit = product_update(
        &pool,
        valid_prod.product.id,
        ProductUpdateInput {
            sku: "VALID-REF-1".to_string(),
            name: "Valid Ref Product".to_string(),
            description: None,
            category_id: active_cat.id,
            base_unit_id: active_unit.id,
            min_stock_qty: dec!(0),
            min_stock_unit_id: active_unit.id,
            reorder_point_qty: dec!(0),
            reorder_point_unit_id: active_unit.id,
            is_active: true,
            units: vec![
                ProductUnitInput {
                    id: None,
                    from_unit_id: active_unit.id,
                    to_unit_id: active_unit.id,
                    conversion_factor: dec!(1),
                    barcode: None,
                    selling_price: dec!(1000),
                    is_base_unit: true,
                },
                ProductUnitInput {
                    id: None,
                    from_unit_id: inactive_unit.id,
                    to_unit_id: active_unit.id,
                    conversion_factor: dec!(10),
                    barcode: None,
                    selling_price: dec!(9500),
                    is_base_unit: false,
                },
            ],
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err_upd_unit, AppError::Validation(_)));

    // 5. T5-12: Re-activating an inactive product linked to an inactive category or unit -> Validation
    let temp_cat = category_create(
        &pool,
        CategoryInput {
            name: "Temp Cat T5-12".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let temp_base_unit = unit_create(
        &pool,
        UnitInput {
            name: "Temp Base T5-12".to_string(),
            symbol: "TB12".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let temp_sec_unit = unit_create(
        &pool,
        UnitInput {
            name: "Temp Sec T5-12".to_string(),
            symbol: "TS12".to_string(),
            measurement_type: "PACKAGING".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let react_prod = product_create(
        &pool,
        ProductCreateInput {
            sku: "REACT-12".to_string(),
            name: "Reactivate Test Product".to_string(),
            description: None,
            category_id: temp_cat.id,
            base_unit_id: temp_base_unit.id,
            min_stock_qty: dec!(0),
            min_stock_unit_id: temp_base_unit.id,
            reorder_point_qty: dec!(0),
            reorder_point_unit_id: temp_base_unit.id,
            units: vec![
                ProductUnitInput {
                    id: None,
                    from_unit_id: temp_base_unit.id,
                    to_unit_id: temp_base_unit.id,
                    conversion_factor: dec!(1),
                    barcode: None,
                    selling_price: dec!(1000),
                    is_base_unit: true,
                },
                ProductUnitInput {
                    id: None,
                    from_unit_id: temp_sec_unit.id,
                    to_unit_id: temp_base_unit.id,
                    conversion_factor: dec!(10),
                    barcode: None,
                    selling_price: dec!(9500),
                    is_base_unit: false,
                },
            ],
        },
    )
    .await
    .unwrap();

    let react_units_payload = vec![
        ProductUnitInput {
            id: None,
            from_unit_id: temp_base_unit.id,
            to_unit_id: temp_base_unit.id,
            conversion_factor: dec!(1),
            barcode: None,
            selling_price: dec!(1000),
            is_base_unit: true,
        },
        ProductUnitInput {
            id: None,
            from_unit_id: temp_sec_unit.id,
            to_unit_id: temp_base_unit.id,
            conversion_factor: dec!(10),
            barcode: None,
            selling_price: dec!(9500),
            is_base_unit: false,
        },
    ];

    // Deactivate product first
    let deactivated_prod = product_update(
        &pool,
        react_prod.product.id,
        ProductUpdateInput {
            sku: "REACT-12".to_string(),
            name: "Reactivate Test Product".to_string(),
            description: None,
            category_id: temp_cat.id,
            base_unit_id: temp_base_unit.id,
            min_stock_qty: dec!(0),
            min_stock_unit_id: temp_base_unit.id,
            reorder_point_qty: dec!(0),
            reorder_point_unit_id: temp_base_unit.id,
            is_active: false,
            units: react_units_payload.clone(),
        },
    )
    .await
    .unwrap();
    assert!(!deactivated_prod.product.is_active);

    // 5a. Deactivate category, then attempt to reactivate product -> Validation
    category_update(
        &pool,
        temp_cat.id,
        CategoryInput {
            name: "Temp Cat T5-12".to_string(),
            description: None,
            is_active: Some(false),
        },
    )
    .await
    .unwrap();

    let err_react_cat = product_update(
        &pool,
        react_prod.product.id,
        ProductUpdateInput {
            sku: "REACT-12".to_string(),
            name: "Reactivate Test Product".to_string(),
            description: None,
            category_id: temp_cat.id,
            base_unit_id: temp_base_unit.id,
            min_stock_qty: dec!(0),
            min_stock_unit_id: temp_base_unit.id,
            reorder_point_qty: dec!(0),
            reorder_point_unit_id: temp_base_unit.id,
            is_active: true,
            units: react_units_payload.clone(),
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err_react_cat, AppError::Validation(_)));

    // Restore category, deactivate secondary unit -> reactivating product must fail
    category_update(
        &pool,
        temp_cat.id,
        CategoryInput {
            name: "Temp Cat T5-12".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    unit_update(
        &pool,
        temp_sec_unit.id,
        UnitInput {
            name: "Temp Sec T5-12".to_string(),
            symbol: "TS12".to_string(),
            measurement_type: "PACKAGING".to_string(),
            is_active: Some(false),
        },
    )
    .await
    .unwrap();

    let err_react_sec_unit = product_update(
        &pool,
        react_prod.product.id,
        ProductUpdateInput {
            sku: "REACT-12".to_string(),
            name: "Reactivate Test Product".to_string(),
            description: None,
            category_id: temp_cat.id,
            base_unit_id: temp_base_unit.id,
            min_stock_qty: dec!(0),
            min_stock_unit_id: temp_base_unit.id,
            reorder_point_qty: dec!(0),
            reorder_point_unit_id: temp_base_unit.id,
            is_active: true,
            units: react_units_payload.clone(),
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err_react_sec_unit, AppError::Validation(_)));

    // Restore secondary unit, deactivate base unit -> reactivating product must fail
    unit_update(
        &pool,
        temp_sec_unit.id,
        UnitInput {
            name: "Temp Sec T5-12".to_string(),
            symbol: "TS12".to_string(),
            measurement_type: "PACKAGING".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    unit_update(
        &pool,
        temp_base_unit.id,
        UnitInput {
            name: "Temp Base T5-12".to_string(),
            symbol: "TB12".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(false),
        },
    )
    .await
    .unwrap();

    let err_react_base_unit = product_update(
        &pool,
        react_prod.product.id,
        ProductUpdateInput {
            sku: "REACT-12".to_string(),
            name: "Reactivate Test Product".to_string(),
            description: None,
            category_id: temp_cat.id,
            base_unit_id: temp_base_unit.id,
            min_stock_qty: dec!(0),
            min_stock_unit_id: temp_base_unit.id,
            reorder_point_qty: dec!(0),
            reorder_point_unit_id: temp_base_unit.id,
            is_active: true,
            units: react_units_payload.clone(),
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(err_react_base_unit, AppError::Validation(_)));

    // Restore base unit -> reactivating product now succeeds
    unit_update(
        &pool,
        temp_base_unit.id,
        UnitInput {
            name: "Temp Base T5-12".to_string(),
            symbol: "TB12".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let reactivated_ok = product_update(
        &pool,
        react_prod.product.id,
        ProductUpdateInput {
            sku: "REACT-12".to_string(),
            name: "Reactivate Test Product".to_string(),
            description: None,
            category_id: temp_cat.id,
            base_unit_id: temp_base_unit.id,
            min_stock_qty: dec!(0),
            min_stock_unit_id: temp_base_unit.id,
            reorder_point_qty: dec!(0),
            reorder_point_unit_id: temp_base_unit.id,
            is_active: true,
            units: react_units_payload,
        },
    )
    .await
    .expect("Reactivating product with active category and units must succeed");
    assert!(reactivated_ok.product.is_active);

    teardown_test_db(pool, profile, db_name).await;
}

// ============================================================================
// T5-05: Split-payment report filter contract & Excel export consistency
// ============================================================================
#[tokio::test]
async fn test_tier5_split_payment_report_filter_contract_and_excel_consistency() {
    let (pool, profile, db_name) = setup_test_db().await;
    let uid = admin_id(&pool).await;
    let default_loc = get_default_location_id(&pool).await;

    update_store_settings_service(
        &pool,
        uid,
        "admin",
        StoreSettingsInput {
            store_name: "LunaPOS Split".to_string(),
            store_address: None,
            store_phone: None,
            currency_code: "IDR".to_string(),
            receipt_header: None,
            receipt_footer: None,
            default_printer_config: None,
        },
    )
    .await
    .unwrap();

    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Split Cat".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Split Pcs".to_string(),
            symbol: "SPCS".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let prod = product_create(
        &pool,
        ProductCreateInput {
            sku: "SPLIT-01".to_string(),
            name: "Split Item".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_pcs.id,
            min_stock_qty: dec!(0),
            min_stock_unit_id: u_pcs.id,
            reorder_point_qty: dec!(0),
            reorder_point_unit_id: u_pcs.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: u_pcs.id,
                to_unit_id: u_pcs.id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(100000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();

    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("Supplier Split".to_string()),
            supplier_contact: None,
            location_id: default_loc,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(500000),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod.product.id,
                product_unit_id: prod.units[0].id,
                unit_id: u_pcs.id,
                qty_input: dec!(10),
                unit_cost_input: dec!(50000),
                line_total_input: None,
                batch_number: "B-SPLIT".to_string(),
                expiry_date: None,
            }],
        },
        uid,
    )
    .await
    .unwrap();

    // Invoice 1: 100,000 paid with CASH = 40,000 + QRIS = 60,000
    let inv1 = checkout(
        &pool,
        PosCheckoutInput {
            location_id: default_loc,
            customer_name: None,
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod.product.id,
                product_unit_id: prod.units[0].id,
                unit_id: u_pcs.id,
                qty_input: dec!(1),
                unit_price: dec!(100000),
                discount_amount: dec!(0),
            }],
            payments: vec![
                PosPaymentInput {
                    payment_method: "CASH".to_string(),
                    amount: dec!(40000),
                    reference_number: None,
                },
                PosPaymentInput {
                    payment_method: "QRIS".to_string(),
                    amount: dec!(60000),
                    reference_number: None,
                },
            ],
        },
        uid,
    )
    .await
    .unwrap();
    assert_eq!(inv1.grand_total, dec!(100000));

    // Invoice 2: 100,000 paid with CASH = 150,000 (change = 50,000 -> net CASH = 100,000)
    let inv2 = checkout(
        &pool,
        PosCheckoutInput {
            location_id: default_loc,
            customer_name: None,
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod.product.id,
                product_unit_id: prod.units[0].id,
                unit_id: u_pcs.id,
                qty_input: dec!(1),
                unit_price: dec!(100000),
                discount_amount: dec!(0),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "CASH".to_string(),
                amount: dec!(150000),
                reference_number: None,
            }],
        },
        uid,
    )
    .await
    .unwrap();
    assert_eq!(inv2.change_amount, dec!(50000));

    // Filter by CASH:
    // - Invoice-level KPIs include both invoices -> total_grand_sales = 200,000.00
    // - Leg-level by_payment_method contains only CASH -> 40,000 + (150,000 - 50,000) = 140,000.00
    let cash_rep = sales_report(
        &pool,
        ReportFilter {
            payment_method: Some("CASH".to_string()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(cash_rep.total_sales_count, 2);
    assert_eq!(cash_rep.total_grand_sales, dec!(200000.00));
    assert_eq!(cash_rep.by_payment_method.len(), 1);
    assert_eq!(cash_rep.by_payment_method[0].payment_method, "CASH");
    assert_eq!(cash_rep.by_payment_method[0].payment_count, 2);
    assert_eq!(cash_rep.by_payment_method[0].total_amount, dec!(140000.00));

    // Filter by QRIS:
    // - Invoice-level KPIs include only inv1 -> total_grand_sales = 100,000.00
    // - Leg-level by_payment_method contains only QRIS -> 60,000.00
    let qris_rep = sales_report(
        &pool,
        ReportFilter {
            payment_method: Some("QRIS".to_string()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(qris_rep.total_sales_count, 1);
    assert_eq!(qris_rep.total_grand_sales, dec!(100000.00));
    assert_eq!(qris_rep.by_payment_method.len(), 1);
    assert_eq!(qris_rep.by_payment_method[0].payment_method, "QRIS");
    assert_eq!(qris_rep.by_payment_method[0].total_amount, dec!(60000.00));

    // Unfiltered total reconciles CASH (140,000) + QRIS (60,000) == total_grand_sales (200,000)
    let all_rep = sales_report(&pool, ReportFilter::default()).await.unwrap();
    let pm_sum: Decimal = all_rep.by_payment_method.iter().map(|r| r.total_amount).sum();
    assert_eq!(all_rep.total_grand_sales, dec!(200000.00));
    assert_eq!(pm_sum, all_rep.total_grand_sales);

    // Export filtered SALES Excel and verify valid xlsx payload
    let xlsx_cash = export_report_excel(
        &pool,
        "SALES",
        serde_json::json!({ "payment_method": "CASH" }),
    )
    .await
    .unwrap();
    assert!(xlsx_cash.starts_with(b"PK\x03\x04"));
    assert!(xlsx_cash.len() > 1000);

    teardown_test_db(pool, profile, db_name).await;
}

// ============================================================================
// T5-10: Deactivated user change_password rejected & clears AppState session
// ============================================================================
#[tokio::test]
async fn test_tier5_deactivated_user_change_password_rejected_and_clears_session() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin = auth_service::login(
        &pool,
        LoginRequest {
            username: "admin".to_string(),
            password: "admin".to_string(),
        },
    )
    .await
    .unwrap();

    let perms = permission_list(&pool).await.unwrap();
    let pos_access_id = perms.iter().find(|p| p.code == "pos.access").unwrap().id;
    let role = role_create(
        &pool,
        admin.user_id,
        &admin.username,
        RoleCreateInput {
            name: "Pw Test Role".to_string(),
            description: None,
            permission_ids: vec![pos_access_id],
        },
    )
    .await
    .unwrap();

    let user = user_create(
        &pool,
        admin.user_id,
        &admin.username,
        UserCreateInput {
            username: "deact_pw_user".to_string(),
            full_name: "Deact Pw User".to_string(),
            phone: None,
            email: None,
            password: "initial123".to_string(),
            role_id: role.id,
            is_active: Some(true),
            must_change_password: Some(true),
        },
    )
    .await
    .unwrap();

    let session = auth_service::login(
        &pool,
        LoginRequest {
            username: "deact_pw_user".to_string(),
            password: "initial123".to_string(),
        },
    )
    .await
    .unwrap();
    assert!(session.must_change_password);

    let state = AppState::new(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    state.set_pool(Some(pool.clone())).await;
    state.set_session(Some(session)).await;

    // Wrong current password keeps active user's session intact
    let wrong_pw = change_password_with_state(
        &state,
        ChangePasswordRequest {
            current_password: "wrong_password".to_string(),
            new_password: "updated456".to_string(),
        },
    )
    .await
    .unwrap_err();
    assert!(matches!(wrong_pw, AppError::Auth(_)));
    assert!(state.get_session().await.is_some());

    // Active user succeeds and refreshes must_change_password = false from PostgreSQL
    change_password_with_state(
        &state,
        ChangePasswordRequest {
            current_password: "initial123".to_string(),
            new_password: "updated456".to_string(),
        },
    )
    .await
    .expect("Active user password change must succeed");
    let refreshed_active = state
        .get_session()
        .await
        .expect("Active session must remain present");
    assert!(!refreshed_active.must_change_password);

    let hash_before_deact: String =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
            .bind(user.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let audit_before_deact: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_logs WHERE action = 'CHANGE_PASSWORD' AND entity_id = $1",
    )
    .bind(user.id.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audit_before_deact, 1);

    // Deactivate user while their session is still cached in AppState
    user_update(
        &pool,
        admin.user_id,
        &admin.username,
        user.id,
        UserUpdateInput {
            full_name: "Deact Pw User".to_string(),
            phone: None,
            email: None,
            role_id: role.id,
            is_active: false,
        },
    )
    .await
    .unwrap();

    // 1. Direct auth_service::change_password rejects deactivated user with AppError::Auth
    let svc_err = auth_service::change_password(
        &pool,
        user.id,
        ChangePasswordRequest {
            current_password: "updated456".to_string(),
            new_password: "hijack789".to_string(),
        },
    )
    .await
    .unwrap_err();
    assert!(
        matches!(svc_err, AppError::Auth(_)),
        "Expected AppError::Auth from change_password for inactive user, got {:?}",
        svc_err
    );

    // 2. Command-level change_password_with_state rejects with AppError::Auth & clears AppState session
    assert!(state.get_session().await.is_some());
    let cmd_err = change_password_with_state(
        &state,
        ChangePasswordRequest {
            current_password: "updated456".to_string(),
            new_password: "hijack789".to_string(),
        },
    )
    .await
    .unwrap_err();
    assert!(
        matches!(cmd_err, AppError::Auth(_)),
        "Expected AppError::Auth from change_password_with_state for inactive user, got {:?}",
        cmd_err
    );
    assert!(
        state.get_session().await.is_none(),
        "Cached session must be cleared immediately when deactivated user attempts change_password"
    );
    assert!(state.refresh_session_if_present().await.is_none());

    // Verify password_hash and audit_logs remained untouched after deactivation
    let hash_after_deact: String =
        sqlx::query_scalar("SELECT password_hash FROM users WHERE id = $1")
            .bind(user.id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(hash_after_deact, hash_before_deact);

    let audit_after_deact: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_logs WHERE action = 'CHANGE_PASSWORD' AND entity_id = $1",
    )
    .bind(user.id.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audit_after_deact, 1);

    // 3. Re-check refresh_session_if_present clears an already-stale session too
    let stale_session = lunapos_lib::models::auth::AuthSession {
        user_id: user.id,
        username: user.username.clone(),
        full_name: user.full_name.clone(),
        role_id: role.id,
        role_name: role.name.clone(),
        permissions: vec!["pos.access".to_string()],
        must_change_password: false,
    };
    state.set_session(Some(stale_session)).await;
    assert!(state.refresh_session_if_present().await.is_none());
    assert!(state.get_session().await.is_none());

    teardown_test_db(pool, profile, db_name).await;
}

// ============================================================================
// T5-11: Warehouse VARCHAR(n) validation & UTF-8 char-count batch_number checks
// ============================================================================
#[tokio::test]
async fn test_tier5_warehouse_varchar_limits_and_utf8_batch_number() {
    let (pool, profile, db_name) = setup_test_db().await;
    let uid = admin_id(&pool).await;
    let default_loc = get_default_location_id(&pool).await;

    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Warehouse Limits Cat".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Warehouse Pcs".to_string(),
            symbol: "WPCS".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let prod = product_create(
        &pool,
        ProductCreateInput {
            sku: "WH-LIM-01".to_string(),
            name: "Warehouse Limit Product".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_pcs.id,
            min_stock_qty: dec!(0),
            min_stock_unit_id: u_pcs.id,
            reorder_point_qty: dec!(0),
            reorder_point_unit_id: u_pcs.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: u_pcs.id,
                to_unit_id: u_pcs.id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(10000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();

    // 1. Receipt supplier_name (150 ok, 151 Validation), supplier_contact (100 ok, 101 Validation),
    //    and 100-char multi-byte UTF-8 batch_number (200 bytes, 100 chars) ok vs 101-char Validation
    let utf8_batch_100 = "é".repeat(100);
    assert_eq!(utf8_batch_100.chars().count(), 100);
    assert_eq!(utf8_batch_100.len(), 200);

    create_receipt(
        &pool,
        StockReceiptInput {
            location_id: default_loc,
            supplier_name: Some("S".repeat(150)),
            supplier_contact: Some("C".repeat(100)),
            payment_type: "CASH".to_string(),
            paid_amount: dec!(100000),
            due_date: None,
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod.product.id,
                product_unit_id: prod.units[0].id,
                unit_id: u_pcs.id,
                qty_input: dec!(10),
                unit_cost_input: dec!(10000),
                line_total_input: None,
                batch_number: utf8_batch_100,
                expiry_date: None,
            }],
        },
        uid,
    )
    .await
    .expect("150-char supplier_name, 100-char supplier_contact, and 100-char UTF-8 batch_number must succeed");

    let err_supp_name = create_receipt(
        &pool,
        StockReceiptInput {
            location_id: default_loc,
            supplier_name: Some("S".repeat(151)),
            supplier_contact: None,
            payment_type: "CASH".to_string(),
            paid_amount: dec!(10000),
            due_date: None,
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod.product.id,
                product_unit_id: prod.units[0].id,
                unit_id: u_pcs.id,
                qty_input: dec!(1),
                unit_cost_input: dec!(10000),
                line_total_input: None,
                batch_number: "B-OK-1".to_string(),
                expiry_date: None,
            }],
        },
        uid,
    )
    .await
    .unwrap_err();
    assert!(
        matches!(err_supp_name, AppError::Validation(_)),
        "Expected Validation for 151-char supplier_name, got {:?}",
        err_supp_name
    );

    let err_supp_contact = create_receipt(
        &pool,
        StockReceiptInput {
            location_id: default_loc,
            supplier_name: Some("Valid Supplier".to_string()),
            supplier_contact: Some("C".repeat(101)),
            payment_type: "CASH".to_string(),
            paid_amount: dec!(10000),
            due_date: None,
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod.product.id,
                product_unit_id: prod.units[0].id,
                unit_id: u_pcs.id,
                qty_input: dec!(1),
                unit_cost_input: dec!(10000),
                line_total_input: None,
                batch_number: "B-OK-2".to_string(),
                expiry_date: None,
            }],
        },
        uid,
    )
    .await
    .unwrap_err();
    assert!(
        matches!(err_supp_contact, AppError::Validation(_)),
        "Expected Validation for 101-char supplier_contact, got {:?}",
        err_supp_contact
    );

    let err_rec_batch_101 = create_receipt(
        &pool,
        StockReceiptInput {
            location_id: default_loc,
            supplier_name: Some("Valid Supplier".to_string()),
            supplier_contact: None,
            payment_type: "CASH".to_string(),
            paid_amount: dec!(10000),
            due_date: None,
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod.product.id,
                product_unit_id: prod.units[0].id,
                unit_id: u_pcs.id,
                qty_input: dec!(1),
                unit_cost_input: dec!(10000),
                line_total_input: None,
                batch_number: "é".repeat(101),
                expiry_date: None,
            }],
        },
        uid,
    )
    .await
    .unwrap_err();
    assert!(
        matches!(err_rec_batch_101, AppError::Validation(_)),
        "Expected Validation for 101-char batch_number, got {:?}",
        err_rec_batch_101
    );

    // 2. Stock issue reason (150 ok, 151 Validation)
    create_issue(
        &pool,
        StockIssueInput {
            location_id: default_loc,
            reason: "R".repeat(150),
            notes: None,
            items: vec![StockIssueItemInput {
                product_id: prod.product.id,
                product_unit_id: prod.units[0].id,
                unit_id: u_pcs.id,
                qty_input: dec!(1),
            }],
        },
        uid,
    )
    .await
    .expect("Exact 150-char issue reason must succeed");

    let err_issue_reason = create_issue(
        &pool,
        StockIssueInput {
            location_id: default_loc,
            reason: "R".repeat(151),
            notes: None,
            items: vec![StockIssueItemInput {
                product_id: prod.product.id,
                product_unit_id: prod.units[0].id,
                unit_id: u_pcs.id,
                qty_input: dec!(1),
            }],
        },
        uid,
    )
    .await
    .unwrap_err();
    assert!(
        matches!(err_issue_reason, AppError::Validation(_)),
        "Expected Validation for 151-char issue reason, got {:?}",
        err_issue_reason
    );

    // 3. Stock adjustment reason (150 ok, 151 Validation) & UTF-8 100-char IN batch_number (100 ok, 101 Validation)
    let adj_utf8_batch_100 = "ñ".repeat(100);
    create_adjustment(
        &pool,
        StockAdjustmentInput {
            location_id: default_loc,
            reason: "A".repeat(150),
            notes: None,
            items: vec![StockAdjustmentItemInput {
                product_id: prod.product.id,
                product_unit_id: prod.units[0].id,
                unit_id: u_pcs.id,
                direction: "IN".to_string(),
                qty_input: dec!(2),
                unit_cost_base: Some(dec!(10000)),
                batch_number: Some(adj_utf8_batch_100),
                expiry_date: None,
            }],
        },
        uid,
    )
    .await
    .expect("Exact 150-char adjustment reason and 100-char UTF-8 batch_number must succeed");

    let err_adj_reason = create_adjustment(
        &pool,
        StockAdjustmentInput {
            location_id: default_loc,
            reason: "A".repeat(151),
            notes: None,
            items: vec![StockAdjustmentItemInput {
                product_id: prod.product.id,
                product_unit_id: prod.units[0].id,
                unit_id: u_pcs.id,
                direction: "IN".to_string(),
                qty_input: dec!(1),
                unit_cost_base: Some(dec!(10000)),
                batch_number: Some("ADJ-B-1".to_string()),
                expiry_date: None,
            }],
        },
        uid,
    )
    .await
    .unwrap_err();
    assert!(
        matches!(err_adj_reason, AppError::Validation(_)),
        "Expected Validation for 151-char adjustment reason, got {:?}",
        err_adj_reason
    );

    let err_adj_batch_101 = create_adjustment(
        &pool,
        StockAdjustmentInput {
            location_id: default_loc,
            reason: "Valid Reason".to_string(),
            notes: None,
            items: vec![StockAdjustmentItemInput {
                product_id: prod.product.id,
                product_unit_id: prod.units[0].id,
                unit_id: u_pcs.id,
                direction: "IN".to_string(),
                qty_input: dec!(1),
                unit_cost_base: Some(dec!(10000)),
                batch_number: Some("ñ".repeat(101)),
                expiry_date: None,
            }],
        },
        uid,
    )
    .await
    .unwrap_err();
    assert!(
        matches!(err_adj_batch_101, AppError::Validation(_)),
        "Expected Validation for 101-char adjustment batch_number, got {:?}",
        err_adj_batch_101
    );

    teardown_test_db(pool, profile, db_name).await;
}
