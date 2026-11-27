import type { PaymentMethod } from "./pos";

export type LedgerType = "PAYABLE" | "RECEIVABLE";
export type LedgerReferenceType = "STOCK_RECEIPT" | "SALE" | "MANUAL";
export type LedgerStatus = "OPEN" | "PARTIAL" | "PAID" | "VOID";

export interface DebtReceivableLedger {
  id: string;
  ledger_number: string;
  ledger_type: LedgerType;
  reference_type: LedgerReferenceType;
  reference_id: string | null;
  counterparty_name: string;
  counterparty_contact: string | null;
  issue_date: string;
  due_date: string | null;
  total_amount: number;
  paid_amount: number;
  remaining_amount: number;
  status: LedgerStatus;
  notes: string | null;
  created_by: string;
  created_at: string;
  updated_at: string;
}

export interface DebtReceivablePayment {
  id: string;
  payment_number: string;
  ledger_id: string;
  payment_date: string;
  amount: number;
  payment_method: PaymentMethod;
  reference_number: string | null;
  notes: string | null;
  created_by: string;
  created_at: string;
}

export interface DebtReceivableLedgerDetail {
  ledger: DebtReceivableLedger;
  payments: DebtReceivablePayment[];
}

export interface ArApPaymentInput {
  ledger_id: string;
  amount: number;
  payment_method: PaymentMethod;
  reference_number: string | null;
  notes: string | null;
}

export interface ArApPaymentResult {
  payment_id: string;
  payment_number: string;
  ledger_id: string;
  paid_amount: number;
  remaining_amount: number;
  new_status: LedgerStatus;
}

export interface ArApManualInput {
  ledger_type: LedgerType;
  counterparty_name: string;
  counterparty_contact: string | null;
  issue_date: string | null;
  due_date: string | null;
  total_amount: number;
  notes: string | null;
}

export interface ArApKpiSummary {
  total_payable_open: number;
  total_receivable_open: number;
  due_today_amount: number;
  due_today_count: number;
  overdue_amount: number;
  overdue_count: number;
}
