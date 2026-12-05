use std::sync::Arc;

use chrono::{Duration, NaiveDate, Utc};
use lunapos_lib::db::init::initialize_database;
use lunapos_lib::error::AppError;
use lunapos_lib::models::ar_ap::ArApManualInput;
use lunapos_lib::models::auth::DatabaseProfile;
use lunapos_lib::models::inventory::*;
use lunapos_lib::models::master::*;
use lunapos_lib::models::pos::{PosCheckoutInput, PosCheckoutItemInput, PosPaymentInput};
use lunapos_lib::services::ar_ap_service;
use lunapos_lib::services::fifo::*;
use lunapos_lib::services::master_service::*;
use lunapos_lib::services::pos_service;
use lunapos_lib::services::warehouse_service::*;
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use sqlx::postgres::PgConnectOptions;
use sqlx::{ConnectOptions, Connection, PgPool, Row};
use uuid::Uuid;

async fn setup_test_db() -> (PgPool, DatabaseProfile, String) {
    let test_db_name = format!("lunapos_test_m3_{}", Uuid::new_v4().simple());
    let profile = DatabaseProfile {
        id: Uuid::new_v4(),
        profile_name: "Test M3 Profile".to_string(),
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

async fn get_default_location(pool: &PgPool) -> StorageLocation {
    location_list(pool)
        .await
        .expect("Location list must succeed")
        .into_iter()
        .find(|l| l.is_default_pos)
        .expect("Default POS location must exist")
}

#[tokio::test]
async fn test_1_fifo_depletion_order_and_cogs() {
    let (pool, profile, test_db_name) = setup_test_db().await;

    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Minuman".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Pieces".to_string(),
            symbol: "Pcs".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let loc = get_default_location(&pool).await;

    let prod = product_create(
        &pool,
        ProductCreateInput {
            sku: "KOPI-001".to_string(),
            name: "Kopi Arabika".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_pcs.id,
            min_stock_qty: dec!(5),
            min_stock_unit_id: u_pcs.id,
            reorder_point_qty: dec!(10),
            reorder_point_unit_id: u_pcs.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: u_pcs.id,
                to_unit_id: u_pcs.id,
                conversion_factor: dec!(1),
                barcode: Some("8990001001".to_string()),
                selling_price: dec!(12000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();

    let now = Utc::now();
    let b1_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO inventory_batches (product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES ($1, $2, 'B1-OLDEST', $3, 10, 10, 5000, 'RECEIPT')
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
        VALUES ($1, $2, 'B2-MIDDLE', $3, 15, 15, 5500, 'RECEIPT')
        RETURNING id
        "#,
    )
    .bind(prod.product.id)
    .bind(loc.id)
    .bind(now - Duration::days(3))
    .fetch_one(&pool)
    .await
    .unwrap();

    let b3_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO inventory_batches (product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES ($1, $2, 'B3-NEWEST', $3, 20, 20, 6000, 'RECEIPT')
        RETURNING id
        "#,
    )
    .bind(prod.product.id)
    .bind(loc.id)
    .bind(now - Duration::days(1))
    .fetch_one(&pool)
    .await
    .unwrap();

    let mut tx = pool.begin().await.unwrap();
    let res = deplete_fifo(&mut tx, prod.product.id, loc.id, dec!(12.0000))
        .await
        .expect("FIFO depletion should succeed");
    tx.commit().await.unwrap();

    assert_eq!(res.allocations.len(), 2);
    assert_eq!(res.allocations[0].batch_id, b1_id);
    assert_eq!(res.allocations[0].batch_number, "B1-OLDEST");
    assert_eq!(res.allocations[0].qty_base_allocated, dec!(10.0000));
    assert_eq!(res.allocations[0].unit_cost_base, dec!(5000.0000));

    assert_eq!(res.allocations[1].batch_id, b2_id);
    assert_eq!(res.allocations[1].batch_number, "B2-MIDDLE");
    assert_eq!(res.allocations[1].qty_base_allocated, dec!(2.0000));
    assert_eq!(res.allocations[1].unit_cost_base, dec!(5500.0000));

    assert_eq!(res.total_cogs_fifo, dec!(61000.0000));
    assert_eq!(res.total_qty_depleted, dec!(12.0000));

    let rem1: Decimal =
        sqlx::query_scalar("SELECT remaining_qty_base FROM inventory_batches WHERE id = $1")
            .bind(b1_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let rem2: Decimal =
        sqlx::query_scalar("SELECT remaining_qty_base FROM inventory_batches WHERE id = $1")
            .bind(b2_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let rem3: Decimal =
        sqlx::query_scalar("SELECT remaining_qty_base FROM inventory_batches WHERE id = $1")
            .bind(b3_id)
            .fetch_one(&pool)
            .await
            .unwrap();

    assert_eq!(rem1, dec!(0));
    assert_eq!(rem2, dec!(13));
    assert_eq!(rem3, dec!(20));

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_2_partial_batch_depletion_and_restore() {
    let (pool, profile, test_db_name) = setup_test_db().await;

    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Bahan Baku".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Pieces".to_string(),
            symbol: "Pcs".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let loc = get_default_location(&pool).await;

    let prod = product_create(
        &pool,
        ProductCreateInput {
            sku: "GULA-001".to_string(),
            name: "Gula Pasir".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_pcs.id,
            min_stock_qty: dec!(5),
            min_stock_unit_id: u_pcs.id,
            reorder_point_qty: dec!(10),
            reorder_point_unit_id: u_pcs.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: u_pcs.id,
                to_unit_id: u_pcs.id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(4000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();

    let b1_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO inventory_batches (product_id, location_id, batch_number, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES ($1, $2, 'BATCH-PARTIAL-1', 50, 50, 2500, 'RECEIPT')
        RETURNING id
        "#,
    )
    .bind(prod.product.id)
    .bind(loc.id)
    .fetch_one(&pool)
    .await
    .unwrap();

    // Round 1: deplete 15
    let mut tx1 = pool.begin().await.unwrap();
    let r1 = deplete_fifo(&mut tx1, prod.product.id, loc.id, dec!(15.0000))
        .await
        .unwrap();
    tx1.commit().await.unwrap();
    assert_eq!(r1.total_cogs_fifo, dec!(37500));

    let rem_after_1: Decimal =
        sqlx::query_scalar("SELECT remaining_qty_base FROM inventory_batches WHERE id = $1")
            .bind(b1_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rem_after_1, dec!(35));

    // Round 2: deplete 20
    let mut tx2 = pool.begin().await.unwrap();
    let r2 = deplete_fifo(&mut tx2, prod.product.id, loc.id, dec!(20.0000))
        .await
        .unwrap();
    tx2.commit().await.unwrap();
    assert_eq!(r2.total_cogs_fifo, dec!(50000));

    let rem_after_2: Decimal =
        sqlx::query_scalar("SELECT remaining_qty_base FROM inventory_batches WHERE id = $1")
            .bind(b1_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rem_after_2, dec!(15));

    // Round 3: deplete remaining 15 via deplete_specific_batch
    let mut tx3 = pool.begin().await.unwrap();
    let r3 = deplete_specific_batch(&mut tx3, b1_id, dec!(15.0000))
        .await
        .unwrap();
    tx3.commit().await.unwrap();
    assert_eq!(r3.qty_base_allocated, dec!(15));
    assert_eq!(r3.qty_base_allocated * r3.unit_cost_base, dec!(37500));

    let rem_after_3: Decimal =
        sqlx::query_scalar("SELECT remaining_qty_base FROM inventory_batches WHERE id = $1")
            .bind(b1_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rem_after_3, dec!(0));

    // Restore 10 units and verify restoration + upper bound guard
    let mut tx4 = pool.begin().await.unwrap();
    restore_batch_stock(&mut tx4, b1_id, dec!(10.0000))
        .await
        .unwrap();
    tx4.commit().await.unwrap();

    let rem_after_restore: Decimal =
        sqlx::query_scalar("SELECT remaining_qty_base FROM inventory_batches WHERE id = $1")
            .bind(b1_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rem_after_restore, dec!(10));

    let mut tx5 = pool.begin().await.unwrap();
    let restore_err = restore_batch_stock(&mut tx5, b1_id, dec!(45.0000))
        .await
        .unwrap_err();
    assert!(matches!(restore_err, AppError::Validation(_)));
    tx5.rollback().await.unwrap();

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_3_insufficient_stock_rollback() {
    let (pool, profile, test_db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;

    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Snack".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Pieces".to_string(),
            symbol: "Pcs".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let loc = get_default_location(&pool).await;

    let p3 = product_create(
        &pool,
        ProductCreateInput {
            sku: "CHIPS-001".to_string(),
            name: "Keripik Kentang".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_pcs.id,
            min_stock_qty: dec!(5),
            min_stock_unit_id: u_pcs.id,
            reorder_point_qty: dec!(10),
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
    let p3_unit = &p3.units[0];

    let now = Utc::now();
    let b1_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO inventory_batches (product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES ($1, $2, 'P3-B1', $3, 10, 10, 4000, 'RECEIPT')
        RETURNING id
        "#,
    )
    .bind(p3.product.id)
    .bind(loc.id)
    .bind(now - Duration::days(2))
    .fetch_one(&pool)
    .await
    .unwrap();

    let b2_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO inventory_batches (product_id, location_id, batch_number, received_at, initial_qty_base, remaining_qty_base, unit_cost_base, source_type)
        VALUES ($1, $2, 'P3-B2', $3, 10, 10, 4500, 'RECEIPT')
        RETURNING id
        "#,
    )
    .bind(p3.product.id)
    .bind(loc.id)
    .bind(now - Duration::days(1))
    .fetch_one(&pool)
    .await
    .unwrap();

    // Direct FIFO depletion failure
    let mut tx = pool.begin().await.unwrap();
    let err = deplete_fifo(&mut tx, p3.product.id, loc.id, dec!(25.0000))
        .await
        .unwrap_err();
    match &err {
        AppError::Validation(msg) => {
            assert_eq!(
                msg,
                "Insufficient stock for product. Required: 25.0000, Available: 20.0000"
            );
        }
        other => panic!("Expected Validation error, got {:?}", other),
    }
    tx.rollback().await.unwrap();

    // Warehouse create_issue failure must also roll back atomically
    let issue_err = create_issue(
        &pool,
        StockIssueInput {
            location_id: loc.id,
            reason: "Rusak".to_string(),
            notes: None,
            items: vec![StockIssueItemInput {
                product_id: p3.product.id,
                product_unit_id: p3_unit.id,
                unit_id: u_pcs.id,
                qty_input: dec!(25.0000),
            }],
        },
        admin_id,
    )
    .await
    .unwrap_err();
    assert!(matches!(issue_err, AppError::Validation(_)));

    // Verify neither batch was modified and zero movements were persisted
    let rem1: Decimal =
        sqlx::query_scalar("SELECT remaining_qty_base FROM inventory_batches WHERE id = $1")
            .bind(b1_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let rem2: Decimal =
        sqlx::query_scalar("SELECT remaining_qty_base FROM inventory_batches WHERE id = $1")
            .bind(b2_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    let mov_count: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM stock_movements WHERE product_id = $1")
            .bind(p3.product.id)
            .fetch_one(&pool)
            .await
            .unwrap();

    assert_eq!(rem1, dec!(10));
    assert_eq!(rem2, dec!(10));
    assert_eq!(mov_count, 0);

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_4_inter_location_transfer_preserves_batch_metadata() {
    let (pool, profile, test_db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;

    let loc_a = get_default_location(&pool).await;
    let loc_b = location_create(
        &pool,
        StorageLocationInput {
            name: "Toko Cabang".to_string(),
            location: "Jl. Cabang No. 2".to_string(),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Susu".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Kotak".to_string(),
            symbol: "Ktk".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let p4 = product_create(
        &pool,
        ProductCreateInput {
            sku: "SUSU-UHT-1L".to_string(),
            name: "Susu UHT 1L".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_pcs.id,
            min_stock_qty: dec!(5),
            min_stock_unit_id: u_pcs.id,
            reorder_point_qty: dec!(10),
            reorder_point_unit_id: u_pcs.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: u_pcs.id,
                to_unit_id: u_pcs.id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(22000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();
    let p4_unit = &p4.units[0];

    let orig_received_at = Utc::now() - Duration::days(14);
    let orig_expiry = NaiveDate::from_ymd_opt(2027, 8, 31).unwrap();
    let orig_cost = dec!(18500.0000);

    let src_batch_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO inventory_batches (
            product_id, location_id, batch_number, received_at, expiry_date,
            initial_qty_base, remaining_qty_base, unit_cost_base, source_type
        )
        VALUES ($1, $2, 'LOT-SUSU-01', $3, $4, 50, 50, $5, 'RECEIPT')
        RETURNING id
        "#,
    )
    .bind(p4.product.id)
    .bind(loc_a.id)
    .bind(orig_received_at)
    .bind(orig_expiry)
    .bind(orig_cost)
    .fetch_one(&pool)
    .await
    .unwrap();

    // Fetch DB-stored received_at (microsecond precision in PostgreSQL)
    let stored_received_at: chrono::DateTime<Utc> =
        sqlx::query_scalar("SELECT received_at FROM inventory_batches WHERE id = $1")
            .bind(src_batch_id)
            .fetch_one(&pool)
            .await
            .unwrap();

    // Validation check: same source and destination must fail
    let same_loc_err = create_transfer(
        &pool,
        StockTransferInput {
            from_location_id: loc_a.id,
            to_location_id: loc_a.id,
            notes: None,
            items: vec![StockTransferItemInput {
                product_id: p4.product.id,
                product_unit_id: p4_unit.id,
                unit_id: u_pcs.id,
                qty_input: dec!(5),
            }],
        },
        admin_id,
    )
    .await
    .unwrap_err();
    assert!(matches!(same_loc_err, AppError::Validation(_)));

    // Execute valid transfer of 20 units from loc_a to loc_b
    let trf_res = create_transfer(
        &pool,
        StockTransferInput {
            from_location_id: loc_a.id,
            to_location_id: loc_b.id,
            notes: Some("Kirim stok cabang".to_string()),
            items: vec![StockTransferItemInput {
                product_id: p4.product.id,
                product_unit_id: p4_unit.id,
                unit_id: u_pcs.id,
                qty_input: dec!(20.0000),
            }],
        },
        admin_id,
    )
    .await
    .expect("Transfer should succeed");

    // Verify source batch depleted
    let src_rem: Decimal =
        sqlx::query_scalar("SELECT remaining_qty_base FROM inventory_batches WHERE id = $1")
            .bind(src_batch_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(src_rem, dec!(30));

    // Verify destination batch metadata preserved
    let dest_row = sqlx::query(
        r#"
        SELECT batch_number, received_at, expiry_date, initial_qty_base, remaining_qty_base, unit_cost_base, source_type
        FROM inventory_batches
        WHERE product_id = $1 AND location_id = $2
        "#,
    )
    .bind(p4.product.id)
    .bind(loc_b.id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let dest_batch_num: String = dest_row.get("batch_number");
    let dest_received_at: chrono::DateTime<Utc> = dest_row.get("received_at");
    let dest_expiry: Option<NaiveDate> = dest_row.get("expiry_date");
    let dest_rem: Decimal = dest_row.get("remaining_qty_base");
    let dest_cost: Decimal = dest_row.get("unit_cost_base");
    let dest_source_type: String = dest_row.get("source_type");

    assert_eq!(dest_batch_num, "LOT-SUSU-01");
    assert_eq!(dest_received_at, stored_received_at);
    assert_eq!(dest_expiry, Some(orig_expiry));
    assert_eq!(dest_rem, dec!(20));
    assert_eq!(dest_cost, orig_cost);
    assert_eq!(dest_source_type, "TRANSFER");

    // Verify 2 stock movements: TRANSFER_OUT and TRANSFER_IN
    let movements = sqlx::query(
        "SELECT movement_type, location_id, qty_base_delta FROM stock_movements WHERE reference_id = $1 ORDER BY id ASC",
    )
    .bind(trf_res.transfer_id)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(movements.len(), 2);
    assert_eq!(movements[0].get::<String, _>("movement_type"), "TRANSFER_OUT");
    assert_eq!(movements[0].get::<Uuid, _>("location_id"), loc_a.id);
    assert_eq!(movements[0].get::<Decimal, _>("qty_base_delta"), dec!(-20));

    assert_eq!(movements[1].get::<String, _>("movement_type"), "TRANSFER_IN");
    assert_eq!(movements[1].get::<Uuid, _>("location_id"), loc_b.id);
    assert_eq!(movements[1].get::<Decimal, _>("qty_base_delta"), dec!(20));

    // Transfer another 10 from same source batch -> handles batch_number uniqueness gracefully
    let _trf2 = create_transfer(
        &pool,
        StockTransferInput {
            from_location_id: loc_a.id,
            to_location_id: loc_b.id,
            notes: None,
            items: vec![StockTransferItemInput {
                product_id: p4.product.id,
                product_unit_id: p4_unit.id,
                unit_id: u_pcs.id,
                qty_input: dec!(10.0000),
            }],
        },
        admin_id,
    )
    .await
    .expect("Second transfer from same batch should auto-suffix destination batch_number");

    let dest_batches_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM inventory_batches WHERE product_id = $1 AND location_id = $2",
    )
    .bind(p4.product.id)
    .bind(loc_b.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(dest_batches_count, 2);

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_5_credit_and_partial_receipt_creates_payable_ledger() {
    let (pool, profile, test_db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let loc = get_default_location(&pool).await;

    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Sembako".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Karung".to_string(),
            symbol: "Krg".to_string(),
            measurement_type: "PACKAGING".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let prod = product_create(
        &pool,
        ProductCreateInput {
            sku: "BERAS-5KG".to_string(),
            name: "Beras Premium".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_pcs.id,
            min_stock_qty: dec!(2),
            min_stock_unit_id: u_pcs.id,
            reorder_point_qty: dec!(5),
            reorder_point_unit_id: u_pcs.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: u_pcs.id,
                to_unit_id: u_pcs.id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(75000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();
    let pu = &prod.units[0];

    // 1. CREDIT receipt -> PAYABLE ledger with status OPEN
    let due = NaiveDate::from_ymd_opt(2026, 12, 31).unwrap();
    let rec1 = create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("CV Maju Jaya".to_string()),
            supplier_contact: Some("0812345678".to_string()),
            location_id: loc.id,
            payment_type: "CREDIT".to_string(),
            due_date: Some(due),
            paid_amount: dec!(0),
            notes: Some("Pembelian tempo 30 hari".to_string()),
            items: vec![StockReceiptItemInput {
                product_id: prod.product.id,
                product_unit_id: pu.id,
                unit_id: u_pcs.id,
                qty_input: dec!(10),
                unit_cost_input: dec!(15000),
                line_total_input: None,
                batch_number: "REC-CRED-01".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .expect("CREDIT receipt should succeed");

    assert_eq!(rec1.total_amount, dec!(150000.00));
    let ledger1_id = rec1.ledger_id.expect("CREDIT receipt must create a ledger");

    let l1 = sqlx::query(
        "SELECT ledger_type, reference_type, reference_id, counterparty_name, total_amount, paid_amount, remaining_amount, status FROM debt_receivable_ledgers WHERE id = $1",
    )
    .bind(ledger1_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(l1.get::<String, _>("ledger_type"), "PAYABLE");
    assert_eq!(l1.get::<String, _>("reference_type"), "STOCK_RECEIPT");
    assert_eq!(l1.get::<Option<Uuid>, _>("reference_id"), Some(rec1.receipt_id));
    assert_eq!(l1.get::<String, _>("counterparty_name"), "CV Maju Jaya");
    assert_eq!(l1.get::<Decimal, _>("total_amount"), dec!(150000.00));
    assert_eq!(l1.get::<Decimal, _>("paid_amount"), dec!(0.00));
    assert_eq!(l1.get::<Decimal, _>("remaining_amount"), dec!(150000.00));
    assert_eq!(l1.get::<String, _>("status"), "OPEN");

    // 2. PARTIAL receipt -> PAYABLE ledger with status PARTIAL + down payment record
    let rec2 = create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("PT Berkah Selalu".to_string()),
            supplier_contact: None,
            location_id: loc.id,
            payment_type: "PARTIAL".to_string(),
            due_date: Some(due),
            paid_amount: dec!(50000),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod.product.id,
                product_unit_id: pu.id,
                unit_id: u_pcs.id,
                qty_input: dec!(10),
                unit_cost_input: dec!(20000),
                line_total_input: None,
                batch_number: "REC-PART-01".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .expect("PARTIAL receipt should succeed");

    assert_eq!(rec2.total_amount, dec!(200000.00));
    let ledger2_id = rec2.ledger_id.expect("PARTIAL receipt must create a ledger");

    let l2 = sqlx::query(
        "SELECT total_amount, paid_amount, remaining_amount, status FROM debt_receivable_ledgers WHERE id = $1",
    )
    .bind(ledger2_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(l2.get::<Decimal, _>("total_amount"), dec!(200000.00));
    assert_eq!(l2.get::<Decimal, _>("paid_amount"), dec!(50000.00));
    assert_eq!(l2.get::<Decimal, _>("remaining_amount"), dec!(150000.00));
    assert_eq!(l2.get::<String, _>("status"), "PARTIAL");

    let pmt_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM debt_receivable_payments WHERE ledger_id = $1 AND amount = 50000.00",
    )
    .bind(ledger2_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(pmt_count, 1);

    // 3. CASH receipt -> NO ledger created
    let rec3 = create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: None,
            supplier_contact: None,
            location_id: loc.id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(80000),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod.product.id,
                product_unit_id: pu.id,
                unit_id: u_pcs.id,
                qty_input: dec!(4),
                unit_cost_input: dec!(20000),
                line_total_input: None,
                batch_number: "REC-CASH-01".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .expect("CASH receipt should succeed");
    assert!(rec3.ledger_id.is_none());

    // 4. CREDIT receipt with empty supplier name -> rejected
    let invalid_err = create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("   ".to_string()),
            supplier_contact: None,
            location_id: loc.id,
            payment_type: "CREDIT".to_string(),
            due_date: None,
            paid_amount: dec!(0),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod.product.id,
                product_unit_id: pu.id,
                unit_id: u_pcs.id,
                qty_input: dec!(1),
                unit_cost_input: dec!(10000),
                line_total_input: None,
                batch_number: "REC-INV-01".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap_err();
    assert!(matches!(invalid_err, AppError::Validation(_)));

    // 5. Exercise create_adjustment (IN & OUT)
    let adj_res = create_adjustment(
        &pool,
        StockAdjustmentInput {
            location_id: loc.id,
            reason: "Opname bulanan".to_string(),
            notes: None,
            items: vec![
                StockAdjustmentItemInput {
                    product_id: prod.product.id,
                    product_unit_id: pu.id,
                    unit_id: u_pcs.id,
                    direction: "IN".to_string(),
                    qty_input: dec!(2),
                    unit_cost_base: Some(dec!(18000)),
                    batch_number: Some("ADJ-IN-01".to_string()),
                    expiry_date: None,
                },
                StockAdjustmentItemInput {
                    product_id: prod.product.id,
                    product_unit_id: pu.id,
                    unit_id: u_pcs.id,
                    direction: "OUT".to_string(),
                    qty_input: dec!(1),
                    unit_cost_base: None,
                    batch_number: Some("ADJ-IN-01".to_string()),
                    expiry_date: None,
                },
            ],
        },
        admin_id,
    )
    .await
    .expect("Adjustment IN and OUT should succeed");
    assert!(adj_res.adjustment_number.starts_with("ADJ-"));

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_6_database_views_summary_batch_units_and_low_stock_alerts() {
    let (pool, profile, test_db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let loc = get_default_location(&pool).await;

    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Mie & Snack".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_bks = unit_create(
        &pool,
        UnitInput {
            name: "Bungkus".to_string(),
            symbol: "Bks".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_dus = unit_create(
        &pool,
        UnitInput {
            name: "Dus".to_string(),
            symbol: "Dus".to_string(),
            measurement_type: "PACKAGING".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    // 1 Dus = 40 Bks
    // min_stock_qty = 5 Dus (200 Bks)
    // reorder_point_qty = 10 Dus (400 Bks)
    let p_snack = product_create(
        &pool,
        ProductCreateInput {
            sku: "SNACK-001".to_string(),
            name: "Chitato Sapi Panggang".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_bks.id,
            min_stock_qty: dec!(5),
            min_stock_unit_id: u_dus.id,
            reorder_point_qty: dec!(10),
            reorder_point_unit_id: u_dus.id,
            units: vec![
                ProductUnitInput {
                    id: None,
                    from_unit_id: u_bks.id,
                    to_unit_id: u_bks.id,
                    conversion_factor: dec!(1),
                    barcode: Some("8995550001".to_string()),
                    selling_price: dec!(5000),
                    is_base_unit: true,
                },
                ProductUnitInput {
                    id: None,
                    from_unit_id: u_dus.id,
                    to_unit_id: u_bks.id,
                    conversion_factor: dec!(40),
                    barcode: Some("8995550040".to_string()),
                    selling_price: dec!(190000),
                    is_base_unit: false,
                },
            ],
        },
    )
    .await
    .unwrap();

    let pu_bks = p_snack
        .units
        .iter()
        .find(|u| u.from_unit_id == u_bks.id)
        .unwrap();

    // Receive 150 Bks @ 3500
    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("Supplier Snack".to_string()),
            supplier_contact: None,
            location_id: loc.id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(525000),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: p_snack.product.id,
                product_unit_id: pu_bks.id,
                unit_id: u_bks.id,
                qty_input: dec!(150),
                unit_cost_input: dec!(3500),
                line_total_input: None,
                batch_number: "SNK-01".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    // 1. Validate v_product_stock_summary
    let summaries = stock_summary(&pool).await.unwrap();
    let row = summaries
        .iter()
        .find(|s| s.product_id == p_snack.product.id)
        .expect("Product summary must exist");
    assert_eq!(row.total_qty_base.normalize(), dec!(150));
    assert_eq!(row.total_inventory_value.normalize(), dec!(525000));

    // 2. Validate v_inventory_batch_units for "Dus"
    let batch_rows = batch_units(&pool, Some(p_snack.product.id)).await.unwrap();
    let dus_row = batch_rows
        .iter()
        .find(|b| b.unit_id == u_dus.id)
        .expect("Dus conversion row must exist");
    assert_eq!(dus_row.remaining_qty_in_unit.normalize(), dec!(3.75));
    assert_eq!(dus_row.whole_qty_in_unit.normalize(), dec!(3));
    assert_eq!(dus_row.remainder_qty_base.normalize(), dec!(30));
    assert_eq!(dus_row.unit_cost_in_unit.normalize(), dec!(140000));

    // 3. Validate v_low_stock_alerts: 150 <= 200 -> CRITICAL_MIN_STOCK
    let alerts1 = low_stock_alerts(&pool).await.unwrap();
    let alert1 = alerts1
        .iter()
        .find(|a| a.product_id == p_snack.product.id)
        .expect("Product must appear in low stock alerts");
    assert_eq!(alert1.alert_level, "CRITICAL_MIN_STOCK");

    // 4. Receive +100 Bks (total 250): 200 < 250 <= 400 -> REORDER_POINT
    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: None,
            supplier_contact: None,
            location_id: loc.id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(350000),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: p_snack.product.id,
                product_unit_id: pu_bks.id,
                unit_id: u_bks.id,
                qty_input: dec!(100),
                unit_cost_input: dec!(3500),
                line_total_input: None,
                batch_number: "SNK-02".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    let alerts2 = low_stock_alerts(&pool).await.unwrap();
    let alert2 = alerts2
        .iter()
        .find(|a| a.product_id == p_snack.product.id)
        .expect("Product must appear as REORDER_POINT");
    assert_eq!(alert2.alert_level, "REORDER_POINT");

    // 5. Receive +200 Bks (total 450 > 400) -> no longer in alerts
    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: None,
            supplier_contact: None,
            location_id: loc.id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(700000),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: p_snack.product.id,
                product_unit_id: pu_bks.id,
                unit_id: u_bks.id,
                qty_input: dec!(200),
                unit_cost_input: dec!(3500),
                line_total_input: None,
                batch_number: "SNK-03".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    let alerts3 = low_stock_alerts(&pool).await.unwrap();
    assert!(
        !alerts3.iter().any(|a| a.product_id == p_snack.product.id),
        "Product with 450 Bks should not appear in low stock alerts"
    );

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_7_decimal_precision_and_rounding_boundaries() {
    let (pool, profile, test_db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let loc = get_default_location(&pool).await;

    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Precision Cat".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_kg = unit_create(
        &pool,
        UnitInput {
            name: "Kilogram".to_string(),
            symbol: "Kg".to_string(),
            measurement_type: "WEIGHT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let p1 = product_create(
        &pool,
        ProductCreateInput {
            sku: "PREC-001".to_string(),
            name: "Precision Item 1".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_kg.id,
            min_stock_qty: dec!(1),
            min_stock_unit_id: u_kg.id,
            reorder_point_qty: dec!(2),
            reorder_point_unit_id: u_kg.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: u_kg.id,
                to_unit_id: u_kg.id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(20),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();
    let p1_unit = &p1.units[0];

    let p2 = product_create(
        &pool,
        ProductCreateInput {
            sku: "PREC-002".to_string(),
            name: "Precision Item 2".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_kg.id,
            min_stock_qty: dec!(1),
            min_stock_unit_id: u_kg.id,
            reorder_point_qty: dec!(2),
            reorder_point_unit_id: u_kg.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: u_kg.id,
                to_unit_id: u_kg.id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(20),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();
    let p2_unit = &p2.units[0];

    // 1. Deficiency 1: fifo.rs >4dp quantities must round to 4dp before ZERO guard and match DB
    let b1_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO inventory_batches (
            product_id, location_id, batch_number, initial_qty_base, remaining_qty_base,
            unit_cost_base, source_type
        )
        VALUES ($1, $2, 'PREC-B1', 10.0000, 5.0000, 10.0040, 'RECEIPT')
        RETURNING id
        "#,
    )
    .bind(p1.product.id)
    .bind(loc.id)
    .fetch_one(&pool)
    .await
    .unwrap();

    let mut tx_err = pool.begin().await.unwrap();
    assert!(matches!(
        deplete_fifo(&mut tx_err, p1.product.id, loc.id, dec!(0.00004)).await,
        Err(AppError::Validation(_))
    ));
    assert!(matches!(
        deplete_specific_batch(&mut tx_err, b1_id, dec!(0.00004)).await,
        Err(AppError::Validation(_))
    ));
    assert!(matches!(
        restore_batch_stock(&mut tx_err, b1_id, dec!(0.00004)).await,
        Err(AppError::Validation(_))
    ));
    tx_err.rollback().await.unwrap();

    let mut tx_ok = pool.begin().await.unwrap();
    let dep_res = deplete_fifo(&mut tx_ok, p1.product.id, loc.id, dec!(1.00006))
        .await
        .expect("5dp quantity rounding above 0 should succeed");
    assert_eq!(dep_res.total_qty_depleted, dec!(1.0001));
    assert_eq!(dep_res.allocations[0].qty_base_allocated, dec!(1.0001));

    let spec_res = deplete_specific_batch(&mut tx_ok, b1_id, dec!(0.50006))
        .await
        .expect("5dp specific depletion rounding above 0 should succeed");
    assert_eq!(spec_res.qty_base_allocated, dec!(0.5001));

    restore_batch_stock(&mut tx_ok, b1_id, dec!(0.50006))
        .await
        .expect("5dp restore rounding above 0 should succeed");
    tx_ok.commit().await.unwrap();

    let rem_b1: Decimal =
        sqlx::query_scalar("SELECT remaining_qty_base FROM inventory_batches WHERE id = $1")
            .bind(b1_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(rem_b1, dec!(3.9999));

    // 2. Deficiency 2: create_issue header total_cost_fifo equals SUM(stock_issue_items.total_cost_fifo)
    sqlx::query(
        r#"
        INSERT INTO inventory_batches (
            product_id, location_id, batch_number, initial_qty_base, remaining_qty_base,
            unit_cost_base, source_type
        )
        VALUES ($1, $2, 'PREC-B2', 5.0000, 5.0000, 10.0040, 'RECEIPT')
        "#,
    )
    .bind(p2.product.id)
    .bind(loc.id)
    .execute(&pool)
    .await
    .unwrap();

    let issue_res = create_issue(
        &pool,
        StockIssueInput {
            location_id: loc.id,
            reason: "Sub-cent COGS test".to_string(),
            notes: None,
            items: vec![
                StockIssueItemInput {
                    product_id: p1.product.id,
                    product_unit_id: p1_unit.id,
                    unit_id: u_kg.id,
                    qty_input: dec!(1.0000),
                },
                StockIssueItemInput {
                    product_id: p2.product.id,
                    product_unit_id: p2_unit.id,
                    unit_id: u_kg.id,
                    qty_input: dec!(1.0000),
                },
            ],
        },
        admin_id,
    )
    .await
    .expect("Multi-item stock issue should succeed");

    let items_sum: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(SUM(total_cost_fifo), 0) FROM stock_issue_items WHERE issue_id = $1",
    )
    .bind(issue_res.issue_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(items_sum, dec!(20.00));
    assert_eq!(issue_res.total_cost_fifo, items_sum);

    // 3. Deficiency 3: create_receipt stored qty_input * stored unit_cost_input == stored subtotal
    let rec_res = create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("Supplier Presisi".to_string()),
            supplier_contact: None,
            location_id: loc.id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(0),
            notes: None,
            items: vec![
                StockReceiptItemInput {
                    product_id: p1.product.id,
                    product_unit_id: p1_unit.id,
                    unit_id: u_kg.id,
                    qty_input: dec!(2.0000),
                    unit_cost_input: dec!(10.125),
                    line_total_input: None,
                    batch_number: "PREC-REC-01".to_string(),
                    expiry_date: None,
                },
                StockReceiptItemInput {
                    product_id: p2.product.id,
                    product_unit_id: p2_unit.id,
                    unit_id: u_kg.id,
                    qty_input: dec!(1.50004),
                    unit_cost_input: dec!(10.135),
                    line_total_input: None,
                    batch_number: "PREC-REC-02".to_string(),
                    expiry_date: None,
                },
            ],
        },
        admin_id,
    )
    .await
    .expect("Receipt with >2dp unit cost and >4dp qty should normalize consistently");

    let rec_rows = sqlx::query(
        "SELECT product_id, qty_input, unit_cost_input, subtotal FROM stock_receipt_items WHERE receipt_id = $1 ORDER BY batch_number ASC",
    )
    .bind(rec_res.receipt_id)
    .fetch_all(&pool)
    .await
    .unwrap();

    assert_eq!(rec_rows.len(), 2);
    assert_eq!(rec_rows[0].get::<Decimal, _>("qty_input"), dec!(2.0000));
    assert_eq!(rec_rows[0].get::<Decimal, _>("unit_cost_input"), dec!(10.12));
    assert_eq!(rec_rows[0].get::<Decimal, _>("subtotal"), dec!(20.24));

    assert_eq!(rec_rows[1].get::<Decimal, _>("qty_input"), dec!(1.5000));
    assert_eq!(rec_rows[1].get::<Decimal, _>("unit_cost_input"), dec!(10.14));
    assert_eq!(rec_rows[1].get::<Decimal, _>("subtotal"), dec!(15.21));

    for row in &rec_rows {
        let q: Decimal = row.get("qty_input");
        let c: Decimal = row.get("unit_cost_input");
        let s: Decimal = row.get("subtotal");
        assert_eq!((q * c).round_dp(2), s);
    }
    assert_eq!(rec_res.total_amount, dec!(35.45));

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_tier2_warehouse_preround_overflow_and_concurrent_deadlock_prevention() {
    let (pool, profile, test_db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;

    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Boundary Cat".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_gram = unit_create(
        &pool,
        UnitInput {
            name: "Gram".to_string(),
            symbol: "gr".to_string(),
            measurement_type: "WEIGHT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_kg = unit_create(
        &pool,
        UnitInput {
            name: "Kilogram".to_string(),
            symbol: "Kg".to_string(),
            measurement_type: "WEIGHT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let loc_src = location_create(
        &pool,
        StorageLocationInput {
            name: "Gudang Sumber".to_string(),
            location: "A1".to_string(),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let loc_dst = location_create(
        &pool,
        StorageLocationInput {
            name: "Gudang Tujuan".to_string(),
            location: "B1".to_string(),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let mut prod_ids = Vec::new();
    let mut kg_unit_ids = Vec::new();
    for i in 1..=2 {
        let p = product_create(
            &pool,
            ProductCreateInput {
                sku: format!("T2-WH-{}", i),
                name: format!("Boundary Prod {}", i),
                description: None,
                category_id: cat.id,
                base_unit_id: u_gram.id,
                min_stock_qty: dec!(1),
                min_stock_unit_id: u_gram.id,
                reorder_point_qty: dec!(2),
                reorder_point_unit_id: u_gram.id,
                units: vec![
                    ProductUnitInput {
                        id: None,
                        from_unit_id: u_gram.id,
                        to_unit_id: u_gram.id,
                        conversion_factor: dec!(1),
                        barcode: None,
                        selling_price: dec!(10),
                        is_base_unit: true,
                    },
                    ProductUnitInput {
                        id: None,
                        from_unit_id: u_kg.id,
                        to_unit_id: u_gram.id,
                        conversion_factor: dec!(1000),
                        barcode: None,
                        selling_price: dec!(10000),
                        is_base_unit: false,
                    },
                ],
            },
        )
        .await
        .unwrap();
        let kg_u = p.units.iter().find(|u| u.from_unit_id == u_kg.id).unwrap();
        prod_ids.push(p.product.id);
        kg_unit_ids.push(kg_u.id);
    }

    // Seed 10 Kg (10,000 gr) for both products at loc_src
    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("Supplier T2".to_string()),
            supplier_contact: None,
            location_id: loc_src.id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(0),
            notes: None,
            items: vec![
                StockReceiptItemInput {
                    product_id: prod_ids[0],
                    product_unit_id: kg_unit_ids[0],
                    unit_id: u_kg.id,
                    qty_input: dec!(10),
                    unit_cost_input: dec!(5000),
                    line_total_input: None,
                    batch_number: "T2-B1".to_string(),
                    expiry_date: None,
                },
                StockReceiptItemInput {
                    product_id: prod_ids[1],
                    product_unit_id: kg_unit_ids[1],
                    unit_id: u_kg.id,
                    qty_input: dec!(10),
                    unit_cost_input: dec!(6000),
                    line_total_input: None,
                    batch_number: "T2-B2".to_string(),
                    expiry_date: None,
                },
            ],
        },
        admin_id,
    )
    .await
    .unwrap();

    // 1. Sub-4dp qty_input (0.00004 * 1000 = 0.04 unrounded, but rounds to 0.0000)
    // must be rejected cleanly with AppError::Validation in issue, adjustment (IN & OUT), and transfer.
    let issue_sub = create_issue(
        &pool,
        StockIssueInput {
            location_id: loc_src.id,
            reason: "Sub-4dp test".to_string(),
            notes: None,
            items: vec![StockIssueItemInput {
                product_id: prod_ids[0],
                product_unit_id: kg_unit_ids[0],
                unit_id: u_kg.id,
                qty_input: dec!(0.00004),
            }],
        },
        admin_id,
    )
    .await;
    assert!(matches!(issue_sub, Err(AppError::Validation(_))));

    let adj_in_sub = create_adjustment(
        &pool,
        StockAdjustmentInput {
            location_id: loc_src.id,
            reason: "Sub-4dp IN test".to_string(),
            notes: None,
            items: vec![StockAdjustmentItemInput {
                product_id: prod_ids[0],
                product_unit_id: kg_unit_ids[0],
                unit_id: u_kg.id,
                direction: "IN".to_string(),
                qty_input: dec!(0.00004),
                unit_cost_base: Some(dec!(5)),
                batch_number: Some("SUB-IN".to_string()),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await;
    assert!(matches!(adj_in_sub, Err(AppError::Validation(_))));

    let adj_out_sub = create_adjustment(
        &pool,
        StockAdjustmentInput {
            location_id: loc_src.id,
            reason: "Sub-4dp OUT test".to_string(),
            notes: None,
            items: vec![StockAdjustmentItemInput {
                product_id: prod_ids[0],
                product_unit_id: kg_unit_ids[0],
                unit_id: u_kg.id,
                direction: "OUT".to_string(),
                qty_input: dec!(0.00004),
                unit_cost_base: None,
                batch_number: None,
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await;
    assert!(matches!(adj_out_sub, Err(AppError::Validation(_))));

    let trf_sub = create_transfer(
        &pool,
        StockTransferInput {
            from_location_id: loc_src.id,
            to_location_id: loc_dst.id,
            notes: None,
            items: vec![StockTransferItemInput {
                product_id: prod_ids[0],
                product_unit_id: kg_unit_ids[0],
                unit_id: u_kg.id,
                qty_input: dec!(0.00004),
            }],
        },
        admin_id,
    )
    .await;
    assert!(matches!(trf_sub, Err(AppError::Validation(_))));

    // 2. NUMERIC(18,4) / NUMERIC(18,2) overflow returns AppError::Validation (no panic / raw SQL error)
    let rec_ovf = create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("Overflow Supplier".to_string()),
            supplier_contact: None,
            location_id: loc_src.id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(0),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod_ids[0],
                product_unit_id: kg_unit_ids[0],
                unit_id: u_kg.id,
                qty_input: dec!(99_999_999_999_999),
                unit_cost_input: dec!(1000),
                line_total_input: None,
                batch_number: "OVF-B1".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await;
    assert!(matches!(rec_ovf, Err(AppError::Validation(_))));

    let pos_ovf = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc_src.id,
            customer_name: None,
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod_ids[0],
                product_unit_id: kg_unit_ids[0],
                unit_id: u_kg.id,
                qty_input: dec!(1_000_000_000_000),
                unit_price: dec!(100_000),
                discount_amount: dec!(0),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "CASH".to_string(),
                amount: dec!(1),
                reference_number: None,
            }],
        },
        admin_id,
    )
    .await;
    assert!(matches!(pos_ovf, Err(AppError::Validation(_))));

    let ar_ovf = ar_ap_service::create_manual_ledger(
        &pool,
        ArApManualInput {
            ledger_type: "RECEIVABLE".to_string(),
            counterparty_name: "Overflow Customer".to_string(),
            counterparty_contact: None,
            issue_date: None,
            due_date: None,
            total_amount: dec!(10_000_000_000_000_000.00),
            notes: None,
        },
        admin_id,
    )
    .await;
    assert!(matches!(ar_ovf, Err(AppError::Validation(_))));

    // 3. Concurrent reversed-order multi-item create_issue and create_transfer (no AB-BA deadlock)
    let barrier = Arc::new(tokio::sync::Barrier::new(4));
    let mut issue_handles = Vec::new();
    for rev in [false, true, false, true] {
        let p = pool.clone();
        let b = barrier.clone();
        let mut items = vec![
            StockIssueItemInput {
                product_id: prod_ids[0],
                product_unit_id: kg_unit_ids[0],
                unit_id: u_kg.id,
                qty_input: dec!(1),
            },
            StockIssueItemInput {
                product_id: prod_ids[1],
                product_unit_id: kg_unit_ids[1],
                unit_id: u_kg.id,
                qty_input: dec!(1),
            },
        ];
        if rev {
            items.reverse();
        }
        issue_handles.push(tokio::spawn(async move {
            b.wait().await;
            create_issue(
                &p,
                StockIssueInput {
                    location_id: loc_src.id,
                    reason: "Concurrent issue".to_string(),
                    notes: None,
                    items,
                },
                admin_id,
            )
            .await
        }));
    }
    for h in issue_handles {
        h.await.unwrap().expect("Concurrent reversed-order create_issue must not deadlock");
    }

    let barrier_trf = Arc::new(tokio::sync::Barrier::new(4));
    let mut trf_handles = Vec::new();
    for rev in [false, true, false, true] {
        let p = pool.clone();
        let b = barrier_trf.clone();
        let mut items = vec![
            StockTransferItemInput {
                product_id: prod_ids[0],
                product_unit_id: kg_unit_ids[0],
                unit_id: u_kg.id,
                qty_input: dec!(1),
            },
            StockTransferItemInput {
                product_id: prod_ids[1],
                product_unit_id: kg_unit_ids[1],
                unit_id: u_kg.id,
                qty_input: dec!(1),
            },
        ];
        if rev {
            items.reverse();
        }
        trf_handles.push(tokio::spawn(async move {
            b.wait().await;
            create_transfer(
                &p,
                StockTransferInput {
                    from_location_id: loc_src.id,
                    to_location_id: loc_dst.id,
                    notes: None,
                    items,
                },
                admin_id,
            )
            .await
        }));
    }
    for h in trf_handles {
        h.await.unwrap().expect("Concurrent reversed-order create_transfer must not deadlock");
    }

    // Started with 10,000 gr each; 4*1000 issued + 4*1000 transferred => 2,000 gr left at loc_src, 4,000 gr at loc_dst
    for pid in &prod_ids {
        let src_rem: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(SUM(remaining_qty_base), 0) FROM inventory_batches WHERE product_id = $1 AND location_id = $2",
        )
        .bind(pid)
        .bind(loc_src.id)
        .fetch_one(&pool)
        .await
        .unwrap();
        let dst_rem: Decimal = sqlx::query_scalar(
            "SELECT COALESCE(SUM(remaining_qty_base), 0) FROM inventory_batches WHERE product_id = $1 AND location_id = $2",
        )
        .bind(pid)
        .bind(loc_dst.id)
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(src_rem, dec!(2000.0000));
        assert_eq!(dst_rem, dec!(4000.0000));
    }

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_location_delete_vs_warehouse_and_pos_concurrency_races() {
    let (pool, profile, test_db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;

    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Race Cat".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Piece Race".to_string(),
            symbol: "PcsR".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let prod = product_create(
        &pool,
        ProductCreateInput {
            sku: "RACE-LOC-001".to_string(),
            name: "Race Location Product".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_pcs.id,
            min_stock_qty: dec!(1),
            min_stock_unit_id: u_pcs.id,
            reorder_point_qty: dec!(2),
            reorder_point_unit_id: u_pcs.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: u_pcs.id,
                to_unit_id: u_pcs.id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(1000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();
    let base_pu_id = prod.units[0].id;

    let src_loc = location_create(
        &pool,
        StorageLocationInput {
            name: "Race Source Warehouse".to_string(),
            location: "Rack Src".to_string(),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    // Seed 100 units at src_loc for transfer races
    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("Race Supplier".to_string()),
            supplier_contact: None,
            location_id: src_loc.id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(0),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod.product.id,
                product_unit_id: base_pu_id,
                unit_id: u_pcs.id,
                qty_input: dec!(100),
                unit_cost_input: dec!(500),
                line_total_input: None,
                batch_number: "RACE-SRC-B1".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    const ROUNDS: usize = 25;

    // 1. Race location_delete vs create_receipt (25 barrier-synchronized rounds)
    for round in 0..ROUNDS {
        let target = location_create(
            &pool,
            StorageLocationInput {
                name: format!("Race Receipt Loc {}", round),
                location: format!("Rack Rec {}", round),
                description: None,
                is_default_pos: false,
                is_active: Some(true),
            },
        )
        .await
        .unwrap();

        let barrier = Arc::new(tokio::sync::Barrier::new(2));
        let p1 = pool.clone();
        let b1 = barrier.clone();
        let tid = target.id;
        let del_handle = tokio::spawn(async move {
            b1.wait().await;
            location_delete(&p1, tid).await
        });

        let p2 = pool.clone();
        let b2 = barrier.clone();
        let prod_id = prod.product.id;
        let unit_id = u_pcs.id;
        let rec_handle = tokio::spawn(async move {
            b2.wait().await;
            create_receipt(
                &p2,
                StockReceiptInput {
                    supplier_name: Some("Concurrent Supplier".to_string()),
                    supplier_contact: None,
                    location_id: tid,
                    payment_type: "CASH".to_string(),
                    due_date: None,
                    paid_amount: dec!(0),
                    notes: None,
                    items: vec![StockReceiptItemInput {
                        product_id: prod_id,
                        product_unit_id: base_pu_id,
                        unit_id,
                        qty_input: dec!(5),
                        unit_cost_input: dec!(500),
                        line_total_input: None,
                        batch_number: format!("RACE-REC-{}", round),
                        expiry_date: None,
                    }],
                },
                admin_id,
            )
            .await
        });

        let del_res = del_handle.await.unwrap();
        let rec_res = rec_handle.await.unwrap();
        assert!(
            !matches!(del_res, Err(AppError::Database(_)))
                && !matches!(rec_res, Err(AppError::Database(_))),
            "Round {}: raw AppError::Database detected: del={:?}, receipt={:?}",
            round,
            del_res,
            rec_res
        );
        match (&del_res, &rec_res) {
            (Ok(()), Err(AppError::NotFound(_))) => {}
            (Err(AppError::Validation(_)), Ok(_)) => {}
            _ => panic!(
                "Round {}: unexpected race outcome: del={:?}, receipt={:?}",
                round, del_res, rec_res
            ),
        }
    }

    // 2. Race location_delete vs create_transfer (to_location_id = target, 25 rounds)
    for round in 0..ROUNDS {
        let target = location_create(
            &pool,
            StorageLocationInput {
                name: format!("Race Transfer Loc {}", round),
                location: format!("Rack Trf {}", round),
                description: None,
                is_default_pos: false,
                is_active: Some(true),
            },
        )
        .await
        .unwrap();

        let barrier = Arc::new(tokio::sync::Barrier::new(2));
        let p1 = pool.clone();
        let b1 = barrier.clone();
        let tid = target.id;
        let del_handle = tokio::spawn(async move {
            b1.wait().await;
            location_delete(&p1, tid).await
        });

        let p2 = pool.clone();
        let b2 = barrier.clone();
        let prod_id = prod.product.id;
        let unit_id = u_pcs.id;
        let src_id = src_loc.id;
        let trf_handle = tokio::spawn(async move {
            b2.wait().await;
            create_transfer(
                &p2,
                StockTransferInput {
                    from_location_id: src_id,
                    to_location_id: tid,
                    notes: None,
                    items: vec![StockTransferItemInput {
                        product_id: prod_id,
                        product_unit_id: base_pu_id,
                        unit_id,
                        qty_input: dec!(1),
                    }],
                },
                admin_id,
            )
            .await
        });

        let del_res = del_handle.await.unwrap();
        let trf_res = trf_handle.await.unwrap();
        assert!(
            !matches!(del_res, Err(AppError::Database(_)))
                && !matches!(trf_res, Err(AppError::Database(_))),
            "Round {}: raw AppError::Database detected: del={:?}, transfer={:?}",
            round,
            del_res,
            trf_res
        );
        match (&del_res, &trf_res) {
            (Ok(()), Err(AppError::NotFound(_))) => {}
            (Err(AppError::Validation(_)), Ok(_)) => {}
            _ => panic!(
                "Round {}: unexpected race outcome: del={:?}, transfer={:?}",
                round, del_res, trf_res
            ),
        }
    }

    // 3a. Race location_delete vs pos_service::checkout on empty target (25 rounds)
    for round in 0..ROUNDS {
        let target = location_create(
            &pool,
            StorageLocationInput {
                name: format!("Race POS Del Loc {}", round),
                location: format!("Rack POS-D {}", round),
                description: None,
                is_default_pos: false,
                is_active: Some(true),
            },
        )
        .await
        .unwrap();

        let barrier = Arc::new(tokio::sync::Barrier::new(2));
        let p1 = pool.clone();
        let b1 = barrier.clone();
        let tid = target.id;
        let del_handle = tokio::spawn(async move {
            b1.wait().await;
            location_delete(&p1, tid).await
        });

        let p2 = pool.clone();
        let b2 = barrier.clone();
        let prod_id = prod.product.id;
        let unit_id = u_pcs.id;
        let pos_handle = tokio::spawn(async move {
            b2.wait().await;
            pos_service::checkout(
                &p2,
                PosCheckoutInput {
                    location_id: tid,
                    customer_name: None,
                    customer_phone: None,
                    invoice_discount: dec!(0),
                    due_date: None,
                    notes: None,
                    items: vec![PosCheckoutItemInput {
                        product_id: prod_id,
                        product_unit_id: base_pu_id,
                        unit_id,
                        qty_input: dec!(1),
                        unit_price: dec!(1000),
                        discount_amount: dec!(0),
                    }],
                    payments: vec![PosPaymentInput {
                        payment_method: "CASH".to_string(),
                        amount: dec!(1000),
                        reference_number: None,
                    }],
                },
                admin_id,
            )
            .await
        });

        let del_res = del_handle.await.unwrap();
        let pos_res = pos_handle.await.unwrap();
        assert!(
            !matches!(del_res, Err(AppError::Database(_)))
                && !matches!(pos_res, Err(AppError::Database(_))),
            "Round {}: raw AppError::Database detected: del={:?}, checkout={:?}",
            round,
            del_res,
            pos_res
        );
        match (&del_res, &pos_res) {
            (Ok(()), Err(AppError::NotFound(_)) | Err(AppError::Validation(_))) => {}
            (Err(AppError::Validation(_)), Ok(_)) => {}
            _ => panic!(
                "Round {}: unexpected race outcome: del={:?}, checkout={:?}",
                round, del_res, pos_res
            ),
        }
    }

    // 3b. Race location_update(is_active = false) vs pos_service::checkout on stocked location (25 rounds)
    for round in 0..ROUNDS {
        let target = location_create(
            &pool,
            StorageLocationInput {
                name: format!("Race POS Deact Loc {}", round),
                location: format!("Rack POS-U {}", round),
                description: None,
                is_default_pos: false,
                is_active: Some(true),
            },
        )
        .await
        .unwrap();

        create_receipt(
            &pool,
            StockReceiptInput {
                supplier_name: Some("POS Race Supplier".to_string()),
                supplier_contact: None,
                location_id: target.id,
                payment_type: "CASH".to_string(),
                due_date: None,
                paid_amount: dec!(0),
                notes: None,
                items: vec![StockReceiptItemInput {
                    product_id: prod.product.id,
                    product_unit_id: base_pu_id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(5),
                    unit_cost_input: dec!(500),
                    line_total_input: None,
                    batch_number: format!("POS-DEACT-B-{}", round),
                    expiry_date: None,
                }],
            },
            admin_id,
        )
        .await
        .unwrap();

        let barrier = Arc::new(tokio::sync::Barrier::new(2));
        let p1 = pool.clone();
        let b1 = barrier.clone();
        let tid = target.id;
        let loc_name = target.name.clone();
        let loc_phys = target.location.clone();
        let upd_handle = tokio::spawn(async move {
            b1.wait().await;
            location_update(
                &p1,
                tid,
                StorageLocationInput {
                    name: loc_name,
                    location: loc_phys,
                    description: None,
                    is_default_pos: false,
                    is_active: Some(false),
                },
            )
            .await
        });

        let p2 = pool.clone();
        let b2 = barrier.clone();
        let prod_id = prod.product.id;
        let unit_id = u_pcs.id;
        let pos_handle = tokio::spawn(async move {
            b2.wait().await;
            pos_service::checkout(
                &p2,
                PosCheckoutInput {
                    location_id: tid,
                    customer_name: None,
                    customer_phone: None,
                    invoice_discount: dec!(0),
                    due_date: None,
                    notes: None,
                    items: vec![PosCheckoutItemInput {
                        product_id: prod_id,
                        product_unit_id: base_pu_id,
                        unit_id,
                        qty_input: dec!(1),
                        unit_price: dec!(1000),
                        discount_amount: dec!(0),
                    }],
                    payments: vec![PosPaymentInput {
                        payment_method: "CASH".to_string(),
                        amount: dec!(1000),
                        reference_number: None,
                    }],
                },
                admin_id,
            )
            .await
        });

        let upd_res = upd_handle.await.unwrap();
        let pos_res = pos_handle.await.unwrap();
        assert!(
            !matches!(upd_res, Err(AppError::Database(_)))
                && !matches!(pos_res, Err(AppError::Database(_))),
            "Round {}: raw AppError::Database detected: upd={:?}, checkout={:?}",
            round,
            upd_res,
            pos_res
        );
        match (&upd_res, &pos_res) {
            (Ok(_), Err(AppError::Validation(_))) => {}
            (Ok(_), Ok(_)) => {}
            _ => panic!(
                "Round {}: unexpected update vs checkout race outcome: upd={:?}, checkout={:?}",
                round, upd_res, pos_res
            ),
        }
    }

    // 4. Opposite-direction transfers (A->B and B->A) concurrent with location_update (25 rounds)
    // Verifies canonical UUID lock ordering on storage_locations prevents AB-BA deadlocks.
    let loc_a = location_create(
        &pool,
        StorageLocationInput {
            name: "Canonical Loc A".to_string(),
            location: "Rack CA".to_string(),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let loc_b = location_create(
        &pool,
        StorageLocationInput {
            name: "Canonical Loc B".to_string(),
            location: "Rack CB".to_string(),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    for (loc, tag) in [(&loc_a, "A"), (&loc_b, "B")] {
        create_receipt(
            &pool,
            StockReceiptInput {
                supplier_name: Some("Canonical Supplier".to_string()),
                supplier_contact: None,
                location_id: loc.id,
                payment_type: "CASH".to_string(),
                due_date: None,
                paid_amount: dec!(0),
                notes: None,
                items: vec![StockReceiptItemInput {
                    product_id: prod.product.id,
                    product_unit_id: base_pu_id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(100),
                    unit_cost_input: dec!(500),
                    line_total_input: None,
                    batch_number: format!("CAN-{}", tag),
                    expiry_date: None,
                }],
            },
            admin_id,
        )
        .await
        .unwrap();
    }

    for round in 0..ROUNDS {
        let barrier = Arc::new(tokio::sync::Barrier::new(3));
        let p1 = pool.clone();
        let b1 = barrier.clone();
        let prod_id = prod.product.id;
        let unit_id = u_pcs.id;
        let a_id = loc_a.id;
        let b_id = loc_b.id;
        let t_ab = tokio::spawn(async move {
            b1.wait().await;
            create_transfer(
                &p1,
                StockTransferInput {
                    from_location_id: a_id,
                    to_location_id: b_id,
                    notes: None,
                    items: vec![StockTransferItemInput {
                        product_id: prod_id,
                        product_unit_id: base_pu_id,
                        unit_id,
                        qty_input: dec!(1),
                    }],
                },
                admin_id,
            )
            .await
        });

        let p2 = pool.clone();
        let b2 = barrier.clone();
        let t_ba = tokio::spawn(async move {
            b2.wait().await;
            create_transfer(
                &p2,
                StockTransferInput {
                    from_location_id: b_id,
                    to_location_id: a_id,
                    notes: None,
                    items: vec![StockTransferItemInput {
                        product_id: prod_id,
                        product_unit_id: base_pu_id,
                        unit_id,
                        qty_input: dec!(1),
                    }],
                },
                admin_id,
            )
            .await
        });

        let p3 = pool.clone();
        let b3 = barrier.clone();
        let b_name = loc_b.name.clone();
        let b_phys = loc_b.location.clone();
        let upd_b = tokio::spawn(async move {
            b3.wait().await;
            location_update(
                &p3,
                b_id,
                StorageLocationInput {
                    name: b_name,
                    location: b_phys,
                    description: Some(format!("Round {}", round)),
                    is_default_pos: false,
                    is_active: Some(true),
                },
            )
            .await
        });

        let res_ab = t_ab.await.unwrap();
        let res_ba = t_ba.await.unwrap();
        let res_upd = upd_b.await.unwrap();
        assert!(
            res_ab.is_ok() && res_ba.is_ok() && res_upd.is_ok(),
            "Round {}: canonical lock ordering failed / deadlocked: ab={:?}, ba={:?}, upd={:?}",
            round,
            res_ab,
            res_ba,
            res_upd
        );
    }

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_default_pos_switch_vs_create_transfer_no_deadlock() {
    let (pool, profile, test_db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;

    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Deadlock Repro Cat".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Piece Deadlock".to_string(),
            symbol: "PcsD".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let prod = product_create(
        &pool,
        ProductCreateInput {
            sku: "DLK-TEST-001".to_string(),
            name: "Deadlock Test Product".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_pcs.id,
            min_stock_qty: dec!(1),
            min_stock_unit_id: u_pcs.id,
            reorder_point_qty: dec!(2),
            reorder_point_unit_id: u_pcs.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: u_pcs.id,
                to_unit_id: u_pcs.id,
                conversion_factor: dec!(1),
                barcode: None,
                selling_price: dec!(1000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();
    let base_pu_id = prod.units[0].id;

    // Create two locations and sort by UUID so loc_a.id < loc_b.id deterministically.
    let l1 = location_create(
        &pool,
        StorageLocationInput {
            name: "Default Switch Loc 1".to_string(),
            location: "Rack D1".to_string(),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let l2 = location_create(
        &pool,
        StorageLocationInput {
            name: "Default Switch Loc 2".to_string(),
            location: "Rack D2".to_string(),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let (loc_a, loc_b) = if l1.id < l2.id { (l1, l2) } else { (l2, l1) };
    assert!(loc_a.id < loc_b.id);

    // Seed ample stock at both loc_a and loc_b
    for (loc, tag) in [(&loc_a, "A"), (&loc_b, "B")] {
        create_receipt(
            &pool,
            StockReceiptInput {
                supplier_name: Some("Deadlock Seed Supplier".to_string()),
                supplier_contact: None,
                location_id: loc.id,
                payment_type: "CASH".to_string(),
                due_date: None,
                paid_amount: dec!(0),
                notes: None,
                items: vec![StockReceiptItemInput {
                    product_id: prod.product.id,
                    product_unit_id: base_pu_id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(1000),
                    unit_cost_input: dec!(500),
                    line_total_input: None,
                    batch_number: format!("DLK-SEED-{}", tag),
                    expiry_date: None,
                }],
            },
            admin_id,
        )
        .await
        .unwrap();
    }

    const ROUNDS: usize = 55;

    // 1. Race create_transfer(loc_a -> loc_b) + create_transfer(loc_b -> loc_a)
    //    against location_set_default_pos(loc_b) when loc_a is default POS (old_default.id < new_default.id).
    for round in 0..ROUNDS {
        location_set_default_pos(&pool, loc_a.id).await.unwrap();

        let barrier = Arc::new(tokio::sync::Barrier::new(3));
        let prod_id = prod.product.id;
        let unit_id = u_pcs.id;
        let a_id = loc_a.id;
        let b_id = loc_b.id;

        let p1 = pool.clone();
        let b1 = barrier.clone();
        let t_ab = tokio::spawn(async move {
            b1.wait().await;
            create_transfer(
                &p1,
                StockTransferInput {
                    from_location_id: a_id,
                    to_location_id: b_id,
                    notes: None,
                    items: vec![StockTransferItemInput {
                        product_id: prod_id,
                        product_unit_id: base_pu_id,
                        unit_id,
                        qty_input: dec!(1),
                    }],
                },
                admin_id,
            )
            .await
        });

        let p2 = pool.clone();
        let b2 = barrier.clone();
        let t_ba = tokio::spawn(async move {
            b2.wait().await;
            create_transfer(
                &p2,
                StockTransferInput {
                    from_location_id: b_id,
                    to_location_id: a_id,
                    notes: None,
                    items: vec![StockTransferItemInput {
                        product_id: prod_id,
                        product_unit_id: base_pu_id,
                        unit_id,
                        qty_input: dec!(1),
                    }],
                },
                admin_id,
            )
            .await
        });

        let p3 = pool.clone();
        let b3 = barrier.clone();
        let set_def = tokio::spawn(async move {
            b3.wait().await;
            location_set_default_pos(&p3, b_id).await
        });

        let res_ab = t_ab.await.unwrap();
        let res_ba = t_ba.await.unwrap();
        let res_def = set_def.await.unwrap();
        assert!(
            !matches!(res_ab, Err(AppError::Database(_)))
                && !matches!(res_ba, Err(AppError::Database(_)))
                && !matches!(res_def, Err(AppError::Database(_))),
            "set_default_pos round {}: AppError::Database/deadlock detected: ab={:?}, ba={:?}, set_def={:?}",
            round, res_ab, res_ba, res_def
        );
        assert!(
            res_ab.is_ok() && res_ba.is_ok() && res_def.is_ok(),
            "set_default_pos round {}: unexpected error: ab={:?}, ba={:?}, set_def={:?}",
            round, res_ab, res_ba, res_def
        );

        let default_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM storage_locations WHERE is_default_pos = TRUE AND is_active = TRUE",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(default_count, 1, "Round {}: exactly one active default POS must exist", round);
    }

    // 2. Race create_transfer(loc_a -> loc_b) + create_transfer(loc_b -> loc_a)
    //    against location_update(loc_b, is_default_pos = true) when loc_a is default POS (old_default.id < new_default.id).
    for round in 0..ROUNDS {
        location_set_default_pos(&pool, loc_a.id).await.unwrap();

        let barrier = Arc::new(tokio::sync::Barrier::new(3));
        let prod_id = prod.product.id;
        let unit_id = u_pcs.id;
        let a_id = loc_a.id;
        let b_id = loc_b.id;

        let p1 = pool.clone();
        let b1 = barrier.clone();
        let t_ab = tokio::spawn(async move {
            b1.wait().await;
            create_transfer(
                &p1,
                StockTransferInput {
                    from_location_id: a_id,
                    to_location_id: b_id,
                    notes: None,
                    items: vec![StockTransferItemInput {
                        product_id: prod_id,
                        product_unit_id: base_pu_id,
                        unit_id,
                        qty_input: dec!(1),
                    }],
                },
                admin_id,
            )
            .await
        });

        let p2 = pool.clone();
        let b2 = barrier.clone();
        let t_ba = tokio::spawn(async move {
            b2.wait().await;
            create_transfer(
                &p2,
                StockTransferInput {
                    from_location_id: b_id,
                    to_location_id: a_id,
                    notes: None,
                    items: vec![StockTransferItemInput {
                        product_id: prod_id,
                        product_unit_id: base_pu_id,
                        unit_id,
                        qty_input: dec!(1),
                    }],
                },
                admin_id,
            )
            .await
        });

        let p3 = pool.clone();
        let b3 = barrier.clone();
        let b_name = loc_b.name.clone();
        let b_phys = loc_b.location.clone();
        let upd_def = tokio::spawn(async move {
            b3.wait().await;
            location_update(
                &p3,
                b_id,
                StorageLocationInput {
                    name: b_name,
                    location: b_phys,
                    description: Some(format!("Default switch update round {}", round)),
                    is_default_pos: true,
                    is_active: Some(true),
                },
            )
            .await
        });

        let res_ab = t_ab.await.unwrap();
        let res_ba = t_ba.await.unwrap();
        let res_upd = upd_def.await.unwrap();
        assert!(
            !matches!(res_ab, Err(AppError::Database(_)))
                && !matches!(res_ba, Err(AppError::Database(_)))
                && !matches!(res_upd, Err(AppError::Database(_))),
            "location_update(default=true) round {}: AppError::Database/deadlock detected: ab={:?}, ba={:?}, upd={:?}",
            round, res_ab, res_ba, res_upd
        );
        assert!(
            res_ab.is_ok() && res_ba.is_ok() && res_upd.is_ok(),
            "location_update(default=true) round {}: unexpected error: ab={:?}, ba={:?}, upd={:?}",
            round, res_ab, res_ba, res_upd
        );

        let default_count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM storage_locations WHERE is_default_pos = TRUE AND is_active = TRUE",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(default_count, 1, "Round {}: exactly one active default POS must exist", round);
    }

    teardown_test_db(pool, profile, test_db_name).await;
}

#[tokio::test]
async fn test_receipt_line_total_input_exact_without_rounding_drift() {
    let (pool, profile, test_db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let loc_id = get_default_location(&pool).await.id;

    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Total Cost Cat".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Pcs Total".to_string(),
            symbol: "PcsT".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_box = unit_create(
        &pool,
        UnitInput {
            name: "Box Total".to_string(),
            symbol: "BoxT".to_string(),
            measurement_type: "PACKAGING".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let prod = product_create(
        &pool,
        ProductCreateInput {
            sku: "TOT-001".to_string(),
            name: "Item Beli Paket Total".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_pcs.id,
            min_stock_qty: dec!(1),
            min_stock_unit_id: u_pcs.id,
            reorder_point_qty: dec!(2),
            reorder_point_unit_id: u_pcs.id,
            units: vec![
                ProductUnitInput {
                    id: None,
                    from_unit_id: u_pcs.id,
                    to_unit_id: u_pcs.id,
                    conversion_factor: dec!(1),
                    barcode: None,
                    selling_price: dec!(5000),
                    is_base_unit: true,
                },
                ProductUnitInput {
                    id: None,
                    from_unit_id: u_box.id,
                    to_unit_id: u_pcs.id,
                    conversion_factor: dec!(10),
                    barcode: None,
                    selling_price: dec!(48000),
                    is_base_unit: false,
                },
            ],
        },
    )
    .await
    .unwrap();

    let box_pu = prod.units.iter().find(|u| u.from_unit_id == u_box.id).unwrap();

    // Buy 3 Box (30 Pcs base) for exact total Rp 100,000.00
    let receipt = create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("Supplier Paket".to_string()),
            supplier_contact: None,
            location_id: loc_id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(100000),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod.product.id,
                product_unit_id: box_pu.id,
                unit_id: u_box.id,
                qty_input: dec!(3),
                unit_cost_input: dec!(33333.33),
                line_total_input: Some(dec!(100000)),
                batch_number: "BATCH-EXACT-TOT".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    // Must match 100,000.00 exact (not 3 * 33333.33 = 99,999.99)
    assert_eq!(receipt.total_amount, dec!(100000.00));

    let item_row = sqlx::query(
        "SELECT unit_cost_input, subtotal FROM stock_receipt_items WHERE receipt_id = $1",
    )
    .bind(receipt.receipt_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let stored_unit_cost: Decimal = item_row.get("unit_cost_input");
    let stored_subtotal: Decimal = item_row.get("subtotal");
    assert_eq!(stored_unit_cost, dec!(33333.33));
    assert_eq!(stored_subtotal, dec!(100000.00));

    // Base cost computed directly from exact line total / 30 base units = 3333.3333
    let base_cost: Decimal = sqlx::query_scalar(
        "SELECT unit_cost_base FROM inventory_batches WHERE batch_number = 'BATCH-EXACT-TOT'",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(base_cost, dec!(3333.3333));

    teardown_test_db(pool, profile, test_db_name).await;
}
