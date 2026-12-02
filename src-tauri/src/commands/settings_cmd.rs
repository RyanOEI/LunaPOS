use rust_decimal::Decimal;
use rust_decimal_macros::dec;
use sqlx::PgPool;
use tauri::State;
use uuid::Uuid;

use crate::app_state::AppState;
use crate::error::AppError;
use crate::models::auth::{StoreSettings, StoreSettingsInput};
use crate::models::reports::PrinterConfig;

pub fn validate_printer_config(cfg: &PrinterConfig) -> Result<(), AppError> {
    let iface = cfg.interface_type.trim().to_uppercase();
    if !matches!(iface.as_str(), "USB" | "SERIAL" | "LAN" | "OS") {
        return Err(AppError::Validation(format!(
            "Invalid printer interface_type '{}'. Expected USB, SERIAL, LAN, or OS",
            cfg.interface_type
        )));
    }
    if cfg.paper_width != 58 && cfg.paper_width != 80 {
        return Err(AppError::Validation(format!(
            "Invalid paper_width '{}'. Expected 58 or 80",
            cfg.paper_width
        )));
    }
    if let Some(pin) = cfg.drawer_pin {
        if pin > 1 {
            return Err(AppError::Validation(
                "Invalid drawer_pin. Expected 0 (Pin 2) or 1 (Pin 5)".to_string(),
            ));
        }
    }
    Ok(())
}

pub async fn update_store_settings_service(
    pool: &PgPool,
    user_id: Uuid,
    username: &str,
    data: StoreSettingsInput,
) -> Result<StoreSettings, AppError> {
    let store_name = data.store_name.trim().to_string();
    if store_name.is_empty() {
        return Err(AppError::Validation("Store name is required".to_string()));
    }
    if store_name.chars().count() > 150 {
        return Err(AppError::Validation(
            "Store name must be 150 characters or fewer".to_string(),
        ));
    }

    if data.tax_rate_percent < Decimal::ZERO || data.tax_rate_percent > dec!(100) {
        return Err(AppError::Validation(
            "Tax rate percent must be between 0 and 100".to_string(),
        ));
    }
    let tax_rate_percent = data.tax_rate_percent.round_dp(2);

    let currency_code = data.currency_code.trim().to_uppercase();
    if currency_code.is_empty() || currency_code.chars().count() > 10 {
        return Err(AppError::Validation(
            "Currency code must be 1 to 10 characters".to_string(),
        ));
    }

    let store_phone = data
        .store_phone
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    if let Some(ref phone) = store_phone {
        if phone.chars().count() > 50 {
            return Err(AppError::Validation(
                "Store phone must be 50 characters or fewer".to_string(),
            ));
        }
    }

    let store_address = data
        .store_address
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let receipt_header = data
        .receipt_header
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);
    let receipt_footer = data
        .receipt_footer
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string);

    if let Some(ref raw_cfg) = data.default_printer_config {
        let is_empty_obj = raw_cfg.as_object().map(|m| m.is_empty()).unwrap_or(false);
        if !raw_cfg.is_null() && !is_empty_obj {
            let parsed: PrinterConfig = serde_json::from_value(raw_cfg.clone()).map_err(|e| {
                AppError::Validation(format!("Invalid default_printer_config schema: {}", e))
            })?;
            validate_printer_config(&parsed)?;
        }
    }

    let mut tx = pool.begin().await?;

    let old_settings = sqlx::query_as::<_, StoreSettings>(
        "SELECT * FROM store_settings LIMIT 1 FOR UPDATE",
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Store settings not initialized".to_string()))?;

    let updated = sqlx::query_as::<_, StoreSettings>(
        r#"
        UPDATE store_settings
        SET store_name = $1, store_address = $2, store_phone = $3,
            tax_rate_percent = $4, currency_code = $5, receipt_header = $6,
            receipt_footer = $7, default_printer_config = $8, updated_at = NOW()
        WHERE id = $9
        RETURNING *
        "#,
    )
    .bind(&store_name)
    .bind(&store_address)
    .bind(&store_phone)
    .bind(tax_rate_percent)
    .bind(&currency_code)
    .bind(&receipt_header)
    .bind(&receipt_footer)
    .bind(&data.default_printer_config)
    .bind(old_settings.id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id, old_values, new_values)
        VALUES ($1, $2, 'UPDATE', 'store_settings', $3, $4, $5)
        "#,
    )
    .bind(user_id)
    .bind(username)
    .bind(old_settings.id.to_string())
    .bind(serde_json::to_value(&old_settings)?)
    .bind(serde_json::to_value(&updated)?)
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(updated)
}

pub async fn save_hardware_config_service(
    pool: &PgPool,
    user_id: Uuid,
    username: &str,
    config: PrinterConfig,
) -> Result<StoreSettings, AppError> {
    validate_printer_config(&config)?;
    let cfg_json = serde_json::to_value(&config)?;

    let mut tx = pool.begin().await?;
    let old_settings = sqlx::query_as::<_, StoreSettings>(
        "SELECT * FROM store_settings LIMIT 1 FOR UPDATE",
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(|| AppError::NotFound("Store settings not initialized".to_string()))?;

    let updated = sqlx::query_as::<_, StoreSettings>(
        r#"
        UPDATE store_settings
        SET default_printer_config = $1, updated_at = NOW()
        WHERE id = $2
        RETURNING *
        "#,
    )
    .bind(&cfg_json)
    .bind(old_settings.id)
    .fetch_one(&mut *tx)
    .await?;

    sqlx::query(
        r#"
        INSERT INTO audit_logs (user_id, username, action, entity_name, entity_id, old_values, new_values)
        VALUES ($1, $2, 'UPDATE_HARDWARE', 'store_settings', $3, $4, $5)
        "#,
    )
    .bind(user_id)
    .bind(username)
    .bind(old_settings.id.to_string())
    .bind(serde_json::json!({ "default_printer_config": old_settings.default_printer_config }))
    .bind(serde_json::json!({ "default_printer_config": updated.default_printer_config }))
    .execute(&mut *tx)
    .await?;

    tx.commit().await?;
    Ok(updated)
}

#[tauri::command]
pub async fn settings_get(state: State<'_, AppState>) -> Result<StoreSettings, String> {
    state
        .require_any_permission(&["settings.manage", "hardware.manage"])
        .await
        .map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;

    let settings = sqlx::query_as::<_, StoreSettings>("SELECT * FROM store_settings LIMIT 1")
        .fetch_optional(&pool)
        .await
        .map_err(|e| e.to_string())?
        .ok_or_else(|| "Store settings not initialized".to_string())?;

    Ok(settings)
}

#[tauri::command]
pub async fn settings_update(
    data: StoreSettingsInput,
    state: State<'_, AppState>,
) -> Result<StoreSettings, String> {
    let session = state
        .require_permission("settings.manage")
        .await
        .map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;

    update_store_settings_service(&pool, session.user_id, &session.username, data)
        .await
        .map_err(|e| e.to_string())
}
