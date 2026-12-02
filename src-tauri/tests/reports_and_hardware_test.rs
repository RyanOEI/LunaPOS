use std::io::Read;
use std::net::TcpListener;
use std::sync::Arc;
use std::thread;

use chrono::{Duration, Utc};
use lunapos_lib::commands::settings_cmd::{update_store_settings_service, validate_printer_config};
use lunapos_lib::db::init::initialize_database;
use lunapos_lib::error::AppError;
use lunapos_lib::models::ar_ap::*;
use lunapos_lib::models::auth::{DatabaseProfile, LoginRequest, StoreSettingsInput};
use lunapos_lib::models::inventory::*;
use lunapos_lib::models::master::*;
use lunapos_lib::models::pos::*;
use lunapos_lib::models::reports::*;
use lunapos_lib::services::auth_service;
use lunapos_lib::services::excel_exporter::export_report_excel;
use lunapos_lib::services::hardware::{
    is_likely_usb_printer, kick_cash_drawer, list_available_devices, parse_printer_config,
    parse_subnet_prefix, print_receipt_text, probe_tcp_host, scan_lan_printers,
    validate_os_printer_queue_name,
};
use lunapos_lib::services::master_service::*;
use lunapos_lib::services::report_service::*;
use lunapos_lib::services::warehouse_service::{create_adjustment, create_receipt, create_transfer};
use lunapos_lib::services::{ar_ap_service, pos_service};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use sqlx::postgres::PgConnectOptions;
use sqlx::{ConnectOptions, Connection, PgPool};
use uuid::Uuid;

async fn setup_test_db() -> (PgPool, DatabaseProfile, String) {
    let test_db_name = format!("lunapos_test_m5_{}", Uuid::new_v4().simple());
    let profile = DatabaseProfile {
        id: Uuid::new_v4(),
        profile_name: "Test M5 Profile".to_string(),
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

async fn seed_product_with_pack(
    pool: &PgPool,
    category_id: Uuid,
    u_pcs_id: Uuid,
    u_pack_id: Uuid,
    sku: &str,
    name: &str,
    pcs_price: Decimal,
    pack_price: Decimal,
    min_stock: Decimal,
    reorder_point: Decimal,
) -> (ProductWithUnits, ProductUnitDetail, ProductUnitDetail) {
    let prod = product_create(
        pool,
        ProductCreateInput {
            sku: sku.to_string(),
            name: name.to_string(),
            description: None,
            category_id,
            base_unit_id: u_pcs_id,
            min_stock_qty: min_stock,
            min_stock_unit_id: u_pcs_id,
            reorder_point_qty: reorder_point,
            reorder_point_unit_id: u_pcs_id,
            units: vec![
                ProductUnitInput {
                    id: None,
                    from_unit_id: u_pcs_id,
                    to_unit_id: u_pcs_id,
                    conversion_factor: dec!(1),
                    barcode: Some(format!("BC-PCS-{}", sku)),
                    selling_price: pcs_price,
                    is_base_unit: true,
                },
                ProductUnitInput {
                    id: None,
                    from_unit_id: u_pack_id,
                    to_unit_id: u_pcs_id,
                    conversion_factor: dec!(10),
                    barcode: Some(format!("BC-PACK-{}", sku)),
                    selling_price: pack_price,
                    is_base_unit: false,
                },
            ],
        },
    )
    .await
    .expect("Failed to create product");

    let pcs_unit = prod
        .units
        .iter()
        .find(|u| u.from_unit_id == u_pcs_id)
        .unwrap()
        .clone();
    let pack_unit = prod
        .units
        .iter()
        .find(|u| u.from_unit_id == u_pack_id)
        .unwrap()
        .clone();

    (prod, pcs_unit, pack_unit)
}

/// Extract ZIP entry names from the ZIP Central Directory (`PK\x01\x02`) in pure Rust.
fn extract_zip_entry_names(bytes: &[u8]) -> Vec<String> {
    let mut names = Vec::new();
    let mut i = 0;
    while i + 46 <= bytes.len() {
        if &bytes[i..i + 4] == b"PK\x01\x02" {
            let name_len = u16::from_le_bytes([bytes[i + 28], bytes[i + 29]]) as usize;
            let extra_len = u16::from_le_bytes([bytes[i + 30], bytes[i + 31]]) as usize;
            let comment_len = u16::from_le_bytes([bytes[i + 32], bytes[i + 33]]) as usize;
            let name_start = i + 46;
            if name_start + name_len <= bytes.len() {
                if let Ok(name) = std::str::from_utf8(&bytes[name_start..name_start + name_len]) {
                    names.push(name.to_string());
                }
            }
            i = name_start + name_len + extra_len + comment_len;
        } else {
            i += 1;
        }
    }
    names
}

#[tokio::test]
async fn test_1_sales_and_gross_profit_reports_fifo_and_void_exclusion() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let loc_id = get_default_location_id(&pool).await;

    let cat_drink = category_create(
        &pool,
        CategoryInput {
            name: "Minuman".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let cat_snack = category_create(
        &pool,
        CategoryInput {
            name: "Makanan".to_string(),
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
    let u_pack = unit_create(
        &pool,
        UnitInput {
            name: "Pack".to_string(),
            symbol: "Pack".to_string(),
            measurement_type: "PACKAGING".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let (drink, drink_pcs, _) = seed_product_with_pack(
        &pool,
        cat_drink.id,
        u_pcs.id,
        u_pack.id,
        "DRINK-01",
        "Kopi Susu",
        dec!(5000),
        dec!(48000),
        dec!(5),
        dec!(10),
    )
    .await;

    let (snack, snack_pcs, _) = seed_product_with_pack(
        &pool,
        cat_snack.id,
        u_pcs.id,
        u_pack.id,
        "SNACK-01",
        "Keripik",
        dec!(4000),
        dec!(38000),
        dec!(5),
        dec!(10),
    )
    .await;

    // Seed Batch 1 (10 Pcs @ 2000) then Batch 2 (20 Pcs @ 3000) for DRINK-01
    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("Supplier A".to_string()),
            supplier_contact: None,
            location_id: loc_id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(20000),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: drink.product.id,
                product_unit_id: drink_pcs.id,
                unit_id: u_pcs.id,
                qty_input: dec!(10),
                unit_cost_input: dec!(2000),
                batch_number: "B-DRK-1".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    tokio::time::sleep(std::time::Duration::from_millis(20)).await;

    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("Supplier A".to_string()),
            supplier_contact: None,
            location_id: loc_id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(60000),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: drink.product.id,
                product_unit_id: drink_pcs.id,
                unit_id: u_pcs.id,
                qty_input: dec!(20),
                unit_cost_input: dec!(3000),
                batch_number: "B-DRK-2".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    // Seed Batch for SNACK-01 (50 Pcs @ 1500)
    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("Supplier B".to_string()),
            supplier_contact: None,
            location_id: loc_id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(75000),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: snack.product.id,
                product_unit_id: snack_pcs.id,
                unit_id: u_pcs.id,
                qty_input: dec!(50),
                unit_cost_input: dec!(1500),
                batch_number: "B-SNK-1".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    // Sale 1 (CASH): 15 Pcs DRINK-01 @ 5000 = 75,000 - 5,000 item discount = 70,000 subtotal
    // Invoice discount = 5,000 -> Net Sales = 65,000. Tax (11%) = 7,150. Grand Total = 72,150.
    // FIFO COGS: 10*2000 + 5*3000 = 35,000.
    pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc_id,
            customer_name: None,
            customer_phone: None,
            invoice_discount: dec!(5000),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: drink.product.id,
                product_unit_id: drink_pcs.id,
                unit_id: u_pcs.id,
                qty_input: dec!(15),
                unit_price: dec!(5000),
                discount_amount: dec!(5000),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "CASH".to_string(),
                amount: dec!(72150),
                reference_number: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    // Sale 2 (Split QRIS + CASH): 10 Pcs SNACK-01 @ 4000 = 40,000. Tax (11%) = 4,400. Grand Total = 44,400.
    // FIFO COGS: 10*1500 = 15,000.
    pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc_id,
            customer_name: Some("Budi".to_string()),
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: snack.product.id,
                product_unit_id: snack_pcs.id,
                unit_id: u_pcs.id,
                qty_input: dec!(10),
                unit_price: dec!(4000),
                discount_amount: dec!(0),
            }],
            payments: vec![
                PosPaymentInput {
                    payment_method: "QRIS".to_string(),
                    amount: dec!(30000),
                    reference_number: Some("QR-123".to_string()),
                },
                PosPaymentInput {
                    payment_method: "CASH".to_string(),
                    amount: dec!(14400),
                    reference_number: None,
                },
            ],
        },
        admin_id,
    )
    .await
    .unwrap();

    // Sale 3 (UNPAID Piutang) -> then VOIDED
    let sale3 = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc_id,
            customer_name: Some("Void Customer".to_string()),
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: Some(Utc::now().date_naive() + Duration::days(7)),
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: drink.product.id,
                product_unit_id: drink_pcs.id,
                unit_id: u_pcs.id,
                qty_input: dec!(5),
                unit_price: dec!(5000),
                discount_amount: dec!(0),
            }],
            payments: vec![],
        },
        admin_id,
    )
    .await
    .unwrap();

    pos_service::void_sale(&pool, sale3.sale_id, "Salah input".to_string(), admin_id)
        .await
        .unwrap();

    // Verify Sales Report (default excludes VOIDED)
    let sales_rep = sales_report(&pool, ReportFilter::default()).await.unwrap();
    assert_eq!(sales_rep.total_sales_count, 2);
    assert_eq!(sales_rep.total_gross_sales, dec!(110000.00));
    assert_eq!(sales_rep.total_discount, dec!(5000.00));
    assert_eq!(sales_rep.total_net_sales, dec!(105000.00));
    assert_eq!(sales_rep.total_tax, dec!(11550.00));
    assert_eq!(sales_rep.total_grand_sales, dec!(116550.00));
    assert_eq!(sales_rep.by_product.len(), 2);
    assert_eq!(sales_rep.by_category.len(), 2);
    assert_eq!(sales_rep.by_cashier.len(), 1);
    assert_eq!(sales_rep.by_cashier[0].transaction_count, 2);
    assert_eq!(sales_rep.by_payment_method.len(), 2);

    let cash_pm = sales_rep
        .by_payment_method
        .iter()
        .find(|p| p.payment_method == "CASH")
        .unwrap();
    assert_eq!(cash_pm.total_amount, dec!(86550.00));
    let qris_pm = sales_rep
        .by_payment_method
        .iter()
        .find(|p| p.payment_method == "QRIS")
        .unwrap();
    assert_eq!(qris_pm.total_amount, dec!(30000.00));

    // Verify VOIDED status filter returns only the voided sale
    let voided_rep = sales_report(
        &pool,
        ReportFilter {
            status: Some("VOIDED".to_string()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(voided_rep.total_sales_count, 1);
    assert_eq!(voided_rep.items[0].sale_id, sale3.sale_id);

    // Verify Gross Profit Report (True FIFO COGS)
    let gp_rep = gross_profit_report(&pool, ReportFilter::default())
        .await
        .unwrap();
    assert_eq!(gp_rep.total_sales_count, 2);
    assert_eq!(gp_rep.total_net_sales, dec!(105000.00));
    assert_eq!(gp_rep.total_cogs, dec!(50000.00)); // 35,000 + 15,000
    assert_eq!(gp_rep.gross_profit, dec!(55000.00));
    assert_eq!(gp_rep.gross_margin_percent, dec!(52.38));
    assert_eq!(gp_rep.by_product.len(), 2);
    assert_eq!(gp_rep.by_category.len(), 2);
    assert_eq!(gp_rep.by_invoice.len(), 2);

    let drink_gp = gp_rep
        .by_product
        .iter()
        .find(|p| p.product_id == drink.product.id)
        .unwrap();
    assert_eq!(drink_gp.net_sales, dec!(65000.00));
    assert_eq!(drink_gp.cogs_fifo, dec!(35000.00));
    assert_eq!(drink_gp.gross_profit, dec!(30000.00));

    teardown_test_db(pool, profile, db_name).await;
}

#[tokio::test]
async fn test_2_inventory_valuation_and_stock_card_running_balance() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let toko_id = get_default_location_id(&pool).await;

    let gudang_b = location_create(
        &pool,
        StorageLocationInput {
            name: "Gudang B".to_string(),
            location: "Lt 2".to_string(),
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
            name: "Pieces".to_string(),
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
            name: "Pack".to_string(),
            symbol: "Pack".to_string(),
            measurement_type: "PACKAGING".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let (prod, prod_pcs, _) = seed_product_with_pack(
        &pool,
        cat.id,
        u_pcs.id,
        u_pack.id,
        "BERAS-01",
        "Beras 1kg",
        dec!(15000),
        dec!(145000),
        dec!(5),
        dec!(10),
    )
    .await;

    // 1. Receipt 100 Pcs @ 2500 into Toko Utama
    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("Supplier Padi".to_string()),
            supplier_contact: None,
            location_id: toko_id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(250000),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod.product.id,
                product_unit_id: prod_pcs.id,
                unit_id: u_pcs.id,
                qty_input: dec!(100),
                unit_cost_input: dec!(2500),
                batch_number: "B-001".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    tokio::time::sleep(std::time::Duration::from_millis(15)).await;

    // 2. Transfer 30 Pcs to Gudang B
    create_transfer(
        &pool,
        StockTransferInput {
            from_location_id: toko_id,
            to_location_id: gudang_b.id,
            notes: None,
            items: vec![StockTransferItemInput {
                product_id: prod.product.id,
                product_unit_id: prod_pcs.id,
                unit_id: u_pcs.id,
                qty_input: dec!(30),
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    tokio::time::sleep(std::time::Duration::from_millis(15)).await;
    let mid_cutoff = Utc::now();
    tokio::time::sleep(std::time::Duration::from_millis(15)).await;

    // 3. POS Sale 25 Pcs at Toko Utama
    pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: toko_id,
            customer_name: None,
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod.product.id,
                product_unit_id: prod_pcs.id,
                unit_id: u_pcs.id,
                qty_input: dec!(25),
                unit_price: dec!(15000),
                discount_amount: dec!(0),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "CASH".to_string(),
                amount: dec!(416250),
                reference_number: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    tokio::time::sleep(std::time::Duration::from_millis(15)).await;

    // 4. Adjustment IN +5 @ 2600, Adjustment OUT -10
    create_adjustment(
        &pool,
        StockAdjustmentInput {
            location_id: toko_id,
            reason: "Opname".to_string(),
            notes: None,
            items: vec![
                StockAdjustmentItemInput {
                    product_id: prod.product.id,
                    product_unit_id: prod_pcs.id,
                    unit_id: u_pcs.id,
                    direction: "IN".to_string(),
                    qty_input: dec!(5),
                    unit_cost_base: Some(dec!(2600)),
                    batch_number: Some("B-ADJ-1".to_string()),
                    expiry_date: None,
                },
                StockAdjustmentItemInput {
                    product_id: prod.product.id,
                    product_unit_id: prod_pcs.id,
                    unit_id: u_pcs.id,
                    direction: "OUT".to_string(),
                    qty_input: dec!(10),
                    unit_cost_base: None,
                    batch_number: None,
                    expiry_date: None,
                },
            ],
        },
        admin_id,
    )
    .await
    .unwrap();

    // Inventory Valuation Unfiltered:
    // Toko Utama: 35 * 2500 + 5 * 2600 = 87500 + 13000 = 100500 (40 Pcs)
    // Gudang B: 30 * 2500 = 75000 (30 Pcs)
    let val_all = inventory_valuation_report(&pool, ReportFilter::default())
        .await
        .unwrap();
    assert_eq!(val_all.total_qty_base, dec!(70.0000));
    assert_eq!(val_all.total_valuation, dec!(175500.00));
    assert_eq!(val_all.by_location.len(), 2);

    // Filtered by Gudang B
    let val_gb = inventory_valuation_report(
        &pool,
        ReportFilter {
            location_id: Some(gudang_b.id),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(val_gb.total_qty_base, dec!(30.0000));
    assert_eq!(val_gb.total_valuation, dec!(75000.00));
    assert_eq!(val_gb.items.len(), 1);
    let pack_conv = val_gb.items[0]
        .unit_conversions
        .iter()
        .find(|u| u.unit_symbol == "Pack")
        .unwrap();
    assert_eq!(pack_conv.whole_qty_in_unit, dec!(3));
    assert_eq!(pack_conv.unit_cost_in_unit, dec!(25000.00));

    // Stock Card full history at Toko Utama
    let sc_full = stock_card_report(
        &pool,
        StockCardFilter {
            product_id: prod.product.id,
            location_id: Some(toko_id),
            start_date: None,
            end_date: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(sc_full.opening_balance, dec!(0));
    assert_eq!(sc_full.closing_balance, dec!(40.0000));
    assert_eq!(sc_full.movements.len(), 5);
    assert_eq!(sc_full.movements[0].balance, dec!(100.0000));
    assert!(sc_full.movements[0].reference_number.starts_with("REC-"));
    assert_eq!(sc_full.movements[1].balance, dec!(70.0000));
    assert!(sc_full.movements[1].reference_number.starts_with("TRF-"));
    assert_eq!(sc_full.movements[2].balance, dec!(45.0000));
    assert!(sc_full.movements[2].reference_number.starts_with("INV-"));
    assert_eq!(sc_full.movements[3].balance, dec!(50.0000));
    assert!(sc_full.movements[3].reference_number.starts_with("ADJ-"));
    assert_eq!(sc_full.movements[4].balance, dec!(40.0000));

    // Stock Card with start_date mid_cutoff -> opening_balance == 70, closing_balance == 40
    let sc_mid = stock_card_report(
        &pool,
        StockCardFilter {
            product_id: prod.product.id,
            location_id: Some(toko_id),
            start_date: Some(mid_cutoff),
            end_date: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(sc_mid.opening_balance, dec!(70.0000));
    assert_eq!(sc_mid.closing_balance, dec!(40.0000));
    assert_eq!(sc_mid.movements.len(), 3);

    teardown_test_db(pool, profile, db_name).await;
}

#[tokio::test]
async fn test_3_low_stock_expiry_and_aging_ar_ap_reports() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let loc_id = get_default_location_id(&pool).await;

    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Farmasi".to_string(),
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
    let u_pack = unit_create(
        &pool,
        UnitInput {
            name: "Pack".to_string(),
            symbol: "Pack".to_string(),
            measurement_type: "PACKAGING".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    // Critical min stock (min 10, rop 20, qty 5)
    let (p_crit, p_crit_pcs, _) = seed_product_with_pack(
        &pool,
        cat.id,
        u_pcs.id,
        u_pack.id,
        "CRIT-01",
        "Vitamin C",
        dec!(1000),
        dec!(9500),
        dec!(10),
        dec!(20),
    )
    .await;

    // Reorder point (min 5, rop 20, qty 15)
    let (p_rop, p_rop_pcs, _) = seed_product_with_pack(
        &pool,
        cat.id,
        u_pcs.id,
        u_pack.id,
        "ROP-01",
        "Paracetamol",
        dec!(2000),
        dec!(19000),
        dec!(5),
        dec!(20),
    )
    .await;

    // OK stock (min 5, rop 10, qty 50)
    let (p_ok, p_ok_pcs, _) = seed_product_with_pack(
        &pool,
        cat.id,
        u_pcs.id,
        u_pack.id,
        "OK-01",
        "Masker",
        dec!(3000),
        dec!(28000),
        dec!(5),
        dec!(10),
    )
    .await;

    let today = Utc::now().date_naive();

    // Seed expired (-2d), expiring soon (+10d), and far future (+90d) batches
    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("Lab".to_string()),
            supplier_contact: None,
            location_id: loc_id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(5000),
            notes: None,
            items: vec![
                StockReceiptItemInput {
                    product_id: p_crit.product.id,
                    product_unit_id: p_crit_pcs.id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(5),
                    unit_cost_input: dec!(500),
                    batch_number: "EXP-PAST".to_string(),
                    expiry_date: Some(today - Duration::days(2)),
                },
                StockReceiptItemInput {
                    product_id: p_rop.product.id,
                    product_unit_id: p_rop_pcs.id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(15),
                    unit_cost_input: dec!(1000),
                    batch_number: "EXP-SOON".to_string(),
                    expiry_date: Some(today + Duration::days(10)),
                },
                StockReceiptItemInput {
                    product_id: p_ok.product.id,
                    product_unit_id: p_ok_pcs.id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(50),
                    unit_cost_input: dec!(1500),
                    batch_number: "EXP-FAR".to_string(),
                    expiry_date: Some(today + Duration::days(90)),
                },
            ],
        },
        admin_id,
    )
    .await
    .unwrap();

    let low_exp = low_stock_expiry_report(
        &pool,
        LowStockExpiryFilter {
            expiry_days: Some(30),
            include_expired: Some(true),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(low_exp.critical_count, 1);
    assert_eq!(low_exp.reorder_count, 1);
    assert_eq!(low_exp.low_stock_items.len(), 2);
    assert_eq!(low_exp.expired_batch_count, 1);
    assert_eq!(low_exp.expiring_soon_count, 1);
    assert_eq!(low_exp.expiring_batches.len(), 2); // EXP-FAR excluded
    assert_eq!(low_exp.expiring_batches[0].valuation_at_risk, dec!(2500.00)); // 5 * 500
    assert_eq!(low_exp.expiring_batches[1].valuation_at_risk, dec!(15000.00)); // 15 * 1000

    // Aging AR/AP: 5 buckets
    let issue_past = today - Duration::days(150);
    ar_ap_service::create_manual_ledger(
        &pool,
        ArApManualInput {
            ledger_type: "RECEIVABLE".to_string(),
            counterparty_name: "Cust Current".to_string(),
            counterparty_contact: None,
            issue_date: Some(issue_past),
            due_date: Some(today + Duration::days(5)),
            total_amount: dec!(10000),
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap();

    let l_1_30 = ar_ap_service::create_manual_ledger(
        &pool,
        ArApManualInput {
            ledger_type: "RECEIVABLE".to_string(),
            counterparty_name: "Cust 1-30".to_string(),
            counterparty_contact: None,
            issue_date: Some(issue_past),
            due_date: Some(today - Duration::days(10)),
            total_amount: dec!(20000),
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap();

    ar_ap_service::record_payment(
        &pool,
        ArApPaymentInput {
            ledger_id: l_1_30.id,
            amount: dec!(5000),
            payment_method: "TRANSFER".to_string(),
            reference_number: Some("TRF-999".to_string()),
            notes: Some("Cicilan 1".to_string()),
        },
        admin_id,
    )
    .await
    .unwrap();

    ar_ap_service::create_manual_ledger(
        &pool,
        ArApManualInput {
            ledger_type: "PAYABLE".to_string(),
            counterparty_name: "Supp 31-60".to_string(),
            counterparty_contact: None,
            issue_date: Some(issue_past),
            due_date: Some(today - Duration::days(45)),
            total_amount: dec!(30000),
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap();

    ar_ap_service::create_manual_ledger(
        &pool,
        ArApManualInput {
            ledger_type: "PAYABLE".to_string(),
            counterparty_name: "Supp 61-90".to_string(),
            counterparty_contact: None,
            issue_date: Some(issue_past),
            due_date: Some(today - Duration::days(75)),
            total_amount: dec!(40000),
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap();

    ar_ap_service::create_manual_ledger(
        &pool,
        ArApManualInput {
            ledger_type: "RECEIVABLE".to_string(),
            counterparty_name: "Cust >90".to_string(),
            counterparty_contact: None,
            issue_date: Some(issue_past),
            due_date: Some(today - Duration::days(120)),
            total_amount: dec!(50000),
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap();

    let aging = aging_ar_ap_report(
        &pool,
        AgingFilter {
            as_of_date: Some(today),
            ..Default::default()
        },
    )
    .await
    .unwrap();

    assert_eq!(aging.summary.current_amount, dec!(10000.00));
    assert_eq!(aging.summary.days_1_30, dec!(15000.00));
    assert_eq!(aging.summary.days_31_60, dec!(30000.00));
    assert_eq!(aging.summary.days_61_90, dec!(40000.00));
    assert_eq!(aging.summary.days_over_90, dec!(50000.00));
    assert_eq!(aging.summary.total_outstanding, dec!(145000.00));
    assert_eq!(aging.summary.receivable_outstanding, dec!(75000.00));
    assert_eq!(aging.summary.payable_outstanding, dec!(70000.00));
    assert_eq!(aging.payment_history.len(), 1);
    assert_eq!(aging.payment_history[0].amount, dec!(5000.00));

    teardown_test_db(pool, profile, db_name).await;
}

#[tokio::test]
async fn test_4_audit_trail_and_native_excel_export_all_7_reports() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let loc_id = get_default_location_id(&pool).await;

    // Trigger login audit log
    auth_service::login(
        &pool,
        LoginRequest {
            username: "admin".to_string(),
            password: "admin123".to_string(),
        },
    )
    .await
    .unwrap();

    // Update store settings -> records old_values/new_values audit log
    update_store_settings_service(
        &pool,
        admin_id,
        "admin",
        StoreSettingsInput {
            store_name: "LunaMart Nusantara".to_string(),
            store_address: Some("Jl. Merdeka No. 10".to_string()),
            store_phone: Some("021-5551234".to_string()),
            tax_rate_percent: dec!(11.00),
            currency_code: "IDR".to_string(),
            receipt_header: Some("Selamat Belanja".to_string()),
            receipt_footer: Some("Terima Kasih".to_string()),
            default_printer_config: None,
        },
    )
    .await
    .unwrap();

    // Seed product + receipt + sale for non-empty report exports
    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Umum".to_string(),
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
    let u_pack = unit_create(
        &pool,
        UnitInput {
            name: "Pack".to_string(),
            symbol: "Pack".to_string(),
            measurement_type: "PACKAGING".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let (prod, prod_pcs, _) = seed_product_with_pack(
        &pool,
        cat.id,
        u_pcs.id,
        u_pack.id,
        "ITEM-XL",
        "Teh Botol",
        dec!(5000),
        dec!(48000),
        dec!(20),
        dec!(30),
    )
    .await;

    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("Distributor".to_string()),
            supplier_contact: None,
            location_id: loc_id,
            payment_type: "CREDIT".to_string(),
            due_date: Some(Utc::now().date_naive() + Duration::days(14)),
            paid_amount: dec!(0),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod.product.id,
                product_unit_id: prod_pcs.id,
                unit_id: u_pcs.id,
                qty_input: dec!(15),
                unit_cost_input: dec!(3000),
                batch_number: "B-XL-1".to_string(),
                expiry_date: Some(Utc::now().date_naive() + Duration::days(10)),
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc_id,
            customer_name: None,
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod.product.id,
                product_unit_id: prod_pcs.id,
                unit_id: u_pcs.id,
                qty_input: dec!(5),
                unit_price: dec!(5000),
                discount_amount: dec!(0),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "CASH".to_string(),
                amount: dec!(27750),
                reference_number: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    // Assert Audit Trail filter
    let audit = audit_trail_report(
        &pool,
        AuditTrailFilter {
            entity_name: Some("store_settings".to_string()),
            action: Some("UPDATE".to_string()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(audit.total_count, 1);
    assert!(audit.items[0].old_values.is_some());
    assert!(audit.items[0].new_values.is_some());
    assert_eq!(
        audit.items[0].new_values.as_ref().unwrap()["store_name"],
        "LunaMart Nusantara"
    );

    // Export all 7 Excel reports
    let cases: Vec<(&str, serde_json::Value)> = vec![
        ("SALES", serde_json::json!({})),
        ("GROSS_PROFIT", serde_json::json!({})),
        ("INVENTORY_VALUATION", serde_json::json!({})),
        ("STOCK_CARD", serde_json::json!({ "product_id": prod.product.id })),
        ("LOW_STOCK_EXPIRY", serde_json::json!({ "expiry_days": 30 })),
        ("AGING_AR_AP", serde_json::json!({})),
        ("AUDIT_TRAIL", serde_json::json!({})),
    ];

    for (rtype, filter) in cases {
        let bytes = export_report_excel(&pool, rtype, filter)
            .await
            .unwrap_or_else(|e| panic!("Excel export failed for {}: {}", rtype, e));
        assert!(bytes.len() > 1000, "{} bytes too small", rtype);
        assert_eq!(&bytes[0..4], b"PK\x03\x04", "{} missing ZIP magic header", rtype);

        let entries = extract_zip_entry_names(&bytes);
        assert!(
            entries.contains(&"[Content_Types].xml".to_string()),
            "{} missing [Content_Types].xml",
            rtype
        );
        assert!(
            entries.contains(&"xl/workbook.xml".to_string()),
            "{} missing xl/workbook.xml",
            rtype
        );
        assert!(
            entries.contains(&"xl/worksheets/sheet1.xml".to_string()),
            "{} missing xl/worksheets/sheet1.xml",
            rtype
        );

        // Inspect sheet1.xml & sharedStrings.xml using python3 zipfile if available
        if let Ok(mut child) = std::process::Command::new("python3")
            .arg("-c")
            .arg(
                "import io, sys, zipfile\ndata = sys.stdin.buffer.read()\nzf = zipfile.ZipFile(io.BytesIO(data))\nprint(zf.read('xl/worksheets/sheet1.xml').decode('utf-8'))\nif 'xl/sharedStrings.xml' in zf.namelist(): print(zf.read('xl/sharedStrings.xml').decode('utf-8'))",
            )
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
        {
            use std::io::Write;
            if let Some(mut stdin) = child.stdin.take() {
                let _ = stdin.write_all(&bytes);
            }
            if let Ok(output) = child.wait_with_output() {
                if output.status.success() {
                    let xml_dump = String::from_utf8_lossy(&output.stdout);
                    assert!(
                        xml_dump.contains("LunaMart Nusantara"),
                        "{} missing store name banner in workbook XML",
                        rtype
                    );
                    if rtype == "AUDIT_TRAIL" {
                        assert!(
                            xml_dump.contains("<f>COUNTA("),
                            "AUDIT_TRAIL missing COUNTA formula"
                        );
                    } else {
                        assert!(
                            xml_dump.contains("<f>SUM("),
                            "{} missing SUM formula in sheet1.xml",
                            rtype
                        );
                    }
                }
            }
        }
    }

    // Invalid report type must fail with Validation error
    let bad = export_report_excel(&pool, "NON_EXISTENT", serde_json::json!({})).await;
    assert!(matches!(bad, Err(AppError::Validation(_))));

    teardown_test_db(pool, profile, db_name).await;
}

#[tokio::test]
async fn test_5_hardware_driver_fallback_lan_tcp_and_settings_validation() {
    // 1. Simulation fallback cases
    let res_none = print_receipt_text("Test", None).unwrap();
    assert!(res_none.success && res_none.simulated);

    let res_kick_none = kick_cash_drawer(None).unwrap();
    assert!(res_kick_none.success && res_kick_none.simulated);

    let unreachable_lan = PrinterConfig {
        interface_type: "LAN".to_string(),
        endpoint: "127.0.0.1:19999".to_string(),
        paper_width: 80,
        auto_cut: true,
        open_drawer: true,
        auto_print: true,
        baud_rate: None,
        drawer_pin: Some(0),
        drawer_mode: None,
        scanner_mode: None,
        scanner_port: None,
        scanner_baud_rate: None,
        printer_name: None,
        usb_serial: None,
    };
    let res_lan_fb = print_receipt_text("Test", Some(&unreachable_lan)).unwrap();
    assert!(res_lan_fb.success && res_lan_fb.simulated);

    let missing_serial = PrinterConfig {
        interface_type: "SERIAL".to_string(),
        endpoint: "/dev/ttyNONEXISTENT99".to_string(),
        paper_width: 58,
        auto_cut: false,
        open_drawer: true,
        auto_print: true,
        baud_rate: Some(115200),
        drawer_pin: Some(0),
        drawer_mode: None,
        scanner_mode: None,
        scanner_port: None,
        scanner_baud_rate: None,
        printer_name: None,
        usb_serial: None,
    };
    let res_ser_fb = kick_cash_drawer(Some(&missing_serial)).unwrap();
    assert!(res_ser_fb.success && res_ser_fb.simulated);

    let missing_usb = PrinterConfig {
        interface_type: "USB".to_string(),
        endpoint: "dead:beef".to_string(),
        paper_width: 80,
        auto_cut: true,
        open_drawer: true,
        auto_print: true,
        baud_rate: None,
        drawer_pin: Some(0),
        drawer_mode: None,
        scanner_mode: None,
        scanner_port: None,
        scanner_baud_rate: None,
        printer_name: None,
        usb_serial: None,
    };
    let res_usb_fb = print_receipt_text("Test", Some(&missing_usb)).unwrap();
    assert!(res_usb_fb.success && res_usb_fb.simulated);

    // 2. Live TCP loopback ESC/POS verification (Print + Pin 2 Kick + Pin 5 Kick)
    let listener = TcpListener::bind("127.0.0.1:0").expect("Bind ephemeral TCP listener");
    let addr = listener.local_addr().unwrap();
    let captured = Arc::new(std::sync::Mutex::new(Vec::<Vec<u8>>::new()));
    let captured_bg = Arc::clone(&captured);

    let handle = thread::spawn(move || {
        for _ in 0..3 {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut buf = Vec::new();
                let _ = stream.read_to_end(&mut buf);
                captured_bg.lock().unwrap().push(buf);
            }
        }
    });

    let mut lan_cfg = PrinterConfig {
        interface_type: "LAN".to_string(),
        endpoint: addr.to_string(),
        paper_width: 80,
        auto_cut: true,
        open_drawer: true,
        auto_print: true,
        baud_rate: None,
        drawer_pin: Some(0),
        drawer_mode: None,
        scanner_mode: None,
        scanner_port: None,
        scanner_baud_rate: None,
        printer_name: None,
        usb_serial: None,
    };

    let live_print = print_receipt_text("LUNAPOS LIVE RECEIPT", Some(&lan_cfg)).unwrap();
    assert!(live_print.success);
    assert!(!live_print.simulated, "Live LAN TCP print must not simulate");

    let live_kick_pin2 = kick_cash_drawer(Some(&lan_cfg)).unwrap();
    assert!(live_kick_pin2.success);
    assert!(!live_kick_pin2.simulated, "Live Pin 2 kick must not simulate");

    lan_cfg.drawer_pin = Some(1);
    let live_kick_pin5 = kick_cash_drawer(Some(&lan_cfg)).unwrap();
    assert!(live_kick_pin5.success);
    assert!(!live_kick_pin5.simulated, "Live Pin 5 kick must not simulate");

    handle.join().unwrap();

    let packets = captured.lock().unwrap();
    assert_eq!(packets.len(), 3);
    assert!(packets[0].starts_with(&[0x1B, 0x40]));
    assert!(packets[0].ends_with(&[0x1D, 0x56, 0x00]));
    assert_eq!(packets[1], vec![0x1B, 0x70, 0x00, 0x19, 0xFA]);
    assert_eq!(packets[2], vec![0x1B, 0x70, 0x01, 0x19, 0xFA]);

    // 3. Store settings validation & audit log verification
    let (pool, profile, db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;

    let err_empty_name = update_store_settings_service(
        &pool,
        admin_id,
        "admin",
        StoreSettingsInput {
            store_name: "   ".to_string(),
            store_address: None,
            store_phone: None,
            tax_rate_percent: dec!(11),
            currency_code: "IDR".to_string(),
            receipt_header: None,
            receipt_footer: None,
            default_printer_config: None,
        },
    )
    .await;
    assert!(matches!(err_empty_name, Err(AppError::Validation(_))));

    let err_bad_tax_high = update_store_settings_service(
        &pool,
        admin_id,
        "admin",
        StoreSettingsInput {
            store_name: "Valid Store".to_string(),
            store_address: None,
            store_phone: None,
            tax_rate_percent: dec!(101),
            currency_code: "IDR".to_string(),
            receipt_header: None,
            receipt_footer: None,
            default_printer_config: None,
        },
    )
    .await;
    assert!(matches!(err_bad_tax_high, Err(AppError::Validation(_))));

    let err_bad_tax_neg = update_store_settings_service(
        &pool,
        admin_id,
        "admin",
        StoreSettingsInput {
            store_name: "Valid Store".to_string(),
            store_address: None,
            store_phone: None,
            tax_rate_percent: dec!(-0.5),
            currency_code: "IDR".to_string(),
            receipt_header: None,
            receipt_footer: None,
            default_printer_config: None,
        },
    )
    .await;
    assert!(matches!(err_bad_tax_neg, Err(AppError::Validation(_))));

    let updated = update_store_settings_service(
        &pool,
        admin_id,
        "admin",
        StoreSettingsInput {
            store_name: "Toko Maju Jaya".to_string(),
            store_address: Some("Jl. Sudirman 88".to_string()),
            store_phone: Some("08123456789".to_string()),
            tax_rate_percent: dec!(12.50),
            currency_code: "idr".to_string(),
            receipt_header: Some("Header Baru".to_string()),
            receipt_footer: Some("Footer Baru".to_string()),
            default_printer_config: Some(serde_json::to_value(&lan_cfg).unwrap()),
        },
    )
    .await
    .unwrap();

    assert_eq!(updated.store_name, "Toko Maju Jaya");
    assert_eq!(updated.tax_rate_percent, dec!(12.50));
    assert_eq!(updated.currency_code, "IDR");

    let audit = audit_trail_report(
        &pool,
        AuditTrailFilter {
            entity_name: Some("store_settings".to_string()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(audit.total_count, 1);
    assert_eq!(audit.items[0].action, "UPDATE");

    // Pre-rounding out-of-range tax_rate_percent must be rejected before .round_dp(2)
    let err_tax_neg_eps = update_store_settings_service(
        &pool,
        admin_id,
        "admin",
        StoreSettingsInput {
            store_name: "Valid Store".to_string(),
            store_address: None,
            store_phone: None,
            tax_rate_percent: dec!(-0.004),
            currency_code: "IDR".to_string(),
            receipt_header: None,
            receipt_footer: None,
            default_printer_config: None,
        },
    )
    .await;
    assert!(matches!(err_tax_neg_eps, Err(AppError::Validation(_))));

    let err_tax_high_eps = update_store_settings_service(
        &pool,
        admin_id,
        "admin",
        StoreSettingsInput {
            store_name: "Valid Store".to_string(),
            store_address: None,
            store_phone: None,
            tax_rate_percent: dec!(100.004),
            currency_code: "IDR".to_string(),
            receipt_header: None,
            receipt_footer: None,
            default_printer_config: None,
        },
    )
    .await;
    assert!(matches!(err_tax_high_eps, Err(AppError::Validation(_))));

    teardown_test_db(pool, profile, db_name).await;
}

#[tokio::test]
async fn test_6_audit_trail_excel_truncation_and_filter_validation() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;

    // Insert audit_logs row with >32,767 char JSON payloads including multibyte UTF-8 characters
    let huge_ascii = "X".repeat(36_000);
    let huge_utf8 = format!("{}é🔥{}", "A".repeat(32_734), "B".repeat(500));
    let huge_meta = "M".repeat(35_000);

    sqlx::query(
        r#"
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id, old_values, new_values, metadata)
        VALUES ($1, 'admin', 'UPDATE', 'products', 'bulk-1', $2, $3, $4)
        "#,
    )
    .bind(admin_id)
    .bind(serde_json::json!({ "old_blob": huge_ascii }))
    .bind(serde_json::json!({ "new_blob": huge_utf8 }))
    .bind(serde_json::json!({ "meta_blob": huge_meta }))
    .execute(&pool)
    .await
    .unwrap();

    let bytes = export_report_excel(&pool, "AUDIT_TRAIL", serde_json::json!({}))
        .await
        .expect("AUDIT_TRAIL Excel export with >32k JSON payload must succeed via truncation");
    assert_eq!(&bytes[0..4], b"PK\x03\x04");

    // Verify with python3 zipfile & XML ElementTree that workbook XML is valid and truncated properly
    if let Ok(mut child) = std::process::Command::new("python3")
        .arg("-c")
        .arg(
            "import io, sys, zipfile, xml.etree.ElementTree as ET\ndata = sys.stdin.buffer.read()\nzf = zipfile.ZipFile(io.BytesIO(data))\nassert zf.testzip() is None\nss = zf.read('xl/sharedStrings.xml').decode('utf-8')\nroot = ET.fromstring(ss)\ntexts = [''.join(si.itertext()) for si in root]\nassert any(t.endswith('...[truncated]') for t in texts)\nassert all(len(t) <= 32750 for t in texts)",
        )
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
    {
        use std::io::Write;
        if let Some(mut stdin) = child.stdin.take() {
            let _ = stdin.write_all(&bytes);
        }
        let output = child.wait_with_output().unwrap();
        assert!(
            output.status.success(),
            "Python XML validation failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    // Malformed filter payloads must return AppError::Validation rather than silently falling back
    let bad_sales = export_report_excel(
        &pool,
        "SALES",
        serde_json::json!({ "start_date": "2026-01-01", "location_id": Uuid::new_v4() }),
    )
    .await;
    assert!(matches!(bad_sales, Err(AppError::Validation(_))));

    let bad_gp = export_report_excel(
        &pool,
        "GROSS_PROFIT",
        serde_json::json!({ "end_date": "not-a-timestamp" }),
    )
    .await;
    assert!(matches!(bad_gp, Err(AppError::Validation(_))));

    let bad_val = export_report_excel(
        &pool,
        "INVENTORY_VALUATION",
        serde_json::json!({ "location_id": "not-a-uuid" }),
    )
    .await;
    assert!(matches!(bad_val, Err(AppError::Validation(_))));

    let bad_low = export_report_excel(
        &pool,
        "LOW_STOCK_EXPIRY",
        serde_json::json!({ "expiry_days": "thirty" }),
    )
    .await;
    assert!(matches!(bad_low, Err(AppError::Validation(_))));

    let bad_aging = export_report_excel(
        &pool,
        "AGING_AR_AP",
        serde_json::json!({ "as_of_date": "invalid-date" }),
    )
    .await;
    assert!(matches!(bad_aging, Err(AppError::Validation(_))));

    let bad_audit = export_report_excel(
        &pool,
        "AUDIT_TRAIL",
        serde_json::json!({ "limit": "all" }),
    )
    .await;
    assert!(matches!(bad_audit, Err(AppError::Validation(_))));

    teardown_test_db(pool, profile, db_name).await;
}

#[tokio::test]
async fn test_7_low_stock_location_scope_and_expiry_days_clamp() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let loc1 = get_default_location_id(&pool).await;

    let loc2 = location_create(
        &pool,
        StorageLocationInput {
            name: "Gudang Cabang".to_string(),
            location: "Cabang 1".to_string(),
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
            name: "Umum".to_string(),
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
    let u_pack = unit_create(
        &pool,
        UnitInput {
            name: "Pack".to_string(),
            symbol: "Pack".to_string(),
            measurement_type: "PACKAGING".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    // Product A: 0 in loc1, 25 in loc2 (min=10, rop=20)
    let (prod_a, prod_a_pcs, _) = seed_product_with_pack(
        &pool,
        cat.id,
        u_pcs.id,
        u_pack.id,
        "LOC-A",
        "Produk A",
        dec!(1000),
        dec!(9500),
        dec!(10),
        dec!(20),
    )
    .await;

    // Product B: 30 in loc1, 0 in loc2 (min=10, rop=20)
    let (prod_b, prod_b_pcs, _) = seed_product_with_pack(
        &pool,
        cat.id,
        u_pcs.id,
        u_pack.id,
        "LOC-B",
        "Produk B",
        dec!(1000),
        dec!(9500),
        dec!(10),
        dec!(20),
    )
    .await;

    let far_expiry = Utc::now().date_naive() + Duration::days(3650);

    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("Supp Loc2".to_string()),
            supplier_contact: None,
            location_id: loc2.id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(25000),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod_a.product.id,
                product_unit_id: prod_a_pcs.id,
                unit_id: u_pcs.id,
                qty_input: dec!(25),
                unit_cost_input: dec!(1000),
                batch_number: "B-LOCA-2".to_string(),
                expiry_date: Some(far_expiry),
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("Supp Loc1".to_string()),
            supplier_contact: None,
            location_id: loc1,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(30000),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod_b.product.id,
                product_unit_id: prod_b_pcs.id,
                unit_id: u_pcs.id,
                qty_input: dec!(30),
                unit_cost_input: dec!(1000),
                batch_number: "B-LOCB-1".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    // Global (location_id = None): both products have total >= 25 > rop 20 -> 0 alerts
    let global_rep = low_stock_expiry_report(&pool, LowStockExpiryFilter::default())
        .await
        .unwrap();
    assert!(global_rep.low_stock_items.is_empty());

    // Scoped to loc1: Product A has 0 in loc1 -> flagged as CRITICAL_MIN_STOCK; Product B has 30 -> excluded
    let loc1_rep = low_stock_expiry_report(
        &pool,
        LowStockExpiryFilter {
            location_id: Some(loc1),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(loc1_rep.low_stock_items.len(), 1);
    assert_eq!(loc1_rep.low_stock_items[0].sku, "LOC-A");
    assert_eq!(loc1_rep.low_stock_items[0].current_qty_base, dec!(0));
    assert_eq!(loc1_rep.low_stock_items[0].alert_level, "CRITICAL_MIN_STOCK");

    // Scoped to loc2: Product B has 0 in loc2 -> flagged; Product A has 25 -> excluded
    let loc2_rep = low_stock_expiry_report(
        &pool,
        LowStockExpiryFilter {
            location_id: Some(loc2.id),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(loc2_rep.low_stock_items.len(), 1);
    assert_eq!(loc2_rep.low_stock_items[0].sku, "LOC-B");
    assert_eq!(loc2_rep.low_stock_items[0].current_qty_base, dec!(0));
    assert_eq!(loc2_rep.low_stock_items[0].alert_level, "CRITICAL_MIN_STOCK");

    // Extreme expiry_days = i32::MAX must clamp cleanly without PostgreSQL timestamp overflow
    let max_exp_rep = low_stock_expiry_report(
        &pool,
        LowStockExpiryFilter {
            expiry_days: Some(i32::MAX),
            ..Default::default()
        },
    )
    .await
    .expect("expiry_days = i32::MAX must clamp cleanly");
    assert_eq!(max_exp_rep.expiring_batches.len(), 1);
    assert_eq!(max_exp_rep.expiring_batches[0].batch_number, "B-LOCA-2");

    // Negative expiry_days clamps to 0 without error
    let neg_exp_rep = low_stock_expiry_report(
        &pool,
        LowStockExpiryFilter {
            expiry_days: Some(-50),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert!(neg_exp_rep.expiring_batches.is_empty());

    teardown_test_db(pool, profile, db_name).await;
}

#[tokio::test]
async fn test_8_sales_report_search_consistency_across_dimensions() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let loc_id = get_default_location_id(&pool).await;

    let cat_a = category_create(
        &pool,
        CategoryInput {
            name: "Kopi".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let cat_b = category_create(
        &pool,
        CategoryInput {
            name: "Kue".to_string(),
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
    let u_pack = unit_create(
        &pool,
        UnitInput {
            name: "Pack".to_string(),
            symbol: "Pack".to_string(),
            measurement_type: "PACKAGING".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let (p1, p1_pcs, _) = seed_product_with_pack(
        &pool,
        cat_a.id,
        u_pcs.id,
        u_pack.id,
        "SKU-ESP-99",
        "Espresso Double",
        dec!(10000),
        dec!(95000),
        dec!(5),
        dec!(10),
    )
    .await;
    let (p2, p2_pcs, _) = seed_product_with_pack(
        &pool,
        cat_b.id,
        u_pcs.id,
        u_pack.id,
        "SKU-BRW-88",
        "Brownies Coklat",
        dec!(20000),
        dec!(190000),
        dec!(5),
        dec!(10),
    )
    .await;

    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("Supp".to_string()),
            supplier_contact: None,
            location_id: loc_id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(100000),
            notes: None,
            items: vec![
                StockReceiptItemInput {
                    product_id: p1.product.id,
                    product_unit_id: p1_pcs.id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(10),
                    unit_cost_input: dec!(4000),
                    batch_number: "B-1".to_string(),
                    expiry_date: None,
                },
                StockReceiptItemInput {
                    product_id: p2.product.id,
                    product_unit_id: p2_pcs.id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(10),
                    unit_cost_input: dec!(8000),
                    batch_number: "B-2".to_string(),
                    expiry_date: None,
                },
            ],
        },
        admin_id,
    )
    .await
    .unwrap();

    let s1 = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc_id,
            customer_name: Some("Andi Wijaya".to_string()),
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: p1.product.id,
                product_unit_id: p1_pcs.id,
                unit_id: u_pcs.id,
                qty_input: dec!(1),
                unit_price: dec!(10000),
                discount_amount: dec!(0),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "CASH".to_string(),
                amount: dec!(11100),
                reference_number: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    let s2 = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc_id,
            customer_name: Some("Siti Rahma".to_string()),
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: p2.product.id,
                product_unit_id: p2_pcs.id,
                unit_id: u_pcs.id,
                qty_input: dec!(1),
                unit_price: dec!(20000),
                discount_amount: dec!(0),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "QRIS".to_string(),
                amount: dec!(22200),
                reference_number: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    // Searching by SKU, product name, customer name, and invoice number must match consistently across all 5 dimensions
    for (term, expected_sale_id, expected_sku, expected_net) in [
        ("SKU-ESP-99", s1.sale_id, "SKU-ESP-99", dec!(10000.00)),
        ("Espresso", s1.sale_id, "SKU-ESP-99", dec!(10000.00)),
        ("Andi Wijaya", s1.sale_id, "SKU-ESP-99", dec!(10000.00)),
        (s2.invoice_number.as_str(), s2.sale_id, "SKU-BRW-88", dec!(20000.00)),
    ] {
        let rep = sales_report(
            &pool,
            ReportFilter {
                search: Some(term.to_string()),
                ..Default::default()
            },
        )
        .await
        .unwrap();

        assert_eq!(rep.total_sales_count, 1, "search '{}'", term);
        assert_eq!(rep.total_net_sales, expected_net, "search '{}'", term);
        assert_eq!(rep.items.len(), 1, "search '{}'", term);
        assert_eq!(rep.items[0].sale_id, expected_sale_id, "search '{}'", term);
        assert_eq!(rep.by_product.len(), 1, "search '{}'", term);
        assert_eq!(rep.by_product[0].sku, expected_sku, "search '{}'", term);
        assert_eq!(rep.by_category.len(), 1, "search '{}'", term);
        assert_eq!(rep.by_cashier.len(), 1, "search '{}'", term);
        assert_eq!(rep.by_payment_method.len(), 1, "search '{}'", term);
    }

    teardown_test_db(pool, profile, db_name).await;
}

#[tokio::test]
async fn test_9_multi_item_invoice_filtered_sales_and_gross_profit_consistency() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin_id = get_admin_user_id(&pool).await;
    let loc_id = get_default_location_id(&pool).await;

    // Set 10.00% tax for clean exact math matching the multi-item scenario
    let cur_settings = sqlx::query_as::<_, lunapos_lib::models::auth::StoreSettings>(
        "SELECT * FROM store_settings LIMIT 1",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    update_store_settings_service(
        &pool,
        admin_id,
        "admin",
        StoreSettingsInput {
            store_name: cur_settings.store_name,
            store_address: cur_settings.store_address,
            store_phone: cur_settings.store_phone,
            tax_rate_percent: dec!(10.00),
            currency_code: cur_settings.currency_code,
            receipt_header: cur_settings.receipt_header,
            receipt_footer: cur_settings.receipt_footer,
            default_printer_config: cur_settings.default_printer_config,
        },
    )
    .await
    .unwrap();

    let cat_a = category_create(
        &pool,
        CategoryInput {
            name: "CatA".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let cat_b = category_create(
        &pool,
        CategoryInput {
            name: "CatB".to_string(),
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
    let u_pack = unit_create(
        &pool,
        UnitInput {
            name: "Pack".to_string(),
            symbol: "Pack".to_string(),
            measurement_type: "PACKAGING".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let (prod_a, prod_a_pcs, _) = seed_product_with_pack(
        &pool,
        cat_a.id,
        u_pcs.id,
        u_pack.id,
        "MULTI-A",
        "Product A",
        dec!(10000),
        dec!(100000),
        dec!(1),
        dec!(2),
    )
    .await;
    let (prod_b, prod_b_pcs, _) = seed_product_with_pack(
        &pool,
        cat_b.id,
        u_pcs.id,
        u_pack.id,
        "MULTI-B",
        "Product B",
        dec!(20000),
        dec!(200000),
        dec!(1),
        dec!(2),
    )
    .await;
    let (prod_c, prod_c_pcs, _) = seed_product_with_pack(
        &pool,
        cat_b.id,
        u_pcs.id,
        u_pack.id,
        "MULTI-C",
        "Product C",
        dec!(10000),
        dec!(100000),
        dec!(1),
        dec!(2),
    )
    .await;

    create_receipt(
        &pool,
        StockReceiptInput {
            location_id: loc_id,
            supplier_name: Some("Supplier Multi".to_string()),
            supplier_contact: None,
            payment_type: "CASH".to_string(),
            paid_amount: dec!(100000),
            due_date: None,
            notes: None,
            items: vec![
                StockReceiptItemInput {
                    product_id: prod_a.product.id,
                    product_unit_id: prod_a_pcs.id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(10),
                    unit_cost_input: dec!(4000),
                    batch_number: "MA-1".to_string(),
                    expiry_date: None,
                },
                StockReceiptItemInput {
                    product_id: prod_b.product.id,
                    product_unit_id: prod_b_pcs.id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(10),
                    unit_cost_input: dec!(9000),
                    batch_number: "MB-1".to_string(),
                    expiry_date: None,
                },
                StockReceiptItemInput {
                    product_id: prod_c.product.id,
                    product_unit_id: prod_c_pcs.id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(10),
                    unit_cost_input: dec!(4000),
                    batch_number: "MC-1".to_string(),
                    expiry_date: None,
                },
            ],
        },
        admin_id,
    )
    .await
    .unwrap();

    // Multi-item invoice:
    // Product A (10,000, COGS 4,000) + Product B (20,000, COGS 9,000)
    // invoice_discount = 3,000 -> net = 27,000 -> tax 10% = 2,700 -> grand_total = 29,700
    let multi_sale = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc_id,
            customer_name: Some("Pelanggan Multi".to_string()),
            customer_phone: None,
            invoice_discount: dec!(3000),
            due_date: None,
            notes: None,
            items: vec![
                PosCheckoutItemInput {
                    product_id: prod_a.product.id,
                    product_unit_id: prod_a_pcs.id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(1),
                    unit_price: dec!(10000),
                    discount_amount: dec!(0),
                },
                PosCheckoutItemInput {
                    product_id: prod_b.product.id,
                    product_unit_id: prod_b_pcs.id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(1),
                    unit_price: dec!(20000),
                    discount_amount: dec!(0),
                },
            ],
            payments: vec![PosPaymentInput {
                payment_method: "CASH".to_string(),
                amount: dec!(29700),
                reference_number: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    // 1. Check product_id = Some(prod_a) AND category_id = Some(cat_a) AND search = Some("Product A")
    for filter in [
        ReportFilter {
            product_id: Some(prod_a.product.id),
            ..Default::default()
        },
        ReportFilter {
            category_id: Some(cat_a.id),
            ..Default::default()
        },
        ReportFilter {
            search: Some("Product A".to_string()),
            ..Default::default()
        },
    ] {
        let sr = sales_report(&pool, filter.clone()).await.unwrap();
        assert_eq!(sr.total_sales_count, 1);
        assert_eq!(sr.total_gross_sales, dec!(10000.00));
        assert_eq!(sr.total_discount, dec!(1000.00));
        assert_eq!(sr.total_net_sales, dec!(9000.00));
        assert_eq!(sr.total_tax, dec!(900.00));
        assert_eq!(sr.total_grand_sales, dec!(9900.00));
        assert_eq!(sr.items.len(), 1);
        assert_eq!(sr.items[0].subtotal, dec!(10000.00));
        assert_eq!(sr.items[0].discount_amount, dec!(1000.00));
        assert_eq!(sr.items[0].net_sales, dec!(9000.00));
        assert_eq!(sr.items[0].tax_amount, dec!(900.00));
        assert_eq!(sr.items[0].grand_total, dec!(9900.00));
        assert_eq!(sr.by_product.len(), 1);
        assert_eq!(sr.by_product[0].gross_sales, dec!(10000.00));
        assert_eq!(sr.by_product[0].net_sales, dec!(9000.00));
        assert_eq!(sr.by_category.len(), 1);
        assert_eq!(sr.by_category[0].net_sales, dec!(9000.00));
        assert_eq!(sr.by_cashier.len(), 1);
        assert_eq!(sr.by_cashier[0].net_sales, dec!(9000.00));
        assert_eq!(sr.by_cashier[0].grand_total, dec!(9900.00));
        assert_eq!(sr.by_payment_method.len(), 1);
        assert_eq!(sr.by_payment_method[0].payment_method, "CASH");
        assert_eq!(sr.by_payment_method[0].total_amount, dec!(9900.00));

        let gp = gross_profit_report(&pool, filter).await.unwrap();
        assert_eq!(gp.total_sales_count, 1);
        assert_eq!(gp.total_gross_sales, dec!(10000.00));
        assert_eq!(gp.total_discount, dec!(1000.00));
        assert_eq!(gp.total_net_sales, dec!(9000.00));
        assert_eq!(gp.total_tax, dec!(900.00));
        assert_eq!(gp.total_cogs, dec!(4000.00));
        assert_eq!(gp.gross_profit, dec!(5000.00));
        assert_eq!(gp.gross_margin_percent, dec!(55.56));
        assert_eq!(gp.by_product.len(), 1);
        assert_eq!(gp.by_product[0].net_sales, dec!(9000.00));
        assert_eq!(gp.by_product[0].cogs_fifo, dec!(4000.00));
        assert_eq!(gp.by_category.len(), 1);
        assert_eq!(gp.by_category[0].net_sales, dec!(9000.00));
        assert_eq!(gp.by_category[0].cogs_fifo, dec!(4000.00));
        assert_eq!(gp.by_invoice.len(), 1);
        assert_eq!(gp.by_invoice[0].net_sales, dec!(9000.00));
        assert_eq!(gp.by_invoice[0].cogs_fifo, dec!(4000.00));
        assert_eq!(gp.by_invoice[0].gross_profit, dec!(5000.00));
    }

    // 2. Unfiltered and invoice-level search (invoice_number / customer_name) return full invoice
    for whole_filter in [
        ReportFilter::default(),
        ReportFilter {
            search: Some(multi_sale.invoice_number.clone()),
            ..Default::default()
        },
        ReportFilter {
            search: Some("Pelanggan Multi".to_string()),
            ..Default::default()
        },
    ] {
        let sr = sales_report(&pool, whole_filter.clone()).await.unwrap();
        assert_eq!(sr.total_sales_count, 1);
        assert_eq!(sr.total_gross_sales, dec!(30000.00));
        assert_eq!(sr.total_discount, dec!(3000.00));
        assert_eq!(sr.total_net_sales, dec!(27000.00));
        assert_eq!(sr.total_tax, dec!(2700.00));
        assert_eq!(sr.total_grand_sales, dec!(29700.00));
        assert_eq!(sr.by_product.len(), 2);
        assert_eq!(sr.by_category.len(), 2);
        assert_eq!(sr.by_cashier[0].net_sales, dec!(27000.00));
        assert_eq!(sr.by_payment_method[0].total_amount, dec!(29700.00));

        let gp = gross_profit_report(&pool, whole_filter).await.unwrap();
        assert_eq!(gp.total_gross_sales, dec!(30000.00));
        assert_eq!(gp.total_discount, dec!(3000.00));
        assert_eq!(gp.total_net_sales, dec!(27000.00));
        assert_eq!(gp.total_cogs, dec!(13000.00));
        assert_eq!(gp.gross_profit, dec!(14000.00));
        assert_eq!(gp.by_invoice[0].net_sales, dec!(27000.00));
        assert_eq!(gp.by_invoice[0].cogs_fifo, dec!(13000.00));
    }

    // 3. Fractional rounding + split-payment reconciliation:
    // Create a second invoice with 3 equal 10,000 items (subtotal 30,000),
    // invoice_discount = 100 -> net = 29,900 -> tax 10% = 2,990 -> grand_total = 32,890
    // Paid via QRIS 16,000 + CASH 16,890
    let frac_sale = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: loc_id,
            customer_name: None,
            customer_phone: None,
            invoice_discount: dec!(100),
            due_date: None,
            notes: None,
            items: vec![
                PosCheckoutItemInput {
                    product_id: prod_a.product.id,
                    product_unit_id: prod_a_pcs.id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(1),
                    unit_price: dec!(10000),
                    discount_amount: dec!(0),
                },
                PosCheckoutItemInput {
                    product_id: prod_b.product.id,
                    product_unit_id: prod_b_pcs.id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(1),
                    unit_price: dec!(10000),
                    discount_amount: dec!(0),
                },
                PosCheckoutItemInput {
                    product_id: prod_c.product.id,
                    product_unit_id: prod_c_pcs.id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(1),
                    unit_price: dec!(10000),
                    discount_amount: dec!(0),
                },
            ],
            payments: vec![
                PosPaymentInput {
                    payment_method: "QRIS".to_string(),
                    amount: dec!(16000),
                    reference_number: None,
                },
                PosPaymentInput {
                    payment_method: "CASH".to_string(),
                    amount: dec!(16890),
                    reference_number: None,
                },
            ],
        },
        admin_id,
    )
    .await
    .unwrap();

    // Filter to frac_sale by invoice_number, and also partition across each of the 3 products
    let whole_frac = sales_report(
        &pool,
        ReportFilter {
            search: Some(frac_sale.invoice_number.clone()),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(whole_frac.total_discount, dec!(100.00));
    assert_eq!(whole_frac.total_net_sales, dec!(29900.00));
    assert_eq!(whole_frac.total_tax, dec!(2990.00));
    assert_eq!(whole_frac.total_grand_sales, dec!(32890.00));
    let sum_prod_net: Decimal = whole_frac.by_product.iter().map(|r| r.net_sales).sum();
    assert_eq!(sum_prod_net, whole_frac.total_net_sales);

    let mut part_net = Decimal::ZERO;
    let mut part_disc = Decimal::ZERO;
    let mut part_tax = Decimal::ZERO;
    let mut part_grand = Decimal::ZERO;
    let mut part_pm = Decimal::ZERO;
    for pid in [prod_a.product.id, prod_b.product.id, prod_c.product.id] {
        let f = ReportFilter {
            search: Some(frac_sale.invoice_number.clone()),
            product_id: Some(pid),
            ..Default::default()
        };
        let sr = sales_report(&pool, f).await.unwrap();
        assert_eq!(sr.total_gross_sales - sr.total_discount, sr.total_net_sales);
        assert_eq!(sr.total_net_sales + sr.total_tax, sr.total_grand_sales);
        let pm_sum: Decimal = sr.by_payment_method.iter().map(|r| r.total_amount).sum();
        assert_eq!(pm_sum, sr.total_grand_sales);
        assert_eq!(sr.by_cashier[0].grand_total, sr.total_grand_sales);
        part_net += sr.total_net_sales;
        part_disc += sr.total_discount;
        part_tax += sr.total_tax;
        part_grand += sr.total_grand_sales;
        part_pm += pm_sum;
    }
    assert_eq!(part_disc, dec!(100.00));
    assert_eq!(part_net, dec!(29900.00));
    assert_eq!(part_tax, dec!(2990.00));
    assert_eq!(part_grand, dec!(32890.00));
    assert_eq!(part_pm, dec!(32890.00));

    teardown_test_db(pool, profile, db_name).await;
}

#[tokio::test]
async fn test_10_printer_auto_discovery_os_spooler_and_lan_probe() {
    // 1. Backward compatibility: legacy JSON without printer_name/usb_serial must parse cleanly
    let legacy_json = serde_json::json!({
        "interface_type": "USB",
        "endpoint": "04b8:0202",
        "paper_width": 80,
        "auto_cut": true,
        "open_drawer": true
    });
    let parsed_legacy = parse_printer_config(Some(&legacy_json)).expect("Legacy PrinterConfig must parse");
    assert_eq!(parsed_legacy.interface_type, "USB");
    assert_eq!(parsed_legacy.endpoint, "04b8:0202");
    assert!(parsed_legacy.printer_name.is_none());
    assert!(parsed_legacy.usb_serial.is_none());

    // 2. OS interface validation & queue name safety
    let os_cfg = PrinterConfig {
        interface_type: "OS".to_string(),
        endpoint: "NONEXISTENT_LUNAPOS_QUEUE_999".to_string(),
        paper_width: 80,
        auto_cut: true,
        open_drawer: true,
        auto_print: true,
        baud_rate: None,
        drawer_pin: Some(0),
        drawer_mode: Some("PRINTER_RJ11".to_string()),
        scanner_mode: Some("HID".to_string()),
        scanner_port: None,
        scanner_baud_rate: None,
        printer_name: Some("Epson TM-T82X (OS)".to_string()),
        usb_serial: None,
    };
    validate_printer_config(&os_cfg).expect("OS interface_type must be valid");

    // Non-existent OS printer queue must fall back cleanly to simulation without error/panic
    let os_print = print_receipt_text("TEST OS FALLBACK", Some(&os_cfg)).unwrap();
    assert!(os_print.success && os_print.simulated);
    let os_kick = kick_cash_drawer(Some(&os_cfg)).unwrap();
    assert!(os_kick.success && os_kick.simulated);

    assert!(validate_os_printer_queue_name("EPSON_TM_T82").is_ok());
    assert!(validate_os_printer_queue_name("-bad-flag").is_err());
    assert!(validate_os_printer_queue_name("   ").is_err());
    assert!(validate_os_printer_queue_name("bad\nqueue").is_err());

    // 3. USB printer classification helper
    assert!(is_likely_usb_printer(0x9999, true), "USB Printer Class 0x07 must match");
    assert!(is_likely_usb_printer(0x04b8, false), "Epson VID must match");
    assert!(!is_likely_usb_printer(0x046d, false), "Logitech HID without class 0x07 must not match");

    // 4. Subnet prefix parser & TCP probe against ephemeral listener
    assert_eq!(parse_subnet_prefix("192.168.1").unwrap(), [192, 168, 1]);
    assert_eq!(parse_subnet_prefix("10.0.5.").unwrap(), [10, 0, 5]);
    assert!(matches!(parse_subnet_prefix("192.168"), Err(AppError::Validation(_))));
    assert!(matches!(parse_subnet_prefix("999.168.1"), Err(AppError::Validation(_))));

    let bad_scan = scan_lan_printers(Some("invalid.subnet".to_string())).await;
    assert!(matches!(bad_scan, Err(AppError::Validation(_))));

    let listener = TcpListener::bind("127.0.0.1:0").expect("Bind loopback TCP probe listener");
    let open_addr = listener.local_addr().unwrap();
    assert!(probe_tcp_host(open_addr, std::time::Duration::from_millis(250)).await);
    drop(listener);
    assert!(!probe_tcp_host(open_addr, std::time::Duration::from_millis(150)).await);

    // 5. Device discovery runs cleanly without panicking in headless/dev environments
    let devices = list_available_devices();
    assert_eq!(devices.serial_ports.len(), devices.serial_port_details.len());
}
