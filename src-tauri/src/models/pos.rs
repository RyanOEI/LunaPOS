use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::models::master::ProductUnitDetail;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct Sale {
    pub id: Uuid,
    pub invoice_number: String,
    pub location_id: Uuid,
    pub customer_name: Option<String>,
    pub customer_phone: Option<String>,
    pub sale_date: DateTime<Utc>,
    pub subtotal: Decimal,
    pub discount_amount: Decimal,
    pub tax_amount: Decimal,
    pub grand_total: Decimal,
    pub paid_amount: Decimal,
    pub change_amount: Decimal,
    pub payment_status: String,
    pub due_date: Option<NaiveDate>,
    pub status: String,
    pub voided_by: Option<Uuid>,
    pub voided_at: Option<DateTime<Utc>>,
    pub void_reason: Option<String>,
    pub cashier_id: Uuid,
    pub notes: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct SaleItem {
    pub id: Uuid,
    pub sale_id: Uuid,
    pub product_id: Uuid,
    pub product_unit_id: Uuid,
    pub unit_id: Uuid,
    pub qty_input: Decimal,
    pub factor_to_base: Decimal,
    pub qty_base: Decimal,
    pub unit_price: Decimal,
    pub discount_amount: Decimal,
    pub subtotal: Decimal,
    pub total_cogs_fifo: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct SalePayment {
    pub id: Uuid,
    pub sale_id: Uuid,
    pub payment_method: String,
    pub amount: Decimal,
    pub reference_number: Option<String>,
    pub paid_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PosCheckoutInput {
    pub location_id: Uuid,
    pub customer_name: Option<String>,
    pub customer_phone: Option<String>,
    pub invoice_discount: Decimal,
    pub due_date: Option<NaiveDate>,
    pub notes: Option<String>,
    pub items: Vec<PosCheckoutItemInput>,
    pub payments: Vec<PosPaymentInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PosCheckoutItemInput {
    pub product_id: Uuid,
    pub product_unit_id: Uuid,
    pub unit_id: Uuid,
    pub qty_input: Decimal,
    pub unit_price: Decimal,
    pub discount_amount: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PosPaymentInput {
    pub payment_method: String,
    pub amount: Decimal,
    pub reference_number: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct SaleItemBatchAllocation {
    pub id: Uuid,
    pub sale_item_id: Uuid,
    pub batch_id: Uuid,
    pub qty_base_allocated: Decimal,
    pub unit_cost_base: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductUnitScanResult {
    pub product_id: Uuid,
    pub sku: String,
    pub product_name: String,
    pub category_name: String,
    pub base_unit_symbol: String,
    pub product_unit_id: Uuid,
    pub unit_id: Uuid,
    pub unit_name: String,
    pub unit_symbol: String,
    pub factor_to_base: Decimal,
    pub barcode: Option<String>,
    pub selling_price: Decimal,
    pub available_qty_base: Decimal,
    pub units: Vec<ProductUnitDetail>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PosProductItem {
    pub product_id: Uuid,
    pub sku: String,
    pub name: String,
    pub category_name: String,
    pub base_unit_symbol: String,
    pub available_qty_base: Decimal,
    pub units: Vec<ProductUnitDetail>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PosSaleFilter {
    pub search: Option<String>,
    pub status: Option<String>,
    pub payment_status: Option<String>,
    pub start_date: Option<NaiveDate>,
    pub end_date: Option<NaiveDate>,
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct SaleSummary {
    pub id: Uuid,
    pub invoice_number: String,
    pub location_id: Uuid,
    pub location_name: String,
    pub customer_name: Option<String>,
    pub customer_phone: Option<String>,
    pub sale_date: DateTime<Utc>,
    pub subtotal: Decimal,
    pub discount_amount: Decimal,
    pub tax_amount: Decimal,
    pub grand_total: Decimal,
    pub paid_amount: Decimal,
    pub change_amount: Decimal,
    pub payment_status: String,
    pub due_date: Option<NaiveDate>,
    pub status: String,
    pub cashier_username: String,
    pub item_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct SaleItemDetail {
    pub id: Uuid,
    pub sale_id: Uuid,
    pub product_id: Uuid,
    pub sku: String,
    pub product_name: String,
    pub product_unit_id: Uuid,
    pub unit_id: Uuid,
    pub unit_symbol: String,
    pub qty_input: Decimal,
    pub factor_to_base: Decimal,
    pub qty_base: Decimal,
    pub unit_price: Decimal,
    pub discount_amount: Decimal,
    pub subtotal: Decimal,
    pub total_cogs_fifo: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaleDetail {
    pub sale: Sale,
    pub location_name: String,
    pub cashier_username: String,
    pub cashier_full_name: String,
    pub items: Vec<SaleItemDetail>,
    pub payments: Vec<SalePayment>,
    pub receivable_ledger_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PosCheckoutResult {
    pub sale_id: Uuid,
    pub invoice_number: String,
    pub subtotal: Decimal,
    pub discount_amount: Decimal,
    pub tax_amount: Decimal,
    pub grand_total: Decimal,
    pub paid_amount: Decimal,
    pub change_amount: Decimal,
    pub payment_status: String,
    pub ledger_id: Option<Uuid>,
    pub receipt_printed: bool,
    pub drawer_kicked: bool,
    pub receipt_text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PosVoidResult {
    pub sale_id: Uuid,
    pub invoice_number: String,
    pub voided: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PosReceiptPrintResult {
    pub success: bool,
    pub simulated: bool,
    pub message: String,
    pub receipt_text: String,
}
