use chrono::{NaiveDate, Utc};
use rust_decimal::Decimal;
use sqlx::{PgConnection, PgPool, QueryBuilder, Row};
use uuid::Uuid;

use crate::error::AppError;
use crate::models::ar_ap::{
    ArApKpiSummary, ArApManualInput, ArApPaymentInput, ArApPaymentResult,
    DebtReceivableLedger, DebtReceivableLedgerDetail, DebtReceivablePayment,
};
use crate::models::auth::StoreSettings;
use crate::models::pos::PosReceiptPrintResult;
use crate::models::reports::HardwareTestResult;
use crate::services::hardware;
use crate::services::{checked_add_dec, escape_ilike, validate_max_chars, validate_numeric_18_2};

fn generate_doc_number(prefix: &str) -> String {
    let date_part = Utc::now().format("%Y%m%d");
    let rand_part = &Uuid::new_v4().simple().to_string()[..8].to_uppercase();
    format!("{}-{}-{}", prefix, date_part, rand_part)
}

async fn fetch_username(conn: &mut PgConnection, user_id: Uuid) -> Result<String, AppError> {
    let username: Option<String> = sqlx::query_scalar("SELECT username FROM users WHERE id = $1")
        .bind(user_id)
        .fetch_optional(&mut *conn)
        .await?;
    Ok(username.unwrap_or_else(|| "system".to_string()))
}

pub async fn list_ledgers(
    pool: &PgPool,
    ledger_type: Option<String>,
    status: Option<String>,
) -> Result<Vec<DebtReceivableLedger>, AppError> {
    list_ledgers_filtered(pool, ledger_type, status, None, None, None).await
}

pub async fn list_ledgers_filtered(
    pool: &PgPool,
    ledger_type: Option<String>,
    status: Option<String>,
    search: Option<String>,
    start_date: Option<NaiveDate>,
    end_date: Option<NaiveDate>,
) -> Result<Vec<DebtReceivableLedger>, AppError> {
    let mut qb: QueryBuilder<'_, sqlx::Postgres> =
        QueryBuilder::new("SELECT * FROM debt_receivable_ledgers WHERE 1=1");

    if let Some(lt) = ledger_type
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && *s != "ALL")
    {
        qb.push(" AND ledger_type = ");
        qb.push_bind(lt.to_uppercase());
    }

    if let Some(st) = status
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty() && *s != "ALL")
    {
        let upper = st.to_uppercase();
        if upper == "OVERDUE" {
            qb.push(" AND status IN ('OPEN', 'PARTIAL') AND due_date IS NOT NULL AND due_date < CURRENT_DATE");
        } else {
            qb.push(" AND status = ");
            qb.push_bind(upper);
        }
    }

    if let Some(q) = search
        .as_deref()
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        let pat = format!("%{}%", escape_ilike(q));
        qb.push(" AND (counterparty_name ILIKE ");
        qb.push_bind(pat.clone());
        qb.push(" ESCAPE '\\' OR COALESCE(counterparty_contact, '') ILIKE ");
        qb.push_bind(pat.clone());
        qb.push(" ESCAPE '\\' OR ledger_number ILIKE ");
        qb.push_bind(pat);
        qb.push(" ESCAPE '\\')");
    }

    if let Some(sd) = start_date {
        qb.push(" AND issue_date >= ");
        qb.push_bind(sd);
    }

    if let Some(ed) = end_date {
        qb.push(" AND issue_date <= ");
        qb.push_bind(ed);
    }

    qb.push(
        " ORDER BY CASE WHEN status IN ('OPEN', 'PARTIAL') AND due_date IS NOT NULL AND due_date < CURRENT_DATE THEN 0 ELSE 1 END ASC, due_date ASC NULLS LAST, created_at DESC",
    );

    let rows = qb
        .build_query_as::<DebtReceivableLedger>()
        .fetch_all(pool)
        .await?;
    Ok(rows)
}

pub async fn get_ledger_detail(
    pool: &PgPool,
    id: Uuid,
) -> Result<DebtReceivableLedgerDetail, AppError> {
    let ledger =
        sqlx::query_as::<_, DebtReceivableLedger>("SELECT * FROM debt_receivable_ledgers WHERE id = $1")
            .bind(id)
            .fetch_optional(pool)
            .await?
            .ok_or_else(|| AppError::NotFound(format!("Ledger {} not found", id)))?;

    let payments = sqlx::query_as::<_, DebtReceivablePayment>(
        "SELECT * FROM debt_receivable_payments WHERE ledger_id = $1 ORDER BY payment_date DESC, created_at DESC",
    )
    .bind(id)
    .fetch_all(pool)
    .await?;

    Ok(DebtReceivableLedgerDetail { ledger, payments })
}

pub async fn get_kpi_summary(pool: &PgPool) -> Result<ArApKpiSummary, AppError> {
    let row = sqlx::query(
        r#"
        SELECT
            COALESCE(SUM(CASE WHEN ledger_type = 'PAYABLE' THEN remaining_amount ELSE 0 END), 0) AS total_payable_open,
            COALESCE(SUM(CASE WHEN ledger_type = 'RECEIVABLE' THEN remaining_amount ELSE 0 END), 0) AS total_receivable_open,
            COALESCE(SUM(CASE WHEN due_date = CURRENT_DATE THEN remaining_amount ELSE 0 END), 0) AS due_today_amount,
            COUNT(*) FILTER (WHERE due_date = CURRENT_DATE) AS due_today_count,
            COALESCE(SUM(CASE WHEN due_date IS NOT NULL AND due_date < CURRENT_DATE THEN remaining_amount ELSE 0 END), 0) AS overdue_amount,
            COUNT(*) FILTER (WHERE due_date IS NOT NULL AND due_date < CURRENT_DATE) AS overdue_count
        FROM debt_receivable_ledgers
        WHERE status IN ('OPEN', 'PARTIAL')
        "#,
    )
    .fetch_one(pool)
    .await?;

    Ok(ArApKpiSummary {
        total_payable_open: row.get("total_payable_open"),
        total_receivable_open: row.get("total_receivable_open"),
        due_today_amount: row.get("due_today_amount"),
        due_today_count: row.get("due_today_count"),
        overdue_amount: row.get("overdue_amount"),
        overdue_count: row.get("overdue_count"),
    })
}

pub async fn record_payment(
    pool: &PgPool,
    data: ArApPaymentInput,
    user_id: Uuid,
) -> Result<ArApPaymentResult, AppError> {
    let method = data.payment_method.trim().to_uppercase();
    if !matches!(
        method.as_str(),
        "CASH" | "QRIS" | "TRANSFER" | "DEBIT_CARD" | "CREDIT_CARD" | "OTHER"
    ) {
        return Err(AppError::Validation(format!(
            "Invalid payment method '{}'",
            data.payment_method
        )));
    }

    let amount = data.amount.round_dp(2);
    if amount <= Decimal::ZERO {
        return Err(AppError::Validation(
            "Payment amount must be greater than zero".to_string(),
        ));
    }
    validate_numeric_18_2(amount, "Payment amount")?;

    let reference_number = data
        .reference_number
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(ref rn) = reference_number {
        validate_max_chars(rn, 100, "Payment reference number")?;
    }
    let notes = data
        .notes
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let mut tx = pool.begin().await?;
    let username = fetch_username(&mut tx, user_id).await?;

    let ledger = sqlx::query_as::<_, DebtReceivableLedger>(
        "SELECT * FROM debt_receivable_ledgers WHERE id = $1 FOR UPDATE",
    )
    .bind(data.ledger_id)
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Ledger {} not found", data.ledger_id)))?;

    if ledger.status == "PAID" || ledger.status == "VOID" || ledger.remaining_amount <= Decimal::ZERO {
        return Err(AppError::Validation(format!(
            "Cannot record payment on {} ledger",
            ledger.status
        )));
    }

    if amount > ledger.remaining_amount {
        return Err(AppError::Validation(format!(
            "Payment amount ({}) exceeds remaining balance ({})",
            amount, ledger.remaining_amount
        )));
    }

    let new_paid = checked_add_dec(ledger.paid_amount, amount, "Ledger paid amount")?.round_dp(2);
    validate_numeric_18_2(new_paid, "Ledger paid amount")?;
    let new_remaining = (ledger.total_amount - new_paid).round_dp(2);
    let new_status = if new_remaining == Decimal::ZERO {
        "PAID".to_string()
    } else {
        "PARTIAL".to_string()
    };

    let payment_number = generate_doc_number("PMT");
    let payment_id: Uuid = sqlx::query_scalar(
        r#"
        INSERT INTO debt_receivable_payments (
            payment_number, ledger_id, amount, payment_method, reference_number, notes, created_by
        )
        VALUES ($1, $2, $3, $4, $5, $6, $7)
        RETURNING id
        "#,
    )
    .bind(&payment_number)
    .bind(ledger.id)
    .bind(amount)
    .bind(&method)
    .bind(&reference_number)
    .bind(&notes)
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        UPDATE debt_receivable_ledgers
        SET paid_amount = $1, status = $2, updated_at = NOW()
        WHERE id = $3
        "#,
    )
    .bind(new_paid)
    .bind(&new_status)
    .bind(ledger.id)
    .execute(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id, old_values, new_values)
        VALUES ($1, $2, 'AR_AP_PAY', 'debt_receivable_ledgers', $3, $4, $5)
        "#,
    )
    .bind(user_id)
    .bind(&username)
    .bind(ledger.id.to_string())
    .bind(serde_json::json!({
        "paid_amount": ledger.paid_amount,
        "remaining_amount": ledger.remaining_amount,
        "status": ledger.status,
    }))
    .bind(serde_json::json!({
        "paid_amount": new_paid,
        "remaining_amount": new_remaining,
        "status": new_status,
        "payment_id": payment_id,
        "payment_number": payment_number,
        "payment_amount": amount,
        "payment_method": method,
    }))
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;

    Ok(ArApPaymentResult {
        payment_id,
        payment_number,
        ledger_id: ledger.id,
        paid_amount: new_paid,
        remaining_amount: new_remaining,
        new_status,
    })
}

pub async fn create_manual_ledger(
    pool: &PgPool,
    data: ArApManualInput,
    user_id: Uuid,
) -> Result<DebtReceivableLedger, AppError> {
    let ledger_type = data.ledger_type.trim().to_uppercase();
    if !matches!(ledger_type.as_str(), "PAYABLE" | "RECEIVABLE") {
        return Err(AppError::Validation(format!(
            "Invalid ledger type '{}'. Expected PAYABLE or RECEIVABLE",
            data.ledger_type
        )));
    }

    let counterparty_name = data.counterparty_name.trim().to_string();
    if counterparty_name.is_empty() {
        return Err(AppError::Validation(
            "Counterparty name is required".to_string(),
        ));
    }
    validate_max_chars(&counterparty_name, 150, "Counterparty name")?;

    let total_amount = data.total_amount.round_dp(2);
    if total_amount <= Decimal::ZERO {
        return Err(AppError::Validation(
            "Total amount must be greater than zero".to_string(),
        ));
    }
    validate_numeric_18_2(total_amount, "Total amount")?;

    let issue_date = data.issue_date.unwrap_or_else(|| Utc::now().date_naive());
    if let Some(due_date) = data.due_date {
        if due_date < issue_date {
            return Err(AppError::Validation(
                "Due date cannot be earlier than issue date".to_string(),
            ));
        }
    }

    let counterparty_contact = data
        .counterparty_contact
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    if let Some(ref cc) = counterparty_contact {
        validate_max_chars(cc, 100, "Counterparty contact")?;
    }
    let notes = data
        .notes
        .as_deref()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let prefix = if ledger_type == "PAYABLE" { "PAY" } else { "RCV" };
    let ledger_number = generate_doc_number(prefix);

    let mut tx = pool.begin().await?;
    let username = fetch_username(&mut tx, user_id).await?;

    let ledger = sqlx::query_as::<_, DebtReceivableLedger>(
        r#"
        INSERT INTO debt_receivable_ledgers (
            ledger_number, ledger_type, reference_type, reference_id,
            counterparty_name, counterparty_contact, issue_date, due_date,
            total_amount, paid_amount, status, notes, created_by
        )
        VALUES ($1, $2, 'MANUAL', NULL, $3, $4, $5, $6, $7, 0, 'OPEN', $8, $9)
        RETURNING *
        "#,
    )
    .bind(&ledger_number)
    .bind(&ledger_type)
    .bind(&counterparty_name)
    .bind(&counterparty_contact)
    .bind(issue_date)
    .bind(data.due_date)
    .bind(total_amount)
    .bind(&notes)
    .bind(user_id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id, new_values)
        VALUES ($1, $2, 'CREATE', 'debt_receivable_ledgers', $3, $4)
        "#,
    )
    .bind(user_id)
    .bind(&username)
    .bind(ledger.id.to_string())
    .bind(serde_json::json!({
        "ledger_number": ledger.ledger_number,
        "ledger_type": ledger.ledger_type,
        "reference_type": "MANUAL",
        "counterparty_name": ledger.counterparty_name,
        "total_amount": ledger.total_amount,
        "due_date": ledger.due_date,
    }))
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(ledger)
}

pub async fn print_payment_receipt(
    pool: &PgPool,
    payment_id: Uuid,
    paper_width: Option<u32>,
) -> Result<PosReceiptPrintResult, AppError> {
    let payment = sqlx::query_as::<_, DebtReceivablePayment>(
        "SELECT * FROM debt_receivable_payments WHERE id = $1",
    )
    .bind(payment_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Payment {} not found", payment_id)))?;

    let ledger = sqlx::query_as::<_, DebtReceivableLedger>(
        "SELECT * FROM debt_receivable_ledgers WHERE id = $1",
    )
    .bind(payment.ledger_id)
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| AppError::NotFound(format!("Ledger {} not found", payment.ledger_id)))?;

    let settings = sqlx::query_as::<_, StoreSettings>("SELECT * FROM store_settings LIMIT 1")
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Store settings not initialized".to_string()))?;

    let printer_cfg = hardware::parse_printer_config(settings.default_printer_config.as_ref());
    let width = paper_width
        .or_else(|| printer_cfg.as_ref().map(|c| c.paper_width))
        .unwrap_or(80);
    let receipt_text = hardware::format_payment_receipt(&settings, &ledger, &payment, width);
    let hw_res = hardware::print_receipt_text(&receipt_text, printer_cfg.as_ref())?;

    Ok(PosReceiptPrintResult {
        success: hw_res.success,
        simulated: hw_res.simulated,
        message: hw_res.message,
        receipt_text,
    })
}

pub async fn open_drawer_for_ar_ap(pool: &PgPool) -> Result<HardwareTestResult, AppError> {
    let settings = sqlx::query_as::<_, StoreSettings>("SELECT * FROM store_settings LIMIT 1")
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| AppError::NotFound("Store settings not initialized".to_string()))?;
    let printer_cfg = hardware::parse_printer_config(settings.default_printer_config.as_ref());
    hardware::kick_cash_drawer(printer_cfg.as_ref())
}
