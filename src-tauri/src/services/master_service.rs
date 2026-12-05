use std::collections::{HashMap, HashSet};
use rand::Rng;
use rust_decimal::Decimal;
use sqlx::{PgConnection, PgPool, Postgres, Row, Transaction};
use uuid::Uuid;

use crate::error::AppError;
use crate::models::master::{
    Category, CategoryInput, Product, ProductCreateInput, ProductUnitDetail,
    ProductUpdateInput, ProductWithUnits, StorageLocation, StorageLocationInput, Unit, UnitInput,
};
use crate::services::unit_resolver::{
    resolve_and_validate_units, validate_stock_threshold_units,
};
use crate::services::{validate_max_chars, validate_numeric_18_2, validate_numeric_18_4};

const DEFAULT_POS_LOCK_KEY: i64 = 0x4C55_4E41_504F_5301;

// ==========================================
// Category Operations
// ==========================================

pub async fn category_list(pool: &PgPool) -> Result<Vec<Category>, AppError> {
    let rows = sqlx::query_as::<_, Category>(
        "SELECT id, name, description, is_active, created_at, updated_at FROM categories ORDER BY name ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn category_create(pool: &PgPool, data: CategoryInput) -> Result<Category, AppError> {
    let name = data.name.trim();
    if name.is_empty() {
        return Err(AppError::Validation("Category name cannot be empty".to_string()));
    }
    validate_max_chars(name, 120, "Category name")?;

    let existing: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM categories WHERE LOWER(name) = LOWER($1)")
        .bind(name)
        .fetch_optional(pool)
        .await?;
    if existing.is_some() {
        return Err(AppError::Validation(format!("Category with name '{}' already exists", name)));
    }

    let is_active = data.is_active.unwrap_or(true);
    let desc = data.description.map(|d| d.trim().to_string()).filter(|d| !d.is_empty());

    let category = sqlx::query_as::<_, Category>(
        "INSERT INTO categories (name, description, is_active) VALUES ($1, $2, $3) RETURNING id, name, description, is_active, created_at, updated_at",
    )
    .bind(name)
    .bind(desc)
    .bind(is_active)
    .fetch_one(pool)
    .await?;

    Ok(category)
}

pub async fn category_update(pool: &PgPool, id: Uuid, data: CategoryInput) -> Result<Category, AppError> {
    let name = data.name.trim();
    if name.is_empty() {
        return Err(AppError::Validation("Category name cannot be empty".to_string()));
    }
    validate_max_chars(name, 120, "Category name")?;

    let existing: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM categories WHERE LOWER(name) = LOWER($1) AND id != $2")
        .bind(name)
        .bind(id)
        .fetch_optional(pool)
        .await?;
    if existing.is_some() {
        return Err(AppError::Validation(format!("Category with name '{}' already exists", name)));
    }

    let desc = data.description.map(|d| d.trim().to_string()).filter(|d| !d.is_empty());

    let updated = sqlx::query_as::<_, Category>(
        "UPDATE categories SET name = $1, description = $2, is_active = COALESCE($3, is_active), updated_at = NOW() WHERE id = $4 RETURNING id, name, description, is_active, created_at, updated_at",
    )
    .bind(name)
    .bind(desc)
    .bind(data.is_active)
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Category with ID '{}' not found", id)))?;

    Ok(updated)
}

pub async fn category_delete(pool: &PgPool, id: Uuid) -> Result<(), AppError> {
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM products WHERE category_id = $1")
        .bind(id)
        .fetch_one(pool)
        .await?;
    if count > 0 {
        return Err(AppError::Validation(
            "Cannot delete category because it is assigned to existing products. Reassign or delete the products first."
                .to_string(),
        ));
    }

    let rows_affected = sqlx::query("DELETE FROM categories WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?
        .rows_affected();

    if rows_affected == 0 {
        return Err(AppError::NotFound(format!("Category with ID '{}' not found", id)));
    }

    Ok(())
}

// ==========================================
// Unit of Measure Operations
// ==========================================

const VALID_MEASUREMENT_TYPES: &[&str] = &[
    "COUNT", "WEIGHT", "VOLUME", "LENGTH", "AREA", "PACKAGING", "OTHER",
];

pub async fn unit_list(pool: &PgPool) -> Result<Vec<Unit>, AppError> {
    let rows = sqlx::query_as::<_, Unit>(
        "SELECT id, name, symbol, measurement_type, is_active, created_at, updated_at FROM units ORDER BY name ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn unit_create(pool: &PgPool, data: UnitInput) -> Result<Unit, AppError> {
    let name = data.name.trim();
    let symbol = data.symbol.trim();
    let m_type = data.measurement_type.trim().to_uppercase();

    if name.is_empty() {
        return Err(AppError::Validation("Unit name cannot be empty".to_string()));
    }
    validate_max_chars(name, 80, "Unit name")?;
    if symbol.is_empty() {
        return Err(AppError::Validation("Unit symbol cannot be empty".to_string()));
    }
    validate_max_chars(symbol, 20, "Unit symbol")?;
    if !VALID_MEASUREMENT_TYPES.contains(&m_type.as_str()) {
        return Err(AppError::Validation(format!(
            "Invalid measurement type '{}'. Valid types: {:?}",
            m_type, VALID_MEASUREMENT_TYPES
        )));
    }

    let existing_name: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM units WHERE LOWER(name) = LOWER($1)")
        .bind(name)
        .fetch_optional(pool)
        .await?;
    if existing_name.is_some() {
        return Err(AppError::Validation(format!("Unit with name '{}' already exists", name)));
    }

    let existing_sym: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM units WHERE LOWER(symbol) = LOWER($1)")
        .bind(symbol)
        .fetch_optional(pool)
        .await?;
    if existing_sym.is_some() {
        return Err(AppError::Validation(format!("Unit with symbol '{}' already exists", symbol)));
    }

    let is_active = data.is_active.unwrap_or(true);

    let unit = sqlx::query_as::<_, Unit>(
        "INSERT INTO units (name, symbol, measurement_type, is_active) VALUES ($1, $2, $3, $4) RETURNING id, name, symbol, measurement_type, is_active, created_at, updated_at",
    )
    .bind(name)
    .bind(symbol)
    .bind(m_type)
    .bind(is_active)
    .fetch_one(pool)
    .await?;

    Ok(unit)
}

pub async fn unit_update(pool: &PgPool, id: Uuid, data: UnitInput) -> Result<Unit, AppError> {
    let name = data.name.trim();
    let symbol = data.symbol.trim();
    let m_type = data.measurement_type.trim().to_uppercase();

    if name.is_empty() {
        return Err(AppError::Validation("Unit name cannot be empty".to_string()));
    }
    validate_max_chars(name, 80, "Unit name")?;
    if symbol.is_empty() {
        return Err(AppError::Validation("Unit symbol cannot be empty".to_string()));
    }
    validate_max_chars(symbol, 20, "Unit symbol")?;
    if !VALID_MEASUREMENT_TYPES.contains(&m_type.as_str()) {
        return Err(AppError::Validation(format!(
            "Invalid measurement type '{}'. Valid types: {:?}",
            m_type, VALID_MEASUREMENT_TYPES
        )));
    }

    let existing_name: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM units WHERE LOWER(name) = LOWER($1) AND id != $2")
        .bind(name)
        .bind(id)
        .fetch_optional(pool)
        .await?;
    if existing_name.is_some() {
        return Err(AppError::Validation(format!("Unit with name '{}' already exists", name)));
    }

    let existing_sym: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM units WHERE LOWER(symbol) = LOWER($1) AND id != $2")
        .bind(symbol)
        .bind(id)
        .fetch_optional(pool)
        .await?;
    if existing_sym.is_some() {
        return Err(AppError::Validation(format!("Unit with symbol '{}' already exists", symbol)));
    }

    let updated = sqlx::query_as::<_, Unit>(
        "UPDATE units SET name = $1, symbol = $2, measurement_type = $3, is_active = COALESCE($4, is_active), updated_at = NOW() WHERE id = $5 RETURNING id, name, symbol, measurement_type, is_active, created_at, updated_at",
    )
    .bind(name)
    .bind(symbol)
    .bind(m_type)
    .bind(data.is_active)
    .bind(id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Unit with ID '{}' not found", id)))?;

    Ok(updated)
}

pub async fn unit_delete(pool: &PgPool, id: Uuid) -> Result<(), AppError> {
    let product_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM products WHERE base_unit_id = $1 OR min_stock_unit_id = $1 OR reorder_point_unit_id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    if product_count > 0 {
        return Err(AppError::Validation(
            "Cannot delete unit because it is used as a base unit or threshold unit in existing products."
                .to_string(),
        ));
    }

    let conversion_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM product_units WHERE from_unit_id = $1 OR to_unit_id = $1",
    )
    .bind(id)
    .fetch_one(pool)
    .await?;
    if conversion_count > 0 {
        return Err(AppError::Validation(
            "Cannot delete unit because it is used in product unit conversions.".to_string(),
        ));
    }

    let rows_affected = sqlx::query("DELETE FROM units WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?
        .rows_affected();

    if rows_affected == 0 {
        return Err(AppError::NotFound(format!("Unit with ID '{}' not found", id)));
    }

    Ok(())
}

// ==========================================
// Storage Location Operations & Single Default POS
// ==========================================

pub async fn location_list(pool: &PgPool) -> Result<Vec<StorageLocation>, AppError> {
    let rows = sqlx::query_as::<_, StorageLocation>(
        "SELECT id, name, location, description, is_default_pos, is_active, created_at, updated_at FROM storage_locations ORDER BY is_default_pos DESC, name ASC",
    )
    .fetch_all(pool)
    .await?;
    Ok(rows)
}

pub async fn location_create(pool: &PgPool, data: StorageLocationInput) -> Result<StorageLocation, AppError> {
    let name = data.name.trim();
    let location_str = data.location.trim();

    if name.is_empty() {
        return Err(AppError::Validation("Storage location name cannot be empty".to_string()));
    }
    validate_max_chars(name, 120, "Storage location name")?;
    if location_str.is_empty() {
        return Err(AppError::Validation("Physical location / rack description cannot be empty".to_string()));
    }
    validate_max_chars(location_str, 255, "Storage location")?;

    let existing: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM storage_locations WHERE LOWER(name) = LOWER($1)")
        .bind(name)
        .fetch_optional(pool)
        .await?;
    if existing.is_some() {
        return Err(AppError::Validation(format!("Storage location with name '{}' already exists", name)));
    }

    let is_active = data.is_active.unwrap_or(true);
    if data.is_default_pos && !is_active {
        return Err(AppError::Validation(
            "Default POS storage location must be active".to_string(),
        ));
    }

    let desc = data.description.map(|d| d.trim().to_string()).filter(|d| !d.is_empty());

    let mut tx = pool.begin().await?;

    if data.is_default_pos {
        sqlx::query("SELECT pg_advisory_xact_lock($1)")
            .bind(DEFAULT_POS_LOCK_KEY)
            .execute(&mut *tx)
            .await?;

        // Lock any existing default POS row in canonical ascending id order before updating
        sqlx::query("SELECT id FROM storage_locations WHERE is_default_pos = TRUE ORDER BY id ASC FOR UPDATE")
            .fetch_all(&mut *tx)
            .await?;

        // Unset any current default POS location inside transaction
        sqlx::query("UPDATE storage_locations SET is_default_pos = FALSE, updated_at = NOW() WHERE is_default_pos = TRUE")
            .execute(&mut *tx)
            .await?;
    }

    let location = sqlx::query_as::<_, StorageLocation>(
        "INSERT INTO storage_locations (name, location, description, is_default_pos, is_active) VALUES ($1, $2, $3, $4, $5) RETURNING id, name, location, description, is_default_pos, is_active, created_at, updated_at",
    )
    .bind(name)
    .bind(location_str)
    .bind(desc)
    .bind(data.is_default_pos)
    .bind(is_active)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(location)
}

pub async fn location_update(pool: &PgPool, id: Uuid, data: StorageLocationInput) -> Result<StorageLocation, AppError> {
    let name = data.name.trim();
    let location_str = data.location.trim();

    if name.is_empty() {
        return Err(AppError::Validation("Storage location name cannot be empty".to_string()));
    }
    validate_max_chars(name, 120, "Storage location name")?;
    if location_str.is_empty() {
        return Err(AppError::Validation("Physical location / rack description cannot be empty".to_string()));
    }
    validate_max_chars(location_str, 255, "Storage location")?;

    let existing_name: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM storage_locations WHERE LOWER(name) = LOWER($1) AND id != $2")
        .bind(name)
        .bind(id)
        .fetch_optional(pool)
        .await?;
    if existing_name.is_some() {
        return Err(AppError::Validation(format!("Storage location with name '{}' already exists", name)));
    }

    let desc = data.description.map(|d| d.trim().to_string()).filter(|d| !d.is_empty());

    let mut tx = pool.begin().await?;

    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(DEFAULT_POS_LOCK_KEY)
        .execute(&mut *tx)
        .await?;

    let current: StorageLocation = if data.is_default_pos {
        // Lock both target row and any current default POS row in canonical ascending id order
        // to prevent AB-BA deadlocks with concurrent create_transfer (FOR SHARE in id ASC order).
        let locked_rows: Vec<StorageLocation> = sqlx::query_as(
            "SELECT id, name, location, description, is_default_pos, is_active, created_at, updated_at FROM storage_locations WHERE id = $1 OR is_default_pos = TRUE ORDER BY id ASC FOR UPDATE",
        )
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;

        locked_rows
            .into_iter()
            .find(|r| r.id == id)
            .ok_or_else(|| AppError::NotFound(format!("Storage location with ID '{}' not found", id)))?
    } else {
        sqlx::query_as(
            "SELECT id, name, location, description, is_default_pos, is_active, created_at, updated_at FROM storage_locations WHERE id = $1 FOR UPDATE",
        )
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| AppError::NotFound(format!("Storage location with ID '{}' not found", id)))?
    };

    // Safety guard: cannot unset default POS without assigning another
    if current.is_default_pos && !data.is_default_pos {
        return Err(AppError::Validation(
            "Cannot unset default POS storage location. Set another location as default POS instead.".to_string(),
        ));
    }

    let effective_is_active = data.is_active.unwrap_or(current.is_active);
    if data.is_default_pos && !effective_is_active {
        return Err(AppError::Validation(
            "Cannot deactivate or set an inactive storage location as default POS".to_string(),
        ));
    }

    if data.is_default_pos && !current.is_default_pos {
        sqlx::query("UPDATE storage_locations SET is_default_pos = FALSE, updated_at = NOW() WHERE is_default_pos = TRUE AND id != $1")
            .bind(id)
            .execute(&mut *tx)
            .await?;
    }

    let updated = sqlx::query_as::<_, StorageLocation>(
        "UPDATE storage_locations SET name = $1, location = $2, description = $3, is_default_pos = $4, is_active = COALESCE($5, is_active), updated_at = NOW() WHERE id = $6 RETURNING id, name, location, description, is_default_pos, is_active, created_at, updated_at",
    )
    .bind(name)
    .bind(location_str)
    .bind(desc)
    .bind(data.is_default_pos)
    .bind(data.is_active)
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(updated)
}

pub async fn location_set_default_pos(pool: &PgPool, id: Uuid) -> Result<(), AppError> {
    let mut tx = pool.begin().await?;

    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(DEFAULT_POS_LOCK_KEY)
        .execute(&mut *tx)
        .await?;

    // Lock both target row and any current default POS row in canonical ascending id order
    // to prevent AB-BA deadlocks with concurrent create_transfer (FOR SHARE in id ASC order).
    let locked_rows: Vec<StorageLocation> = sqlx::query_as(
        "SELECT id, name, location, description, is_default_pos, is_active, created_at, updated_at FROM storage_locations WHERE id = $1 OR is_default_pos = TRUE ORDER BY id ASC FOR UPDATE",
    )
    .bind(id)
    .fetch_all(&mut *tx)
    .await?;

    let loc = locked_rows
        .into_iter()
        .find(|r| r.id == id)
        .ok_or_else(|| AppError::NotFound(format!("Storage location with ID '{}' not found", id)))?;

    if !loc.is_active {
        return Err(AppError::Validation(
            "Cannot set an inactive storage location as default POS".to_string(),
        ));
    }

    if loc.is_default_pos {
        tx.commit().await?;
        return Ok(());
    }

    sqlx::query("UPDATE storage_locations SET is_default_pos = FALSE, updated_at = NOW() WHERE is_default_pos = TRUE AND id != $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;

    sqlx::query("UPDATE storage_locations SET is_default_pos = TRUE, updated_at = NOW() WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    Ok(())
}

pub async fn location_delete(pool: &PgPool, id: Uuid) -> Result<(), AppError> {
    let mut tx = pool.begin().await?;

    sqlx::query("SELECT pg_advisory_xact_lock($1)")
        .bind(DEFAULT_POS_LOCK_KEY)
        .execute(&mut *tx)
        .await?;

    let loc: StorageLocation = sqlx::query_as(
        "SELECT id, name, location, description, is_default_pos, is_active, created_at, updated_at FROM storage_locations WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Storage location with ID '{}' not found", id)))?;

    if loc.is_default_pos {
        return Err(AppError::Validation(
            "Cannot delete default POS storage location. Assign another default location first.".to_string(),
        ));
    }

    let batch_count: i64 = sqlx::query_scalar("SELECT count(*) FROM inventory_batches WHERE location_id = $1")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    if batch_count > 0 {
        return Err(AppError::Validation(
            "Cannot delete storage location with existing inventory batches.".to_string(),
        ));
    }

    let sale_count: i64 = sqlx::query_scalar("SELECT count(*) FROM sales WHERE location_id = $1")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    if sale_count > 0 {
        return Err(AppError::Validation(
            "Cannot delete storage location with existing sales history.".to_string(),
        ));
    }

    let receipt_count: i64 = sqlx::query_scalar("SELECT count(*) FROM stock_receipts WHERE location_id = $1")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    if receipt_count > 0 {
        return Err(AppError::Validation(
            "Cannot delete storage location with existing stock receipts.".to_string(),
        ));
    }

    let issue_count: i64 = sqlx::query_scalar("SELECT count(*) FROM stock_issues WHERE location_id = $1")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    if issue_count > 0 {
        return Err(AppError::Validation(
            "Cannot delete storage location with existing stock issues.".to_string(),
        ));
    }

    let adjustment_count: i64 = sqlx::query_scalar("SELECT count(*) FROM stock_adjustments WHERE location_id = $1")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    if adjustment_count > 0 {
        return Err(AppError::Validation(
            "Cannot delete storage location with existing stock adjustments.".to_string(),
        ));
    }

    let transfer_count: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM stock_transfers WHERE from_location_id = $1 OR to_location_id = $1",
    )
    .bind(id)
    .fetch_one(&mut *tx)
    .await?;
    if transfer_count > 0 {
        return Err(AppError::Validation(
            "Cannot delete storage location with existing stock transfers.".to_string(),
        ));
    }

    let movement_count: i64 = sqlx::query_scalar("SELECT count(*) FROM stock_movements WHERE location_id = $1")
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;
    if movement_count > 0 {
        return Err(AppError::Validation(
            "Cannot delete storage location with existing stock movement history.".to_string(),
        ));
    }

    let rows_affected = sqlx::query("DELETE FROM storage_locations WHERE id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?
        .rows_affected();

    if rows_affected == 0 {
        return Err(AppError::NotFound(format!("Storage location with ID '{}' not found", id)));
    }

    tx.commit().await?;

    Ok(())
}

// ==========================================
// Product & Chained Unit Conversions Operations
// ==========================================

pub async fn get_product_with_units(pool: &PgPool, product_id: Uuid) -> Result<ProductWithUnits, AppError> {
    #[derive(sqlx::FromRow)]
    struct ProductJoinRow {
        id: Uuid,
        sku: String,
        name: String,
        description: Option<String>,
        category_id: Uuid,
        base_unit_id: Uuid,
        min_stock_qty: Decimal,
        min_stock_unit_id: Uuid,
        reorder_point_qty: Decimal,
        reorder_point_unit_id: Uuid,
        is_active: bool,
        created_at: chrono::DateTime<chrono::Utc>,
        updated_at: chrono::DateTime<chrono::Utc>,
        category_name: String,
        base_unit_symbol: String,
    }

    let row = sqlx::query_as::<_, ProductJoinRow>(
        r#"
        SELECT
            p.id, p.sku, p.name, p.description, p.category_id, p.base_unit_id,
            p.min_stock_qty, p.min_stock_unit_id, p.reorder_point_qty, p.reorder_point_unit_id,
            p.is_active, p.created_at, p.updated_at,
            c.name as category_name,
            u.symbol as base_unit_symbol
        FROM products p
        JOIN categories c ON p.category_id = c.id
        JOIN units u ON p.base_unit_id = u.id
        WHERE p.id = $1
        "#,
    )
    .bind(product_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Product with ID '{}' not found", product_id)))?;

    #[derive(sqlx::FromRow)]
    struct UnitDetailRow {
        id: Uuid,
        product_id: Uuid,
        from_unit_id: Uuid,
        from_unit_name: String,
        from_unit_symbol: String,
        to_unit_id: Uuid,
        to_unit_symbol: String,
        conversion_factor: Decimal,
        factor_to_base: Decimal,
        barcode: Option<String>,
        selling_price: Decimal,
        is_base_unit: bool,
        is_active: bool,
    }

    let unit_rows = sqlx::query_as::<_, UnitDetailRow>(
        r#"
        SELECT
            pu.id, pu.product_id, pu.from_unit_id,
            uf.name as from_unit_name,
            uf.symbol as from_unit_symbol,
            pu.to_unit_id,
            ut.symbol as to_unit_symbol,
            pu.conversion_factor, pu.factor_to_base,
            pu.barcode, pu.selling_price,
            pu.is_base_unit, pu.is_active
        FROM product_units pu
        JOIN units uf ON pu.from_unit_id = uf.id
        JOIN units ut ON pu.to_unit_id = ut.id
        WHERE pu.product_id = $1
        ORDER BY pu.is_base_unit DESC, pu.factor_to_base ASC
        "#,
    )
    .bind(product_id)
    .fetch_all(pool)
    .await?;

    let units = unit_rows
        .into_iter()
        .map(|u| ProductUnitDetail {
            id: u.id,
            product_id: u.product_id,
            from_unit_id: u.from_unit_id,
            from_unit_name: u.from_unit_name,
            from_unit_symbol: u.from_unit_symbol,
            to_unit_id: u.to_unit_id,
            to_unit_symbol: u.to_unit_symbol,
            conversion_factor: u.conversion_factor,
            factor_to_base: u.factor_to_base,
            barcode: u.barcode,
            selling_price: u.selling_price,
            is_base_unit: u.is_base_unit,
            is_active: u.is_active,
        })
        .collect();

    let product = Product {
        id: row.id,
        sku: row.sku,
        name: row.name,
        description: row.description,
        category_id: row.category_id,
        base_unit_id: row.base_unit_id,
        min_stock_qty: row.min_stock_qty,
        min_stock_unit_id: row.min_stock_unit_id,
        reorder_point_qty: row.reorder_point_qty,
        reorder_point_unit_id: row.reorder_point_unit_id,
        is_active: row.is_active,
        created_at: row.created_at,
        updated_at: row.updated_at,
    };

    Ok(ProductWithUnits {
        product,
        category_name: row.category_name,
        base_unit_symbol: row.base_unit_symbol,
        units,
    })
}

pub async fn product_list(pool: &PgPool) -> Result<Vec<ProductWithUnits>, AppError> {
    #[derive(sqlx::FromRow)]
    struct ProductJoinRow {
        id: Uuid,
        sku: String,
        name: String,
        description: Option<String>,
        category_id: Uuid,
        base_unit_id: Uuid,
        min_stock_qty: Decimal,
        min_stock_unit_id: Uuid,
        reorder_point_qty: Decimal,
        reorder_point_unit_id: Uuid,
        is_active: bool,
        created_at: chrono::DateTime<chrono::Utc>,
        updated_at: chrono::DateTime<chrono::Utc>,
        category_name: String,
        base_unit_symbol: String,
    }

    let products = sqlx::query_as::<_, ProductJoinRow>(
        r#"
        SELECT
            p.id, p.sku, p.name, p.description, p.category_id, p.base_unit_id,
            p.min_stock_qty, p.min_stock_unit_id, p.reorder_point_qty, p.reorder_point_unit_id,
            p.is_active, p.created_at, p.updated_at,
            c.name as category_name,
            u.symbol as base_unit_symbol
        FROM products p
        JOIN categories c ON p.category_id = c.id
        JOIN units u ON p.base_unit_id = u.id
        ORDER BY p.name ASC
        "#,
    )
    .fetch_all(pool)
    .await?;

    if products.is_empty() {
        return Ok(Vec::new());
    }

    #[derive(sqlx::FromRow)]
    struct UnitDetailRow {
        id: Uuid,
        product_id: Uuid,
        from_unit_id: Uuid,
        from_unit_name: String,
        from_unit_symbol: String,
        to_unit_id: Uuid,
        to_unit_symbol: String,
        conversion_factor: Decimal,
        factor_to_base: Decimal,
        barcode: Option<String>,
        selling_price: Decimal,
        is_base_unit: bool,
        is_active: bool,
    }

    let all_units = sqlx::query_as::<_, UnitDetailRow>(
        r#"
        SELECT
            pu.id, pu.product_id, pu.from_unit_id,
            uf.name as from_unit_name,
            uf.symbol as from_unit_symbol,
            pu.to_unit_id,
            ut.symbol as to_unit_symbol,
            pu.conversion_factor, pu.factor_to_base,
            pu.barcode, pu.selling_price,
            pu.is_base_unit, pu.is_active
        FROM product_units pu
        JOIN units uf ON pu.from_unit_id = uf.id
        JOIN units ut ON pu.to_unit_id = ut.id
        ORDER BY pu.is_base_unit DESC, pu.factor_to_base ASC
        "#,
    )
    .fetch_all(pool)
    .await?;

    let mut units_by_product: HashMap<Uuid, Vec<ProductUnitDetail>> = HashMap::new();
    for u in all_units {
        units_by_product
            .entry(u.product_id)
            .or_default()
            .push(ProductUnitDetail {
                id: u.id,
                product_id: u.product_id,
                from_unit_id: u.from_unit_id,
                from_unit_name: u.from_unit_name,
                from_unit_symbol: u.from_unit_symbol,
                to_unit_id: u.to_unit_id,
                to_unit_symbol: u.to_unit_symbol,
                conversion_factor: u.conversion_factor,
                factor_to_base: u.factor_to_base,
                barcode: u.barcode,
                selling_price: u.selling_price,
                is_base_unit: u.is_base_unit,
                is_active: u.is_active,
            });
    }

    let result = products
        .into_iter()
        .map(|row| {
            let units = units_by_product.remove(&row.id).unwrap_or_default();
            let product = Product {
                id: row.id,
                sku: row.sku,
                name: row.name,
                description: row.description,
                category_id: row.category_id,
                base_unit_id: row.base_unit_id,
                min_stock_qty: row.min_stock_qty,
                min_stock_unit_id: row.min_stock_unit_id,
                reorder_point_qty: row.reorder_point_qty,
                reorder_point_unit_id: row.reorder_point_unit_id,
                is_active: row.is_active,
                created_at: row.created_at,
                updated_at: row.updated_at,
            };
            ProductWithUnits {
                product,
                category_name: row.category_name,
                base_unit_symbol: row.base_unit_symbol,
                units,
            }
        })
        .collect();

    Ok(result)
}

async fn validate_active_category(conn: &mut PgConnection, category_id: Uuid) -> Result<(), AppError> {
    let row = sqlx::query("SELECT is_active FROM categories WHERE id = $1 FOR SHARE")
        .bind(category_id)
        .fetch_optional(&mut *conn)
        .await?;
    match row {
        None => Err(AppError::Validation(format!(
            "Category with ID '{}' does not exist",
            category_id
        ))),
        Some(r) => {
            if !r.get::<bool, _>("is_active") {
                return Err(AppError::Validation(format!(
                    "Category '{}' is inactive and cannot be assigned",
                    category_id
                )));
            }
            Ok(())
        }
    }
}

async fn validate_active_units(conn: &mut PgConnection, unit_ids: &[Uuid]) -> Result<(), AppError> {
    let mut unique_ids = Vec::new();
    let mut seen = HashSet::new();
    for &uid in unit_ids {
        if seen.insert(uid) {
            unique_ids.push(uid);
        }
    }
    if unique_ids.is_empty() {
        return Ok(());
    }
    unique_ids.sort();

    let rows = sqlx::query("SELECT id, name, is_active FROM units WHERE id = ANY($1) ORDER BY id ASC FOR SHARE")
        .bind(&unique_ids)
        .fetch_all(&mut *conn)
        .await?;

    let mut found: HashMap<Uuid, (String, bool)> = HashMap::with_capacity(rows.len());
    for r in rows {
        found.insert(r.get("id"), (r.get("name"), r.get("is_active")));
    }

    for uid in unique_ids {
        match found.get(&uid) {
            None => {
                return Err(AppError::Validation(format!(
                    "Unit with ID '{}' does not exist",
                    uid
                )));
            }
            Some((uname, is_active)) => {
                if !is_active {
                    return Err(AppError::Validation(format!(
                        "Unit '{}' ({}) is inactive and cannot be assigned",
                        uname, uid
                    )));
                }
            }
        }
    }

    Ok(())
}

async fn generate_unique_sku(conn: &mut PgConnection) -> Result<String, AppError> {
    for _ in 0..30 {
        let num: u16 = rand::thread_rng().gen_range(0..10_000);
        let candidate = format!("Prod-{:04}", num);
        let exists: bool =
            sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM products WHERE LOWER(sku) = LOWER($1))")
                .bind(&candidate)
                .fetch_one(&mut *conn)
                .await?;
        if !exists {
            return Ok(candidate);
        }
    }
    let suffix = &Uuid::new_v4().simple().to_string()[..6].to_uppercase();
    Ok(format!("Prod-{}", suffix))
}

pub async fn product_create(pool: &PgPool, data: ProductCreateInput) -> Result<ProductWithUnits, AppError> {
    let provided_sku = data.sku.trim().to_string();
    let name = data.name.trim();

    if !provided_sku.is_empty() {
        validate_max_chars(&provided_sku, 80, "Product SKU")?;
    }
    if name.is_empty() {
        return Err(AppError::Validation("Product name cannot be empty".to_string()));
    }
    validate_max_chars(name, 200, "Product name")?;
    if data.min_stock_qty < Decimal::ZERO {
        return Err(AppError::Validation("min_stock_qty cannot be negative".to_string()));
    }
    if data.reorder_point_qty < Decimal::ZERO {
        return Err(AppError::Validation("reorder_point_qty cannot be negative".to_string()));
    }
    let min_stock_qty = data.min_stock_qty.round_dp(4);
    let reorder_point_qty = data.reorder_point_qty.round_dp(4);
    validate_numeric_18_4(min_stock_qty, "min_stock_qty")?;
    validate_numeric_18_4(reorder_point_qty, "reorder_point_qty")?;

    // 2. Resolve DAG unit conversions & validate threshold units
    let resolved = resolve_and_validate_units(data.base_unit_id, &data.units)?;
    validate_stock_threshold_units(&resolved, data.min_stock_unit_id, data.reorder_point_unit_id)?;

    // Map resolved (conversion_factor, factor_to_base) by from_unit_id
    let factor_map: HashMap<Uuid, (Decimal, Decimal)> = resolved
        .into_iter()
        .map(|r| (r.from_unit_id, (r.conversion_factor, r.factor_to_base)))
        .collect();

    // 3. Barcode validation: length, duplicate in payload & in DB across all products
    let mut payload_barcodes = HashSet::new();
    let mut check_barcodes = Vec::new();
    for u in &data.units {
        if let Some(ref bc) = u.barcode {
            let trimmed = bc.trim();
            if !trimmed.is_empty() {
                validate_max_chars(trimmed, 100, "Barcode")?;
                if !payload_barcodes.insert(trimmed.to_string()) {
                    return Err(AppError::Validation(format!(
                        "Duplicate barcode '{}' found within product units payload",
                        trimmed
                    )));
                }
                check_barcodes.push(trimmed.to_string());
            }
        }
    }

    // 4. Atomic Transaction: Validate active category/units, SKU, barcodes, and insert product + product_units
    let desc = data.description.map(|d| d.trim().to_string()).filter(|d| !d.is_empty());
    let mut tx: Transaction<'_, Postgres> = pool.begin().await?;

    let sku = if provided_sku.is_empty() {
        generate_unique_sku(&mut *tx).await?
    } else {
        let existing_sku: Option<(Uuid,)> =
            sqlx::query_as("SELECT id FROM products WHERE LOWER(sku) = LOWER($1)")
                .bind(&provided_sku)
                .fetch_optional(&mut *tx)
                .await?;
        if existing_sku.is_some() {
            return Err(AppError::Validation(format!(
                "Product with SKU '{}' already exists",
                provided_sku
            )));
        }
        provided_sku
    };

    validate_active_category(&mut *tx, data.category_id).await?;
    let mut referenced_unit_ids = vec![
        data.base_unit_id,
        data.min_stock_unit_id,
        data.reorder_point_unit_id,
    ];
    for u in &data.units {
        referenced_unit_ids.push(u.from_unit_id);
        referenced_unit_ids.push(u.to_unit_id);
    }
    validate_active_units(&mut *tx, &referenced_unit_ids).await?;

    if !check_barcodes.is_empty() {
        let existing_bc: Option<(String,)> = sqlx::query_as(
            "SELECT barcode FROM product_units WHERE barcode = ANY($1) LIMIT 1",
        )
        .bind(&check_barcodes)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((conflict_bc,)) = existing_bc {
            return Err(AppError::Validation(format!(
                "Barcode '{}' is already assigned to another product unit",
                conflict_bc
            )));
        }
    }

    let product_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO products (
            sku, name, description, category_id, base_unit_id,
            min_stock_qty, min_stock_unit_id, reorder_point_qty, reorder_point_unit_id, is_active
        ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, TRUE)
        RETURNING id
        "#,
    )
    .bind(&sku)
    .bind(name)
    .bind(desc)
    .bind(data.category_id)
    .bind(data.base_unit_id)
    .bind(min_stock_qty)
    .bind(data.min_stock_unit_id)
    .bind(reorder_point_qty)
    .bind(data.reorder_point_unit_id)
    .fetch_one(&mut *tx)
    .await?;

    for u in &data.units {
        let (conversion_factor, factor_to_base) = factor_map
            .get(&u.from_unit_id)
            .copied()
            .ok_or_else(|| AppError::Validation("Missing factor to base for unit".to_string()))?;

        let clean_barcode = u
            .barcode
            .as_ref()
            .map(|b| b.trim().to_string())
            .filter(|b| !b.is_empty());

        let selling_price = u.selling_price.round_dp(2);
        if selling_price < Decimal::ZERO {
            return Err(AppError::Validation("Selling price cannot be negative".to_string()));
        }
        validate_numeric_18_2(selling_price, "Selling price")?;

        sqlx::query(
            r#"
            INSERT INTO product_units (
                product_id, from_unit_id, to_unit_id, conversion_factor,
                factor_to_base, barcode, selling_price, is_base_unit, is_active
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, TRUE)
            "#,
        )
        .bind(product_id)
        .bind(u.from_unit_id)
        .bind(u.to_unit_id)
        .bind(conversion_factor)
        .bind(factor_to_base)
        .bind(clean_barcode)
        .bind(selling_price)
        .bind(u.is_base_unit)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    get_product_with_units(pool, product_id).await
}

pub async fn product_update(
    pool: &PgPool,
    id: Uuid,
    data: ProductUpdateInput,
) -> Result<ProductWithUnits, AppError> {
    let sku = data.sku.trim();
    let name = data.name.trim();

    if sku.is_empty() {
        return Err(AppError::Validation("Product SKU cannot be empty".to_string()));
    }
    validate_max_chars(sku, 80, "Product SKU")?;
    if name.is_empty() {
        return Err(AppError::Validation("Product name cannot be empty".to_string()));
    }
    validate_max_chars(name, 200, "Product name")?;
    if data.min_stock_qty < Decimal::ZERO {
        return Err(AppError::Validation("min_stock_qty cannot be negative".to_string()));
    }
    if data.reorder_point_qty < Decimal::ZERO {
        return Err(AppError::Validation("reorder_point_qty cannot be negative".to_string()));
    }
    let min_stock_qty = data.min_stock_qty.round_dp(4);
    let reorder_point_qty = data.reorder_point_qty.round_dp(4);
    validate_numeric_18_4(min_stock_qty, "min_stock_qty")?;
    validate_numeric_18_4(reorder_point_qty, "reorder_point_qty")?;

    // Resolve DAG unit conversions & validate threshold units
    let resolved = resolve_and_validate_units(data.base_unit_id, &data.units)?;
    validate_stock_threshold_units(&resolved, data.min_stock_unit_id, data.reorder_point_unit_id)?;

    let factor_map: HashMap<Uuid, (Decimal, Decimal)> = resolved
        .into_iter()
        .map(|r| (r.from_unit_id, (r.conversion_factor, r.factor_to_base)))
        .collect();

    // Barcode validation: length & duplicate in payload
    let mut payload_barcodes = HashSet::new();
    let mut check_barcodes = Vec::new();
    for u in &data.units {
        if let Some(ref bc) = u.barcode {
            let trimmed = bc.trim();
            if !trimmed.is_empty() {
                validate_max_chars(trimmed, 100, "Barcode")?;
                if !payload_barcodes.insert(trimmed.to_string()) {
                    return Err(AppError::Validation(format!(
                        "Duplicate barcode '{}' found within product units payload",
                        trimmed
                    )));
                }
                check_barcodes.push(trimmed.to_string());
            }
        }
    }

    // Atomic Transaction: Lock product, validate active category/units, update product + upsert product_units
    let desc = data.description.map(|d| d.trim().to_string()).filter(|d| !d.is_empty());
    let mut tx: Transaction<'_, Postgres> = pool.begin().await?;

    let existing: Product = sqlx::query_as(
        "SELECT id, sku, name, description, category_id, base_unit_id, min_stock_qty, min_stock_unit_id, reorder_point_qty, reorder_point_unit_id, is_active, created_at, updated_at FROM products WHERE id = $1 FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Product with ID '{}' not found", id)))?;

    let reactivating = data.is_active && !existing.is_active;
    if reactivating || data.category_id != existing.category_id {
        validate_active_category(&mut *tx, data.category_id).await?;
    }

    let units_to_validate = if reactivating {
        let mut all_units = vec![
            data.base_unit_id,
            data.min_stock_unit_id,
            data.reorder_point_unit_id,
        ];
        for u in &data.units {
            all_units.push(u.from_unit_id);
            all_units.push(u.to_unit_id);
        }
        all_units
    } else {
        let existing_pu_rows = sqlx::query(
            "SELECT from_unit_id, to_unit_id FROM product_units WHERE product_id = $1",
        )
        .bind(id)
        .fetch_all(&mut *tx)
        .await?;
        let mut previously_referenced_units = HashSet::from([
            existing.base_unit_id,
            existing.min_stock_unit_id,
            existing.reorder_point_unit_id,
        ]);
        for r in existing_pu_rows {
            previously_referenced_units.insert(r.get("from_unit_id"));
            previously_referenced_units.insert(r.get("to_unit_id"));
        }

        let mut newly_referenced_units = Vec::new();
        for uid in [
            data.base_unit_id,
            data.min_stock_unit_id,
            data.reorder_point_unit_id,
        ] {
            if !previously_referenced_units.contains(&uid) {
                newly_referenced_units.push(uid);
            }
        }
        for u in &data.units {
            if !previously_referenced_units.contains(&u.from_unit_id) {
                newly_referenced_units.push(u.from_unit_id);
            }
            if !previously_referenced_units.contains(&u.to_unit_id) {
                newly_referenced_units.push(u.to_unit_id);
            }
        }
        newly_referenced_units
    };
    validate_active_units(&mut *tx, &units_to_validate).await?;

    // Guard against changing base_unit_id if inventory batches exist
    if existing.base_unit_id != data.base_unit_id {
        let batch_count: i64 = sqlx::query_scalar("SELECT count(*) FROM inventory_batches WHERE product_id = $1")
            .bind(id)
            .fetch_one(&mut *tx)
            .await?;
        if batch_count > 0 {
            return Err(AppError::Validation(
                "Cannot change base unit because inventory batches exist for this product".to_string(),
            ));
        }
    }

    // Check SKU uniqueness
    let existing_sku: Option<(Uuid,)> = sqlx::query_as("SELECT id FROM products WHERE LOWER(sku) = LOWER($1) AND id != $2")
        .bind(sku)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
    if existing_sku.is_some() {
        return Err(AppError::Validation(format!("Product with SKU '{}' already exists", sku)));
    }

    // Check DB barcode conflicts (excluding this product's units)
    if !check_barcodes.is_empty() {
        let conflict: Option<(String,)> = sqlx::query_as(
            "SELECT barcode FROM product_units WHERE barcode = ANY($1) AND product_id != $2 LIMIT 1",
        )
        .bind(&check_barcodes)
        .bind(id)
        .fetch_optional(&mut *tx)
        .await?;
        if let Some((conflict_bc,)) = conflict {
            return Err(AppError::Validation(format!(
                "Barcode '{}' is already assigned to another product",
                conflict_bc
            )));
        }
    }

    sqlx::query(
        r#"
        UPDATE products SET
            sku = $1, name = $2, description = $3, category_id = $4, base_unit_id = $5,
            min_stock_qty = $6, min_stock_unit_id = $7, reorder_point_qty = $8,
            reorder_point_unit_id = $9, is_active = $10, updated_at = NOW()
        WHERE id = $11
        "#,
    )
    .bind(&sku)
    .bind(name)
    .bind(desc)
    .bind(data.category_id)
    .bind(data.base_unit_id)
    .bind(min_stock_qty)
    .bind(data.min_stock_unit_id)
    .bind(reorder_point_qty)
    .bind(data.reorder_point_unit_id)
    .bind(data.is_active)
    .bind(id)
    .execute(&mut *tx)
    .await?;

    // Delete units that are no longer in payload
    let incoming_from_units: Vec<Uuid> = data.units.iter().map(|u| u.from_unit_id).collect();
    let delete_result = sqlx::query(
        "DELETE FROM product_units WHERE product_id = $1 AND NOT (from_unit_id = ANY($2))",
    )
    .bind(id)
    .bind(&incoming_from_units)
    .execute(&mut *tx)
    .await;

    if let Err(e) = delete_result {
        return Err(AppError::Validation(format!(
            "Cannot remove unit conversion because it is referenced in transactions: {}",
            e
        )));
    }

    // Clear existing barcodes for this product first so intra-product barcode swaps
    // between units do not collide on idx_product_units_barcode_unique mid-loop.
    sqlx::query("UPDATE product_units SET barcode = NULL WHERE product_id = $1")
        .bind(id)
        .execute(&mut *tx)
        .await?;

    // Upsert remaining units
    for u in &data.units {
        let (conversion_factor, factor_to_base) = factor_map
            .get(&u.from_unit_id)
            .copied()
            .ok_or_else(|| AppError::Validation("Missing factor to base for unit".to_string()))?;

        let clean_barcode = u
            .barcode
            .as_ref()
            .map(|b| b.trim().to_string())
            .filter(|b| !b.is_empty());

        let selling_price = u.selling_price.round_dp(2);
        if selling_price < Decimal::ZERO {
            return Err(AppError::Validation("Selling price cannot be negative".to_string()));
        }
        validate_numeric_18_2(selling_price, "Selling price")?;

        sqlx::query(
            r#"
            INSERT INTO product_units (
                product_id, from_unit_id, to_unit_id, conversion_factor, factor_to_base,
                barcode, selling_price, is_base_unit, is_active, updated_at
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, TRUE, NOW())
            ON CONFLICT (product_id, from_unit_id) DO UPDATE SET
                to_unit_id = EXCLUDED.to_unit_id,
                conversion_factor = EXCLUDED.conversion_factor,
                factor_to_base = EXCLUDED.factor_to_base,
                barcode = EXCLUDED.barcode,
                selling_price = EXCLUDED.selling_price,
                is_base_unit = EXCLUDED.is_base_unit,
                is_active = EXCLUDED.is_active,
                updated_at = NOW()
            "#,
        )
        .bind(id)
        .bind(u.from_unit_id)
        .bind(u.to_unit_id)
        .bind(conversion_factor)
        .bind(factor_to_base)
        .bind(clean_barcode)
        .bind(selling_price)
        .bind(u.is_base_unit)
        .execute(&mut *tx)
        .await?;
    }

    tx.commit().await?;

    get_product_with_units(pool, id).await
}

pub async fn product_delete(pool: &PgPool, id: Uuid) -> Result<(), AppError> {
    // 1. Check inventory_batches
    let batch_count: i64 = sqlx::query_scalar("SELECT count(*) FROM inventory_batches WHERE product_id = $1")
        .bind(id)
        .fetch_one(pool)
        .await?;
    if batch_count > 0 {
        return Err(AppError::Validation(
            "Cannot delete product with existing inventory batches. Deactivate the product instead.".to_string(),
        ));
    }

    // 2. Check sale_items
    let sale_count: i64 = sqlx::query_scalar("SELECT count(*) FROM sale_items WHERE product_id = $1")
        .bind(id)
        .fetch_one(pool)
        .await?;
    if sale_count > 0 {
        return Err(AppError::Validation(
            "Cannot delete product with existing sales records. Deactivate the product instead.".to_string(),
        ));
    }

    // 3. Check stock_receipt_items
    let receipt_count: i64 = sqlx::query_scalar("SELECT count(*) FROM stock_receipt_items WHERE product_id = $1")
        .bind(id)
        .fetch_one(pool)
        .await?;
    if receipt_count > 0 {
        return Err(AppError::Validation(
            "Cannot delete product with existing stock receipts. Deactivate the product instead.".to_string(),
        ));
    }

    // 4. Check stock_issue_items
    let issue_count: i64 = sqlx::query_scalar("SELECT count(*) FROM stock_issue_items WHERE product_id = $1")
        .bind(id)
        .fetch_one(pool)
        .await?;
    if issue_count > 0 {
        return Err(AppError::Validation(
            "Cannot delete product with existing stock issues. Deactivate the product instead.".to_string(),
        ));
    }

    // 5. Check stock_transfer_items
    let transfer_count: i64 = sqlx::query_scalar("SELECT count(*) FROM stock_transfer_items WHERE product_id = $1")
        .bind(id)
        .fetch_one(pool)
        .await?;
    if transfer_count > 0 {
        return Err(AppError::Validation(
            "Cannot delete product with existing stock transfers. Deactivate the product instead.".to_string(),
        ));
    }

    // 6. Check stock_adjustment_items
    let adj_count: i64 = sqlx::query_scalar("SELECT count(*) FROM stock_adjustment_items WHERE product_id = $1")
        .bind(id)
        .fetch_one(pool)
        .await?;
    if adj_count > 0 {
        return Err(AppError::Validation(
            "Cannot delete product with existing stock adjustments. Deactivate the product instead.".to_string(),
        ));
    }

    let rows_affected = sqlx::query("DELETE FROM products WHERE id = $1")
        .bind(id)
        .execute(pool)
        .await?
        .rows_affected();

    if rows_affected == 0 {
        return Err(AppError::NotFound(format!("Product with ID '{}' not found", id)));
    }

    Ok(())
}
