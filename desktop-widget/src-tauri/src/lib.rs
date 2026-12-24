mod desktop_pin;
mod sync;

use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use std::time::Duration;
use sync::{
    decode_quick_bundle, is_valid_apps_script_url, load_cached_data, load_config,
    pull_from_google_sheet, resolve_data_dir, save_config, CachedSheetData, QuickBundleDecoded,
    SyncPullResponse, WidgetConfig,
};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, State, WindowEvent,
};
use tauri_plugin_notification::NotificationExt;

struct AppState {
    config: Mutex<WidgetConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BootstrapPayload {
    config: WidgetConfig,
    cache: Option<CachedSheetData>,
    autostart: bool,
    data_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ConfigPatch {
    web_app_url: Option<String>,
    secret: Option<String>,
    theme: Option<String>,
    opacity_pct: Option<u8>,
    sync_interval_min: Option<u32>,
    locked: Option<bool>,
    notify_enabled: Option<bool>,
}

#[tauri::command]
fn get_bootstrap_state(state: State<'_, AppState>) -> BootstrapPayload {
    let config = state
        .config
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| load_config());
    let cache = load_cached_data();
    let autostart = desktop_pin::is_autostart_enabled();
    let data_dir = resolve_data_dir().to_string_lossy().to_string();

    BootstrapPayload {
        config,
        cache,
        autostart,
        data_dir,
    }
}

#[tauri::command]
fn decode_quick_sync_bundle(raw: String) -> Result<QuickBundleDecoded, String> {
    decode_quick_bundle(&raw)
}

#[tauri::command]
fn update_widget_config(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: ConfigPatch,
) -> Result<WidgetConfig, String> {
    let updated = {
        let mut cfg = state
            .config
            .lock()
            .map_err(|_| "Không khóa được trạng thái cấu hình".to_string())?;

        if let Some(url) = patch.web_app_url {
            let trimmed = url.trim().to_string();
            if !trimmed.is_empty() && !is_valid_apps_script_url(&trimmed) {
                return Err(
                    "URL Apps Script phải có dạng https://script.google.com/macros/s/.../exec"
                        .to_string(),
                );
            }
            cfg.web_app_url = trimmed;
        }
        if let Some(secret) = patch.secret {
            cfg.secret = secret.trim().to_string();
        }
        if let Some(theme) = patch.theme {
            cfg.theme = match theme.as_str() {
                "light" | "clear" | "dark" => theme,
                _ => "dark".to_string(),
            };
        }
        if let Some(opacity) = patch.opacity_pct {
            cfg.opacity_pct = opacity.clamp(15, 92);
        }
        if let Some(interval) = patch.sync_interval_min {
            cfg.sync_interval_min = interval.clamp(1, 120);
        }
        if let Some(locked) = patch.locked {
            cfg.locked = locked;
        }
        if let Some(notify) = patch.notify_enabled {
            cfg.notify_enabled = notify;
        }

        save_config(&cfg)?;
        cfg.clone()
    };

    if let Some(win) = app.get_webview_window("main") {
        desktop_pin::apply_glass_effect(&win, &updated.theme, updated.opacity_pct);
    }

    Ok(updated)
}

#[tauri::command]
async fn sync_google_sheets(
    state: State<'_, AppState>,
    web_app_url: Option<String>,
    secret: Option<String>,
) -> Result<SyncPullResponse, String> {
    let (target_url, target_secret) = {
        let cfg = state
            .config
            .lock()
            .map_err(|_| "Không đọc được cấu hình".to_string())?;
        let u = web_app_url
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| cfg.web_app_url.clone());
        let s = secret
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| cfg.secret.clone());
        (u, s)
    };

    let result = pull_from_google_sheet(&target_url, &target_secret).await?;

    if let Ok(mut cfg) = state.config.lock() {
        cfg.web_app_url = target_url;
        cfg.secret = target_secret;
        cfg.last_revision = result.revision;
        cfg.last_synced_at = Some(result.fetched_at.clone());
        if result.spreadsheet_name.is_some() {
            cfg.spreadsheet_name = result.spreadsheet_name.clone();
        }
        let _ = save_config(&cfg);
    }

    Ok(result)
}

#[tauri::command]
fn set_windows_autostart(enable: bool) -> Result<bool, String> {
    desktop_pin::set_autostart_enabled(enable)?;
    Ok(desktop_pin::is_autostart_enabled())
}

#[tauri::command]
fn send_desktop_alert(app: AppHandle, title: String, body: String) -> Result<(), String> {
    app.notification()
        .builder()
        .title(&title)
        .body(&body)
        .show()
        .map_err(|e| format!("Không gửi được thông báo Windows: {}", e))
}

#[tauri::command]
fn reset_widget_position(app: AppHandle, state: State<'_, AppState>) -> Result<(), String> {
    let Some(win) = app.get_webview_window("main") else {
        return Ok(());
    };
    position_top_right(&win, 364, 588);
    if let Ok(pos) = win.outer_position() {
        if let Ok(mut cfg) = state.config.lock() {
            cfg.window_x = Some(pos.x);
            cfg.window_y = Some(pos.y);
            cfg.window_w = Some(364);
            cfg.window_h = Some(588);
            let _ = save_config(&cfg);
        }
    }
    Ok(())
}

fn position_top_right(win: &tauri::WebviewWindow, width: u32, height: u32) {
    let _ = win.set_size(LogicalSize::new(width as f64, height as f64));
    if let Ok(Some(monitor)) = win.current_monitor() {
        let mon_pos = monitor.position();
        let mon_size = monitor.size();
        let scale = monitor.scale_factor();
        let margin = (22.0 * scale) as i32;
        let actual_w = win
            .outer_size()
            .map(|s| s.width as i32)
            .unwrap_or((width as f64 * scale) as i32);
        let x = mon_pos.x + (mon_size.width as i32) - actual_w - margin;
        let y = mon_pos.y + margin;
        let _ = win.set_position(PhysicalPosition::new(x.max(mon_pos.x), y));
    }
}

fn restore_or_default_geometry(win: &tauri::WebviewWindow, cfg: &WidgetConfig) {
    let w = cfg.window_w.unwrap_or(364).clamp(324, 520);
    let h = cfg.window_h.unwrap_or(588).clamp(460, 920);
    let _ = win.set_size(LogicalSize::new(w as f64, h as f64));

    if let (Some(x), Some(y)) = (cfg.window_x, cfg.window_y) {
        if x > -2000 && x < 10000 && y > -1000 && y < 6000 {
            let _ = win.set_position(PhysicalPosition::new(x, y));
            return;
        }
    }
    position_top_right(win, w, h);
}

fn setup_system_tray(app: &tauri::App) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "Hiện lịch trên Desktop", true, None::<&str>)?;
    let sync_item = MenuItem::with_id(app, "sync", "Đồng bộ Google Sheets ngay", true, None::<&str>)?;
    let lock_item = MenuItem::with_id(app, "toggle_lock", "Bật / Tắt khóa vị trí", true, None::<&str>)?;
    let reset_pos_item = MenuItem::with_id(app, "reset_pos", "Đưa về góc phải màn hình", true, None::<&str>)?;
    let settings_item = MenuItem::with_id(app, "settings", "Cài đặt đồng bộ & kính mờ", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let hide_item = MenuItem::with_id(app, "hide", "Tạm ẩn xuống khay", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Thoát QLVB Widget", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &show_item,
            &sync_item,
            &lock_item,
            &reset_pos_item,
            &settings_item,
            &sep,
            &hide_item,
            &quit_item,
        ],
    )?;

    let mut builder = TrayIconBuilder::with_id("qlvb-desktop-tray")
        .tooltip("QLVB PRO — Lịch Báo Cáo Desktop")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                desktop_pin::set_user_hidden(false);
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    desktop_pin::pin_to_desktop(&win);
                }
            }
            "hide" => {
                desktop_pin::set_user_hidden(true);
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.hide();
                }
            }
            "sync" => {
                let _ = app.emit("tray-trigger-sync", ());
            }
            "toggle_lock" => {
                let _ = app.emit("tray-toggle-lock", ());
            }
            "reset_pos" => {
                desktop_pin::set_user_hidden(false);
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    position_top_right(&win, 364, 588);
                    desktop_pin::pin_to_desktop(&win);
                    if let Ok(pos) = win.outer_position() {
                        if let Ok(mut cfg) = app.state::<AppState>().config.lock() {
                            cfg.window_x = Some(pos.x);
                            cfg.window_y = Some(pos.y);
                            let _ = save_config(&cfg);
                        }
                    }
                }
            }
            "settings" => {
                desktop_pin::set_user_hidden(false);
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    desktop_pin::pin_to_desktop(&win);
                }
                let _ = app.emit("tray-open-settings", ());
            }
            "quit" => {
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                desktop_pin::set_user_hidden(false);
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.show();
                    desktop_pin::pin_to_desktop(&win);
                }
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let initial_config = load_config();

    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .manage(AppState {
            config: Mutex::new(initial_config.clone()),
        })
        .invoke_handler(tauri::generate_handler![
            get_bootstrap_state,
            decode_quick_sync_bundle,
            update_widget_config,
            sync_google_sheets,
            set_windows_autostart,
            send_desktop_alert,
            reset_widget_position
        ])
        .setup(move |app| {
            setup_system_tray(app)?;

            if let Some(win) = app.get_webview_window("main") {
                restore_or_default_geometry(&win, &initial_config);
                desktop_pin::apply_glass_effect(
                    &win,
                    &initial_config.theme,
                    initial_config.opacity_pct,
                );
                let _ = win.show();
                desktop_pin::pin_to_desktop(&win);

                // Persist moved/resized position for portable startup restoration
                let app_handle_for_events = app.handle().clone();
                win.on_window_event(move |event| match event {
                    WindowEvent::Moved(pos) => {
                        if pos.x > -2000 && pos.y > -1000 {
                            if let Ok(mut cfg) = app_handle_for_events
                                .state::<AppState>()
                                .config
                                .lock()
                            {
                                cfg.window_x = Some(pos.x);
                                cfg.window_y = Some(pos.y);
                                let _ = save_config(&cfg);
                            }
                        }
                    }
                    WindowEvent::Resized(size) => {
                        let scale = app_handle_for_events
                            .get_webview_window("main")
                            .and_then(|w| w.scale_factor().ok())
                            .unwrap_or(1.0);
                        let logical_w = (size.width as f64 / scale).round() as u32;
                        let logical_h = (size.height as f64 / scale).round() as u32;
                        if logical_w >= 300 && logical_h >= 420 {
                            if let Ok(mut cfg) = app_handle_for_events
                                .state::<AppState>()
                                .config
                                .lock()
                            {
                                cfg.window_w = Some(logical_w);
                                cfg.window_h = Some(logical_h);
                                let _ = save_config(&cfg);
                            }
                        }
                    }
                    _ => {}
                });

                // Lightweight desktop-pin watchdog so Win+D / Win+M never hides the gadget
                let watchdog_handle = app.handle().clone();
                std::thread::spawn(move || loop {
                    std::thread::sleep(Duration::from_millis(1800));
                    if let Some(w) = watchdog_handle.get_webview_window("main") {
                        desktop_pin::keep_alive_on_desktop(&w);
                    }
                });
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Lỗi khởi chạy QLVB Desktop Widget");
}
