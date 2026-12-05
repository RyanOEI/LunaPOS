use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{AppHandle, Emitter, State};

use crate::app_state::AppState;
use crate::commands::settings_cmd::save_hardware_config_service;
use crate::models::auth::StoreSettings;
use crate::models::reports::{
    AvailableHardwareDevices, DetectedPrinter, HardwareTestResult, PrinterConfig,
    SerialScannerStatus,
};
use crate::services::hardware::{
    list_available_devices, parse_printer_config, prepare_simulated_barcode_scan,
    scan_lan_printers, start_serial_scanner_reader, test_drawer_kick, test_print,
};

async fn resolve_effective_printer_config(
    provided: Option<PrinterConfig>,
    state: &State<'_, AppState>,
) -> Option<PrinterConfig> {
    if provided.is_some() {
        return provided;
    }
    if let Ok(pool) = state.get_pool().await {
        if let Ok(Some(settings)) =
            sqlx::query_as::<_, StoreSettings>("SELECT * FROM store_settings LIMIT 1")
                .fetch_optional(&pool)
                .await
        {
            return parse_printer_config(settings.default_printer_config.as_ref());
        }
    }
    None
}

#[tauri::command]
pub async fn hardware_test_print(
    config: Option<PrinterConfig>,
    state: State<'_, AppState>,
) -> Result<HardwareTestResult, String> {
    state
        .require_permission("hardware.manage")
        .await
        .map_err(|e| e.to_string())?;
    let effective = resolve_effective_printer_config(config, &state).await;
    tokio::task::spawn_blocking(move || test_print(effective))
        .await
        .map_err(|e| format!("Hardware task error: {}", e))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn hardware_test_drawer_kick(
    config: Option<PrinterConfig>,
    state: State<'_, AppState>,
) -> Result<HardwareTestResult, String> {
    state
        .require_permission("hardware.manage")
        .await
        .map_err(|e| e.to_string())?;
    let effective = resolve_effective_printer_config(config, &state).await;
    tokio::task::spawn_blocking(move || test_drawer_kick(effective))
        .await
        .map_err(|e| format!("Hardware task error: {}", e))?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn hardware_list_devices(
    state: State<'_, AppState>,
) -> Result<AvailableHardwareDevices, String> {
    state
        .require_permission("hardware.manage")
        .await
        .map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(list_available_devices)
        .await
        .map_err(|e| format!("Device scan task error: {}", e))
}

#[tauri::command]
pub async fn hardware_scan_lan_printers(
    subnet_prefix: Option<String>,
    state: State<'_, AppState>,
) -> Result<Vec<DetectedPrinter>, String> {
    state
        .require_permission("hardware.manage")
        .await
        .map_err(|e| e.to_string())?;
    scan_lan_printers(subnet_prefix)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn hardware_save_config(
    config: PrinterConfig,
    state: State<'_, AppState>,
) -> Result<StoreSettings, String> {
    let session = state
        .require_permission("hardware.manage")
        .await
        .map_err(|e| e.to_string())?;
    let pool = state.get_pool().await.map_err(|e| e.to_string())?;
    save_hardware_config_service(&pool, session.user_id, &session.username, config)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn hardware_start_serial_scanner(
    config: Option<PrinterConfig>,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SerialScannerStatus, String> {
    state
        .require_any_permission(&["pos.access", "hardware.manage"])
        .await
        .map_err(|e| e.to_string())?;

    // Stop any previous serial scanner listener first
    {
        let mut guard = state.serial_scanner_stop.lock();
        if let Some(prev_flag) = guard.take() {
            prev_flag.store(true, Ordering::Relaxed);
        }
    }

    let effective = resolve_effective_printer_config(config, &state).await;
    let stop_flag = Arc::new(AtomicBool::new(false));
    let app_handle = app.clone();
    let status = start_serial_scanner_reader(effective.as_ref(), stop_flag.clone(), move |code| {
        let _ = app_handle.emit("serial-barcode-scanned", code);
    })
    .map_err(|e| e.to_string())?;

    if status.active && !status.simulated {
        let mut guard = state.serial_scanner_stop.lock();
        *guard = Some(stop_flag);
    }

    Ok(status)
}

#[tauri::command]
pub async fn hardware_stop_serial_scanner(state: State<'_, AppState>) -> Result<(), String> {
    state
        .require_any_permission(&["pos.access", "hardware.manage"])
        .await
        .map_err(|e| e.to_string())?;
    let mut guard = state.serial_scanner_stop.lock();
    if let Some(flag) = guard.take() {
        flag.store(true, Ordering::Relaxed);
    }
    Ok(())
}

#[tauri::command]
pub async fn hardware_simulate_barcode_scan(
    barcode: String,
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<HardwareTestResult, String> {
    state
        .require_any_permission(&["pos.access", "hardware.manage"])
        .await
        .map_err(|e| e.to_string())?;
    let effective = resolve_effective_printer_config(None, &state).await;
    let (clean_code, res) =
        prepare_simulated_barcode_scan(&barcode, effective.as_ref()).map_err(|e| e.to_string())?;
    app.emit("serial-barcode-scanned", clean_code)
        .map_err(|e| e.to_string())?;
    Ok(res)
}
