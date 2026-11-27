use std::sync::Arc;

use chrono::{Duration, Utc};
use lunapos_lib::db::init::initialize_database;
use lunapos_lib::error::AppError;
use lunapos_lib::models::ar_ap::*;
use lunapos_lib::models::auth::DatabaseProfile;
use lunapos_lib::models::master::*;
use lunapos_lib::models::pos::*;
use lunapos_lib::services::ar_ap_service;
use lunapos_lib::services::master_service::*;
use lunapos_lib::services::pos_service;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use sqlx::postgres::PgConnectOptions;
use sqlx::{ConnectOptions, Connection, PgPool, Row};
use uuid::Uuid;

async fn setup_test_db() -> (PgPool, DatabaseProfile, String) {
    let test_db_name = format!("lunapos_test_m4_{}", Uuid::new_v4().simple());
    let profile = DatabaseProfile {
        id: Uuid::new_v4(),
        profile_name: "Test M4 Profile".to_string(),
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
    assert_eq!(status.tables_migrated, 30);
    assert_eq!(status.views_migrated, 3);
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

async fn get_admin_user_id(pool: &PgPool) -> Uuid {
    sqlx::query_scalar("SELECT id FROM users WHERE username = 'admin'")
        .fetch_one(pool)
        .await
        .expect("Seeded admin user must exist")
}

async fn seed_multi_unit_product(
    pool: &PgPool,
    sku: &str,
    name: &str,
    pcs_barcode: Option<&str>,
    pack_barcode: Option<&str>,
    dus_barcode: Option<&str>,
) -> (ProductWithUnits, ProductUnitDetail, ProductUnitDetail, ProductUnitDetail) {
    let cat = category_create(
        pool,
        CategoryInput {
            name: format!("Cat-{}", sku),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_pcs = unit_create(
        pool,
        UnitInput {
            name: format!("Pieces-{}", sku),
            symbol: "Pcs".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_pack = unit_create(
        pool,
        UnitInput {
            name: format!("Pack-{}", sku),
            symbol: "Pack".to_string(),
            measurement_type: "PACKAGING".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_dus = unit_create(
        pool,
        UnitInput {
            name: format!("Dus-{}", sku),
            symbol: "Dus".to_string(),
            measurement_type: "PACKAGING".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let prod = product_create(
        pool,
        ProductCreateInput {
            sku: sku.to_string(),
            name: name.to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_pcs.id,
            min_stock_qty: dec!(5),
            min_stock_unit_id: u_pcs.id,
            reorder_point_qty: dec!(10),
            reorder_point_unit_id: u_pcs.id,
            units: vec![
                ProductUnitInput {
                    id: None,
                    from_unit_id: u_pcs.id,
                    to_unit_id: u_pcs.id,
                    conversion_factor: dec!(1),
                    barcode: pcs_barcode.map(|s| s.to_string()),
                    selling_price: dec!(5000),
                    is_base_unit: true,
                },
                ProductUnitInput {
                    id: None,
                    from_unit_id: u_pack.id,
                    to_unit_id: u_pcs.id,
                    conversion_factor: dec!(10),
                    barcode: pack_barcode.map(|s| s.to_string()),
                    selling_price: dec!(48000),
                    is_base_unit: false,
                },
                ProductUnitInput {
                    id: None,
                    from_unit_id: u_dus.id,
                    to_unit_id: u_pack.id,
                    conversion_factor: dec!(2),
                    barcode: dus_barcode.map(|s| s.to_string()),
                    selling_price: dec!(90000),
                    is_base_unit: false,
                },
            ],
        },
    )
    .await
    .unwrap();

    let pcs_unit = prod
        .units
        .iter()
        .find(|u| u.from_unit_id == u_pcs.id)
        .unwrap()
        .clone();
    let pack_unit = prod
        .units
        .iter()
        .find(|u| u.from_unit_id == u_pack.id)
        .unwrap()
        .clone();
    let dus_unit = prod
        .units
        .iter()
        .find(|u| u.from_unit_id == u_dus.id)
        .unwrap()
        .clone();

    (prod, pcs_unit, pack_unit, dus_unit)
}

#[tokio::test]
async fn test_1_pos_barcode_scan_cash_checkout_and_fifo_depletion() {
    let (pool, profile, test_db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let loc = pos_service::get_default_pos_location(&pool).await.unwrap();
    assert!(loc.is_default_pos);

    let (prod, pcs_unit, pack_unit, _dus_unit) = seed_multi_unit_product(
        &pool,
        "MIE-001",
        "Mie Instan Goreng",
        Some("8990001001"),
        Some("8990001010"),
        Some("8990001020"),
    )
    .await;

    let now = Utc::now();
    let b1_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO inventory_batches (product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES ($1, $2, 'B1-OLD', $3, 10, 10, 3000, 'RECEIPT')
        RETURNING id
        "#,
    )
    .bind(prod.product.id)
    .bind(loc.id)
    .bind(now - Duration::days(5))
    .fetch_one(&pool)
    .await
    .unwrap();

    let b2_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO inventory_batches (product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES ($1, $2, 'B2-NEW', $3, 20, 20, 4000, 'RECEIPT')
        RETURNING id
        "#,
    )
    .bind(prod.product.id)
    .bind(loc.id)
    .bind(now - Duration::days(1))
    .fetch_one(&pool)
    .await
    .unwrap();

    // Barcode scan with whitespace/CRLF
    let scan = pos_service::scan_barcode(&pool, "  8990001010 \r\n ".to_string(), Some(loc.id))
        .await
        .expect("Barcode scan should succeed");
    assert_eq!(scan.product_id, prod.product.id);
    assert_eq!(scan.product_unit_id, pack_unit.id);
    assert_eq!(scan.factor_to_base, dec!(10.0000));
    assert_eq!(scan.selling_price, dec!(48000.00));
    assert_eq!(scan.available_qty_base, dec!(30.0000));
    assert_eq!(scan.units.len(), 3);

    // Unknown barcode returns NotFound
    let not_found = pos_service::scan_barcode(&pool, "99999999".to_string(), None)
        .await
        .unwrap_err();
    assert!(matches!(not_found, AppError::NotFound(_)));

    // Checkout: 1 Pack (48,000 - 2,000 disc = 46,000) + 2 Pcs (10,000) = 56,000
    // Invoice discount = 6,000 -> Net = 50,000; Tax 11% = 5,500; Grand total = 55,500
    // Cash tendered = 100,000 -> Change = 44,500
    let res = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc.id,
            customer_name: Some("Budi Santoso".to_string()),
            customer_phone: None,
            invoice_discount: dec!(6000),
            due_date: None,
            notes: Some("Kasir cepat".to_string()),
            items: vec![
                PosCheckoutItemInput {
                    product_id: prod.product.id,
                    product_unit_id: pack_unit.id,
                    unit_id: pack_unit.from_unit_id,
                    qty_input: dec!(1),
                    unit_price: pack_unit.selling_price,
                    discount_amount: dec!(2000),
                },
                PosCheckoutItemInput {
                    product_id: prod.product.id,
                    product_unit_id: pcs_unit.id,
                    unit_id: pcs_unit.from_unit_id,
                    qty_input: dec!(2),
                    unit_price: pcs_unit.selling_price,
                    discount_amount: dec!(0),
                },
            ],
            payments: vec![PosPaymentInput {
                payment_method: "CASH".to_string(),
                amount: dec!(100000),
                reference_number: None,
            }],
        },
        admin_id,
    )
    .await
    .expect("Cash checkout should succeed");

    assert_eq!(res.subtotal, dec!(56000.00));
    assert_eq!(res.discount_amount, dec!(6000.00));
    assert_eq!(res.tax_amount, dec!(5500.00));
    assert_eq!(res.grand_total, dec!(55500.00));
    assert_eq!(res.paid_amount, dec!(100000.00));
    assert_eq!(res.change_amount, dec!(44500.00));
    assert_eq!(res.payment_status, "PAID");
    assert!(res.ledger_id.is_none());
    assert!(res.receipt_printed);
    assert!(res.drawer_kicked);
    assert!(res.receipt_text.contains(&res.invoice_number));

    // Verify FIFO depletion: 10 from B1 @ 3000 (0 left), 2 from B2 @ 4000 (18 left)
    let rem_b1: Decimal =
        sqlx::query_scalar("SELECT remaining_qty_base FROM inventory_batches WHERE id = $1")
            .bind(b1_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let rem_b2: Decimal =
        sqlx::query_scalar("SELECT remaining_qty_base FROM inventory_batches WHERE id = $1")
            .bind(b2_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rem_b1, dec!(0));
    assert_eq!(rem_b2, dec!(18));

    // Verify total COGS across sale_items = 10*3000 + 2*4000 = 38,000
    let total_cogs: Decimal =
        sqlx::query_scalar("SELECT SUM(total_cogs_fifo) FROM sale_items WHERE sale_id = $1")
            .bind(res.sale_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(total_cogs, dec!(38000.00));

    // Verify stock movements (SALE, negative delta summing to -12)
    let net_delta: Decimal = sqlx::query_scalar(
        "SELECT SUM(qty_base_delta) FROM stock_movements WHERE reference_type = 'SALE' AND reference_id = $1 AND movement_type = 'SALE'",
    )
    .bind(res.sale_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(net_delta, dec!(-12));

    // Verify audit log
    let audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_logs WHERE entity_name = 'sales' AND entity_id = $1 AND action = 'CREATE'",
    )
    .bind(res.sale_id.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(audit_count, 1);

    let detail = pos_service::get_sale_detail(&pool, res.sale_id).await.unwrap();
    assert_eq!(detail.items.len(), 2);
    assert_eq!(detail.payments.len(), 1);

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_2_pos_split_payment_overpayment_guard_and_unit_switching() {
    let (pool, profile, test_db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let loc = pos_service::get_default_pos_location(&pool).await.unwrap();

    let (prod, _pcs_unit, pack_unit, dus_unit) = seed_multi_unit_product(
        &pool,
        "KOPI-M4",
        "Kopi Susu Kaleng",
        Some("899111001"),
        Some("899111010"),
        Some("899111020"),
    )
    .await;

    sqlx::query(
        r#"
        INSERT INTO inventory_batches (product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES ($1, $2, 'LOT-KOPI-1', 100, 100, 3500, 'RECEIPT')
        "#,
    )
    .bind(prod.product.id)
    .bind(loc.id)
    .execute(&pool)
    .await
    .unwrap();

    // 2 Dus (2 * 20 = 40 Pcs, 2 * 90,000 = 180,000) + 1 Pack (10 Pcs, 48,000)
    // Subtotal = 228,000; 11% tax = 25,080; Grand total = 253,080
    let items = vec![
        PosCheckoutItemInput {
            product_id: prod.product.id,
            product_unit_id: dus_unit.id,
            unit_id: dus_unit.from_unit_id,
            qty_input: dec!(2),
            unit_price: dus_unit.selling_price,
            discount_amount: dec!(0),
        },
        PosCheckoutItemInput {
            product_id: prod.product.id,
            product_unit_id: pack_unit.id,
            unit_id: pack_unit.from_unit_id,
            qty_input: dec!(1),
            unit_price: pack_unit.selling_price,
            discount_amount: dec!(0),
        },
    ];

    // Non-cash overpayment must be rejected
    let non_cash_err = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc.id,
            customer_name: None,
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: items.clone(),
            payments: vec![PosPaymentInput {
                payment_method: "QRIS".to_string(),
                amount: dec!(300000),
                reference_number: Some("QRIS-OVER".to_string()),
            }],
        },
        admin_id,
    )
    .await
    .unwrap_err();
    assert!(matches!(non_cash_err, AppError::Validation(_)));

    // Split payment: QRIS 100k + DEBIT_CARD 100k + CASH 100k = 300k; change = 46,920 (covered by CASH 100k)
    let split_res = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc.id,
            customer_name: None,
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: Some("Split payment".to_string()),
            items,
            payments: vec![
                PosPaymentInput {
                    payment_method: "QRIS".to_string(),
                    amount: dec!(100000),
                    reference_number: Some("QR-001".to_string()),
                },
                PosPaymentInput {
                    payment_method: "DEBIT_CARD".to_string(),
                    amount: dec!(100000),
                    reference_number: Some("EDC-7788".to_string()),
                },
                PosPaymentInput {
                    payment_method: "CASH".to_string(),
                    amount: dec!(100000),
                    reference_number: None,
                },
            ],
        },
        admin_id,
    )
    .await
    .expect("Split payment checkout should succeed");

    assert_eq!(split_res.grand_total, dec!(253080.00));
    assert_eq!(split_res.paid_amount, dec!(300000.00));
    assert_eq!(split_res.change_amount, dec!(46920.00));
    assert_eq!(split_res.payment_status, "PAID");
    assert!(split_res.drawer_kicked);

    let pay_count: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sale_payments WHERE sale_id = $1")
        .bind(split_res.sale_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(pay_count, 3);

    // Remaining stock should be 100 - 50 = 50
    let rem_after: Decimal = sqlx::query_scalar(
        "SELECT remaining_qty_base FROM inventory_batches WHERE product_id = $1",
    )
    .bind(prod.product.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rem_after, dec!(50));

    // Insufficient stock must roll back completely (trying to buy 3 Dus = 60 Pcs when 50 remain)
    let insuf_err = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc.id,
            customer_name: None,
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod.product.id,
                product_unit_id: dus_unit.id,
                unit_id: dus_unit.from_unit_id,
                qty_input: dec!(3),
                unit_price: dus_unit.selling_price,
                discount_amount: dec!(0),
            }],
            payments: vec![],
        },
        admin_id,
    )
    .await
    .unwrap_err();
    assert!(matches!(insuf_err, AppError::Validation(_)));

    let rem_unchanged: Decimal = sqlx::query_scalar(
        "SELECT remaining_qty_base FROM inventory_batches WHERE product_id = $1",
    )
    .bind(prod.product.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rem_unchanged, dec!(50));

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_3_pos_piutang_unpaid_and_partial_creates_receivable() {
    let (pool, profile, test_db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let loc = pos_service::get_default_pos_location(&pool).await.unwrap();

    let (prod, pcs_unit, pack_unit, _dus_unit) =
        seed_multi_unit_product(&pool, "BERAS-M4", "Beras Pandan Wangi", None, None, None).await;

    sqlx::query(
        r#"
        INSERT INTO inventory_batches (product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES ($1, $2, 'LOT-BERAS-1', 100, 100, 3000, 'RECEIPT')
        "#,
    )
    .bind(prod.product.id)
    .bind(loc.id)
    .execute(&pool)
    .await
    .unwrap();

    // Missing customer_name must be rejected for UNPAID
    let missing_cust_err = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc.id,
            customer_name: Some("   ".to_string()),
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod.product.id,
                product_unit_id: pack_unit.id,
                unit_id: pack_unit.from_unit_id,
                qty_input: dec!(1),
                unit_price: pack_unit.selling_price,
                discount_amount: dec!(0),
            }],
            payments: vec![],
        },
        admin_id,
    )
    .await
    .unwrap_err();
    assert!(matches!(missing_cust_err, AppError::Validation(_)));

    // 1. UNPAID sale (1 Pack = 48,000 + 11% tax 5,280 = 53,280)
    let due_date = Utc::now().date_naive() + Duration::days(14);
    let unpaid_res = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc.id,
            customer_name: Some("Warung Bu Siti".to_string()),
            customer_phone: Some("08123456789".to_string()),
            invoice_discount: dec!(0),
            due_date: Some(due_date),
            notes: Some("Piutang 14 hari".to_string()),
            items: vec![PosCheckoutItemInput {
                product_id: prod.product.id,
                product_unit_id: pack_unit.id,
                unit_id: pack_unit.from_unit_id,
                qty_input: dec!(1),
                unit_price: pack_unit.selling_price,
                discount_amount: dec!(0),
            }],
            payments: vec![],
        },
        admin_id,
    )
    .await
    .expect("UNPAID sale should succeed");

    assert_eq!(unpaid_res.payment_status, "UNPAID");
    assert_eq!(unpaid_res.grand_total, dec!(53280.00));
    assert_eq!(unpaid_res.paid_amount, dec!(0.00));
    assert!(!unpaid_res.drawer_kicked);
    let unpaid_ledger_id = unpaid_res.ledger_id.expect("Receivable ledger must be created");

    let unpaid_ledger = ar_ap_service::get_ledger_detail(&pool, unpaid_ledger_id)
        .await
        .unwrap();
    assert_eq!(unpaid_ledger.ledger.ledger_type, "RECEIVABLE");
    assert_eq!(unpaid_ledger.ledger.reference_type, "SALE");
    assert_eq!(unpaid_ledger.ledger.reference_id, Some(unpaid_res.sale_id));
    assert_eq!(unpaid_ledger.ledger.counterparty_name, "Warung Bu Siti");
    assert_eq!(unpaid_ledger.ledger.status, "OPEN");
    assert_eq!(unpaid_ledger.ledger.total_amount, dec!(53280.00));
    assert_eq!(unpaid_ledger.ledger.paid_amount, dec!(0.00));
    assert_eq!(unpaid_ledger.ledger.remaining_amount, dec!(53280.00));

    // 2. PARTIAL sale (10 Pcs = 50,000 + 11% tax 5,500 = 55,500; DP = 20,000 CASH)
    let partial_res = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc.id,
            customer_name: Some("Pak Joko".to_string()),
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: Some(due_date),
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod.product.id,
                product_unit_id: pcs_unit.id,
                unit_id: pcs_unit.from_unit_id,
                qty_input: dec!(10),
                unit_price: pcs_unit.selling_price,
                discount_amount: dec!(0),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "CASH".to_string(),
                amount: dec!(20000),
                reference_number: None,
            }],
        },
        admin_id,
    )
    .await
    .expect("PARTIAL sale should succeed");

    assert_eq!(partial_res.payment_status, "PARTIAL");
    assert_eq!(partial_res.paid_amount, dec!(20000.00));
    assert_eq!(partial_res.change_amount, dec!(0.00));
    assert!(partial_res.drawer_kicked);
    let partial_ledger_id = partial_res.ledger_id.expect("Receivable ledger must be created");

    let partial_ledger = ar_ap_service::get_ledger_detail(&pool, partial_ledger_id)
        .await
        .unwrap();
    assert_eq!(partial_ledger.ledger.status, "PARTIAL");
    assert_eq!(partial_ledger.ledger.total_amount, dec!(55500.00));
    assert_eq!(partial_ledger.ledger.paid_amount, dec!(20000.00));
    assert_eq!(partial_ledger.ledger.remaining_amount, dec!(35500.00));

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_4_pos_void_sale_restores_fifo_and_voids_receivable() {
    let (pool, profile, test_db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let loc = pos_service::get_default_pos_location(&pool).await.unwrap();

    let (prod, pcs_unit, _pack_unit, _dus_unit) =
        seed_multi_unit_product(&pool, "VOID-001", "Gula Pasir 1kg", None, None, None).await;

    let now = Utc::now();
    let b1_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO inventory_batches (product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES ($1, $2, 'VOID-B1', $3, 10, 10, 3000, 'RECEIPT')
        RETURNING id
        "#,
    )
    .bind(prod.product.id)
    .bind(loc.id)
    .bind(now - Duration::days(3))
    .fetch_one(&pool)
    .await
    .unwrap();

    let b2_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO inventory_batches (product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES ($1, $2, 'VOID-B2', $3, 15, 15, 3500, 'RECEIPT')
        RETURNING id
        "#,
    )
    .bind(prod.product.id)
    .bind(loc.id)
    .bind(now - Duration::days(1))
    .fetch_one(&pool)
    .await
    .unwrap();

    // Sell 15 Pcs UNPAID (consumes 10 from B1, 5 from B2)
    let sale_res = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc.id,
            customer_name: Some("Pelanggan Void".to_string()),
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod.product.id,
                product_unit_id: pcs_unit.id,
                unit_id: pcs_unit.from_unit_id,
                qty_input: dec!(15),
                unit_price: pcs_unit.selling_price,
                discount_amount: dec!(0),
            }],
            payments: vec![],
        },
        admin_id,
    )
    .await
    .unwrap();

    let ledger_id = sale_res.ledger_id.unwrap();

    // Empty void reason rejected
    let empty_err = pos_service::void_sale(&pool, sale_res.sale_id, "   ".to_string(), admin_id)
        .await
        .unwrap_err();
    assert!(matches!(empty_err, AppError::Validation(_)));

    // Void with valid reason
    let void_res = pos_service::void_sale(
        &pool,
        sale_res.sale_id,
        "Pelanggan membatalkan pesanan".to_string(),
        admin_id,
    )
    .await
    .expect("Void sale should succeed");
    assert!(void_res.voided);

    // Check sale status and audit fields
    let sale_row = sqlx::query("SELECT status, voided_by, voided_at, void_reason FROM sales WHERE id = $1")
        .bind(sale_res.sale_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(sale_row.get::<String, _>("status"), "VOIDED");
    assert_eq!(sale_row.get::<Option<Uuid>, _>("voided_by"), Some(admin_id));
    assert!(sale_row.get::<Option<chrono::DateTime<Utc>>, _>("voided_at").is_some());
    assert_eq!(
        sale_row.get::<Option<String>, _>("void_reason").as_deref(),
        Some("Pelanggan membatalkan pesanan")
    );

    // Check batches restored to exact original quantities
    let rem_b1: Decimal =
        sqlx::query_scalar("SELECT remaining_qty_base FROM inventory_batches WHERE id = $1")
            .bind(b1_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let rem_b2: Decimal =
        sqlx::query_scalar("SELECT remaining_qty_base FROM inventory_batches WHERE id = $1")
            .bind(b2_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rem_b1, dec!(10));
    assert_eq!(rem_b2, dec!(15));

    // Net stock_movements delta for sale_id must be 0
    let net_mov: Decimal = sqlx::query_scalar(
        "SELECT SUM(qty_base_delta) FROM stock_movements WHERE reference_type = 'SALE' AND reference_id = $1",
    )
    .bind(sale_res.sale_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(net_mov, dec!(0));

    // Linked receivable ledger must be VOID
    let ledger_status: String =
        sqlx::query_scalar("SELECT status FROM debt_receivable_ledgers WHERE id = $1")
            .bind(ledger_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(ledger_status, "VOID");

    // Audit log VOID_SALE exists
    let void_audit_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM audit_logs WHERE entity_name = 'sales' AND entity_id = $1 AND action = 'VOID_SALE'",
    )
    .bind(sale_res.sale_id.to_string())
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(void_audit_count, 1);

    // Double void rejected
    let double_err = pos_service::void_sale(
        &pool,
        sale_res.sale_id,
        "Second void attempt".to_string(),
        admin_id,
    )
    .await
    .unwrap_err();
    assert!(matches!(double_err, AppError::Validation(_)));

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_5_pos_void_rejected_if_receivable_has_payments() {
    let (pool, profile, test_db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let loc = pos_service::get_default_pos_location(&pool).await.unwrap();

    let (prod, pcs_unit, _pack_unit, _dus_unit) =
        seed_multi_unit_product(&pool, "VOID-PAY", "Teh Botol", None, None, None).await;

    let batch_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO inventory_batches (product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES ($1, $2, 'VP-B1', 50, 50, 2500, 'RECEIPT')
        RETURNING id
        "#,
    )
    .bind(prod.product.id)
    .bind(loc.id)
    .fetch_one(&pool)
    .await
    .unwrap();

    // Sell 10 Pcs UNPAID -> grand total 55,500
    let sale_res = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc.id,
            customer_name: Some("Toko Cicil".to_string()),
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod.product.id,
                product_unit_id: pcs_unit.id,
                unit_id: pcs_unit.from_unit_id,
                qty_input: dec!(10),
                unit_price: pcs_unit.selling_price,
                discount_amount: dec!(0),
            }],
            payments: vec![],
        },
        admin_id,
    )
    .await
    .unwrap();

    let ledger_id = sale_res.ledger_id.unwrap();

    // Record an installment payment of 20,000
    let pmt = ar_ap_service::record_payment(
        &pool,
        ArApPaymentInput {
            ledger_id,
            amount: dec!(20000),
            payment_method: "TRANSFER".to_string(),
            reference_number: Some("TRF-01".to_string()),
            notes: Some("Cicilan 1".to_string()),
        },
        admin_id,
    )
    .await
    .unwrap();
    assert_eq!(pmt.new_status, "PARTIAL");

    // Attempt to void sale -> must be rejected
    let void_err = pos_service::void_sale(
        &pool,
        sale_res.sale_id,
        "Coba void setelah cicilan".to_string(),
        admin_id,
    )
    .await
    .unwrap_err();
    match &void_err {
        AppError::Validation(msg) => {
            assert!(
                msg.to_lowercase().contains("installment") || msg.to_lowercase().contains("payment"),
                "Unexpected error message: {}",
                msg
            );
        }
        other => panic!("Expected Validation error, got {:?}", other),
    }

    // Verify sale remains COMPLETED, ledger remains PARTIAL, stock remains 40
    let sale_status: String = sqlx::query_scalar("SELECT status FROM sales WHERE id = $1")
        .bind(sale_res.sale_id)
        .fetch_one(&pool)
        .await
        .unwrap();
    let ledger_status: String =
        sqlx::query_scalar("SELECT status FROM debt_receivable_ledgers WHERE id = $1")
            .bind(ledger_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let rem_qty: Decimal =
        sqlx::query_scalar("SELECT remaining_qty_base FROM inventory_batches WHERE id = $1")
            .bind(batch_id)
            .fetch_one(&pool)
            .await
            .unwrap();

    assert_eq!(sale_status, "COMPLETED");
    assert_eq!(ledger_status, "PARTIAL");
    assert_eq!(rem_qty, dec!(40));

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_6_ar_ap_installment_settlement_and_manual_entry() {
    let (pool, profile, test_db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;

    let today = Utc::now().date_naive();
    let yesterday = today - Duration::days(1);

    // Validation checks on manual creation
    let bad_name = ar_ap_service::create_manual_ledger(
        &pool,
        ArApManualInput {
            ledger_type: "PAYABLE".to_string(),
            counterparty_name: "   ".to_string(),
            counterparty_contact: None,
            issue_date: Some(today),
            due_date: Some(today),
            total_amount: dec!(50000),
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap_err();
    assert!(matches!(bad_name, AppError::Validation(_)));

    let bad_amt = ar_ap_service::create_manual_ledger(
        &pool,
        ArApManualInput {
            ledger_type: "RECEIVABLE".to_string(),
            counterparty_name: "PT ABC".to_string(),
            counterparty_contact: None,
            issue_date: Some(today),
            due_date: Some(today),
            total_amount: dec!(0),
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap_err();
    assert!(matches!(bad_amt, AppError::Validation(_)));

    // Create manual PAYABLE due today (100,000)
    let payable = ar_ap_service::create_manual_ledger(
        &pool,
        ArApManualInput {
            ledger_type: "PAYABLE".to_string(),
            counterparty_name: "Supplier Listrik".to_string(),
            counterparty_contact: Some("0811111".to_string()),
            issue_date: Some(yesterday),
            due_date: Some(today),
            total_amount: dec!(100000),
            notes: Some("Tagihan bulan ini".to_string()),
        },
        admin_id,
    )
    .await
    .unwrap();
    assert_eq!(payable.reference_type, "MANUAL");
    assert_eq!(payable.status, "OPEN");
    assert_eq!(payable.remaining_amount, dec!(100000.00));

    // Create manual RECEIVABLE overdue yesterday (200,000)
    let receivable = ar_ap_service::create_manual_ledger(
        &pool,
        ArApManualInput {
            ledger_type: "RECEIVABLE".to_string(),
            counterparty_name: "Koperasi Karyawan".to_string(),
            counterparty_contact: None,
            issue_date: Some(yesterday - Duration::days(5)),
            due_date: Some(yesterday),
            total_amount: dec!(200000),
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap();

    // Verify KPI summary
    let kpis = ar_ap_service::get_kpi_summary(&pool).await.unwrap();
    assert_eq!(kpis.total_payable_open, dec!(100000.00));
    assert_eq!(kpis.total_receivable_open, dec!(200000.00));
    assert_eq!(kpis.due_today_count, 1);
    assert_eq!(kpis.due_today_amount, dec!(100000.00));
    assert_eq!(kpis.overdue_count, 1);
    assert_eq!(kpis.overdue_amount, dec!(200000.00));

    // OVERDUE filter returns only overdue ledger
    let overdue_list = ar_ap_service::list_ledgers(&pool, None, Some("OVERDUE".to_string()))
        .await
        .unwrap();
    assert_eq!(overdue_list.len(), 1);
    assert_eq!(overdue_list[0].id, receivable.id);

    // Installment 1: 40,000 on payable -> PARTIAL
    let p1 = ar_ap_service::record_payment(
        &pool,
        ArApPaymentInput {
            ledger_id: payable.id,
            amount: dec!(40000),
            payment_method: "CASH".to_string(),
            reference_number: None,
            notes: Some("Cicil 1".to_string()),
        },
        admin_id,
    )
    .await
    .unwrap();
    assert_eq!(p1.paid_amount, dec!(40000.00));
    assert_eq!(p1.remaining_amount, dec!(60000.00));
    assert_eq!(p1.new_status, "PARTIAL");

    // Overpayment 70,000 rejected
    let over_err = ar_ap_service::record_payment(
        &pool,
        ArApPaymentInput {
            ledger_id: payable.id,
            amount: dec!(70000),
            payment_method: "TRANSFER".to_string(),
            reference_number: None,
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap_err();
    assert!(matches!(over_err, AppError::Validation(_)));

    // Installment 2: 60,000 on payable -> PAID
    let p2 = ar_ap_service::record_payment(
        &pool,
        ArApPaymentInput {
            ledger_id: payable.id,
            amount: dec!(60000),
            payment_method: "TRANSFER".to_string(),
            reference_number: Some("BCA-9988".to_string()),
            notes: Some("Pelunasan".to_string()),
        },
        admin_id,
    )
    .await
    .unwrap();
    assert_eq!(p2.paid_amount, dec!(100000.00));
    assert_eq!(p2.remaining_amount, dec!(0.00));
    assert_eq!(p2.new_status, "PAID");

    // Payment on PAID ledger rejected
    let paid_err = ar_ap_service::record_payment(
        &pool,
        ArApPaymentInput {
            ledger_id: payable.id,
            amount: dec!(1000),
            payment_method: "CASH".to_string(),
            reference_number: None,
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap_err();
    assert!(matches!(paid_err, AppError::Validation(_)));

    // Payment on VOID ledger rejected
    sqlx::query("UPDATE debt_receivable_ledgers SET status = 'VOID' WHERE id = $1")
        .bind(receivable.id)
        .execute(&pool)
        .await
        .unwrap();
    let void_pay_err = ar_ap_service::record_payment(
        &pool,
        ArApPaymentInput {
            ledger_id: receivable.id,
            amount: dec!(10000),
            payment_method: "CASH".to_string(),
            reference_number: None,
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap_err();
    assert!(matches!(void_pay_err, AppError::Validation(_)));

    let detail = ar_ap_service::get_ledger_detail(&pool, payable.id).await.unwrap();
    assert_eq!(detail.payments.len(), 2);

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_7_concurrent_pos_checkout_and_ar_ap_settlement_locking() {
    let (pool, profile, test_db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let loc = pos_service::get_default_pos_location(&pool).await.unwrap();

    let (prod, pcs_unit, _pack_unit, _dus_unit) =
        seed_multi_unit_product(&pool, "CONC-001", "Barang Langka", None, None, None).await;

    // Seed exactly 5 units of stock
    let batch_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO inventory_batches (product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES ($1, $2, 'CONC-B1', 5, 5, 2000, 'RECEIPT')
        RETURNING id
        "#,
    )
    .bind(prod.product.id)
    .bind(loc.id)
    .fetch_one(&pool)
    .await
    .unwrap();

    // Spawn 10 concurrent checkouts of 1 Pcs each -> exactly 5 must succeed, 5 must fail
    let mut pos_handles = Vec::new();
    for _ in 0..10 {
        let p = pool.clone();
        let pid = prod.product.id;
        let puid = pcs_unit.id;
        let uid = pcs_unit.from_unit_id;
        let lid = loc.id;
        let price = pcs_unit.selling_price;
        pos_handles.push(tokio::spawn(async move {
            pos_service::checkout(
                &p,
                PosCheckoutInput {
                    location_id: lid,
                    customer_name: None,
                    customer_phone: None,
                    invoice_discount: dec!(0),
                    due_date: None,
                    notes: None,
                    items: vec![PosCheckoutItemInput {
                        product_id: pid,
                        product_unit_id: puid,
                        unit_id: uid,
                        qty_input: dec!(1),
                        unit_price: price,
                        discount_amount: dec!(0),
                    }],
                    payments: vec![PosPaymentInput {
                        payment_method: "CASH".to_string(),
                        amount: dec!(10000),
                        reference_number: None,
                    }],
                },
                admin_id,
            )
            .await
        }));
    }

    let mut pos_ok = 0usize;
    let mut pos_err = 0usize;
    for h in pos_handles {
        match h.await.unwrap() {
            Ok(_) => pos_ok += 1,
            Err(_) => pos_err += 1,
        }
    }
    assert_eq!(pos_ok, 5, "Exactly 5 concurrent checkouts should succeed");
    assert_eq!(pos_err, 5, "Exactly 5 concurrent checkouts should fail");

    let final_rem: Decimal =
        sqlx::query_scalar("SELECT remaining_qty_base FROM inventory_batches WHERE id = $1")
            .bind(batch_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(final_rem, dec!(0), "Remaining stock must be exactly 0, never negative");

    // Part (b): 5 concurrent AR/AP payments of 20,000 each on a 50,000 ledger -> 2 succeed, 3 fail
    let ledger = ar_ap_service::create_manual_ledger(
        &pool,
        ArApManualInput {
            ledger_type: "RECEIVABLE".to_string(),
            counterparty_name: "Concurrent Customer".to_string(),
            counterparty_contact: None,
            issue_date: None,
            due_date: None,
            total_amount: dec!(50000),
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap();

    let mut ar_handles = Vec::new();
    for i in 0..5 {
        let p = pool.clone();
        let lid = ledger.id;
        ar_handles.push(tokio::spawn(async move {
            ar_ap_service::record_payment(
                &p,
                ArApPaymentInput {
                    ledger_id: lid,
                    amount: dec!(20000),
                    payment_method: "CASH".to_string(),
                    reference_number: Some(format!("CONC-{}", i)),
                    notes: None,
                },
                admin_id,
            )
            .await
        }));
    }

    let mut ar_ok = 0usize;
    let mut ar_err = 0usize;
    for h in ar_handles {
        match h.await.unwrap() {
            Ok(_) => ar_ok += 1,
            Err(_) => ar_err += 1,
        }
    }
    assert_eq!(ar_ok, 2, "Exactly 2 payments of 20,000 should fit in 50,000");
    assert_eq!(ar_err, 3, "Exactly 3 payments should fail overpayment guard");

    let final_ledger = ar_ap_service::get_ledger_detail(&pool, ledger.id)
        .await
        .unwrap();
    assert_eq!(final_ledger.ledger.paid_amount, dec!(40000.00));
    assert_eq!(final_ledger.ledger.remaining_amount, dec!(10000.00));
    assert_eq!(final_ledger.ledger.status, "PARTIAL");
    assert_eq!(final_ledger.payments.len(), 2);

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_8_concurrent_checkout_and_void_sale_multi_batch_no_deadlock() {
    let (pool, profile, test_db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let loc = pos_service::get_default_pos_location(&pool).await.unwrap();

    let (prod, pcs_unit, _pack_unit, _dus_unit) =
        seed_multi_unit_product(&pool, "DL-001", "Produk Multi Batch", None, None, None).await;

    let base_time = Utc::now() - Duration::days(30);

    for round in 0..25i64 {
        let u1 = Uuid::new_v4();
        let mut u2 = Uuid::new_v4();
        while u1 == u2 {
            u2 = Uuid::new_v4();
        }
        // Intentionally ensure older batch has strictly higher UUID than newer batch
        let b_old_id = std::cmp::max(u1, u2);
        let b_new_id = std::cmp::min(u1, u2);

        let t_old = base_time + Duration::hours(round * 10);
        let t_new = t_old + Duration::hours(1);

        sqlx::query(
            r#"
            INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
            VALUES ($1, $2, $3, $4, $5, 10, 10, 2000, 'RECEIPT')
            "#,
        )
        .bind(b_old_id)
        .bind(prod.product.id)
        .bind(loc.id)
        .bind(format!("DL-OLD-{}", round))
        .bind(t_old)
        .execute(&pool)
        .await
        .unwrap();

        sqlx::query(
            r#"
            INSERT INTO inventory_batches (id, product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
            VALUES ($1, $2, $3, $4, $5, 10, 10, 2500, 'RECEIPT')
            "#,
        )
        .bind(b_new_id)
        .bind(prod.product.id)
        .bind(loc.id)
        .bind(format!("DL-NEW-{}", round))
        .bind(t_new)
        .execute(&pool)
        .await
        .unwrap();

        let make_checkout = |qty: Decimal| PosCheckoutInput {
            location_id: loc.id,
            customer_name: Some("Pelanggan Concurrent".to_string()),
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod.product.id,
                product_unit_id: pcs_unit.id,
                unit_id: pcs_unit.from_unit_id,
                qty_input: qty,
                unit_price: pcs_unit.selling_price,
                discount_amount: dec!(0),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "CASH".to_string(),
                amount: qty * pcs_unit.selling_price * dec!(2),
                reference_number: None,
            }],
        };

        // S1 takes 8 from B_old (B_old=2, B_new=10)
        let s1 = pos_service::checkout(&pool, make_checkout(dec!(8)), admin_id)
            .await
            .unwrap();
        // S2 takes 2 from B_old + 3 from B_new (B_old=0, B_new=7)
        let s2 = pos_service::checkout(&pool, make_checkout(dec!(5)), admin_id)
            .await
            .unwrap();
        // Void S1 restores 8 to B_old -> both B_old(8) and B_new(7) have stock > 0,
        // while S2 holds allocations across both B_old and B_new.
        pos_service::void_sale(&pool, s1.sale_id, "Setup race".to_string(), admin_id)
            .await
            .unwrap();

        let barrier = Arc::new(tokio::sync::Barrier::new(2));

        let p1 = pool.clone();
        let b1 = barrier.clone();
        let checkout_input = make_checkout(dec!(12));
        let h_checkout = tokio::spawn(async move {
            b1.wait().await;
            pos_service::checkout(&p1, checkout_input, admin_id).await
        });

        let p2 = pool.clone();
        let b2 = barrier.clone();
        let s2_id = s2.sale_id;
        let h_void = tokio::spawn(async move {
            b2.wait().await;
            pos_service::void_sale(&p2, s2_id, "Concurrent void".to_string(), admin_id).await
        });

        let res_checkout = h_checkout.await.unwrap();
        let res_void = h_void.await.unwrap();

        assert!(
            res_checkout.is_ok(),
            "Round {}: checkout failed concurrently: {:?}",
            round,
            res_checkout
        );
        assert!(
            res_void.is_ok(),
            "Round {}: void_sale failed concurrently: {:?}",
            round,
            res_void
        );

        let rem_total: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(SUM(remaining_qty_base), 0) FROM inventory_batches WHERE product_id = $1",
        )
        .bind(prod.product.id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(
            rem_total,
            dec!(8.0000),
            "Round {}: total remaining stock must be 20 - 12 = 8",
            round
        );

        // Drain the remaining 8 units so next round isolates only its two fresh batches
        pos_service::checkout(&pool, make_checkout(dec!(8)), admin_id)
            .await
            .unwrap();
    }

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_9_commercial_half_up_rounding_and_non_cash_alignment() {
    let (pool, profile, test_db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let loc = pos_service::get_default_pos_location(&pool).await.unwrap();

    let (prod, pcs_unit, _pack_unit, _dus_unit) =
        seed_multi_unit_product(&pool, "RND-001", "Barang Midpoint", None, None, None).await;

    sqlx::query(
        r#"
        INSERT INTO inventory_batches (product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES ($1, $2, 'RND-B1', 100, 100, 10, 'RECEIPT')
        "#,
    )
    .bind(prod.product.id)
    .bind(loc.id)
    .execute(&pool)
    .await
    .unwrap();

    // Case 1: 49.50 net subtotal @ 11% tax -> 5.445 -> commercial half-up 5.45 -> grand_total 54.95
    // Non-cash QRIS exact payment 54.95 must succeed (never rejected as overpayment)
    let res1 = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc.id,
            customer_name: None,
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod.product.id,
                product_unit_id: pcs_unit.id,
                unit_id: pcs_unit.from_unit_id,
                qty_input: dec!(1.5),
                unit_price: dec!(33.00),
                discount_amount: dec!(0),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "QRIS".to_string(),
                amount: dec!(54.95),
                reference_number: Some("QR-5495".to_string()),
            }],
        },
        admin_id,
    )
    .await
    .expect("Exact QRIS 54.95 checkout must succeed with MidpointAwayFromZero");

    assert_eq!(res1.subtotal, dec!(49.50));
    assert_eq!(res1.tax_amount, dec!(5.45));
    assert_eq!(res1.grand_total, dec!(54.95));
    assert_eq!(res1.change_amount, dec!(0.00));
    assert_eq!(res1.payment_status, "PAID");

    // Case 2: line_gross midpoint (0.5 * 2.01 = 1.005 -> 1.01) + tax midpoint
    // 1.01 * 11% = 0.1111 -> 0.11 -> grand_total = 1.12
    let res2 = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc.id,
            customer_name: None,
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod.product.id,
                product_unit_id: pcs_unit.id,
                unit_id: pcs_unit.from_unit_id,
                qty_input: dec!(0.5),
                unit_price: dec!(2.01),
                discount_amount: dec!(0),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "TRANSFER".to_string(),
                amount: dec!(1.12),
                reference_number: Some("TRF-112".to_string()),
            }],
        },
        admin_id,
    )
    .await
    .expect("Exact TRANSFER 1.12 checkout must succeed");

    assert_eq!(res2.subtotal, dec!(1.01));
    assert_eq!(res2.tax_amount, dec!(0.11));
    assert_eq!(res2.grand_total, dec!(1.12));
    assert_eq!(res2.payment_status, "PAID");

    // Case 3: 5-decimal midpoint quantity (1.00005 -> commercial half-up 1.0001 @ 10000)
    // 1.0001 * 10000 = 10001 subtotal; 11% tax = 1100.11; grand_total = 11101.11
    let res3 = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc.id,
            customer_name: None,
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod.product.id,
                product_unit_id: pcs_unit.id,
                unit_id: pcs_unit.from_unit_id,
                qty_input: dec!(1.00005),
                unit_price: dec!(10000),
                discount_amount: dec!(0),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "QRIS".to_string(),
                amount: dec!(11101.11),
                reference_number: Some("QR-11101".to_string()),
            }],
        },
        admin_id,
    )
    .await
    .expect("Exact QRIS 11101.11 checkout for 1.00005 midpoint qty must succeed");

    assert_eq!(res3.subtotal, dec!(10001.00));
    assert_eq!(res3.tax_amount, dec!(1100.11));
    assert_eq!(res3.grand_total, dec!(11101.11));
    assert_eq!(res3.change_amount, dec!(0.00));
    assert_eq!(res3.payment_status, "PAID");

    teardown_test_db(pool, profile, test_db_name).await;
}
