use tauri::State;
use uuid::Uuid;

use crate::app_state::AppState;
use crate::models::master::{
    Category, CategoryInput, ProductCreateInput, ProductUpdateInput,
    ProductWithUnits, ResolvedUnitOutput, StorageLocation, StorageLocationInput,
    Unit, UnitConversionInput, UnitInput,
};
use crate::services::master_service;
use crate::services::unit_resolver::resolve_conversions;

const READ_MASTER_PERMISSIONS: &[&str] = &[
    "master.view",
    "master.manage",
    "inventory.view",
    "inventory.receipt",
    "inventory.issue",
    "inventory.adjust",
    "inventory.transfer",
];

// ==========================================
// Category Commands
// ==========================================

#[tauri::command]
pub async fn category_list(state: State<'_, AppState>) -> Result<Vec<Category>, String> {
    state.require_any_permission(READ_MASTER_PERMISSIONS).await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    master_service::category_list(&pool).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn category_create(
    data: CategoryInput,
    state: State<'_, AppState>,
) -> Result<Category, String> {
    state.require_permission("master.manage").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    master_service::category_create(&pool, data).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn category_update(
    id: Uuid,
    data: CategoryInput,
    state: State<'_, AppState>,
) -> Result<Category, String> {
    state.require_permission("master.manage").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    master_service::category_update(&pool, id, data).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn category_delete(
    id: Uuid,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.require_permission("master.manage").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    master_service::category_delete(&pool, id).await.map_err(|e| e.to_string())
}

// ==========================================
// Unit of Measure Commands
// ==========================================

#[tauri::command]
pub async fn unit_list(state: State<'_, AppState>) -> Result<Vec<Unit>, String> {
    state.require_any_permission(READ_MASTER_PERMISSIONS).await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    master_service::unit_list(&pool).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn unit_create(
    data: UnitInput,
    state: State<'_, AppState>,
) -> Result<Unit, String> {
    state.require_permission("master.manage").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    master_service::unit_create(&pool, data).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn unit_update(
    id: Uuid,
    data: UnitInput,
    state: State<'_, AppState>,
) -> Result<Unit, String> {
    state.require_permission("master.manage").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    master_service::unit_update(&pool, id, data).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn unit_delete(
    id: Uuid,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.require_permission("master.manage").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    master_service::unit_delete(&pool, id).await.map_err(|e| e.to_string())
}

// ==========================================
// Storage Location Commands
// ==========================================

#[tauri::command]
pub async fn location_list(state: State<'_, AppState>) -> Result<Vec<StorageLocation>, String> {
    state.require_any_permission(READ_MASTER_PERMISSIONS).await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    master_service::location_list(&pool).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn location_create(
    data: StorageLocationInput,
    state: State<'_, AppState>,
) -> Result<StorageLocation, String> {
    state.require_permission("master.manage").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    master_service::location_create(&pool, data).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn location_update(
    id: Uuid,
    data: StorageLocationInput,
    state: State<'_, AppState>,
) -> Result<StorageLocation, String> {
    state.require_permission("master.manage").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    master_service::location_update(&pool, id, data).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn location_delete(
    id: Uuid,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.require_permission("master.manage").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    master_service::location_delete(&pool, id).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn location_set_default_pos(
    id: Uuid,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.require_permission("master.manage").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    master_service::location_set_default_pos(&pool, id).await.map_err(|e| e.to_string())
}

// ==========================================
// Product Commands
// ==========================================

#[tauri::command]
pub async fn product_list(state: State<'_, AppState>) -> Result<Vec<ProductWithUnits>, String> {
    state.require_any_permission(READ_MASTER_PERMISSIONS).await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    master_service::product_list(&pool).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn product_create(
    data: ProductCreateInput,
    state: State<'_, AppState>,
) -> Result<ProductWithUnits, String> {
    state.require_permission("master.manage").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    master_service::product_create(&pool, data).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn product_update(
    id: Uuid,
    data: ProductUpdateInput,
    state: State<'_, AppState>,
) -> Result<ProductWithUnits, String> {
    state.require_permission("master.manage").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    master_service::product_update(&pool, id, data).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn product_delete(
    id: Uuid,
    state: State<'_, AppState>,
) -> Result<(), String> {
    state.require_permission("master.manage").await.map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    master_service::product_delete(&pool, id).await.map_err(|e| e.to_string())
}

// ==========================================
// Unit Resolver Validation Endpoint
// ==========================================

#[tauri::command]
pub async fn unit_resolver_validate(
    base_unit_id: Uuid,
    units: Vec<UnitConversionInput>,
    state: State<'_, AppState>,
) -> Result<Vec<ResolvedUnitOutput>, String> {
    state.require_any_permission(&["master.view", "master.manage"]).await.map_err(|e| e.to_string())?;
    resolve_conversions(base_unit_id, &units).map_err(|e| e.to_string())
}
