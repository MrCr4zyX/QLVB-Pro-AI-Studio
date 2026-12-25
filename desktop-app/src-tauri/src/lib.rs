mod bg_sync;

use bg_sync::{
    format_deadline_alert_body, format_iso, is_valid_apps_script_url, load_bg_state, load_config,
    pull_alerts_from_google_sheet, recompute_counts_for_today, resolve_data_dir, save_bg_state,
    save_config, win_sys_util, DesktopBgState, DesktopConfig, DueAlertItem,
};
use chrono::{Datelike, Duration as ChronoDuration, Local, NaiveTime, Timelike, Weekday};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{
    AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};
use tauri_plugin_notification::NotificationExt;

static FORCE_EXIT: AtomicBool = AtomicBool::new(false);

struct AppState {
    config: Mutex<DesktopConfig>,
    bg_state: Mutex<DesktopBgState>,
}

struct TrayMenuItems {
    toggle_tray: MenuItem<tauri::Wry>,
    toggle_unload: MenuItem<tauri::Wry>,
    toggle_autostart: MenuItem<tauri::Wry>,
    toggle_notify: MenuItem<tauri::Wry>,
}

struct TrayMenuState(Mutex<Option<TrayMenuItems>>);

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DesktopSettingsDto {
    close_to_tray: bool,
    unload_webview_on_hide: bool,
    autostart_enabled: bool,
    notify_enabled: bool,
    notify_on_startup: bool,
    bg_sync_enabled: bool,
    bg_sync_interval_min: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct DesktopSettingsPatch {
    close_to_tray: Option<bool>,
    unload_webview_on_hide: Option<bool>,
    autostart_enabled: Option<bool>,
    notify_enabled: Option<bool>,
    notify_on_startup: Option<bool>,
    bg_sync_enabled: Option<bool>,
    bg_sync_interval_min: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BgSyncPayload {
    web_app_url: Option<String>,
    secret: Option<String>,
    last_synced_revision: Option<u64>,
    spreadsheet_name: Option<String>,
    overdue_count: usize,
    urgent_today_count: usize,
    soon_7_count: usize,
    total_alerts_count: usize,
    due_alerts: Vec<DueAlertItem>,
    last_backup_at: Option<String>,
}

fn build_settings_dto(cfg: &DesktopConfig) -> DesktopSettingsDto {
    DesktopSettingsDto {
        close_to_tray: cfg.close_to_tray,
        unload_webview_on_hide: cfg.unload_webview_on_hide,
        autostart_enabled: win_sys_util::is_autostart_enabled(),
        notify_enabled: cfg.notify_enabled,
        notify_on_startup: cfg.notify_on_startup,
        bg_sync_enabled: cfg.bg_sync_enabled,
        bg_sync_interval_min: cfg.bg_sync_interval_min,
    }
}

fn send_windows_toast(app: &AppHandle, title: &str, body: &str) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        match win_sys_util::show_native_tray_balloon(title, body) {
            Ok(()) => return Ok(()),
            Err(native_err) => {
                return app
                    .notification()
                    .builder()
                    .title(title)
                    .body(body)
                    .show()
                    .map_err(|e| {
                        format!(
                            "Không gửi được thông báo Windows ({}; dự phòng WinRT: {})",
                            native_err, e
                        )
                    });
            }
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        app.notification()
            .builder()
            .title(title)
            .body(body)
            .show()
            .map_err(|e| format!("Không gửi được thông báo hệ thống: {}", e))
    }
}

fn refresh_tray_labels(app: &AppHandle) {
    let cfg = app
        .state::<AppState>()
        .config
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let autostart = win_sys_util::is_autostart_enabled();

    let tray_state = app.state::<TrayMenuState>();
    if let Ok(guard) = tray_state.0.lock() {
        if let Some(items) = guard.as_ref() {
            let mark = |on: bool| if on { "✓" } else { "☐" };
            let _ = items.toggle_tray.set_text(format!(
                "{} Chạy nền khay hệ thống khi đóng",
                mark(cfg.close_to_tray)
            ));
            let _ = items.toggle_unload.set_text(format!(
                "{} Giải phóng WebView2 khi ẩn (tiết kiệm RAM)",
                mark(cfg.unload_webview_on_hide)
            ));
            let _ = items.toggle_autostart.set_text(format!(
                "{} Khởi động cùng Windows (chế độ nền)",
                mark(autostart)
            ));
            let _ = items.toggle_notify.set_text(format!(
                "{} Thông báo Windows Toast định kỳ",
                mark(cfg.notify_enabled)
            ));
        }
    };
}

fn unload_or_hide_main_window(app: &AppHandle) {
    let (unload, should_hint) = {
        let state = app.state::<AppState>();
        let Ok(mut cfg) = state.config.lock() else {
            return;
        };
        let hint = !cfg.tray_hint_shown;
        if hint {
            cfg.tray_hint_shown = true;
            let _ = save_config(&cfg);
        }
        (cfg.unload_webview_on_hide, hint)
    };

    if unload {
        let app_for_ui = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(win) = app_for_ui.get_webview_window("main") {
                let _ = win.destroy();
            }
        });
        if should_hint {
            let _ = send_windows_toast(
                app,
                "QLVB PRO vẫn đang chạy nền",
                "WebView2 đã giải phóng để tiết kiệm RAM. Bấm biểu tượng QLVB ở khay đồng hồ để mở lại.",
            );
        }
    } else if let Some(win) = app.get_webview_window("main") {
        let _ = win.hide();
        if should_hint {
            let _ = send_windows_toast(
                app,
                "QLVB PRO đã thu nhỏ xuống khay",
                "Ứng dụng đang chạy ngầm và tiếp tục canh hạn báo cáo cho bạn.",
            );
        }
    }
}

fn attach_main_window_handlers(app: AppHandle, win: &WebviewWindow) {
    win.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            let close_to_tray = app
                .state::<AppState>()
                .config
                .lock()
                .map(|c| c.close_to_tray)
                .unwrap_or(true);

            if close_to_tray && !FORCE_EXIT.load(Ordering::SeqCst) {
                api.prevent_close();
                unload_or_hide_main_window(&app);
            } else {
                FORCE_EXIT.store(true, Ordering::SeqCst);
            }
        }
    });
}

fn open_or_focus_main_window(app: &AppHandle, open_sync_tab: bool) {
    let app_for_ui = app.clone();
    let _ = app.run_on_main_thread(move || {
        if let Some(win) = app_for_ui.get_webview_window("main") {
            let _ = win.unminimize();
            let _ = win.show();
            let _ = win.set_focus();
            if open_sync_tab {
                let _ = app_for_ui.emit("tray-open-settings", ());
            }
            return;
        }

        let target_path = if open_sync_tab {
            "index.html?tab=sync"
        } else {
            "index.html"
        };

        let Ok(win) = WebviewWindowBuilder::new(
            &app_for_ui,
            "main",
            WebviewUrl::App(target_path.into()),
        )
        .title("QLVB PRO — Quản Lý Văn Bản & Thời Hạn Báo Cáo")
        .inner_size(1180.0, 780.0)
        .min_inner_size(420.0, 620.0)
        .center()
        .resizable(true)
        .visible(true)
        .build()
        else {
            return;
        };

        attach_main_window_handlers(app_for_ui.clone(), &win);
        let _ = win.set_focus();
    });
}

#[tauri::command]
fn get_desktop_settings(state: State<'_, AppState>) -> DesktopSettingsDto {
    let cfg = state
        .config
        .lock()
        .map(|g| g.clone())
        .unwrap_or_else(|_| load_config());
    build_settings_dto(&cfg)
}

#[tauri::command]
fn update_desktop_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    patch: DesktopSettingsPatch,
) -> Result<DesktopSettingsDto, String> {
    if let Some(enable_auto) = patch.autostart_enabled {
        win_sys_util::set_autostart_enabled(enable_auto)?;
    }

    let dto = {
        let mut cfg = state
            .config
            .lock()
            .map_err(|_| "Không khóa được trạng thái cấu hình Desktop".to_string())?;

        if let Some(v) = patch.close_to_tray {
            cfg.close_to_tray = v;
        }
        if let Some(v) = patch.unload_webview_on_hide {
            cfg.unload_webview_on_hide = v;
        }
        if let Some(v) = patch.notify_enabled {
            cfg.notify_enabled = v;
        }
        if let Some(v) = patch.notify_on_startup {
            cfg.notify_on_startup = v;
        }
        if let Some(v) = patch.bg_sync_enabled {
            cfg.bg_sync_enabled = v;
        }
        if let Some(interval) = patch.bg_sync_interval_min {
            cfg.bg_sync_interval_min = interval.clamp(1, 1440);
        }

        save_config(&cfg)?;
        build_settings_dto(&cfg)
    };

    refresh_tray_labels(&app);
    Ok(dto)
}

#[tauri::command]
fn sync_desktop_bg_state(state: State<'_, AppState>, payload: BgSyncPayload) -> Result<(), String> {
    if let Ok(mut cfg) = state.config.lock() {
        let mut changed = false;
        if let Some(url) = payload.web_app_url {
            let clean = url.trim().to_string();
            if clean.is_empty() || is_valid_apps_script_url(&clean) {
                if cfg.web_app_url != clean {
                    cfg.web_app_url = clean;
                    changed = true;
                }
            }
        }
        if let Some(sec) = payload.secret {
            let clean = sec.trim().to_string();
            if cfg.secret != clean {
                cfg.secret = clean;
                changed = true;
            }
        }
        if let Some(rev) = payload.last_synced_revision {
            if cfg.last_revision != rev {
                cfg.last_revision = rev;
                changed = true;
            }
        }
        if payload.spreadsheet_name.is_some() && cfg.spreadsheet_name != payload.spreadsheet_name {
            cfg.spreadsheet_name = payload.spreadsheet_name;
            changed = true;
        }
        if changed {
            let _ = save_config(&cfg);
        }
    }

    if let Ok(mut bg) = state.bg_state.lock() {
        bg.overdue_count = payload.overdue_count;
        bg.urgent_today_count = payload.urgent_today_count;
        bg.soon_7_count = payload.soon_7_count;
        bg.total_alerts_count = payload.total_alerts_count;
        bg.due_alerts = payload.due_alerts;
        bg.last_backup_at = payload.last_backup_at;
        bg.updated_at = Some(Local::now().to_rfc3339());
        let _ = save_bg_state(&bg);
    }

    Ok(())
}

#[tauri::command]
fn send_desktop_toast(app: AppHandle, title: String, body: String) -> Result<(), String> {
    send_windows_toast(&app, &title, &body)
}

#[tauri::command]
fn hide_to_tray(app: AppHandle) -> Result<(), String> {
    unload_or_hide_main_window(&app);
    Ok(())
}

fn setup_system_tray(app: &tauri::App) -> tauri::Result<()> {
    let cfg = app
        .state::<AppState>()
        .config
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    let autostart = win_sys_util::is_autostart_enabled();
    let mark = |on: bool| if on { "✓" } else { "☐" };

    let open_item = MenuItem::with_id(app, "open", "Mở QLVB PRO", true, None::<&str>)?;
    let hide_ram_item = MenuItem::with_id(
        app,
        "hide_ram",
        "Thu gọn giải phóng RAM (chạy nền)",
        true,
        None::<&str>,
    )?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let toggle_tray = MenuItem::with_id(
        app,
        "toggle_tray",
        format!("{} Chạy nền khay hệ thống khi đóng", mark(cfg.close_to_tray)),
        true,
        None::<&str>,
    )?;
    let toggle_unload = MenuItem::with_id(
        app,
        "toggle_unload",
        format!(
            "{} Giải phóng WebView2 khi ẩn (tiết kiệm RAM)",
            mark(cfg.unload_webview_on_hide)
        ),
        true,
        None::<&str>,
    )?;
    let toggle_autostart = MenuItem::with_id(
        app,
        "toggle_autostart",
        format!(
            "{} Khởi động cùng Windows (chế độ nền)",
            mark(autostart)
        ),
        true,
        None::<&str>,
    )?;
    let toggle_notify = MenuItem::with_id(
        app,
        "toggle_notify",
        format!("{} Thông báo Windows Toast định kỳ", mark(cfg.notify_enabled)),
        true,
        None::<&str>,
    )?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let check_now_item = MenuItem::with_id(
        app,
        "check_now",
        "Kiểm tra hạn & đồng bộ ngay",
        true,
        None::<&str>,
    )?;
    let settings_item = MenuItem::with_id(
        app,
        "settings",
        "Cài đặt đồng bộ & App PC",
        true,
        None::<&str>,
    )?;
    let sep3 = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", "Thoát hoàn toàn QLVB PRO", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[
            &open_item,
            &hide_ram_item,
            &sep1,
            &toggle_tray,
            &toggle_unload,
            &toggle_autostart,
            &toggle_notify,
            &sep2,
            &check_now_item,
            &settings_item,
            &sep3,
            &quit_item,
        ],
    )?;

    if let Ok(mut guard) = app.state::<TrayMenuState>().0.lock() {
        *guard = Some(TrayMenuItems {
            toggle_tray,
            toggle_unload,
            toggle_autostart,
            toggle_notify,
        });
    }

    let mut builder = TrayIconBuilder::with_id("qlvb-pro-desktop-tray")
        .tooltip("QLVB PRO Desktop — Nhấn đúp hoặc click trái để mở")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => {
                open_or_focus_main_window(app, false);
            }
            "hide_ram" => {
                unload_or_hide_main_window(app);
            }
            "toggle_tray" => {
                if let Ok(mut cfg) = app.state::<AppState>().config.lock() {
                    cfg.close_to_tray = !cfg.close_to_tray;
                    let _ = save_config(&cfg);
                }
                refresh_tray_labels(app);
            }
            "toggle_unload" => {
                if let Ok(mut cfg) = app.state::<AppState>().config.lock() {
                    cfg.unload_webview_on_hide = !cfg.unload_webview_on_hide;
                    let _ = save_config(&cfg);
                }
                refresh_tray_labels(app);
            }
            "toggle_autostart" => {
                let next = !win_sys_util::is_autostart_enabled();
                if let Err(err) = win_sys_util::set_autostart_enabled(next) {
                    let _ = send_windows_toast(app, "QLVB PRO — Lỗi khởi động", &err);
                } else {
                    refresh_tray_labels(app);
                }
            }
            "toggle_notify" => {
                if let Ok(mut cfg) = app.state::<AppState>().config.lock() {
                    cfg.notify_enabled = !cfg.notify_enabled;
                    let _ = save_config(&cfg);
                }
                refresh_tray_labels(app);
            }
            "check_now" => {
                if app.get_webview_window("main").is_some() {
                    let _ = app.emit("tray-force-sync", ());
                }
                let app_bg = app.clone();
                std::thread::spawn(move || {
                    run_immediate_bg_check(&app_bg, true);
                });
            }
            "settings" => {
                open_or_focus_main_window(app, true);
            }
            "quit" => {
                FORCE_EXIT.store(true, Ordering::SeqCst);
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
                open_or_focus_main_window(tray.app_handle(), false);
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

fn run_immediate_bg_check(app: &AppHandle, show_summary_toast: bool) {
    let (web_app_url, secret, prev_rev, notify_enabled) = {
        let state = app.state::<AppState>();
        let Ok(cfg) = state.config.lock() else {
            return;
        };
        (
            cfg.web_app_url.clone(),
            cfg.secret.clone(),
            cfg.last_revision,
            cfg.notify_enabled,
        )
    };

    let prev_backup = app
        .state::<AppState>()
        .bg_state
        .lock()
        .ok()
        .and_then(|b| b.last_backup_at.clone());

    if is_valid_apps_script_url(&web_app_url) && !secret.trim().is_empty() {
        match pull_alerts_from_google_sheet(&web_app_url, &secret, prev_rev, prev_backup) {
            Ok(outcome) => {
                if let Ok(mut cfg) = app.state::<AppState>().config.lock() {
                    cfg.last_revision = outcome.revision;
                    cfg.last_synced_at = Some(Local::now().to_rfc3339());
                    if outcome.spreadsheet_name.is_some() {
                        cfg.spreadsheet_name = outcome.spreadsheet_name.clone();
                    }
                    let _ = save_config(&cfg);
                }
                let updated_state = outcome.bg_state.clone();
                if let Ok(mut bg) = app.state::<AppState>().bg_state.lock() {
                    *bg = outcome.bg_state;
                    let _ = save_bg_state(&bg);
                }
                if show_summary_toast || (outcome.updated && notify_enabled) {
                    if let Some((title, body)) = format_deadline_alert_body(&updated_state) {
                        let _ = send_windows_toast(app, &title, &body);
                    } else if show_summary_toast {
                        let _ = send_windows_toast(
                            app,
                            "QLVB PRO — Đã kiểm tra hạn",
                            "Hiện không có báo cáo nào quá hạn hoặc sắp đến hạn trong 30 ngày tới.",
                        );
                    }
                }
                return;
            }
            Err(err) => {
                if show_summary_toast {
                    let _ = send_windows_toast(app, "QLVB PRO — Không đồng bộ được", &err);
                }
            }
        }
    }

    if show_summary_toast {
        let bg_snapshot = app
            .state::<AppState>()
            .bg_state
            .lock()
            .map(|mut b| {
                recompute_counts_for_today(&mut b, Local::now().date_naive());
                b.clone()
            })
            .unwrap_or_default();
        if let Some((title, body)) = format_deadline_alert_body(&bg_snapshot) {
            let _ = send_windows_toast(app, &title, &body);
        } else {
            let _ = send_windows_toast(
                app,
                "QLVB PRO — Trạng thái bộ nhớ cục bộ",
                "Không có kỳ báo cáo đến hạn trong 30 ngày tới (hoặc chưa cấu hình Google Sheets).",
            );
        }
    }
}

fn check_weekly_monday_backup_due(last_backup_at: Option<&str>) -> bool {
    let now = Local::now();
    let days_since_monday = now.weekday().num_days_from_monday() as i64;
    let monday_date = now.date_naive() - ChronoDuration::days(days_since_monday);
    let Some(monday_10am_naive) =
        NaiveTime::from_hms_opt(10, 0, 0).map(|t| monday_date.and_time(t))
    else {
        return false;
    };
    let Some(last_str) = last_backup_at else {
        return true;
    };
    let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(last_str) else {
        return true;
    };
    parsed.with_timezone(&Local).naive_local() < monday_10am_naive
}

fn spawn_background_scheduler(app: AppHandle) {
    std::thread::spawn(move || {
        let mut last_sync = Instant::now();
        // Initial subtle startup sync check ~12s after launch when running in background
        let mut did_initial_bg_sync = false;

        loop {
            std::thread::sleep(Duration::from_secs(30));

            let cfg_snapshot = {
                let state = app.state::<AppState>();
                state.config.lock().map(|g| g.clone()).unwrap_or_default()
            };

            let interval_secs = (cfg_snapshot.bg_sync_interval_min.max(1) as u64) * 60;
            let should_poll_sheets = cfg_snapshot.bg_sync_enabled
                && is_valid_apps_script_url(&cfg_snapshot.web_app_url)
                && !cfg_snapshot.secret.trim().is_empty()
                && (!did_initial_bg_sync || last_sync.elapsed() >= Duration::from_secs(interval_secs));

            if should_poll_sheets {
                did_initial_bg_sync = true;
                last_sync = Instant::now();
                run_immediate_bg_check(&app, false);
            }

            // Recompute deadline counters across midnight & fire scheduled Windows Toasts
            let now = Local::now();
            let today_date = now.date_naive();
            let today_iso = format_iso(today_date);
            let hour = now.hour();

            let bg_snapshot = {
                let state = app.state::<AppState>();
                let snapshot = if let Ok(mut bg) = state.bg_state.lock() {
                    recompute_counts_for_today(&mut bg, today_date);
                    bg.clone()
                } else {
                    DesktopBgState::default()
                };
                snapshot
            };

            if !cfg_snapshot.notify_enabled {
                continue;
            }

            // 1. Daily 09:00 and 14:00 deadline alerts
            if hour == 9 || hour == 14 {
                let slot_key = format!("{}_{:02}:00", today_iso, hour);
                let already_sent = cfg_snapshot.last_slot_notified.as_deref() == Some(&slot_key);
                if !already_sent {
                    if let Some((title, body)) = format_deadline_alert_body(&bg_snapshot) {
                        if send_windows_toast(&app, &title, &body).is_ok() {
                            if let Ok(mut cfg) = app.state::<AppState>().config.lock() {
                                cfg.last_slot_notified = Some(slot_key);
                                let _ = save_config(&cfg);
                            }
                        }
                    }
                }
            }

            // 2. Weekly Monday 10:00 & 15:00 backup reminder
            if now.weekday() == Weekday::Mon && (hour == 10 || hour == 15) {
                let backup_slot_key = format!("{}_{:02}:00", today_iso, hour);
                let already_sent =
                    cfg_snapshot.last_backup_slot_notified.as_deref() == Some(&backup_slot_key);
                if !already_sent
                    && check_weekly_monday_backup_due(bg_snapshot.last_backup_at.as_deref())
                {
                    if send_windows_toast(
                        &app,
                        "QLVB PRO — Nhắc sao lưu dữ liệu định kỳ",
                        "Hôm nay là Thứ 2! Hãy mở QLVB PRO để sao lưu Excel / Google Drive hoặc kiểm tra đồng bộ.",
                    )
                    .is_ok()
                    {
                        if let Ok(mut cfg) = app.state::<AppState>().config.lock() {
                            cfg.last_backup_slot_notified = Some(backup_slot_key);
                            let _ = save_config(&cfg);
                        }
                    }
                }
            }
        }
    });
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let Some(instance_guard) = win_sys_util::try_acquire_single_instance() else {
        return;
    };
    let wake_raw = instance_guard.wake_event_raw();

    let start_in_background = std::env::args().any(|a| a == "--background");
    let _ = resolve_data_dir();
    let initial_config = load_config();
    let initial_bg_state = load_bg_state();

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_notification::init())
        .manage(AppState {
            config: Mutex::new(initial_config),
            bg_state: Mutex::new(initial_bg_state),
        })
        .manage(TrayMenuState(Mutex::new(None)))
        .invoke_handler(tauri::generate_handler![
            get_desktop_settings,
            update_desktop_settings,
            sync_desktop_bg_state,
            send_desktop_toast,
            hide_to_tray
        ])
        .setup(move |app| {
            win_sys_util::ensure_windows_aumid("com.k02.qlvb.desktop", "QLVB PRO Desktop");
            setup_system_tray(app)?;

            // Listen for secondary launches waking this instance up from tray
            if wake_raw != 0 {
                let wake_app = app.handle().clone();
                std::thread::spawn(move || {
                    while win_sys_util::wait_for_wake_event(wake_raw) {
                        open_or_focus_main_window(&wake_app, false);
                    }
                });
            }

            if !start_in_background {
                open_or_focus_main_window(app.handle(), false);
            }

            // Send a startup/login reminder toast after Explorer taskbar settles
            let startup_app = app.handle().clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(4));
                let (notify_enabled, notify_on_startup) = {
                    let state = startup_app.state::<AppState>();
                    let pair = state
                        .config
                        .lock()
                        .map(|c| (c.notify_enabled, c.notify_on_startup))
                        .unwrap_or((true, true));
                    pair
                };
                if !notify_enabled || !notify_on_startup {
                    return;
                }
                let bg_snapshot = {
                    let state = startup_app.state::<AppState>();
                    let snapshot = if let Ok(mut bg) = state.bg_state.lock() {
                        recompute_counts_for_today(&mut bg, Local::now().date_naive());
                        bg.clone()
                    } else {
                        DesktopBgState::default()
                    };
                    snapshot
                };
                if let Some((title, body)) = format_deadline_alert_body(&bg_snapshot) {
                    let _ = send_windows_toast(&startup_app, &title, &body);
                } else {
                    let body = if start_in_background {
                        "Ứng dụng đã tự khởi động cùng Windows. Hãy mở khay hệ thống để kiểm tra hạn báo cáo hôm nay."
                    } else {
                        "Hãy kiểm tra lịch báo cáo và các văn bản sắp đến hạn hôm nay."
                    };
                    let _ = send_windows_toast(
                        &startup_app,
                        "QLVB PRO — Nhắc kiểm tra lịch báo cáo",
                        body,
                    );
                }
            });

            spawn_background_scheduler(app.handle().clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Lỗi khởi tạo QLVB PRO Desktop");

    // Keep Rust process + System Tray alive after WebView2 is destroyed to save RAM
    app.run(|_app_handle, event| {
        if let tauri::RunEvent::ExitRequested { api, code, .. } = event {
            if !FORCE_EXIT.load(Ordering::SeqCst) && code.is_none() {
                api.prevent_exit();
            }
        }
    });
}
