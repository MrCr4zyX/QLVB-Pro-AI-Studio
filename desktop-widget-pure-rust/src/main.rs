#![windows_subsystem = "windows"]

mod desktop_pin;
mod lunar;
mod model;
mod reminders;
mod render;
mod settings_win;
mod sync;
mod wallpaper;

use chrono::Datelike;
use desktop_pin::{
    apply_window_backdrop, install_desktop_event_hook, is_user_hidden, keep_alive_on_desktop,
    pin_to_desktop, set_user_hidden, should_preserve_zorder, sync_desktop_zorder,
    try_acquire_single_instance, uninstall_desktop_event_hook, WM_APP_DESKTOP_SYNC,
};
use model::{build_enriched_reports, today_iso, today_local_date, EnrichedReport, ReportTag};
use reminders::{collect_due_notifications, load_reminders, save_reminders, ReminderItem};
use render::{render_widget, BottomPanel, GdiPlusGuard, HitAction, HitRegion, ListMode, RenderInput};
use serde_json::Value;
use settings_win::{
    notify_reminders_updated, open_settings_dialog, open_settings_dialog_tab, set_settings_status,
    take_pending_interval, take_pending_main_app_target, take_pending_sync_creds,
    take_pending_visual_patch, WM_APP_SETTINGS_INTERVAL, WM_APP_SETTINGS_OPEN_APP,
    WM_APP_SETTINGS_REMINDERS, WM_APP_SETTINGS_RESET_POS, WM_APP_SETTINGS_SYNC,
    WM_APP_SETTINGS_VISUAL,
};
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::sync::{Mutex, OnceLock};
use std::thread;
use sync::{load_cached_data, load_config, pull_from_google_sheet, save_config, SyncPullResponse, WidgetConfig};
use wallpaper::WallpaperBlurCache;
use windows_sys::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection, DeleteDC, DeleteObject, EndPaint,
    GetDC, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, ReleaseDC, SelectObject, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, MONITORINFO, MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
    SRCCOPY,
};
use windows_sys::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    GetDpiForSystem, GetDpiForWindow, SetProcessDpiAwarenessContext,
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
};
use windows_sys::Win32::UI::Shell::{
    ShellExecuteW, Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
    GetCursorPos, GetMessageW, GetWindowRect, KillTimer, LoadCursorW, LoadIconW, PostMessageW,
    PostQuitMessage, RegisterClassW, SetForegroundWindow, SetTimer, SetWindowPos, ShowWindow,
    TrackPopupMenu, TranslateMessage, UpdateLayeredWindow, HWND_BOTTOM, IDC_ARROW, IDI_APPLICATION,
    MF_SEPARATOR, MF_STRING, MSG, SC_MINIMIZE, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE,
    SW_SHOWNOACTIVATE, TPM_BOTTOMALIGN, TPM_LEFTALIGN, TPM_RIGHTBUTTON, ULW_ALPHA, WINDOWPOS,
    WM_APP, WM_COMMAND, WM_DESTROY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_PAINT, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_SHOWWINDOW, WM_SYSCOMMAND,
    WM_TIMER, WM_WINDOWPOSCHANGING, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_POPUP,
    WS_VISIBLE,
};

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_DPICHANGED: u32 = 0x02E0;

const DEFAULT_LOGICAL_W: f32 = 352.0; // balanced width matching Tauri widget proportions for crisp bold text
const CALENDAR_LOGICAL_H: f32 = 292.0; // compact calendar face at top
const PANEL_EXTRA_LOGICAL_H: f32 = 152.0; // docked report list panel directly below calendar
const DETAIL_EXTRA_LOGICAL_H: f32 = 190.0; // full-widget document detail overlay height matching Tauri

const WM_APP_TRAY: u32 = WM_APP + 1;
const WM_APP_SYNC_DONE: u32 = WM_APP + 2;

const TIMER_WATCHDOG: usize = 1;
const TIMER_AUTO_SYNC: usize = 2;
const TIMER_STARTUP_NOTIFY: usize = 3;
const TIMER_AUTO_COLLAPSE: usize = 4;
const TIMER_WIN_D_RETRY: usize = 5;

const TRAY_CMD_SHOW: usize = 1001;
const TRAY_CMD_SYNC: usize = 1002;
const TRAY_CMD_LOCK: usize = 1003;
const TRAY_CMD_RESET_POS: usize = 1004;
const TRAY_CMD_SETTINGS: usize = 1005;
const TRAY_CMD_HIDE: usize = 1006;
const TRAY_CMD_QUIT: usize = 1007;
const TRAY_CMD_OPEN_APP: usize = 1008;
const TRAY_CMD_REMINDERS: usize = 1009;

fn calendar_logical_h(cfg: &WidgetConfig) -> f32 {
    let mut h = CALENDAR_LOGICAL_H;
    if cfg.show_lunar {
        // Extra cell breathing room (top-aligned numerals + >=1mm gap above deadline bar)
        // plus the expanded 2-line lunar summary bar below the calendar card.
        h += 112.0;
    }
    let extra_font = (cfg.day_font_size.clamp(10, 18) as f32 - 13.0).max(0.0);
    h + extra_font * 5.0
}

fn effective_scale(dpi_scale: f32, zoom_pct: u32) -> f32 {
    dpi_scale * (zoom_pct.clamp(85, 130) as f32 / 100.0)
}

fn launch_main_app(hwnd: HWND, target: &str) -> Result<(), String> {
    let trimmed = target.trim().trim_matches('"');
    if trimmed.is_empty() {
        return Err("Chưa cấu hình đường dẫn hoặc link QLVB PRO. Hãy mở Cài đặt → Liên kết app chính.".to_string());
    }
    let lower = trimmed.to_lowercase();
    let is_url = lower.starts_with("http://") || lower.starts_with("https://");
    if !is_url && !std::path::Path::new(trimmed).exists() {
        return Err(format!("Không tìm thấy tệp ứng dụng: {}", trimmed));
    }
    let op = to_wide_z("open");
    let target_w = to_wide_z(trimmed);
    let res = unsafe {
        ShellExecuteW(hwnd, op.as_ptr(), target_w.as_ptr(), null(), null(), 1)
    };
    if (res as isize) <= 32 {
        return Err("Không thể mở ứng dụng chính. Hãy kiểm tra đường dẫn hoặc URL.".to_string());
    }
    Ok(())
}

const VK_ESCAPE: usize = 0x1B;

static PENDING_SYNC_RESULT: OnceLock<Mutex<Option<(String, String, Result<SyncPullResponse, String>)>>> =
    OnceLock::new();

fn sync_slot() -> &'static Mutex<Option<(String, String, Result<SyncPullResponse, String>)>> {
    PENDING_SYNC_RESULT.get_or_init(|| Mutex::new(None))
}

fn to_wide_z(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn copy_wide_fixed(dst: &mut [u16], text: &str) {
    let utf16: Vec<u16> = text.encode_utf16().collect();
    let n = utf16.len().min(dst.len().saturating_sub(1));
    dst.fill(0);
    dst[..n].copy_from_slice(&utf16[..n]);
}

struct WidgetApp {
    hwnd: HWND,
    hinst: HINSTANCE,
    dpi_scale: f32,
    scale: f32,
    calendar_height: f32,
    width: u32,
    height: u32,
    win_x: i32,
    win_y: i32,
    base_win_y: i32,
    config: WidgetConfig,
    raw_sheet_data: Option<Value>,
    reports: Vec<EnrichedReport>,
    reminders: Vec<ReminderItem>,
    list_indices: Vec<usize>,
    selected_report_idx: Option<usize>,
    current_year: i32,
    current_month: u32,
    selected_date_iso: String,
    bottom_panel: BottomPanel,
    list_mode: ListMode,
    scroll_y: f32,
    max_scroll: f32,
    summary_scroll_y: f32,
    summary_max_scroll: f32,
    summary_rect: Option<(f32, f32, f32, f32)>,
    hover_summary: bool,
    syncing: bool,
    status_banner: String,
    status_is_error: bool,
    hover_action: Option<HitAction>,
    tracking_leave: bool,
    dragging: bool,
    drag_start_cursor: POINT,
    drag_start_win: POINT,
    hits: Vec<HitRegion>,
    canvas_bgra: Vec<u8>,
    wp_cache: WallpaperBlurCache,
    last_day_iso: String,
    last_notified_sig: String,
    tray_added: bool,
}

thread_local! {
    static APP: RefCell<Option<WidgetApp>> = const { RefCell::new(None) };
}

impl WidgetApp {
    fn new(
        hwnd: HWND,
        hinst: HINSTANCE,
        config: WidgetConfig,
        dpi_scale: f32,
        x: i32,
        y: i32,
        w: u32,
        h: u32,
    ) -> Self {
        let today = today_local_date();
        let mut raw_sheet_data = None;
        let mut reports = Vec::new();
        let mut cfg = config;
        if let Some(cache) = load_cached_data() {
            reports = build_enriched_reports(&cache.data);
            raw_sheet_data = Some(cache.data);
            if cfg.last_synced_at.is_none() {
                cfg.last_synced_at = Some(cache.fetched_at);
            }
            if cfg.spreadsheet_name.is_none() {
                cfg.spreadsheet_name = cache.spreadsheet_name;
            }
        }
        let eff_scale = effective_scale(dpi_scale, cfg.zoom_pct);
        let cal_h = (calendar_logical_h(&cfg) * eff_scale).round();

        Self {
            hwnd,
            hinst,
            dpi_scale,
            scale: eff_scale,
            calendar_height: cal_h,
            width: w,
            height: h,
            win_x: x,
            win_y: y,
            base_win_y: y,
            config: cfg,
            raw_sheet_data,
            reports,
            reminders: load_reminders(),
            list_indices: Vec::new(),
            selected_report_idx: None,
            current_year: today.year(),
            current_month: today.month(),
            selected_date_iso: today_iso(),
            bottom_panel: BottomPanel::Closed,
            list_mode: ListMode::Day,
            scroll_y: 0.0,
            max_scroll: 0.0,
            summary_scroll_y: 0.0,
            summary_max_scroll: 0.0,
            summary_rect: None,
            hover_summary: false,
            syncing: false,
            status_banner: String::new(),
            status_is_error: false,
            hover_action: None,
            tracking_leave: false,
            dragging: false,
            drag_start_cursor: POINT { x: 0, y: 0 },
            drag_start_win: POINT { x: 0, y: 0 },
            hits: Vec::new(),
            canvas_bgra: vec![0u8; (w * h * 4) as usize],
            wp_cache: WallpaperBlurCache::default(),
            last_day_iso: today_iso(),
            last_notified_sig: String::new(),
            tray_added: false,
        }
    }

    fn apply_effective_scale(&mut self) {
        let next_scale = effective_scale(self.dpi_scale, self.config.zoom_pct);
        let next_w = (DEFAULT_LOGICAL_W * next_scale).round() as u32;
        let next_cal_h = (calendar_logical_h(&self.config) * next_scale).round();
        let size_changed = next_w != self.width
            || (next_cal_h - self.calendar_height).abs() > 0.5
            || (next_scale - self.scale).abs() > 0.001;
        self.scale = next_scale;
        self.calendar_height = next_cal_h;
        if size_changed {
            // Keep right edge pinned neatly when zooming from top-right widget position
            let right_edge = self.win_x + self.width as i32;
            self.width = next_w;
            self.win_x = right_edge - self.width as i32;
            unsafe {
                let hmon = MonitorFromPoint(
                    POINT { x: self.win_x + 40, y: self.base_win_y + 40 },
                    MONITOR_DEFAULTTONEAREST,
                );
                let mut info: MONITORINFO = std::mem::zeroed();
                info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                if GetMonitorInfoW(hmon, &mut info) != 0 {
                    if self.win_x < info.rcWork.left + 4 {
                        self.win_x = info.rcWork.left + 4;
                    }
                    if self.win_x + self.width as i32 > info.rcWork.right - 4 {
                        self.win_x = info.rcWork.right - self.width as i32 - 4;
                    }
                }
            }
            self.height = 0; // force SetWindowPos width+height update
            self.sync_window_height();
            self.wp_cache.invalidate_region();
        }
    }

    fn rebuild_list_indices(&mut self) {
        let prefix = format!("{:04}-{:02}", self.current_year, self.current_month);
        self.list_indices = self
            .reports
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                if r.precision != "day" {
                    return false;
                }
                match self.list_mode {
                    ListMode::Overdue => r.completed_date.is_none() && r.tag == ReportTag::Overdue,
                    ListMode::Urgent => r.completed_date.is_none() && r.tag == ReportTag::Urgent,
                    ListMode::Month => r.completed_date.is_none() && r.due_date.starts_with(&prefix),
                    ListMode::Day => r.due_date == self.selected_date_iso,
                }
            })
            .map(|(i, _)| i)
            .collect();
    }

    fn render_and_present(&mut self, paint_hdc: Option<windows_sys::Win32::Graphics::Gdi::HDC>) {
        let total = (self.width * self.height * 4) as usize;
        if self.canvas_bgra.len() != total {
            self.canvas_bgra.resize(total, 0);
        }

        let is_wp = self.config.blur_mode == "wallpaper";
        if is_wp {
            let corner_px = 12.0 * self.scale;
            let blurred = self.wp_cache.render_blurred_bgra(
                self.win_x,
                self.win_y,
                self.width,
                self.height,
                self.config.blur_radius,
                corner_px,
                &self.config.theme,
            );
            self.canvas_bgra.copy_from_slice(blurred);
        } else {
            self.canvas_bgra.fill(0);
        }

        let input = RenderInput {
            width: self.width,
            height: self.height,
            calendar_height: self.calendar_height,
            scale: self.scale,
            config: &self.config,
            reports: &self.reports,
            reminders: &self.reminders,
            list_indices: &self.list_indices,
            selected_report_idx: self.selected_report_idx,
            current_year: self.current_year,
            current_month: self.current_month,
            selected_date_iso: &self.selected_date_iso,
            bottom_panel: self.bottom_panel,
            list_mode: self.list_mode,
            scroll_y: self.scroll_y,
            summary_scroll_y: self.summary_scroll_y,
            hover_summary: self.hover_summary,
            syncing: self.syncing,
            status_banner: &self.status_banner,
            status_is_error: self.status_is_error,
            hover_action: self.hover_action.as_ref(),
        };

        let result = render_widget(&mut self.canvas_bgra, &input);
        self.hits = result.hits;
        self.max_scroll = result.max_scroll;
        self.scroll_y = self.scroll_y.clamp(0.0, self.max_scroll);
        self.summary_rect = result.summary_rect;
        self.summary_max_scroll = result.summary_max_scroll;
        self.summary_scroll_y = self.summary_scroll_y.clamp(0.0, self.summary_max_scroll);

        unsafe {
            let screen_dc = GetDC(null_mut());
            let mem_dc = CreateCompatibleDC(screen_dc);

            let bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: self.width as i32,
                    biHeight: -(self.height as i32), // top-down
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [std::mem::zeroed()],
            };

            let mut dib_bits: *mut std::ffi::c_void = null_mut();
            let hbmp = CreateDIBSection(screen_dc, &bmi, DIB_RGB_COLORS, &mut dib_bits, null_mut(), 0);
            if !hbmp.is_null() && !dib_bits.is_null() {
                std::ptr::copy_nonoverlapping(
                    self.canvas_bgra.as_ptr(),
                    dib_bits as *mut u8,
                    total,
                );
                let old_obj = SelectObject(mem_dc, hbmp as _);

                if is_wp {
                    let pt_dst = POINT {
                        x: self.win_x,
                        y: self.win_y,
                    };
                    let size = SIZE {
                        cx: self.width as i32,
                        cy: self.height as i32,
                    };
                    let pt_src = POINT { x: 0, y: 0 };
                    let blend = BLENDFUNCTION {
                        BlendOp: AC_SRC_OVER as u8,
                        BlendFlags: 0,
                        SourceConstantAlpha: 255,
                        AlphaFormat: AC_SRC_ALPHA as u8,
                    };
                    UpdateLayeredWindow(
                        self.hwnd,
                        screen_dc,
                        &pt_dst,
                        &size,
                        mem_dc,
                        &pt_src,
                        0 as COLORREF,
                        &blend,
                        ULW_ALPHA,
                    );
                } else if let Some(hdc) = paint_hdc {
                    BitBlt(
                        hdc,
                        0,
                        0,
                        self.width as i32,
                        self.height as i32,
                        mem_dc,
                        0,
                        0,
                        SRCCOPY,
                    );
                } else {
                    let win_dc = GetDC(self.hwnd);
                    BitBlt(
                        win_dc,
                        0,
                        0,
                        self.width as i32,
                        self.height as i32,
                        mem_dc,
                        0,
                        0,
                        SRCCOPY,
                    );
                    ReleaseDC(self.hwnd, win_dc);
                }

                SelectObject(mem_dc, old_obj);
                DeleteObject(hbmp as _);
            }

            DeleteDC(mem_dc);
            ReleaseDC(null_mut(), screen_dc);
        }
    }

    fn request_redraw(&mut self) {
        if self.config.blur_mode == "wallpaper" {
            self.render_and_present(None);
        } else {
            unsafe {
                InvalidateRect(self.hwnd, null(), 0);
            }
        }
    }

    fn start_sync(&mut self, override_url: Option<String>, override_secret: Option<String>) {
        if self.syncing {
            return;
        }
        let url = override_url
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| self.config.web_app_url.clone());
        let secret = override_secret
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| self.config.secret.clone());

        if url.trim().is_empty() || secret.trim().is_empty() {
            open_settings_dialog(self.hwnd, &self.config);
            return;
        }

        self.syncing = true;
        self.status_banner.clear();
        self.status_is_error = false;
        self.request_redraw();

        let hwnd_raw = self.hwnd as isize;
        thread::spawn(move || {
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                pull_from_google_sheet(&url, &secret)
            }))
            .unwrap_or_else(|_| {
                Err("Lỗi nội bộ khi kết nối đồng bộ. Vui lòng kiểm tra mã cài nhanh.".to_string())
            });
            if let Ok(mut guard) = sync_slot().lock() {
                *guard = Some((url, secret, res));
            }
            unsafe {
                PostMessageW(hwnd_raw as HWND, WM_APP_SYNC_DONE, 0, 0);
            }
        });
    }

    fn maybe_send_tray_alert(&mut self) {
        if !self.config.notify_enabled || !self.tray_added {
            return;
        }
        let overdue: Vec<&EnrichedReport> = self
            .reports
            .iter()
            .filter(|r| r.precision == "day" && r.completed_date.is_none() && r.tag == ReportTag::Overdue)
            .collect();
        let urgent: Vec<&EnrichedReport> = self
            .reports
            .iter()
            .filter(|r| r.precision == "day" && r.completed_date.is_none() && r.tag == ReportTag::Urgent)
            .collect();
        if overdue.is_empty() && urgent.is_empty() {
            return;
        }
        let sig = format!(
            "{}|o:{}|u:{}",
            today_iso(),
            overdue.iter().map(|r| r.id.as_str()).collect::<Vec<_>>().join(","),
            urgent.iter().map(|r| r.id.as_str()).collect::<Vec<_>>().join(",")
        );
        if sig == self.last_notified_sig {
            return;
        }
        self.last_notified_sig = sig;

        let mut parts = Vec::new();
        if !overdue.is_empty() {
            parts.push(format!("{} quá hạn", overdue.len()));
        }
        if !urgent.is_empty() {
            parts.push(format!("{} sắp đến hạn ≤ 7 ngày", urgent.len()));
        }
        let first = overdue.first().or_else(|| urgent.first()).unwrap();
        let body = format!("{}. Ưu tiên: {} ({}).", parts.join(", "), first.doc_code, first.count_label);
        self.show_balloon("QLVB PRO — Cảnh báo hạn báo cáo", &body);
    }

    fn send_startup_reminder(&mut self) {
        if !self.config.notify_enabled || !self.tray_added {
            return;
        }
        let has_urgent_or_overdue = self.reports.iter().any(|r| {
            r.precision == "day"
                && r.completed_date.is_none()
                && (r.tag == ReportTag::Overdue || r.tag == ReportTag::Urgent)
        });
        if has_urgent_or_overdue {
            self.maybe_send_tray_alert();
        } else {
            self.show_balloon(
                "QLVB Calendar — Nhắc kiểm tra lịch",
                "Đã khởi động. Hãy mở lịch để kiểm tra hạn báo cáo hôm nay.",
            );
        }
    }

    fn show_balloon(&self, title: &str, body: &str) {
        unsafe {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.hwnd;
            nid.uID = 1;
            nid.uFlags = NIF_INFO;
            nid.dwInfoFlags = NIIF_INFO;
            copy_wide_fixed(&mut nid.szInfoTitle, title);
            copy_wide_fixed(&mut nid.szInfo, body);
            Shell_NotifyIconW(NIM_MODIFY, &nid);
        }
    }

    fn add_tray_icon(&mut self) {
        unsafe {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.hwnd;
            nid.uID = 1;
            nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
            nid.uCallbackMessage = WM_APP_TRAY;
            let hicon = LoadIconW(self.hinst, 1 as *const u16);
            nid.hIcon = if hicon.is_null() {
                LoadIconW(null_mut(), IDI_APPLICATION)
            } else {
                hicon
            };
            copy_wide_fixed(&mut nid.szTip, "QLVB Calendar — Lịch Báo Cáo Desktop (Thuần Rust)");
            if Shell_NotifyIconW(NIM_ADD, &nid) != 0 {
                self.tray_added = true;
            }
        }
    }

    fn remove_tray_icon(&mut self) {
        if !self.tray_added {
            return;
        }
        unsafe {
            let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
            nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            nid.hWnd = self.hwnd;
            nid.uID = 1;
            Shell_NotifyIconW(NIM_DELETE, &nid);
        }
        self.tray_added = false;
    }

    fn sync_window_height(&mut self) {
        let target_h = match self.bottom_panel {
            BottomPanel::Closed => self.calendar_height.round() as u32,
            BottomPanel::List => {
                (self.calendar_height + PANEL_EXTRA_LOGICAL_H * self.scale).round() as u32
            }
            BottomPanel::Detail => {
                (self.calendar_height + DETAIL_EXTRA_LOGICAL_H * self.scale).round() as u32
            }
        };

        let mut target_y = self.base_win_y;
        if self.bottom_panel != BottomPanel::Closed {
            unsafe {
                let hmon = MonitorFromPoint(
                    POINT {
                        x: self.win_x + 40,
                        y: self.base_win_y + 40,
                    },
                    MONITOR_DEFAULTTONEAREST,
                );
                let mut info: MONITORINFO = std::mem::zeroed();
                info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
                if GetMonitorInfoW(hmon, &mut info) != 0 {
                    let max_bottom = info.rcWork.bottom - 8;
                    if target_y + target_h as i32 > max_bottom {
                        target_y = (max_bottom - target_h as i32).max(info.rcWork.top + 8);
                    }
                }
            }
        }

        if target_h != self.height || target_y != self.win_y {
            self.height = target_h;
            self.win_y = target_y;
            let total = (self.width * self.height * 4) as usize;
            self.canvas_bgra.resize(total, 0);
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    null_mut(),
                    self.win_x,
                    self.win_y,
                    self.width as i32,
                    self.height as i32,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            self.wp_cache.invalidate_region();
        }
    }

    fn reset_position_top_right(&mut self) {
        let (x, y) = default_top_right_position(self.width, self.height);
        self.win_x = x;
        self.win_y = y;
        self.base_win_y = y;
        self.config.window_x = Some(x);
        self.config.window_y = Some(y);
        let _ = save_config(&self.config);
        unsafe {
            SetWindowPos(self.hwnd, null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
        self.wp_cache.invalidate_region();
        self.request_redraw();
    }

    fn reset_auto_sync_timer(&self) {
        let mins = self.config.sync_interval_min.clamp(1, 1440);
        unsafe {
            SetTimer(self.hwnd, TIMER_AUTO_SYNC, mins * 60 * 1000, None);
        }
    }

    fn reset_auto_collapse_timer(&self) {
        if self.bottom_panel == BottomPanel::Closed {
            return;
        }
        let secs = match self.config.auto_collapse_sec {
            0 | 15 | 30 | 45 | 60 => self.config.auto_collapse_sec,
            _ => 45,
        };
        if secs == 0 {
            self.stop_auto_collapse_timer();
        } else {
            unsafe {
                SetTimer(self.hwnd, TIMER_AUTO_COLLAPSE, secs * 1000, None);
            }
        }
    }

    fn stop_auto_collapse_timer(&self) {
        unsafe {
            KillTimer(self.hwnd, TIMER_AUTO_COLLAPSE);
        }
    }

    fn collapse_bottom_panel(&mut self) {
        if self.bottom_panel == BottomPanel::Closed {
            return;
        }
        self.stop_auto_collapse_timer();
        self.bottom_panel = BottomPanel::Closed;
        self.scroll_y = 0.0;
        self.summary_scroll_y = 0.0;
        self.hover_summary = false;
        self.sync_window_height();
        self.request_redraw();
    }

    fn handle_click_action(&mut self, action: HitAction) -> Option<(WidgetConfig, u8, Option<String>)> {
        match action {
            HitAction::Sync => {
                if self.config.web_app_url.trim().is_empty() || self.config.secret.trim().is_empty() {
                    return Some((self.config.clone(), 0, None));
                }
                self.start_sync(None, None);
            }
            HitAction::ToggleLock => {
                self.config.locked = !self.config.locked;
                let _ = save_config(&self.config);
                self.request_redraw();
            }
            HitAction::OpenSettings => {
                return Some((self.config.clone(), 0, None));
            }
            HitAction::FilterOverdue => {
                self.list_mode = ListMode::Overdue;
                self.scroll_y = 0.0;
                self.rebuild_list_indices();
                self.bottom_panel = BottomPanel::List;
                self.sync_window_height();
                self.reset_auto_collapse_timer();
                self.request_redraw();
            }
            HitAction::FilterUrgent => {
                self.list_mode = ListMode::Urgent;
                self.scroll_y = 0.0;
                self.rebuild_list_indices();
                self.bottom_panel = BottomPanel::List;
                self.sync_window_height();
                self.reset_auto_collapse_timer();
                self.request_redraw();
            }
            HitAction::FilterMonth => {
                self.list_mode = ListMode::Month;
                self.scroll_y = 0.0;
                self.rebuild_list_indices();
                self.bottom_panel = BottomPanel::List;
                self.sync_window_height();
                self.reset_auto_collapse_timer();
                self.request_redraw();
            }
            HitAction::PrevMonth => {
                if self.current_month == 1 {
                    self.current_month = 12;
                    self.current_year -= 1;
                } else {
                    self.current_month -= 1;
                }
                if self.bottom_panel == BottomPanel::List && self.list_mode == ListMode::Month {
                    self.rebuild_list_indices();
                }
                self.reset_auto_collapse_timer();
                self.request_redraw();
            }
            HitAction::NextMonth => {
                if self.current_month == 12 {
                    self.current_month = 1;
                    self.current_year += 1;
                } else {
                    self.current_month += 1;
                }
                if self.bottom_panel == BottomPanel::List && self.list_mode == ListMode::Month {
                    self.rebuild_list_indices();
                }
                self.reset_auto_collapse_timer();
                self.request_redraw();
            }
            HitAction::Today => {
                let d = today_local_date();
                self.current_year = d.year();
                self.current_month = d.month();
                self.selected_date_iso = today_iso();
                if self.bottom_panel == BottomPanel::List && self.list_mode == ListMode::Day {
                    self.scroll_y = 0.0;
                    self.rebuild_list_indices();
                }
                self.reset_auto_collapse_timer();
                self.request_redraw();
            }
            HitAction::SelectDay(iso) => {
                let parts: Vec<&str> = iso.split('-').collect();
                if parts.len() == 3 {
                    if let (Ok(y), Ok(m)) = (parts[0].parse::<i32>(), parts[1].parse::<u32>()) {
                        self.current_year = y;
                        self.current_month = m;
                    }
                }
                self.selected_date_iso = iso;
                self.list_mode = ListMode::Day;
                self.scroll_y = 0.0;
                self.rebuild_list_indices();
                self.bottom_panel = BottomPanel::List;
                self.sync_window_height();
                self.reset_auto_collapse_timer();
                self.request_redraw();
            }
            HitAction::ClosePanel => {
                self.collapse_bottom_panel();
            }
            HitAction::BackToList => {
                self.bottom_panel = BottomPanel::List;
                self.scroll_y = 0.0;
                self.summary_scroll_y = 0.0;
                self.hover_summary = false;
                self.sync_window_height();
                self.reset_auto_collapse_timer();
                self.request_redraw();
            }
            HitAction::OpenMainApp => {
                let target = self.config.main_app_target.clone();
                if target.trim().is_empty() {
                    self.status_banner = "Chưa đặt link/file QLVB PRO trong Cài đặt.".to_string();
                    self.status_is_error = true;
                    return Some((self.config.clone(), 0, None));
                }
                if let Err(err) = launch_main_app(self.hwnd, &target) {
                    self.status_banner = err;
                    self.status_is_error = true;
                    self.request_redraw();
                    return Some((self.config.clone(), 0, None));
                }
            }
            HitAction::SelectReport(idx) => {
                self.selected_report_idx = Some(idx);
                self.scroll_y = 0.0;
                self.summary_scroll_y = 0.0;
                self.hover_summary = false;
                self.bottom_panel = BottomPanel::Detail;
                self.sync_window_height();
                self.reset_auto_collapse_timer();
                self.request_redraw();
            }
            HitAction::AddReminderForDay(iso) => {
                self.reset_auto_collapse_timer();
                return Some((self.config.clone(), 1, Some(iso)));
            }
            HitAction::ToggleReminderDone(rid, iso) => {
                if let Some(item) = self.reminders.iter_mut().find(|r| r.id == rid) {
                    item.toggle_done_on(&iso);
                    let _ = save_reminders(&self.reminders);
                    notify_reminders_updated();
                    self.reset_auto_collapse_timer();
                    self.request_redraw();
                }
            }
            HitAction::DragHeader => {}
        }
        None
    }

}

fn show_context_menu(hwnd: HWND, locked: bool) {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let add = |id: usize, txt: &str| {
            let w = to_wide_z(txt);
            AppendMenuW(menu, MF_STRING, id, w.as_ptr());
        };
        add(TRAY_CMD_OPEN_APP, "Mở app chính QLVB PRO");
        add(TRAY_CMD_SHOW, "Hiện lịch trên Desktop");
        add(TRAY_CMD_SYNC, "Đồng bộ Google Sheets ngay");
        add(
            TRAY_CMD_LOCK,
            if locked {
                "Mở khóa kéo thả vị trí"
            } else {
                "Khóa vị trí trên Desktop"
            },
        );
        add(TRAY_CMD_RESET_POS, "Về góc phải màn hình");
        add(TRAY_CMD_REMINDERS, "Nhắc việc cá nhân...");
        add(TRAY_CMD_SETTINGS, "Cài đặt đồng bộ && kính mờ...");
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        add(TRAY_CMD_HIDE, "Tạm ẩn xuống khay");
        add(TRAY_CMD_QUIT, "Thoát QLVB Calendar");

        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        SetForegroundWindow(hwnd);
        TrackPopupMenu(
            menu,
            TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            hwnd,
            null(),
        );
        DestroyMenu(menu);
    }
}

fn default_top_right_position(w: u32, _h: u32) -> (i32, i32) {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut info) != 0 {
            let rc = info.rcWork;
            let margin = 22;
            let x = rc.right - w as i32 - margin;
            let y = rc.top + margin;
            return (x.max(rc.left), y.max(rc.top));
        }
    }
    (1200, 32)
}

fn is_on_any_monitor(x: i32, y: i32) -> bool {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: x + 40, y: y + 40 }, MONITOR_DEFAULTTONEAREST);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut info) != 0 {
            let rc = info.rcMonitor;
            return x >= rc.left - 60 && x <= rc.right - 80 && y >= rc.top - 40 && y <= rc.bottom - 80;
        }
    }
    true
}

unsafe extern "system" fn main_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_WINDOWPOSCHANGING if lparam != 0 => {
            let wp = lparam as *mut WINDOWPOS;
            if !wp.is_null() && ((*wp).flags & SWP_NOZORDER) == 0 && !should_preserve_zorder() {
                (*wp).hwndInsertAfter = HWND_BOTTOM;
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_SYSCOMMAND if (wparam & 0xFFF0) == (SC_MINIMIZE as usize) => 0,
        WM_SHOWWINDOW if wparam == 0 && !is_user_hidden() => 0,
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(ref mut app) = *guard {
                        if app.config.blur_mode != "wallpaper" {
                            app.render_and_present(Some(hdc));
                        }
                    }
                }
            });
            EndPaint(hwnd, &ps);
            0
        }
        WM_MOUSEMOVE => {
            let mx = (lparam & 0xFFFF) as i16 as i32;
            let my = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(ref mut app) = *guard {
                        if app.dragging {
                            let mut cur = POINT { x: 0, y: 0 };
                            GetCursorPos(&mut cur);
                            let nx = app.drag_start_win.x + (cur.x - app.drag_start_cursor.x);
                            let ny = app.drag_start_win.y + (cur.y - app.drag_start_cursor.y);
                            if nx != app.win_x || ny != app.win_y {
                                app.win_x = nx;
                                app.win_y = ny;
                                app.base_win_y = ny;
                                SetWindowPos(hwnd, null_mut(), nx, ny, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
                                if app.config.blur_mode == "wallpaper" {
                                    app.render_and_present(None);
                                }
                            }
                            return;
                        }

                        if !app.tracking_leave {
                            let mut tme = TRACKMOUSEEVENT {
                                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                                dwFlags: TME_LEAVE,
                                hwndTrack: hwnd,
                                dwHoverTime: 0,
                            };
                            TrackMouseEvent(&mut tme);
                            app.tracking_leave = true;
                        }

                        let next_hover = app
                            .hits
                            .iter()
                            .rev()
                            .find(|r| r.contains(mx, my))
                            .map(|r| r.action.clone());
                        let next_hover_sum = app.bottom_panel == BottomPanel::Detail
                            && app.summary_max_scroll > 0.0
                            && app.summary_rect.map_or(false, |(sx, sy, sw, sh)| {
                                let fx = mx as f32;
                                let fy = my as f32;
                                fx >= sx && fx <= sx + sw && fy >= sy && fy <= sy + sh
                            });
                        if app.bottom_panel != BottomPanel::Closed {
                            app.reset_auto_collapse_timer();
                        }
                        if next_hover != app.hover_action || next_hover_sum != app.hover_summary {
                            app.hover_action = next_hover;
                            app.hover_summary = next_hover_sum;
                            app.request_redraw();
                        }
                    }
                }
            });
            0
        }
        WM_MOUSELEAVE => {
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(ref mut app) = *guard {
                        app.tracking_leave = false;
                        let changed_act = app.hover_action.take().is_some();
                        let changed_sum = app.hover_summary;
                        app.hover_summary = false;
                        if changed_act || changed_sum {
                            app.request_redraw();
                        }
                    }
                }
            });
            0
        }
        WM_LBUTTONDOWN => {
            let mx = (lparam & 0xFFFF) as i16 as i32;
            let my = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let open_cfg = APP.with(|cell| {
                let Ok(mut guard) = cell.try_borrow_mut() else {
                    return None;
                };
                let app = guard.as_mut()?;
                let hit = app
                    .hits
                    .iter()
                    .rev()
                    .find(|r| r.contains(mx, my))
                    .map(|r| r.action.clone());
                if let Some(action) = hit {
                    if action == HitAction::DragHeader {
                        if !app.config.locked {
                            let mut cur = POINT { x: 0, y: 0 };
                            GetCursorPos(&mut cur);
                            let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                            GetWindowRect(hwnd, &mut rc);
                            app.dragging = true;
                            app.drag_start_cursor = cur;
                            app.drag_start_win = POINT { x: rc.left, y: rc.top };
                            SetCapture(hwnd);
                        }
                    } else {
                        return app.handle_click_action(action);
                    }
                }
                None
            });
            if let Some((cfg, tab, prefill)) = open_cfg {
                if tab == 0 && prefill.is_none() {
                    open_settings_dialog(hwnd, &cfg);
                } else {
                    open_settings_dialog_tab(hwnd, &cfg, tab, prefill.as_deref());
                }
            }
            0
        }
        WM_LBUTTONUP => {
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(ref mut app) = *guard {
                        if app.dragging {
                            app.dragging = false;
                            app.base_win_y = app.win_y;
                            ReleaseCapture();
                            app.config.window_x = Some(app.win_x);
                            app.config.window_y = Some(app.win_y);
                            let _ = save_config(&app.config);
                        }
                    }
                }
            });
            0
        }
        WM_RBUTTONUP => {
            let locked = APP.with(|cell| {
                cell.try_borrow()
                    .ok()
                    .and_then(|g| g.as_ref().map(|a| a.config.locked))
            });
            if let Some(is_locked) = locked {
                show_context_menu(hwnd, is_locked);
            }
            0
        }
        WM_MOUSEWHEEL => {
            let delta = ((wparam >> 16) & 0xFFFF) as i16 as f32;
            let sx = (lparam & 0xFFFF) as i16 as i32;
            let sy = ((lparam >> 16) & 0xFFFF) as i16 as i32;
            let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            GetWindowRect(hwnd, &mut rc);
            let lx = (sx - rc.left) as f32;
            let ly = (sy - rc.top) as f32;
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(ref mut app) = *guard {
                        if app.bottom_panel != BottomPanel::Closed {
                            app.reset_auto_collapse_timer();
                        }
                        if app.bottom_panel == BottomPanel::Detail && app.summary_max_scroll > 0.0 {
                            let over_summary = app.summary_rect.map_or(false, |(rx, ry, rw, rh)| {
                                lx >= rx && lx <= rx + rw && ly >= ry && ly <= ry + rh
                            });
                            if over_summary {
                                let can_scroll_down = delta < 0.0 && app.summary_scroll_y < app.summary_max_scroll - 0.5;
                                let can_scroll_up = delta > 0.0 && app.summary_scroll_y > 0.5;
                                if can_scroll_down || can_scroll_up {
                                    app.summary_scroll_y = (app.summary_scroll_y - delta * 0.35 * app.scale)
                                        .clamp(0.0, app.summary_max_scroll);
                                    app.request_redraw();
                                    return;
                                }
                            }
                        }
                        if app.bottom_panel != BottomPanel::Closed && app.max_scroll > 0.0 {
                            app.scroll_y = (app.scroll_y - delta * 0.35 * app.scale).clamp(0.0, app.max_scroll);
                            app.request_redraw();
                        }
                    }
                }
            });
            0
        }
        WM_KEYDOWN => {
            if wparam == VK_ESCAPE {
                APP.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(ref mut app) = *guard {
                            match app.bottom_panel {
                                BottomPanel::Detail => {
                                    app.bottom_panel = BottomPanel::List;
                                    app.scroll_y = 0.0;
                                    app.summary_scroll_y = 0.0;
                                    app.hover_summary = false;
                                    app.sync_window_height();
                                    app.reset_auto_collapse_timer();
                                    app.request_redraw();
                                }
                                BottomPanel::List => {
                                    app.collapse_bottom_panel();
                                }
                                BottomPanel::Closed => {}
                            }
                        }
                    }
                });
            }
            0
        }
        WM_SETTINGCHANGE => {
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(ref mut app) = *guard {
                        app.wp_cache.invalidate_region();
                        app.request_redraw();
                    }
                }
            });
            0
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam & 0xFFFF) as f32;
            if new_dpi >= 96.0 {
                let suggested = lparam as *const RECT;
                APP.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(ref mut app) = *guard {
                            app.dpi_scale = new_dpi / 96.0;
                            if !suggested.is_null() {
                                app.win_x = (*suggested).left;
                                app.win_y = (*suggested).top;
                                app.base_win_y = app.win_y;
                            }
                            app.apply_effective_scale();
                            app.request_redraw();
                        }
                    }
                });
            }
            0
        }
        WM_APP_TRAY => {
            let ev = (lparam & 0xFFFF) as u32;
            if ev == WM_RBUTTONUP {
                let locked = APP.with(|cell| {
                    cell.try_borrow()
                        .ok()
                        .and_then(|g| g.as_ref().map(|a| a.config.locked))
                });
                if let Some(is_locked) = locked {
                    show_context_menu(hwnd, is_locked);
                }
            } else if ev == WM_LBUTTONUP {
                set_user_hidden(false);
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                pin_to_desktop(hwnd);
            }
            0
        }
        WM_COMMAND => {
            let cmd = wparam & 0xFFFF;
            match cmd {
                TRAY_CMD_OPEN_APP => {
                    let open_cfg = APP.with(|cell| {
                        let Ok(mut guard) = cell.try_borrow_mut() else {
                            return None;
                        };
                        let app = guard.as_mut()?;
                        let target = app.config.main_app_target.clone();
                        if let Err(err) = launch_main_app(hwnd, &target) {
                            app.status_banner = err;
                            app.status_is_error = true;
                            app.request_redraw();
                            return Some(app.config.clone());
                        }
                        None
                    });
                    if let Some(cfg) = open_cfg {
                        open_settings_dialog(hwnd, &cfg);
                    }
                }
                TRAY_CMD_SHOW => {
                    set_user_hidden(false);
                    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    pin_to_desktop(hwnd);
                }
                TRAY_CMD_HIDE => {
                    set_user_hidden(true);
                    ShowWindow(hwnd, SW_HIDE);
                }
                TRAY_CMD_SYNC => {
                    let open_cfg = APP.with(|cell| {
                        let Ok(mut guard) = cell.try_borrow_mut() else {
                            return None;
                        };
                        let app = guard.as_mut()?;
                        if app.config.web_app_url.trim().is_empty() || app.config.secret.trim().is_empty() {
                            return Some(app.config.clone());
                        }
                        app.start_sync(None, None);
                        None
                    });
                    if let Some(cfg) = open_cfg {
                        open_settings_dialog(hwnd, &cfg);
                    }
                }
                TRAY_CMD_LOCK => {
                    APP.with(|cell| {
                        if let Ok(mut guard) = cell.try_borrow_mut() {
                            if let Some(ref mut app) = *guard {
                                app.config.locked = !app.config.locked;
                                let _ = save_config(&app.config);
                                app.request_redraw();
                            }
                        }
                    });
                }
                TRAY_CMD_RESET_POS => {
                    set_user_hidden(false);
                    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    APP.with(|cell| {
                        if let Ok(mut guard) = cell.try_borrow_mut() {
                            if let Some(ref mut app) = *guard {
                                app.reset_position_top_right();
                            }
                        }
                    });
                    pin_to_desktop(hwnd);
                }
                TRAY_CMD_REMINDERS => {
                    let cfg = APP.with(|cell| {
                        cell.try_borrow().ok().and_then(|g| g.as_ref().map(|a| a.config.clone()))
                    });
                    if let Some(c) = cfg {
                        open_settings_dialog_tab(hwnd, &c, 1, None);
                    }
                }
                TRAY_CMD_SETTINGS => {
                    let cfg = APP.with(|cell| {
                        cell.try_borrow().ok().and_then(|g| g.as_ref().map(|a| a.config.clone()))
                    });
                    if let Some(c) = cfg {
                        open_settings_dialog(hwnd, &c);
                    }
                }
                TRAY_CMD_QUIT => {
                    PostQuitMessage(0);
                }
                _ => {}
            }
            0
        }
        WM_APP_SETTINGS_VISUAL => {
            if let Some(patch) = take_pending_visual_patch() {
                APP.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(ref mut app) = *guard {
                            let mode_changed = app.config.blur_mode != patch.blur_mode
                                || (patch.blur_mode == "acrylic" && app.config.theme != patch.theme);
                            let layout_changed = app.config.zoom_pct != patch.zoom_pct
                                || app.config.show_lunar != patch.show_lunar
                                || app.config.day_font_size != patch.day_font_size;
                            app.config.blur_mode = patch.blur_mode;
                            app.config.theme = patch.theme;
                            app.config.blur_radius = patch.blur_radius;
                            app.config.tint_pct = patch.tint_pct;
                            app.config.zoom_pct = patch.zoom_pct.clamp(85, 130);
                            app.config.show_lunar = patch.show_lunar;
                            app.config.day_font_size = patch.day_font_size.clamp(10, 18);
                            let clean_auto_collapse = match patch.auto_collapse_sec {
                                0 | 15 | 30 | 45 | 60 => patch.auto_collapse_sec,
                                _ => 45,
                            };
                            let auto_collapse_changed =
                                app.config.auto_collapse_sec != clean_auto_collapse;
                            app.config.day_font_weight = patch.day_font_weight.clamp(300, 700);
                            app.config.auto_collapse_sec = clean_auto_collapse;
                            app.config.notify_enabled = patch.notify_enabled;
                            app.config.locked = patch.locked;
                            app.config.main_app_target = patch.main_app_target;
                            let _ = save_config(&app.config);
                            if mode_changed {
                                apply_window_backdrop(hwnd, &app.config.blur_mode, &app.config.theme);
                            }
                            if layout_changed {
                                app.apply_effective_scale();
                            }
                            if auto_collapse_changed {
                                app.reset_auto_collapse_timer();
                            }
                            app.request_redraw();
                        }
                    }
                });
            }
            0
        }
        WM_APP_SETTINGS_OPEN_APP => {
            let target = take_pending_main_app_target().unwrap_or_default();
            match launch_main_app(hwnd, &target) {
                Ok(()) => set_settings_status("Đã mở ứng dụng chính QLVB PRO."),
                Err(err) => set_settings_status(&err),
            }
            0
        }
        WM_APP_SETTINGS_SYNC => {
            if let Some((url, secret)) = take_pending_sync_creds() {
                APP.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(ref mut app) = *guard {
                            app.start_sync(Some(url), Some(secret));
                        }
                    }
                });
            }
            0
        }
        WM_APP_SETTINGS_INTERVAL => {
            if let Some(mins) = take_pending_interval() {
                APP.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(ref mut app) = *guard {
                            app.config.sync_interval_min = mins;
                            let _ = save_config(&app.config);
                            app.reset_auto_sync_timer();
                        }
                    }
                });
            }
            0
        }
        WM_APP_SETTINGS_RESET_POS => {
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(ref mut app) = *guard {
                        app.reset_position_top_right();
                    }
                }
            });
            0
        }
        WM_APP_SETTINGS_REMINDERS => {
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(ref mut app) = *guard {
                        app.reminders = load_reminders();
                        app.request_redraw();
                    }
                }
            });
            0
        }
        WM_APP_DESKTOP_SYNC => {
            sync_desktop_zorder(hwnd);
            SetTimer(hwnd, TIMER_WIN_D_RETRY, 120, None);
            0
        }
        WM_APP_SYNC_DONE => {
            let payload = sync_slot().lock().ok().and_then(|mut g| g.take());
            let mut status_to_show: Option<String> = None;
            if let Some((url, secret, res)) = payload {
                APP.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(ref mut app) = *guard {
                            app.syncing = false;
                            match res {
                                Ok(data) => {
                                    app.config.web_app_url = url;
                                    app.config.secret = secret;
                                    app.config.last_revision = data.revision;
                                    app.config.last_synced_at = Some(data.fetched_at);
                                    if data.spreadsheet_name.is_some() {
                                        app.config.spreadsheet_name = data.spreadsheet_name;
                                    }
                                    let _ = save_config(&app.config);
                                    if let Some(val) = data.data {
                                        app.reports = build_enriched_reports(&val);
                                        app.raw_sheet_data = Some(val);
                                        app.rebuild_list_indices();
                                    }
                                    app.status_banner.clear();
                                    app.status_is_error = false;
                                    status_to_show = Some(data.message);
                                    app.maybe_send_tray_alert();
                                }
                                Err(err) => {
                                    app.status_banner = err.clone();
                                    app.status_is_error = true;
                                    status_to_show = Some(err);
                                }
                            }
                            app.request_redraw();
                        }
                    }
                });
            }
            if let Some(msg) = status_to_show {
                set_settings_status(&msg);
            }
            0
        }
        WM_TIMER => {
            if wparam == TIMER_WATCHDOG {
                if !is_user_hidden() {
                    keep_alive_on_desktop(hwnd);
                }
                APP.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(ref mut app) = *guard {
                            if !app.tray_added {
                                app.add_tray_icon();
                            }
                            let cur_day = today_iso();
                            if cur_day != app.last_day_iso {
                                app.last_day_iso = cur_day;
                                if let Some(ref raw) = app.raw_sheet_data {
                                    app.reports = build_enriched_reports(raw);
                                    app.rebuild_list_indices();
                                }
                                app.request_redraw();
                                app.maybe_send_tray_alert();
                            }
                            let (due_alerts, rem_dirty) =
                                collect_due_notifications(&mut app.reminders, chrono::Local::now());
                            if rem_dirty {
                                let _ = save_reminders(&app.reminders);
                                notify_reminders_updated();
                            }
                            if app.config.notify_enabled && app.tray_added {
                                for (title, body) in due_alerts {
                                    app.show_balloon(&title, &body);
                                }
                            }
                        }
                    }
                });
            } else if wparam == TIMER_AUTO_SYNC {
                APP.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(ref mut app) = *guard {
                            if !app.config.web_app_url.is_empty() && !app.config.secret.is_empty() {
                                app.start_sync(None, None);
                            }
                        }
                    }
                });
            } else if wparam == TIMER_STARTUP_NOTIFY {
                KillTimer(hwnd, TIMER_STARTUP_NOTIFY);
                APP.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(ref mut app) = *guard {
                            if !app.tray_added {
                                app.add_tray_icon();
                            }
                            app.send_startup_reminder();
                        }
                    }
                });
            } else if wparam == TIMER_AUTO_COLLAPSE {
                KillTimer(hwnd, TIMER_AUTO_COLLAPSE);
                APP.with(|cell| {
                    if let Ok(mut guard) = cell.try_borrow_mut() {
                        if let Some(ref mut app) = *guard {
                            app.collapse_bottom_panel();
                        }
                    }
                });
            } else if wparam == TIMER_WIN_D_RETRY {
                KillTimer(hwnd, TIMER_WIN_D_RETRY);
                sync_desktop_zorder(hwnd);
            }
            0
        }
        WM_DESTROY => {
            uninstall_desktop_event_hook();
            APP.with(|cell| {
                if let Ok(mut guard) = cell.try_borrow_mut() {
                    if let Some(ref mut app) = *guard {
                        app.remove_tray_icon();
                    }
                }
            });
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn main() {
    let Some(_instance_guard) = try_acquire_single_instance() else {
        return;
    };

    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let Some(_gdi_guard) = GdiPlusGuard::init() else {
        return;
    };

    let config = load_config();

    unsafe {
        let hinst = GetModuleHandleW(null());
        let dpi = GetDpiForSystem().max(96) as f32;
        let mut dpi_scale = dpi / 96.0;
        let mut scale = effective_scale(dpi_scale, config.zoom_pct);
        let mut w = (DEFAULT_LOGICAL_W * scale).round() as u32;
        let mut h = (calendar_logical_h(&config) * scale).round() as u32;

        let (mut start_x, mut start_y) = match (config.window_x, config.window_y) {
            (Some(x), Some(y)) if is_on_any_monitor(x, y) => (x, y),
            _ => default_top_right_position(w, h),
        };

        let cls_name = to_wide_z("QLVB_PureWidget_Class");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(main_wndproc),
            cbClsExtra: 0,
            cbWndExtra: 0,
            hInstance: hinst,
            hIcon: LoadIconW(hinst, 1 as *const u16),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: cls_name.as_ptr(),
        };
        RegisterClassW(&wc);

        let title = to_wide_z("QLVB Calendar");
        let ex_style = WS_EX_TOOLWINDOW | WS_EX_LAYERED;
        let hwnd = CreateWindowExW(
            ex_style,
            cls_name.as_ptr(),
            title.as_ptr(),
            WS_POPUP | WS_VISIBLE,
            start_x,
            start_y,
            w as i32,
            h as i32,
            null_mut(),
            null_mut(),
            hinst,
            null(),
        );
        if hwnd.is_null() {
            return;
        }

        // Sync exact per-monitor DPI so DWM never bitmap-scales the widget on 125%/150% displays
        let win_dpi = GetDpiForWindow(hwnd);
        if win_dpi >= 96 {
            let exact_dpi = win_dpi as f32 / 96.0;
            if (exact_dpi - dpi_scale).abs() > 0.01 {
                dpi_scale = exact_dpi;
                scale = effective_scale(dpi_scale, config.zoom_pct);
                w = (DEFAULT_LOGICAL_W * scale).round() as u32;
                h = (calendar_logical_h(&config) * scale).round() as u32;
                let (nx, ny) = match (config.window_x, config.window_y) {
                    (Some(x), Some(y)) if is_on_any_monitor(x, y) => (x, y),
                    _ => default_top_right_position(w, h),
                };
                start_x = nx;
                start_y = ny;
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    start_x,
                    start_y,
                    w as i32,
                    h as i32,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }

        let mut app = WidgetApp::new(hwnd, hinst, config, dpi_scale, start_x, start_y, w, h);
        app.add_tray_icon();
        apply_window_backdrop(hwnd, &app.config.blur_mode, &app.config.theme);
        pin_to_desktop(hwnd);
        install_desktop_event_hook(hwnd);
        app.render_and_present(None);
        app.reset_auto_sync_timer();
        SetTimer(hwnd, TIMER_WATCHDOG, 3000, None);
        SetTimer(hwnd, TIMER_STARTUP_NOTIFY, 4000, None);

        if !app.config.web_app_url.is_empty() && !app.config.secret.is_empty() {
            app.start_sync(None, None);
        }

        APP.with(|cell| {
            *cell.borrow_mut() = Some(app);
        });

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
