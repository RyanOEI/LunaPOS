use tauri::State;
use uuid::Uuid;

use crate::app_state::AppState;
use crate::models::auth::{
    PermissionRecord, RoleCreateInput, RoleUpdateInput, RoleWithPermissions, UserCreateInput,
    UserListItem, UserResetPasswordInput, UserUpdateInput,
};
use crate::services::rbac_service;

#[tauri::command]
pub async fn permission_list(state: State<'_, AppState>) -> Result<Vec<PermissionRecord>, String> {
    state
        .require_any_permission(&["rbac.view", "rbac.manage"])
        .await
        .map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    rbac_service::permission_list(&pool)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn role_list(state: State<'_, AppState>) -> Result<Vec<RoleWithPermissions>, String> {
    state
        .require_any_permission(&["rbac.view", "rbac.manage", "users.view", "users.manage"])
        .await
        .map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    rbac_service::role_list(&pool)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn role_create(
    data: RoleCreateInput,
    state: State<'_, AppState>,
) -> Result<RoleWithPermissions, String> {
    let session = state
        .require_permission("rbac.manage")
        .await
        .map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    rbac_service::role_create(&pool, session.user_id, &session.username, data)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn role_update(
    id: Uuid,
    data: RoleUpdateInput,
    state: State<'_, AppState>,
) -> Result<RoleWithPermissions, String> {
    let session = state
        .require_permission("rbac.manage")
        .await
        .map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    let updated = rbac_service::role_update(&pool, session.user_id, &session.username, id, data)
        .await
        .map_err(|e| e.to_string())?;
    if session.role_id == id {
        let _ = state.refresh_session_if_present().await;
    }
    Ok(updated)
}

#[tauri::command]
pub async fn role_delete(id: Uuid, state: State<'_, AppState>) -> Result<(), String> {
    let session = state
        .require_permission("rbac.manage")
        .await
        .map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    rbac_service::role_delete(&pool, session.user_id, &session.username, id)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn user_list(state: State<'_, AppState>) -> Result<Vec<UserListItem>, String> {
    state
        .require_any_permission(&["users.view", "users.manage"])
        .await
        .map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    rbac_service::user_list(&pool)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn user_create(
    data: UserCreateInput,
    state: State<'_, AppState>,
) -> Result<UserListItem, String> {
    let session = state
        .require_permission("users.manage")
        .await
        .map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    rbac_service::user_create(&pool, session.user_id, &session.username, data)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn user_update(
    id: Uuid,
    data: UserUpdateInput,
    state: State<'_, AppState>,
) -> Result<UserListItem, String> {
    let session = state
        .require_permission("users.manage")
        .await
        .map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    let updated = rbac_service::user_update(&pool, session.user_id, &session.username, id, data)
        .await
        .map_err(|e| e.to_string())?;
    if session.user_id == id {
        let _ = state.refresh_session_if_present().await;
    }
    Ok(updated)
}

#[tauri::command]
pub async fn user_reset_password(
    id: Uuid,
    data: UserResetPasswordInput,
    state: State<'_, AppState>,
) -> Result<UserListItem, String> {
    let session = state
        .require_permission("users.manage")
        .await
        .map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    rbac_service::user_reset_password(&pool, session.user_id, &session.username, id, data)
        .await
        .map_err(|e| e.to_string())
}
