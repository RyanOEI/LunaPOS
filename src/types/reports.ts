export type DecimalValue = string | number;

export interface ReportFilter {
  start_date?: string | null;
  end_date?: string | null;
  location_id?: string | null;
  category_id?: string | null;
  cashier_id?: string | null;
  payment_method?: string | null;
  status?: string | null;
  search?: string | null;
  product_id?: string | null;
}

export interface StockCardFilter {
  product_id: string;
  location_id?: string | null;
  start_date?: string | null;
  end_date?: string | null;
}

export interface LowStockExpiryFilter {
  location_id?: string | null;
  category_id?: string | null;
  expiry_days?: number | null;
  include_expired?: boolean | null;
  alert_level?: string | null;
}

export interface AgingFilter {
  ledger_type?: string | null;
  as_of_date?: string | null;
  search?: string | null;
  include_paid?: boolean | null;
  aging_bucket?: string | null;
  payment_start_date?: string | null;
  payment_end_date?: string | null;
}

export interface AuditTrailFilter {
  start_date?: string | null;
  end_date?: string | null;
  user_id?: string | null;
  action?: string | null;
  entity_name?: string | null;
  search?: string | null;
  limit?: number | null;
  offset?: number | null;
}

// ============================================================================
// 1. Sales Report
// ============================================================================

export interface SalesReportItem {
  sale_id: string;
  invoice_number: string;
  sale_date: string;
  location_name: string;
  cashier_name: string;
  customer_name?: string | null;
  subtotal: DecimalValue;
  discount_amount: DecimalValue;
  tax_amount: DecimalValue;
  net_sales: DecimalValue;
  grand_total: DecimalValue;
  payment_status: string;
  status: string;
  payment_methods: string[];
}

export interface SalesByProductRow {
  product_id: string;
  sku: string;
  product_name: string;
  category_name: string;
  qty_base_sold: DecimalValue;
  base_unit_symbol: string;
  gross_sales: DecimalValue;
  item_discount: DecimalValue;
  net_sales: DecimalValue;
  transaction_count: number;
}

export interface SalesByCategoryRow {
  category_id: string;
  category_name: string;
  qty_base_sold: DecimalValue;
  net_sales: DecimalValue;
  transaction_count: number;
}

export interface SalesByCashierRow {
  cashier_id: string;
  cashier_username: string;
  cashier_name: string;
  transaction_count: number;
  net_sales: DecimalValue;
  grand_total: DecimalValue;
}

export interface SalesByPaymentMethodRow {
  payment_method: string;
  payment_count: number;
  total_amount: DecimalValue;
}

export interface SalesReportData {
  total_sales_count: number;
  total_gross_sales: DecimalValue;
  total_discount: DecimalValue;
  total_tax: DecimalValue;
  total_net_sales: DecimalValue;
  total_grand_sales: DecimalValue;
  items: SalesReportItem[];
  by_product: SalesByProductRow[];
  by_category: SalesByCategoryRow[];
  by_cashier: SalesByCashierRow[];
  by_payment_method: SalesByPaymentMethodRow[];
}

// ============================================================================
// 2. Gross Profit & Loss
// ============================================================================

export interface GrossProfitProductRow {
  product_id: string;
  sku: string;
  product_name: string;
  category_name: string;
  qty_base_sold: DecimalValue;
  base_unit_symbol: string;
  net_sales: DecimalValue;
  cogs_fifo: DecimalValue;
  gross_profit: DecimalValue;
  gross_margin_percent: DecimalValue;
}

export interface GrossProfitCategoryRow {
  category_id: string;
  category_name: string;
  net_sales: DecimalValue;
  cogs_fifo: DecimalValue;
  gross_profit: DecimalValue;
  gross_margin_percent: DecimalValue;
}

export interface GrossProfitInvoiceRow {
  sale_id: string;
  invoice_number: string;
  sale_date: string;
  cashier_name: string;
  net_sales: DecimalValue;
  cogs_fifo: DecimalValue;
  gross_profit: DecimalValue;
  gross_margin_percent: DecimalValue;
}

export interface GrossProfitReportData {
  total_sales_count: number;
  total_gross_sales: DecimalValue;
  total_discount: DecimalValue;
  total_net_sales: DecimalValue;
  total_tax: DecimalValue;
  total_cogs: DecimalValue;
  gross_profit: DecimalValue;
  gross_margin_percent: DecimalValue;
  by_product: GrossProfitProductRow[];
  by_category: GrossProfitCategoryRow[];
  by_invoice: GrossProfitInvoiceRow[];
}

// ============================================================================
// 3. Inventory Valuation
// ============================================================================

export interface InventoryUnitBreakdown {
  unit_id: string;
  unit_name: string;
  unit_symbol: string;
  factor_to_base: DecimalValue;
  remaining_qty_in_unit: DecimalValue;
  whole_qty_in_unit: DecimalValue;
  remainder_qty_base: DecimalValue;
  unit_cost_in_unit: DecimalValue;
}

export interface InventoryValuationItem {
  batch_id: string;
  batch_number: string;
  product_id: string;
  sku: string;
  product_name: string;
  category_id: string;
  category_name: string;
  location_id: string;
  location_name: string;
  received_at: string;
  expiry_date?: string | null;
  remaining_qty_base: DecimalValue;
  base_unit_symbol: string;
  unit_cost_base: DecimalValue;
  total_value: DecimalValue;
  unit_conversions: InventoryUnitBreakdown[];
}

export interface ValuationLocationSummary {
  location_id: string;
  location_name: string;
  product_count: number;
  total_qty_base: DecimalValue;
  total_valuation: DecimalValue;
}

export interface ValuationCategorySummary {
  category_id: string;
  category_name: string;
  product_count: number;
  total_qty_base: DecimalValue;
  total_valuation: DecimalValue;
}

export interface InventoryValuationData {
  total_items: number;
  total_batches: number;
  total_qty_base: DecimalValue;
  total_valuation: DecimalValue;
  items: InventoryValuationItem[];
  by_location: ValuationLocationSummary[];
  by_category: ValuationCategorySummary[];
}

// ============================================================================
// 4. Stock Card
// ============================================================================

export interface StockCardMovementItem {
  movement_id: number;
  movement_type: string;
  date: string;
  location_id: string;
  location_name: string;
  batch_id: string;
  batch_number: string;
  input_unit_symbol: string;
  input_qty: DecimalValue;
  qty_in: DecimalValue;
  qty_out: DecimalValue;
  balance: DecimalValue;
  unit_symbol: string;
  unit_cost_base: DecimalValue;
  reference_type: string;
  reference_id: string;
  reference_number: string;
  notes?: string | null;
  created_by_username: string;
}

export interface StockCardReportData {
  product_id: string;
  sku: string;
  product_name: string;
  base_unit_symbol: string;
  opening_balance: DecimalValue;
  total_in: DecimalValue;
  total_out: DecimalValue;
  closing_balance: DecimalValue;
  movements: StockCardMovementItem[];
}

// ============================================================================
// 5. Low Stock & Expiry
// ============================================================================

export interface LowStockAlertDetailRow {
  product_id: string;
  sku: string;
  product_name: string;
  category_id: string;
  category_name: string;
  current_qty_base: DecimalValue;
  base_unit_symbol: string;
  min_stock_qty: DecimalValue;
  min_stock_unit_symbol: string;
  min_stock_base_threshold: DecimalValue;
  reorder_point_qty: DecimalValue;
  reorder_point_unit_symbol: string;
  reorder_point_base_threshold: DecimalValue;
  alert_level: string;
}

export interface ExpiryBatchRow {
  batch_id: string;
  batch_number: string;
  product_id: string;
  sku: string;
  product_name: string;
  category_name: string;
  location_id: string;
  location_name: string;
  expiry_date: string;
  days_until_expiry: number;
  expiry_status: string;
  remaining_qty_base: DecimalValue;
  base_unit_symbol: string;
  valuation_at_risk: DecimalValue;
}

export interface LowStockExpiryData {
  critical_count: number;
  reorder_count: number;
  expired_batch_count: number;
  expiring_soon_count: number;
  low_stock_items: LowStockAlertDetailRow[];
  expiring_batches: ExpiryBatchRow[];
}

// ============================================================================
// 6. Aging AR/AP
// ============================================================================

export interface AgingBucketSummary {
  total_outstanding: DecimalValue;
  current_amount: DecimalValue;
  days_1_30: DecimalValue;
  days_31_60: DecimalValue;
  days_61_90: DecimalValue;
  days_over_90: DecimalValue;
  receivable_outstanding: DecimalValue;
  payable_outstanding: DecimalValue;
}

export interface AgingLedgerRow {
  id: string;
  ledger_number: string;
  ledger_type: string;
  reference_type: string;
  counterparty_name: string;
  counterparty_contact?: string | null;
  issue_date: string;
  due_date?: string | null;
  total_amount: DecimalValue;
  paid_amount: DecimalValue;
  remaining_amount: DecimalValue;
  status: string;
  days_overdue: number;
  aging_bucket: string;
}

export interface AgingPaymentHistoryRow {
  payment_id: string;
  payment_number: string;
  ledger_id: string;
  ledger_number: string;
  ledger_type: string;
  counterparty_name: string;
  payment_date: string;
  amount: DecimalValue;
  payment_method: string;
  reference_number?: string | null;
  notes?: string | null;
  created_by_username: string;
}

export interface AgingArApData {
  as_of_date: string;
  summary: AgingBucketSummary;
  ledgers: AgingLedgerRow[];
  payment_history: AgingPaymentHistoryRow[];
}

// ============================================================================
// 7. Audit Trail
// ============================================================================

export interface AuditLogRow {
  id: number;
  user_id?: string | null;
  username: string;
  action: string;
  entity_name: string;
  entity_id?: string | null;
  old_values?: Record<string, unknown> | null;
  new_values?: Record<string, unknown> | null;
  metadata?: Record<string, unknown> | null;
  created_at: string;
}

export interface AuditTrailData {
  total_count: number;
  items: AuditLogRow[];
}

// ============================================================================
// Filter Options & Hardware
// ============================================================================

export interface FilterOptionItem {
  id: string;
  label: string;
}

export interface ProductFilterOption {
  id: string;
  sku: string;
  name: string;
  base_unit_symbol: string;
}

export interface UserFilterOption {
  id: string;
  username: string;
  full_name: string;
}

export interface ReportFilterOptions {
  locations: FilterOptionItem[];
  categories: FilterOptionItem[];
  products: ProductFilterOption[];
  users: UserFilterOption[];
}

export type ReportExportType =
  | "SALES"
  | "GROSS_PROFIT"
  | "INVENTORY_VALUATION"
  | "STOCK_CARD"
  | "LOW_STOCK_EXPIRY"
  | "AGING_AR_AP"
  | "AUDIT_TRAIL";

export interface PrinterConfig {
  interface_type: "USB" | "SERIAL" | "LAN" | "OS" | string;
  endpoint: string;
  paper_width: 58 | 80 | number;
  auto_cut: boolean;
  open_drawer: boolean;
  auto_print: boolean;
  baud_rate?: number | null;
  drawer_pin?: number | null;
  drawer_mode?: "PRINTER_RJ11" | "DIRECT" | string | null;
  scanner_mode?: "HID" | "SERIAL" | string | null;
  scanner_port?: string | null;
  scanner_baud_rate?: number | null;
  printer_name?: string | null;
  usb_serial?: string | null;
}

export interface DetectedPrinter {
  id: string;
  interface_type: "USB" | "SERIAL" | "OS" | "LAN" | string;
  endpoint: string;
  display_name: string;
  manufacturer?: string | null;
  usb_serial?: string | null;
  is_likely_printer: boolean;
  accessible: boolean;
  is_default: boolean;
  detail?: string | null;
}

export interface SerialPortDetail {
  port_name: string;
  display_name: string;
  manufacturer?: string | null;
  vid?: number | null;
  pid?: number | null;
}

export interface AvailableHardwareDevices {
  serial_ports: string[];
  usb_devices: string[];
  printers?: DetectedPrinter[];
  serial_port_details?: SerialPortDetail[];
}

export interface SerialScannerStatus {
  active: boolean;
  simulated: boolean;
  port?: string | null;
  baud_rate: number;
  message: string;
}
