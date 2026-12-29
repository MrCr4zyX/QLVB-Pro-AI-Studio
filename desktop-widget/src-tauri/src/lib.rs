mod desktop_pin;
mod sync;

use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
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

const DEFAULT_WIDGET_W: u32 = 302; // ~8 cm at 96 DPI
const DEFAULT_WIDGET_H: u32 = 265; // ~7 cm at 96 DPI

struct AppState {
    config: Mutex<WidgetConfig>,
    config_dirty: AtomicBool,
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
    blur_mode: Option<String>,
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
        if let Some(blur_mode) = patch.blur_mode {
            cfg.blur_mode = match blur_mode.as_str() {
                "acrylic" | "deep" => blur_mode,
                _ => "deep".to_string(),
            };
        }
        if let Some(opacity) = patch.opacity_pct {
            cfg.opacity_pct = opacity.clamp(10, 100);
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
        desktop_pin::apply_glass_effect(
            &win,
            &updated.theme,
            updated.opacity_pct,
            &updated.blur_mode,
        );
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
    position_top_right(&win, DEFAULT_WIDGET_W, DEFAULT_WIDGET_H);
    if let Ok(pos) = win.outer_position() {
        if let Ok(mut cfg) = state.config.lock() {
            cfg.window_x = Some(pos.x);
            cfg.window_y = Some(pos.y);
            cfg.window_w = Some(DEFAULT_WIDGET_W);
            cfg.window_h = Some(DEFAULT_WIDGET_H);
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

fn is_position_on_any_monitor(win: &tauri::WebviewWindow, x: i32, y: i32) -> bool {
    let Ok(monitors) = win.available_monitors() else {
        return true;
    };
    if monitors.is_empty() {
        return true;
    }
    monitors.iter().any(|m| {
        let pos = m.position();
        let size = m.size();
        let left = pos.x - 40;
        let top = pos.y - 40;
        let right = pos.x + size.width as i32 - 80;
        let bottom = pos.y + size.height as i32 - 80;
        x >= left && x <= right && y >= top && y <= bottom
    })
}

fn restore_or_default_geometry(win: &tauri::WebviewWindow, cfg: &WidgetConfig) {
    let w = cfg.window_w.unwrap_or(DEFAULT_WIDGET_W).clamp(276, 520);
    let h = cfg.window_h.unwrap_or(DEFAULT_WIDGET_H).clamp(242, 720);
    let _ = win.set_size(LogicalSize::new(w as f64, h as f64));

    if let (Some(x), Some(y)) = (cfg.window_x, cfg.window_y) {
        if x > -16000 && x < 16000 && y > -16000 && y < 16000 && is_position_on_any_monitor(win, x, y)
        {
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
                    position_top_right(&win, DEFAULT_WIDGET_W, DEFAULT_WIDGET_H);
                    desktop_pin::pin_to_desktop(&win);
                    if let Ok(pos) = win.outer_position() {
                        if let Ok(mut cfg) = app.state::<AppState>().config.lock() {
                            cfg.window_x = Some(pos.x);
                            cfg.window_y = Some(pos.y);
                            cfg.window_w = Some(DEFAULT_WIDGET_W);
                            cfg.window_h = Some(DEFAULT_WIDGET_H);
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
    let Some(_instance_guard) = desktop_pin::try_acquire_single_instance() else {
        return;
    };

    let initial_config = load_config();

    tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .manage(AppState {
            config: Mutex::new(initial_config.clone()),
            config_dirty: AtomicBool::new(false),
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
                    &initial_config.blur_mode,
                );
                let _ = win.show();
                desktop_pin::pin_to_desktop(&win);

                // Track moved/resized geometry in memory; flush to disk on background tick (avoids UI drag lag)
                let app_handle_for_events = app.handle().clone();
                win.on_window_event(move |event| match event {
                    WindowEvent::Moved(pos) => {
                        if pos.x > -16000 && pos.y > -16000 && pos.x < 16000 && pos.y < 16000 {
                            let state = app_handle_for_events.state::<AppState>();
                            if let Ok(mut cfg) = state.config.lock() {
                                if cfg.window_x != Some(pos.x) || cfg.window_y != Some(pos.y) {
                                    cfg.window_x = Some(pos.x);
                                    cfg.window_y = Some(pos.y);
                                    state.config_dirty.store(true, Ordering::SeqCst);
                                }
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
                        if logical_w >= 260 && logical_h >= 220 {
                            let state = app_handle_for_events.state::<AppState>();
                            if let Ok(mut cfg) = state.config.lock() {
                                if cfg.window_w != Some(logical_w)
                                    || cfg.window_h != Some(logical_h)
                                {
                                    cfg.window_w = Some(logical_w);
                                    cfg.window_h = Some(logical_h);
                                    state.config_dirty.store(true, Ordering::SeqCst);
                                }
                            }
                        }
                    }
                    _ => {}
                });

                // Lightweight watchdog: flushes debounced geometry changes and keeps widget visible on main UI thread
                let watchdog_handle = app.handle().clone();
                std::thread::spawn(move || loop {
                    std::thread::sleep(Duration::from_millis(1800));

                    let state = watchdog_handle.state::<AppState>();
                    if state.config_dirty.swap(false, Ordering::SeqCst) {
                        if let Ok(cfg) = state.config.lock() {
                            let _ = save_config(&cfg);
                        }
                    }

                    let ui_handle = watchdog_handle.clone();
                    let _ = watchdog_handle.run_on_main_thread(move || {
                        if let Some(w) = ui_handle.get_webview_window("main") {
                            desktop_pin::keep_alive_on_desktop(&w);
                        }
                    });
                });
            }

            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("Lỗi khởi chạy QLVB Desktop Widget");
}
