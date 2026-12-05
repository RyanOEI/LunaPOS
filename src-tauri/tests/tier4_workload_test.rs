use std::sync::Arc;

use chrono::{Duration as ChronoDuration, NaiveDate, Utc};
use lunapos_lib::commands::settings_cmd::update_store_settings_service;
use lunapos_lib::db::init::initialize_database;
use lunapos_lib::error::AppError;
use lunapos_lib::models::ar_ap::*;
use lunapos_lib::models::auth::{DatabaseProfile, LoginRequest, StoreSettingsInput};
use lunapos_lib::models::inventory::*;
use lunapos_lib::models::master::*;
use lunapos_lib::models::pos::*;
use lunapos_lib::models::reports::*;
use lunapos_lib::services::excel_exporter::export_report_excel;
use lunapos_lib::services::master_service::*;
use lunapos_lib::services::report_service::*;
use lunapos_lib::services::warehouse_service::{
    create_adjustment, create_receipt, create_transfer, low_stock_alerts,
};
use lunapos_lib::services::{ar_ap_service, auth_service, pos_service};
use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use sqlx::postgres::PgConnectOptions;
use sqlx::{ConnectOptions, Connection, PgPool};
use tokio::sync::Barrier;
use tokio::time::{sleep, Duration};
use uuid::Uuid;

async fn setup_test_db() -> (PgPool, DatabaseProfile, String) {
    let test_db_name = format!("lunapos_test_t4_{}", Uuid::new_v4().simple());
    let profile = DatabaseProfile {
        id: Uuid::new_v4(),
        profile_name: "Test Tier 4 Profile".to_string(),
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

// ============================================================================
// Scenario 1: 14-Step Daily Store Lifecycle + Cash Change & Split Reconciliation
// ============================================================================
#[tokio::test]
async fn test_tier4_daily_store_lifecycle_and_cash_change_reconciliation() {
    let (pool, profile, db_name) = setup_test_db().await;

    // Step 1: Login via auth_service & update store profile
    let session = auth_service::login(
        &pool,
        LoginRequest {
            username: "admin".to_string(),
            password: "admin".to_string(),
        },
    )
    .await
    .expect("Admin login must succeed");
    let admin_id = session.user_id;
    let pos_loc_id = get_default_location_id(&pool).await;

    update_store_settings_service(
        &pool,
        admin_id,
        &session.username,
        StoreSettingsInput {
            store_name: "LunaPOS Mart Tier 4".to_string(),
            store_address: Some("Jl. Merdeka No. 10".to_string()),
            store_phone: Some("021-5550199".to_string()),
            currency_code: "IDR".to_string(),
            receipt_header: Some("Selamat Datang".to_string()),
            receipt_footer: Some("Terima Kasih".to_string()),
            default_printer_config: None,
        },
    )
    .await
    .expect("Store settings update must succeed");

    // Step 2: Master data setup (Category, Units Pcs/Box, multi-unit Products)
    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Sembako T4".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Piece T4".to_string(),
            symbol: "Pcs".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let u_box = unit_create(
        &pool,
        UnitInput {
            name: "Box T4".to_string(),
            symbol: "Box".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let prod_a = product_create(
        &pool,
        ProductCreateInput {
            sku: "T4-BERAS-5KG".to_string(),
            name: "Beras Premium 5Kg".to_string(),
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
                    barcode: Some("899000100001".to_string()),
                    selling_price: dec!(65000),
                    is_base_unit: true,
                },
                ProductUnitInput {
                    id: None,
                    from_unit_id: u_box.id,
                    to_unit_id: u_pcs.id,
                    conversion_factor: dec!(5),
                    barcode: Some("899000100002".to_string()),
                    selling_price: dec!(315000),
                    is_base_unit: false,
                },
            ],
        },
    )
    .await
    .unwrap();
    let prod_a_pcs = prod_a.units.iter().find(|u| u.is_base_unit).unwrap().clone();
    let prod_a_box = prod_a.units.iter().find(|u| !u.is_base_unit).unwrap().clone();

    let prod_b = product_create(
        &pool,
        ProductCreateInput {
            sku: "T4-GULA-1KG".to_string(),
            name: "Gula Pasir 1Kg".to_string(),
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
                selling_price: dec!(17500),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();
    let prod_b_pcs = prod_b.units[0].clone();

    // Step 3: Multi-item Stock Receipt with PARTIAL payment -> creates PAYABLE ledger
    // 4 Box (= 20 Pcs) Beras @ 250,000/Box (50,000/Pcs) = 1,000,000
    // 30 Pcs Gula @ 12,000/Pcs = 360,000
    // Total receipt = 1,360,000; paid 500,000 -> AP remaining = 860,000
    let receipt = create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("PT Distributor Nusantara".to_string()),
            supplier_contact: Some("08123456789".to_string()),
            location_id: pos_loc_id,
            payment_type: "PARTIAL".to_string(),
            due_date: Some(Utc::now().date_naive() + ChronoDuration::days(14)),
            paid_amount: dec!(500000),
            notes: Some("Morning stock receipt".to_string()),
            items: vec![
                StockReceiptItemInput {
                    product_id: prod_a.product.id,
                    product_unit_id: prod_a_box.id,
                    unit_id: u_box.id,
                    qty_input: dec!(4),
                    unit_cost_input: dec!(250000),
                    line_total_input: None,
                    batch_number: "LOT-BERAS-01".to_string(),
                    expiry_date: None,
                },
                StockReceiptItemInput {
                    product_id: prod_b.product.id,
                    product_unit_id: prod_b_pcs.id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(30),
                    unit_cost_input: dec!(12000),
                    line_total_input: None,
                    batch_number: "LOT-GULA-01".to_string(),
                    expiry_date: Some(Utc::now().date_naive() + ChronoDuration::days(180)),
                },
            ],
        },
        admin_id,
    )
    .await
    .unwrap();
    assert_eq!(receipt.total_amount, dec!(1360000.00));
    let ap_ledger_id = receipt
        .ledger_id
        .expect("PARTIAL receipt must create PAYABLE ledger");

    // Step 4: Cash Sale #1 with non-zero change (tax-inclusive pricing)
    // 2 Pcs Beras @ 65,000 = 130,000; cash tendered 150,000 -> change 20,000
    let sale1 = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: pos_loc_id,
            customer_name: Some("Pelanggan Tunai".to_string()),
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod_a.product.id,
                product_unit_id: prod_a_pcs.id,
                unit_id: u_pcs.id,
                qty_input: dec!(2),
                unit_price: dec!(65000),
                discount_amount: dec!(0),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "CASH".to_string(),
                amount: dec!(150000),
                reference_number: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();
    assert_eq!(sale1.grand_total, dec!(130000.00));
    assert_eq!(sale1.change_amount, dec!(20000.00));

    // Step 5: Split Payment Sale #2 (multi-item) with CASH change + QRIS
    // Item 1: 1 Pcs Beras @ 65,000; Item 2: 3 Pcs Gula @ 17,500 = 52,500
    // Subtotal / Grand Total = 117,500
    // Paid: QRIS 100,000 + CASH tendered 50,000 (total 150,000 -> change 32,500, net cash = 17,500)
    let sale2 = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: pos_loc_id,
            customer_name: Some("Pelanggan Split".to_string()),
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![
                PosCheckoutItemInput {
                    product_id: prod_a.product.id,
                    product_unit_id: prod_a_pcs.id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(1),
                    unit_price: dec!(65000),
                    discount_amount: dec!(0),
                },
                PosCheckoutItemInput {
                    product_id: prod_b.product.id,
                    product_unit_id: prod_b_pcs.id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(3),
                    unit_price: dec!(17500),
                    discount_amount: dec!(0),
                },
            ],
            payments: vec![
                PosPaymentInput {
                    payment_method: "QRIS".to_string(),
                    amount: dec!(100000),
                    reference_number: Some("QRIS-T4-01".to_string()),
                },
                PosPaymentInput {
                    payment_method: "CASH".to_string(),
                    amount: dec!(50000),
                    reference_number: None,
                },
            ],
        },
        admin_id,
    )
    .await
    .unwrap();
    assert_eq!(sale2.grand_total, dec!(117500.00));
    assert_eq!(sale2.change_amount, dec!(32500.00));

    // Verify receipt payments still preserve tendered CASH = 50,000 for receipt printing
    let sale2_detail = pos_service::get_sale_detail(&pool, sale2.sale_id).await.unwrap();
    let sale2_cash_row = sale2_detail
        .payments
        .iter()
        .find(|p| p.payment_method == "CASH")
        .unwrap();
    assert_eq!(sale2_cash_row.amount, dec!(50000.00));

    // Step 6: Verify Sales Report BEFORE Piutang sale:
    // Both Cash+Change and Split-Cash+Change must satisfy SUM(by_payment_method.total_amount) == total_grand_sales!
    let report_paid_only = sales_report(&pool, ReportFilter::default()).await.unwrap();
    assert_eq!(report_paid_only.total_sales_count, 2);
    assert_eq!(report_paid_only.total_grand_sales, dec!(247500.00));
    let pm_sum_paid: Decimal = report_paid_only
        .by_payment_method
        .iter()
        .map(|pm| pm.total_amount)
        .sum();
    assert_eq!(
        pm_sum_paid, report_paid_only.total_grand_sales,
        "SUM(by_payment_method.total_amount) must equal total_grand_sales even when change_amount > 0"
    );
    let cash_pm = report_paid_only
        .by_payment_method
        .iter()
        .find(|pm| pm.payment_method == "CASH")
        .unwrap();
    let qris_pm = report_paid_only
        .by_payment_method
        .iter()
        .find(|pm| pm.payment_method == "QRIS")
        .unwrap();
    // Net cash = (150,000 - 20,000) + (50,000 - 32,500) = 130,000 + 17,500 = 147,500
    assert_eq!(cash_pm.total_amount, dec!(147500.00));
    assert_eq!(qris_pm.total_amount, dec!(100000.00));

    // Step 7: Verify single-product filter on split-cash sale reconciles Hamilton item allocations
    let report_prod_b = sales_report(
        &pool,
        ReportFilter {
            product_id: Some(prod_b.product.id),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    let pm_sum_prod_b: Decimal = report_prod_b
        .by_payment_method
        .iter()
        .map(|pm| pm.total_amount)
        .sum();
    assert_eq!(pm_sum_prod_b, report_prod_b.total_grand_sales);

    // Step 8: Piutang Sale #3 (PARTIAL payment -> creates RECEIVABLE ledger)
    // 1 Box (= 5 Pcs) Beras @ 315,000 = 315,000; paid 115,000 CASH -> AR = 200,000
    let sale3 = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: pos_loc_id,
            customer_name: Some("Toko Bu Sari".to_string()),
            customer_phone: Some("08198765432".to_string()),
            invoice_discount: dec!(0),
            due_date: Some(Utc::now().date_naive() + ChronoDuration::days(7)),
            notes: Some("Piutang harian".to_string()),
            items: vec![PosCheckoutItemInput {
                product_id: prod_a.product.id,
                product_unit_id: prod_a_box.id,
                unit_id: u_box.id,
                qty_input: dec!(1),
                unit_price: dec!(315000),
                discount_amount: dec!(0),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "CASH".to_string(),
                amount: dec!(115000),
                reference_number: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();
    assert_eq!(sale3.payment_status, "PARTIAL");
    let ar_ledger_id = sale3
        .ledger_id
        .expect("PARTIAL sale must create RECEIVABLE ledger");

    // Step 9: Sale #4 (to be voided later): 2 Pcs Gula @ 17,500 = 35,000
    let sale4 = pos_service::checkout(
        &pool,
        PosCheckoutInput {
            location_id: pos_loc_id,
            customer_name: Some("Salah Input".to_string()),
            customer_phone: None,
            invoice_discount: dec!(0),
            due_date: None,
            notes: None,
            items: vec![PosCheckoutItemInput {
                product_id: prod_b.product.id,
                product_unit_id: prod_b_pcs.id,
                unit_id: u_pcs.id,
                qty_input: dec!(2),
                unit_price: dec!(17500),
                discount_amount: dec!(0),
            }],
            payments: vec![PosPaymentInput {
                payment_method: "CASH".to_string(),
                amount: dec!(40000),
                reference_number: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    // Step 10: Damage stock adjustment OUT: 1 Pcs Gula damaged
    create_adjustment(
        &pool,
        StockAdjustmentInput {
            location_id: pos_loc_id,
            reason: "Kemasan sobek".to_string(),
            notes: Some("Damage writeoff".to_string()),
            items: vec![StockAdjustmentItemInput {
                product_id: prod_b.product.id,
                product_unit_id: prod_b_pcs.id,
                unit_id: u_pcs.id,
                direction: "OUT".to_string(),
                qty_input: dec!(1),
                unit_cost_base: None,
                batch_number: Some("LOT-GULA-01".to_string()),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    // Step 11: Void Sale #4 -> restores 2 Pcs Gula back to LOT-GULA-01
    let void_res = pos_service::void_sale(
        &pool,
        sale4.sale_id,
        "Customer batal beli".to_string(),
        admin_id,
    )
    .await
    .unwrap();
    assert!(void_res.voided);

    // Step 12: Installment settlements on AP (860,000 -> pay 360,000 then 500,000) & AR (200,000 -> pay 75,000)
    let ap_p1 = ar_ap_service::record_payment(
        &pool,
        ArApPaymentInput {
            ledger_id: ap_ledger_id,
            amount: dec!(360000),
            payment_method: "TRANSFER".to_string(),
            reference_number: Some("TRF-AP-1".to_string()),
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap();
    assert_eq!(ap_p1.new_status, "PARTIAL");
    assert_eq!(ap_p1.remaining_amount, dec!(500000.00));

    let ap_p2 = ar_ap_service::record_payment(
        &pool,
        ArApPaymentInput {
            ledger_id: ap_ledger_id,
            amount: dec!(500000),
            payment_method: "TRANSFER".to_string(),
            reference_number: Some("TRF-AP-2".to_string()),
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap();
    assert_eq!(ap_p2.new_status, "PAID");
    assert_eq!(ap_p2.remaining_amount, dec!(0.00));

    let ar_p1 = ar_ap_service::record_payment(
        &pool,
        ArApPaymentInput {
            ledger_id: ar_ledger_id,
            amount: dec!(75000),
            payment_method: "CASH".to_string(),
            reference_number: None,
            notes: Some("Cicilan 1".to_string()),
        },
        admin_id,
    )
    .await
    .unwrap();
    assert_eq!(ar_p1.new_status, "PARTIAL");
    assert_eq!(ar_p1.remaining_amount, dec!(125000.00));

    // Step 13: Reconcile Gross Profit Report & Inventory Valuation Report
    // Completed sales:
    //   Sale 1: 2 Pcs Beras -> Net = 130,000, COGS = 2 * 50,000 = 100,000
    //   Sale 2: 1 Pcs Beras + 3 Pcs Gula -> Net = 117,500, COGS = 50,000 + 36,000 = 86,000
    //   Sale 3: 5 Pcs Beras -> Net = 315,000, COGS = 5 * 50,000 = 250,000
    // Total Net Sales = 562,500; Total COGS = 436,000; Gross Profit = 126,500
    let gp = gross_profit_report(&pool, ReportFilter::default())
        .await
        .unwrap();
    assert_eq!(gp.total_sales_count, 3);
    assert_eq!(gp.total_net_sales, dec!(562500.00));
    assert_eq!(gp.total_cogs, dec!(436000.00));
    assert_eq!(gp.gross_profit, dec!(126500.00));

    // Remaining inventory:
    //   Beras: 20 - (2 + 1 + 5) = 12 Pcs @ 50,000 = 600,000
    //   Gula:  30 - 3 - 2(voided) + 2(restored) - 1(damage) = 26 Pcs @ 12,000 = 312,000
    // Total valuation = 912,000.00
    let val = inventory_valuation_report(&pool, ReportFilter::default())
        .await
        .unwrap();
    assert_eq!(val.total_qty_base, dec!(38.0000));
    assert_eq!(val.total_valuation, dec!(912000.00));

    // Step 14: Export native .xlsx for key reports and verify OOXML structure
    for (rtype, filter_json) in [
        ("SALES", serde_json::json!({})),
        ("GROSS_PROFIT", serde_json::json!({})),
        ("INVENTORY_VALUATION", serde_json::json!({})),
        ("STOCK_CARD", serde_json::json!({ "product_id": prod_b.product.id })),
        ("AGING_AR_AP", serde_json::json!({})),
    ] {
        let xlsx_bytes = export_report_excel(&pool, rtype, filter_json)
            .await
            .unwrap_or_else(|e| panic!("Excel export {} failed: {:?}", rtype, e));
        assert!(
            xlsx_bytes.starts_with(b"PK\x03\x04"),
            "{} must be valid ZIP/XLSX",
            rtype
        );
        let entries = extract_zip_entry_names(&xlsx_bytes);
        assert!(entries.iter().any(|e| e == "xl/workbook.xml"));
        assert!(entries.iter().any(|e| e == "xl/worksheets/sheet1.xml"));
    }

    teardown_test_db(pool, profile, db_name).await;
}

// ============================================================================
// Scenario 2: Inflationary Multi-Batch Rush (20 Consecutive Checkouts)
// ============================================================================
#[tokio::test]
async fn test_tier4_inflationary_multi_batch_rush() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE username = 'admin'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let pos_loc_id = get_default_location_id(&pool).await;

    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Bahan Pokok Inflasi".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Sak T4".to_string(),
            symbol: "Sak".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let prod = product_create(
        &pool,
        ProductCreateInput {
            sku: "T4-SEMEN-50KG".to_string(),
            name: "Semen Portland 50Kg".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_pcs.id,
            min_stock_qty: dec!(10),
            min_stock_unit_id: u_pcs.id,
            reorder_point_qty: dec!(20),
            reorder_point_unit_id: u_pcs.id,
            units: vec![ProductUnitInput {
                id: None,
                from_unit_id: u_pcs.id,
                to_unit_id: u_pcs.id,
                conversion_factor: dec!(1),
                barcode: Some("899000300001".to_string()),
                selling_price: dec!(90000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();
    let pu = prod.units[0].clone();

    // Receive 3 inflationary batches in chronological order:
    // Batch 1: 40 @ 50,000 = 2,000,000
    // Batch 2: 50 @ 65,000 = 3,250,000
    // Batch 3: 60 @ 70,000 = 4,200,000
    // Total = 150 Sak
    for (batch_no, qty, cost) in [
        ("INF-B1", dec!(40), dec!(50000)),
        ("INF-B2", dec!(50), dec!(65000)),
        ("INF-B3", dec!(60), dec!(70000)),
    ] {
        create_receipt(
            &pool,
            StockReceiptInput {
                supplier_name: Some("Pabrik Semen".to_string()),
                supplier_contact: None,
                location_id: pos_loc_id,
                payment_type: "CASH".to_string(),
                due_date: None,
                paid_amount: qty * cost,
                notes: None,
                items: vec![StockReceiptItemInput {
                    product_id: prod.product.id,
                    product_unit_id: pu.id,
                    unit_id: u_pcs.id,
                    qty_input: qty,
                    unit_cost_input: cost,
                    line_total_input: None,
                    batch_number: batch_no.to_string(),
                    expiry_date: None,
                }],
            },
            admin_id,
        )
        .await
        .unwrap();
        sleep(Duration::from_millis(15)).await;
    }

    // 20 consecutive POS checkouts of 6 Sak each = 120 Sak depleted
    // Expected FIFO COGS: 40*50,000 + 50*65,000 + 30*70,000 = 2,000,000 + 3,250,000 + 2,100,000 = 7,350,000.00
    for i in 1..=20 {
        let res = pos_service::checkout(
            &pool,
            PosCheckoutInput {
                location_id: pos_loc_id,
                customer_name: Some(format!("Rush Buyer {}", i)),
                customer_phone: None,
                invoice_discount: dec!(0),
                due_date: None,
                notes: None,
                items: vec![PosCheckoutItemInput {
                    product_id: prod.product.id,
                    product_unit_id: pu.id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(6),
                    unit_price: dec!(90000),
                    discount_amount: dec!(0),
                }],
                payments: vec![PosPaymentInput {
                    payment_method: "CASH".to_string(),
                    amount: dec!(600000),
                    reference_number: None,
                }],
            },
            admin_id,
        )
        .await
        .unwrap();
        assert_eq!(res.payment_status, "PAID");
    }

    let gp = gross_profit_report(&pool, ReportFilter::default())
        .await
        .unwrap();
    assert_eq!(gp.total_sales_count, 20);
    assert_eq!(gp.total_net_sales, dec!(10800000.00));
    assert_eq!(gp.total_cogs, dec!(7350000.00));
    assert_eq!(gp.gross_profit, dec!(3450000.00));

    // Remaining: 30 Sak in INF-B3 @ 70,000 = 2,100,000.00
    let val = inventory_valuation_report(&pool, ReportFilter::default())
        .await
        .unwrap();
    assert_eq!(val.total_batches, 1);
    assert_eq!(val.total_qty_base, dec!(30.0000));
    assert_eq!(val.total_valuation, dec!(2100000.00));

    teardown_test_db(pool, profile, db_name).await;
}

// ============================================================================
// Scenario 3: 3-Location Transfer Chain, Chained 3-Tier UoM, Alerts & Stock Card
// ============================================================================
#[tokio::test]
async fn test_tier4_three_location_transfer_chain_and_stock_card() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE username = 'admin'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let store_c_id = get_default_location_id(&pool).await;

    let hub_a = location_create(
        &pool,
        StorageLocationInput {
            name: "Hub A Pusat".to_string(),
            location: "Kawasan Industri".to_string(),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let store_b = location_create(
        &pool,
        StorageLocationInput {
            name: "Store B Cabang".to_string(),
            location: "Cabang Barat".to_string(),
            description: None,
            is_default_pos: false,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    // 3-tier chained UoM: Pallet -> Dus (x10) -> Pcs (x12) => 1 Pallet = 120 Pcs
    let cat = category_create(
        &pool,
        CategoryInput {
            name: "Minuman T4".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Pcs T4 Chain".to_string(),
            symbol: "Pcs".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let u_dus = unit_create(
        &pool,
        UnitInput {
            name: "Dus T4 Chain".to_string(),
            symbol: "Dus".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let u_pal = unit_create(
        &pool,
        UnitInput {
            name: "Pallet T4 Chain".to_string(),
            symbol: "Plt".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    // Thresholds: min_stock = 1 Dus (12 Pcs), reorder_point = 3 Dus (36 Pcs)
    let prod = product_create(
        &pool,
        ProductCreateInput {
            sku: "T4-AIR-600ML".to_string(),
            name: "Air Mineral 600ml".to_string(),
            description: None,
            category_id: cat.id,
            base_unit_id: u_pcs.id,
            min_stock_qty: dec!(1),
            min_stock_unit_id: u_dus.id,
            reorder_point_qty: dec!(3),
            reorder_point_unit_id: u_dus.id,
            units: vec![
                ProductUnitInput {
                    id: None,
                    from_unit_id: u_pcs.id,
                    to_unit_id: u_pcs.id,
                    conversion_factor: dec!(1),
                    barcode: Some("899000400001".to_string()),
                    selling_price: dec!(3500),
                    is_base_unit: true,
                },
                ProductUnitInput {
                    id: None,
                    from_unit_id: u_dus.id,
                    to_unit_id: u_pcs.id,
                    conversion_factor: dec!(12),
                    barcode: Some("899000400002".to_string()),
                    selling_price: dec!(38000),
                    is_base_unit: false,
                },
                ProductUnitInput {
                    id: None,
                    from_unit_id: u_pal.id,
                    to_unit_id: u_dus.id,
                    conversion_factor: dec!(10),
                    barcode: Some("899000400003".to_string()),
                    selling_price: dec!(360000),
                    is_base_unit: false,
                },
            ],
        },
    )
    .await
    .unwrap();
    let pu_pcs = prod.units.iter().find(|u| u.from_unit_id == u_pcs.id).unwrap().clone();
    let pu_dus = prod.units.iter().find(|u| u.from_unit_id == u_dus.id).unwrap().clone();
    let pu_pal = prod.units.iter().find(|u| u.from_unit_id == u_pal.id).unwrap().clone();
    assert_eq!(pu_pal.factor_to_base, dec!(120.0000));

    // Initially 0 stock -> CRITICAL_MIN_STOCK alert
    let alerts_init = low_stock_alerts(&pool).await.unwrap();
    let alert_row = alerts_init
        .iter()
        .find(|a| a.product_id == prod.product.id)
        .expect("Product with 0 stock must appear in v_low_stock_alerts");
    assert_eq!(alert_row.alert_level, "CRITICAL_MIN_STOCK");

    // Receive 1 Pallet (= 120 Pcs) into Hub A @ 240,000 / Pallet (2,000 / Pcs)
    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("Pabrik Air".to_string()),
            supplier_contact: None,
            location_id: hub_a.id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(240000),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod.product.id,
                product_unit_id: pu_pal.id,
                unit_id: u_pal.id,
                qty_input: dec!(1),
                unit_cost_input: dec!(240000),
                line_total_input: None,
                batch_number: "CHAIN-LOT-01".to_string(),
                expiry_date: Some(NaiveDate::from_ymd_opt(2028, 12, 31).unwrap()),
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    // Total stock = 120 >= 36 -> cleared from v_low_stock_alerts
    let alerts_after_rcpt = low_stock_alerts(&pool).await.unwrap();
    assert!(
        !alerts_after_rcpt.iter().any(|a| a.product_id == prod.product.id),
        "Product above reorder point must clear from v_low_stock_alerts"
    );

    let hub_batch: InventoryBatch = sqlx::query_as(
        "SELECT * FROM inventory_batches WHERE product_id = $1 AND location_id = $2",
    )
    .bind(prod.product.id)
    .bind(hub_a.id)
    .fetch_one(&pool)
    .await
    .unwrap();

    // Transfer Hub A -> Store B: 5 Dus (60 Pcs)
    create_transfer(
        &pool,
        StockTransferInput {
            from_location_id: hub_a.id,
            to_location_id: store_b.id,
            notes: Some("Replenish Store B".to_string()),
            items: vec![StockTransferItemInput {
                product_id: prod.product.id,
                product_unit_id: pu_dus.id,
                unit_id: u_dus.id,
                qty_input: dec!(5),
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    // Transfer Store B -> Store C (default POS): 3 Dus (36 Pcs)
    create_transfer(
        &pool,
        StockTransferInput {
            from_location_id: store_b.id,
            to_location_id: store_c_id,
            notes: Some("Replenish Store C".to_string()),
            items: vec![StockTransferItemInput {
                product_id: prod.product.id,
                product_unit_id: pu_dus.id,
                unit_id: u_dus.id,
                qty_input: dec!(3),
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    // Verify preserved received_at, expiry_date, unit_cost_base at Store C
    let store_c_batch: InventoryBatch = sqlx::query_as(
        "SELECT * FROM inventory_batches WHERE product_id = $1 AND location_id = $2",
    )
    .bind(prod.product.id)
    .bind(store_c_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(store_c_batch.received_at, hub_batch.received_at);
    assert_eq!(store_c_batch.expiry_date, hub_batch.expiry_date);
    assert_eq!(store_c_batch.unit_cost_base, hub_batch.unit_cost_base);
    assert_eq!(store_c_batch.remaining_qty_base, dec!(36.0000));

    // Perform 10 sales + 1 void + 2 adjustments (total 19+ stock movements)
    for i in 0..10 {
        let sale = pos_service::checkout(
            &pool,
            PosCheckoutInput {
                location_id: store_c_id,
                customer_name: None,
                customer_phone: None,
                invoice_discount: dec!(0),
                due_date: None,
                notes: None,
                items: vec![PosCheckoutItemInput {
                    product_id: prod.product.id,
                    product_unit_id: pu_pcs.id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(3),
                    unit_price: dec!(3500),
                    discount_amount: dec!(0),
                }],
                payments: vec![PosPaymentInput {
                    payment_method: "CASH".to_string(),
                    amount: dec!(15000),
                    reference_number: None,
                }],
            },
            admin_id,
        )
        .await
        .unwrap();
        if i == 0 {
            pos_service::void_sale(&pool, sale.sale_id, "Test void".to_string(), admin_id)
                .await
                .unwrap();
        }
    }

    // Store C has 36 - 27 = 9 Pcs; Hub A has 60, Store B has 24 -> global = 93 Pcs.
    // Adjust OUT 60 at Hub A and 10 at Store B to drop global stock to 23 Pcs -> REORDER alert (12 < 23 <= 36)
    create_adjustment(
        &pool,
        StockAdjustmentInput {
            location_id: hub_a.id,
            reason: "Audit writeoff Hub A".to_string(),
            notes: None,
            items: vec![StockAdjustmentItemInput {
                product_id: prod.product.id,
                product_unit_id: pu_dus.id,
                unit_id: u_dus.id,
                direction: "OUT".to_string(),
                qty_input: dec!(5),
                unit_cost_base: None,
                batch_number: None,
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();
    create_adjustment(
        &pool,
        StockAdjustmentInput {
            location_id: store_b.id,
            reason: "Audit writeoff Store B".to_string(),
            notes: None,
            items: vec![StockAdjustmentItemInput {
                product_id: prod.product.id,
                product_unit_id: pu_pcs.id,
                unit_id: u_pcs.id,
                direction: "OUT".to_string(),
                qty_input: dec!(10),
                unit_cost_base: None,
                batch_number: None,
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    let alerts_reorder = low_stock_alerts(&pool).await.unwrap();
    let reorder_row = alerts_reorder
        .iter()
        .find(|a| a.product_id == prod.product.id)
        .expect("Product between min_stock and reorder_point must show REORDER_POINT");
    assert_eq!(reorder_row.current_qty_base, dec!(23.0000));
    assert_eq!(reorder_row.alert_level, "REORDER_POINT");

    // Reconcile global stock card running balance across all movements
    let card_global = stock_card_report(
        &pool,
        StockCardFilter {
            product_id: prod.product.id,
            location_id: None,
            start_date: None,
            end_date: None,
        },
    )
    .await
    .unwrap();
    assert!(card_global.movements.len() >= 18);
    assert_eq!(card_global.opening_balance, dec!(0));
    assert_eq!(card_global.closing_balance, dec!(23.0000));
    let mut running = card_global.opening_balance;
    for mv in &card_global.movements {
        running += mv.qty_in - mv.qty_out;
        assert_eq!(
            mv.balance, running,
            "Running balance mismatch on movement {}",
            mv.movement_id
        );
    }
    assert_eq!(running, card_global.closing_balance);

    // Reconcile Store C stock card specifically
    let card_c = stock_card_report(
        &pool,
        StockCardFilter {
            product_id: prod.product.id,
            location_id: Some(store_c_id),
            start_date: None,
            end_date: None,
        },
    )
    .await
    .unwrap();
    assert_eq!(card_c.closing_balance, dec!(9.0000));

    teardown_test_db(pool, profile, db_name).await;
}

// ============================================================================
// Scenario 4: Concurrent Multi-Worker Stress & Distinct-Source Batch Collision
// ============================================================================
#[tokio::test]
async fn test_tier4_concurrent_multi_worker_stress() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE username = 'admin'")
        .fetch_one(&pool)
        .await
        .unwrap();
    let loc_c_id = get_default_location_id(&pool).await;

    let loc_a = location_create(
        &pool,
        StorageLocationInput {
            name: "Source A T4".to_string(),
            location: "Gudang A".to_string(),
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
            name: "Source B T4".to_string(),
            location: "Gudang B".to_string(),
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
            name: "Stress Cat T4".to_string(),
            description: None,
            is_active: Some(true),
        },
    )
    .await
    .unwrap();
    let u_pcs = unit_create(
        &pool,
        UnitInput {
            name: "Unit Stress T4".to_string(),
            symbol: "Pcs".to_string(),
            measurement_type: "COUNT".to_string(),
            is_active: Some(true),
        },
    )
    .await
    .unwrap();

    let prod1 = product_create(
        &pool,
        ProductCreateInput {
            sku: "T4-STRESS-1".to_string(),
            name: "Stress Item 1".to_string(),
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
                barcode: Some("899000500001".to_string()),
                selling_price: dec!(10000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();
    let pu1 = prod1.units[0].clone();

    let prod2 = product_create(
        &pool,
        ProductCreateInput {
            sku: "T4-STRESS-2".to_string(),
            name: "Stress Item 2".to_string(),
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
                barcode: Some("899000500002".to_string()),
                selling_price: dec!(20000),
                is_base_unit: true,
            }],
        },
    )
    .await
    .unwrap();
    let pu2 = prod2.units[0].clone();

    // Part A: 15-worker Barrier-synchronized oversubscribed stock exhaustion
    // Seed 20 Pcs at loc_c_id; 15 workers each request 2 Pcs (30 requested vs 20 available)
    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("Supplier Stress".to_string()),
            supplier_contact: None,
            location_id: loc_c_id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(100000),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod1.product.id,
                product_unit_id: pu1.id,
                unit_id: u_pcs.id,
                qty_input: dec!(20),
                unit_cost_input: dec!(5000),
                line_total_input: None,
                batch_number: "STRESS-EXH-01".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    let barrier_15 = Arc::new(Barrier::new(15));
    let mut handles_15 = Vec::with_capacity(15);
    for _ in 0..15 {
        let p = pool.clone();
        let b = barrier_15.clone();
        let pu1_id = pu1.id;
        let prod1_id = prod1.product.id;
        let u_id = u_pcs.id;
        handles_15.push(tokio::spawn(async move {
            b.wait().await;
            pos_service::checkout(
                &p,
                PosCheckoutInput {
                    location_id: loc_c_id,
                    customer_name: None,
                    customer_phone: None,
                    invoice_discount: dec!(0),
                    due_date: None,
                    notes: None,
                    items: vec![PosCheckoutItemInput {
                        product_id: prod1_id,
                        product_unit_id: pu1_id,
                        unit_id: u_id,
                        qty_input: dec!(2),
                        unit_price: dec!(10000),
                        discount_amount: dec!(0),
                    }],
                    payments: vec![PosPaymentInput {
                        payment_method: "CASH".to_string(),
                        amount: dec!(25000),
                        reference_number: None,
                    }],
                },
                admin_id,
            )
            .await
        }));
    }

    let mut ok_count = 0usize;
    let mut err_count = 0usize;
    for h in handles_15 {
        match h.await.unwrap() {
            Ok(_) => ok_count += 1,
            Err(AppError::Validation(_)) => err_count += 1,
            Err(other) => panic!("Unexpected error under concurrency: {:?}", other),
        }
    }
    assert_eq!(ok_count, 10, "Exactly 10 of 15 workers must succeed on 20 units");
    assert_eq!(err_count, 5, "Exactly 5 workers must fail cleanly with insufficient stock");

    let rem_part_a: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(SUM(remaining_qty_base), 0) FROM inventory_batches WHERE product_id = $1 AND location_id = $2",
    )
    .bind(prod1.product.id)
    .bind(loc_c_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(rem_part_a, dec!(0.0000));

    // Part B: Concurrent create_transfer (7 units) vs pos_service::checkout (6 units) on 10 units
    create_receipt(
        &pool,
        StockReceiptInput {
            supplier_name: Some("Supplier Race".to_string()),
            supplier_contact: None,
            location_id: loc_c_id,
            payment_type: "CASH".to_string(),
            due_date: None,
            paid_amount: dec!(50000),
            notes: None,
            items: vec![StockReceiptItemInput {
                product_id: prod1.product.id,
                product_unit_id: pu1.id,
                unit_id: u_pcs.id,
                qty_input: dec!(10),
                unit_cost_input: dec!(5000),
                line_total_input: None,
                batch_number: "STRESS-RACE-01".to_string(),
                expiry_date: None,
            }],
        },
        admin_id,
    )
    .await
    .unwrap();

    let barrier_2 = Arc::new(Barrier::new(2));
    let p_t = pool.clone();
    let b_t = barrier_2.clone();
    let h_trf = tokio::spawn(async move {
        b_t.wait().await;
        create_transfer(
            &p_t,
            StockTransferInput {
                from_location_id: loc_c_id,
                to_location_id: loc_a.id,
                notes: None,
                items: vec![StockTransferItemInput {
                    product_id: prod1.product.id,
                    product_unit_id: pu1.id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(7),
                }],
            },
            admin_id,
        )
        .await
    });

    let p_c = pool.clone();
    let b_c = barrier_2.clone();
    let h_pos = tokio::spawn(async move {
        b_c.wait().await;
        pos_service::checkout(
            &p_c,
            PosCheckoutInput {
                location_id: loc_c_id,
                customer_name: None,
                customer_phone: None,
                invoice_discount: dec!(0),
                due_date: None,
                notes: None,
                items: vec![PosCheckoutItemInput {
                    product_id: prod1.product.id,
                    product_unit_id: pu1.id,
                    unit_id: u_pcs.id,
                    qty_input: dec!(6),
                    unit_price: dec!(10000),
                    discount_amount: dec!(0),
                }],
                payments: vec![PosPaymentInput {
                    payment_method: "CASH".to_string(),
                    amount: dec!(65000),
                    reference_number: None,
                }],
            },
            admin_id,
        )
        .await
    });

    let res_trf = h_trf.await.unwrap();
    let res_pos = h_pos.await.unwrap();
    // Exactly one of (transfer 7, checkout 6) can succeed on 10 units!
    assert_ne!(
        res_trf.is_ok(),
        res_pos.is_ok(),
        "Transfer 7 vs Checkout 6 on 10 units must produce exactly 1 winner and 1 rollback"
    );

    let rem_loc_c_b: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(SUM(remaining_qty_base), 0) FROM inventory_batches WHERE product_id = $1 AND location_id = $2",
    )
    .bind(prod1.product.id)
    .bind(loc_c_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    let expected_rem = if res_trf.is_ok() { dec!(3.0000) } else { dec!(4.0000) };
    assert_eq!(rem_loc_c_b, expected_rem);

    // Part C: Concurrent distinct-source same-batch_number transfer collision test (with reversed multi-item order!)
    // Seed identical batch_number "SHARED-LOT-99" for both prod1 and prod2 at loc_a and loc_b,
    // then transfer concurrently loc_a -> loc_c (prod1, prod2) and loc_b -> loc_c (prod2, prod1)
    for (loc_id, supplier) in [(loc_a.id, "Sup A"), (loc_b.id, "Sup B")] {
        create_receipt(
            &pool,
            StockReceiptInput {
                supplier_name: Some(supplier.to_string()),
                supplier_contact: None,
                location_id: loc_id,
                payment_type: "CASH".to_string(),
                due_date: None,
                paid_amount: dec!(100000),
                notes: None,
                items: vec![
                    StockReceiptItemInput {
                        product_id: prod1.product.id,
                        product_unit_id: pu1.id,
                        unit_id: u_pcs.id,
                        qty_input: dec!(5),
                        unit_cost_input: dec!(5000),
                        line_total_input: None,
                        batch_number: "SHARED-LOT-99".to_string(),
                        expiry_date: None,
                    },
                    StockReceiptItemInput {
                        product_id: prod2.product.id,
                        product_unit_id: pu2.id,
                        unit_id: u_pcs.id,
                        qty_input: dec!(5),
                        unit_cost_input: dec!(10000),
                        line_total_input: None,
                        batch_number: "SHARED-LOT-99".to_string(),
                        expiry_date: None,
                    },
                ],
            },
            admin_id,
        )
        .await
        .unwrap();
    }

    let barrier_col = Arc::new(Barrier::new(2));
    let p1 = pool.clone();
    let b1 = barrier_col.clone();
    let h1 = tokio::spawn(async move {
        b1.wait().await;
        create_transfer(
            &p1,
            StockTransferInput {
                from_location_id: loc_a.id,
                to_location_id: loc_c_id,
                notes: Some("From A".to_string()),
                items: vec![
                    StockTransferItemInput {
                        product_id: prod1.product.id,
                        product_unit_id: pu1.id,
                        unit_id: u_pcs.id,
                        qty_input: dec!(4),
                    },
                    StockTransferItemInput {
                        product_id: prod2.product.id,
                        product_unit_id: pu2.id,
                        unit_id: u_pcs.id,
                        qty_input: dec!(4),
                    },
                ],
            },
            admin_id,
        )
        .await
    });

    let p2 = pool.clone();
    let b2 = barrier_col.clone();
    let h2 = tokio::spawn(async move {
        b2.wait().await;
        create_transfer(
            &p2,
            StockTransferInput {
                from_location_id: loc_b.id,
                to_location_id: loc_c_id,
                notes: Some("From B".to_string()),
                items: vec![
                    StockTransferItemInput {
                        product_id: prod2.product.id,
                        product_unit_id: pu2.id,
                        unit_id: u_pcs.id,
                        qty_input: dec!(4),
                    },
                    StockTransferItemInput {
                        product_id: prod1.product.id,
                        product_unit_id: pu1.id,
                        unit_id: u_pcs.id,
                        qty_input: dec!(4),
                    },
                ],
            },
            admin_id,
        )
        .await
    });

    h1.await
        .unwrap()
        .expect("Concurrent distinct-source transfer A->C must succeed without 23505 or deadlock");
    h2.await
        .unwrap()
        .expect("Concurrent distinct-source transfer B->C must succeed without 23505 or deadlock");

    let dest_p2_total: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(SUM(remaining_qty_base), 0) FROM inventory_batches WHERE product_id = $1 AND location_id = $2",
    )
    .bind(prod2.product.id)
    .bind(loc_c_id)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(dest_p2_total, dec!(8.0000));

    teardown_test_db(pool, profile, db_name).await;
}

// ============================================================================
// Scenario 5: 5-Bucket AR/AP Aging & Settlement Reconciliation
// ============================================================================
#[tokio::test]
async fn test_tier4_aging_ar_ap_buckets_and_settlements() {
    let (pool, profile, db_name) = setup_test_db().await;
    let admin_id: Uuid = sqlx::query_scalar("SELECT id FROM users WHERE username = 'admin'")
        .fetch_one(&pool)
        .await
        .unwrap();

    let as_of = NaiveDate::from_ymd_opt(2026, 6, 15).unwrap();

    // Create 5 manual ledgers spanning all 5 aging buckets relative to as_of = 2026-06-15
    // 1. CURRENT (due +5 days): RECEIVABLE 100,000
    let l_current = ar_ap_service::create_manual_ledger(
        &pool,
        ArApManualInput {
            ledger_type: "RECEIVABLE".to_string(),
            counterparty_name: "Customer Current".to_string(),
            counterparty_contact: None,
            issue_date: Some(as_of - ChronoDuration::days(10)),
            due_date: Some(as_of + ChronoDuration::days(5)),
            total_amount: dec!(100000),
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap();

    // 2. 1_30 (15 days overdue): RECEIVABLE 200,000
    let l_1_30 = ar_ap_service::create_manual_ledger(
        &pool,
        ArApManualInput {
            ledger_type: "RECEIVABLE".to_string(),
            counterparty_name: "Customer 1-30".to_string(),
            counterparty_contact: None,
            issue_date: Some(as_of - ChronoDuration::days(45)),
            due_date: Some(as_of - ChronoDuration::days(15)),
            total_amount: dec!(200000),
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap();

    // 3. 31_60 (45 days overdue): PAYABLE 300,000
    let l_31_60 = ar_ap_service::create_manual_ledger(
        &pool,
        ArApManualInput {
            ledger_type: "PAYABLE".to_string(),
            counterparty_name: "Supplier 31-60".to_string(),
            counterparty_contact: None,
            issue_date: Some(as_of - ChronoDuration::days(75)),
            due_date: Some(as_of - ChronoDuration::days(45)),
            total_amount: dec!(300000),
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap();

    // 4. 61_90 (75 days overdue): RECEIVABLE 400,000
    let l_61_90 = ar_ap_service::create_manual_ledger(
        &pool,
        ArApManualInput {
            ledger_type: "RECEIVABLE".to_string(),
            counterparty_name: "Customer 61-90".to_string(),
            counterparty_contact: None,
            issue_date: Some(as_of - ChronoDuration::days(105)),
            due_date: Some(as_of - ChronoDuration::days(75)),
            total_amount: dec!(400000),
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap();

    // 5. OVER_90 (120 days overdue): PAYABLE 500,000
    let l_over_90 = ar_ap_service::create_manual_ledger(
        &pool,
        ArApManualInput {
            ledger_type: "PAYABLE".to_string(),
            counterparty_name: "Supplier Over90".to_string(),
            counterparty_contact: None,
            issue_date: Some(as_of - ChronoDuration::days(150)),
            due_date: Some(as_of - ChronoDuration::days(120)),
            total_amount: dec!(500000),
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap();

    let aging_before = aging_ar_ap_report(
        &pool,
        AgingFilter {
            as_of_date: Some(as_of),
            include_paid: Some(false),
            ..Default::default()
        },
    )
    .await
    .unwrap();

    assert_eq!(aging_before.summary.current_amount, dec!(100000.00));
    assert_eq!(aging_before.summary.days_1_30, dec!(200000.00));
    assert_eq!(aging_before.summary.days_31_60, dec!(300000.00));
    assert_eq!(aging_before.summary.days_61_90, dec!(400000.00));
    assert_eq!(aging_before.summary.days_over_90, dec!(500000.00));
    assert_eq!(aging_before.summary.total_outstanding, dec!(1500000.00));
    assert_eq!(aging_before.summary.receivable_outstanding, dec!(700000.00));
    assert_eq!(aging_before.summary.payable_outstanding, dec!(800000.00));

    // Settle oldest buckets via ar_ap_service::record_payment:
    // - Full payment on OVER_90 supplier (500,000)
    // - Partial payment on 61_90 customer (150,000 -> 250,000 remaining)
    // - Full payment on CURRENT customer (100,000)
    ar_ap_service::record_payment(
        &pool,
        ArApPaymentInput {
            ledger_id: l_over_90.id,
            amount: dec!(500000),
            payment_method: "TRANSFER".to_string(),
            reference_number: Some("PAY-90".to_string()),
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap();

    ar_ap_service::record_payment(
        &pool,
        ArApPaymentInput {
            ledger_id: l_61_90.id,
            amount: dec!(150000),
            payment_method: "CASH".to_string(),
            reference_number: None,
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap();

    ar_ap_service::record_payment(
        &pool,
        ArApPaymentInput {
            ledger_id: l_current.id,
            amount: dec!(100000),
            payment_method: "QRIS".to_string(),
            reference_number: Some("PAY-CUR".to_string()),
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap();

    // Overpayment guard check on l_1_30
    let overpay_err = ar_ap_service::record_payment(
        &pool,
        ArApPaymentInput {
            ledger_id: l_1_30.id,
            amount: dec!(200001),
            payment_method: "CASH".to_string(),
            reference_number: None,
            notes: None,
        },
        admin_id,
    )
    .await
    .unwrap_err();
    assert!(matches!(overpay_err, AppError::Validation(_)));

    let aging_after = aging_ar_ap_report(
        &pool,
        AgingFilter {
            as_of_date: Some(as_of),
            include_paid: Some(false),
            ..Default::default()
        },
    )
    .await
    .unwrap();

    assert_eq!(aging_after.summary.current_amount, dec!(0.00));
    assert_eq!(aging_after.summary.days_1_30, dec!(200000.00));
    assert_eq!(aging_after.summary.days_31_60, dec!(300000.00));
    assert_eq!(aging_after.summary.days_61_90, dec!(250000.00));
    assert_eq!(aging_after.summary.days_over_90, dec!(0.00));
    assert_eq!(aging_after.summary.total_outstanding, dec!(750000.00));
    assert_eq!(aging_after.summary.receivable_outstanding, dec!(450000.00));
    assert_eq!(aging_after.summary.payable_outstanding, dec!(300000.00));
    assert_eq!(aging_after.ledgers.len(), 3);
    assert_eq!(aging_after.payment_history.len(), 3);

    // Check include_paid: true retains all 5 ledgers
    let aging_with_paid = aging_ar_ap_report(
        &pool,
        AgingFilter {
            as_of_date: Some(as_of),
            include_paid: Some(true),
            ..Default::default()
        },
    )
    .await
    .unwrap();
    assert_eq!(aging_with_paid.ledgers.len(), 5);

    // Verify KPI summary matches remaining open AR/AP
    let kpis = ar_ap_service::get_kpi_summary(&pool).await.unwrap();
    assert_eq!(kpis.total_receivable_open, dec!(450000.00));
    assert_eq!(kpis.total_payable_open, dec!(300000.00));
    assert_eq!(l_31_60.remaining_amount, dec!(300000.00));

    teardown_test_db(pool, profile, db_name).await;
}
