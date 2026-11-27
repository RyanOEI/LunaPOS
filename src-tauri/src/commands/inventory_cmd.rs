use tauri::State;
use uuid::Uuid;

use crate::app_state::AppState;
use crate::models::inventory::{
    BatchUnitRow, LowStockAlertRow, ProductStockSummary, StockAdjustmentInput, StockAdjustmentResult,
    StockIssueInput, StockIssueResult, StockReceiptInput, StockReceiptResult, StockTransferInput,
    StockTransferResult,
};
use crate::services::warehouse_service::{
    batch_units, create_adjustment, create_issue, create_receipt, create_transfer, low_stock_alerts,
    stock_summary,
};

#[tauri::command]
pub async fn inventory_stock_summary(
    state: State<'_, AppState>,
) -> Result<Vec<ProductStockSummary>, String> {
    state.require_any_permission(&[
        "inventory.view",
        "inventory.receipt",
        "inventory.issue",
        "inventory.adjust",
        "inventory.transfer",
    ]).await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    stock_summary(&pool).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn inventory_batch_units(
    product_id: Option<Uuid>,
    state: State<'_, AppState>,
) -> Result<Vec<BatchUnitRow>, String> {
    state.require_any_permission(&[
        "inventory.view",
        "inventory.receipt",
        "inventory.issue",
        "inventory.adjust",
        "inventory.transfer",
    ]).await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    batch_units(&pool, product_id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn inventory_low_stock_alerts(
    state: State<'_, AppState>,
) -> Result<Vec<LowStockAlertRow>, String> {
    state.require_any_permission(&[
        "inventory.view",
        "inventory.receipt",
        "inventory.issue",
        "inventory.adjust",
        "inventory.transfer",
    ]).await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    low_stock_alerts(&pool).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn stock_receipt_create(
    data: StockReceiptInput,
    state: State<'_, AppState>,
) -> Result<StockReceiptResult, String> {
    let session = state.require_permission("inventory.receipt").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    create_receipt(&pool, data, session.user_id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn stock_issue_create(
    data: StockIssueInput,
    state: State<'_, AppState>,
) -> Result<StockIssueResult, String> {
    let session = state.require_permission("inventory.issue").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    create_issue(&pool, data, session.user_id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn stock_adjustment_create(
    data: StockAdjustmentInput,
    state: State<'_, AppState>,
) -> Result<StockAdjustmentResult, String> {
    let session = state.require_permission("inventory.adjust").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    create_adjustment(&pool, data, session.user_id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn stock_transfer_create(
    data: StockTransferInput,
    state: State<'_, AppState>,
) -> Result<StockTransferResult, String> {
    let session = state.require_permission("inventory.transfer").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    create_transfer(&pool, data, session.user_id).await.map_err(|e| e.to_string())
}
