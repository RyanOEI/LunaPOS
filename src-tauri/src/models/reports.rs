use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::models::auth::AuditLog;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReportFilter {
    pub start_date: Option<DateTime<Utc>>,
    pub end_date: Option<DateTime<Utc>>,
    pub location_id: Option<Uuid>,
    pub category_id: Option<Uuid>,
    pub cashier_id: Option<Uuid>,
    pub payment_method: Option<String>,
    pub status: Option<String>,
    pub search: Option<String>,
    pub product_id: Option<Uuid>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockCardFilter {
    pub product_id: Uuid,
    pub location_id: Option<Uuid>,
    pub start_date: Option<DateTime<Utc>>,
    pub end_date: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct LowStockExpiryFilter {
    pub location_id: Option<Uuid>,
    pub category_id: Option<Uuid>,
    pub expiry_days: Option<i32>,
    pub include_expired: Option<bool>,
    pub alert_level: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AgingFilter {
    pub ledger_type: Option<String>,
    pub as_of_date: Option<NaiveDate>,
    pub search: Option<String>,
    pub include_paid: Option<bool>,
    pub aging_bucket: Option<String>,
    pub payment_start_date: Option<DateTime<Utc>>,
    pub payment_end_date: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AuditTrailFilter {
    pub start_date: Option<DateTime<Utc>>,
    pub end_date: Option<DateTime<Utc>>,
    pub user_id: Option<Uuid>,
    pub action: Option<String>,
    pub entity_name: Option<String>,
    pub search: Option<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

// ============================================================================
// 1. Sales Report
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SalesReportData {
    pub total_sales_count: i64,
    pub total_gross_sales: Decimal,
    pub total_discount: Decimal,
    pub total_tax: Decimal,
    pub total_net_sales: Decimal,
    pub total_grand_sales: Decimal,
    pub items: Vec<SalesReportItem>,
    pub by_product: Vec<SalesByProductRow>,
    pub by_category: Vec<SalesByCategoryRow>,
    pub by_cashier: Vec<SalesByCashierRow>,
    pub by_payment_method: Vec<SalesByPaymentMethodRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SalesReportItem {
    pub sale_id: Uuid,
    pub invoice_number: String,
    pub sale_date: DateTime<Utc>,
    pub location_name: String,
    pub cashier_name: String,
    pub customer_name: Option<String>,
    pub subtotal: Decimal,
    pub discount_amount: Decimal,
    pub tax_amount: Decimal,
    pub net_sales: Decimal,
    pub grand_total: Decimal,
    pub payment_status: String,
    pub status: String,
    pub payment_methods: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SalesByProductRow {
    pub product_id: Uuid,
    pub sku: String,
    pub product_name: String,
    pub category_name: String,
    pub qty_base_sold: Decimal,
    pub base_unit_symbol: String,
    pub gross_sales: Decimal,
    pub item_discount: Decimal,
    pub net_sales: Decimal,
    pub transaction_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SalesByCategoryRow {
    pub category_id: Uuid,
    pub category_name: String,
    pub qty_base_sold: Decimal,
    pub net_sales: Decimal,
    pub transaction_count: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SalesByCashierRow {
    pub cashier_id: Uuid,
    pub cashier_username: String,
    pub cashier_name: String,
    pub transaction_count: i64,
    pub net_sales: Decimal,
    pub grand_total: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SalesByPaymentMethodRow {
    pub payment_method: String,
    pub payment_count: i64,
    pub total_amount: Decimal,
}

// ============================================================================
// 2. Gross Profit & Loss (FIFO COGS)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrossProfitReportData {
    pub total_sales_count: i64,
    pub total_gross_sales: Decimal,
    pub total_discount: Decimal,
    pub total_net_sales: Decimal,
    pub total_tax: Decimal,
    pub total_cogs: Decimal,
    pub gross_profit: Decimal,
    pub gross_margin_percent: Decimal,
    pub by_product: Vec<GrossProfitProductRow>,
    pub by_category: Vec<GrossProfitCategoryRow>,
    pub by_invoice: Vec<GrossProfitInvoiceRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrossProfitProductRow {
    pub product_id: Uuid,
    pub sku: String,
    pub product_name: String,
    pub category_name: String,
    pub qty_base_sold: Decimal,
    pub base_unit_symbol: String,
    pub net_sales: Decimal,
    pub cogs_fifo: Decimal,
    pub gross_profit: Decimal,
    pub gross_margin_percent: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrossProfitCategoryRow {
    pub category_id: Uuid,
    pub category_name: String,
    pub net_sales: Decimal,
    pub cogs_fifo: Decimal,
    pub gross_profit: Decimal,
    pub gross_margin_percent: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GrossProfitInvoiceRow {
    pub sale_id: Uuid,
    pub invoice_number: String,
    pub sale_date: DateTime<Utc>,
    pub cashier_name: String,
    pub net_sales: Decimal,
    pub cogs_fifo: Decimal,
    pub gross_profit: Decimal,
    pub gross_margin_percent: Decimal,
}

// ============================================================================
// 3. Inventory Valuation
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryValuationData {
    pub total_items: usize,
    pub total_batches: usize,
    pub total_qty_base: Decimal,
    pub total_valuation: Decimal,
    pub items: Vec<InventoryValuationItem>,
    pub by_location: Vec<ValuationLocationSummary>,
    pub by_category: Vec<ValuationCategorySummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryUnitBreakdown {
    pub unit_id: Uuid,
    pub unit_name: String,
    pub unit_symbol: String,
    pub factor_to_base: Decimal,
    pub remaining_qty_in_unit: Decimal,
    pub whole_qty_in_unit: Decimal,
    pub remainder_qty_base: Decimal,
    pub unit_cost_in_unit: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InventoryValuationItem {
    pub batch_id: Uuid,
    pub batch_number: String,
    pub product_id: Uuid,
    pub sku: String,
    pub product_name: String,
    pub category_id: Uuid,
    pub category_name: String,
    pub location_id: Uuid,
    pub location_name: String,
    pub received_at: DateTime<Utc>,
    pub expiry_date: Option<NaiveDate>,
    pub remaining_qty_base: Decimal,
    pub base_unit_symbol: String,
    pub unit_cost_base: Decimal,
    pub total_value: Decimal,
    pub unit_conversions: Vec<InventoryUnitBreakdown>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValuationLocationSummary {
    pub location_id: Uuid,
    pub location_name: String,
    pub product_count: i64,
    pub total_qty_base: Decimal,
    pub total_valuation: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValuationCategorySummary {
    pub category_id: Uuid,
    pub category_name: String,
    pub product_count: i64,
    pub total_qty_base: Decimal,
    pub total_valuation: Decimal,
}

// ============================================================================
// 4. Stock Card
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockCardReportData {
    pub product_id: Uuid,
    pub sku: String,
    pub product_name: String,
    pub base_unit_symbol: String,
    pub opening_balance: Decimal,
    pub total_in: Decimal,
    pub total_out: Decimal,
    pub closing_balance: Decimal,
    pub movements: Vec<StockCardMovementItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StockCardMovementItem {
    pub movement_id: i64,
    pub movement_type: String,
    pub date: DateTime<Utc>,
    pub location_id: Uuid,
    pub location_name: String,
    pub batch_id: Uuid,
    pub batch_number: String,
    pub input_unit_symbol: String,
    pub input_qty: Decimal,
    pub qty_in: Decimal,
    pub qty_out: Decimal,
    pub balance: Decimal,
    pub unit_symbol: String,
    pub unit_cost_base: Decimal,
    pub reference_type: String,
    pub reference_id: Uuid,
    pub reference_number: String,
    pub notes: Option<String>,
    pub created_by_username: String,
}

// ============================================================================
// 5. Low Stock & Expiry
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LowStockExpiryData {
    pub critical_count: usize,
    pub reorder_count: usize,
    pub expired_batch_count: usize,
    pub expiring_soon_count: usize,
    pub low_stock_items: Vec<LowStockAlertDetailRow>,
    pub expiring_batches: Vec<ExpiryBatchRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LowStockAlertDetailRow {
    pub product_id: Uuid,
    pub sku: String,
    pub product_name: String,
    pub category_id: Uuid,
    pub category_name: String,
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
pub struct ExpiryBatchRow {
    pub batch_id: Uuid,
    pub batch_number: String,
    pub product_id: Uuid,
    pub sku: String,
    pub product_name: String,
    pub category_name: String,
    pub location_id: Uuid,
    pub location_name: String,
    pub expiry_date: NaiveDate,
    pub days_until_expiry: i32,
    pub expiry_status: String,
    pub remaining_qty_base: Decimal,
    pub base_unit_symbol: String,
    pub valuation_at_risk: Decimal,
}

// ============================================================================
// 6. Aging AR/AP
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgingArApData {
    pub as_of_date: NaiveDate,
    pub summary: AgingBucketSummary,
    pub ledgers: Vec<AgingLedgerRow>,
    pub payment_history: Vec<AgingPaymentHistoryRow>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgingBucketSummary {
    pub total_outstanding: Decimal,
    pub current_amount: Decimal,
    pub days_1_30: Decimal,
    pub days_31_60: Decimal,
    pub days_61_90: Decimal,
    pub days_over_90: Decimal,
    pub receivable_outstanding: Decimal,
    pub payable_outstanding: Decimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgingLedgerRow {
    pub id: Uuid,
    pub ledger_number: String,
    pub ledger_type: String,
    pub reference_type: String,
    pub counterparty_name: String,
    pub counterparty_contact: Option<String>,
    pub issue_date: NaiveDate,
    pub due_date: Option<NaiveDate>,
    pub total_amount: Decimal,
    pub paid_amount: Decimal,
    pub remaining_amount: Decimal,
    pub status: String,
    pub days_overdue: i32,
    pub aging_bucket: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgingPaymentHistoryRow {
    pub payment_id: Uuid,
    pub payment_number: String,
    pub ledger_id: Uuid,
    pub ledger_number: String,
    pub ledger_type: String,
    pub counterparty_name: String,
    pub payment_date: DateTime<Utc>,
    pub amount: Decimal,
    pub payment_method: String,
    pub reference_number: Option<String>,
    pub notes: Option<String>,
    pub created_by_username: String,
}

// ============================================================================
// 7. Audit Trail
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditTrailData {
    pub total_count: i64,
    pub items: Vec<AuditLog>,
}

// ============================================================================
// Filter Options (RBAC-safe dropdowns for Reports)
// ============================================================================

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FilterOptionItem {
    pub id: Uuid,
    pub label: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProductFilterOption {
    pub id: Uuid,
    pub sku: String,
    pub name: String,
    pub base_unit_symbol: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserFilterOption {
    pub id: Uuid,
    pub username: String,
    pub full_name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ReportFilterOptions {
    pub locations: Vec<FilterOptionItem>,
    pub categories: Vec<FilterOptionItem>,
    pub products: Vec<ProductFilterOption>,
    pub users: Vec<UserFilterOption>,
}

// ============================================================================
// Hardware Models
// ============================================================================

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrinterConfig {
    pub interface_type: String, // "USB", "SERIAL", "LAN", "OS"
    pub endpoint: String,       // USB VID:PID, Serial port e.g. /dev/ttyUSB0, IP e.g. 192.168.1.100:9100, or OS printer queue name
    pub paper_width: u32,       // 58 or 80
    pub auto_cut: bool,
    pub open_drawer: bool,
    #[serde(default = "default_true")]
    pub auto_print: bool,
    #[serde(default)]
    pub baud_rate: Option<u32>,
    #[serde(default)]
    pub drawer_pin: Option<u8>, // 0 = Pin 2, 1 = Pin 5
    #[serde(default)]
    pub drawer_mode: Option<String>, // "PRINTER_RJ11" | "DIRECT"
    #[serde(default)]
    pub scanner_mode: Option<String>, // "HID" | "SERIAL"
    #[serde(default)]
    pub scanner_port: Option<String>,
    #[serde(default)]
    pub scanner_baud_rate: Option<u32>,
    #[serde(default)]
    pub printer_name: Option<String>,
    #[serde(default)]
    pub usb_serial: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedPrinter {
    pub id: String,
    pub interface_type: String, // "USB" | "SERIAL" | "OS" | "LAN"
    pub endpoint: String,
    pub display_name: String,
    pub manufacturer: Option<String>,
    pub usb_serial: Option<String>,
    pub is_likely_printer: bool,
    pub accessible: bool,
    pub is_default: bool,
    pub detail: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SerialPortDetail {
    pub port_name: String,
    pub display_name: String,
    pub manufacturer: Option<String>,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AvailableHardwareDevices {
    pub serial_ports: Vec<String>,
    pub usb_devices: Vec<String>,
    #[serde(default)]
    pub printers: Vec<DetectedPrinter>,
    #[serde(default)]
    pub serial_port_details: Vec<SerialPortDetail>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareTestResult {
    pub success: bool,
    pub simulated: bool,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SerialScannerStatus {
    pub active: bool,
    pub simulated: bool,
    pub port: Option<String>,
    pub baud_rate: u32,
    pub message: String,
}
