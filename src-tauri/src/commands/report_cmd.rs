use tauri::{AppHandle, Manager, State};

use crate::app_state::AppState;
use crate::models::reports::{
    AgingArApData, AgingFilter, AuditTrailData, AuditTrailFilter, GrossProfitReportData,
    InventoryValuationData, LowStockExpiryData, LowStockExpiryFilter, ReportFilter,
    ReportFilterOptions, SalesReportData, StockCardFilter, StockCardReportData,
};
use crate::services::excel_exporter::export_report_excel;
use crate::services::report_service::{
    aging_ar_ap_report, audit_trail_report, get_report_filter_options, gross_profit_report,
    inventory_valuation_report, low_stock_expiry_report, sales_report, stock_card_report,
};

#[tauri::command]
pub async fn report_sales(
    filter: ReportFilter,
    state: State<'_, AppState>,
) -> Result<SalesReportData, String> {
    state
        .require_permission("reports.view")
        .await
        .map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    sales_report(&pool, filter).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn report_gross_profit(
    filter: ReportFilter,
    state: State<'_, AppState>,
) -> Result<GrossProfitReportData, String> {
    state
        .require_permission("reports.view")
        .await
        .map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    gross_profit_report(&pool, filter)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn report_inventory_valuation(
    filter: ReportFilter,
    state: State<'_, AppState>,
) -> Result<InventoryValuationData, String> {
    state
        .require_permission("reports.view")
        .await
        .map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    inventory_valuation_report(&pool, filter)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn report_stock_card(
    filter: StockCardFilter,
    state: State<'_, AppState>,
) -> Result<StockCardReportData, String> {
    state
        .require_permission("reports.view")
        .await
        .map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    stock_card_report(&pool, filter)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn report_low_stock_expiry(
    filter: LowStockExpiryFilter,
    state: State<'_, AppState>,
) -> Result<LowStockExpiryData, String> {
    state
        .require_permission("reports.view")
        .await
        .map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    low_stock_expiry_report(&pool, filter)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn report_aging_ar_ap(
    filter: AgingFilter,
    state: State<'_, AppState>,
) -> Result<AgingArApData, String> {
    state
        .require_permission("reports.view")
        .await
        .map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    aging_ar_ap_report(&pool, filter)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn report_audit_trail(
    filter: AuditTrailFilter,
    state: State<'_, AppState>,
) -> Result<AuditTrailData, String> {
    state
        .require_permission("audit.view")
        .await
        .map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    audit_trail_report(&pool, filter)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn report_filter_options(
    state: State<'_, AppState>,
) -> Result<ReportFilterOptions, String> {
    state
        .require_any_permission(&["reports.view", "audit.view"])
        .await
        .map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    get_report_filter_options(&pool)
        .await
        .map_err(|e| e.to_string())
}

fn sanitize_excel_filename(raw: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .map(|c| match c {
            '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
            _ => c,
        })
        .collect();
    let base = if cleaned.is_empty() {
        "LaporanLunaPOS.xlsx".to_string()
    } else if cleaned.to_lowercase().ends_with(".xlsx") {
        cleaned
    } else {
        format!("{}.xlsx", cleaned)
    };
    base
}

async fn build_report_excel_bytes(
    state: &AppState,
    report_type: &str,
    filter: serde_json::Value,
) -> Result<Vec<u8>, String> {
    if report_type.trim().eq_ignore_ascii_case("AUDIT_TRAIL") {
        state
            .require_permission("audit.view")
            .await
            .map_err(|e| e.to_string())?;
    } else {
        state
            .require_permission("reports.export")
            .await
            .map_err(|e| e.to_string())?;
    }
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    export_report_excel(&pool, report_type, filter)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn report_export_excel(
    report_type: String,
    filter: serde_json::Value,
    state: State<'_, AppState>,
) -> Result<Vec<u8>, String> {
    build_report_excel_bytes(&state, &report_type, filter).await
}

#[tauri::command]
pub async fn report_export_excel_save_as(
    report_type: String,
    filter: serde_json::Value,
    default_filename: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Option<String>, String> {
    let bytes = build_report_excel_bytes(&state, &report_type, filter).await?;
    let safe_name = sanitize_excel_filename(&default_filename);

    let mut dialog = rfd::AsyncFileDialog::new()
        .set_title("Simpan Laporan Excel")
        .set_file_name(&safe_name)
        .add_filter("Excel Workbook", &["xlsx"]);

    if let Some(window) = app.get_webview_window("main") {
        dialog = dialog.set_parent(&window);
    }

    let Some(file_handle) = dialog.save_file().await else {
        return Ok(None);
    };

    let target_path = file_handle.path().to_path_buf();
    tokio::fs::write(&target_path, &bytes)
        .await
        .map_err(|e| format!("Gagal menulis file Excel: {}", e))?;

    Ok(Some(target_path.to_string_lossy().into_owned()))
}
