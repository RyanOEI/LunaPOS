use std::collections::HashMap;

use chrono::Utc;
use rust_decimal::{Decimal, RoundingStrategy};
use rust_decimal_macros::dec;
use sqlx::{PgConnection, PgPool, QueryBuilder, Row};
use uuid::Uuid;

fn round_money(val: Decimal) -> Decimal {
    val.round_dp_with_strategy(2, RoundingStrategy::MidpointAwayFromZero)
}

use crate::error::AppError;
use crate::models::auth::StoreSettings;
use crate::models::master::{ProductUnitDetail, StorageLocation};
use crate::models::pos::{
    PosCheckoutInput, PosCheckoutResult, PosProductItem, PosReceiptPrintResult, PosSaleFilter,
    PosVoidResult, ProductUnitScanResult, Sale, SaleDetail, SaleItemDetail, SalePayment,
    SaleSummary,
};
use crate::models::reports::HardwareTestResult;
use crate::services::fifo::{self, FifoDepletionResult};
use crate::services::hardware;
use crate::services::{
    checked_add_dec, checked_div_dec, checked_mul_dec, escape_ilike, validate_max_chars,
    validate_numeric_18_2, validate_numeric_18_4,
};

fn generate_doc_number(prefix: &str) -> String {
    let date_part = Utc::now().format("%Y%m%d");
    let rand_part = &Uuid::new_v4().simple().to_string()[..8].to_uppercase();
    format!("{}-{}-{}", prefix, date_part, rand_part)
}

async fn fetch_user_info(conn: &mut PgConnection, user_id: Uuid) -> Result<(String, String), AppError> {
    let row = sqlx::query("SELECT username, full_name FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await?;
    match row {
        Some(r) => Ok((r.get("username"), r.get("full_name"))),
        None => Ok(("system".to_string(), "System".to_string())),
    }
}

pub async fn get_default_pos_location(pool: &PgPool) -> Result<StorageLocation, AppError> {
    sqlx::query_as::<_, StorageLocation>(
        "SELECT * FROM storage_locations WHERE is_default_pos = TRUE AND is_active = TRUE LIMIT 1",
    )
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("No active default POS location configured".to_string()))
}

pub async fn list_active_locations(pool: &PgPool) -> Result<Vec<StorageLocation>, AppError> {
    let rows = sqlx::query_as::<_, StorageLocation>(
        "SELECT * FROM storage_locations WHERE is_active = TRUE ORDER BY is_default_pos DESC, name ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn get_store_config(pool: &PgPool) -> Result<StoreSettings, AppError> {
    sqlx::query_as::<_, StoreSettings>("SELECT * FROM store_settings LIMIT 1")
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Store settings not initialized".to_string()))
}

async fn fetch_active_product_units(
    pool: &PgPool,
    product_ids: &[Uuid],
) -> Result<HashMap<Uuid, Vec<ProductUnitDetail>>, AppError> {
    if product_ids.is_empty() {
        return Ok(HashMap::new());
    }

    let rows = sqlx::query(
        r#"
        SELECT pu.id, pu.product_id, pu.from_unit_id, fu.name AS from_unit_name,
               fu.symbol AS from_unit_symbol, pu.to_unit_id, tu.symbol AS to_unit_symbol,
               pu.conversion_factor, pu.factor_to_base, pu.barcode, pu.selling_price,
               pu.is_base_unit, pu.is_active
        FROM product_units pu
        JOIN units fu ON fu.id = pu.from_unit_id
        JOIN units tu ON tu.id = pu.to_unit_id
        WHERE pu.product_id = ANY($1) AND pu.is_active = TRUE
        ORDER BY pu.is_base_unit DESC, pu.factor_to_base ASC, fu.name ASC
        "#,
    )
    .bind(product_ids)
    .fetch_all(pool)
    .await?;

    let mut map: HashMap<Uuid, Vec<ProductUnitDetail>> = HashMap::new();
    for r in rows {
        let pid: Uuid = r.get("product_id");
        let detail = ProductUnitDetail {
            id: r.get("id"),
            product_id: pid,
            from_unit_id: r.get("from_unit_id"),
            from_unit_name: r.get("from_unit_name"),
            from_unit_symbol: r.get("from_unit_symbol"),
            to_unit_id: r.get("to_unit_id"),
            to_unit_symbol: r.get("to_unit_symbol"),
            conversion_factor: r.get("conversion_factor"),
            factor_to_base: r.get("factor_to_base"),
            barcode: r.get("barcode"),
            selling_price: r.get("selling_price"),
            is_base_unit: r.get("is_base_unit"),
            is_active: r.get("is_active"),
        };
        map.entry(pid).or_default().push(detail);
    }
    Ok(map)
}

pub async fn scan_barcode(
    pool: &PgPool,
    barcode: String,
    location_id: Option<Uuid>,
) -> Result<ProductUnitScanResult, AppError> {
    let trimmed = barcode.trim().to_string();
    if trimmed.is_empty() {
        return Err(AppError::Validation("Barcode cannot be empty".to_string()));
    }

    let target_loc_id = match location_id {
        Some(id) => id,
        None => get_default_pos_location(pool).await?.id,
    };

    let row = sqlx::query(
        r#"
        SELECT pu.id AS product_unit_id, pu.product_id, pu.from_unit_id AS unit_id,
               pu.factor_to_base, pu.barcode, pu.selling_price,
               p.sku, p.name AS product_name,
               c.name AS category_name,
               fu.name AS unit_name, fu.symbol AS unit_symbol,
               bu.symbol AS base_unit_symbol
        FROM product_units pu
        JOIN products p ON p.id = pu.product_id
        JOIN categories c ON c.id = p.category_id
        JOIN units fu ON fu.id = pu.from_unit_id
        JOIN units bu ON bu.id = p.base_unit_id
        WHERE pu.barcode = $1 AND pu.is_active = TRUE AND p.is_active = TRUE
        LIMIT 1
        "#,
    )
    .bind(&trimmed)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| {
        AppError::NotFound(format!("Barcode '{}' not found or inactive", trimmed))
    })?;

    let product_id: Uuid = row.get("product_id");
    let available_qty_base: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(SUM(remaining_qty_base), 0) FROM inventory_batches WHERE product_id = $1 AND location_id = $2",
    )
    .bind(product_id)
    .bind(target_loc_id)
    .fetch_one(pool)
    .await?;

    let mut units_map = fetch_active_product_units(pool, &[product_id]).await?;
    let units = units_map.remove(&product_id).unwrap_or_default();

    Ok(ProductUnitScanResult {
        product_id,
        sku: row.get("sku"),
        product_name: row.get("product_name"),
        category_name: row.get("category_name"),
        base_unit_symbol: row.get("base_unit_symbol"),
        product_unit_id: row.get("product_unit_id"),
        unit_id: row.get("unit_id"),
        unit_name: row.get("unit_name"),
        unit_symbol: row.get("unit_symbol"),
        factor_to_base: row.get("factor_to_base"),
        barcode: row.get("barcode"),
        selling_price: row.get("selling_price"),
        available_qty_base,
        units,
    })
}

pub async fn search_products(
    pool: &PgPool,
    query: Option<String>,
    location_id: Option<Uuid>,
) -> Result<Vec<PosProductItem>, AppError> {
    let target_loc_id = match location_id {
        Some(id) => id,
        None => get_default_pos_location(pool).await?.id,
    };

    let pattern = query
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| format!("%{}%", escape_ilike(s)));

    let rows = sqlx::query(
        r#"
        SELECT p.id AS product_id, p.sku, p.name, c.name AS category_name,
               bu.symbol AS base_unit_symbol,
               COALESCE((
                   SELECT SUM(ib.remaining_qty_base)
                   FROM inventory_batches ib
                   WHERE ib.product_id = p.id AND ib.location_id = $1
               ), 0) AS available_qty_base
        FROM products p
        JOIN categories c ON c.id = p.category_id
        JOIN units bu ON bu.id = p.base_unit_id
        WHERE p.is_active = TRUE
          AND EXISTS (
              SELECT 1 FROM product_units pu
              WHERE pu.product_id = p.id AND pu.is_active = TRUE
          )
          AND (
              $2::TEXT IS NULL
              OR p.name ILIKE $2 ESCAPE '\'
              OR p.sku ILIKE $2 ESCAPE '\'
              OR EXISTS (
                  SELECT 1 FROM product_units pu2
                  WHERE pu2.product_id = p.id AND pu2.is_active = TRUE AND pu2.barcode ILIKE $2 ESCAPE '\'
              )
          )
        ORDER BY p.name ASC
        LIMIT 50
        "#,
    )
    .bind(target_loc_id)
    .bind(pattern)
    .fetch_all(pool)
    .await?;

    let product_ids: Vec<Uuid> = rows.iter().map(|r| r.get("product_id")).collect();
    let mut units_map = fetch_active_product_units(pool, &product_ids).await?;

    let items = rows
        .into_iter()
        .map(|r| {
            let pid: Uuid = r.get("product_id");
            PosProductItem {
                product_id: pid,
                sku: r.get("sku"),
                name: r.get("name"),
                category_name: r.get("category_name"),
                base_unit_symbol: r.get("base_unit_symbol"),
                available_qty_base: r.get("available_qty_base"),
                units: units_map.remove(&pid).unwrap_or_default(),
            }
        })
        .collect();

    Ok(items)
}

pub async fn get_products_by_ids(
    pool: &PgPool,
    product_ids: Vec<Uuid>,
    location_id: Option<Uuid>,
) -> Result<Vec<PosProductItem>, AppError> {
    if product_ids.is_empty() {
        return Ok(Vec::new());
    }

    let target_loc_id = match location_id {
        Some(id) => id,
        None => get_default_pos_location(pool).await?.id,
    };

    let rows = sqlx::query(
        r#"
        SELECT p.id AS product_id, p.sku, p.name, c.name AS category_name,
               bu.symbol AS base_unit_symbol,
               COALESCE((
                   SELECT SUM(ib.remaining_qty_base)
                   FROM inventory_batches ib
                   WHERE ib.product_id = p.id AND ib.location_id = $1
               ), 0) AS available_qty_base
        FROM products p
        JOIN categories c ON c.id = p.category_id
        JOIN units bu ON bu.id = p.base_unit_id
        WHERE p.id = ANY($2)
          AND p.is_active = TRUE
          AND EXISTS (
              SELECT 1 FROM product_units pu
              WHERE pu.product_id = p.id AND pu.is_active = TRUE
          )
        ORDER BY p.name ASC
        "#,
    )
    .bind(target_loc_id)
    .bind(&product_ids)
    .fetch_all(pool)
    .await?;

    let found_ids: Vec<Uuid> = rows.iter().map(|r| r.get("product_id")).collect();
    let mut units_map = fetch_active_product_units(pool, &found_ids).await?;

    let items = rows
        .into_iter()
        .map(|r| {
            let pid: Uuid = r.get("product_id");
            PosProductItem {
                product_id: pid,
                sku: r.get("sku"),
                name: r.get("name"),
                category_name: r.get("category_name"),
                base_unit_symbol: r.get("base_unit_symbol"),
                available_qty_base: r.get("available_qty_base"),
                units: units_map.remove(&pid).unwrap_or_default(),
            }
        })
        .collect();

    Ok(items)
}

struct PreparedCartItem {
    original_index: usize,
    product_id: Uuid,
    product_unit_id: Uuid,
    unit_id: Uuid,
    qty_input: Decimal,
    factor_to_base: Decimal,
    qty_base: Decimal,
    unit_price: Decimal,
    discount_amount: Decimal,
    subtotal: Decimal,
}

struct PreparedPayment {
    payment_method: String,
    amount: Decimal,
    reference_number: Option<String>,
}

pub async fn checkout(
    pool: &PgPool,
    data: PosCheckoutInput,
    cashier_id: Uuid,
) -> Result<PosCheckoutResult, AppError> {
    if data.items.is_empty() {
        return Err(AppError::Validation(
            "Cart must contain at least one item".to_string(),
        ));
    }

    let invoice_discount = round_money(data.invoice_discount);
    if invoice_discount < Decimal::ZERO {
        return Err(AppError::Validation(
            "Invoice discount cannot be negative".to_string(),
        ));
    }
    validate_numeric_18_2(invoice_discount, "Invoice discount")?;

    let mut prepared_payments = Vec::with_capacity(data.payments.len());
    let mut total_paid = Decimal::ZERO;
    let mut cash_paid = Decimal::ZERO;

    for pay in &data.payments {
        let method = pay.payment_method.trim().to_uppercase();
        if !matches!(
            method.as_str(),
            "CASH" | "QRIS" | "TRANSFER" | "DEBIT_CARD" | "CREDIT_CARD" | "OTHER"
        ) {
            return Err(AppError::Validation(format!(
                "Invalid payment method '{}'",
                pay.payment_method
            )));
        }
        let amount = round_money(pay.amount);
        if amount <= Decimal::ZERO {
            return Err(AppError::Validation(
                "Payment amount must be greater than zero".to_string(),
            ));
        }
        validate_numeric_18_2(amount, "Payment amount")?;
        total_paid = checked_add_dec(total_paid, amount, "Total paid")?;
        if method == "CASH" {
            cash_paid = checked_add_dec(cash_paid, amount, "Cash paid")?;
        }
        let ref_no = pay
            .reference_number
            .as_deref()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        if let Some(ref rn) = ref_no {
            validate_max_chars(rn, 100, "Payment reference number")?;
        }

        prepared_payments.push(PreparedPayment {
            payment_method: method,
            amount,
            reference_number: ref_no,
        });
    }
    total_paid = round_money(total_paid);
    validate_numeric_18_2(total_paid, "Total paid")?;
    cash_paid = round_money(cash_paid);
    validate_numeric_18_2(cash_paid, "Cash paid")?;

    let customer_name = data
        .customer_name
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(ref cn) = customer_name {
        validate_max_chars(cn, 150, "Customer name")?;
    }
    let customer_phone = data
        .customer_phone
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(ref cp) = customer_phone {
        validate_max_chars(cp, 50, "Customer phone")?;
    }
    let notes = data
        .notes
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut tx = pool.begin().await?;

    // Validate active location with FOR SHARE to serialize against location_delete / location_update
    let loc_row = sqlx::query("SELECT is_active FROM storage_locations WHERE id = $1 FOR SHARE")
        .bind(data.location_id)
        .fetch_optional(&mut *tx)
        .await?;
    match loc_row {
        None => return Err(AppError::NotFound("POS storage location not found".to_string())),
        Some(r) => {
            if !r.get::<bool, _>("is_active") {
                return Err(AppError::Validation(
                    "POS storage location is inactive".to_string(),
                ));
            }
        }
    }

    // Load store settings inside transaction
    let settings = sqlx::query_as::<_, StoreSettings>("SELECT * FROM store_settings LIMIT 1")
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound("Store settings not initialized".to_string()))?;

    let (cashier_username, _) = fetch_user_info(&mut tx, cashier_id).await?;

    let mut prepared_items = Vec::with_capacity(data.items.len());
    let mut sale_subtotal = Decimal::ZERO;

    for (idx, item) in data.items.iter().enumerate() {
        let qty_input = item
            .qty_input
            .round_dp_with_strategy(4, RoundingStrategy::MidpointAwayFromZero);
        if qty_input <= Decimal::ZERO {
            return Err(AppError::Validation(
                "Item quantity must be greater than zero".to_string(),
            ));
        }
        validate_numeric_18_4(qty_input, "Item quantity")?;

        let unit_price = round_money(item.unit_price);
        if unit_price < Decimal::ZERO {
            return Err(AppError::Validation(
                "Item unit price cannot be negative".to_string(),
            ));
        }
        validate_numeric_18_2(unit_price, "Item unit price")?;

        let item_discount = round_money(item.discount_amount);
        if item_discount < Decimal::ZERO {
            return Err(AppError::Validation(
                "Item discount cannot be negative".to_string(),
            ));
        }
        validate_numeric_18_2(item_discount, "Item discount")?;

        let pu_row = sqlx::query(
            r#"
            SELECT pu.from_unit_id, pu.factor_to_base, pu.is_active AS unit_active,
                   p.is_active AS product_active
            FROM product_units pu
            JOIN products p ON p.id = pu.product_id
            WHERE pu.id = $1 AND pu.product_id = $2
            "#,
        )
        .bind(item.product_unit_id)
        .bind(item.product_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| {
            AppError::Validation(format!(
                "Product unit {} not found for product {}",
                item.product_unit_id, item.product_id
            ))
        })?;

        if !pu_row.get::<bool, _>("product_active") {
            return Err(AppError::Validation(format!(
                "Product {} is inactive",
                item.product_id
            )));
        }
        if !pu_row.get::<bool, _>("unit_active") {
            return Err(AppError::Validation(format!(
                "Product unit {} is inactive",
                item.product_unit_id
            )));
        }
        if pu_row.get::<Uuid, _>("from_unit_id") != item.unit_id {
            return Err(AppError::Validation(
                "Unit ID does not match configured product unit".to_string(),
            ));
        }

        let factor_to_base: Decimal = pu_row.get("factor_to_base");
        let qty_base = checked_mul_dec(qty_input, factor_to_base, "Item base quantity")?
            .round_dp_with_strategy(4, RoundingStrategy::MidpointAwayFromZero);
        if qty_base <= Decimal::ZERO {
            return Err(AppError::Validation(
                "Converted base quantity must be greater than zero".to_string(),
            ));
        }
        validate_numeric_18_4(qty_base, "Item base quantity")?;

        let line_gross = round_money(checked_mul_dec(qty_input, unit_price, "Line gross")?);
        validate_numeric_18_2(line_gross, "Line gross")?;
        if item_discount > line_gross {
            return Err(AppError::Validation(
                "Item discount cannot exceed line subtotal".to_string(),
            ));
        }
        let line_subtotal = round_money(line_gross - item_discount);
        sale_subtotal = checked_add_dec(sale_subtotal, line_subtotal, "Sale subtotal")?;

        prepared_items.push(PreparedCartItem {
            original_index: idx,
            product_id: item.product_id,
            product_unit_id: item.product_unit_id,
            unit_id: item.unit_id,
            qty_input,
            factor_to_base,
            qty_base,
            unit_price,
            discount_amount: item_discount,
            subtotal: line_subtotal,
        });
    }

    sale_subtotal = round_money(sale_subtotal);
    validate_numeric_18_2(sale_subtotal, "Sale subtotal")?;
    if invoice_discount > sale_subtotal {
        return Err(AppError::Validation(
            "Invoice discount cannot exceed sale subtotal".to_string(),
        ));
    }

    let net_subtotal = round_money(sale_subtotal - invoice_discount);
    let tax_amount = round_money(
        checked_mul_dec(net_subtotal, settings.tax_rate_percent, "Tax amount")? / dec!(100),
    );
    validate_numeric_18_2(tax_amount, "Tax amount")?;
    let grand_total = round_money(checked_add_dec(net_subtotal, tax_amount, "Grand total")?);
    validate_numeric_18_2(grand_total, "Grand total")?;

    let (payment_status, paid_amount, change_amount) = if total_paid >= grand_total {
        let change = round_money(total_paid - grand_total);
        if change > cash_paid {
            return Err(AppError::Validation(
                "Non-cash payment amount cannot exceed grand total".to_string(),
            ));
        }
        ("PAID".to_string(), total_paid, change)
    } else if total_paid == Decimal::ZERO {
        ("UNPAID".to_string(), Decimal::ZERO, Decimal::ZERO)
    } else {
        ("PARTIAL".to_string(), total_paid, Decimal::ZERO)
    };

    if matches!(payment_status.as_str(), "UNPAID" | "PARTIAL") {
        if customer_name.is_none() {
            return Err(AppError::Validation(
                "Customer name is required for UNPAID or PARTIAL (Piutang) sales".to_string(),
            ));
        }
        if grand_total <= Decimal::ZERO {
            return Err(AppError::Validation(
                "Credit or partial sale grand total must be greater than zero".to_string(),
            ));
        }
    }

    // Sort items deterministically by (product_id, product_unit_id, original_index) for deadlock-free FIFO locking
    let mut lock_order: Vec<usize> = (0..prepared_items.len()).collect();
    lock_order.sort_by_key(|&i| {
        let it = &prepared_items[i];
        (it.product_id, it.product_unit_id, it.original_index)
    });

    let mut depletion_results: Vec<Option<FifoDepletionResult>> =
        vec![None; prepared_items.len()];
    for &i in &lock_order {
        let it = &prepared_items[i];
        let res = fifo::deplete_fifo(&mut tx, it.product_id, data.location_id, it.qty_base).await?;
        depletion_results[i] = Some(res);
    }

    let invoice_number = generate_doc_number("INV");
    let sale_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO sales (
            invoice_number, location_id, customer_name, customer_phone,
            subtotal, discount_amount, tax_amount, grand_total,
            paid_amount, change_amount, payment_status, due_date,
            status, cashier_id, notes
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, 'COMPLETED', $13, $14)
        RETURNING id
        "#,
    )
    .bind(&invoice_number)
    .bind(data.location_id)
    .bind(&customer_name)
    .bind(&customer_phone)
    .bind(sale_subtotal)
    .bind(invoice_discount)
    .bind(tax_amount)
    .bind(grand_total)
    .bind(paid_amount)
    .bind(change_amount)
    .bind(&payment_status)
    .bind(data.due_date)
    .bind(cashier_id)
    .bind(&notes)
    .fetch_one(&mut *tx)
    .await?;

    for (idx, item) in prepared_items.iter().enumerate() {
        let fifo_res = depletion_results[idx]
            .as_ref()
            .expect("FIFO depletion populated");
        let item_cogs = round_money(fifo_res.total_cogs_fifo);
        validate_numeric_18_2(item_cogs, "Item FIFO COGS")?;

        let sale_item_id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO sale_items (
                sale_id, product_id, product_unit_id, unit_id,
                qty_input, factor_to_base, qty_base, unit_price,
                discount_amount, subtotal, total_cogs_fifo
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)
            RETURNING id
            "#,
        )
        .bind(sale_id)
        .bind(item.product_id)
        .bind(item.product_unit_id)
        .bind(item.unit_id)
        .bind(item.qty_input)
        .bind(item.factor_to_base)
        .bind(item.qty_base)
        .bind(item.unit_price)
        .bind(item.discount_amount)
        .bind(item.subtotal)
        .bind(item_cogs)
        .fetch_one(&mut *tx)
        .await?;

        for alloc in &fifo_res.allocations {
            sqlx::query(
                r#"
                INSERT INTO sale_item_batch_allocations (
                    sale_item_id, batch_id, qty_base_allocated, unit_cost_base
                )
                VALUES ($1, $2, $3, $4)
                "#,
            )
            .bind(sale_item_id)
            .bind(alloc.batch_id)
            .bind(alloc.qty_base_allocated)
            .bind(alloc.unit_cost_base)
            .execute(&mut *tx)
            .await?;

            let alloc_input_qty = checked_div_dec(
                alloc.qty_base_allocated,
                item.factor_to_base,
                "Sale movement input qty",
            )?
            .round_dp_with_strategy(4, RoundingStrategy::MidpointAwayFromZero);
            validate_numeric_18_4(alloc_input_qty, "Sale movement input qty")?;
            sqlx::query(
                r#"
                INSERT INTO stock_movements (
                    product_id, batch_id, location_id, movement_type,
                    input_unit_id, input_qty, qty_base_delta, unit_cost_base,
                    reference_type, reference_id, notes, created_by
                )
                VALUES ($1, $2, $3, 'SALE', $4, $5, $6, $7, 'SALE', $8, $9, $10)
                "#,
            )
            .bind(item.product_id)
            .bind(alloc.batch_id)
            .bind(data.location_id)
            .bind(item.unit_id)
            .bind(alloc_input_qty)
            .bind(-alloc.qty_base_allocated)
            .bind(alloc.unit_cost_base)
            .bind(sale_id)
            .bind(&notes)
            .bind(cashier_id)
            .execute(&mut *tx)
            .await?;
        }
    }

    for pay in &prepared_payments {
        sqlx::query(
            r#"
            INSERT INTO sale_payments (sale_id, payment_method, amount, reference_number)
            VALUES ($1, $2, $3, $4)
            "#,
        )
        .bind(sale_id)
        .bind(&pay.payment_method)
        .bind(pay.amount)
        .bind(&pay.reference_number)
        .execute(&mut *tx)
        .await?;
    }

    let mut ledger_id: Option<Uuid> = None;
    if matches!(payment_status.as_str(), "UNPAID" | "PARTIAL") {
        let ledger_number = generate_doc_number("RCV");
        let ledger_status = if paid_amount == Decimal::ZERO {
            "OPEN"
        } else {
            "PARTIAL"
        };
        let counterparty_name = customer_name
            .as_deref()
            .expect("Validated customer_name above");

        let new_ledger_id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO debt_receivable_ledgers (
                ledger_number, ledger_type, reference_type, reference_id,
                counterparty_name, counterparty_contact, issue_date, due_date,
                total_amount, paid_amount, status, notes, created_by
            )
            VALUES ($1, 'RECEIVABLE', 'SALE', $2, $3, $4, CURRENT_DATE, $5, $6, $7, $8, $9, $10)
            RETURNING id
            "#,
        )
        .bind(&ledger_number)
        .bind(sale_id)
        .bind(counterparty_name)
        .bind(&customer_phone)
        .bind(data.due_date)
        .bind(grand_total)
        .bind(paid_amount)
        .bind(ledger_status)
        .bind(&notes)
        .bind(cashier_id)
        .fetch_one(&mut *tx)
        .await?;

        ledger_id = Some(new_ledger_id);
    }

    sqlx::query(
        r#"
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id, new_values)
        VALUES ($1, $2, 'CREATE', 'sales', $3, $4)
        "#,
    )
    .bind(cashier_id)
    .bind(&cashier_username)
    .bind(sale_id.to_string())
    .bind(serde_json::json!({
        "invoice_number": invoice_number,
        "location_id": data.location_id,
        "subtotal": sale_subtotal,
        "discount_amount": invoice_discount,
        "tax_amount": tax_amount,
        "grand_total": grand_total,
        "paid_amount": paid_amount,
        "change_amount": change_amount,
        "payment_status": payment_status,
        "ledger_id": ledger_id,
        "item_count": prepared_items.len(),
    }))
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    // Post-commit hardware receipt printing & drawer kick
    let printer_cfg = hardware::parse_printer_config(settings.default_printer_config.as_ref());
    let paper_width = printer_cfg.as_ref().map(|c| c.paper_width).unwrap_or(80);
    let sale_detail = get_sale_detail(pool, sale_id).await?;
    let receipt_text = hardware::format_sale_receipt(&settings, &sale_detail, paper_width);

    let should_print = printer_cfg.as_ref().map(|c| c.auto_print).unwrap_or(true);
    let receipt_printed = if should_print {
        let print_res = hardware::print_receipt_text(&receipt_text, printer_cfg.as_ref())?;
        print_res.success
    } else {
        false
    };

    let should_kick =
        cash_paid > Decimal::ZERO && printer_cfg.as_ref().map(|c| c.open_drawer).unwrap_or(true);
    let drawer_kicked = if should_kick {
        let kick_res = hardware::kick_cash_drawer(printer_cfg.as_ref())?;
        kick_res.success
    } else {
        false
    };

    Ok(PosCheckoutResult {
        sale_id,
        invoice_number,
        subtotal: sale_subtotal,
        discount_amount: invoice_discount,
        tax_amount,
        grand_total,
        paid_amount,
        change_amount,
        payment_status,
        ledger_id,
        receipt_printed,
        drawer_kicked,
        receipt_text,
    })
}

pub async fn void_sale(
    pool: &PgPool,
    sale_id: Uuid,
    reason: String,
    user_id: Uuid,
) -> Result<PosVoidResult, AppError> {
    let trimmed_reason = reason.trim().to_string();
    if trimmed_reason.is_empty() {
        return Err(AppError::Validation("Void reason is required".to_string()));
    }

    let mut tx = pool.begin().await?;
    let (username, _) = fetch_user_info(&mut tx, user_id).await?;

    let sale_row = sqlx::query(
        r#"
        SELECT id, invoice_number, location_id, status, payment_status, paid_amount
        FROM sales
        WHERE id = $1
        FOR UPDATE
        "#,
    )
    .bind(sale_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Sale {} not found", sale_id)))?;

    let invoice_number: String = sale_row.get("invoice_number");
    let location_id: Uuid = sale_row.get("location_id");
    let current_status: String = sale_row.get("status");
    let sale_paid_amount: Decimal = sale_row.get("paid_amount");

    if current_status == "VOIDED" {
        return Err(AppError::Validation("Sale is already voided".to_string()));
    }

    // Check associated RECEIVABLE ledger FOR UPDATE
    let ledger_row = sqlx::query(
        r#"
        SELECT id, paid_amount, status
        FROM debt_receivable_ledgers
        WHERE reference_type = 'SALE' AND reference_id = $1
        FOR UPDATE
        "#,
    )
    .bind(sale_id)
    .fetch_optional(&mut *tx)
    .await?;

    if let Some(lr) = &ledger_row {
        let ledger_id: Uuid = lr.get("id");
        let ledger_paid: Decimal = lr.get("paid_amount");

        let has_payments: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM debt_receivable_payments WHERE ledger_id = $1)",
        )
        .bind(ledger_id)
        .fetch_one(&mut *tx)
        .await?;

        if has_payments || ledger_paid > sale_paid_amount {
            return Err(AppError::Validation(
                "Cannot void sale: receivable ledger already has installment payments".to_string(),
            ));
        }

        sqlx::query(
            "UPDATE debt_receivable_ledgers SET status = 'VOID', updated_at = NOW() WHERE id = $1",
        )
        .bind(ledger_id)
        .execute(&mut *tx)
        .await?;
    }

    // Order batch allocations in canonical (product_id, received_at, batch_id) order
    // identical to checkout/deplete_fifo to prevent deadlocks under concurrent checkout vs void_sale
    let alloc_rows = sqlx::query(
        r#"
        SELECT siba.batch_id, siba.qty_base_allocated, siba.unit_cost_base,
               si.product_id, si.unit_id, si.factor_to_base
        FROM sale_item_batch_allocations siba
        JOIN sale_items si ON si.id = siba.sale_item_id
        JOIN inventory_batches ib ON ib.id = siba.batch_id
        WHERE si.sale_id = $1
        ORDER BY si.product_id ASC, ib.received_at ASC, ib.id ASC, siba.id ASC
        "#,
    )
    .bind(sale_id)
    .fetch_all(&mut *tx)
    .await?;

    let movement_note = format!("Void {}: {}", invoice_number, trimmed_reason);
    for ar in alloc_rows {
        let batch_id: Uuid = ar.get("batch_id");
        let qty_base_allocated: Decimal = ar.get("qty_base_allocated");
        let unit_cost_base: Decimal = ar.get("unit_cost_base");
        let product_id: Uuid = ar.get("product_id");
        let unit_id: Uuid = ar.get("unit_id");
        let factor_to_base: Decimal = ar.get("factor_to_base");

        fifo::restore_batch_stock(&mut tx, batch_id, qty_base_allocated).await?;

        let input_qty = checked_div_dec(
            qty_base_allocated,
            factor_to_base,
            "Void movement input qty",
        )?
        .round_dp_with_strategy(4, RoundingStrategy::MidpointAwayFromZero);
        validate_numeric_18_4(input_qty, "Void movement input qty")?;
        sqlx::query(
            r#"
            INSERT INTO stock_movements (
                product_id, batch_id, location_id, movement_type,
                input_unit_id, input_qty, qty_base_delta, unit_cost_base,
                reference_type, reference_id, notes, created_by
            )
            VALUES ($1, $2, $3, 'SALE_VOID', $4, $5, $6, $7, 'SALE', $8, $9, $10)
            "#,
        )
        .bind(product_id)
        .bind(batch_id)
        .bind(location_id)
        .bind(unit_id)
        .bind(input_qty)
        .bind(qty_base_allocated)
        .bind(unit_cost_base)
        .bind(sale_id)
        .bind(&movement_note)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    }

    sqlx::query(
        r#"
        UPDATE sales
        SET status = 'VOIDED', voided_by = $1, voided_at = NOW(), void_reason = $2
        WHERE id = $3
        "#,
    )
    .bind(user_id)
    .bind(&trimmed_reason)
    .bind(sale_id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id, old_values, new_values)
        VALUES ($1, $2, 'VOID_SALE', 'sales', $3, $4, $5)
        "#,
    )
    .bind(user_id)
    .bind(&username)
    .bind(sale_id.to_string())
    .bind(serde_json::json!({
        "status": current_status,
        "invoice_number": invoice_number,
    }))
    .bind(serde_json::json!({
        "status": "VOIDED",
        "voided_by": user_id,
        "void_reason": trimmed_reason,
    }))
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(PosVoidResult {
        sale_id,
        invoice_number,
        voided: true,
    })
}

pub async fn list_sales(pool: &PgPool, filter: PosSaleFilter) -> Result<Vec<SaleSummary>, AppError> {
    let mut qb: QueryBuilder<'_, sqlx::Postgres> = QueryBuilder::new(
        r#"
        SELECT s.id, s.invoice_number, s.location_id, sl.name AS location_name,
               s.customer_name, s.customer_phone, s.sale_date,
               s.subtotal, s.discount_amount, s.tax_amount, s.grand_total,
               s.paid_amount, s.change_amount, s.payment_status, s.due_date,
               s.status, u.username AS cashier_username,
               COALESCE((SELECT COUNT(*) FROM sale_items si WHERE si.sale_id = s.id), 0) AS item_count
        FROM sales s
        JOIN storage_locations sl ON sl.id = s.location_id
        JOIN users u ON u.id = s.cashier_id
        WHERE 1=1
        "#,
    );

    if let Some(search) = filter
        .search
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        let pat = format!("%{}%", escape_ilike(search));
        qb.push(" AND (s.invoice_number ILIKE ");
        qb.push_bind(pat.clone());
        qb.push(" ESCAPE '\\' OR COALESCE(s.customer_name, '') ILIKE ");
        qb.push_bind(pat.clone());
        qb.push(" ESCAPE '\\' OR COALESCE(s.customer_phone, '') ILIKE ");
        qb.push_bind(pat);
        qb.push(" ESCAPE '\\')");
    }

    if let Some(status) = filter
        .status
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && *s != "ALL")
    {
        qb.push(" AND s.status = ");
        qb.push_bind(status.to_uppercase());
    }

    if let Some(p_status) = filter
        .payment_status
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && *s != "ALL")
    {
        qb.push(" AND s.payment_status = ");
        qb.push_bind(p_status.to_uppercase());
    }

    if let Some(start_date) = filter.start_date {
        qb.push(" AND s.sale_date::DATE >= ");
        qb.push_bind(start_date);
    }

    if let Some(end_date) = filter.end_date {
        qb.push(" AND s.sale_date::DATE <= ");
        qb.push_bind(end_date);
    }

    qb.push(" ORDER BY s.sale_date DESC, s.created_at DESC LIMIT ");
    let limit = filter.limit.unwrap_or(100).clamp(1, 500);
    qb.push_bind(limit);

    let rows = qb.build_query_as::<SaleSummary>().fetch_all(pool).await?;
    Ok(rows)
}

pub async fn get_sale_detail(pool: &PgPool, sale_id: Uuid) -> Result<SaleDetail, AppError> {
    let sale = sqlx::query_as::<_, Sale>("SELECT * FROM sales WHERE id = $1")
        .bind(sale_id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Sale {} not found", sale_id)))?;

    let location_name: String =
        sqlx::query_scalar("SELECT name FROM storage_locations WHERE id = $1")
            .bind(sale.location_id)
            .fetch_one(pool)
            .await?;

    let user_row = sqlx::query("SELECT username, full_name FROM users WHERE id = $1")
        .bind(sale.cashier_id)
        .fetch_one(pool)
        .await?;
    let cashier_username: String = user_row.get("username");
    let cashier_full_name: String = user_row.get("full_name");

    let items = sqlx::query_as::<_, SaleItemDetail>(
        r#"
        SELECT si.id, si.sale_id, si.product_id, p.sku, p.name AS product_name,
               si.product_unit_id, si.unit_id, u.symbol AS unit_symbol,
               si.qty_input, si.factor_to_base, si.qty_base, si.unit_price,
               si.discount_amount, si.subtotal, si.total_cogs_fifo
        FROM sale_items si
        JOIN products p ON p.id = si.product_id
        JOIN units u ON u.id = si.unit_id
        WHERE si.sale_id = $1
        ORDER BY p.name ASC
        "#,
    )
    .bind(sale_id)
    .fetch_all(pool)
    .await?;

    let payments = sqlx::query_as::<_, SalePayment>(
        "SELECT * FROM sale_payments WHERE sale_id = $1 ORDER BY paid_at ASC",
    )
    .bind(sale_id)
    .fetch_all(pool)
    .await?;

    let receivable_ledger_id: Option<Uuid> = sqlx::query_scalar(
        "SELECT id FROM debt_receivable_ledgers WHERE reference_type = 'SALE' AND reference_id = $1 LIMIT 1",
    )
    .bind(sale_id)
    .fetch_optional(pool)
    .await?;

    Ok(SaleDetail {
        sale,
        location_name,
        cashier_username,
        cashier_full_name,
        items,
        payments,
        receivable_ledger_id,
    })
}

pub async fn get_last_completed_sale(pool: &PgPool) -> Result<SaleDetail, AppError> {
    let sale_id: Uuid = sqlx::query_scalar(
        "SELECT id FROM sales WHERE status = 'COMPLETED' ORDER BY sale_date DESC, created_at DESC LIMIT 1",
    )
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound("No completed sale found to reprint".to_string()))?;

    get_sale_detail(pool, sale_id).await
}

pub async fn print_sale_receipt(
    pool: &PgPool,
    sale_id: Uuid,
    paper_width: Option<u32>,
) -> Result<PosReceiptPrintResult, AppError> {
    let settings = get_store_config(pool).await?;
    let detail = get_sale_detail(pool, sale_id).await?;
    let printer_cfg = hardware::parse_printer_config(settings.default_printer_config.as_ref());
    let width = paper_width
        .or_else(|| printer_cfg.as_ref().map(|c| c.paper_width))
        .unwrap_or(80);

    let receipt_text = hardware::format_sale_receipt(&settings, &detail, width);
    let hw_res = hardware::print_receipt_text(&receipt_text, printer_cfg.as_ref())?;

    Ok(PosReceiptPrintResult {
        success: hw_res.success,
        simulated: hw_res.simulated,
        message: hw_res.message,
        receipt_text,
    })
}

pub async fn open_cash_drawer(
    pool: &PgPool,
    user_id: Uuid,
    reason: Option<String>,
) -> Result<HardwareTestResult, AppError> {
    let settings = get_store_config(pool).await?;
    let printer_cfg = hardware::parse_printer_config(settings.default_printer_config.as_ref());
    let hw_res = hardware::kick_cash_drawer(printer_cfg.as_ref())?;

    let mut conn = pool.acquire().await?;
    let (username, _) = fetch_user_info(&mut conn, user_id).await?;
    let note = reason
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("Manual cash drawer open (F9)");

    sqlx::query(
        r#"
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id, new_values)
        VALUES ($1, $2, 'DRAWER_KICK_MANUAL', 'hardware', $3, $4)
        "#,
    )
    .bind(user_id)
    .bind(&username)
    .bind(user_id.to_string())
    .bind(serde_json::json!({
        "reason": note,
        "simulated": hw_res.simulated,
        "message": hw_res.message,
    }))
    .execute(&mut *conn)
    .await?;

    Ok(hw_res)
}
