use chrono::NaiveDate;
use tauri::State;
use uuid::Uuid;

use crate::app_state::AppState;
use crate::models::ar_ap::{
    ArApKpiSummary, ArApManualInput, ArApPaymentInput, ArApPaymentResult,
    DebtReceivableLedger, DebtReceivableLedgerDetail,
};
use crate::models::pos::PosReceiptPrintResult;
use crate::models::reports::HardwareTestResult;
use crate::services::ar_ap_service::{
    create_manual_ledger, get_kpi_summary, get_ledger_detail, list_ledgers_filtered,
    open_drawer_for_ar_ap, print_payment_receipt, record_payment,
};

#[tauri::command]
pub async fn ar_ap_list(
    ledger_type: Option<String>,
    status: Option<String>,
    search: Option<String>,
    start_date: Option<NaiveDate>,
    end_date: Option<NaiveDate>,
    state: State<'_, AppState>,
) -> Result<Vec<DebtReceivableLedger>, String> {
    state.require_any_permission(&["ar_ap.view", "ar_ap.manage", "ar_ap.pay"]).await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    list_ledgers_filtered(&pool, ledger_type, status, search, start_date, end_date)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn ar_ap_get(
    id: Uuid,
    state: State<'_, AppState>,
) -> Result<DebtReceivableLedgerDetail, String> {
    state.require_any_permission(&["ar_ap.view", "ar_ap.manage", "ar_ap.pay"]).await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    get_ledger_detail(&pool, id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn ar_ap_summary_kpis(
    state: State<'_, AppState>,
) -> Result<ArApKpiSummary, String> {
    state.require_any_permission(&["ar_ap.view", "ar_ap.manage", "ar_ap.pay"]).await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    get_kpi_summary(&pool).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn ar_ap_pay(
    data: ArApPaymentInput,
    print_receipt: Option<bool>,
    open_drawer: Option<bool>,
    state: State<'_, AppState>,
) -> Result<ArApPaymentResult, String> {
    let session = state.require_permission("ar_ap.pay").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    let is_cash = data.payment_method.trim().eq_ignore_ascii_case("CASH");
    let res = record_payment(&pool, data, session.user_id)
        .await
        .map_err(|e| e.to_string())?;

    if print_receipt.unwrap_or(false) {
        let _ = print_payment_receipt(&pool, res.payment_id, None).await;
    }
    if is_cash && open_drawer.unwrap_or(false) {
        let _ = open_drawer_for_ar_ap(&pool).await;
    }

    Ok(res)
}

#[tauri::command]
pub async fn ar_ap_create_manual(
    data: ArApManualInput,
    state: State<'_, AppState>,
) -> Result<DebtReceivableLedger, String> {
    let session = state.require_permission("ar_ap.manage").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    create_manual_ledger(&pool, data, session.user_id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn ar_ap_print_receipt(
    payment_id: Uuid,
    paper_width: Option<u32>,
    state: State<'_, AppState>,
) -> Result<PosReceiptPrintResult, String> {
    state.require_any_permission(&["ar_ap.view", "ar_ap.pay"]).await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    print_payment_receipt(&pool, payment_id, paper_width)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn ar_ap_open_drawer(
    state: State<'_, AppState>,
) -> Result<HardwareTestResult, String> {
    state.require_permission("hardware.manage").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    open_drawer_for_ar_ap(&pool).await.map_err(|e| e.to_string())
}
