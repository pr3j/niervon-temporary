#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod commands;
mod license;
mod state;

use commands::*;
use state::AppState;
use tauri::Manager;

fn main() {
    // Pass by value: Tauri wraps managed state in its own Arc. Passing
    // `Arc<AppState>` registers the *wrapper* type, so every
    // `app.state::<AppState>()` / `State<AppState>` lookup misses and setup
    // panics with "state() called before manage()" (exit 101, white screen,
    // instant close). This bug predates the MSI: the GUI never launched once.
    let state = AppState::new();

    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_fs::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_shell::init())
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            // Account commands
            get_accounts,
            create_account,
            update_account,
            delete_account,
            // Transaction commands
            get_transactions,
            create_transaction,
            delete_transaction,
            // Recurring commands
            get_recurring_rules,
            create_recurring_rule,
            delete_recurring_rule,
            // Forecast commands
            get_cash_flow_forecast,
            // Loan commands
            get_loans,
            create_loan,
            delete_loan,
            get_loan_schedule,
            // Asset commands
            get_assets,
            create_asset,
            delete_asset,
            get_asset_schedule,
            // Invoice commands
            get_invoices,
            create_invoice,
            delete_invoice,
            record_invoice_payment,
            get_customers,
            create_customer,
            // Budget commands
            get_budgets,
            create_budget,
            delete_budget,
            get_budget_progress,
            // Journal
            get_journal,
            // Vendor commands
            get_vendors,
            create_vendor,
            delete_vendor,
            // Bill commands
            get_bills,
            create_bill,
            delete_bill,
            pay_bill,
            // Employee / payroll commands
            get_employees,
            create_employee,
            delete_employee,
            run_payroll,
            // Invoice template commands
            get_invoice_templates,
            create_invoice_template,
            delete_invoice_template,
            generate_invoices,
            // Savings goal commands
            get_savings_goals,
            create_savings_goal,
            contribute_to_goal,
            delete_savings_goal,
            // Report commands
            get_financial_position,
            get_income_statement,
            get_health_metrics,
            // Anomaly commands
            detect_anomalies,
            // Scenario commands
            run_scenario,
            // Persistence commands
            persist_to_sqlite,
            load_from_sqlite,
            // Migration commands
            migrate_from_finwise,
            export_data,
            import_data,
            // Settings commands
            get_settings,
            save_settings,
            // Theme commands
            get_themes,
            create_theme,
            update_theme,
            delete_theme,
            set_active_theme,
            export_theme,
            import_theme,
            // Backup/Restore commands
            create_backup,
            restore_backup,
            // Notification/Suggestions commands
            get_notifications,
            mark_notification_read,
            get_suggestions,
            // Auto-save commands
            trigger_auto_save,
            get_auto_save_status,
            // Tray commands
            set_tray_settings,
            // Goal/Suggestion commands
            set_active_goal,
            // Density commands
            set_density,
            // Tray commands
            show_window,
            hide_window,
            quit_app,
            // License and release metadata
            get_license_status,
            activate_license,
            get_release_info,
        ])
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
            "quit" => {
                app.exit(0);
            }
            _ => {}
        })
        .setup(|app| {
            #[cfg(debug_assertions)]
            {
                let window = app.get_webview_window("main").unwrap();
                window.open_devtools();
            }

            // Point state at the real OS app-data dir, then restore settings
            // and user data from disk (fresh start when nothing is saved).
            let state = app.state::<AppState>();
            if let Ok(data_dir) = app.path().app_data_dir() {
                let dir = data_dir.join("niervon");
                let _ = std::fs::create_dir_all(&dir);
                state.set_data_dir(dir);
            }
            let _ = crate::commands::load_settings_from_disk(&state);
            let _ = crate::commands::load_all_from_disk(&state);
            let settings = state.settings.read().clone();
            // Self-heal the OS autostart entry from the persisted flags.
            crate::commands::apply_autostart(
                settings.tray.run_at_startup,
                settings.tray.run_at_startup_in_tray,
            );

            // Tray icon: without it, "close to tray" hides the window into
            // nothing and the app looks broken. Left-click restores.
            if let Some(icon) = app.default_window_icon().cloned() {
                use tauri::menu::{Menu, MenuItem};
                use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
                let show = MenuItem::with_id(app, "show", "Show Niervon", true, None::<&str>)?;
                let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
                let menu = Menu::with_items(app, &[&show, &quit])?;
                let _tray = TrayIconBuilder::new()
                    .icon(icon)
                    .menu(&menu)
                    .tooltip("Niervon")
                    .show_menu_on_left_click(false)
                    .on_tray_icon_event(|tray, event| {
                        if let TrayIconEvent::Click {
                            button: MouseButton::Left,
                            button_state: MouseButtonState::Up,
                            ..
                        } = event
                        {
                            let app = tray.app_handle();
                            if let Some(window) = app.get_webview_window("main") {
                                let _ = window.show();
                                let _ = window.set_focus();
                            }
                        }
                    })
                    .build(app)?;
            }

            // Hidden start: `--minimized`/`--hidden` (autostart-in-tray), or
            // the start_minimized setting on a normal launch. Anything else
            // shows + focuses the window. NOTE: the window config is
            // visible:false, so *something here must always show or hide it
            // explicitly* or the app starts as an invisible process.
            let minimized = std::env::args().any(|a| a == "--minimized" || a == "--hidden");
            let start_hidden = minimized || settings.tray.start_minimized;
            if let Some(window) = app.get_webview_window("main") {
                if start_hidden {
                    let _ = window.hide();
                } else {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }

            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                let state = window.state::<AppState>();
                let settings = state.settings.read();
                if settings.tray.close_to_tray {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}

// Tray commands
#[tauri::command]
async fn show_window(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        window.show().map_err(|e| e.to_string())?;
        window.set_focus().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
async fn hide_window(app: tauri::AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        window.hide().map_err(|e| e.to_string())?;
    }
    Ok(())
}

#[tauri::command]
async fn quit_app(app: tauri::AppHandle) -> Result<(), String> {
    app.exit(0);
    Ok(())
}