use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Category {
    pub id: Uuid,
    pub name: String,
    pub description: Option<String>,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CategoryInput {
    pub name: String,
    pub description: Option<String>,
    #[serde(default)]
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Unit {
    pub id: Uuid,
    pub name: String,
    pub symbol: String,
    pub measurement_type: String,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitInput {
    pub name: String,
    pub symbol: String,
    pub measurement_type: String,
    #[serde(default)]
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct StorageLocation {
    pub id: Uuid,
    pub name: String,
    pub location: String,
    pub description: Option<String>,
    pub is_default_pos: bool,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageLocationInput {
    pub name: String,
    pub location: String,
    pub description: Option<String>,
    pub is_default_pos: bool,
    #[serde(default)]
    pub is_active: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Product {
    pub id: Uuid,
    pub sku: String,
    pub name: String,
    pub description: Option<String>,
    pub category_id: Uuid,
    pub base_unit_id: Uuid,
    pub min_stock_qty: Decimal,
    pub min_stock_unit_id: Uuid,
    pub reorder_point_qty: Decimal,
    pub reorder_point_unit_id: Uuid,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ProductUnit {
    pub id: Uuid,
    pub product_id: Uuid,
    pub from_unit_id: Uuid,
    pub to_unit_id: Uuid,
    pub conversion_factor: Decimal,
    pub factor_to_base: Decimal,
    pub barcode: Option<String>,
    pub selling_price: Decimal,
    pub is_base_unit: bool,
    pub is_active: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductWithUnits {
    pub product: Product,
    pub category_name: String,
    pub base_unit_symbol: String,
    pub units: Vec<ProductUnitDetail>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductUnitDetail {
    pub id: Uuid,
    pub product_id: Uuid,
    pub from_unit_id: Uuid,
    pub from_unit_name: String,
    pub from_unit_symbol: String,
    pub to_unit_id: Uuid,
    pub to_unit_symbol: String,
    pub conversion_factor: Decimal,
    pub factor_to_base: Decimal,
    pub barcode: Option<String>,
    pub selling_price: Decimal,
    pub is_base_unit: bool,
    pub is_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductCreateInput {
    pub sku: String,
    pub name: String,
    pub description: Option<String>,
    pub category_id: Uuid,
    pub base_unit_id: Uuid,
    pub min_stock_qty: Decimal,
    pub min_stock_unit_id: Uuid,
    pub reorder_point_qty: Decimal,
    pub reorder_point_unit_id: Uuid,
    pub units: Vec<ProductUnitInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductUpdateInput {
    pub sku: String,
    pub name: String,
    pub description: Option<String>,
    pub category_id: Uuid,
    pub base_unit_id: Uuid,
    pub min_stock_qty: Decimal,
    pub min_stock_unit_id: Uuid,
    pub reorder_point_qty: Decimal,
    pub reorder_point_unit_id: Uuid,
    pub is_active: bool,
    pub units: Vec<ProductUnitInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductUnitInput {
    pub id: Option<Uuid>,
    pub from_unit_id: Uuid,
    pub to_unit_id: Uuid,
    pub conversion_factor: Decimal,
    pub barcode: Option<String>,
    pub selling_price: Decimal,
    pub is_base_unit: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnitConversionInput {
    pub from_unit_id: Uuid,
    pub to_unit_id: Uuid,
    pub conversion_factor: Decimal,
    pub is_base_unit: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedUnitOutput {
    pub from_unit_id: Uuid,
    pub to_unit_id: Uuid,
    pub conversion_factor: Decimal,
    pub factor_to_base: Decimal,
    pub is_base_unit: bool,
}
