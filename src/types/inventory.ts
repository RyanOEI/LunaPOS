export interface ProductStockSummary {
  product_id: string;
  sku: string;
  product_name: string;
  category_id: string;
  category_name: string;
  base_unit_id: string;
  base_unit_symbol: string;
  location_id: string | null;
  location_name: string | null;
  total_qty_base: number;
  total_inventory_value: number;
}

export interface BatchUnitRow {
  batch_id: string;
  batch_number: string;
  product_id: string;
  sku: string;
  product_name: string;
  location_id: string;
  location_name: string;
  received_at: string;
  expiry_date: string | null;
  remaining_qty_base: number;
  base_unit_symbol: string;
  unit_id: string;
  unit_name: string;
  unit_symbol: string;
  factor_to_base: number;
  remaining_qty_in_unit: number;
  whole_qty_in_unit: number;
  remainder_qty_base: number;
  unit_cost_base: number;
  unit_cost_in_unit: number;
}

export interface LowStockAlertRow {
  product_id: string;
  sku: string;
  product_name: string;
  current_qty_base: number;
  base_unit_symbol: string;
  min_stock_qty: number;
  min_stock_unit_symbol: string;
  min_stock_base_threshold: number;
  reorder_point_qty: number;
  reorder_point_unit_symbol: string;
  reorder_point_base_threshold: number;
  alert_level: "CRITICAL_MIN_STOCK" | "REORDER_POINT" | "OK";
}

export type ReceiptPaymentType = "CASH" | "CREDIT" | "PARTIAL" | "NON_PURCHASE";

export interface StockReceiptItemInput {
  product_id: string;
  product_unit_id: string;
  unit_id: string;
  qty_input: number;
  unit_cost_input: number;
  line_total_input?: number | null;
  batch_number: string;
  expiry_date: string | null;
}

export interface StockReceiptInput {
  supplier_name: string | null;
  supplier_contact: string | null;
  location_id: string;
  payment_type: ReceiptPaymentType;
  due_date: string | null;
  paid_amount: number;
  notes: string | null;
  items: StockReceiptItemInput[];
}

export interface StockReceiptResult {
  receipt_id: string;
  receipt_number: string;
  total_amount: number;
  ledger_id: string | null;
}

export interface StockIssueItemInput {
  product_id: string;
  product_unit_id: string;
  unit_id: string;
  qty_input: number;
}

export interface StockIssueInput {
  location_id: string;
  reason: string;
  notes: string | null;
  items: StockIssueItemInput[];
}

export interface StockIssueResult {
  issue_id: string;
  issue_number: string;
  total_cost_fifo: number;
}

export type AdjustmentDirection = "IN" | "OUT";

export interface StockAdjustmentItemInput {
  product_id: string;
  product_unit_id: string;
  unit_id: string;
  direction: AdjustmentDirection;
  qty_input: number;
  unit_cost_base: number | null;
  batch_number: string | null;
  expiry_date: string | null;
}

export interface StockAdjustmentInput {
  location_id: string;
  reason: string;
  notes: string | null;
  items: StockAdjustmentItemInput[];
}

export interface StockAdjustmentResult {
  adjustment_id: string;
  adjustment_number: string;
}

export interface StockTransferItemInput {
  product_id: string;
  product_unit_id: string;
  unit_id: string;
  qty_input: number;
}

export interface StockTransferInput {
  from_location_id: string;
  to_location_id: string;
  notes: string | null;
  items: StockTransferItemInput[];
}

export interface StockTransferResult {
  transfer_id: string;
  transfer_number: string;
}
