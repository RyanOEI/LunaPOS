use std::collections::HashSet;

use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use sqlx::{PgConnection, PgPool, Row};
use uuid::Uuid;

use crate::error::AppError;
use crate::models::inventory::{
    BatchUnitRow, LowStockAlertRow, ProductStockSummary, StockAdjustmentInput,
    StockAdjustmentResult, StockIssueInput, StockIssueResult, StockReceiptInput,
    StockReceiptResult, StockTransferInput, StockTransferResult,
};
use crate::services::fifo::{
    deplete_fifo, deplete_specific_batch, FifoAllocation, FifoDepletionResult,
};
use crate::services::{
    checked_add_dec, checked_div_dec, checked_mul_dec, validate_max_chars, validate_numeric_18_2,
    validate_numeric_18_4,
};

pub async fn stock_summary(pool: &PgPool) -> Result<Vec<ProductStockSummary>, AppError> {
    let rows = sqlx::query_as::<_, ProductStockSummary>("SELECT * FROM v_product_stock_summary")
        .fetch_all(pool)
        .await?;
    Ok(rows)
}

pub async fn batch_units(
    pool: &PgPool,
    product_id: Option<Uuid>,
) -> Result<Vec<BatchUnitRow>, AppError> {
    let rows = if let Some(pid) = product_id {
        sqlx::query_as::<_, BatchUnitRow>(
            "SELECT * FROM v_inventory_batch_units WHERE product_id = $1 ORDER BY received_at ASC",
        )
        .bind(pid)
        .fetch_all(pool)
        .await?
    } else {
        sqlx::query_as::<_, BatchUnitRow>(
            "SELECT * FROM v_inventory_batch_units ORDER BY product_name ASC, received_at ASC",
        )
        .fetch_all(pool)
        .await?
    };
    Ok(rows)
}

pub async fn low_stock_alerts(pool: &PgPool) -> Result<Vec<LowStockAlertRow>, AppError> {
    let rows = sqlx::query_as::<_, LowStockAlertRow>(
        "SELECT * FROM v_low_stock_alerts ORDER BY alert_level ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

fn generate_doc_number(prefix: &str) -> String {
    let date_part = Utc::now().format("%Y%m%d");
    let rand_part = &Uuid::new_v4().simple().to_string()[..8].to_uppercase();
    format!("{}-{}-{}", prefix, date_part, rand_part)
}

async fn validate_active_location(
    conn: &mut PgConnection,
    location_id: Uuid,
    label: &str,
) -> Result<(), AppError> {
    let row = sqlx::query("SELECT is_active FROM storage_locations WHERE id = $1 FOR SHARE")
        .bind(location_id)
        .fetch_optional(&mut *conn)
        .await?;

    match row {
        None => Err(AppError::NotFound(format!(
            "{} storage location not found",
            label
        ))),
        Some(r) => {
            let is_active: bool = r.get("is_active");
            if !is_active {
                Err(AppError::Validation(format!(
                    "{} storage location is inactive",
                    label
                )))
            } else {
                Ok(())
            }
        }
    }
}

async fn resolve_product_unit_factor(
    conn: &mut PgConnection,
    product_id: Uuid,
    product_unit_id: Uuid,
    unit_id: Uuid,
) -> Result<Decimal, AppError> {
    let row = sqlx::query(
        r#"
        SELECT pu.from_unit_id, pu.factor_to_base, pu.is_active AS unit_active, p.is_active AS product_active
        FROM product_units pu
        JOIN products p ON p.id = pu.product_id
        WHERE pu.id = $1 AND pu.product_id = $2
        "#,
    )
    .bind(product_unit_id)
    .bind(product_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| {
        AppError::Validation(format!(
            "Product unit {} not found for product {}",
            product_unit_id, product_id
        ))
    })?;

    let from_unit_id: Uuid = row.get("from_unit_id");
    let factor_to_base: Decimal = row.get("factor_to_base");
    let unit_active: bool = row.get("unit_active");
    let product_active: bool = row.get("product_active");

    if !product_active {
        return Err(AppError::Validation(format!(
            "Product {} is inactive",
            product_id
        )));
    }
    if !unit_active {
        return Err(AppError::Validation(format!(
            "Product unit {} is inactive",
            product_unit_id
        )));
    }
    if from_unit_id != unit_id {
        return Err(AppError::Validation(
            "Unit ID does not match configured product unit".to_string(),
        ));
    }

    Ok(factor_to_base)
}

async fn fetch_username(conn: &mut PgConnection, user_id: Uuid) -> Result<String, AppError> {
    let username: Option<String> = sqlx::query_scalar("SELECT username FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await?;
    Ok(username.unwrap_or_else(|| "system".to_string()))
}

async fn write_audit_log(
    conn: &mut PgConnection,
    user_id: Uuid,
    username: &str,
    action: &str,
    entity_name: &str,
    entity_id: Uuid,
    new_values: serde_json::Value,
) -> Result<(), AppError> {
    sqlx::query(
        r#"
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id, new_values)
        VALUES ($1, $2, $3, $4, $5, $6)
        "#,
    )
    .bind(user_id)
    .bind(username)
    .bind(action)
    .bind(entity_name)
    .bind(entity_id.to_string())
    .bind(new_values)
    .execute(&mut *conn)
    .await?;
    Ok(())
}

struct PreparedReceiptItem {
    product_id: Uuid,
    product_unit_id: Uuid,
    unit_id: Uuid,
    qty_input: Decimal,
    factor_to_base: Decimal,
    qty_base: Decimal,
    unit_cost_input: Decimal,
    unit_cost_base: Decimal,
    subtotal: Decimal,
    batch_number: String,
    expiry_date: Option<NaiveDate>,
}

pub async fn create_receipt(
    pool: &PgPool,
    data: StockReceiptInput,
    user_id: Uuid,
) -> Result<StockReceiptResult, AppError> {
    if data.items.is_empty() {
        return Err(AppError::Validation(
            "Stock receipt must contain at least one item".to_string(),
        ));
    }

    let payment_type = data.payment_type.trim().to_uppercase();
    if !matches!(
        payment_type.as_str(),
        "CASH" | "CREDIT" | "PARTIAL" | "NON_PURCHASE"
    ) {
        return Err(AppError::Validation(format!(
            "Invalid payment type '{}'. Expected CASH, CREDIT, PARTIAL, or NON_PURCHASE",
            data.payment_type
        )));
    }

    let supplier_name = data
        .supplier_name
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(ref name) = supplier_name {
        validate_max_chars(name, 150, "Supplier name")?;
    }
    let supplier_contact = data
        .supplier_contact
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(ref contact) = supplier_contact {
        validate_max_chars(contact, 100, "Supplier contact")?;
    }

    if matches!(payment_type.as_str(), "CREDIT" | "PARTIAL") && supplier_name.is_none() {
        return Err(AppError::Validation(
            "Supplier name is required for CREDIT or PARTIAL receipts".to_string(),
        ));
    }

    if data.paid_amount < Decimal::ZERO {
        return Err(AppError::Validation(
            "Paid amount cannot be negative".to_string(),
        ));
    }

    let mut tx = pool.begin().await?;
    validate_active_location(&mut tx, data.location_id, "Receipt").await?;
    let username = fetch_username(&mut tx, user_id).await?;

    let mut prepared_items = Vec::with_capacity(data.items.len());
    let mut total_amount = Decimal::ZERO;
    let mut seen_batches: HashSet<(Uuid, String)> = HashSet::new();

    for item in &data.items {
        if item.qty_input <= Decimal::ZERO {
            return Err(AppError::Validation(
                "Receipt item quantity must be greater than zero".to_string(),
            ));
        }
        if item.unit_cost_input < Decimal::ZERO {
            return Err(AppError::Validation(
                "Unit cost cannot be negative".to_string(),
            ));
        }

        let qty_input = item.qty_input.round_dp(4);
        if qty_input <= Decimal::ZERO {
            return Err(AppError::Validation(
                "Receipt item quantity must be greater than zero".to_string(),
            ));
        }
        validate_numeric_18_4(qty_input, "Receipt item quantity")?;

        let factor_to_base = resolve_product_unit_factor(
            &mut tx,
            item.product_id,
            item.product_unit_id,
            item.unit_id,
        )
        .await?;

        let qty_base = checked_mul_dec(qty_input, factor_to_base, "Receipt base quantity")?.round_dp(4);
        if qty_base <= Decimal::ZERO {
            return Err(AppError::Validation(
                "Converted base quantity must be greater than zero".to_string(),
            ));
        }
        validate_numeric_18_4(qty_base, "Receipt base quantity")?;

        let (unit_cost_input, unit_cost_base, subtotal) =
            if let Some(raw_line_total) = item.line_total_input {
                if raw_line_total < Decimal::ZERO {
                    return Err(AppError::Validation(
                        "Receipt line total cannot be negative".to_string(),
                    ));
                }
                let subtotal = raw_line_total.round_dp(2);
                validate_numeric_18_2(subtotal, "Receipt item subtotal")?;
                let unit_cost_input =
                    checked_div_dec(subtotal, qty_input, "Receipt unit cost")?.round_dp(2);
                validate_numeric_18_2(unit_cost_input, "Receipt unit cost")?;
                let unit_cost_base =
                    checked_div_dec(subtotal, qty_base, "Receipt unit cost base")?.round_dp(4);
                validate_numeric_18_4(unit_cost_base, "Receipt unit cost base")?;
                (unit_cost_input, unit_cost_base, subtotal)
            } else {
                let unit_cost_input = item.unit_cost_input.round_dp(2);
                validate_numeric_18_2(unit_cost_input, "Receipt unit cost")?;
                let unit_cost_base =
                    checked_div_dec(unit_cost_input, factor_to_base, "Receipt unit cost base")?
                        .round_dp(4);
                validate_numeric_18_4(unit_cost_base, "Receipt unit cost base")?;
                let subtotal =
                    checked_mul_dec(qty_input, unit_cost_input, "Receipt item subtotal")?.round_dp(2);
                validate_numeric_18_2(subtotal, "Receipt item subtotal")?;
                (unit_cost_input, unit_cost_base, subtotal)
            };

        let batch_number = {
            let trimmed = item.batch_number.trim();
            if trimmed.is_empty() {
                generate_doc_number("BATCH")
            } else {
                trimmed.to_string()
            }
        };

        validate_max_chars(&batch_number, 100, "Batch number")?;

        if !seen_batches.insert((item.product_id, batch_number.clone())) {
            return Err(AppError::Validation(format!(
                "Duplicate batch number '{}' in the same receipt",
                batch_number
            )));
        }

        let batch_exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM inventory_batches WHERE product_id = $1 AND location_id = $2 AND batch_number = $3)",
        )
        .bind(item.product_id)
        .bind(data.location_id)
        .bind(&batch_number)
        .fetch_one(&mut *tx)
        .await?;

        if batch_exists {
            return Err(AppError::Validation(format!(
                "Batch number '{}' already exists for this product at the selected location",
                batch_number
            )));
        }

        total_amount = checked_add_dec(total_amount, subtotal, "Receipt total amount")?;
        prepared_items.push(PreparedReceiptItem {
            product_id: item.product_id,
            product_unit_id: item.product_unit_id,
            unit_id: item.unit_id,
            qty_input,
            factor_to_base,
            qty_base,
            unit_cost_input,
            unit_cost_base,
            subtotal,
            batch_number,
            expiry_date: item.expiry_date,
        });
    }

    total_amount = total_amount.round_dp(2);
    validate_numeric_18_2(total_amount, "Receipt total amount")?;

    let effective_paid_amount = match payment_type.as_str() {
        "CASH" => total_amount,
        "NON_PURCHASE" => Decimal::ZERO,
        "CREDIT" => {
            if total_amount <= Decimal::ZERO {
                return Err(AppError::Validation(
                    "Credit receipt total amount must be greater than zero".to_string(),
                ));
            }
            if data.paid_amount > Decimal::ZERO {
                return Err(AppError::Validation(
                    "CREDIT receipt cannot have paid_amount > 0; use PARTIAL instead".to_string(),
                ));
            }
            Decimal::ZERO
        }
        "PARTIAL" => {
            if total_amount <= Decimal::ZERO {
                return Err(AppError::Validation(
                    "Partial receipt total amount must be greater than zero".to_string(),
                ));
            }
            let paid = data.paid_amount.round_dp(2);
            validate_numeric_18_2(paid, "Paid amount")?;
            if paid < Decimal::ZERO || paid >= total_amount {
                return Err(AppError::Validation(
                    "Partial payment must be >= 0 and strictly less than total amount".to_string(),
                ));
            }
            paid
        }
        _ => unreachable!(),
    };

    let receipt_number = generate_doc_number("REC");
    let notes = data
        .notes
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let receipt_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO stock_receipts (
            receipt_number, supplier_name, supplier_contact, location_id,
            payment_type, due_date, total_amount, paid_amount, status, notes, created_by
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7, $8, 'POSTED', $9, $10)
        RETURNING id
        "#,
    )
    .bind(&receipt_number)
    .bind(&supplier_name)
    .bind(&supplier_contact)
    .bind(data.location_id)
    .bind(&payment_type)
    .bind(data.due_date)
    .bind(total_amount)
    .bind(effective_paid_amount)
    .bind(&notes)
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;

    for item in &prepared_items {
        let batch_id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO inventory_batches (
                product_id, location_id, batch_number, expiry_date,
                initial_qty_base, remaining_qty_base, unit_cost_base,
                source_type, source_id, notes
            )
            VALUES ($1, $2, $3, $4, $5, $5, $6, 'RECEIPT', $7, $8)
            RETURNING id
            "#,
        )
        .bind(item.product_id)
        .bind(data.location_id)
        .bind(&item.batch_number)
        .bind(item.expiry_date)
        .bind(item.qty_base)
        .bind(item.unit_cost_base)
        .bind(receipt_id)
        .bind(&notes)
        .fetch_one(&mut *tx)
        .await?;

        sqlx::query(
            r#"
            INSERT INTO stock_receipt_items (
                receipt_id, product_id, product_unit_id, unit_id,
                qty_input, factor_to_base, qty_base, unit_cost_input,
                subtotal, batch_number, expiry_date, created_batch_id
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)
            "#,
        )
        .bind(receipt_id)
        .bind(item.product_id)
        .bind(item.product_unit_id)
        .bind(item.unit_id)
        .bind(item.qty_input)
        .bind(item.factor_to_base)
        .bind(item.qty_base)
        .bind(item.unit_cost_input)
        .bind(item.subtotal)
        .bind(&item.batch_number)
        .bind(item.expiry_date)
        .bind(batch_id)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"
            INSERT INTO stock_movements (
                product_id, batch_id, location_id, movement_type,
                input_unit_id, input_qty, qty_base_delta, unit_cost_base,
                reference_type, reference_id, notes, created_by
            )
            VALUES ($1, $2, $3, 'RECEIPT', $4, $5, $6, $7, 'STOCK_RECEIPT', $8, $9, $10)
            "#,
        )
        .bind(item.product_id)
        .bind(batch_id)
        .bind(data.location_id)
        .bind(item.unit_id)
        .bind(item.qty_input)
        .bind(item.qty_base)
        .bind(item.unit_cost_base)
        .bind(receipt_id)
        .bind(&notes)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;
    }

    let mut ledger_id: Option<Uuid> = None;
    if matches!(payment_type.as_str(), "CREDIT" | "PARTIAL") {
        let ledger_number = generate_doc_number("PAY");
        let ledger_status = if effective_paid_amount == Decimal::ZERO {
            "OPEN"
        } else {
            "PARTIAL"
        };
        let counterparty_name = supplier_name
            .as_deref()
            .expect("Validated supplier_name above");

        let new_ledger_id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO debt_receivable_ledgers (
                ledger_number, ledger_type, reference_type, reference_id,
                counterparty_name, counterparty_contact, issue_date, due_date,
                total_amount, paid_amount, status, notes, created_by
            )
            VALUES ($1, 'PAYABLE', 'STOCK_RECEIPT', $2, $3, $4, CURRENT_DATE, $5, $6, $7, $8, $9, $10)
            RETURNING id
            "#,
        )
        .bind(&ledger_number)
        .bind(receipt_id)
        .bind(counterparty_name)
        .bind(&supplier_contact)
        .bind(data.due_date)
        .bind(total_amount)
        .bind(effective_paid_amount)
        .bind(ledger_status)
        .bind(&notes)
        .bind(user_id)
        .fetch_one(&mut *tx)
        .await?;

        if effective_paid_amount > Decimal::ZERO {
            let payment_number = generate_doc_number("PMT");
            sqlx::query(
                r#"
                INSERT INTO debt_receivable_payments (
                    payment_number, ledger_id, amount, payment_method, notes, created_by
                )
                VALUES ($1, $2, $3, 'CASH', $4, $5)
                "#,
            )
            .bind(&payment_number)
            .bind(new_ledger_id)
            .bind(effective_paid_amount)
            .bind("Down payment on stock receipt")
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        }

        ledger_id = Some(new_ledger_id);
    }

    write_audit_log(
        &mut tx,
        user_id,
        &username,
        "CREATE",
        "stock_receipts",
        receipt_id,
        serde_json::json!({
            "receipt_number": receipt_number,
            "location_id": data.location_id,
            "payment_type": payment_type,
            "total_amount": total_amount,
            "paid_amount": effective_paid_amount,
            "ledger_id": ledger_id,
            "item_count": prepared_items.len(),
        }),
    )
    .await?;

    tx.commit().await?;

    Ok(StockReceiptResult {
        receipt_id,
        receipt_number,
        total_amount,
        ledger_id,
    })
}

struct PreparedIssueItem {
    original_index: usize,
    product_id: Uuid,
    product_unit_id: Uuid,
    unit_id: Uuid,
    qty_input: Decimal,
    factor_to_base: Decimal,
    qty_base: Decimal,
}

pub async fn create_issue(
    pool: &PgPool,
    data: StockIssueInput,
    user_id: Uuid,
) -> Result<StockIssueResult, AppError> {
    if data.items.is_empty() {
        return Err(AppError::Validation(
            "Stock issue must contain at least one item".to_string(),
        ));
    }

    let reason = data.reason.trim().to_string();
    if reason.is_empty() {
        return Err(AppError::Validation(
            "Issue reason cannot be empty".to_string(),
        ));
    }
    validate_max_chars(&reason, 150, "Issue reason")?;

    let notes = data
        .notes
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut tx = pool.begin().await?;
    validate_active_location(&mut tx, data.location_id, "Issue").await?;
    let username = fetch_username(&mut tx, user_id).await?;

    let mut prepared_items = Vec::with_capacity(data.items.len());
    for (idx, item) in data.items.iter().enumerate() {
        let qty_input = item.qty_input.round_dp(4);
        if qty_input <= Decimal::ZERO {
            return Err(AppError::Validation(
                "Issue item quantity must be greater than zero".to_string(),
            ));
        }
        validate_numeric_18_4(qty_input, "Issue item quantity")?;

        let factor_to_base = resolve_product_unit_factor(
            &mut tx,
            item.product_id,
            item.product_unit_id,
            item.unit_id,
        )
        .await?;

        let qty_base = checked_mul_dec(qty_input, factor_to_base, "Issue base quantity")?.round_dp(4);
        if qty_base <= Decimal::ZERO {
            return Err(AppError::Validation(
                "Converted base quantity must be greater than zero".to_string(),
            ));
        }
        validate_numeric_18_4(qty_base, "Issue base quantity")?;

        prepared_items.push(PreparedIssueItem {
            original_index: idx,
            product_id: item.product_id,
            product_unit_id: item.product_unit_id,
            unit_id: item.unit_id,
            qty_input,
            factor_to_base,
            qty_base,
        });
    }

    // Canonical lock ordering by (product_id, original_index) to prevent AB-BA deadlocks
    let mut lock_order: Vec<usize> = (0..prepared_items.len()).collect();
    lock_order.sort_by_key(|&i| (prepared_items[i].product_id, prepared_items[i].original_index));

    let mut depletion_results: Vec<Option<FifoDepletionResult>> = vec![None; prepared_items.len()];
    for &i in &lock_order {
        let it = &prepared_items[i];
        let res = deplete_fifo(&mut tx, it.product_id, data.location_id, it.qty_base).await?;
        depletion_results[i] = Some(res);
    }

    let issue_number = generate_doc_number("ISS");
    let issue_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO stock_issues (issue_number, location_id, reason, status, notes, created_by)
        VALUES ($1, $2, $3, 'POSTED', $4, $5)
        RETURNING id
        "#,
    )
    .bind(&issue_number)
    .bind(data.location_id)
    .bind(&reason)
    .bind(&notes)
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;

    let mut total_cost_fifo = Decimal::ZERO;
    let movement_notes = notes.clone().or_else(|| Some(reason.clone()));

    for (idx, item) in prepared_items.iter().enumerate() {
        let fifo_res = depletion_results[idx]
            .as_ref()
            .expect("FIFO depletion populated");
        let item_cost_rounded = fifo_res.total_cogs_fifo.round_dp(2);
        validate_numeric_18_2(item_cost_rounded, "Issue item FIFO cost")?;
        total_cost_fifo =
            checked_add_dec(total_cost_fifo, item_cost_rounded, "Issue total FIFO cost")?;

        let issue_item_id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO stock_issue_items (
                issue_id, product_id, product_unit_id, unit_id,
                qty_input, factor_to_base, qty_base, total_cost_fifo
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
            RETURNING id
            "#,
        )
        .bind(issue_id)
        .bind(item.product_id)
        .bind(item.product_unit_id)
        .bind(item.unit_id)
        .bind(item.qty_input)
        .bind(item.factor_to_base)
        .bind(item.qty_base)
        .bind(item_cost_rounded)
        .fetch_one(&mut *tx)
        .await?;

        for alloc in &fifo_res.allocations {
            sqlx::query(
                r#"
                INSERT INTO stock_issue_allocations (
                    issue_item_id, batch_id, qty_base_allocated, unit_cost_base
                )
                VALUES ($1, $2, $3, $4)
                "#,
            )
            .bind(issue_item_id)
            .bind(alloc.batch_id)
            .bind(alloc.qty_base_allocated)
            .bind(alloc.unit_cost_base)
            .execute(&mut *tx)
            .await?;

            let alloc_input_qty =
                checked_div_dec(alloc.qty_base_allocated, item.factor_to_base, "Issue movement input qty")?
                    .round_dp(4);
            validate_numeric_18_4(alloc_input_qty, "Issue movement input qty")?;
            sqlx::query(
                r#"
                INSERT INTO stock_movements (
                    product_id, batch_id, location_id, movement_type,
                    input_unit_id, input_qty, qty_base_delta, unit_cost_base,
                    reference_type, reference_id, notes, created_by
                )
                VALUES ($1, $2, $3, 'ISSUE', $4, $5, $6, $7, 'STOCK_ISSUE', $8, $9, $10)
                "#,
            )
            .bind(item.product_id)
            .bind(alloc.batch_id)
            .bind(data.location_id)
            .bind(item.unit_id)
            .bind(alloc_input_qty)
            .bind(-alloc.qty_base_allocated)
            .bind(alloc.unit_cost_base)
            .bind(issue_id)
            .bind(&movement_notes)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        }
    }

    let total_cost_rounded = total_cost_fifo.round_dp(2);
    validate_numeric_18_2(total_cost_rounded, "Issue total FIFO cost")?;

    write_audit_log(
        &mut tx,
        user_id,
        &username,
        "CREATE",
        "stock_issues",
        issue_id,
        serde_json::json!({
            "issue_number": issue_number,
            "location_id": data.location_id,
            "reason": reason,
            "total_cost_fifo": total_cost_rounded,
            "item_count": data.items.len(),
        }),
    )
    .await?;

    tx.commit().await?;

    Ok(StockIssueResult {
        issue_id,
        issue_number,
        total_cost_fifo: total_cost_rounded,
    })
}

struct PreparedAdjustmentItem {
    original_index: usize,
    product_id: Uuid,
    product_unit_id: Uuid,
    unit_id: Uuid,
    direction: String,
    qty_input: Decimal,
    factor_to_base: Decimal,
    qty_base: Decimal,
    unit_cost_base: Decimal,
    batch_number: Option<String>,
    expiry_date: Option<NaiveDate>,
    created_batch_id: Option<Uuid>,
    specific_batch_id: Option<Uuid>,
    specific_batch_received_at: Option<DateTime<Utc>>,
}

pub async fn create_adjustment(
    pool: &PgPool,
    data: StockAdjustmentInput,
    user_id: Uuid,
) -> Result<StockAdjustmentResult, AppError> {
    if data.items.is_empty() {
        return Err(AppError::Validation(
            "Stock adjustment must contain at least one item".to_string(),
        ));
    }

    let reason = data.reason.trim().to_string();
    if reason.is_empty() {
        return Err(AppError::Validation(
            "Adjustment reason cannot be empty".to_string(),
        ));
    }
    validate_max_chars(&reason, 150, "Adjustment reason")?;

    let notes = data
        .notes
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut tx = pool.begin().await?;
    validate_active_location(&mut tx, data.location_id, "Adjustment").await?;
    let username = fetch_username(&mut tx, user_id).await?;

    let mut seen_in_batches: HashSet<(Uuid, String)> = HashSet::new();
    let mut prepared_items = Vec::with_capacity(data.items.len());

    for (idx, item) in data.items.iter().enumerate() {
        let qty_input = item.qty_input.round_dp(4);
        if qty_input <= Decimal::ZERO {
            return Err(AppError::Validation(
                "Adjustment item quantity must be greater than zero".to_string(),
            ));
        }
        validate_numeric_18_4(qty_input, "Adjustment item quantity")?;

        let direction = item.direction.trim().to_uppercase();
        if direction != "IN" && direction != "OUT" {
            return Err(AppError::Validation(format!(
                "Invalid adjustment direction '{}'. Must be IN or OUT",
                item.direction
            )));
        }

        let factor_to_base = resolve_product_unit_factor(
            &mut tx,
            item.product_id,
            item.product_unit_id,
            item.unit_id,
        )
        .await?;

        let qty_base =
            checked_mul_dec(qty_input, factor_to_base, "Adjustment base quantity")?.round_dp(4);
        if qty_base <= Decimal::ZERO {
            return Err(AppError::Validation(
                "Converted base quantity must be greater than zero".to_string(),
            ));
        }
        validate_numeric_18_4(qty_base, "Adjustment base quantity")?;

        if direction == "IN" {
            let unit_cost_base = item.unit_cost_base.unwrap_or(Decimal::ZERO).round_dp(4);
            if unit_cost_base < Decimal::ZERO {
                return Err(AppError::Validation(
                    "Adjustment IN unit cost cannot be negative".to_string(),
                ));
            }
            validate_numeric_18_4(unit_cost_base, "Adjustment IN unit cost")?;

            let batch_number = item
                .batch_number
                .as_deref()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| generate_doc_number("ADJB"));

            validate_max_chars(&batch_number, 100, "Batch number")?;

            if !seen_in_batches.insert((item.product_id, batch_number.clone())) {
                return Err(AppError::Validation(format!(
                    "Duplicate batch number '{}' in the same adjustment",
                    batch_number
                )));
            }

            let batch_exists: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM inventory_batches WHERE product_id = $1 AND location_id = $2 AND batch_number = $3)",
            )
            .bind(item.product_id)
            .bind(data.location_id)
            .bind(&batch_number)
            .fetch_one(&mut *tx)
            .await?;

            if batch_exists {
                return Err(AppError::Validation(format!(
                    "Batch number '{}' already exists for this product at the selected location",
                    batch_number
                )));
            }

            prepared_items.push(PreparedAdjustmentItem {
                original_index: idx,
                product_id: item.product_id,
                product_unit_id: item.product_unit_id,
                unit_id: item.unit_id,
                direction,
                qty_input,
                factor_to_base,
                qty_base,
                unit_cost_base,
                batch_number: Some(batch_number),
                expiry_date: item.expiry_date,
                created_batch_id: None,
                specific_batch_id: None,
                specific_batch_received_at: None,
            });
        } else {
            let specific_batch_number = item
                .batch_number
                .as_deref()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            if let Some(ref bn) = specific_batch_number {
                validate_max_chars(bn, 100, "Batch number")?;
            }

            prepared_items.push(PreparedAdjustmentItem {
                original_index: idx,
                product_id: item.product_id,
                product_unit_id: item.product_unit_id,
                unit_id: item.unit_id,
                direction,
                qty_input,
                factor_to_base,
                qty_base,
                unit_cost_base: Decimal::ZERO,
                batch_number: specific_batch_number,
                expiry_date: None,
                created_batch_id: None,
                specific_batch_id: None,
                specific_batch_received_at: None,
            });
        }
    }

    let adjustment_number = generate_doc_number("ADJ");
    let adjustment_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO stock_adjustments (adjustment_number, location_id, reason, notes, created_by)
        VALUES ($1, $2, $3, $4, $5)
        RETURNING id
        "#,
    )
    .bind(&adjustment_number)
    .bind(data.location_id)
    .bind(&reason)
    .bind(&notes)
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;

    // Insert IN batches first (new rows, no lock contention on existing batches)
    // so any subsequent OUT item in the same adjustment can reference them if needed.
    for item in &mut prepared_items {
        if item.direction == "IN" {
            let batch_number = item.batch_number.as_deref().expect("IN batch_number set");
            let batch_id: Uuid = sqlx::query_scalar(
                r#"
                INSERT INTO inventory_batches (
                    product_id, location_id, batch_number, expiry_date,
                    initial_qty_base, remaining_qty_base, unit_cost_base,
                    source_type, source_id, notes
                )
                VALUES ($1, $2, $3, $4, $5, $5, $6, 'ADJUSTMENT', $7, $8)
                RETURNING id
                "#,
            )
            .bind(item.product_id)
            .bind(data.location_id)
            .bind(batch_number)
            .bind(item.expiry_date)
            .bind(item.qty_base)
            .bind(item.unit_cost_base)
            .bind(adjustment_id)
            .bind(&notes)
            .fetch_one(&mut *tx)
            .await?;
            item.created_batch_id = Some(batch_id);
        }
    }

    // Resolve specific batch targets for OUT items now that IN batches are inserted
    for item in &mut prepared_items {
        if item.direction == "OUT" {
            if let Some(ref bn) = item.batch_number {
                let row = sqlx::query(
                    "SELECT id, received_at FROM inventory_batches WHERE product_id = $1 AND location_id = $2 AND batch_number = $3",
                )
                .bind(item.product_id)
                .bind(data.location_id)
                .bind(bn)
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| {
                    AppError::NotFound(format!(
                        "Batch '{}' not found for product at selected location",
                        bn
                    ))
                })?;
                item.specific_batch_id = Some(row.get::<Uuid, _>("id"));
                item.specific_batch_received_at = Some(row.get::<DateTime<Utc>, _>("received_at"));
            }
        }
    }

    // Canonical lock ordering for OUT adjustments:
    // (product_id, fifo_first=0 vs specific=1, received_at, batch_id, original_index)
    let mut out_lock_order: Vec<usize> = prepared_items
        .iter()
        .enumerate()
        .filter(|(_, it)| it.direction == "OUT")
        .map(|(i, _)| i)
        .collect();
    out_lock_order.sort_by_key(|&i| {
        let it = &prepared_items[i];
        (
            it.product_id,
            if it.specific_batch_id.is_some() { 1u8 } else { 0u8 },
            it.specific_batch_received_at,
            it.specific_batch_id,
            it.original_index,
        )
    });

    let mut out_results: Vec<Option<(Vec<FifoAllocation>, Decimal)>> =
        vec![None; prepared_items.len()];
    for &i in &out_lock_order {
        let it = &prepared_items[i];
        let res = if let Some(batch_id) = it.specific_batch_id {
            let alloc = deplete_specific_batch(&mut tx, batch_id, it.qty_base).await?;
            let cogs = checked_mul_dec(
                alloc.qty_base_allocated,
                alloc.unit_cost_base,
                "Adjustment COGS",
            )?;
            (vec![alloc], cogs)
        } else {
            let res = deplete_fifo(&mut tx, it.product_id, data.location_id, it.qty_base).await?;
            (res.allocations, res.total_cogs_fifo)
        };
        out_results[i] = Some(res);
    }

    let movement_notes = notes.clone().or_else(|| Some(reason.clone()));

    for (idx, item) in prepared_items.iter().enumerate() {
        if item.direction == "IN" {
            let batch_number = item.batch_number.as_deref().expect("IN batch_number set");
            let batch_id = item.created_batch_id.expect("IN created_batch_id set");

            let adj_item_id: Uuid = sqlx::query_scalar(
                r#"
                INSERT INTO stock_adjustment_items (
                    adjustment_id, product_id, product_unit_id, unit_id,
                    direction, qty_input, factor_to_base, qty_base,
                    unit_cost_base, batch_number, expiry_date
                )
                VALUES ($1, $2, $3, $4, 'IN', $5, $6, $7, $8, $9, $10)
                RETURNING id
                "#,
            )
            .bind(adjustment_id)
            .bind(item.product_id)
            .bind(item.product_unit_id)
            .bind(item.unit_id)
            .bind(item.qty_input)
            .bind(item.factor_to_base)
            .bind(item.qty_base)
            .bind(item.unit_cost_base)
            .bind(batch_number)
            .bind(item.expiry_date)
            .fetch_one(&mut *tx)
            .await?;

            sqlx::query(
                r#"
                INSERT INTO stock_adjustment_allocations (
                    adjustment_item_id, batch_id, qty_base_allocated, unit_cost_base
                )
                VALUES ($1, $2, $3, $4)
                "#,
            )
            .bind(adj_item_id)
            .bind(batch_id)
            .bind(item.qty_base)
            .bind(item.unit_cost_base)
            .execute(&mut *tx)
            .await?;

            sqlx::query(
                r#"
                INSERT INTO stock_movements (
                    product_id, batch_id, location_id, movement_type,
                    input_unit_id, input_qty, qty_base_delta, unit_cost_base,
                    reference_type, reference_id, notes, created_by
                )
                VALUES ($1, $2, $3, 'ADJUSTMENT_IN', $4, $5, $6, $7, 'STOCK_ADJUSTMENT', $8, $9, $10)
                "#,
            )
            .bind(item.product_id)
            .bind(batch_id)
            .bind(data.location_id)
            .bind(item.unit_id)
            .bind(item.qty_input)
            .bind(item.qty_base)
            .bind(item.unit_cost_base)
            .bind(adjustment_id)
            .bind(&movement_notes)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        } else {
            let (allocations, total_cogs) = out_results[idx]
                .as_ref()
                .expect("OUT adjustment depletion populated");

            let avg_cost =
                checked_div_dec(*total_cogs, item.qty_base, "Adjustment average unit cost")?
                    .round_dp(4);
            validate_numeric_18_4(avg_cost, "Adjustment average unit cost")?;

            let adj_item_id: Uuid = sqlx::query_scalar(
                r#"
                INSERT INTO stock_adjustment_items (
                    adjustment_id, product_id, product_unit_id, unit_id,
                    direction, qty_input, factor_to_base, qty_base,
                    unit_cost_base, batch_number, expiry_date
                )
                VALUES ($1, $2, $3, $4, 'OUT', $5, $6, $7, $8, $9, NULL)
                RETURNING id
                "#,
            )
            .bind(adjustment_id)
            .bind(item.product_id)
            .bind(item.product_unit_id)
            .bind(item.unit_id)
            .bind(item.qty_input)
            .bind(item.factor_to_base)
            .bind(item.qty_base)
            .bind(avg_cost)
            .bind(&item.batch_number)
            .fetch_one(&mut *tx)
            .await?;

            for alloc in allocations {
                sqlx::query(
                    r#"
                    INSERT INTO stock_adjustment_allocations (
                        adjustment_item_id, batch_id, qty_base_allocated, unit_cost_base
                    )
                    VALUES ($1, $2, $3, $4)
                    "#,
                )
                .bind(adj_item_id)
                .bind(alloc.batch_id)
                .bind(alloc.qty_base_allocated)
                .bind(alloc.unit_cost_base)
                .execute(&mut *tx)
                .await?;

                let alloc_input_qty = checked_div_dec(
                    alloc.qty_base_allocated,
                    item.factor_to_base,
                    "Adjustment movement input qty",
                )?
                .round_dp(4);
                validate_numeric_18_4(alloc_input_qty, "Adjustment movement input qty")?;
                sqlx::query(
                    r#"
                    INSERT INTO stock_movements (
                        product_id, batch_id, location_id, movement_type,
                        input_unit_id, input_qty, qty_base_delta, unit_cost_base,
                        reference_type, reference_id, notes, created_by
                    )
                    VALUES ($1, $2, $3, 'ADJUSTMENT_OUT', $4, $5, $6, $7, 'STOCK_ADJUSTMENT', $8, $9, $10)
                    "#,
                )
                .bind(item.product_id)
                .bind(alloc.batch_id)
                .bind(data.location_id)
                .bind(item.unit_id)
                .bind(alloc_input_qty)
                .bind(-alloc.qty_base_allocated)
                .bind(alloc.unit_cost_base)
                .bind(adjustment_id)
                .bind(&movement_notes)
                .bind(user_id)
                .execute(&mut *tx)
                .await?;
            }
        }
    }

    write_audit_log(
        &mut tx,
        user_id,
        &username,
        "CREATE",
        "stock_adjustments",
        adjustment_id,
        serde_json::json!({
            "adjustment_number": adjustment_number,
            "location_id": data.location_id,
            "reason": reason,
            "item_count": data.items.len(),
        }),
    )
    .await?;

    tx.commit().await?;

    Ok(StockAdjustmentResult {
        adjustment_id,
        adjustment_number,
    })
}

struct PreparedTransferItem {
    original_index: usize,
    product_id: Uuid,
    product_unit_id: Uuid,
    unit_id: Uuid,
    qty_input: Decimal,
    factor_to_base: Decimal,
    qty_base: Decimal,
}

pub async fn create_transfer(
    pool: &PgPool,
    data: StockTransferInput,
    user_id: Uuid,
) -> Result<StockTransferResult, AppError> {
    if data.from_location_id == data.to_location_id {
        return Err(AppError::Validation(
            "Source and destination locations must be different".to_string(),
        ));
    }

    if data.items.is_empty() {
        return Err(AppError::Validation(
            "Stock transfer must contain at least one item".to_string(),
        ));
    }

    let notes = data
        .notes
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut tx = pool.begin().await?;
    // Canonical lock ordering on storage_locations to prevent AB-BA deadlocks
    // between opposite-direction transfers (A->B vs B->A) and location_delete/location_update.
    let mut loc_checks = [
        (data.from_location_id, "Source"),
        (data.to_location_id, "Destination"),
    ];
    loc_checks.sort_by_key(|(id, _)| *id);
    for (loc_id, label) in loc_checks {
        validate_active_location(&mut tx, loc_id, label).await?;
    }
    let username = fetch_username(&mut tx, user_id).await?;

    let mut prepared_items = Vec::with_capacity(data.items.len());
    for (idx, item) in data.items.iter().enumerate() {
        let qty_input = item.qty_input.round_dp(4);
        if qty_input <= Decimal::ZERO {
            return Err(AppError::Validation(
                "Transfer item quantity must be greater than zero".to_string(),
            ));
        }
        validate_numeric_18_4(qty_input, "Transfer item quantity")?;

        let factor_to_base = resolve_product_unit_factor(
            &mut tx,
            item.product_id,
            item.product_unit_id,
            item.unit_id,
        )
        .await?;

        let qty_base =
            checked_mul_dec(qty_input, factor_to_base, "Transfer base quantity")?.round_dp(4);
        if qty_base <= Decimal::ZERO {
            return Err(AppError::Validation(
                "Converted base quantity must be greater than zero".to_string(),
            ));
        }
        validate_numeric_18_4(qty_base, "Transfer base quantity")?;

        prepared_items.push(PreparedTransferItem {
            original_index: idx,
            product_id: item.product_id,
            product_unit_id: item.product_unit_id,
            unit_id: item.unit_id,
            qty_input,
            factor_to_base,
            qty_base,
        });
    }

    // Canonical lock ordering by (product_id, original_index) to prevent AB-BA deadlocks
    let mut lock_order: Vec<usize> = (0..prepared_items.len()).collect();
    lock_order.sort_by_key(|&i| (prepared_items[i].product_id, prepared_items[i].original_index));

    let mut depletion_results: Vec<Option<FifoDepletionResult>> = vec![None; prepared_items.len()];
    for &i in &lock_order {
        let it = &prepared_items[i];
        let res = deplete_fifo(&mut tx, it.product_id, data.from_location_id, it.qty_base).await?;
        depletion_results[i] = Some(res);
    }

    let transfer_number = generate_doc_number("TRF");
    let transfer_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO stock_transfers (transfer_number, from_location_id, to_location_id, notes, created_by)
        VALUES ($1, $2, $3, $4, $5)
        RETURNING id
        "#,
    )
    .bind(&transfer_number)
    .bind(data.from_location_id)
    .bind(data.to_location_id)
    .bind(&notes)
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;

    let mut transfer_item_ids = Vec::with_capacity(prepared_items.len());
    for item in &prepared_items {
        let transfer_item_id: Uuid = sqlx::query_scalar(
            r#"
            INSERT INTO stock_transfer_items (
                transfer_id, product_id, product_unit_id, unit_id,
                qty_input, factor_to_base, qty_base
            )
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            RETURNING id
            "#,
        )
        .bind(transfer_id)
        .bind(item.product_id)
        .bind(item.product_unit_id)
        .bind(item.unit_id)
        .bind(item.qty_input)
        .bind(item.factor_to_base)
        .bind(item.qty_base)
        .fetch_one(&mut *tx)
        .await?;
        transfer_item_ids.push(transfer_item_id);
    }

    // Iterate in canonical (product_id, original_index) order when inserting destination batches
    // so concurrent multi-item transfers from distinct sources cannot deadlock on unique index checks.
    for &idx in &lock_order {
        let item = &prepared_items[idx];
        let transfer_item_id = transfer_item_ids[idx];

        let fifo_res = depletion_results[idx]
            .as_ref()
            .expect("FIFO depletion populated");

        for alloc in &fifo_res.allocations {
            let exists_at_dest: bool = sqlx::query_scalar(
                "SELECT EXISTS(SELECT 1 FROM inventory_batches WHERE product_id = $1 AND location_id = $2 AND batch_number = $3)",
            )
            .bind(item.product_id)
            .bind(data.to_location_id)
            .bind(&alloc.batch_number)
            .fetch_one(&mut *tx)
            .await?;

            let mut dest_batch_number = if !exists_at_dest {
                alloc.batch_number.clone()
            } else {
                let suffix = format!("-TRF-{}", Uuid::new_v4().simple().to_string()[..6].to_uppercase());
                let max_prefix_len = 100usize.saturating_sub(suffix.len());
                let prefix: String = alloc.batch_number.chars().take(max_prefix_len).collect();
                format!("{}{}", prefix, suffix)
            };

            let mut dest_batch_id_opt: Option<Uuid> = None;
            for _attempt in 0..16 {
                dest_batch_id_opt = sqlx::query_scalar(
                    r#"
                    INSERT INTO inventory_batches (
                        product_id, location_id, batch_number, received_at, expiry_date,
                        initial_qty_base, remaining_qty_base, unit_cost_base,
                        source_type, source_id, notes
                    )
                    VALUES ($1, $2, $3, $4, $5, $6, $6, $7, 'TRANSFER', $8, $9)
                    ON CONFLICT (product_id, location_id, batch_number) DO NOTHING
                    RETURNING id
                    "#,
                )
                .bind(item.product_id)
                .bind(data.to_location_id)
                .bind(&dest_batch_number)
                .bind(alloc.received_at)
                .bind(alloc.expiry_date)
                .bind(alloc.qty_base_allocated)
                .bind(alloc.unit_cost_base)
                .bind(transfer_id)
                .bind(&notes)
                .fetch_optional(&mut *tx)
                .await?;

                if dest_batch_id_opt.is_some() {
                    break;
                }

                let suffix = format!("-TRF-{}", Uuid::new_v4().simple().to_string()[..6].to_uppercase());
                let max_prefix_len = 100usize.saturating_sub(suffix.len());
                let prefix: String = alloc.batch_number.chars().take(max_prefix_len).collect();
                dest_batch_number = format!("{}{}", prefix, suffix);
            }

            let dest_batch_id = dest_batch_id_opt.ok_or_else(|| {
                AppError::Database(
                    "Failed to allocate unique destination batch number during transfer".to_string(),
                )
            })?;

            sqlx::query(
                r#"
                INSERT INTO stock_transfer_allocations (
                    transfer_item_id, source_batch_id, dest_batch_id,
                    qty_base_allocated, unit_cost_base
                )
                VALUES ($1, $2, $3, $4, $5)
                "#,
            )
            .bind(transfer_item_id)
            .bind(alloc.batch_id)
            .bind(dest_batch_id)
            .bind(alloc.qty_base_allocated)
            .bind(alloc.unit_cost_base)
            .execute(&mut *tx)
            .await?;

            let alloc_input_qty = checked_div_dec(
                alloc.qty_base_allocated,
                item.factor_to_base,
                "Transfer movement input qty",
            )?
            .round_dp(4);
            validate_numeric_18_4(alloc_input_qty, "Transfer movement input qty")?;

            // Movement 1: TRANSFER_OUT at source location
            sqlx::query(
                r#"
                INSERT INTO stock_movements (
                    product_id, batch_id, location_id, movement_type,
                    input_unit_id, input_qty, qty_base_delta, unit_cost_base,
                    reference_type, reference_id, notes, created_by
                )
                VALUES ($1, $2, $3, 'TRANSFER_OUT', $4, $5, $6, $7, 'STOCK_TRANSFER', $8, $9, $10)
                "#,
            )
            .bind(item.product_id)
            .bind(alloc.batch_id)
            .bind(data.from_location_id)
            .bind(item.unit_id)
            .bind(alloc_input_qty)
            .bind(-alloc.qty_base_allocated)
            .bind(alloc.unit_cost_base)
            .bind(transfer_id)
            .bind(&notes)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;

            // Movement 2: TRANSFER_IN at destination location
            sqlx::query(
                r#"
                INSERT INTO stock_movements (
                    product_id, batch_id, location_id, movement_type,
                    input_unit_id, input_qty, qty_base_delta, unit_cost_base,
                    reference_type, reference_id, notes, created_by
                )
                VALUES ($1, $2, $3, 'TRANSFER_IN', $4, $5, $6, $7, 'STOCK_TRANSFER', $8, $9, $10)
                "#,
            )
            .bind(item.product_id)
            .bind(dest_batch_id)
            .bind(data.to_location_id)
            .bind(item.unit_id)
            .bind(alloc_input_qty)
            .bind(alloc.qty_base_allocated)
            .bind(alloc.unit_cost_base)
            .bind(transfer_id)
            .bind(&notes)
            .bind(user_id)
            .execute(&mut *tx)
            .await?;
        }
    }

    write_audit_log(
        &mut tx,
        user_id,
        &username,
        "CREATE",
        "stock_transfers",
        transfer_id,
        serde_json::json!({
            "transfer_number": transfer_number,
            "from_location_id": data.from_location_id,
            "to_location_id": data.to_location_id,
            "item_count": data.items.len(),
        }),
    )
    .await?;

    tx.commit().await?;

    Ok(StockTransferResult {
        transfer_id,
        transfer_number,
    })
}
