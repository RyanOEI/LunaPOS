use rust_decimal::Decimal;
use tauri::State;
use uuid::Uuid;

use crate::app_state::AppState;
use crate::models::auth::StoreSettings;
use crate::models::master::StorageLocation;
use crate::models::pos::{
    PosCheckoutInput, PosCheckoutResult, PosProductItem, PosReceiptPrintResult, PosSaleFilter,
    PosVoidResult, ProductUnitScanResult, SaleDetail, SaleSummary,
};
use crate::models::reports::HardwareTestResult;
use crate::services::pos_service::{
    checkout, get_default_pos_location, get_last_completed_sale, get_products_by_ids,
    get_sale_detail, get_store_config, list_active_locations, list_sales, open_cash_drawer,
    print_sale_receipt, scan_barcode, search_products, void_sale,
};

#[tauri::command]
pub async fn pos_get_default_location(
    state: State<'_, AppState>,
) -> Result<StorageLocation, String> {
    state.require_permission("pos.access").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    get_default_pos_location(&pool).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn pos_list_locations(
    state: State<'_, AppState>,
) -> Result<Vec<StorageLocation>, String> {
    state.require_permission("pos.access").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    list_active_locations(&pool).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn pos_get_store_config(
    state: State<'_, AppState>,
) -> Result<StoreSettings, String> {
    state.require_permission("pos.access").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    get_store_config(&pool).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn pos_scan_barcode(
    barcode: String,
    location_id: Option<Uuid>,
    state: State<'_, AppState>,
) -> Result<ProductUnitScanResult, String> {
    state.require_permission("pos.access").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    scan_barcode(&pool, barcode, location_id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn pos_search_products(
    query: Option<String>,
    location_id: Option<Uuid>,
    state: State<'_, AppState>,
) -> Result<Vec<PosProductItem>, String> {
    state.require_permission("pos.access").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    search_products(&pool, query, location_id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn pos_get_products_by_ids(
    product_ids: Vec<Uuid>,
    location_id: Option<Uuid>,
    state: State<'_, AppState>,
) -> Result<Vec<PosProductItem>, String> {
    state.require_permission("pos.access").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    get_products_by_ids(&pool, product_ids, location_id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn pos_checkout(
    data: PosCheckoutInput,
    state: State<'_, AppState>,
) -> Result<PosCheckoutResult, String> {
    let session = state.require_permission("pos.access").await.map_err(|e| e.to_string())?;
    let has_discount = data.invoice_discount > Decimal::ZERO
        || data.items.iter().any(|i| i.discount_amount > Decimal::ZERO);
    if has_discount {
        state.require_permission("pos.discount").await.map_err(|e| e.to_string())?;
    }
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    checkout(&pool, data, session.user_id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn pos_void_sale(
    sale_id: Uuid,
    reason: String,
    state: State<'_, AppState>,
) -> Result<PosVoidResult, String> {
    let session = state.require_permission("pos.void").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    void_sale(&pool, sale_id, reason, session.user_id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn pos_sale_list(
    filter: Option<PosSaleFilter>,
    state: State<'_, AppState>,
) -> Result<Vec<SaleSummary>, String> {
    state.require_permission("pos.access").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    list_sales(&pool, filter.unwrap_or_default()).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn pos_sale_get(
    sale_id: Uuid,
    state: State<'_, AppState>,
) -> Result<SaleDetail, String> {
    state.require_permission("pos.access").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    get_sale_detail(&pool, sale_id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn pos_get_last_sale(
    state: State<'_, AppState>,
) -> Result<SaleDetail, String> {
    state.require_permission("pos.access").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    get_last_completed_sale(&pool).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn pos_print_receipt(
    sale_id: Uuid,
    paper_width: Option<u32>,
    state: State<'_, AppState>,
) -> Result<PosReceiptPrintResult, String> {
    state.require_permission("pos.access").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    print_sale_receipt(&pool, sale_id, paper_width).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn pos_open_drawer(
    reason: Option<String>,
    state: State<'_, AppState>,
) -> Result<HardwareTestResult, String> {
    let session = state.require_permission("hardware.manage").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    open_cash_drawer(&pool, session.user_id, reason).await.map_err(|e| e.to_string())
}
