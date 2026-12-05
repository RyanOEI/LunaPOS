use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct InventoryBatch {
    pub id: Uuid,
    pub product_id: Uuid,
    pub location_id: Uuid,
    pub batch_number: String,
    pub received_at: DateTime<Utc>,
    pub expiry_date: Option<NaiveDate>,
    pub initial_qty_base: Decimal,
    pub remaining_qty_base: Decimal,
    pub unit_cost_base: Decimal,
    pub source_type: String,
    pub source_id: Option<Uuid>,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct StockMovement {
    pub id: i64,
    pub product_id: Uuid,
    pub batch_id: Uuid,
    pub location_id: Uuid,
    pub movement_type: String,
    pub input_unit_id: Uuid,
    pub input_qty: Decimal,
    pub qty_base_delta: Decimal,
    pub unit_cost_base: Decimal,
    pub reference_type: String,
    pub reference_id: Uuid,
    pub notes: Option<String>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct ProductStockSummary {
    pub product_id: Uuid,
    pub sku: String,
    pub product_name: String,
    pub category_id: Uuid,
    pub category_name: String,
    pub base_unit_id: Uuid,
    pub base_unit_symbol: String,
    pub location_id: Option<Uuid>,
    pub location_name: Option<String>,
    pub total_qty_base: Decimal,
    pub total_inventory_value: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct BatchUnitRow {
    pub batch_id: Uuid,
    pub batch_number: String,
    pub product_id: Uuid,
    pub sku: String,
    pub product_name: String,
    pub location_id: Uuid,
    pub location_name: String,
    pub received_at: DateTime<Utc>,
    pub expiry_date: Option<NaiveDate>,
    pub remaining_qty_base: Decimal,
    pub base_unit_symbol: String,
    pub unit_id: Uuid,
    pub unit_name: String,
    pub unit_symbol: String,
    pub factor_to_base: Decimal,
    pub remaining_qty_in_unit: Decimal,
    pub whole_qty_in_unit: Decimal,
    pub remainder_qty_base: Decimal,
    pub unit_cost_base: Decimal,
    pub unit_cost_in_unit: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct LowStockAlertRow {
    pub product_id: Uuid,
    pub sku: String,
    pub product_name: String,
    pub current_qty_base: Decimal,
    pub base_unit_symbol: String,
    pub min_stock_qty: Decimal,
    pub min_stock_unit_symbol: String,
    pub min_stock_base_threshold: Decimal,
    pub reorder_point_qty: Decimal,
    pub reorder_point_unit_symbol: String,
    pub reorder_point_base_threshold: Decimal,
    pub alert_level: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockReceiptInput {
    pub supplier_name: Option<String>,
    pub supplier_contact: Option<String>,
    pub location_id: Uuid,
    pub payment_type: String,
    pub due_date: Option<NaiveDate>,
    pub paid_amount: Decimal,
    pub notes: Option<String>,
    pub items: Vec<StockReceiptItemInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockReceiptItemInput {
    pub product_id: Uuid,
    pub product_unit_id: Uuid,
    pub unit_id: Uuid,
    pub qty_input: Decimal,
    pub unit_cost_input: Decimal,
    #[serde(default)]
    pub line_total_input: Option<Decimal>,
    pub batch_number: String,
    pub expiry_date: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockReceiptResult {
    pub receipt_id: Uuid,
    pub receipt_number: String,
    pub total_amount: Decimal,
    pub ledger_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockIssueInput {
    pub location_id: Uuid,
    pub reason: String,
    pub notes: Option<String>,
    pub items: Vec<StockIssueItemInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockIssueItemInput {
    pub product_id: Uuid,
    pub product_unit_id: Uuid,
    pub unit_id: Uuid,
    pub qty_input: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockIssueResult {
    pub issue_id: Uuid,
    pub issue_number: String,
    pub total_cost_fifo: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockAdjustmentInput {
    pub location_id: Uuid,
    pub reason: String,
    pub notes: Option<String>,
    pub items: Vec<StockAdjustmentItemInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockAdjustmentItemInput {
    pub product_id: Uuid,
    pub product_unit_id: Uuid,
    pub unit_id: Uuid,
    pub direction: String,
    pub qty_input: Decimal,
    pub unit_cost_base: Option<Decimal>,
    pub batch_number: Option<String>,
    pub expiry_date: Option<NaiveDate>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockAdjustmentResult {
    pub adjustment_id: Uuid,
    pub adjustment_number: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockTransferInput {
    pub from_location_id: Uuid,
    pub to_location_id: Uuid,
    pub notes: Option<String>,
    pub items: Vec<StockTransferItemInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockTransferItemInput {
    pub product_id: Uuid,
    pub product_unit_id: Uuid,
    pub unit_id: Uuid,
    pub qty_input: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockTransferResult {
    pub transfer_id: Uuid,
    pub transfer_number: String,
}
