pub mod app_state;
pub mod commands;
pub mod db;
pub mod error;
pub mod models;
pub mod services;

use std::path::PathBuf;
use tauri::Manager;

use app_state::AppState;
use commands::{
    ar_ap_cmd::*, auth_cmd::*, hardware_cmd::*, inventory_cmd::*, master_cmd::*, pos_cmd::*,
    profile_cmd::*, rbac_cmd::*, report_cmd::*, settings_cmd::*,
};

pub fn get_default_config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("lunapos")
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let default_dir = get_default_config_dir();

    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(move |app| {
            let config_dir = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| default_dir);
            let state = AppState::new(config_dir);
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            // Profile commands
            profile_list,
            profile_test_connection,
            profile_save,
            profile_delete,
            db_connect,
            db_disconnect,
            // Auth commands
            auth_login,
            auth_change_password,
            auth_get_session,
            auth_logout,
            auth_get_own_profile,
            auth_update_own_profile,
            // RBAC & User Management commands
            permission_list,
            role_list,
            role_create,
            role_update,
            role_delete,
            user_list,
            user_create,
            user_update,
            user_reset_password,
            // Master commands
            category_list,
            category_create,
            category_update,
            category_delete,
            unit_list,
            unit_create,
            unit_update,
            unit_delete,
            location_list,
            location_create,
            location_update,
            location_delete,
            location_set_default_pos,
            product_list,
            product_create,
            product_update,
            product_delete,
            unit_resolver_validate,
            // Inventory commands
            inventory_stock_summary,
            inventory_batch_units,
            inventory_low_stock_alerts,
            stock_receipt_create,
            stock_issue_create,
            stock_adjustment_create,
            stock_transfer_create,
            // POS commands
            pos_get_default_location,
            pos_list_locations,
            pos_get_store_config,
            pos_scan_barcode,
            pos_search_products,
            pos_get_products_by_ids,
            pos_checkout,
            pos_void_sale,
            pos_sale_list,
            pos_sale_get,
            pos_get_last_sale,
            pos_print_receipt,
            pos_open_drawer,
            // AR/AP commands
            ar_ap_list,
            ar_ap_get,
            ar_ap_summary_kpis,
            ar_ap_pay,
            ar_ap_create_manual,
            ar_ap_print_receipt,
            ar_ap_open_drawer,
            // Report commands
            report_sales,
            report_gross_profit,
            report_inventory_valuation,
            report_stock_card,
            report_low_stock_expiry,
            report_aging_ar_ap,
            report_audit_trail,
            report_filter_options,
            report_export_excel,
            report_export_excel_save_as,
            // Settings commands
            settings_get,
            settings_update,
            // Hardware commands
            hardware_test_print,
            hardware_test_drawer_kick,
            hardware_list_devices,
            hardware_scan_lan_printers,
            hardware_save_config,
            hardware_start_serial_scanner,
            hardware_stop_serial_scanner,
            hardware_simulate_barcode_scan,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
