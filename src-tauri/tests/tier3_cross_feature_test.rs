use chrono::{Duration as ChronoDuration, NaiveDate, Utc};
use lunapos_lib::commands::settings_cmd::update_store_settings_service;
use lunapos_lib::db::init::initialize_database;
use lunapos_lib::error::AppError;
use lunapos_lib::models::ar_ap::*;
use lunapos_lib::models::auth::{DatabaseProfile, StoreSettings, StoreSettingsInput};
use lunapos_lib::models::inventory::*;
use lunapos_lib::models::master::*;
use lunapos_lib::models::pos::*;
use lunapos_lib::models::reports::*;
use lunapos_lib::services::excel_exporter::export_report_excel;
use lunapos_lib::services::master_service::*;
use lunapos_lib::services::report_service::*;
use lunapos_lib::services::warehouse_service::{create_receipt, create_transfer};
use lunapos_lib::services::{ar_ap_service, pos_service};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use sqlx::postgres::PgConnectOptions;
use sqlx::{ConnectOptions, Connection, PgPool};
use tokio::time::{sleep, Duration};
use uuid::Uuid;

async fn setup_test_db() -> (PgPool, DatabaseProfile, String) {
    let test_db_name = format!("lunapos_test_t3_{}", Uuid::new_v4().simple());
    let profile = DatabaseProfile {
        id: Uuid::new_v4(),
        profile_name: "Test Tier 3 Profile".to_string(),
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

async fn get_default_location_id(pool: &PgPool) -> Uuid {
    sqlx::query_scalar("SELECT id FROM storage_locations WHERE is_default_pos = TRUE LIMIT 1")
        .fetch_one(pool)
        .await
        .expect("Default POS location must exist")
}

fn extract_zip_entry_names(bytes: &[u8]) -> Vec<String> {
    let mut names = Vec::new();
    let mut i = 0;
    while i + 46 <= bytes.len() {
        if &bytes[i..i + 4] == b"PK\x01\x02" {
            let fname_len = u16::from_le_bytes([bytes[i + 28], bytes[i + 29]]) as usize;
            let extra_len = u16::from_le_bytes([bytes[i + 30], bytes[i + 31]]) as usize;
            let comment_len = u16::from_le_bytes([bytes[i + 32], bytes[i + 33]]) as usize;
            let start = i + 46;
            if start + fname_len <= bytes.len() {
                names.push(String::from_utf8_lossy(&bytes[start..start + fname_len]).to_string());
            }
            i = start + fname_len + extra_len + comment_len;
        } else {
            i += 1;
        }
    }
    names
}

#[tokio::test]
async fn test_tier3_chained_uom_receipt_fifo_pos_gross_profit_stock_card_excel() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let pos_loc_id = get_default_location_id(&pool).await;

    // 1. Seed 3-level Chained UoM: Dus -> Pack (x12) -> Pcs (x10) => 1 Dus = 120 Pcs
    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Minuman Kemasan".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Pieces T3".to_string(),
            symbol: "Pcs".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let u_pack = unit_create(
        &pool,
        UnitInput {
            name: "Pack T3".to_string(),
            symbol: "Pack".to_string(),
            measurement_type: "PACKAGING".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let u_dus = unit_create(
        &pool,
        UnitInput {
            name: "Dus T3".to_string(),
            symbol: "Dus".to_string(),
            measurement_type: "PACKAGING".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let prod = product_create(
        &pool,
        ProductCreateInput {
            sku: "T3-CHAIN-001".to_string(),
            name: "Teh Botol Chained".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_pcs.id,
            min_stock_qty: dec!(10),
            min_stock_unit_id: u_pcs.id,
            reorder_point_qty: dec!(24),
            reorder_point_unit_id: u_pcs.id,
            units: vec![
                ProductUnitInput {
                    id: None,
                    from_unit_id: u_pcs.id,
                    to_unit_id: u_pcs.id,
                    conversion_factor: dec!(1),
                    barcode: Some("899000100001".to_string()),
                    selling_price: dec!(2000),
                    is_base_unit: true,
                },
                ProductUnitInput {
                    id: None,
                    from_unit_id: u_pack.id,
                    to_unit_id: u_pcs.id,
                    conversion_factor: dec!(10),
                    barcode: Some("899000100002".to_string()),
                    selling_price: dec!(18000),
                    is_base_unit: false,
                },
                ProductUnitInput {
                    id: None,
                    from_unit_id: u_dus.id,
                    to_unit_id: u_pack.id,
                    conversion_factor: dec!(12),
                    barcode: Some("899000100003".to_string()),
                    selling_price: dec!(200000),
                    is_base_unit: false,
                },
            ],
        },
    )
    .await
    .unwrap();

    let pack_unit = prod.units.iter().find(|u| u.from_unit_id == u_pack.id).unwrap();
    let dus_unit = prod.units.iter().find(|u| u.from_unit_id == u_dus.id).unwrap();
    assert_eq!(pack_unit.factor_to_base, dec!(10.0000));
    assert_eq!(dus_unit.factor_to_base, dec!(120.0000));

    // 2. Receive 2 FIFO batches using Dus unit
    // Batch 1 (older): 2 Dus = 240 Pcs @ 120,000/Dus => 1,000/Pcs
    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("PT Distributor A".to_string()),
            supplier_contact: None,
            location_id: pos_loc_id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(240000),
            notes: Some("Batch 1".to_string()),
            items: vec![StockReceiptItemInput {
                product_id: prod.product.id,
                product_unit_id: dus_unit.id,
                unit_id: u_dus.id,
                qty_input: dec!(2),
                unit_cost_input: dec!(120000),
                line_total_input: None,
                batch_number: "T3-B1".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    sleep(Duration::from_millis(20)).await;

    // Batch 2 (newer): 1 Dus = 120 Pcs @ 180,000/Dus => 1,500/Pcs
    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("PT Distributor B".to_string()),
            supplier_contact: None,
            location_id: pos_loc_id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(180000),
            notes: Some("Batch 2".to_string()),
            items: vec![StockReceiptItemInput {
                product_id: prod.product.id,
                product_unit_id: dus_unit.id,
                unit_id: u_dus.id,
                qty_input: dec!(1),
                unit_cost_input: dec!(180000),
                line_total_input: None,
                batch_number: "T3-B2".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    // 3. POS checkout across multiple units & spanning both FIFO batches:
    //    Line 1: 1 Dus (120 Pcs) @ 200,000 => depletes 120 from Batch 1 (COGS = 120,000)
    //    Line 2: 15 Pack (150 Pcs) @ 18,000 = 270,000 => depletes 120 from Batch 1 (120,000) + 30 from Batch 2 (45,000) = 165,000
    //    Total subtotal / grand_total = 470,000 (tax-inclusive); total COGS = 285,000; gross_profit = 185,000
    let checkout_res = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: pos_loc_id,
            customer_name: Some("Toko Maju".to_string()),
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![
                PosCheckoutItemInput {
                    product_id: prod.product.id,
                    product_unit_id: dus_unit.id,
                    unit_id: u_dus.id,
                    qty_input: dec!(1),
                    unit_price: dec!(200000),
                    discount_amount: dec!(0),
                },
                PosCheckoutItemInput {
                    product_id: prod.product.id,
                    product_unit_id: pack_unit.id,
                    unit_id: u_pack.id,
                    qty_input: dec!(15),
                    unit_price: dec!(18000),
                    discount_amount: dec!(0),
                },
            ],
            payments: vec![PosPaymentInput {
                payment_method: "CASH".to_string(),
                amount: dec!(550000),
                reference_number: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    assert_eq!(checkout_res.subtotal, dec!(470000));
    assert_eq!(checkout_res.grand_total, dec!(470000));
    assert_eq!(checkout_res.change_amount, dec!(80000));
    assert_eq!(checkout_res.payment_status, "PAID");

    // 4. Gross Profit report reconciliation
    let gp = gross_profit_report(&pool, ReportFilter::default()).await.unwrap();
    assert_eq!(gp.total_sales_count, 1);
    assert_eq!(gp.total_net_sales, dec!(470000));
    assert_eq!(gp.total_cogs, dec!(285000));
    assert_eq!(gp.gross_profit, dec!(185000));

    // 5. Stock Card report reconciliation (360 in - 270 out = 90 remaining)
    let sc = stock_card_report(
        &pool,
        StockCardFilter {
            product_id: prod.product.id,
            location_id: Some(pos_loc_id),
            start_date: None,
            end_date: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(sc.opening_balance, dec!(0));
    assert_eq!(sc.total_in, dec!(360));
    assert_eq!(sc.total_out, dec!(270));
    assert_eq!(sc.closing_balance, dec!(90));
    assert_eq!(sc.movements.last().unwrap().balance, dec!(90));

    // 6. Native Excel exports for GROSS_PROFIT & STOCK_CARD
    let gp_xlsx = export_report_excel(&pool, "GROSS_PROFIT", serde_json::json!({}))
        .await
        .unwrap();
    assert!(gp_xlsx.starts_with(b"PK\x03\x04"));
    let gp_entries = extract_zip_entry_names(&gp_xlsx);
    assert!(gp_entries.iter().any(|e| e == "xl/workbook.xml"));

    let sc_xlsx = export_report_excel(
        &pool,
        "STOCK_CARD",
        serde_json::json!({
            "product_id": prod.product.id,
            "location_id": pos_loc_id,
        }),
    )
    .await
    .unwrap();
    assert!(sc_xlsx.starts_with(b"PK\x03\x04"));
    let sc_entries = extract_zip_entry_names(&sc_xlsx);
    assert!(sc_entries.iter().any(|e| e == "xl/workbook.xml"));

    teardown_test_db(pool, profile, db_name).await;
}

#[tokio::test]
async fn test_tier3_inter_location_transfer_fifo_and_valuation() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let pos_loc_id = get_default_location_id(&pool).await;

    let warehouse_loc = location_create(
        &pool,
        StorageLocationInput {
            name: "Gudang Pusat".to_string(),
            location: "Blok A1".to_string(),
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
            name: "Sembako T3".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Pcs Transfer T3".to_string(),
            symbol: "Pcs".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let prod = product_create(
        &pool,
        ProductCreateInput {
            sku: "T3-TRF-001".to_string(),
            name: "Minyak Goreng 1L".to_string(),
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
                barcode: Some("899000200001".to_string()),
                selling_price: dec!(20000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();
    let pcs_unit = &prod.units[0];

    // 1. Receipt at Gudang Pusat: 50 Pcs @ 10,000 with expiry 2028-06-15
    let expiry = NaiveDate::from_ymd_opt(2028, 6, 15).unwrap();
    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("PT Sawit".to_string()),
            supplier_contact: None,
            location_id: warehouse_loc.id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(500000),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod.product.id,
                product_unit_id: pcs_unit.id,
                unit_id: u_pcs.id,
                qty_input: dec!(50),
                unit_cost_input: dec!(10000),
                line_total_input: None,
                batch_number: "TRF-ORIG-01".to_string(),
                expiry_date: Some(expiry),
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    let orig_batch: InventoryBatch = sqlx::query_as(
        "SELECT * FROM inventory_batches WHERE product_id = $1 AND location_id = $2",
    )
    .bind(prod.product.id)
    .bind(warehouse_loc.id)
    .fetch_one(&pool)
    .await
    .unwrap();

    sleep(Duration::from_millis(25)).await;

    // 2. Transfer 30 Pcs from Gudang Pusat -> Default POS (Toko Utama)
    create_transfer(
        &pool,
        StockTransferInput {
            from_location_id: warehouse_loc.id,
            to_location_id: pos_loc_id,
            notes: Some("Restock POS".to_string()),
            items: vec![StockTransferItemInput {
                product_id: prod.product.id,
                product_unit_id: pcs_unit.id,
                unit_id: u_pcs.id,
                qty_input: dec!(30),
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    let trf_batch: InventoryBatch = sqlx::query_as(
        "SELECT * FROM inventory_batches WHERE product_id = $1 AND location_id = $2",
    )
    .bind(prod.product.id)
    .bind(pos_loc_id)
    .fetch_one(&pool)
    .await
    .unwrap();

    assert_eq!(trf_batch.received_at, orig_batch.received_at);
    assert_eq!(trf_batch.expiry_date, orig_batch.expiry_date);
    assert_eq!(trf_batch.unit_cost_base, orig_batch.unit_cost_base);
    assert_eq!(trf_batch.source_type, "TRANSFER");
    assert_eq!(trf_batch.remaining_qty_base, dec!(30));

    sleep(Duration::from_millis(25)).await;

    // 3. Newer receipt directly at Toko Utama: 20 Pcs @ 14,000
    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("PT Lokal".to_string()),
            supplier_contact: None,
            location_id: pos_loc_id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(280000),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod.product.id,
                product_unit_id: pcs_unit.id,
                unit_id: u_pcs.id,
                qty_input: dec!(20),
                unit_cost_input: dec!(14000),
                line_total_input: None,
                batch_number: "POS-NEW-02".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    // 4. POS Checkout of 35 Pcs at Toko Utama:
    //    Transferred batch (older received_at, cost 10,000) depletes FIRST (30 * 10,000 = 300,000),
    //    plus 5 Pcs from newer receipt (5 * 14,000 = 70,000) => Total FIFO COGS = 370,000
    let sale = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: pos_loc_id,
            customer_name: None,
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod.product.id,
                product_unit_id: pcs_unit.id,
                unit_id: u_pcs.id,
                qty_input: dec!(35),
                unit_price: dec!(20000),
                discount_amount: dec!(0),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "QRIS".to_string(),
                amount: dec!(700000),
                reference_number: Some("QRIS-001".to_string()),
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    let detail = pos_service::get_sale_detail(&pool, sale.sale_id).await.unwrap();
    assert_eq!(detail.items[0].total_cogs_fifo, dec!(370000));

    // 5. Reconcile Stock Card across both locations + Inventory Valuation
    let sc_wh = stock_card_report(
        &pool,
        StockCardFilter {
            product_id: prod.product.id,
            location_id: Some(warehouse_loc.id),
            start_date: None,
            end_date: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(sc_wh.total_in, dec!(50));
    assert_eq!(sc_wh.total_out, dec!(30));
    assert_eq!(sc_wh.closing_balance, dec!(20));

    let sc_pos = stock_card_report(
        &pool,
        StockCardFilter {
            product_id: prod.product.id,
            location_id: Some(pos_loc_id),
            start_date: None,
            end_date: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(sc_pos.total_in, dec!(50));
    assert_eq!(sc_pos.total_out, dec!(35));
    assert_eq!(sc_pos.closing_balance, dec!(15));

    let val = inventory_valuation_report(&pool, ReportFilter::default()).await.unwrap();
    assert_eq!(val.total_qty_base, dec!(35));
    assert_eq!(val.total_valuation, dec!(410000)); // 20 * 10,000 + 15 * 14,000

    let wh_val = val.by_location.iter().find(|l| l.location_id == warehouse_loc.id).unwrap();
    let pos_val = val.by_location.iter().find(|l| l.location_id == pos_loc_id).unwrap();
    assert_eq!(wh_val.total_valuation, dec!(200000));
    assert_eq!(pos_val.total_valuation, dec!(210000));

    teardown_test_db(pool, profile, db_name).await;
}

#[tokio::test]
async fn test_tier3_credit_partial_pos_sale_ar_installments_void_and_aging() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let pos_loc_id = get_default_location_id(&pool).await;

    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Elektronik T3".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Unit T3".to_string(),
            symbol: "Pcs".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let prod = product_create(
        &pool,
        ProductCreateInput {
            sku: "T3-AR-001".to_string(),
            name: "Kabel HDMI 2M".to_string(),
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
                barcode: Some("899000300001".to_string()),
                selling_price: dec!(100000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();
    let pcs_unit = &prod.units[0];

    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("PT Kabel".to_string()),
            supplier_contact: None,
            location_id: pos_loc_id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(500000),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod.product.id,
                product_unit_id: pcs_unit.id,
                unit_id: u_pcs.id,
                qty_input: dec!(10),
                unit_cost_input: dec!(50000),
                line_total_input: None,
                batch_number: "AR-BATCH-01".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    // Part A: PARTIAL sale (initial POS cash tender 50,000 of 100,000) -> void_sale succeeds when 0 AR installments exist
    let partial_sale = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: pos_loc_id,
            customer_name: Some("Budi Partial".to_string()),
            customer_phone: Some("0811111111".to_string()),
            invoice_discount: dec!(0),
            due_date: Some((Utc::now() + ChronoDuration::days(7)).date_naive()),
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod.product.id,
                product_unit_id: pcs_unit.id,
                unit_id: u_pcs.id,
                qty_input: dec!(1),
                unit_price: dec!(100000),
                discount_amount: dec!(0),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "CASH".to_string(),
                amount: dec!(50000),
                reference_number: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    assert_eq!(partial_sale.payment_status, "PARTIAL");
    assert_eq!(partial_sale.grand_total, dec!(100000));
    let partial_ledger_id = partial_sale.ledger_id.expect("PARTIAL sale must create AR ledger");

    let aging_before_void = aging_ar_ap_report(&pool, AgingFilter::default()).await.unwrap();
    assert_eq!(aging_before_void.ledgers.len(), 1);
    assert_eq!(aging_before_void.ledgers[0].id, partial_ledger_id);
    assert_eq!(aging_before_void.ledgers[0].remaining_amount, dec!(50000));

    let void_res = pos_service::void_sale(
        &pool,
        partial_sale.sale_id,
        "Salah input pelanggan".to_string(),
        admin_id,
    )
    .await
    .unwrap();
    assert!(void_res.voided);

    // Stock restored back to 10, ledger marked VOID, and Aging AR/AP excludes voided ledger
    let stock_after_void: Decimal = sqlx::query_scalar(
        "SELECT remaining_qty_base FROM inventory_batches WHERE product_id = $1",
    )
    .bind(prod.product.id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stock_after_void, dec!(10));

    let ledger_status: String =
        sqlx::query_scalar("SELECT status FROM debt_receivable_ledgers WHERE id = $1")
            .bind(partial_ledger_id)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(ledger_status, "VOID");

    let aging_after_void = aging_ar_ap_report(
        &pool,
        AgingFilter {
            include_paid: Some(true),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(aging_after_void.ledgers.is_empty());

    // Part B: UNPAID sale -> partial AR installment -> void_sale rejected -> final settlement to PAID
    let unpaid_sale = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: pos_loc_id,
            customer_name: Some("Sari Kredit".to_string()),
            customer_phone: Some("0822222222".to_string()),
            invoice_discount: dec!(0),
            due_date: Some((Utc::now() + ChronoDuration::days(14)).date_naive()),
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod.product.id,
                product_unit_id: pcs_unit.id,
                unit_id: u_pcs.id,
                qty_input: dec!(1),
                unit_price: dec!(100000),
                discount_amount: dec!(0),
            }],
            payments: vec![],
        },
        admin_id,
    )
    .await
    .unwrap();

    assert_eq!(unpaid_sale.payment_status, "UNPAID");
    let unpaid_ledger_id = unpaid_sale.ledger_id.expect("UNPAID sale must create AR ledger");

    let pay1 = ar_ap_service::record_payment(
        &pool,
        ArApPaymentInput {
            ledger_id: unpaid_ledger_id,
            amount: dec!(40000),
            payment_method: "TRANSFER".to_string(),
            reference_number: Some("TRF-AR-01".to_string()),
            notes: Some("Cicilan 1".to_string()),
        },
        admin_id,
    )
    .await
    .unwrap();
    assert_eq!(pay1.new_status, "PARTIAL");
    assert_eq!(pay1.remaining_amount, dec!(60000));

    let aging_mid = aging_ar_ap_report(&pool, AgingFilter::default()).await.unwrap();
    assert_eq!(aging_mid.ledgers.len(), 1);
    assert_eq!(aging_mid.ledgers[0].remaining_amount, dec!(60000));
    assert_eq!(aging_mid.payment_history.len(), 1);
    assert_eq!(aging_mid.payment_history[0].amount, dec!(40000));

    // Void MUST be rejected once an AR installment exists
    let void_err = pos_service::void_sale(
        &pool,
        unpaid_sale.sale_id,
        "Attempted void after installment".to_string(),
        admin_id,
    )
    .await;
    assert!(matches!(void_err, Err(AppError::Validation(_))));

    // Final settlement to PAID
    let pay2 = ar_ap_service::record_payment(
        &pool,
        ArApPaymentInput {
            ledger_id: unpaid_ledger_id,
            amount: dec!(60000),
            payment_method: "CASH".to_string(),
            reference_number: None,
            notes: Some("Pelunasan".to_string()),
        },
        admin_id,
    )
    .await
    .unwrap();
    assert_eq!(pay2.new_status, "PAID");
    assert_eq!(pay2.remaining_amount, dec!(0));

    let aging_open_end = aging_ar_ap_report(&pool, AgingFilter::default()).await.unwrap();
    assert!(aging_open_end.ledgers.is_empty());

    let aging_all_end = aging_ar_ap_report(
        &pool,
        AgingFilter {
            include_paid: Some(true),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(aging_all_end.ledgers.len(), 1);
    assert_eq!(aging_all_end.ledgers[0].status, "PAID");
    assert_eq!(aging_all_end.payment_history.len(), 2);

    teardown_test_db(pool, profile, db_name).await;
}

#[tokio::test]
async fn test_tier3_store_settings_checkout_reports_reconciliation_excel_and_audit() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let pos_loc_id = get_default_location_id(&pool).await;

    let current_settings: StoreSettings =
        sqlx::query_as("SELECT * FROM store_settings LIMIT 1")
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(current_settings.store_name, "LunaPOS Store");

    // 1. Update store profile
    let updated_settings = update_store_settings_service(
        &pool,
        admin_id,
        "admin",
        StoreSettingsInput {
            store_name: "LunaPOS Mart Nusantara".to_string(),
            store_address: current_settings.store_address.clone(),
            store_phone: current_settings.store_phone.clone(),
            currency_code: current_settings.currency_code.clone(),
            receipt_header: current_settings.receipt_header.clone(),
            receipt_footer: current_settings.receipt_footer.clone(),
            default_printer_config: current_settings.default_printer_config.clone(),
        },
    )
    .await
    .unwrap();
    assert_eq!(updated_settings.store_name, "LunaPOS Mart Nusantara");

    // 2. Seed product + receipt
    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Snack T3".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Pcs T3".to_string(),
            symbol: "Pcs".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let prod = product_create(
        &pool,
        ProductCreateInput {
            sku: "T3-SNACK-001".to_string(),
            name: "Keripik Singkong".to_string(),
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
                barcode: Some("899000400001".to_string()),
                selling_price: dec!(10000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();
    let pcs_unit = &prod.units[0];

    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("PT Snack".to_string()),
            supplier_contact: None,
            location_id: pos_loc_id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(100000),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod.product.id,
                product_unit_id: pcs_unit.id,
                unit_id: u_pcs.id,
                qty_input: dec!(20),
                unit_cost_input: dec!(5000),
                line_total_input: None,
                batch_number: "SNACK-BATCH-01".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    // 3. Two checkouts (tax-inclusive prices; CASH + QRIS with invoice discount)
    //    Sale 1 (CASH): subtotal 50,000, grand = 50,000
    let s1 = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: pos_loc_id,
            customer_name: None,
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod.product.id,
                product_unit_id: pcs_unit.id,
                unit_id: u_pcs.id,
                qty_input: dec!(5),
                unit_price: dec!(10000),
                discount_amount: dec!(0),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "CASH".to_string(),
                amount: dec!(50000),
                reference_number: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();
    assert_eq!(s1.grand_total, dec!(50000));
    assert!(!s1.receipt_text.contains("Harga sudah termasuk pajak"));
    assert!(!s1.receipt_text.contains("Lokasi:"));
    assert!(!s1.receipt_text.contains("PPN"));

    //    Sale 2 (QRIS): subtotal 50,000, discount 10,000, net/grand = 40,000
    let s2 = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: pos_loc_id,
            customer_name: None,
            customer_phone: None,
            invoice_discount: dec!(10000),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod.product.id,
                product_unit_id: pcs_unit.id,
                unit_id: u_pcs.id,
                qty_input: dec!(5),
                unit_price: dec!(10000),
                discount_amount: dec!(0),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "QRIS".to_string(),
                amount: dec!(40000),
                reference_number: Some("QRIS-T3-01".to_string()),
            }],
        },
        admin_id,
    )
    .await
    .unwrap();
    assert_eq!(s2.grand_total, dec!(40000));

    // 4. Sales vs Gross Profit reconciliation (and verify Gross Profit ignores payment_method)
    let sales_rep = sales_report(
        &pool,
        ReportFilter {
            status: Some("COMPLETED".to_string()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let gp_rep = gross_profit_report(
        &pool,
        ReportFilter {
            payment_method: Some("QRIS".to_string()),
            ..Default::default()
        },
    )
    .await
    .unwrap();

    assert_eq!(sales_rep.total_sales_count, 2);
    assert_eq!(gp_rep.total_sales_count, 2);
    assert_eq!(sales_rep.total_net_sales, dec!(90000));
    assert_eq!(gp_rep.total_net_sales, sales_rep.total_net_sales);
    assert_eq!(sales_rep.total_grand_sales, sales_rep.total_net_sales);
    assert_eq!(gp_rep.total_cogs, dec!(50000)); // 10 Pcs * 5,000
    assert_eq!(gp_rep.gross_profit, dec!(40000)); // 90,000 - 50,000

    // 5. Export SALES report to Excel
    let sales_xlsx = export_report_excel(
        &pool,
        "SALES",
        serde_json::json!({ "status": "COMPLETED" }),
    )
    .await
    .unwrap();
    assert!(sales_xlsx.starts_with(b"PK\x03\x04"));
    let entries = extract_zip_entry_names(&sales_xlsx);
    assert!(entries.iter().any(|e| e == "xl/workbook.xml"));

    // 6. Audit Trail JSON diff for store_settings
    let audit = audit_trail_report(
        &pool,
        AuditTrailFilter {
            entity_name: Some("store_settings".to_string()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(!audit.items.is_empty());
    let latest = &audit.items[0];
    let old_vals = latest.old_values.as_ref().expect("old_values present");
    let new_vals = latest.new_values.as_ref().expect("new_values present");
    assert_eq!(old_vals["store_name"].as_str(), Some("LunaPOS Store"));
    assert_eq!(new_vals["store_name"].as_str(), Some("LunaPOS Mart Nusantara"));

    teardown_test_db(pool, profile, db_name).await;
}
