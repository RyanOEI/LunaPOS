use tauri::State;
use uuid::Uuid;

use crate::app_state::AppState;
use crate::db::init::initialize_database;
use crate::db::profile_manager::{delete_profile, get_profile, list_profiles, save_profile, test_connection};
use crate::models::auth::{AppInitStatus, DatabaseProfile};

#[tauri::command]
pub async fn profile_list(state: State<'_, AppState>) -> Result<Vec<DatabaseProfile>, String> {
    list_profiles(&state.config_dir).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn profile_test_connection(profile: DatabaseProfile) -> Result<bool, String> {
    test_connection(&profile).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn profile_save(
    profile: DatabaseProfile,
    state: State<'_, AppState>,
) -> Result<DatabaseProfile, String> {
    save_profile(&state.config_dir, profile).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn profile_delete(id: Uuid, state: State<'_, AppState>) -> Result<(), String> {
    delete_profile(&state.config_dir, id).map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn db_connect(
    profile_id: Uuid,
    state: State<'_, AppState>,
) -> Result<AppInitStatus, String> {
    let profile = get_profile(&state.config_dir, profile_id)
        .map_err(|e| e.to_string())?
        .ok_or_else(|| format!("Profile ID {} not found", profile_id))?;

    let (pool, init_status) = initialize_database(&profile)
        .await
        .map_err(|e| e.to_string())?;

    state.set_pool(Some(pool)).await;
    state.set_active_profile(Some(profile)).await;
    state.set_session(None).await;

    Ok(init_status)
}

#[tauri::command]
pub async fn db_disconnect(state: State<'_, AppState>) -> Result<(), String> {
    if let Ok(pool) = state.get_pool().await {
        pool.close().await;
    }
    state.set_pool(None).await;
    state.set_active_profile(None).await;
    state.set_session(None).await;
    Ok(())
}
