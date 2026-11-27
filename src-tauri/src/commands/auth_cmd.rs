use tauri::State;

use crate::app_state::AppState;
use crate::models::auth::{AuthSession, ChangePasswordRequest, LoginRequest};
use crate::services::auth_service::{change_password, login};

#[tauri::command]
pub async fn auth_login(
    req: LoginRequest,
    state: State<'_, AppState>,
) -> Result<AuthSession, String> {
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    let session = login(&pool, req).await.map_err(|e| e.to_string())?;
    state.set_session(Some(session.clone())).await;
    Ok(session)
}

#[tauri::command]
pub async fn auth_change_password(
    req: ChangePasswordRequest,
    state: State<'_, AppState>,
) -> Result<(), String> {
    let session = state.get_session().await.ok_or_else(|| "Not logged in".to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    change_password(&pool, session.user_id, req).await.map_err(|e| e.to_string())?;

    // Update session must_change_password = false
    let mut updated = session.clone();
    updated.must_change_password = false;
    state.set_session(Some(updated)).await;

    Ok(())
}

#[tauri::command]
pub async fn auth_get_session(state: State<'_, AppState>) -> Result<Option<AuthSession>, String> {
    Ok(state.get_session().await)
}

#[tauri::command]
pub async fn auth_logout(state: State<'_, AppState>) -> Result<(), String> {
    state.set_session(None).await;
    Ok(())
}
