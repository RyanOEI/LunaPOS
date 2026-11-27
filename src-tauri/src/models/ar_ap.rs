use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct DebtReceivableLedger {
    pub id: Uuid,
    pub ledger_number: String,
    pub ledger_type: String,
    pub reference_type: String,
    pub reference_id: Option<Uuid>,
    pub counterparty_name: String,
    pub counterparty_contact: Option<String>,
    pub issue_date: NaiveDate,
    pub due_date: Option<NaiveDate>,
    pub total_amount: Decimal,
    pub paid_amount: Decimal,
    pub remaining_amount: Decimal,
    pub status: String,
    pub notes: Option<String>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize, sqlx::FromRow)]
pub struct DebtReceivablePayment {
    pub id: Uuid,
    pub payment_number: String,
    pub ledger_id: Uuid,
    pub payment_date: DateTime<Utc>,
    pub amount: Decimal,
    pub payment_method: String,
    pub reference_number: Option<String>,
    pub notes: Option<String>,
    pub created_by: Uuid,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArApPaymentInput {
    pub ledger_id: Uuid,
    pub amount: Decimal,
    pub payment_method: String,
    pub reference_number: Option<String>,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArApPaymentResult {
    pub payment_id: Uuid,
    pub payment_number: String,
    pub ledger_id: Uuid,
    pub paid_amount: Decimal,
    pub remaining_amount: Decimal,
    pub new_status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DebtReceivableLedgerDetail {
    pub ledger: DebtReceivableLedger,
    pub payments: Vec<DebtReceivablePayment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArApManualInput {
    pub ledger_type: String,
    pub counterparty_name: String,
    pub counterparty_contact: Option<String>,
    pub issue_date: Option<NaiveDate>,
    pub due_date: Option<NaiveDate>,
    pub total_amount: Decimal,
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ArApKpiSummary {
    pub total_payable_open: Decimal,
    pub total_receivable_open: Decimal,
    pub due_today_amount: Decimal,
    pub due_today_count: i64,
    pub overdue_amount: Decimal,
    pub overdue_count: i64,
}
