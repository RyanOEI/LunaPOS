import type { ProductUnitDetail } from "./master";

export type PaymentMethod =
  | "CASH"
  | "QRIS"
  | "TRANSFER"
  | "DEBIT_CARD"
  | "CREDIT_CARD"
  | "OTHER";

export type SalePaymentStatus = "PAID" | "PARTIAL" | "UNPAID";
export type SaleStatus = "COMPLETED" | "VOIDED";

export interface Sale {
  id: string;
  invoice_number: string;
  location_id: string;
  customer_name: string | null;
  customer_phone: string | null;
  sale_date: string;
  subtotal: number;
  discount_amount: number;
  tax_amount: number;
  grand_total: number;
  paid_amount: number;
  change_amount: number;
  payment_status: SalePaymentStatus;
  due_date: string | null;
  status: SaleStatus;
  voided_by: string | null;
  voided_at: string | null;
  void_reason: string | null;
  cashier_id: string;
  notes: string | null;
  created_at: string;
}

export interface SalePayment {
  id: string;
  sale_id: string;
  payment_method: PaymentMethod;
  amount: number;
  reference_number: string | null;
  paid_at: string;
}

export interface ProductUnitScanResult {
  product_id: string;
  sku: string;
  product_name: string;
  category_name: string;
  base_unit_symbol: string;
  product_unit_id: string;
  unit_id: string;
  unit_name: string;
  unit_symbol: string;
  factor_to_base: number;
  barcode: string | null;
  selling_price: number;
  available_qty_base: number;
  units: ProductUnitDetail[];
}

export interface PosProductItem {
  product_id: string;
  sku: string;
  name: string;
  category_name: string;
  base_unit_symbol: string;
  available_qty_base: number;
  units: ProductUnitDetail[];
}

export interface PosCheckoutItemInput {
  product_id: string;
  product_unit_id: string;
  unit_id: string;
  qty_input: number;
  unit_price: number;
  discount_amount: number;
}

export interface PosPaymentInput {
  payment_method: PaymentMethod;
  amount: number;
  reference_number: string | null;
}

export interface PosCheckoutInput {
  location_id: string;
  customer_name: string | null;
  customer_phone: string | null;
  invoice_discount: number;
  due_date: string | null;
  notes: string | null;
  items: PosCheckoutItemInput[];
  payments: PosPaymentInput[];
}

export interface PosCheckoutResult {
  sale_id: string;
  invoice_number: string;
  subtotal: number;
  discount_amount: number;
  tax_amount: number;
  grand_total: number;
  paid_amount: number;
  change_amount: number;
  payment_status: SalePaymentStatus;
  ledger_id: string | null;
  receipt_printed: boolean;
  drawer_kicked: boolean;
  receipt_text: string;
}

export interface PosVoidResult {
  sale_id: string;
  invoice_number: string;
  voided: boolean;
}

export interface PosSaleFilter {
  search?: string | null;
  status?: string | null;
  payment_status?: string | null;
  start_date?: string | null;
  end_date?: string | null;
  limit?: number | null;
}

export interface SaleSummary {
  id: string;
  invoice_number: string;
  location_id: string;
  location_name: string;
  customer_name: string | null;
  customer_phone: string | null;
  sale_date: string;
  subtotal: number;
  discount_amount: number;
  tax_amount: number;
  grand_total: number;
  paid_amount: number;
  change_amount: number;
  payment_status: SalePaymentStatus;
  due_date: string | null;
  status: SaleStatus;
  cashier_username: string;
  item_count: number;
}

export interface SaleItemDetail {
  id: string;
  sale_id: string;
  product_id: string;
  sku: string;
  product_name: string;
  product_unit_id: string;
  unit_id: string;
  unit_symbol: string;
  qty_input: number;
  factor_to_base: number;
  qty_base: number;
  unit_price: number;
  discount_amount: number;
  subtotal: number;
  total_cogs_fifo: number;
}

export interface SaleDetail {
  sale: Sale;
  location_name: string;
  cashier_username: string;
  cashier_full_name: string;
  items: SaleItemDetail[];
  payments: SalePayment[];
  receivable_ledger_id: string | null;
}

export interface PosReceiptPrintResult {
  success: boolean;
  simulated: boolean;
  message: string;
  receipt_text: string;
}

export interface HardwareTestResult {
  success: boolean;
  simulated: boolean;
  message: string;
}
