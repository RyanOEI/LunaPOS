use std::sync::atomic::AtomicBool;
use std::sync::Arc;

use chrono::Utc;
use lunapos_lib::app_state::AppState;
use lunapos_lib::commands::auth_cmd::{get_own_profile_with_state, update_own_profile_with_state};
use lunapos_lib::db::init::initialize_database;
use lunapos_lib::error::AppError;
use lunapos_lib::models::auth::{
    AuthSession, DatabaseProfile, LoginRequest, RoleCreateInput, RoleUpdateInput,
    UpdateOwnProfileRequest, UserCreateInput, UserResetPasswordInput, UserUpdateInput,
};
use lunapos_lib::models::master::{
    CategoryInput, ProductCreateInput, ProductUnitInput, StorageLocationInput, UnitInput,
};
use lunapos_lib::models::pos::{PosCheckoutInput, PosCheckoutItemInput, PosPaymentInput};
use lunapos_lib::models::reports::{PrinterConfig, ReportFilter};
use lunapos_lib::services::auth_service;
use lunapos_lib::services::hardware::{
    extract_barcode_lines, format_sale_receipt, prepare_simulated_barcode_scan,
    start_serial_scanner_reader,
};
use lunapos_lib::services::master_service::{
    category_create, location_create, product_create, unit_create,
};
use lunapos_lib::services::pos_service::{checkout, get_sale_detail, get_store_config};
use lunapos_lib::services::rbac_service::{
    permission_list, role_create, role_delete, role_list, role_update, user_create, user_list,
    user_reset_password, user_update,
};
use lunapos_lib::services::report_service::sales_report;
use lunapos_lib::services::warehouse_service::create_receipt;
use lunapos_lib::models::inventory::{StockReceiptInput, StockReceiptItemInput};
use rust_decimal_macros::dec;
use sqlx::postgres::PgConnectOptions;
use sqlx::{ConnectOptions, Connection, PgPool};
use uuid::Uuid;

async fn setup_test_db() -> (PgPool, DatabaseProfile, String) {
    let test_db_name = format!("lunapos_test_rbac_{}", Uuid::new_v4().simple());
    let profile = DatabaseProfile {
        id: Uuid::new_v4(),
        profile_name: "Test RBAC Profile".to_string(),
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

async fn get_admin_session(pool: &PgPool) -> AuthSession {
    auth_service::login(
        pool,
        LoginRequest {
            username: "admin".to_string(),
            password: "admin".to_string(),
        },
    )
    .await
    .expect("Default admin login must succeed")
}

#[tokio::test]
async fn test_22_granular_permissions_and_role_matrix_crud() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin = get_admin_session(&pool).await;

    // 1. Verify 22 granular permissions seeded
    let perms = permission_list(&pool).await.expect("permission_list failed");
    assert_eq!(perms.len(), 22, "Must have exactly 22 granular permissions");

    let codes: Vec<&str> = perms.iter().map(|p| p.code.as_str()).collect();
    for expected in [
        "rbac.view",
        "rbac.manage",
        "users.view",
        "users.manage",
        "master.view",
        "master.manage",
        "inventory.view",
        "inventory.receipt",
        "inventory.issue",
        "inventory.adjust",
        "inventory.transfer",
        "pos.access",
        "pos.discount",
        "pos.void",
        "ar_ap.view",
        "ar_ap.manage",
        "ar_ap.pay",
        "reports.view",
        "reports.export",
        "audit.view",
        "settings.manage",
        "hardware.manage",
    ] {
        assert!(codes.contains(&expected), "Missing permission '{}'", expected);
    }

    // 2. Verify Super Admin protection (cannot delete, rename, or alter permissions)
    let roles = role_list(&pool).await.expect("role_list failed");
    let super_admin = roles
        .iter()
        .find(|r| r.is_system)
        .expect("Super Admin system role must exist");
    assert_eq!(super_admin.name, "Super Admin");
    assert_eq!(super_admin.permission_codes.len(), 22);

    let del_sys = role_delete(&pool, admin.user_id, &admin.username, super_admin.id).await;
    assert!(
        matches!(del_sys, Err(AppError::Validation(_))),
        "Deleting Super Admin must be rejected"
    );

    let rename_sys = role_update(
        &pool,
        admin.user_id,
        &admin.username,
        super_admin.id,
        RoleUpdateInput {
            name: "Renamed Admin".to_string(),
            description: None,
            permission_ids: super_admin.permission_ids.clone(),
        },
    )
    .await;
    assert!(
        matches!(rename_sys, Err(AppError::Validation(_))),
        "Renaming Super Admin must be rejected"
    );

    let strip_sys = role_update(
        &pool,
        admin.user_id,
        &admin.username,
        super_admin.id,
        RoleUpdateInput {
            name: "Super Admin".to_string(),
            description: super_admin.description.clone(),
            permission_ids: vec![],
        },
    )
    .await;
    assert!(
        matches!(strip_sys, Err(AppError::Validation(_))),
        "Modifying Super Admin permissions must be rejected"
    );

    // 3. Create custom role with specific permissions
    let pos_access_id = perms.iter().find(|p| p.code == "pos.access").unwrap().id;
    let pos_discount_id = perms.iter().find(|p| p.code == "pos.discount").unwrap().id;
    let pos_void_id = perms.iter().find(|p| p.code == "pos.void").unwrap().id;

    let created_role = role_create(
        &pool,
        admin.user_id,
        &admin.username,
        RoleCreateInput {
            name: "Kasir Toko".to_string(),
            description: Some("Kasir shift harian".to_string()),
            permission_ids: vec![pos_access_id, pos_discount_id],
        },
    )
    .await
    .expect("role_create should succeed");

    assert_eq!(created_role.name, "Kasir Toko");
    assert!(!created_role.is_system);
    assert_eq!(
        created_role.permission_codes,
        vec!["pos.access".to_string(), "pos.discount".to_string()]
    );

    // Reject duplicate role name (case-insensitive)
    let dup_role = role_create(
        &pool,
        admin.user_id,
        &admin.username,
        RoleCreateInput {
            name: "kasir toko".to_string(),
            description: None,
            permission_ids: vec![pos_access_id],
        },
    )
    .await;
    assert!(matches!(dup_role, Err(AppError::Validation(_))));

    // 4. Update custom role & permission matrix
    let updated_role = role_update(
        &pool,
        admin.user_id,
        &admin.username,
        created_role.id,
        RoleUpdateInput {
            name: "Senior Kasir".to_string(),
            description: Some("Kasir dengan hak void".to_string()),
            permission_ids: vec![pos_access_id, pos_void_id],
        },
    )
    .await
    .expect("role_update should succeed");

    assert_eq!(updated_role.name, "Senior Kasir");
    assert_eq!(
        updated_role.permission_codes,
        vec!["pos.access".to_string(), "pos.void".to_string()]
    );

    // 5. Assign user to role -> deleting assigned role must be rejected
    let kasir_user = user_create(
        &pool,
        admin.user_id,
        &admin.username,
        UserCreateInput {
            username: "kasir_ani".to_string(),
            full_name: "Ani Kasir".to_string(),
            phone: Some("081234567".to_string()),
            email: Some("ani@lunapos.local".to_string()),
            password: "password123".to_string(),
            role_id: updated_role.id,
            is_active: Some(true),
            must_change_password: Some(false),
        },
    )
    .await
    .expect("user_create should succeed");

    let del_in_use = role_delete(&pool, admin.user_id, &admin.username, updated_role.id).await;
    assert!(
        matches!(del_in_use, Err(AppError::Validation(_))),
        "Deleting role assigned to users must be rejected"
    );

    // Reassign user to Super Admin, then delete custom role
    user_update(
        &pool,
        admin.user_id,
        &admin.username,
        kasir_user.id,
        UserUpdateInput {
            full_name: "Ani Kasir".to_string(),
            phone: Some("081234567".to_string()),
            email: Some("ani@lunapos.local".to_string()),
            role_id: super_admin.id,
            is_active: true,
        },
    )
    .await
    .expect("Reassigning user role should succeed");

    role_delete(&pool, admin.user_id, &admin.username, updated_role.id)
        .await
        .expect("Deleting unused custom role should succeed");

    let roles_after = role_list(&pool).await.unwrap();
    assert!(!roles_after.iter().any(|r| r.id == updated_role.id));

    teardown_test_db(pool, profile, db_name).await;
}

#[tokio::test]
async fn test_user_crud_password_reset_and_lockout_guards() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin = get_admin_session(&pool).await;
    let perms = permission_list(&pool).await.unwrap();
    let pos_access_id = perms.iter().find(|p| p.code == "pos.access").unwrap().id;

    let clerk_role = role_create(
        &pool,
        admin.user_id,
        &admin.username,
        RoleCreateInput {
            name: "Cashier Only".to_string(),
            description: None,
            permission_ids: vec![pos_access_id],
        },
    )
    .await
    .unwrap();

    // 1. Create user
    let created = user_create(
        &pool,
        admin.user_id,
        &admin.username,
        UserCreateInput {
            username: "budi_pos".to_string(),
            full_name: "Budi Santoso".to_string(),
            phone: Some("0811998877".to_string()),
            email: Some("budi@lunapos.local".to_string()),
            password: "secret123".to_string(),
            role_id: clerk_role.id,
            is_active: Some(true),
            must_change_password: Some(true),
        },
    )
    .await
    .expect("user_create must succeed");

    assert_eq!(created.username, "budi_pos");
    assert_eq!(created.role_name, "Cashier Only");
    assert!(created.is_active);
    assert!(created.must_change_password);

    // Reject duplicate username & duplicate email
    let dup_user = user_create(
        &pool,
        admin.user_id,
        &admin.username,
        UserCreateInput {
            username: "BUDI_POS".to_string(),
            full_name: "Other".to_string(),
            phone: None,
            email: None,
            password: "secret123".to_string(),
            role_id: clerk_role.id,
            is_active: None,
            must_change_password: None,
        },
    )
    .await;
    assert!(matches!(dup_user, Err(AppError::Validation(_))));

    let dup_email = user_create(
        &pool,
        admin.user_id,
        &admin.username,
        UserCreateInput {
            username: "other_user".to_string(),
            full_name: "Other".to_string(),
            phone: None,
            email: Some("BUDI@lunapos.local".to_string()),
            password: "secret123".to_string(),
            role_id: clerk_role.id,
            is_active: None,
            must_change_password: None,
        },
    )
    .await;
    assert!(matches!(dup_email, Err(AppError::Validation(_))));

    // 2. Verify login works with initial password
    let budi_session = auth_service::login(
        &pool,
        LoginRequest {
            username: "budi_pos".to_string(),
            password: "secret123".to_string(),
        },
    )
    .await
    .expect("Created user login must succeed");
    assert_eq!(budi_session.permissions, vec!["pos.access".to_string()]);

    // 3. Reset password -> sets must_change_password = TRUE, old password fails, new password works
    let reset_res = user_reset_password(
        &pool,
        admin.user_id,
        &admin.username,
        created.id,
        UserResetPasswordInput {
            new_password: "ResetPass2026!".to_string(),
        },
    )
    .await
    .expect("user_reset_password must succeed");
    assert!(reset_res.must_change_password);

    assert!(
        auth_service::login(
            &pool,
            LoginRequest {
                username: "budi_pos".to_string(),
                password: "secret123".to_string(),
            },
        )
        .await
        .is_err()
    );
    assert!(
        auth_service::login(
            &pool,
            LoginRequest {
                username: "budi_pos".to_string(),
                password: "ResetPass2026!".to_string(),
            },
        )
        .await
        .is_ok()
    );

    // 4. Deactivate user -> login must fail
    let deactivated = user_update(
        &pool,
        admin.user_id,
        &admin.username,
        created.id,
        UserUpdateInput {
            full_name: "Budi Updated".to_string(),
            phone: None,
            email: Some("budi@lunapos.local".to_string()),
            role_id: clerk_role.id,
            is_active: false,
        },
    )
    .await
    .expect("Deactivating regular user must succeed");
    assert!(!deactivated.is_active);
    assert_eq!(deactivated.full_name, "Budi Updated");

    assert!(
        auth_service::login(
            &pool,
            LoginRequest {
                username: "budi_pos".to_string(),
                password: "ResetPass2026!".to_string(),
            },
        )
        .await
        .is_err()
    );

    // 5. Prevent self-deactivation & last active Super Admin demotion
    let self_deact = user_update(
        &pool,
        admin.user_id,
        &admin.username,
        admin.user_id,
        UserUpdateInput {
            full_name: "Admin".to_string(),
            phone: None,
            email: Some("admin@lunapos.local".to_string()),
            role_id: admin.role_id,
            is_active: false,
        },
    )
    .await;
    assert!(matches!(self_deact, Err(AppError::Validation(_))));

    let last_sa_demote = user_update(
        &pool,
        admin.user_id,
        &admin.username,
        admin.user_id,
        UserUpdateInput {
            full_name: "Admin".to_string(),
            phone: None,
            email: Some("admin@lunapos.local".to_string()),
            role_id: clerk_role.id,
            is_active: true,
        },
    )
    .await;
    assert!(matches!(last_sa_demote, Err(AppError::Validation(_))));

    // 6. Verify user_list contains both users and audit logs recorded
    let users = user_list(&pool).await.unwrap();
    assert_eq!(users.len(), 2);

    let reset_audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_logs WHERE action = 'RESET_PASSWORD' AND entity_name = 'users' AND entity_id = $1",
    )
    .bind(created.id.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(reset_audit_count, 1);

    teardown_test_db(pool, profile, db_name).await;
}

#[tokio::test]
async fn test_granular_require_permission_enforcement() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin = get_admin_session(&pool).await;
    let perms = permission_list(&pool).await.unwrap();
    let pos_access_id = perms.iter().find(|p| p.code == "pos.access").unwrap().id;

    // Create a cashier role with ONLY pos.access (no pos.void, no pos.discount, no hardware.manage)
    let cashier_role = role_create(
        &pool,
        admin.user_id,
        &admin.username,
        RoleCreateInput {
            name: "Basic Cashier".to_string(),
            description: None,
            permission_ids: vec![pos_access_id],
        },
    )
    .await
    .unwrap();

    user_create(
        &pool,
        admin.user_id,
        &admin.username,
        UserCreateInput {
            username: "cashier1".to_string(),
            full_name: "Cashier One".to_string(),
            phone: None,
            email: None,
            password: "cashier123".to_string(),
            role_id: cashier_role.id,
            is_active: Some(true),
            must_change_password: Some(false),
        },
    )
    .await
    .unwrap();

    let cashier_session = auth_service::login(
        &pool,
        LoginRequest {
            username: "cashier1".to_string(),
            password: "cashier123".to_string(),
        },
    )
    .await
    .unwrap();

    let state = AppState::new(std::env::temp_dir());
    state.set_session(Some(cashier_session)).await;

    // Allowed: pos.access
    assert!(state.require_permission("pos.access").await.is_ok());
    assert!(
        state
            .require_any_permission(&["pos.access", "hardware.manage"])
            .await
            .is_ok()
    );

    // Denied: pos.void, pos.discount, hardware.manage, users.manage
    assert!(matches!(
        state.require_permission("pos.void").await,
        Err(AppError::PermissionDenied(_))
    ));
    assert!(matches!(
        state.require_permission("pos.discount").await,
        Err(AppError::PermissionDenied(_))
    ));
    assert!(matches!(
        state.require_permission("hardware.manage").await,
        Err(AppError::PermissionDenied(_))
    ));
    assert!(matches!(
        state.require_permission("users.manage").await,
        Err(AppError::PermissionDenied(_))
    ));

    // Super Admin session passes all granular checks
    state.set_session(Some(admin)).await;
    assert!(state.require_permission("pos.void").await.is_ok());
    assert!(state.require_permission("hardware.manage").await.is_ok());
    assert!(state.require_permission("rbac.manage").await.is_ok());

    teardown_test_db(pool, profile, db_name).await;
}

#[tokio::test]
async fn test_serial_scanner_fallback_utf8_receipt_and_product_report_filter() {
    // 1. Pure serial line extraction unit check (including split multi-byte UTF-8 and line cap)
    let mut buf: Vec<u8> = Vec::new();
    let first = extract_barcode_lines(&mut buf, b"8991234");
    assert!(first.is_empty());
    let second = extract_barcode_lines(&mut buf, b"5678\r\n8990001\n");
    assert_eq!(second, vec!["89912345678", "8990001"]);
    assert!(buf.is_empty());

    // Split multi-byte UTF-8 across read() chunk boundaries:
    // "CAFÉ-🌙\n" -> 'É' spans bytes 3..5, '🌙' spans bytes 6..10
    let utf8_bytes = "CAFÉ-🌙\n".as_bytes();
    let u1 = extract_barcode_lines(&mut buf, &utf8_bytes[..4]);
    assert!(u1.is_empty());
    let u2 = extract_barcode_lines(&mut buf, &utf8_bytes[4..7]);
    assert!(u2.is_empty());
    let u3 = extract_barcode_lines(&mut buf, &utf8_bytes[7..]);
    assert_eq!(u3, vec!["CAFÉ-🌙"]);
    assert!(buf.is_empty());

    // Malformed stream without CR/LF caps buffer growth safely
    let huge = vec![b'X'; 5000];
    let u4 = extract_barcode_lines(&mut buf, &huge);
    assert!(u4.is_empty());
    assert!(buf.len() <= 4096);
    buf.clear();

    // 2. Serial scanner reader with missing hardware device falls back cleanly
    let serial_cfg = PrinterConfig {
        interface_type: "LAN".to_string(),
        endpoint: "127.0.0.1:9100".to_string(),
        paper_width: 80,
        auto_cut: true,
        open_drawer: true,
        auto_print: true,
        baud_rate: Some(9600),
        drawer_pin: Some(0),
        drawer_mode: Some("PRINTER_RJ11".to_string()),
        scanner_mode: Some("SERIAL".to_string()),
        scanner_port: Some("/dev/nonexistent_lunapos_scanner_99".to_string()),
        scanner_baud_rate: Some(115200),
        printer_name: None,
        usb_serial: None,
    };
    let stop_flag = Arc::new(AtomicBool::new(false));
    let status = start_serial_scanner_reader(Some(&serial_cfg), stop_flag, |_| {})
        .expect("Missing physical port should return simulation fallback status");
    assert!(status.active);
    assert!(status.simulated);
    assert_eq!(status.baud_rate, 115200);

    // Serial mode without port configured returns Validation error
    let mut bad_serial_cfg = serial_cfg.clone();
    bad_serial_cfg.scanner_port = Some("   ".to_string());
    assert!(matches!(
        start_serial_scanner_reader(Some(&bad_serial_cfg), Arc::new(AtomicBool::new(false)), |_| {}),
        Err(AppError::Validation(_))
    ));

    // HID mode does not start serial reader
    let mut hid_cfg = serial_cfg.clone();
    hid_cfg.scanner_mode = Some("HID".to_string());
    let hid_status = start_serial_scanner_reader(Some(&hid_cfg), Arc::new(AtomicBool::new(false)), |_| {})
        .unwrap();
    assert!(!hid_status.active);

    // Simulated barcode scan helper
    let (code, sim_res) = prepare_simulated_barcode_scan("  899888777666  ", Some(&serial_cfg))
        .expect("Simulation must succeed");
    assert_eq!(code, "899888777666");
    assert!(sim_res.simulated);

    // 3. DB test for UTF-8 center_line receipt formatting & sales_report product_id filter
    let (pool, profile, db_name) = setup_test_db().await;
    let admin = get_admin_session(&pool).await;

    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Bakery".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let pcs = unit_create(
        &pool,
        UnitInput {
            name: "Piece".to_string(),
            symbol: "Pcs".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let loc = location_create(
        &pool,
        StorageLocationInput {
            name: "Gudang".to_string(),
            location: "Lt 1".to_string(),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let prod_a = product_create(
        &pool,
        ProductCreateInput {
            sku: "SKU-A".to_string(),
            name: "Café Éclair".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: pcs.id,
            min_stock_qty: dec!(1),
            min_stock_unit_id: pcs.id,
            reorder_point_qty: dec!(2),
            reorder_point_unit_id: pcs.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: pcs.id,
                to_unit_id: pcs.id,
                conversion_factor: dec!(1),
                barcode: Some("1110001".to_string()),
                selling_price: dec!(10000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();

    let prod_b = product_create(
        &pool,
        ProductCreateInput {
            sku: "SKU-B".to_string(),
            name: "Espresso".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: pcs.id,
            min_stock_qty: dec!(1),
            min_stock_unit_id: pcs.id,
            reorder_point_qty: dec!(2),
            reorder_point_unit_id: pcs.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: pcs.id,
                to_unit_id: pcs.id,
                conversion_factor: dec!(1),
                barcode: Some("2220002".to_string()),
                selling_price: dec!(20000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();

    create_receipt(
        &pool,
        StockReceiptInput {
            location_id: loc.id,
            supplier_name: Some("Supplier".to_string()),
            supplier_contact: None,
            payment_type: "CASH".to_string(),
            paid_amount: dec!(100000),
            due_date: None,
            notes: None,
            items: vec![
                StockReceiptItemInput {
                    product_id: prod_a.product.id,
                    product_unit_id: prod_a.units[0].id,
                    unit_id: pcs.id,
                    qty_input: dec!(10),
                    unit_cost_input: dec!(5000),
                    line_total_input: None,
                    batch_number: "BA-1".to_string(),
                    expiry_date: None,
                },
                StockReceiptItemInput {
                    product_id: prod_b.product.id,
                    product_unit_id: prod_b.units[0].id,
                    unit_id: pcs.id,
                    qty_input: dec!(10),
                    unit_cost_input: dec!(8000),
                    line_total_input: None,
                    batch_number: "BB-1".to_string(),
                    expiry_date: None,
                },
            ],
        },
        admin.user_id,
    )
    .await
    .unwrap();

    // Sale 1: Product A via CASH
    let sale_a = checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc.id,
            customer_name: None,
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod_a.product.id,
                product_unit_id: prod_a.units[0].id,
                unit_id: pcs.id,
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
        admin.user_id,
    )
    .await
    .unwrap();

    // Sale 2: Product B via QRIS
    let _sale_b = checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc.id,
            customer_name: None,
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod_b.product.id,
                product_unit_id: prod_b.units[0].id,
                unit_id: pcs.id,
                qty_input: dec!(1),
                unit_price: dec!(20000),
                discount_amount: dec!(0),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "QRIS".to_string(),
                amount: dec!(20000),
                reference_number: None,
            }],
        },
        admin.user_id,
    )
    .await
    .unwrap();

    // Verify multi-byte UTF-8 store_name formatting in center_line
    let mut settings = get_store_config(&pool).await.unwrap();
    settings.store_name = "Toko Éclair — Café Crème Brulee!".to_string();
    let sale_detail = get_sale_detail(&pool, sale_a.sale_id).await.unwrap();
    let receipt_txt = format_sale_receipt(&settings, &sale_detail, 58);
    assert!(receipt_txt.contains("TOKO ÉCLAIR"));
    assert!(!receipt_txt.contains("Lokasi:"));

    // Verify sales_report product_id filter applies to by_cashier and by_payment_method
    let filtered = sales_report(
        &pool,
        ReportFilter {
            start_date: Some(Utc::now() - chrono::Duration::hours(1)),
            end_date: Some(Utc::now() + chrono::Duration::hours(1)),
            location_id: None,
            category_id: None,
            product_id: Some(prod_a.product.id),
            cashier_id: None,
            payment_method: None,
            status: Some("COMPLETED".to_string()),
            search: None,
        },
    )
    .await
    .unwrap();

    assert_eq!(filtered.items.len(), 1);
    assert_eq!(filtered.by_cashier.len(), 1);
    assert_eq!(filtered.by_cashier[0].transaction_count, 1);
    assert_eq!(filtered.by_cashier[0].net_sales, dec!(10000));
    assert_eq!(filtered.by_payment_method.len(), 1);
    assert_eq!(filtered.by_payment_method[0].payment_method, "CASH");

    teardown_test_db(pool, profile, db_name).await;
}

#[tokio::test]
async fn test_concurrent_dual_super_admin_mutual_deactivation_cannot_lock_out() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin1 = get_admin_session(&pool).await;
    let roles = role_list(&pool).await.unwrap();
    let super_admin_role_id = roles.iter().find(|r| r.is_system).unwrap().id;

    let admin2 = user_create(
        &pool,
        admin1.user_id,
        &admin1.username,
        UserCreateInput {
            username: "admin2".to_string(),
            full_name: "Second Super Admin".to_string(),
            phone: None,
            email: None,
            password: "password123".to_string(),
            role_id: super_admin_role_id,
            is_active: Some(true),
            must_change_password: Some(false),
        },
    )
    .await
    .unwrap();

    // admin1 tries to deactivate admin2 while admin2 simultaneously tries to deactivate admin1
    let barrier = Arc::new(tokio::sync::Barrier::new(2));
    let pool1 = pool.clone();
    let pool2 = pool.clone();
    let b1 = barrier.clone();
    let b2 = barrier.clone();
    let a1_id = admin1.user_id;
    let a1_name = admin1.username.clone();
    let a2_id = admin2.id;
    let a2_name = admin2.username.clone();

    let t1 = tokio::spawn(async move {
        b1.wait().await;
        user_update(
            &pool1,
            a1_id,
            &a1_name,
            a2_id,
            UserUpdateInput {
                full_name: "Second Super Admin".to_string(),
                phone: None,
                email: None,
                role_id: super_admin_role_id,
                is_active: false,
            },
        )
        .await
    });

    let t2 = tokio::spawn(async move {
        b2.wait().await;
        user_update(
            &pool2,
            a2_id,
            &a2_name,
            a1_id,
            UserUpdateInput {
                full_name: "Administrator".to_string(),
                phone: None,
                email: None,
                role_id: super_admin_role_id,
                is_active: false,
            },
        )
        .await
    });

    let (r1, r2) = tokio::join!(t1, t2);
    let r1 = r1.unwrap();
    let r2 = r2.unwrap();
    assert!(
        (r1.is_ok() && r2.is_err()) || (r1.is_err() && r2.is_ok()),
        "Exactly one deactivation must succeed and the other must be rejected, got r1={:?}, r2={:?}",
        r1,
        r2
    );

    let active_admins: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM users u JOIN roles r ON r.id = u.role_id WHERE r.is_system = TRUE AND u.is_active = TRUE",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(active_admins, 1);

    teardown_test_db(pool, profile, db_name).await;
}

#[tokio::test]
async fn test_inventory_only_master_list_access_and_audit_export_rbac_boundary() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin = get_admin_session(&pool).await;
    let perms = permission_list(&pool).await.unwrap();

    let inv_view_id = perms.iter().find(|p| p.code == "inventory.view").unwrap().id;
    let inv_rec_id = perms.iter().find(|p| p.code == "inventory.receipt").unwrap().id;
    let rep_export_id = perms.iter().find(|p| p.code == "reports.export").unwrap().id;
    let audit_view_id = perms.iter().find(|p| p.code == "audit.view").unwrap().id;

    // 1. Inventory-only role (no master.view / master.manage)
    let inv_role = role_create(
        &pool,
        admin.user_id,
        &admin.username,
        RoleCreateInput {
            name: "Warehouse Clerk".to_string(),
            description: None,
            permission_ids: vec![inv_view_id, inv_rec_id],
        },
    )
    .await
    .unwrap();

    user_create(
        &pool,
        admin.user_id,
        &admin.username,
        UserCreateInput {
            username: "gudang1".to_string(),
            full_name: "Gudang One".to_string(),
            phone: None,
            email: None,
            password: "password123".to_string(),
            role_id: inv_role.id,
            is_active: Some(true),
            must_change_password: Some(false),
        },
    )
    .await
    .unwrap();

    let inv_session = auth_service::login(
        &pool,
        LoginRequest {
            username: "gudang1".to_string(),
            password: "password123".to_string(),
        },
    )
    .await
    .unwrap();

    let state = AppState::new(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    state.set_session(Some(inv_session)).await;

    // Matches READ_MASTER_PERMISSIONS in master_cmd.rs
    let read_master_perms = &[
        "master.view",
        "master.manage",
        "inventory.view",
        "inventory.receipt",
        "inventory.issue",
        "inventory.adjust",
        "inventory.transfer",
    ];
    assert!(state.require_any_permission(read_master_perms).await.is_ok());
    assert!(matches!(
        state.require_permission("master.manage").await,
        Err(AppError::PermissionDenied(_))
    ));

    // 2. reports.export-only role must NOT pass audit.view guard (AUDIT_TRAIL Excel export)
    let exporter_role = role_create(
        &pool,
        admin.user_id,
        &admin.username,
        RoleCreateInput {
            name: "Report Exporter".to_string(),
            description: None,
            permission_ids: vec![rep_export_id],
        },
    )
    .await
    .unwrap();

    user_create(
        &pool,
        admin.user_id,
        &admin.username,
        UserCreateInput {
            username: "exporter1".to_string(),
            full_name: "Exporter One".to_string(),
            phone: None,
            email: None,
            password: "password123".to_string(),
            role_id: exporter_role.id,
            is_active: Some(true),
            must_change_password: Some(false),
        },
    )
    .await
    .unwrap();

    let exp_session = auth_service::login(
        &pool,
        LoginRequest {
            username: "exporter1".to_string(),
            password: "password123".to_string(),
        },
    )
    .await
    .unwrap();
    state.set_session(Some(exp_session)).await;
    assert!(state.require_permission("reports.export").await.is_ok());
    assert!(matches!(
        state.require_permission("audit.view").await,
        Err(AppError::PermissionDenied(_))
    ));

    // 3. audit.view role passes audit.view guard
    let auditor_role = role_create(
        &pool,
        admin.user_id,
        &admin.username,
        RoleCreateInput {
            name: "Auditor Only".to_string(),
            description: None,
            permission_ids: vec![audit_view_id],
        },
    )
    .await
    .unwrap();

    user_create(
        &pool,
        admin.user_id,
        &admin.username,
        UserCreateInput {
            username: "auditor1".to_string(),
            full_name: "Auditor One".to_string(),
            phone: None,
            email: None,
            password: "password123".to_string(),
            role_id: auditor_role.id,
            is_active: Some(true),
            must_change_password: Some(false),
        },
    )
    .await
    .unwrap();

    let aud_session = auth_service::login(
        &pool,
        LoginRequest {
            username: "auditor1".to_string(),
            password: "password123".to_string(),
        },
    )
    .await
    .unwrap();
    state.set_session(Some(aud_session)).await;
    assert!(state.require_permission("audit.view").await.is_ok());

    teardown_test_db(pool, profile, db_name).await;
}

#[tokio::test]
async fn test_self_service_own_profile_update_and_username_password_guard() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin = get_admin_session(&pool).await;

    let perms = permission_list(&pool).await.unwrap();
    let pos_access_id = perms.iter().find(|p| p.code == "pos.access").unwrap().id;
    let cashier_role = role_create(
        &pool,
        admin.user_id,
        &admin.username,
        RoleCreateInput {
            name: "Kasir Self Profile".to_string(),
            description: None,
            permission_ids: vec![pos_access_id],
        },
    )
    .await
    .unwrap();

    // Non-admin user without users.manage permission
    let kasir = user_create(
        &pool,
        admin.user_id,
        &admin.username,
        UserCreateInput {
            username: "kasir_satu".to_string(),
            full_name: "Kasir Satu".to_string(),
            phone: Some("0811111".to_string()),
            email: Some("kasir1@toko.id".to_string()),
            password: "password123".to_string(),
            role_id: cashier_role.id,
            is_active: Some(true),
            must_change_password: Some(false),
        },
    )
    .await
    .unwrap();

    // Another user to test uniqueness rejection
    user_create(
        &pool,
        admin.user_id,
        &admin.username,
        UserCreateInput {
            username: "kasir_dua".to_string(),
            full_name: "Kasir Dua".to_string(),
            phone: None,
            email: Some("kasir2@toko.id".to_string()),
            password: "password123".to_string(),
            role_id: cashier_role.id,
            is_active: Some(true),
            must_change_password: Some(false),
        },
    )
    .await
    .unwrap();

    let kasir_session = auth_service::login(
        &pool,
        LoginRequest {
            username: "kasir_satu".to_string(),
            password: "password123".to_string(),
        },
    )
    .await
    .unwrap();

    let state = AppState::new(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    state.set_pool(Some(pool.clone())).await;
    state.set_session(Some(kasir_session)).await;

    // 1. Logged-in cashier can read own profile without users.manage
    let fetched = get_own_profile_with_state(&state).await.unwrap();
    assert_eq!(fetched.user_id, kasir.id);
    assert_eq!(fetched.username, "kasir_satu");
    assert_eq!(fetched.role_name, "Kasir Self Profile");

    // 2. Updating full_name, phone, email without changing username works with no password
    let res1 = update_own_profile_with_state(
        &state,
        UpdateOwnProfileRequest {
            username: "kasir_satu".to_string(),
            full_name: "Kasir Satu Updated".to_string(),
            phone: Some("0899999".to_string()),
            email: Some("kasir1.new@toko.id".to_string()),
            current_password: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(res1.profile.full_name, "Kasir Satu Updated");
    assert_eq!(res1.profile.phone.as_deref(), Some("0899999"));
    assert_eq!(res1.session.full_name, "Kasir Satu Updated");
    assert_eq!(
        state.get_session().await.unwrap().full_name,
        "Kasir Satu Updated"
    );

    // 3. Changing username without current_password OR with wrong password is rejected
    let no_pwd = update_own_profile_with_state(
        &state,
        UpdateOwnProfileRequest {
            username: "kasir_baru".to_string(),
            full_name: "Kasir Satu Updated".to_string(),
            phone: None,
            email: None,
            current_password: None,
        },
    )
    .await;
    assert!(matches!(no_pwd, Err(AppError::Auth(_))));

    let wrong_pwd = update_own_profile_with_state(
        &state,
        UpdateOwnProfileRequest {
            username: "kasir_baru".to_string(),
            full_name: "Kasir Satu Updated".to_string(),
            phone: None,
            email: None,
            current_password: Some("wrongpass".to_string()),
        },
    )
    .await;
    assert!(matches!(wrong_pwd, Err(AppError::Auth(_))));

    // 4. Duplicate username or email against another user is rejected even with valid password
    let dup_user = update_own_profile_with_state(
        &state,
        UpdateOwnProfileRequest {
            username: "kasir_dua".to_string(),
            full_name: "Kasir Satu Updated".to_string(),
            phone: None,
            email: None,
            current_password: Some("password123".to_string()),
        },
    )
    .await;
    assert!(matches!(dup_user, Err(AppError::Validation(_))));

    let dup_email = update_own_profile_with_state(
        &state,
        UpdateOwnProfileRequest {
            username: "kasir_satu".to_string(),
            full_name: "Kasir Satu Updated".to_string(),
            phone: None,
            email: Some("KASIR2@TOKO.ID".to_string()),
            current_password: Some("password123".to_string()),
        },
    )
    .await;
    assert!(matches!(dup_email, Err(AppError::Validation(_))));

    // 5. Valid current_password allows username change and refreshes AppState session + DB + audit
    let res2 = update_own_profile_with_state(
        &state,
        UpdateOwnProfileRequest {
            username: "kasir_baru".to_string(),
            full_name: "Kasir Baru".to_string(),
            phone: Some("08123456".to_string()),
            email: Some("kasir1.new@toko.id".to_string()),
            current_password: Some("password123".to_string()),
        },
    )
    .await
    .unwrap();
    assert_eq!(res2.profile.username, "kasir_baru");
    assert_eq!(res2.session.username, "kasir_baru");
    assert_eq!(state.get_session().await.unwrap().username, "kasir_baru");

    // Verify login works with the new username and old username fails
    assert!(auth_service::login(
        &pool,
        LoginRequest {
            username: "kasir_satu".to_string(),
            password: "password123".to_string(),
        },
    )
    .await
    .is_err());

    let relogin = auth_service::login(
        &pool,
        LoginRequest {
            username: "kasir_baru".to_string(),
            password: "password123".to_string(),
        },
    )
    .await
    .unwrap();
    assert_eq!(relogin.user_id, kasir.id);
    assert_eq!(relogin.full_name, "Kasir Baru");

    let audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_logs WHERE action = 'UPDATE_PROFILE' AND entity_name = 'users' AND user_id = $1",
    )
    .bind(kasir.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audit_count, 2);

    teardown_test_db(pool, profile, db_name).await;
}
