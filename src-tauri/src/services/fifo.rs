use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use sqlx::{PgConnection, Row};
use uuid::Uuid;

use crate::error::AppError;
use crate::services::{checked_add_dec, checked_mul_dec, validate_numeric_18_4};

#[derive(Debug, Clone)]
pub struct FifoAllocation {
    pub batch_id: Uuid,
    pub batch_number: String,
    pub received_at: DateTime<Utc>,
    pub expiry_date: Option<NaiveDate>,
    pub qty_base_allocated: Decimal,
    pub unit_cost_base: Decimal,
}

#[derive(Debug, Clone)]
pub struct FifoDepletionResult {
    pub allocations: Vec<FifoAllocation>,
    pub total_cogs_fifo: Decimal,
    pub total_qty_depleted: Decimal,
}

pub async fn deplete_fifo(
    conn: &mut PgConnection,
    product_id: Uuid,
    location_id: Uuid,
    needed_qty_base: Decimal,
) -> Result<FifoDepletionResult, AppError> {
    let needed_qty_base = needed_qty_base.round_dp(4);
    if needed_qty_base <= Decimal::ZERO {
        return Err(AppError::Validation(
            "Depletion quantity must be greater than zero".to_string(),
        ));
    }
    validate_numeric_18_4(needed_qty_base, "Depletion quantity")?;

    // Query batches ordered by oldest received_at with row lock FOR UPDATE
    let rows = sqlx::query(
        r#"
        SELECT id, batch_number, received_at, expiry_date, remaining_qty_base, unit_cost_base
        FROM inventory_batches
        WHERE product_id = $1 AND location_id = $2 AND remaining_qty_base > 0
        ORDER BY received_at ASC, id ASC
        FOR UPDATE
        "#,
    )
    .bind(product_id)
    .bind(location_id)
    .fetch_all(&mut *conn)
    .await?;

    let mut remaining_needed = needed_qty_base;
    let mut total_cogs = Decimal::ZERO;
    let mut allocations = Vec::new();

    for row in rows {
        let batch_id: Uuid = row.get("id");
        let batch_number: String = row.get("batch_number");
        let received_at: DateTime<Utc> = row.get("received_at");
        let expiry_date: Option<NaiveDate> = row.get("expiry_date");
        let batch_remaining: Decimal = row.get("remaining_qty_base");
        let unit_cost: Decimal = row.get("unit_cost_base");

        let allocate_qty = if batch_remaining >= remaining_needed {
            remaining_needed
        } else {
            batch_remaining
        };

        let new_batch_remaining = batch_remaining - allocate_qty;
        sqlx::query("UPDATE inventory_batches SET remaining_qty_base = $1 WHERE id = $2")
            .bind(new_batch_remaining)
            .bind(batch_id)
            .execute(&mut *conn)
            .await?;

        let item_cogs = checked_mul_dec(allocate_qty, unit_cost, "FIFO allocation COGS")?;
        total_cogs = checked_add_dec(total_cogs, item_cogs, "FIFO total COGS")?;

        allocations.push(FifoAllocation {
            batch_id,
            batch_number,
            received_at,
            expiry_date,
            qty_base_allocated: allocate_qty,
            unit_cost_base: unit_cost,
        });

        remaining_needed -= allocate_qty;
        if remaining_needed == Decimal::ZERO {
            break;
        }
    }

    if remaining_needed > Decimal::ZERO {
        let available = needed_qty_base - remaining_needed;
        return Err(AppError::Validation(format!(
            "Insufficient stock for product. Required: {}, Available: {}",
            needed_qty_base, available
        )));
    }

    Ok(FifoDepletionResult {
        allocations,
        total_cogs_fifo: total_cogs,
        total_qty_depleted: needed_qty_base,
    })
}

pub async fn deplete_specific_batch(
    conn: &mut PgConnection,
    batch_id: Uuid,
    needed_qty_base: Decimal,
) -> Result<FifoAllocation, AppError> {
    let needed_qty_base = needed_qty_base.round_dp(4);
    if needed_qty_base <= Decimal::ZERO {
        return Err(AppError::Validation(
            "Depletion quantity must be greater than zero".to_string(),
        ));
    }
    validate_numeric_18_4(needed_qty_base, "Depletion quantity")?;

    let row = sqlx::query(
        r#"
        SELECT id, batch_number, received_at, expiry_date, remaining_qty_base, unit_cost_base
        FROM inventory_batches
        WHERE id = $1
        FOR UPDATE
        "#,
    )
    .bind(batch_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Inventory batch {} not found", batch_id)))?;

    let batch_number: String = row.get("batch_number");
    let received_at: DateTime<Utc> = row.get("received_at");
    let expiry_date: Option<NaiveDate> = row.get("expiry_date");
    let batch_remaining: Decimal = row.get("remaining_qty_base");
    let unit_cost: Decimal = row.get("unit_cost_base");

    if batch_remaining < needed_qty_base {
        return Err(AppError::Validation(format!(
            "Insufficient stock in batch '{}'. Required: {}, Available: {}",
            batch_number, needed_qty_base, batch_remaining
        )));
    }

    let new_remaining = batch_remaining - needed_qty_base;
    sqlx::query("UPDATE inventory_batches SET remaining_qty_base = $1 WHERE id = $2")
        .bind(new_remaining)
        .bind(batch_id)
        .execute(&mut *conn)
        .await?;

    Ok(FifoAllocation {
        batch_id,
        batch_number,
        received_at,
        expiry_date,
        qty_base_allocated: needed_qty_base,
        unit_cost_base: unit_cost,
    })
}

pub async fn restore_batch_stock(
    conn: &mut PgConnection,
    batch_id: Uuid,
    restore_qty_base: Decimal,
) -> Result<(), AppError> {
    let restore_qty_base = restore_qty_base.round_dp(4);
    if restore_qty_base <= Decimal::ZERO {
        return Err(AppError::Validation(
            "Restore quantity must be greater than zero".to_string(),
        ));
    }
    validate_numeric_18_4(restore_qty_base, "Restore quantity")?;

    let row = sqlx::query(
        r#"
        SELECT initial_qty_base, remaining_qty_base
        FROM inventory_batches
        WHERE id = $1
        FOR UPDATE
        "#,
    )
    .bind(batch_id)
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Inventory batch {} not found", batch_id)))?;

    let initial_qty: Decimal = row.get("initial_qty_base");
    let current_remaining: Decimal = row.get("remaining_qty_base");
    let new_remaining = checked_add_dec(
        current_remaining,
        restore_qty_base,
        "Restored batch remaining quantity",
    )?;

    if new_remaining > initial_qty {
        return Err(AppError::Validation(format!(
            "Cannot restore {} units to batch {}: would exceed initial batch quantity ({})",
            restore_qty_base, batch_id, initial_qty
        )));
    }

    sqlx::query("UPDATE inventory_batches SET remaining_qty_base = $1 WHERE id = $2")
        .bind(new_remaining)
        .bind(batch_id)
        .execute(&mut *conn)
        .await?;

    Ok(())
}
