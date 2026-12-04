use tauri::State;

use crate::app_state::AppState;
use crate::error::AppError;
use crate::models::auth::{
    AuthSession, ChangePasswordRequest, LoginRequest, UpdateOwnProfileRequest,
    UpdateOwnProfileResult, UserProfile,
};
use crate::services::auth_service::{
    change_password, get_own_profile, login, update_own_profile,
};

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

pub async fn change_password_with_state(
    state: &AppState,
    req: ChangePasswordRequest,
) -> Result<(), AppError> {
    let pool = state.get_pool().await?;
    let session = state.revalidate_session().await?;
    if let Err(err) = change_password(&pool, session.user_id, req).await {
        let _ = state.refresh_session_if_present().await;
        return Err(err);
    }

    state.revalidate_session().await?;
    Ok(())
}

#[tauri::command]
pub async fn auth_change_password(
    req: ChangePasswordRequest,
    state: State<'_, AppState>,
) -> Result<(), String> {
    change_password_with_state(&state, req)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn auth_get_session(state: State<'_, AppState>) -> Result<Option<AuthSession>, String> {
    Ok(state.refresh_session_if_present().await)
}

#[tauri::command]
pub async fn auth_logout(state: State<'_, AppState>) -> Result<(), String> {
    state.set_session(None).await;
    Ok(())
}

pub async fn get_own_profile_with_state(state: &AppState) -> Result<UserProfile, AppError> {
    let pool = state.get_pool().await?;
    let session = state.revalidate_session().await?;
    get_own_profile(&pool, session.user_id).await
}

#[tauri::command]
pub async fn auth_get_own_profile(state: State<'_, AppState>) -> Result<UserProfile, String> {
    get_own_profile_with_state(&state)
        .await
        .map_err(|e| e.to_string())
}

pub async fn update_own_profile_with_state(
    state: &AppState,
    req: UpdateOwnProfileRequest,
) -> Result<UpdateOwnProfileResult, AppError> {
    let pool = state.get_pool().await?;
    let session = state.revalidate_session().await?;
    let profile = match update_own_profile(&pool, session.user_id, req).await {
        Ok(p) => p,
        Err(err) => {
            let _ = state.refresh_session_if_present().await;
            return Err(err);
        }
    };
    let refreshed_session = state.revalidate_session().await?;
    Ok(UpdateOwnProfileResult {
        profile,
        session: refreshed_session,
    })
}

#[tauri::command]
pub async fn auth_update_own_profile(
    req: UpdateOwnProfileRequest,
    state: State<'_, AppState>,
) -> Result<UpdateOwnProfileResult, String> {
    update_own_profile_with_state(&state, req)
        .await
        .map_err(|e| e.to_string())
}
